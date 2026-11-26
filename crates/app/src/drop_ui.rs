//! Background folder scanning for dropped folders.
//!
//! The UI thread must never block on a directory walk: a TV-show folder can hold thousands of
//! files. This module runs the walk on a worker thread, publishes a live count for the progress
//! hint, and exposes a cancellation handle. The order is the tested `vfm_core::sort_natural`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use vfm_core::{sort_natural, MediaKind, ScanCancellation};

/// What the UI is allowed to observe about a running scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanSnapshot {
    pub active: bool,
    pub done: bool,
    pub found: usize,
    pub cancelled: bool,
    pub files: Vec<PathBuf>,
}

/// A cancellable folder scan shared between the UI thread and its worker.
#[derive(Clone, Default)]
pub struct FolderScan {
    snapshot: Arc<Mutex<ScanSnapshot>>,
    cancellation: Arc<Mutex<ScanCancellation>>,
}

impl FolderScan {
    /// Start a fresh scan. Calling this again cancels the symbolic state of the previous one;
    /// its worker keeps its own clone of the cancellation handle.
    pub fn start(&self, folders: Vec<PathBuf>) {
        let cancel = ScanCancellation::new();
        *self.cancellation.lock().unwrap() = cancel.clone();
        *self.snapshot.lock().unwrap() = ScanSnapshot {
            active: true,
            ..ScanSnapshot::default()
        };
        let snapshot = Arc::clone(&self.snapshot);
        let _ = std::thread::Builder::new()
            .name("vfm-drop-scan".into())
            .spawn(move || {
                let mut files: Vec<PathBuf> = Vec::new();
                let mut visited: HashSet<PathBuf> = HashSet::new();
                let mut stack: Vec<(PathBuf, usize)> =
                    folders.into_iter().map(|folder| (folder, 0)).collect();
                while let Some((dir, depth)) = stack.pop() {
                    if cancel.is_cancelled() {
                        break;
                    }
                    if let Ok(canonical) = dir.canonicalize() {
                        if !visited.insert(canonical) {
                            continue;
                        }
                    }
                    let Ok(read) = std::fs::read_dir(&dir) else {
                        continue;
                    };
                    let mut children: Vec<PathBuf> = read
                        .filter_map(|entry| entry.ok().map(|e| e.path()))
                        .collect();
                    children.sort();
                    for path in children {
                        if cancel.is_cancelled() {
                            break;
                        }
                        if path.is_dir() {
                            if depth < 16 {
                                stack.push((path, depth + 1));
                            }
                        } else if MediaKind::from_path(&path).is_some() {
                            files.push(path);
                            if let Ok(mut state) = snapshot.lock() {
                                state.found = files.len();
                            }
                        }
                    }
                }
                sort_natural(&mut files);
                let mut state = snapshot.lock().unwrap();
                state.files = files;
                state.active = false;
                state.done = true;
                state.cancelled = cancel.is_cancelled();
            });
    }

    pub fn cancel(&self) {
        self.cancellation.lock().unwrap().cancel();
    }

    pub fn snapshot(&self) -> ScanSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    /// Take the finished file list once. Returns `None` while the scan is still running.
    pub fn take(&self) -> Option<Vec<PathBuf>> {
        let mut state = self.snapshot.lock().unwrap();
        if state.done {
            state.done = false;
            Some(std::mem::take(&mut state.files))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for_done(scan: &FolderScan) -> ScanSnapshot {
        for _ in 0..200 {
            let snap = scan.snapshot();
            if snap.done {
                return snap;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("folder scan did not finish");
    }

    #[test]
    fn scan_finds_media_in_natural_order_and_skips_other_files() {
        let root = std::env::temp_dir().join(format!("vfm-drop-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Ep10.mp4"), b"x").unwrap();
        std::fs::write(root.join("Ep2.mp4"), b"x").unwrap();
        std::fs::write(root.join("notes.txt"), b"x").unwrap();

        let scan = FolderScan::default();
        scan.start(vec![root.clone()]);
        let snap = wait_for_done(&scan);
        assert!(!snap.cancelled);
        assert_eq!(snap.found, 2);
        let names = snap
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["Ep2.mp4", "Ep10.mp4"]);
        assert_eq!(scan.take().unwrap().len(), 2);
        assert!(
            scan.take().is_none(),
            "results must be delivered exactly once"
        );
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn a_scan_can_be_cancelled() {
        let root = std::env::temp_dir().join(format!("vfm-drop-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.mkv"), b"x").unwrap();
        let scan = FolderScan::default();
        scan.start(vec![root.clone()]);
        scan.cancel();
        let snap = wait_for_done(&scan);
        assert!(snap.cancelled);
        assert!(snap.files.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }
}
