//! Watchdog for a media load that libVLC accepted but has not opened yet.
//!
//! Ported from the MAINE tree (player-core load_watchdog.rs) verbatim, with
//! `new` made `const` so the 2HY app can hold the watchdog in a `static`
//! Mutex (the repo's AB_LOOP pattern) instead of threading an Arc.
//!
//! libVLC reports a missing or unreadable *local* input only through its own
//! log: no media-player event fires, and without a watchdog the canvas stays
//! black on an "Opening" screen forever. The watchdog bounds that window —
//! but only for inputs that should open quickly. A network stream buffers for
//! as long as the host needs, and a capture device (`dshow://`) starts when
//! the hardware is ready, so both are exempt.
//!
//! The clock is restarted every time a new load is accepted. Restarting on
//! accept (instead of lazily on the first timeout check) is the point of this
//! type: a load issued seconds after an earlier one could be falsely failed
//! with the earlier load's elapsed time — and then actually start playing
//! with no `LoadSucceeded` left to report. Centralising the state here makes
//! the restart impossible to forget, drops the per-tick `is_file()` syscall
//! the old filter needed, and removes the old re-arming when that syscall
//! flapped.

use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How long a local load may stay unopened before the UI is told it failed.
pub const LOCAL_LOAD_TIMEOUT: Duration = Duration::from_secs(15);

/// A load libVLC accepted (`play()` returned) but has not opened yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLoad {
    pub path: PathBuf,
    pub title: String,
}

impl PendingLoad {
    pub fn new(path: PathBuf, title: impl Into<String>) -> Self {
        Self {
            path,
            title: title.into(),
        }
    }

    /// `false` for inputs that may legitimately take longer than a local file:
    /// anything addressed through a real URI scheme (`http://`, `rtsp://`,
    /// `dshow://`, `mms://`, …). A scheme must be at least two characters and
    /// scheme-only: `C://foo` is a Windows drive-root spelling of a *local*
    /// path and stays monitored, while `C:\foo://x` cannot be a real file.
    pub fn monitored(&self) -> bool {
        let text = self.path.to_string_lossy();
        let Some(colon) = text.find("://") else {
            return true;
        };
        let scheme = &text[..colon];
        if scheme.len() < 2 {
            return true;
        }
        let is_scheme = scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        // A real scheme means protocol addressing (exempt); anything else
        // before "://" is a local path spelling and stays monitored.
        !is_scheme
    }
}

/// State for at most one accepted-but-unopened load.
///
/// Invariant: `started.is_some() == pending.is_some()` — both are set by
/// [`accept`](Self::accept) and cleared together by [`take`](Self::take),
/// [`clear`](Self::clear), and [`check_timeout`](Self::check_timeout).
#[derive(Debug)]
pub struct LoadWatchdog {
    timeout: Duration,
    pending: Option<PendingLoad>,
    /// When the current pending load was accepted; `None` while idle.
    started: Option<Instant>,
}

impl LoadWatchdog {
    pub const fn new(timeout: Duration) -> Self {
        Self {
            timeout,
            pending: None,
            started: None,
        }
    }

    /// Registers a freshly accepted load. Any previous pending load is
    /// replaced *and* its elapsed time is discarded: the new load gets a
    /// full timeout of its own.
    pub fn accept(&mut self, load: PendingLoad, now: Instant) {
        self.pending = Some(load);
        self.started = Some(now);
    }

    /// The load libVLC just opened (`Opening`) or rejected with an event
    /// (`EncounteredError`). Clears the timer with it.
    pub fn take(&mut self) -> Option<PendingLoad> {
        self.started = None;
        self.pending.take()
    }

    /// The load failed before libVLC could accept it (e.g. the path does not
    /// exist). Clears the timer with the pending load.
    pub fn clear(&mut self) {
        self.started = None;
        self.pending = None;
    }

    pub fn pending(&self) -> Option<&PendingLoad> {
        self.pending.as_ref()
    }

    /// Fails the pending load when it has stayed unopened past the timeout.
    ///
    /// Returns the load to report as failed and clears the state; `None`
    /// while there is nothing pending, the load is exempt from the timeout,
    /// or the timeout has not elapsed yet.
    pub fn check_timeout(&mut self, now: Instant) -> Option<PendingLoad> {
        let expired = match (&self.pending, self.started) {
            (Some(load), Some(started)) => {
                load.monitored() && now.saturating_duration_since(started) >= self.timeout
            }
            _ => false,
        };
        if expired {
            self.take()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(path: &str) -> PendingLoad {
        PendingLoad::new(PathBuf::from(path), "T")
    }

    #[test]
    fn accept_gives_every_new_load_a_full_timeout() {
        // The regression: a second load accepted before the first one timed
        // out inherited the first load's elapsed time and was failed early,
        // so the file then played with no LoadSucceeded ever reported.
        let mut wd = LoadWatchdog::new(Duration::from_millis(30));
        wd.accept(load(r"C:\a.mp4"), Instant::now());
        std::thread::sleep(Duration::from_millis(40));
        // The stale first load does time out…
        assert_eq!(
            wd.check_timeout(Instant::now()).map(|l| l.path),
            Some(PathBuf::from(r"C:\a.mp4"))
        );
        // …but a load accepted *after* those 40 ms starts its own clock.
        wd.accept(load(r"C:\b.mp4"), Instant::now());
        assert!(
            wd.check_timeout(Instant::now()).is_none(),
            "a fresh load must not inherit the previous load's elapsed time"
        );
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(
            wd.check_timeout(Instant::now()).map(|l| l.path),
            Some(PathBuf::from(r"C:\b.mp4"))
        );
    }

    #[test]
    fn protocol_inputs_are_exempt_but_still_delivered() {
        let mut wd = LoadWatchdog::new(Duration::from_millis(5));
        wd.accept(load("dshow://"), Instant::now());
        std::thread::sleep(Duration::from_millis(20));
        // Capture devices start when the hardware is ready: no false failure…
        assert!(wd.check_timeout(Instant::now()).is_none());
        // …and Opening still reports the load.
        assert_eq!(wd.take().map(|l| l.path), Some(PathBuf::from("dshow://")));
    }

    #[test]
    fn take_and_clear_reset_the_state() {
        let mut wd = LoadWatchdog::new(Duration::from_millis(5));
        wd.accept(load(r"C:\a.mp4"), Instant::now());
        assert!(wd.pending().is_some());
        assert_eq!(wd.take().map(|l| l.path), Some(PathBuf::from(r"C:\a.mp4")));
        assert!(wd.pending().is_none());
        assert!(wd.check_timeout(Instant::now()).is_none());

        wd.accept(load(r"C:\b.mp4"), Instant::now());
        wd.clear();
        assert!(wd.pending().is_none());
        assert!(wd.check_timeout(Instant::now()).is_none());
    }

    #[test]
    fn an_unexpired_local_load_is_kept_pending() {
        let mut wd = LoadWatchdog::new(Duration::from_secs(15));
        wd.accept(load(r"C:\a.mp4"), Instant::now());
        assert!(wd.check_timeout(Instant::now()).is_none());
        assert!(wd.pending().is_some(), "an unexpired load stays pending");
    }

    #[test]
    fn monitoring_classifies_schemes_and_local_paths() {
        assert!(load(r"C:\Videos\a.mkv").monitored());
        assert!(load(r"\\nas\media\a.mkv").monitored());
        // Drive-root spellings collapse to local paths: still monitored.
        assert!(load(r"C://Videos/a.mkv").monitored());
        assert!(load(r"C:\foo://x").monitored());
        assert!(!load("https://example.com/a.mkv").monitored());
        assert!(!load("http://example.com/a.mkv").monitored());
        assert!(!load("rtsp://example.com/a").monitored());
        assert!(!load("mms://example.com/a").monitored());
        assert!(!load("dshow://").monitored());
    }
}
