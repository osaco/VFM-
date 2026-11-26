//! Pure pointer and chrome-visibility decisions.
//!
//! The Slint surface owns the timers and the hit areas, but the *rules* live here so they
//! can be unit-tested: which gesture a double-click means, and when the control chrome is
//! allowed to fade out. The UI calls these through `pure callback`s, so the tested code is
//! the code that actually runs.

/// Gesture produced by a double-click in the video area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoubleClickZone {
    /// Left third: seek backwards.
    Back,
    /// Middle third: toggle fullscreen.
    Toggle,
    /// Right third: seek forwards.
    Forward,
}

impl DoubleClickZone {
    /// Classify a double-click by its horizontal position.
    ///
    /// `ratio` is the pointer position divided by the surface width, clamped to `0..=1`.
    /// A zero, negative or non-finite width has no meaningful thirds, so it toggles.
    pub fn from_ratio(ratio: f32) -> Self {
        if !ratio.is_finite() {
            return Self::Toggle;
        }
        if ratio < 1.0 / 3.0 {
            Self::Back
        } else if ratio > 2.0 / 3.0 {
            Self::Forward
        } else {
            Self::Toggle
        }
    }

    /// Position of the gesture as the integer the UI consumes (0 back, 1 toggle, 2 forward).
    pub fn code(self) -> i32 {
        match self {
            Self::Back => 0,
            Self::Toggle => 1,
            Self::Forward => 2,
        }
    }
}

/// Inputs that decide whether the chrome may fade out on idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChromeIdle {
    /// A menu, popover or the sidebar is open.
    pub pinned: bool,
    /// The pointer is over the title bar or the control strip.
    pub over_chrome: bool,
    /// Playback is running.
    pub playing: bool,
    /// The window is fullscreen.
    pub fullscreen: bool,
}

impl ChromeIdle {
    /// Hide only when nothing holds the chrome open and the user is watching something.
    ///
    /// A paused windowed player keeps its controls: hiding them would leave no visible way
    /// to resume. Fullscreen still hides while paused, which is what VLC and mpv do.
    pub fn should_hide(self) -> bool {
        if self.pinned || self.over_chrome {
            return false;
        }
        self.playing || self.fullscreen
    }
}

/// Seek step in seconds for the double-click zones.
pub const DOUBLE_CLICK_SEEK_SECONDS: i32 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_thirds_are_split_at_one_and_two_thirds() {
        assert_eq!(DoubleClickZone::from_ratio(0.0), DoubleClickZone::Back);
        assert_eq!(DoubleClickZone::from_ratio(0.33), DoubleClickZone::Back);
        assert_eq!(DoubleClickZone::from_ratio(0.34), DoubleClickZone::Toggle);
        assert_eq!(DoubleClickZone::from_ratio(0.5), DoubleClickZone::Toggle);
        assert_eq!(DoubleClickZone::from_ratio(0.66), DoubleClickZone::Toggle);
        assert_eq!(DoubleClickZone::from_ratio(0.67), DoubleClickZone::Forward);
        assert_eq!(DoubleClickZone::from_ratio(1.0), DoubleClickZone::Forward);
    }

    #[test]
    fn double_click_without_a_surface_toggles() {
        assert_eq!(
            DoubleClickZone::from_ratio(f32::NAN),
            DoubleClickZone::Toggle
        );
        assert_eq!(
            DoubleClickZone::from_ratio(f32::INFINITY),
            DoubleClickZone::Toggle
        );
    }

    #[test]
    fn zone_codes_match_the_ui_contract() {
        assert_eq!(DoubleClickZone::Back.code(), 0);
        assert_eq!(DoubleClickZone::Toggle.code(), 1);
        assert_eq!(DoubleClickZone::Forward.code(), 2);
    }

    fn idle(pinned: bool, over: bool, playing: bool, fullscreen: bool) -> bool {
        ChromeIdle {
            pinned,
            over_chrome: over,
            playing,
            fullscreen,
        }
        .should_hide()
    }

    #[test]
    fn chrome_hides_only_while_watching() {
        assert!(idle(false, false, true, false));
        assert!(
            !idle(false, false, false, false),
            "paused windowed keeps controls"
        );
        assert!(
            idle(false, false, false, true),
            "fullscreen hides even paused"
        );
    }

    #[test]
    fn chrome_never_hides_while_pinned_or_hovered() {
        assert!(!idle(true, false, true, true));
        assert!(!idle(false, true, true, true));
        assert!(!idle(true, true, true, true));
    }
}
