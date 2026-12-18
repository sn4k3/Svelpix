//! Minimal stderr logger for GPUI's and our `log` records.
//!
//! Without a logger, GPUI's messages (chosen GPU, renderer and window errors)
//! are dropped. `SVELPIX_LOG` (or `RUST_LOG`) sets the level: `error`, `warn`
//! (default), `info`, `debug`, `trace` or `off`.

use std::io::Write as _;

use log::{LevelFilter, Log, Metadata, Record};

struct StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            // A closed stderr (GUI launch on Windows) is not an error.
            let _ = writeln!(
                std::io::stderr().lock(),
                "[{} {}] {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

fn level(value: Option<&str>) -> LevelFilter {
    value
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(LevelFilter::Warn)
}

/// Install the logger once, at start-up.
pub fn init() {
    let value = std::env::var("SVELPIX_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok();
    if log::set_logger(&StderrLogger).is_ok() {
        log::set_max_level(level(value.as_deref()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_defaults_to_warn_and_reads_names() {
        assert_eq!(level(None), LevelFilter::Warn);
        assert_eq!(level(Some("nonsense")), LevelFilter::Warn);
        assert_eq!(level(Some("info")), LevelFilter::Info);
        assert_eq!(level(Some(" OFF ")), LevelFilter::Off);
    }
}
