//! `svelpix` command-line interface.
//!
//! Exit codes: 0 success (including expected skips), 1 operational or
//! partial failure, 2 invalid arguments or configuration, 3 validation
//! failure (`validate` only).
//! With `--json`/`--jsonl`, stdout carries only machine-readable output and
//! diagnostics go to stderr.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use svelpix_core::{
    ExportFormat, ExportOptions, ExportPreset, FormatSet, ImageFormat, MinSavings,
    OptimizationPolicy, Profile, RESULT_SCHEMA_VERSION, ResourceLimits, identity,
    inspect::inspect_for_optimization,
};
use svelpix_i18n::{
    Arg, Localizer, SHIPPED_LOCALES, negotiate, resolve_explicit, system_preferences,
};
use svelpix_runtime::history::{HistoryEntry, iso_utc, unix_now};
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, BatchSummary, CollisionPolicy, DiscoveryFilter,
    FileResult, FileStatus, History, HistorySettings, HistoryStats, InPlace, Journal, JournalEntry,
    OpState, Operation, ResourceMode, RunContext, SettingsStore, naming, replace, run_batch,
};

mod extra;
mod help;
mod update;

#[derive(Parser, Debug)]
struct Cli {
    /// UI language for human-readable output: `system` or a BCP 47 tag (e.g. `pt-PT`).
    #[arg(long, global = true, default_value = "system")]
    language: String,

    /// Diagnostic messages on stderr (no paths or image metadata).
    #[arg(long, short, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Read-only inspection of format, HDR/motion signals and optimizability.
    Inspect(InspectArgs),
    /// Optimize photos into a separate folder or replace originals with --replace.
    Optimize(OptimizeArgs),
    /// Write resized or converted copies into a separate folder.
    Export(ExportArgs),
    /// Compare an optimized candidate with its original under a profile.
    Validate(extra::ValidateArgs),
    /// Measure savings, scores and speed on a corpus without writing images.
    Benchmark(extra::BenchmarkArgs),
    /// Optimize photos as they arrive in watched folders.
    Watch(extra::WatchArgs),
    /// Local optimization history (statistics, recent entries, purge).
    History {
        #[command(subcommand)]
        command: HistoryCommand,
    },
    /// In-place replacement journal: list, recover, restore.
    Journal {
        #[command(subcommand)]
        command: JournalCommand,
    },
    /// Check for a newer release and install it.
    Update(UpdateArgs),
    /// Local Model Context Protocol server.
    Mcp {
        #[command(subcommand)]
        command: McpCommand,
    },
}

#[derive(Args, Debug)]
struct UpdateArgs {
    /// Only check; do not download or install.
    #[arg(long, conflicts_with = "yes")]
    check: bool,
    /// Download and install without asking.
    #[arg(long)]
    yes: bool,
    /// Include prerelease versions.
    #[arg(long)]
    prerelease: bool,
}

#[derive(Args, Debug)]
struct InspectArgs {
    /// Files to inspect.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// Print versioned JSON.
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    formats: FormatOpts,
}

#[derive(Args, Debug)]
pub(crate) struct FormatOpts {
    /// Skip sources in this format. May be repeated.
    #[arg(long, value_name = "FORMAT", value_parser = clap::builder::PossibleValuesParser::new(ImageFormat::SWITCHABLE.map(ImageFormat::id)))]
    disable_format: Vec<String>,
}

impl FormatOpts {
    fn enabled(&self) -> FormatSet {
        let mut formats = FormatSet::default();
        for format in ImageFormat::SWITCHABLE {
            if self.disable_format.iter().any(|id| id == format.id()) {
                formats.set(format, false);
            }
        }
        formats
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum ProfileArg {
    Lossless,
    MaximumQuality,
    Balanced,
    HighCompression,
    MaximumCompression,
    WebSharing,
}

impl From<ProfileArg> for Profile {
    fn from(p: ProfileArg) -> Self {
        match p {
            ProfileArg::Lossless => Self::Lossless,
            ProfileArg::MaximumQuality => Self::MaximumQuality,
            ProfileArg::Balanced => Self::Balanced,
            ProfileArg::HighCompression => Self::HighCompression,
            ProfileArg::MaximumCompression => Self::MaximumCompression,
            ProfileArg::WebSharing => Self::WebSharing,
        }
    }
}

/// What `--profile` names: a built-in profile, or else a custom profile saved
/// in the desktop app, by its exact name, with that name.
pub(crate) fn resolve_profile(
    name: &str,
    l10n: &Localizer,
) -> Result<(Profile, Option<String>), ExitCode> {
    if let Ok(built_in) = ProfileArg::from_str(name, false) {
        return Ok((built_in.into(), None));
    }
    let settings = SettingsStore::default_location().map_or_else(Default::default, |store| {
        let (settings, warning) = store.load();
        if let Some(warning) = warning {
            eprintln!("{warning}");
        }
        settings
    });
    if let Some((_, custom)) = settings.named_profiles().find(|(saved, _)| *saved == name) {
        return Ok((Profile::Custom(custom), Some(name.to_owned())));
    }
    let available: Vec<String> = ProfileArg::value_variants()
        .iter()
        .filter_map(ValueEnum::to_possible_value)
        .map(|value| value.get_name().to_owned())
        .chain(
            settings
                .named_profiles()
                .map(|(saved, _)| saved.to_owned())
                .filter(|saved| ProfileArg::from_str(saved, false).is_err()),
        )
        .collect();
    eprintln!(
        "{}",
        l10n.t_args(
            "cli-profile-unknown",
            &[
                ("name", Arg::from(name)),
                ("ids", Arg::from(available.join(", "))),
            ]
        )
    );
    Err(ExitCode::from(EXIT_USAGE))
}

#[derive(Args, Debug)]
struct OptimizeArgs {
    /// Files and/or folders.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// Output folder (required unless --dry-run or --replace). Relative folder layout is preserved.
    #[arg(long, short)]
    output: Option<PathBuf>,
    /// Optimization profile: lossless, maximum-quality, balanced,
    /// high-compression, maximum-compression, web-sharing or the name of a
    /// profile saved in the app.
    #[arg(long, default_value = "balanced")]
    profile: String,
    /// Recurse into folders (default).
    #[arg(long, overrides_with = "no_recursive")]
    recursive: bool,
    /// Do not recurse into subfolders.
    #[arg(long)]
    no_recursive: bool,
    /// Evaluate candidates in memory; write nothing.
    #[arg(long)]
    dry_run: bool,
    /// Fail instead of renaming when an output file already exists.
    #[arg(long)]
    no_clobber_fail: bool,
    /// Print one versioned JSON document at the end.
    #[arg(long, conflicts_with = "jsonl")]
    json: bool,
    /// Stream JSON Lines: one result per file, then a summary line.
    #[arg(long)]
    jsonl: bool,
    #[command(flatten)]
    batch: BatchOpts,
    #[command(flatten)]
    codecs: CodecOpts,
    /// Largest copy to write, such as 500KB or 2MB. Copies that are still
    /// larger are encoded at a lower quality until they fit.
    #[arg(long, value_name = "SIZE", value_parser = parse_size, conflicts_with = "replace")]
    max_size: Option<u64>,
    /// Suffix for the copies, such as -web, or their whole name when it has
    /// {name} or {phone_name} (IMG_20260714_183005). Also {date}, {time},
    /// {year}, {month}, {day}, {hour}, {minute}, {second}, {width}, {height},
    /// {size}, {folder}, {profile}, {quality}, {score}, {format},
    /// {original_format}, {camera}, {lens}, {iso}, {aperture} and {focal}.
    /// The extension is added.
    #[arg(long, value_name = "PATTERN", value_parser = parse_name, allow_hyphen_values = true, conflicts_with = "replace")]
    name: Option<String>,
    /// Do not read or write the local history for this run.
    #[arg(long)]
    no_history: bool,
    /// Omit supported C2PA credentials from optimized copies only.
    #[arg(long, conflicts_with = "replace")]
    unsigned_copies: bool,
    /// Replace the originals in place (requires --yes). A verified backup of
    /// each original is kept unless --no-backup is given.
    #[arg(long, conflicts_with = "output")]
    replace: bool,
    /// With --replace: keep no backups of the originals.
    #[arg(long, requires = "replace")]
    no_backup: bool,
    /// With --replace: omit supported C2PA Content Credentials from the
    /// replaced originals. The signature cannot be restored except from a backup.
    #[arg(long, requires = "replace")]
    unsigned_in_place: bool,
    /// Confirm --replace for this run.
    #[arg(long, requires = "replace")]
    yes: bool,
}

#[derive(Subcommand, Debug)]
enum JournalCommand {
    /// Most recent in-place replacements, newest first.
    List {
        /// Number of entries.
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Print versioned JSON.
        #[arg(long)]
        json: bool,
    },
    /// Settle replacements interrupted by a crash or power loss.
    Recover,
    /// Put the backed-up original of a replacement back.
    Restore {
        /// Journal entry number (see `journal list`).
        id: i64,
    },
    /// Delete backups of finished replacements older than a number of days.
    Prune {
        /// Minimum age in days (0 = all finished replacements).
        #[arg(long)]
        older_than_days: u32,
        /// Confirm deleting backups.
        #[arg(long)]
        yes: bool,
        /// Print versioned JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum HistoryCommand {
    /// Totals over the whole local history.
    Stats {
        /// Print versioned JSON.
        #[arg(long)]
        json: bool,
    },
    /// Most recent entries, newest first.
    List {
        /// Number of entries (at most 10000).
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Print versioned JSON.
        #[arg(long)]
        json: bool,
    },
    /// Delete every history entry.
    Clear,
}

#[derive(Subcommand, Debug)]
enum McpCommand {
    /// Serve MCP over stdio. Permissions are denied by default.
    Serve {
        /// Use the stdio transport (required; no network listener exists).
        #[arg(long, required = true)]
        stdio: bool,
        /// Folder the server may read from (repeatable). Default: none (deny all).
        #[arg(long = "allow-read", value_name = "DIR")]
        allow_read: Vec<PathBuf>,
        /// Read any input path. Does not grant write or replacement access.
        #[arg(long, alias = "allow-all-inputs")]
        allow_read_all: bool,
        /// Permit explicit in-place replacement of authorized inputs with verified backups.
        #[arg(long, alias = "allow-replace-originals")]
        allow_replace: bool,
        /// Folder optimized copies may be written into (repeatable). Default: none.
        #[arg(long = "allow-write", value_name = "DIR")]
        allow_write: Vec<PathBuf>,
    },
}

pub(crate) const EXIT_FAILURE: u8 = 1;
pub(crate) const EXIT_USAGE: u8 = 2;
pub(crate) const EXIT_VALIDATION: u8 = 3;

fn main() -> ExitCode {
    let id = identity();
    // The language is needed before parsing so `--help` is localized too.
    let l10n = Localizer::new(
        &resolve_tag(&help::language_from_args(std::env::args_os())),
        &id.display_name,
    );
    let about = if id.provisional {
        format!(
            "{} — {} ({})",
            id.display_name,
            l10n.t("app-tagline"),
            l10n.t("app-provisional-name")
        )
    } else {
        format!("{} — {}", id.display_name, l10n.t("app-tagline"))
    };
    let mut command = Cli::command()
        .name(id.slug.as_str())
        .bin_name(id.slug.as_str())
        .display_name(id.display_name.as_str())
        .version(svelpix_core::identity::ENGINE_VERSION);
    help::localize(&mut command, &l10n, about);
    let cli = match Cli::from_arg_matches(&command.get_matches()) {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };

    if cli.verbose || std::env::var_os("SVELPIX_LOG").is_some() {
        init_tracing(cli.verbose);
    }
    match cli.command {
        Command::Inspect(args) => cmd_inspect(&args, &l10n),
        Command::Optimize(args) => cmd_optimize(&args, &l10n),
        Command::Export(args) => cmd_export(&args, &l10n),
        Command::Validate(args) => extra::cmd_validate(&args, &l10n),
        Command::Benchmark(args) => extra::cmd_benchmark(&args, &l10n),
        Command::Watch(args) => extra::cmd_watch(&args, &l10n),
        Command::History { command } => cmd_history(&command, &l10n),
        Command::Journal { command } => cmd_journal(&command, &l10n),
        Command::Update(args) => update::run(args.check, args.yes, args.prerelease, &l10n),
        Command::Mcp {
            command:
                McpCommand::Serve {
                    stdio: _,
                    allow_read,
                    allow_read_all,
                    allow_replace,
                    allow_write,
                },
        } => {
            // Same history as the CLI and desktop app, when enabled.
            let history = SettingsStore::default_location().and_then(|store| {
                let (settings, _) = store.load();
                settings
                    .history
                    .enabled
                    .then(|| (store.history_path(), settings.history))
            });
            let cfg = svelpix_mcp::McpConfig {
                allow_read,
                allow_read_all,
                replacement_store: if allow_replace {
                    let Some(store) = SettingsStore::default_location() else {
                        eprintln!("{}", l10n.t("replace-store-required"));
                        return ExitCode::from(EXIT_FAILURE);
                    };
                    Some(store)
                } else {
                    None
                },
                allow_write,
                history,
                profile_store: SettingsStore::default_location(),
            };
            match svelpix_mcp::serve_stdio_blocking(&cfg) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e @ svelpix_mcp::McpServeError::Root(..)) => {
                    eprintln!("error: {e}");
                    ExitCode::from(EXIT_USAGE)
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(EXIT_FAILURE)
                }
            }
        }
    }
}

/// Open the replacement journal and settle anything a crash left unfinished.
/// In-place replacement never runs without a working journal.
fn open_in_place(backups: bool, l10n: &Localizer) -> Result<InPlace, ExitCode> {
    let fail = |error: String| {
        eprintln!(
            "{}",
            l10n.t_args("cli-replace-unavailable", &[("error", Arg::from(error))])
        );
        ExitCode::from(EXIT_FAILURE)
    };
    let store =
        SettingsStore::default_location().ok_or_else(|| fail("no settings folder".to_owned()))?;
    let journal = Journal::open(&store.journal_path()).map_err(|e| fail(e.to_string()))?;
    let settled = replace::recover(&journal).map_err(|e| fail(e.to_string()))?;
    report_recovered(&settled, l10n);
    Ok(InPlace {
        journal,
        backup_dir: backups.then(|| store.backup_dir()),
    })
}

fn report_recovered(settled: &[JournalEntry], l10n: &Localizer) {
    if settled.is_empty() {
        return;
    }
    eprintln!(
        "{}",
        l10n.t_args(
            "cli-journal-recovered",
            &[("count", Arg::from(settled.len()))]
        )
    );
    for e in settled
        .iter()
        .filter(|e| e.state == OpState::NeedsAttention)
    {
        eprintln!("{}", journal_line(e, l10n));
    }
}

fn journal_state(state: OpState, l10n: &Localizer) -> String {
    l10n.t(&format!(
        "journal-state-{}",
        state.as_str().replace('_', "-")
    ))
}

fn journal_line(e: &JournalEntry, l10n: &Localizer) -> String {
    let mut line = format!(
        "#{}  {}  {}  {}",
        e.id,
        iso_utc(e.updated_at),
        journal_state(e.state, l10n),
        display_path(Path::new(&e.source_path))
    );
    if let Some(b) = &e.backup_path {
        line.push_str("  ");
        line.push_str(&l10n.t_args(
            "cli-result-backup",
            &[("path", Arg::from(display_path(Path::new(b))))],
        ));
    }
    line
}

#[derive(Serialize)]
struct JournalListDoc<'a> {
    schema_version: &'static str,
    command: &'static str,
    entries: &'a [JournalEntry],
}

#[derive(Serialize)]
struct JournalPruneDoc<'a> {
    schema_version: &'static str,
    command: &'static str,
    report: &'a replace::PruneReport,
}

fn cmd_journal(command: &JournalCommand, l10n: &Localizer) -> ExitCode {
    let Some(store) = SettingsStore::default_location() else {
        eprintln!(
            "{}",
            l10n.t_args(
                "cli-replace-unavailable",
                &[("error", Arg::from("no settings folder"))]
            )
        );
        return ExitCode::from(EXIT_FAILURE);
    };
    let journal = match Journal::open(&store.journal_path()) {
        Ok(j) => j,
        Err(e) => {
            eprintln!(
                "{}",
                l10n.t_args(
                    "cli-replace-unavailable",
                    &[("error", Arg::from(e.to_string()))]
                )
            );
            return ExitCode::from(EXIT_FAILURE);
        }
    };
    match command {
        JournalCommand::Prune {
            older_than_days,
            yes,
            json,
        } => {
            if !*yes {
                eprintln!("{}", l10n.t("cli-journal-prune-needs-yes"));
                return ExitCode::from(EXIT_USAGE);
            }
            // Interrupted operations are settled first, so that no backup of
            // an unfinished replacement is ever considered.
            if let Ok(settled) = replace::recover(&journal) {
                report_recovered(&settled, l10n);
            }
            let age = i64::from(*older_than_days) * 86_400;
            match replace::prune_backups(&journal, age, unix_now()) {
                Ok(report) if *json => {
                    print_json(&JournalPruneDoc {
                        schema_version: RESULT_SCHEMA_VERSION,
                        command: "journal_prune",
                        report: &report,
                    });
                    ExitCode::SUCCESS
                }
                Ok(report) => {
                    println!(
                        "{}",
                        l10n.t_args(
                            "cli-journal-pruned",
                            &[
                                ("count", Arg::from(report.removed.len())),
                                ("size", Arg::from(l10n.bytes(report.freed_bytes))),
                            ]
                        )
                    );
                    if !report.kept.is_empty() {
                        let ids: Vec<String> = report.kept.iter().map(i64::to_string).collect();
                        println!(
                            "{}",
                            l10n.t_args(
                                "cli-journal-prune-kept",
                                &[
                                    ("count", Arg::from(report.kept.len())),
                                    ("ids", Arg::from(ids.join(", "))),
                                ]
                            )
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::from(EXIT_FAILURE)
                }
            }
        }
        JournalCommand::List { limit, json } => match journal.list(*limit) {
            Ok(entries) if *json => {
                print_json(&JournalListDoc {
                    schema_version: RESULT_SCHEMA_VERSION,
                    command: "journal_list",
                    entries: &entries,
                });
                ExitCode::SUCCESS
            }
            Ok(entries) if entries.is_empty() => {
                println!("{}", l10n.t("cli-journal-empty"));
                ExitCode::SUCCESS
            }
            Ok(entries) => {
                for e in &entries {
                    println!("{}", journal_line(e, l10n));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(EXIT_FAILURE)
            }
        },
        JournalCommand::Recover => match replace::recover(&journal) {
            Ok(settled) => {
                if settled.is_empty() {
                    println!("{}", l10n.t("cli-journal-nothing-to-recover"));
                }
                report_recovered(&settled, l10n);
                for e in &settled {
                    println!("{}", journal_line(e, l10n));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::from(EXIT_FAILURE)
            }
        },
        JournalCommand::Restore { id } => match replace::restore(&journal, *id) {
            Ok(e) => {
                println!(
                    "{}",
                    l10n.t_args(
                        "cli-journal-restored",
                        &[
                            ("id", Arg::from(e.id.unsigned_abs())),
                            ("path", Arg::from(display_path(Path::new(&e.source_path)))),
                        ]
                    )
                );
                ExitCode::SUCCESS
            }
            Err(f) => {
                eprintln!(
                    "{}",
                    l10n.t_args(
                        "cli-journal-restore-failed",
                        &[(
                            "error",
                            Arg::from(format!("{} [{}]", f.detail, f.reason.code()))
                        )]
                    )
                );
                ExitCode::from(EXIT_FAILURE)
            }
        },
    }
}

/// Resolve `system` or an explicit tag to a shipped locale.
fn resolve_tag(language: &str) -> String {
    let shipped: Vec<&str> = SHIPPED_LOCALES.iter().map(|l| l.tag).collect();
    if language.eq_ignore_ascii_case("system") {
        negotiate(&system_preferences(), &shipped).to_owned()
    } else {
        resolve_explicit(language, &shipped).to_owned()
    }
}

/// Diagnostics on stderr: `--verbose` = debug, otherwise the level named
/// by `SVELPIX_LOG` (`error`, `warn`, `info`, `debug`, `trace`).
fn init_tracing(verbose: bool) {
    let level = if verbose {
        tracing::Level::DEBUG
    } else {
        std::env::var("SVELPIX_LOG")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(tracing::Level::INFO)
    };
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_max_level(level)
        .try_init();
}

/// Display a path with control characters escaped (paths are untrusted).
pub(crate) fn display_path(p: &Path) -> String {
    p.display()
        .to_string()
        .chars()
        .flat_map(|c| {
            if c.is_control() {
                c.escape_unicode().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

#[derive(Serialize)]
struct InspectDoc<'a> {
    schema_version: &'a str,
    command: &'a str,
    results: Vec<InspectEntry>,
}

#[derive(Serialize)]
struct InspectEntry {
    path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    inspection: Option<svelpix_core::Inspection>,
}

fn cmd_inspect(args: &InspectArgs, l10n: &Localizer) -> ExitCode {
    let policy = OptimizationPolicy {
        formats: args.formats.enabled(),
        ..Default::default()
    };
    let mut entries = Vec::new();
    let mut failed = false;
    for path in &args.paths {
        let entry = match std::fs::metadata(path) {
            Ok(m) if m.len() > policy.limits.max_file_bytes => InspectEntry {
                path: path.clone(),
                error: Some(svelpix_core::ReasonCode::ResourceLimit.code().into()),
                inspection: None,
            },
            Ok(_) => match std::fs::read(path) {
                Ok(data) => InspectEntry {
                    path: path.clone(),
                    error: None,
                    inspection: Some(inspect_for_optimization(&data, &policy)),
                },
                Err(e) => InspectEntry {
                    path: path.clone(),
                    error: Some(format!(
                        "{}: {e}",
                        svelpix_core::ReasonCode::ReadFailed.code()
                    )),
                    inspection: None,
                },
            },
            Err(e) => InspectEntry {
                path: path.clone(),
                error: Some(format!(
                    "{}: {e}",
                    svelpix_core::ReasonCode::ReadFailed.code()
                )),
                inspection: None,
            },
        };
        failed |= entry.error.is_some();
        entries.push(entry);
    }
    if args.json {
        let doc = InspectDoc {
            schema_version: RESULT_SCHEMA_VERSION,
            command: "inspect",
            results: entries,
        };
        print_json(&doc);
    } else {
        let yes_no = |b: bool| l10n.t(if b { "cli-yes" } else { "cli-no" });
        for e in &entries {
            println!("{}", display_path(&e.path));
            if let Some(err) = &e.error {
                println!("  {err}");
                continue;
            }
            let Some(i) = &e.inspection else { continue };
            println!(
                "  {}: {} ({})",
                l10n.t("cli-inspect-format"),
                i.format.name(),
                l10n.bytes(i.file_bytes)
            );
            if let Some(j) = &i.jpeg {
                println!(
                    "  {}: {} × {} ({}, {})",
                    l10n.t("cli-inspect-dimensions"),
                    j.width,
                    j.height,
                    l10n.t_args(
                        "cli-inspect-components",
                        &[("count", Arg::Num(f64::from(j.components)))]
                    ),
                    l10n.t(j.coding.l10n_key())
                );
                if let Some(e) = j.estimated_quality {
                    let key = if e.exact {
                        "cli-inspect-quality-exact"
                    } else {
                        "cli-inspect-quality-approx"
                    };
                    println!(
                        "  {}: {}",
                        l10n.t("cli-inspect-quality"),
                        l10n.t_args(key, &[("quality", Arg::Num(f64::from(e.quality)))])
                    );
                }
            }
            if let Some((width, height)) = i.dimensions {
                println!("  {}: {width} × {height}", l10n.t("cli-inspect-dimensions"));
            }
            println!(
                "  {}: {}",
                l10n.t("cli-inspect-hdr"),
                yes_no(i.hdr_detected)
            );
            println!(
                "  {}: {}",
                l10n.t("cli-inspect-motion"),
                yes_no(i.motion_detected)
            );
            print!(
                "  {}: {}",
                l10n.t("cli-inspect-optimizable"),
                yes_no(i.capability.optimize_same_format)
            );
            if let Some(r) = i.capability.reason {
                print!(" — {} [{}]", l10n.t(&r.l10n_key()), r.code());
            }
            println!();
        }
    }
    if failed {
        ExitCode::from(EXIT_FAILURE)
    } else {
        ExitCode::SUCCESS
    }
}

pub(crate) fn print_json<T: Serialize>(value: &T) {
    let mut out = std::io::stdout().lock();
    match serde_json::to_writer(&mut out, value) {
        Ok(()) => {
            let _ = writeln!(out);
        }
        Err(e) => eprintln!("error: cannot serialize JSON: {e}"),
    }
}

#[derive(Serialize)]
struct OptimizeDoc<'a> {
    schema_version: &'a str,
    command: &'a str,
    dry_run: bool,
    profile: &'a str,
    summary: &'a BatchSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    results: Option<Vec<FileResult>>,
}

#[derive(Serialize)]
struct JsonlRecord<'a> {
    schema_version: &'a str,
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(flatten)]
    result: &'a FileResult,
}

pub(crate) fn human_line(r: &FileResult, l10n: &Localizer) -> String {
    let reason = || {
        r.reason
            .map(|c| format!("{} [{}]", l10n.t(&c.l10n_key()), c.code()))
            .unwrap_or_default()
    };
    let sizes = |key: &str| {
        let after = r.output_bytes.unwrap_or(r.original_bytes);
        let ratio = if r.original_bytes == 0 {
            0.0
        } else {
            r.saved_bytes as f64 / r.original_bytes as f64
        };
        l10n.t_args(
            key,
            &[
                ("before", Arg::from(l10n.bytes(r.original_bytes))),
                ("after", Arg::from(l10n.bytes(after))),
                ("percent", Arg::from(l10n.percent(ratio))),
            ],
        )
    };
    let status = match r.status {
        FileStatus::Optimized if r.replaced_original => {
            let mut s = sizes("cli-result-replaced");
            if let Some(b) = &r.backup_path {
                s.push_str("; ");
                s.push_str(
                    &l10n.t_args("cli-result-backup", &[("path", Arg::from(display_path(b)))]),
                );
            }
            s
        }
        FileStatus::Optimized => sizes("cli-result-optimized"),
        FileStatus::WouldOptimize => sizes("cli-result-would-optimize"),
        FileStatus::Skipped => {
            l10n.t_args("cli-result-skipped", &[("reason", Arg::from(reason()))])
        }
        FileStatus::Failed => l10n.t_args("cli-result-failed", &[("reason", Arg::from(reason()))]),
        FileStatus::Cancelled => l10n.t("cli-result-cancelled"),
        FileStatus::Exported | FileStatus::WouldExport => {
            let (w, h) = r.export_size.unwrap_or_default();
            l10n.t_args(
                if r.status == FileStatus::Exported {
                    "cli-result-exported"
                } else {
                    "cli-result-would-export"
                },
                &[
                    ("before", Arg::from(l10n.bytes(r.original_bytes))),
                    ("after", Arg::from(l10n.bytes(r.output_bytes.unwrap_or(0)))),
                    ("width", Arg::from(u64::from(w))),
                    ("height", Arg::from(u64::from(h))),
                ],
            )
        }
    };
    format!("{}: {status}", display_path(&r.source_path))
}

#[derive(Args, Debug)]
pub(crate) struct CodecOpts {
    /// PNG optimization level (0 to 6, default 2).
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=6))]
    png_level: Option<u8>,
    /// AVIF encoder speed (0 to 10, default 8).
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=10))]
    avif_speed: Option<u8>,
    /// JPEG XL encoder effort (1 to 10, default 9 lossless or 7 lossy).
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=10))]
    jxl_effort: Option<u8>,
}

impl CodecOpts {
    fn options(&self) -> svelpix_core::CodecOptions {
        let defaults = svelpix_core::CodecOptions::default();
        svelpix_core::CodecOptions {
            png_level: self.png_level.unwrap_or(defaults.png_level),
            avif_speed: self.avif_speed.unwrap_or(defaults.avif_speed),
            jxl_effort: self.jxl_effort,
        }
    }
}

/// Options shared by the batch commands (optimize, export, benchmark, watch).
#[derive(Args, Debug)]
pub(crate) struct BatchOpts {
    #[command(flatten)]
    formats: FormatOpts,
    /// Maximum worker threads (0 = set by --resource-mode).
    #[arg(long, default_value_t = 0)]
    workers: usize,
    /// Worker scheduling: quiet, balanced or maximum.
    #[arg(long, value_enum, default_value = "balanced")]
    resource_mode: ResourceModeArg,
    /// Working memory all workers may use at once, in MiB (default 8192).
    /// Large photos then run with fewer files in parallel; a photo needing
    /// more than the whole budget is skipped with RESOURCE_LIMIT.
    #[arg(long, value_name = "MIB", value_parser = clap::value_parser!(u64).range(64..=1_048_576))]
    memory_budget_mib: Option<u64>,
    /// Skip files matching a pattern (repeatable). `*`, `**` and `?`; a
    /// pattern with `/` matches the path below the added folder.
    #[arg(long, value_name = "PATTERN")]
    exclude: Vec<String>,
    /// Minimum savings in percent (default 1).
    #[arg(long, value_name = "PERCENT", value_parser = parse_percent)]
    min_savings_percent: Option<f64>,
    /// Minimum savings in KiB (default 0: any size).
    #[arg(long, value_name = "KIB", value_parser = clap::value_parser!(u64).range(0..=1_048_576))]
    min_savings_kib: Option<u64>,
    /// Remove metadata from outputs; the ICC profile, orientation and any
    /// HDR gain-map or Motion Photo structure are kept.
    #[arg(long)]
    strip_metadata: bool,
    /// Remove only where the photo was taken (GPS and place fields); other
    /// metadata is kept. Files whose location cannot be removed are skipped.
    #[arg(long)]
    strip_location: bool,
    /// Keep camera debug data (such as Qualcomm QTI Debug Metadata), which
    /// is removed by default; ignored with --strip-metadata.
    #[arg(long)]
    keep_debug_data: bool,
    /// Also process photos that another optimizer (JPEGmini,
    /// jpeg-recompress) already compressed; skipped by default.
    #[arg(long)]
    include_externally_optimized: bool,
    /// Optimize earlier copies again when the new request can improve them.
    #[arg(long)]
    reoptimize_copies: bool,
    /// Leave out the "Optimized by" comment that JPEG, PNG and GIF copies
    /// otherwise carry.
    #[arg(long)]
    no_comment: bool,
    /// Write HDR gain-map photos as SDR only (the gain map is dropped).
    #[arg(long)]
    discard_hdr: bool,
    /// Also write a CSV report of every file to this path.
    #[arg(long, value_name = "FILE")]
    csv: Option<PathBuf>,
    /// Print only the summary.
    #[arg(long, short)]
    quiet: bool,
}

fn parse_percent(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if (0.0..=90.0).contains(&v) => Ok(v),
        _ => Err("expected a number from 0 to 90".into()),
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ResourceModeArg {
    Quiet,
    Balanced,
    Maximum,
}

impl BatchOpts {
    /// Reject invalid exclusion patterns (exit 2).
    pub(crate) fn check(&self, l10n: &Localizer) -> Result<(), ExitCode> {
        if self.filter().is_valid() {
            Ok(())
        } else {
            eprintln!("{}", l10n.t("cli-exclude-invalid"));
            Err(ExitCode::from(EXIT_USAGE))
        }
    }

    pub(crate) fn workers(&self) -> usize {
        let mode = match self.resource_mode {
            ResourceModeArg::Quiet => ResourceMode::Quiet,
            ResourceModeArg::Balanced => ResourceMode::Balanced,
            ResourceModeArg::Maximum => ResourceMode::Maximum,
        };
        mode.workers(self.workers)
    }

    pub(crate) fn filter(&self) -> DiscoveryFilter {
        DiscoveryFilter {
            exclude: self.exclude.clone(),
            ..Default::default()
        }
    }

    pub(crate) fn policy(&self, profile: Profile, unsigned_copies: bool) -> OptimizationPolicy {
        let defaults = MinSavings::default();
        OptimizationPolicy {
            codecs: Default::default(),
            formats: self.formats.enabled(),
            unsigned_copies,
            strip_metadata: self.strip_metadata,
            strip_location: self.strip_location,
            keep_debug_data: self.keep_debug_data,
            include_externally_optimized: self.include_externally_optimized,
            reoptimize_copies: self.reoptimize_copies,
            omit_comment: self.no_comment,
            discard_hdr: self.discard_hdr,
            profile,
            min_savings: MinSavings {
                percent: self.min_savings_percent.unwrap_or(defaults.percent),
                bytes: self.min_savings_kib.map_or(defaults.bytes, |k| k * 1024),
            },
            limits: ResourceLimits {
                memory_budget_bytes: self
                    .memory_budget_mib
                    .map_or(ResourceLimits::default().memory_budget_bytes, |mib| {
                        mib * 1024 * 1024
                    }),
                ..ResourceLimits::default()
            },
        }
    }
}

/// How a batch command reports its results.
struct Report<'a> {
    command: &'static str,
    profile: &'static str,
    json: bool,
    jsonl: bool,
    dry_run: bool,
    batch: &'a BatchOpts,
    history: Option<(History, HistorySettings)>,
    history_profile: Profile,
}

fn cmd_optimize(args: &OptimizeArgs, l10n: &Localizer) -> ExitCode {
    if args.replace && !args.yes && !args.dry_run {
        eprintln!("{}", l10n.t("cli-replace-needs-yes"));
        return ExitCode::from(EXIT_USAGE);
    }
    if args.output.is_none() && !args.dry_run && !args.replace {
        eprintln!("{}", l10n.t("cli-output-required"));
        return ExitCode::from(EXIT_USAGE);
    }
    if let Err(code) = args.batch.check(l10n) {
        return code;
    }
    let (profile, custom_name) = match resolve_profile(&args.profile, l10n) {
        Ok(resolved) => resolved,
        Err(code) => return code,
    };
    let in_place = if args.replace && !args.dry_run {
        match open_in_place(!args.no_backup, l10n) {
            Ok(inp) => Some(Arc::new(inp)),
            Err(code) => return code,
        }
    } else {
        None
    };
    let req = BatchRequest {
        profile_name: custom_name,
        roots: args.paths.clone(),
        recursive: !args.no_recursive,
        output_dir: args.output.clone(),
        policy: OptimizationPolicy {
            codecs: args.codecs.options(),
            ..args
                .batch
                .policy(profile, args.unsigned_copies || args.unsigned_in_place)
        },
        dry_run: args.dry_run,
        collision: if args.no_clobber_fail {
            CollisionPolicy::Fail
        } else {
            CollisionPolicy::Rename
        },
        workers: args.batch.workers(),
        in_place,
        filter: args.batch.filter(),
        unsigned_in_place: args.unsigned_in_place,
        name_pattern: args.name.clone(),
        operation: args.max_size.map_or(Operation::Optimize, |limit| {
            let target = profile.min_ssimulacra2().unwrap_or(95.0);
            Operation::Export(ExportOptions::optimize_to_fit(target, limit))
        }),
        ..Default::default()
    };
    run_reported(
        req,
        Report {
            command: "optimize",
            profile: profile.id(),
            json: args.json,
            jsonl: args.jsonl,
            dry_run: args.dry_run,
            batch: &args.batch,
            history: if args.no_history {
                None
            } else {
                open_history(l10n)
            },
            history_profile: profile,
        },
        l10n,
    )
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum PresetArg {
    Web,
    Email,
    OriginalSize,
    Custom,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum FormatArg {
    Jpeg,
    Png,
    Avif,
    Jxl,
    Webp,
    Heic,
    Gif,
    Tiff,
    Bmp,
    Ico,
    Icns,
    Auto,
}

#[derive(Args, Debug)]
struct ExportArgs {
    /// Files and/or folders.
    #[arg(required = true)]
    paths: Vec<PathBuf>,
    /// Output folder (required). Relative folder layout is preserved.
    #[arg(long, short)]
    output: PathBuf,
    /// Export preset: web (2560 px), email (1600 px), original-size or custom.
    #[arg(long, value_enum)]
    preset: Option<PresetArg>,
    /// Convert to a target format. Without this option, keep the source format.
    #[arg(long, value_enum)]
    format: Option<FormatArg>,
    /// Replace transparency with this colour, written #RRGGBB.
    #[arg(long, value_name = "COLOUR", value_parser = parse_colour, requires = "format")]
    background: Option<[u8; 3]>,
    /// Drop unrecognised data, such as private camera segments, instead of
    /// skipping the file.
    #[arg(long, requires = "format")]
    drop_unknown_metadata: bool,
    /// Require exact conversion, including GIF from an animated source.
    #[arg(long, requires = "format")]
    lossless: bool,
    /// Maximum width in pixels (0 = unlimited). Never upscales.
    #[arg(long)]
    max_width: Option<u32>,
    /// Maximum height in pixels (0 = unlimited). Never upscales.
    #[arg(long)]
    max_height: Option<u32>,
    /// Minimum SSIMULACRA2 of the encode against the resized image (50–100).
    #[arg(long, value_parser = parse_score)]
    min_score: Option<f64>,
    /// Built-in resize rules: web, email, full_hd, uhd_4k, max_12mp, square,
    /// portrait_4_5, wallpaper_16_9 or print_3_2. Other options refine them.
    #[arg(long, value_parser = parse_resize)]
    resize: Option<svelpix_core::ResizeRules>,
    /// Longest side in pixels (0 = unlimited). Never upscales.
    #[arg(long)]
    long_edge: Option<u32>,
    /// Pixel count limit in megapixels (0 = unlimited).
    #[arg(long, value_parser = parse_megapixels)]
    max_megapixels: Option<f64>,
    /// Centre-crop to an aspect ratio such as 1:1, 4:5 or 16:9.
    #[arg(long, value_parser = parse_aspect)]
    aspect: Option<svelpix_core::AspectRatio>,
    /// Apply --aspect and the size box as given instead of turning them with
    /// each photo's orientation.
    #[arg(long)]
    fixed_orientation: bool,
    /// Largest copy to write, such as 500KB or 2MB. The quality is lowered
    /// until the copy fits; the pixel size is not.
    #[arg(long, value_name = "SIZE", value_parser = parse_size)]
    max_size: Option<u64>,
    /// Suffix for the copies, such as -web, or their whole name when it has
    /// {name} or {phone_name} (IMG_20260714_183005). Also {date}, {time},
    /// {year}, {month}, {day}, {hour}, {minute}, {second}, {width}, {height},
    /// {size}, {folder}, {profile}, {quality}, {score}, {format},
    /// {original_format}, {camera}, {lens}, {iso}, {aperture} and {focal}.
    /// The extension is added.
    #[arg(long, value_name = "PATTERN", value_parser = parse_name, allow_hyphen_values = true)]
    name: Option<String>,
    /// Do not recurse into subfolders.
    #[arg(long)]
    no_recursive: bool,
    /// Evaluate in memory; write nothing.
    #[arg(long)]
    dry_run: bool,
    /// Print one versioned JSON document at the end.
    #[arg(long, conflicts_with = "jsonl")]
    json: bool,
    /// Stream JSON Lines: one result per file, then a summary line.
    #[arg(long)]
    jsonl: bool,
    #[command(flatten)]
    batch: BatchOpts,
}

fn parse_score(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if (50.0..=100.0).contains(&v) => Ok(v),
        _ => Err("expected a number from 50 to 100".into()),
    }
}

fn parse_colour(s: &str) -> Result<[u8; 3], String> {
    svelpix_core::parse_colour(s).ok_or_else(|| "expected a colour such as #FFFFFF".into())
}

/// `500KB`, `2 MB`, `1.5MiB` or a number of bytes.
fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (number, unit) = s.split_at(split);
    let unit = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "k" | "kb" => 1e3,
        "m" | "mb" => 1e6,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        _ => f64::NAN,
    };
    let bytes = number.parse::<f64>().unwrap_or(f64::NAN) * unit;
    // Files are limited to far less than this.
    if (1.0..=1e12).contains(&bytes) {
        Ok(bytes as u64)
    } else {
        Err("expected a size such as 500KB, 2MB or 1.5MiB".into())
    }
}

fn parse_name(s: &str) -> Result<String, String> {
    if naming::is_valid_pattern(s) {
        Ok(s.to_owned())
    } else {
        Err(format!(
            "expected a suffix or a file name with {{name}}, and no folder; placeholders: {}",
            naming::PLACEHOLDERS.join(" ")
        ))
    }
}

fn parse_resize(s: &str) -> Result<svelpix_core::ResizeRules, String> {
    svelpix_core::resize_preset(&s.replace('-', "_")).ok_or_else(|| {
        let ids: Vec<&str> = svelpix_core::RESIZE_PRESETS
            .iter()
            .map(|(id, _)| *id)
            .collect();
        format!("expected one of: {}", ids.join(", "))
    })
}

fn parse_megapixels(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
        _ => Err("expected a number of megapixels, 0 or more".into()),
    }
}

fn parse_aspect(s: &str) -> Result<svelpix_core::AspectRatio, String> {
    svelpix_core::AspectRatio::parse(s).ok_or_else(|| "expected a ratio such as 4:5".into())
}

fn cmd_export(args: &ExportArgs, l10n: &Localizer) -> ExitCode {
    if let Err(code) = args.batch.check(l10n) {
        return code;
    }
    let convert = args.format.is_some();
    let preset = match args.preset.unwrap_or(if convert {
        PresetArg::OriginalSize
    } else {
        PresetArg::Web
    }) {
        PresetArg::Web => ExportPreset::Web,
        PresetArg::Email => ExportPreset::Email,
        PresetArg::OriginalSize => ExportPreset::OriginalSize,
        PresetArg::Custom => ExportPreset::Custom,
    };
    let format = match args.format.unwrap_or(FormatArg::Jpeg) {
        FormatArg::Jpeg => ExportFormat::Jpeg,
        FormatArg::Png => ExportFormat::Png,
        FormatArg::Avif => ExportFormat::Avif,
        FormatArg::Jxl => ExportFormat::Jxl,
        FormatArg::Webp => ExportFormat::Webp,
        FormatArg::Heic => ExportFormat::Heic,
        FormatArg::Gif => ExportFormat::Gif,
        FormatArg::Tiff => ExportFormat::Tiff,
        FormatArg::Bmp => ExportFormat::Bmp,
        FormatArg::Ico => ExportFormat::Ico,
        FormatArg::Icns => ExportFormat::Icns,
        FormatArg::Auto => ExportFormat::Auto,
    };
    if !format.supported() {
        eprintln!(
            "{}",
            l10n.t_args(
                "cli-export-format-unsupported",
                &[("format", Arg::from(format.id()))]
            )
        );
        return ExitCode::from(EXIT_USAGE);
    }
    let defaults = preset.options();
    // Resize rules give the box unless --max-width/--max-height are set; a
    // preset's own box still applies when no rules are chosen.
    let mut rules = args.resize.unwrap_or_default();
    rules.long_edge = args.long_edge.unwrap_or(rules.long_edge);
    rules.max_megapixels = args.max_megapixels.unwrap_or(rules.max_megapixels);
    rules.aspect = args.aspect.or(rules.aspect);
    rules.fixed_orientation |= args.fixed_orientation;
    let (box_w, box_h) = if args.resize.is_some() {
        (0, 0)
    } else {
        (defaults.max_width, defaults.max_height)
    };
    let options = ExportOptions {
        preset,
        format,
        max_width: args.max_width.unwrap_or(box_w),
        max_height: args.max_height.unwrap_or(box_h),
        min_score: args.min_score.unwrap_or(defaults.min_score),
        rules,
        optimize_fallback: false,
        convert,
        lossless: args.lossless,
        background: args.background,
        drop_unknown_metadata: args.drop_unknown_metadata,
        always_convert: false,
        require_smaller: false,
        max_bytes: args.max_size,
        custom: None,
    };
    let req = BatchRequest {
        name_pattern: args.name.clone(),
        roots: args.paths.clone(),
        recursive: !args.no_recursive,
        output_dir: Some(args.output.clone()),
        profile_name: Some(preset.id().replace('_', "-")),
        policy: args.batch.policy(Profile::Balanced, false),
        dry_run: args.dry_run,
        collision: CollisionPolicy::Rename,
        workers: args.batch.workers(),
        operation: Operation::Export(options),
        filter: args.batch.filter(),
        ..Default::default()
    };
    run_reported(
        req,
        Report {
            command: "export",
            profile: preset.id(),
            json: args.json,
            jsonl: args.jsonl,
            dry_run: args.dry_run,
            batch: &args.batch,
            history: None,
            history_profile: Profile::Balanced,
        },
        l10n,
    )
}

/// Run a batch, print human or machine output, update history and the
/// optional CSV report.
fn run_reported(mut req: BatchRequest, mut rep: Report<'_>, l10n: &Localizer) -> ExitCode {
    if let Some((h, _)) = &rep.history
        && let Err(e) = req.load_known(h)
    {
        warn_history(l10n, &e.to_string());
    }
    let record = rep.history.is_some() && !rep.dry_run;
    let keep = rep.json || record || rep.batch.csv.is_some();
    let collected = Mutex::new(Vec::new());
    let stdout_lock = Mutex::new(());
    let control = BatchControl::default();
    let summary = run_batch(&req, &control, &|event| {
        let BatchEvent::Finished(r) = event else {
            return;
        };
        if rep.jsonl {
            let _g = stdout_lock.lock();
            print_json(&JsonlRecord {
                schema_version: RESULT_SCHEMA_VERSION,
                kind: "result",
                result: &r,
            });
        } else if !rep.json && !rep.batch.quiet {
            let _g = stdout_lock.lock();
            println!("{}", human_line(&r, l10n));
        }
        if keep && let Ok(mut v) = collected.lock() {
            v.push(*r);
        }
    });

    let mut results = collected.into_inner().unwrap_or_default();
    results.sort_by_key(|r| r.job_id);
    let mut failed_report = false;
    if let Some(csv) = &rep.batch.csv {
        let written = std::fs::File::create(csv).and_then(|f| {
            let mut w = std::io::BufWriter::new(f);
            svelpix_runtime::report::write_csv(&mut w, &results)?;
            w.flush()
        });
        if let Err(e) = written {
            eprintln!(
                "{}",
                l10n.t_args("cli-csv-failed", &[("error", Arg::from(e.to_string()))])
            );
            failed_report = true;
        }
    }
    if record && let Some((h, hs)) = rep.history.as_mut() {
        let now = unix_now();
        let ctx = RunContext {
            interface: "cli",
            profile: rep.history_profile,
            privacy_mode: hs.privacy_mode,
        };
        if let Err(e) = h
            .record(&ctx, &results, now)
            .and_then(|_| h.prune(hs.retention_days, now))
        {
            warn_history(l10n, &e.to_string());
        }
    }
    if rep.json || rep.jsonl {
        print_json(&OptimizeDoc {
            schema_version: RESULT_SCHEMA_VERSION,
            command: if rep.jsonl { "summary" } else { rep.command },
            dry_run: rep.dry_run,
            profile: rep.profile,
            summary: &summary,
            results: rep.json.then_some(results),
        });
    } else if rep.command == "export" {
        println!(
            "{}",
            l10n.t_args(
                "cli-export-summary",
                &[
                    ("processed", Arg::from(summary.processed)),
                    ("exported", Arg::from(summary.exported)),
                    ("skipped", Arg::from(summary.skipped + summary.cancelled)),
                    ("failed", Arg::from(summary.failed)),
                    (
                        "original",
                        Arg::from(l10n.bytes(summary.exported_original_bytes))
                    ),
                    (
                        "output",
                        Arg::from(l10n.bytes(summary.exported_output_bytes))
                    ),
                ],
            )
        );
    } else {
        println!(
            "{}",
            l10n.t_args(
                "cli-summary",
                &[
                    ("processed", Arg::from(summary.processed)),
                    ("optimized", Arg::from(summary.optimized)),
                    ("skipped", Arg::from(summary.skipped + summary.cancelled)),
                    ("failed", Arg::from(summary.failed)),
                ],
            )
        );
        if summary.optimized > 0 {
            let key = if rep.dry_run {
                "cli-would-save"
            } else {
                "cli-saved"
            };
            println!(
                "{}",
                l10n.t_args(
                    key,
                    &[
                        ("saved", Arg::from(l10n.bytes(summary.saved_bytes))),
                        ("original", Arg::from(l10n.bytes(summary.original_bytes))),
                        ("percent", Arg::from(l10n.percent(summary.savings_ratio()))),
                    ],
                )
            );
        }
    }
    if summary.failed > 0 || failed_report {
        ExitCode::from(EXIT_FAILURE)
    } else {
        ExitCode::SUCCESS
    }
}
pub(crate) fn warn_history(l10n: &Localizer, error: &str) {
    eprintln!(
        "{}",
        l10n.t_args("cli-history-unavailable", &[("error", Arg::from(error))])
    );
}

/// Open the local history when enabled in settings. Problems are reported on
/// stderr and never stop optimization.
pub(crate) fn open_history(l10n: &Localizer) -> Option<(History, HistorySettings)> {
    let store = SettingsStore::default_location()?;
    let (settings, _) = store.load();
    if !settings.history.enabled {
        return None;
    }
    match History::open(&store.history_path()) {
        Ok(h) => Some((h, settings.history)),
        Err(e) => {
            warn_history(l10n, &e.to_string());
            None
        }
    }
}

#[derive(Serialize)]
struct HistoryStatsDoc<'a> {
    schema_version: &'a str,
    command: &'a str,
    stats: &'a HistoryStats,
}

#[derive(Serialize)]
struct HistoryListDoc<'a> {
    schema_version: &'a str,
    command: &'a str,
    entries: &'a [HistoryEntry],
}

const MAX_HISTORY_LIST: usize = 10_000;

fn cmd_history(cmd: &HistoryCommand, l10n: &Localizer) -> ExitCode {
    let opened = SettingsStore::default_location()
        .ok_or_else(|| "no settings folder".to_owned())
        .and_then(|s| History::open(&s.history_path()).map_err(|e| e.to_string()));
    let history = match opened {
        Ok(h) => h,
        Err(e) => {
            warn_history(l10n, &e);
            return ExitCode::from(EXIT_FAILURE);
        }
    };
    let outcome =
        match cmd {
            HistoryCommand::Stats { json } => history.stats().map(|s| {
                if *json {
                    print_json(&HistoryStatsDoc {
                        schema_version: RESULT_SCHEMA_VERSION,
                        command: "history_stats",
                        stats: &s,
                    });
                } else if s.entries == 0 {
                    println!("{}", l10n.t("cli-history-empty"));
                } else {
                    println!(
                        "{}",
                        l10n.t_args(
                            "cli-history-stats",
                            &[
                                ("entries", Arg::from(s.entries)),
                                ("optimized", Arg::from(s.optimized)),
                                ("skipped", Arg::from(s.skipped + s.cancelled)),
                                ("failed", Arg::from(s.failed)),
                                ("saved", Arg::from(l10n.bytes(s.saved_bytes))),
                                ("original", Arg::from(l10n.bytes(s.original_bytes))),
                            ],
                        )
                    );
                }
            }),
            HistoryCommand::List { limit, json } => history
                .recent((*limit).min(MAX_HISTORY_LIST))
                .map(|entries| {
                    if *json {
                        print_json(&HistoryListDoc {
                            schema_version: RESULT_SCHEMA_VERSION,
                            command: "history_list",
                            entries: &entries,
                        });
                    } else if entries.is_empty() {
                        println!("{}", l10n.t("cli-history-empty"));
                    } else {
                        for e in &entries {
                            println!("{}", history_line(e, l10n));
                        }
                    }
                }),
            HistoryCommand::Clear => history.clear().map(|n| {
                println!(
                    "{}",
                    l10n.t_args("cli-history-cleared", &[("count", Arg::from(n as u64))])
                );
            }),
        };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            warn_history(l10n, &e.to_string());
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn history_line(e: &HistoryEntry, l10n: &Localizer) -> String {
    let status = l10n.t(e.status_key());
    // Privacy mode stores no paths; show a short fingerprint instead.
    let what = match (&e.source_path, &e.source_hash) {
        (Some(p), _) => display_path(Path::new(p)),
        (None, Some(h)) => format!("#{}", h.get(..12).unwrap_or(h)),
        (None, None) => "-".to_owned(),
    };
    let stamp = jiff::Timestamp::from_second(e.recorded_at).map_or_else(
        |_| iso_utc(e.recorded_at),
        |stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%dT%H:%M:%S%:z")
                .to_string()
        },
    );
    let mut line = format!("{stamp}  {status}  {what}");
    if let Some(r) = &e.reason {
        line.push_str(&format!("  [{r}]"));
    } else if let Some(after) = e.written_bytes() {
        line.push_str(&format!(
            "  {} → {}",
            l10n.bytes(e.original_bytes),
            l10n.bytes(after)
        ));
    }
    line
}
