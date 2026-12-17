//! `update`: check GitHub for a newer release and, with `--yes`, download,
//! verify and install it (see `svelpix-update`).
use std::io::Write;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use svelpix_core::identity::{ENGINE_VERSION, identity};
use svelpix_i18n::{Arg, Localizer};
use svelpix_update::{
    Arch, Client, Error, InstallKind, Installed, Source, newer_releases, select_asset,
};

use crate::EXIT_FAILURE;

/// Localized text of an update error (the crate's own text is English).
fn error_text(e: &Error, l10n: &Localizer) -> String {
    let app = Arg::from(identity().display_name.as_str());
    match e {
        Error::Network(_) | Error::Response(_) => l10n.t("update-error-network"),
        Error::NoAsset | Error::Unsupported(_) => l10n.t("update-error-unsupported"),
        Error::NoChecksum | Error::ChecksumMismatch => l10n.t("update-error-checksum"),
        Error::Cancelled => l10n.t("update-cancelled"),
        Error::NotWritable(path) => l10n.t_args(
            "update-error-not-writable",
            &[
                ("path", Arg::from(path.display().to_string())),
                ("app", app),
            ],
        ),
        Error::NoElevation => l10n.t("update-error-elevation"),
        Error::InstallFailed(detail) => l10n.t_args(
            "update-error-install",
            &[("detail", Arg::from(detail.clone()))],
        ),
        Error::Io(err) => l10n.t_args(
            "update-error-install",
            &[("detail", Arg::from(err.to_string()))],
        ),
    }
    .to_string()
}

fn fail(e: &Error, l10n: &Localizer) -> ExitCode {
    eprintln!(
        "{}",
        l10n.t_args(
            "cli-update-failed",
            &[("error", Arg::from(error_text(e, l10n)))]
        )
    );
    ExitCode::from(EXIT_FAILURE)
}

pub(crate) fn run(check_only: bool, yes: bool, prereleases: bool, l10n: &Localizer) -> ExitCode {
    let id = identity();
    let app = || Arg::from(id.display_name.as_str());
    let Some(source) = Source::of_product() else {
        return fail(&Error::Unsupported("no repository"), l10n);
    };
    let client = Client::new(source);
    let releases = match client.releases() {
        Ok(r) => r,
        Err(e) => return fail(&e, l10n),
    };
    let current =
        semver::Version::parse(ENGINE_VERSION).unwrap_or_else(|_| semver::Version::new(0, 0, 0));
    let newer = newer_releases(&releases, &current, prereleases);
    let Some(latest) = newer.first() else {
        println!(
            "{}",
            l10n.t_args(
                "cli-update-up-to-date",
                &[("app", app()), ("version", Arg::from(ENGINE_VERSION))]
            )
        );
        return ExitCode::SUCCESS;
    };
    println!(
        "{}",
        l10n.t_args(
            "cli-update-available",
            &[
                ("app", app()),
                ("version", Arg::from(latest.version.to_string())),
                ("current", Arg::from(ENGINE_VERSION)),
                ("url", Arg::from(latest.url.as_str())),
            ],
        )
    );
    if check_only {
        return ExitCode::SUCCESS;
    }
    let kind = InstallKind::detect(&id.slug);
    let Some(asset) = Arch::current().and_then(|arch| select_asset(latest, &id.slug, &kind, arch))
    else {
        println!("{}", l10n.t("update-error-unsupported"));
        return ExitCode::SUCCESS;
    };
    if !yes {
        println!("{}", l10n.t("cli-update-needs-yes"));
        return ExitCode::SUCCESS;
    }
    eprintln!(
        "{}",
        l10n.t_args(
            "cli-update-downloading",
            &[
                ("name", Arg::from(asset.name.as_str())),
                ("size", Arg::from(l10n.bytes(asset.size)))
            ],
        )
    );
    let mut last = 0;
    let downloaded = client.download(
        latest,
        asset,
        &mut |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(100);
            if percent >= last + 10 || done == total {
                last = percent;
                eprint!("\r{percent:>3}%");
                let _ = std::io::stderr().flush();
            }
        },
        &AtomicBool::new(false),
    );
    eprintln!();
    let downloaded = match downloaded {
        Ok(d) => d,
        Err(e) => return fail(&e, l10n),
    };
    match svelpix_update::install(&downloaded, &kind, None) {
        Ok(Installed::AfterExit) => {
            println!("{}", l10n.t("cli-update-after-exit"));
            ExitCode::SUCCESS
        }
        Ok(Installed::Finished) => {
            println!(
                "{}",
                l10n.t_args(
                    "cli-update-installed",
                    &[
                        ("app", app()),
                        ("version", Arg::from(latest.version.to_string()))
                    ],
                )
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            downloaded.discard();
            fail(&e, l10n)
        }
    }
}
