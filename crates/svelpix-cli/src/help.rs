//! Localized `--help` output.
//!
//! clap's derive attributes hold the English source text. Before parsing, the
//! command tree is built and every description, argument help and section
//! heading is replaced by its Fluent message (`cli-help-*`), so `--help`
//! follows `--language` and the system language like the rest of the output.
//! clap's own parse errors stay in English (documented in `docs/CLI.md`).

use std::ffi::OsString;

use clap::Command;
use svelpix_i18n::Localizer;

/// Value of `--language` from the raw arguments (before clap parses them),
/// or `system`. Stops at `--`.
pub fn language_from_args(args: impl IntoIterator<Item = OsString>) -> String {
    let mut args = args.into_iter().skip(1);
    while let Some(arg) = args.next() {
        let Some(arg) = arg.to_str() else { continue };
        if arg == "--" {
            break;
        }
        if arg == "--language" {
            if let Some(v) = args.next().and_then(|v| v.into_string().ok()) {
                return v;
            }
            break;
        }
        if let Some(v) = arg.strip_prefix("--language=") {
            return v.to_owned();
        }
    }
    "system".to_owned()
}

/// Fluent key of a command description. `path` is the command path below the
/// binary, without `help` segments (the `help` subcommand repeats the tree).
fn command_key(path: &[String]) -> String {
    if path.is_empty() {
        "cli-help-about".to_owned()
    } else {
        format!("cli-help-{}", path.join("-"))
    }
}

/// Fluent key of an argument's help text. Options shared by several
/// commands (`#[command(flatten)]`) fall back to `cli-help-common-arg-<id>`
/// when the command has no specific message.
fn arg_key(path: &[String], id: &str, global: bool, l10n: &Localizer) -> String {
    match id {
        "help" => "cli-help-flag-help".to_owned(),
        "version" => "cli-help-flag-version".to_owned(),
        _ if global || path.is_empty() => format!("cli-help-arg-{id}"),
        _ => {
            let specific = format!("cli-help-{}-arg-{id}", path.join("-"));
            let common = format!("cli-help-common-arg-{id}");
            if !l10n.has_message(&specific) && l10n.has_message(&common) {
                common
            } else {
                specific
            }
        }
    }
}

/// Replace the help text of `cmd` and all its subcommands. `about` is the
/// root description (product name and tagline are composed by the caller).
pub fn localize(cmd: &mut Command, l10n: &Localizer, about: String) {
    cmd.build();
    localize_tree(cmd, l10n, &mut Vec::new());
    *cmd = std::mem::take(cmd).about(about);
}

fn localize_tree(cmd: &mut Command, l10n: &Localizer, path: &mut Vec<String>) {
    let name = cmd.get_name().to_owned();
    // Key path: ancestors below the binary plus this command, without `help`
    // segments (the `help` subcommand repeats the tree).
    let key_path: Vec<String> = if path.is_empty() {
        Vec::new()
    } else {
        path.iter()
            .skip(1)
            .chain(std::iter::once(&name))
            .filter(|p| *p != "help")
            .cloned()
            .collect()
    };
    // The root keeps the caller's about; every `help` shares one key.
    let about = if path.is_empty() {
        None
    } else if name == "help" {
        Some(l10n.t("cli-help-subcommand-help"))
    } else {
        Some(l10n.t(&command_key(&key_path)))
    };
    let usage = cmd.get_styles().get_usage();
    let template = format!(
        "{{before-help}}{{about-with-newline}}\n{}{}{} {{usage}}\n\n{{all-args}}{{after-help}}",
        usage.render(),
        l10n.t("cli-help-heading-usage"),
        usage.render_reset()
    );
    let arguments = l10n.t("cli-help-heading-arguments");
    let options = l10n.t("cli-help-heading-options");
    let mut out = std::mem::take(cmd)
        .help_template(template)
        .subcommand_help_heading(l10n.t("cli-help-heading-commands"))
        .subcommand_value_name(l10n.t("cli-help-value-command"))
        .long_about(None::<&'static str>)
        .mut_args(|arg| {
            let id = arg.get_id().as_str().to_owned();
            let key = arg_key(&key_path, &id, arg.is_global_set(), l10n);
            let heading = if arg.is_positional() {
                arguments.clone()
            } else {
                options.clone()
            };
            arg.help(l10n.t(&key))
                .long_help(None::<&'static str>)
                .help_heading(heading)
        });
    if let Some(about) = about {
        out = out.about(about);
    }
    *cmd = out;
    path.push(name);
    for sub in cmd.get_subcommands_mut() {
        localize_tree(sub, l10n, path);
    }
    path.pop();
}

#[cfg(test)]
mod tests {
    use super::*;
    use svelpix_i18n::SHIPPED_LOCALES;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn language_is_read_before_parsing() {
        assert_eq!(language_from_args(os(&["svelpix", "--help"])), "system");
        assert_eq!(
            language_from_args(os(&["svelpix", "--language", "pt-PT", "--help"])),
            "pt-PT"
        );
        assert_eq!(
            language_from_args(os(&["svelpix", "optimize", "--language=en", "-h"])),
            "en"
        );
        // After `--` everything is a path, even `--language`.
        assert_eq!(
            language_from_args(os(&["svelpix", "inspect", "--", "--language", "en"])),
            "system"
        );
    }

    fn render_all(cmd: &mut Command, out: &mut Vec<String>) {
        out.push(cmd.render_long_help().to_string());
        for sub in cmd.get_subcommands_mut() {
            render_all(sub, out);
        }
    }

    /// Every command, argument and heading has a message in every shipped
    /// locale (a missing one would show its raw `cli-help-*` key).
    #[test]
    fn help_has_no_raw_keys_in_any_locale() {
        for locale in SHIPPED_LOCALES {
            let l10n = Localizer::new(locale.tag, "App");
            let mut cmd = <crate::Cli as clap::CommandFactory>::command().bin_name("svelpix");
            localize(&mut cmd, &l10n, "about".to_owned());
            let mut pages = Vec::new();
            render_all(&mut cmd, &mut pages);
            assert!(pages.len() >= 10, "{}: {} pages", locale.tag, pages.len());
            for page in &pages {
                assert!(!page.contains("cli-help-"), "{}:\n{page}", locale.tag);
                assert!(
                    !page.contains("Usage:") || locale.tag == "en",
                    "{}:\n{page}",
                    locale.tag
                );
            }
        }
    }
}
