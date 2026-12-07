//! Deterministic libvlc.dll / plugins/ discovery for the VFM Phase 0 spike.
//!
//! Order is fixed so a dev machine can never silently load a mismatched DLL from PATH:
//!   1. `LIBVLC_PATH` (explicit override)
//!   2. `<exe_dir>/vlc/`   (bundled portable layout)
//!   3. `<exe_dir>/`       (flat portable layout)
//!   4. `C:\Program Files\VideoLAN\VLC` (development fallback only)
//!
//! Diagnostics (D-22/D-23): every candidate's missing runtime files are
/// collected and the error names the FIRST failing candidate's missing files
/// (fail-fast) plus the remaining candidates, instead of only the last
/// candidate's reason (the old `last_reason` overwrite masked the real cause).
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::VlcError;

#[derive(Debug, Clone)]
pub struct VlcPaths {
    /// Directory that contains libvlc.dll, libvlccore.dll and plugins/.
    pub dir: PathBuf,
    pub core_dll: PathBuf,
    pub lib_dll: PathBuf,
    pub plugins: PathBuf,
}

/// The runtime files every candidate directory must supply.
const RUNTIME_FILES: [&str; 2] = ["libvlc.dll", "libvlccore.dll"];
const RUNTIME_DIRS: [&str; 1] = ["plugins"];

/// Names the missing runtime pieces of one candidate directory.
///
/// Pure filesystem inspection — unit-testable without touching the real
/// search order.
fn missing_runtime_files(dir: &Path) -> Vec<PathBuf> {
    let mut missing = Vec::new();
    for name in RUNTIME_FILES {
        let p = dir.join(name);
        if !p.is_file() {
            missing.push(p);
        }
    }
    for name in RUNTIME_DIRS {
        let p = dir.join(name);
        if !p.is_dir() {
            missing.push(p);
        }
    }
    missing
}

impl VlcPaths {
    /// Resolve the runtime directory and set VLC_PLUGIN_PATH before libvlc_new().
    pub fn discover() -> Result<Self, VlcError> {
        let exe_dir = current_exe_dir();
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Some(p) = env::var_os("LIBVLC_PATH") {
            if !p.is_empty() {
                candidates.push(PathBuf::from(p));
            }
        }
        candidates.push(exe_dir.join("vlc"));
        candidates.push(exe_dir.clone());
        // Development convenience only; a bundled copy always wins because it is earlier.
        candidates.push(PathBuf::from(r"C:\Program Files\VideoLAN\VLC"));

        // Per-candidate diagnostics: every candidate that fails names its
        // missing files; the error leads with the FIRST (highest-priority)
        // candidate's failure and lists the rest (D-23 fail-fast).
        let mut failures: Vec<String> = Vec::new();
        for dir in candidates {
            let missing = missing_runtime_files(&dir);
            if missing.is_empty() {
                let core_dll = dir.join("libvlccore.dll");
                let lib_dll = dir.join("libvlc.dll");
                let plugins = dir.join("plugins");
                // SAFETY: set_var is safe here; the spike is single-threaded at startup.
                unsafe { env::set_var("VLC_PLUGIN_PATH", &plugins) };
                return Ok(Self {
                    dir,
                    core_dll,
                    lib_dll,
                    plugins,
                });
            }
            let names: Vec<String> = missing.iter().map(|p| p.display().to_string()).collect();
            failures.push(format!("{}: missing {}", dir.display(), names.join(", ")));
        }
        let first = failures
            .first()
            .cloned()
            .unwrap_or_else(|| "no candidates".to_string());
        let all = failures.join(" | ");
        Err(VlcError::LibraryNotFound(format!(
            "{first} (all candidates: {all})"
        )))
    }

    /// The path handed to libvlc_media_new_path as a UTF-8 CString by the caller.
    pub fn display_dir(&self) -> &Path {
        &self.dir
    }
}

fn current_exe_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Used by diagnostics to report the effective plugin search path.
pub fn plugin_path_var() -> Option<OsString> {
    env::var_os("VLC_PLUGIN_PATH")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_exe_dir_is_absolute_or_dot() {
        let d = current_exe_dir();
        assert!(d.is_absolute() || d == Path::new("."));
    }

    use std::sync::atomic::{AtomicU32, Ordering};

    fn unique_tmp(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!(
            "vfm-loader-test-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("create temp dir");
        d
    }

    #[test]
    fn empty_candidate_names_all_three_runtime_files() {
        let dir = unique_tmp("empty");
        let missing = missing_runtime_files(&dir);
        let names: Vec<String> = missing
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"libvlc.dll".to_string()));
        assert!(names.contains(&"libvlccore.dll".to_string()));
        assert!(names.contains(&"plugins".to_string()));
        assert_eq!(names.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_candidate_names_exactly_what_is_missing() {
        let dir = unique_tmp("partial");
        // Only libvlc.dll present: the diagnosis must name the other two.
        std::fs::write(dir.join("libvlc.dll"), b"dll").expect("write");
        let missing = missing_runtime_files(&dir);
        let names: Vec<String> = missing
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec!["libvlccore.dll".to_string(), "plugins".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn complete_candidate_reports_nothing_missing() {
        let dir = unique_tmp("complete");
        std::fs::write(dir.join("libvlc.dll"), b"dll").expect("write");
        std::fs::write(dir.join("libvlccore.dll"), b"core").expect("write");
        std::fs::create_dir_all(dir.join("plugins")).expect("mkdir");
        assert!(missing_runtime_files(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
