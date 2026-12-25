//! `validate`, `benchmark` and `watch` commands.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::Args;
use serde::Serialize;
use svelpix_core::optimize::{CheckStatus, EngineInfo};
use svelpix_core::{OptimizationPolicy, Profile, RESULT_SCHEMA_VERSION, validate};
use svelpix_i18n::{Arg, Localizer};
use svelpix_runtime::history::unix_now;
use svelpix_runtime::watch::{WatchConfig, watch};
use svelpix_runtime::{
    BatchControl, BatchEvent, BatchRequest, CollisionPolicy, FileResult, RunContext, run_batch,
};

use crate::{
    BatchOpts, CodecOpts, EXIT_FAILURE, EXIT_USAGE, EXIT_VALIDATION, FormatOpts, ProfileArg,
    display_path, human_line, open_history, print_json, warn_history,
};

#[derive(Args, Debug)]
pub struct ValidateArgs {
    #[command(flatten)]
    formats: FormatOpts,
    /// Validate PNG output with removable metadata stripped.
    #[arg(long)]
    strip_metadata: bool,
    /// Original file.
    pub original: PathBuf,
    /// Candidate to compare with the original.
    pub candidate: PathBuf,
    /// Profile whose thresholds apply.
    #[arg(long, value_enum, default_value = "balanced")]
    pub profile: ProfileArg,
    /// Accept a candidate without the camera's C2PA credentials.
    #[arg(long)]
    pub unsigned_copies: bool,
    /// Print versioned JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Serialize)]
struct ValidateDoc<'a> {
    schema_version: &'static str,
    command: &'static str,
    engine: EngineInfo,
    result: &'a svelpix_core::ValidationOutcome,
}

fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > max {
        return Err(svelpix_core::ReasonCode::ResourceLimit.code().to_owned());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

pub fn cmd_validate(args: &ValidateArgs, l10n: &Localizer) -> ExitCode {
    let policy = OptimizationPolicy {
        formats: args.formats.enabled(),
        strip_metadata: args.strip_metadata,
        profile: Profile::from(args.profile),
        unsigned_copies: args.unsigned_copies,
        ..Default::default()
    };
    let max = policy.limits.max_file_bytes;
    let (original, candidate) = match (
        read_limited(&args.original, max),
        read_limited(&args.candidate, max),
    ) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!(
                "{}",
                l10n.t_args("cli-validate-read-failed", &[("error", Arg::from(e))])
            );
            return ExitCode::from(EXIT_FAILURE);
        }
    };
    let outcome = validate(&original, &candidate, &policy);
    if args.json {
        print_json(&ValidateDoc {
            schema_version: RESULT_SCHEMA_VERSION,
            command: "validate",
            engine: EngineInfo::current(),
            result: &outcome,
        });
    } else {
        println!(
            "{} → {}",
            display_path(&args.original),
            display_path(&args.candidate)
        );
        for c in &outcome.report.checks {
            let key = match c.status {
                CheckStatus::Passed => "cli-check-passed",
                CheckStatus::Failed => "cli-check-failed",
                CheckStatus::NotApplicable => "cli-check-not-applicable",
                CheckStatus::NotEvaluated => "cli-check-not-evaluated",
            };
            match &c.detail {
                Some(d) => println!("  {} {}: {d}", l10n.t(key), c.id),
                None => println!("  {} {}", l10n.t(key), c.id),
            }
        }
        if let Some(m) = &outcome.secondary_metric {
            println!(
                "  {}",
                l10n.t_args(
                    "cli-validate-secondary",
                    &[
                        ("metric", Arg::from(m.id)),
                        ("value", Arg::from(format!("{:.3}", m.value))),
                    ]
                )
            );
        }
        if outcome.passed {
            println!("{}", l10n.t("cli-validate-passed"));
        } else {
            let reason = outcome
                .reason
                .map(|r| format!("{} [{}]", l10n.t(&r.l10n_key()), r.code()))
                .unwrap_or_default();
            println!(
                "{}",
                l10n.t_args("cli-validate-failed", &[("reason", Arg::from(reason))])
            );
        }
    }
    if outcome.passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_VALIDATION)
    }
}

#[derive(Args, Debug)]
pub struct BenchmarkArgs {
    /// Folder or files to measure (never modified).
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Folder for benchmark.json and benchmark.csv.
    #[arg(long, short)]
    pub output: PathBuf,
    /// Profile to measure.
    #[arg(long, value_enum, default_value = "balanced")]
    pub profile: ProfileArg,
    #[command(flatten)]
    pub batch: BatchOpts,
    #[command(flatten)]
    pub codecs: CodecOpts,
}

#[derive(Serialize)]
struct Environment {
    os: &'static str,
    arch: &'static str,
    logical_cpus: usize,
    workers: usize,
    engine: EngineInfo,
}

#[derive(Serialize)]
struct BenchmarkDoc<'a> {
    schema_version: &'static str,
    command: &'static str,
    profile: &'static str,
    /// UTC, ISO 8601.
    started_at: String,
    environment: Environment,
    summary: &'a svelpix_runtime::BatchSummary,
    files_per_minute: f64,
    /// Peak memory is not measured by this command; see docs/BENCHMARKS.md.
    peak_memory_bytes: Option<u64>,
    results: &'a [FileResult],
}

/// Dry-run batch over a corpus: measures savings, scores and time, writes
/// only the two report files, never images.
pub fn cmd_benchmark(args: &BenchmarkArgs, l10n: &Localizer) -> ExitCode {
    if let Err(code) = args.batch.check(l10n) {
        return code;
    }
    if let Err(e) = std::fs::create_dir_all(&args.output) {
        eprintln!("error: {e}");
        return ExitCode::from(EXIT_FAILURE);
    }
    let profile = Profile::from(args.profile);
    let workers = args.batch.workers();
    let req = BatchRequest {
        roots: args.paths.clone(),
        recursive: true,
        output_dir: None,
        policy: OptimizationPolicy {
            codecs: args.codecs.options(),
            ..args.batch.policy(profile, false)
        },
        dry_run: true,
        collision: CollisionPolicy::Fail,
        workers,
        filter: args.batch.filter(),
        ..Default::default()
    };
    let started_at = svelpix_runtime::history::iso_utc(unix_now());
    let results = Mutex::new(Vec::new());
    let summary = run_batch(&req, &BatchControl::default(), &|e| {
        if let BatchEvent::Finished(r) = e {
            if !args.batch.quiet {
                eprintln!("{}", human_line(&r, l10n));
            }
            if let Ok(mut v) = results.lock() {
                v.push(*r);
            }
        }
    });
    let mut results = results.into_inner().unwrap_or_default();
    results.sort_by_key(|r| r.job_id);
    let minutes = summary.duration_ms as f64 / 60_000.0;
    let doc = BenchmarkDoc {
        schema_version: RESULT_SCHEMA_VERSION,
        command: "benchmark",
        profile: profile.id(),
        started_at,
        environment: Environment {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            logical_cpus: std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
            workers,
            engine: EngineInfo::current(),
        },
        summary: &summary,
        files_per_minute: if minutes > 0.0 {
            summary.processed as f64 / minutes
        } else {
            0.0
        },
        peak_memory_bytes: None,
        results: &results,
    };
    let json = args.output.join("benchmark.json");
    let csv = args.output.join("benchmark.csv");
    let written = serde_json::to_vec_pretty(&doc)
        .map_err(std::io::Error::other)
        .and_then(|bytes| std::fs::write(&json, bytes))
        .and_then(|()| {
            let mut f = std::io::BufWriter::new(std::fs::File::create(&csv)?);
            svelpix_runtime::report::write_csv(&mut f, &results)
        });
    if let Err(e) = written {
        eprintln!("error: {e}");
        return ExitCode::from(EXIT_FAILURE);
    }
    println!(
        "{}",
        l10n.t_args(
            "cli-benchmark-done",
            &[
                ("count", Arg::from(summary.processed)),
                ("saved", Arg::from(l10n.bytes(summary.saved_bytes))),
                ("original", Arg::from(l10n.bytes(summary.original_bytes))),
                ("rate", Arg::from(format!("{:.1}", doc.files_per_minute))),
                ("path", Arg::from(display_path(&json))),
            ]
        )
    );
    if summary.failed > 0 {
        ExitCode::from(EXIT_FAILURE)
    } else {
        ExitCode::SUCCESS
    }
}

#[derive(Args, Debug)]
pub struct WatchArgs {
    /// Folders to watch.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Output folder for optimized copies (never in place).
    #[arg(long, short)]
    pub output: PathBuf,
    /// Optimization profile.
    #[arg(long, value_enum, default_value = "balanced")]
    pub profile: ProfileArg,
    /// Do not watch subfolders.
    #[arg(long)]
    pub no_recursive: bool,
    /// Milliseconds a file must stay unchanged before it is optimized.
    #[arg(long, default_value_t = 2000, value_parser = clap::value_parser!(u64).range(200..=600_000))]
    pub settle_ms: u64,
    /// Also optimize files already in the folders when watching starts.
    #[arg(long)]
    pub initial_scan: bool,
    /// Stop after this many seconds (0 = until interrupted).
    #[arg(long, default_value_t = 0)]
    pub stop_after_secs: u64,
    /// Print JSON Lines (one result per file).
    #[arg(long)]
    pub jsonl: bool,
    #[command(flatten)]
    pub batch: BatchOpts,
    #[command(flatten)]
    pub codecs: CodecOpts,
}

#[derive(Serialize)]
struct WatchRecord<'a> {
    schema_version: &'static str,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(flatten)]
    result: &'a FileResult,
}

pub fn cmd_watch(args: &WatchArgs, l10n: &Localizer) -> ExitCode {
    if let Err(code) = args.batch.check(l10n) {
        return code;
    }
    if let Err(e) = std::fs::create_dir_all(&args.output) {
        eprintln!("error: {e}");
        return ExitCode::from(EXIT_FAILURE);
    }
    let output =
        svelpix_runtime::paths::resolve(&args.output).unwrap_or_else(|_| args.output.clone());
    let profile = Profile::from(args.profile);
    let mut history = open_history(l10n);
    // Restart recovery: sources handled in earlier runs are not repeated.
    let mut processed = history
        .as_ref()
        .and_then(|(h, _)| h.processed_sources().ok())
        .unwrap_or_default();
    let known = history
        .as_ref()
        .and_then(|(h, _)| h.known_outputs().ok())
        .unwrap_or_default();
    // Let the new run consider earlier copies even if watch previously skipped them.
    if args.batch.reoptimize_copies {
        processed.retain(|hash| !known.contains_key(hash));
    }
    let mut known = Arc::new(known);
    let known_sources = history
        .as_ref()
        .filter(|_| args.batch.reoptimize_copies)
        .and_then(|(h, _)| h.known_sources().ok())
        .unwrap_or_default();
    let known_sources = Arc::new(known_sources);
    let cfg = WatchConfig {
        roots: args.paths.clone(),
        recursive: !args.no_recursive,
        exclude: vec![output.clone()],
        settle: Duration::from_millis(args.settle_ms),
        initial_scan: args.initial_scan,
    };
    let stop = AtomicBool::new(false);
    let deadline = (args.stop_after_secs > 0)
        .then(|| Instant::now() + Duration::from_secs(args.stop_after_secs));
    eprintln!(
        "{}",
        l10n.t_args(
            "cli-watch-started",
            &[
                ("count", Arg::from(args.paths.len())),
                ("output", Arg::from(display_path(&output))),
            ]
        )
    );
    let mut failed = false;
    let control = BatchControl::default();
    let result = std::thread::scope(|s| {
        if let Some(deadline) = deadline {
            let stop = &stop;
            s.spawn(move || {
                while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                stop.store(true, Ordering::Relaxed);
            });
        }
        let r = watch(&cfg, &stop, |files| {
            let files: Vec<_> = files
                .into_iter()
                .filter(|f| {
                    std::fs::read(&f.path)
                        .is_ok_and(|d| !processed.contains(&blake3::hash(&d).to_hex().to_string()))
                })
                .collect();
            if files.is_empty() {
                return;
            }
            let req = BatchRequest {
                files,
                recursive: true,
                output_dir: Some(output.clone()),
                policy: OptimizationPolicy {
                    codecs: args.codecs.options(),
                    ..args.batch.policy(profile, false)
                },
                collision: CollisionPolicy::Rename,
                workers: args.batch.workers(),
                known_outputs: Arc::clone(&known),
                known_sources: Arc::clone(&known_sources),
                filter: args.batch.filter(),
                ..Default::default()
            };
            let results = Mutex::new(Vec::new());
            run_batch(&req, &control, &|e| {
                if let BatchEvent::Finished(r) = e {
                    if args.jsonl {
                        print_json(&WatchRecord {
                            schema_version: RESULT_SCHEMA_VERSION,
                            kind: "result",
                            result: &r,
                        });
                    } else if !args.batch.quiet {
                        println!("{}", human_line(&r, l10n));
                    }
                    if let Ok(mut v) = results.lock() {
                        v.push(*r);
                    }
                }
            });
            let results = results.into_inner().unwrap_or_default();
            failed |= results
                .iter()
                .any(|r| r.status == svelpix_runtime::FileStatus::Failed);
            for r in &results {
                if let Some(h) = &r.source_hash
                    && matches!(
                        r.status,
                        svelpix_runtime::FileStatus::Optimized
                            | svelpix_runtime::FileStatus::Skipped
                    )
                {
                    processed.insert(h.clone());
                }
                if args.batch.reoptimize_copies
                    && r.status == svelpix_runtime::FileStatus::Optimized
                    && let Some(hash) = &r.output_hash
                {
                    let recorded = r.compression_record(profile);
                    let previous = Arc::make_mut(&mut known)
                        .entry(hash.clone())
                        .or_insert_with(|| recorded.clone());
                    if svelpix_core::optimize::is_stronger_record(&recorded, previous) {
                        *previous = recorded;
                    }
                }
            }
            if let Some((h, hs)) = history.as_mut() {
                let ctx = RunContext {
                    interface: "cli",
                    profile,
                    privacy_mode: hs.privacy_mode,
                };
                if let Err(e) = h.record(&ctx, &results, unix_now()) {
                    warn_history(l10n, &e.to_string());
                }
            }
        });
        stop.store(true, Ordering::Relaxed);
        r
    });
    match result {
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(EXIT_USAGE)
        }
        Ok(()) if failed => ExitCode::from(EXIT_FAILURE),
        Ok(()) => ExitCode::SUCCESS,
    }
}
