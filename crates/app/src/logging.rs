//! File-backed logger for the whole app.
//!
//! VFM is a GUI binary: on a release build stderr is usually invisible, so a message that
//! only goes to the console is lost. Every record is therefore mirrored into `vfm.log` in
//! the data directory once that directory is known, and still printed to stderr so a
//! terminal run keeps working.
//!
//! Deliberately dependency-free beyond the `log` facade: the app only needs "append a
//! timestamped line to one file", and a full logging framework would be more code to keep
//! current than this module.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use log::{LevelFilter, Log, Metadata, Record};

struct FileLogger {
    file: Mutex<Option<File>>,
    path: Mutex<Option<PathBuf>>,
}

static LOGGER: FileLogger = FileLogger {
    file: Mutex::new(None),
    path: Mutex::new(None),
};

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "[{}] {:<5} {}: {}\n",
            utc_timestamp(),
            record.level(),
            record.target(),
            record.args()
        );
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                // Flushed per line: a crash must not lose the last messages.
                let _ = file.write_all(line.as_bytes());
                let _ = file.flush();
            }
        }
        // Keep the console contract the CLI modes rely on: results on stdout,
        // diagnostics on stderr.
        match record.level() {
            log::Level::Error | log::Level::Warn => eprint!("{line}"),
            _ => print!("{line}"),
        }
    }

    fn flush(&self) {
        if let Ok(mut guard) = self.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = file.flush();
            }
        }
    }
}

/// Install the logger. Idempotent; call once before anything logs.
pub fn init() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(if cfg!(debug_assertions) {
                LevelFilter::Debug
            } else {
                LevelFilter::Info
            });
        }
    });
}

/// Mirror the log into `<dir>/vfm.log`. Call once the data directory exists.
///
/// A failure is reported on stderr and does not stop the app: a read-only install
/// directory must not prevent playback.
pub fn attach_file(dir: &Path) {
    let path = dir.join("vfm.log");
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => {
            *LOGGER.file.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
            *LOGGER.path.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
        }
        Err(error) => eprintln!("VFM cannot open its log file {}: {error}", path.display()),
    }
}

/// Where the log is being written, if a file was attached.
pub fn log_path() -> Option<PathBuf> {
    LOGGER.path.lock().ok().and_then(|guard| guard.clone())
}

/// `YYYY-MM-DD HH:MM:SS` in UTC, without pulling in a date/time crate.
fn utc_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates_match_known_days() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        // Day 20_790 is 2026-12-03, the day this module was written.
        assert_eq!(civil_from_days(20_790), (2026, 12, 3));
        // Consecutive days advance by exactly one day, across a month boundary.
        assert_eq!(civil_from_days(20_791), (2026, 12, 4));
    }

    #[test]
    fn timestamp_has_a_sortable_shape() {
        let stamp = utc_timestamp();
        assert_eq!(stamp.len(), 19, "{stamp}");
        assert_eq!(&stamp[4..5], "-");
        assert_eq!(&stamp[10..11], " ");
        assert_eq!(&stamp[13..14], ":");
    }
}
