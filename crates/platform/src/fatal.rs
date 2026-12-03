//! Last-resort fatal path: record an unhandled exception and write a full dump.
//!
//! Why this exists: a close-test run once exited with code `0xFFFFFFFF` while leaving no
//! crash log, no panic and no Windows Error Reporting record. `0xFFFFFFFF` is not a
//! structured-exception code, so the question is whether the process crashed inside a
//! callback or was terminated from outside. A handler that fires only for *in-process*
//! structured exceptions answers that: if the odd exit recurs and this handler never ran
//! (no `fatal.log` line, no `.dmp`), no exception occurred inside the process.
//!
//! The handler returns `EXCEPTION_CONTINUE_SEARCH` so Windows Error Reporting still records
//! the fault; it is an observer, not a replacement for WER.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::Debug::{
    MiniDumpWithFullMemory, MiniDumpWriteDump, SetUnhandledExceptionFilter,
    EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
};

/// Where dumps and `fatal.log` are written. Set once at startup.
static DUMP_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Install the handler. Idempotent; only the first directory wins.
///
/// Dumps go to `VFM_DUMP_DIR` when that variable is set, otherwise `<dir>/dumps`. The
/// override exists because a full-memory dump can be hundreds of megabytes: a test rig
/// points it at a roomy volume instead of the profile. Returns the directory in use.
pub fn install_fatal_handler(dir: &Path) -> std::io::Result<PathBuf> {
    let root = std::env::var_os("VFM_DUMP_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.to_path_buf());
    let dump_dir = root.join("dumps");
    std::fs::create_dir_all(&dump_dir)?;
    let _ = DUMP_DIR.set(dump_dir.clone());
    // SAFETY: `fatal_filter` is a plain `extern "system"` function with the signature Win32
    // expects for a top-level exception filter.
    unsafe { SetUnhandledExceptionFilter(Some(fatal_filter)) };
    Ok(dump_dir)
}

/// Free bytes on the volume holding `dir`, or 0 when it cannot be queried.
fn free_bytes(dir: &Path) -> u64 {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide = HSTRING::from(dir.to_string_lossy().as_ref());
    let mut free = 0u64;
    // SAFETY: `wide` is a NUL-terminated UTF-16 string and `free` is a live u64 the call
    // writes at most once into.
    let ok = unsafe { GetDiskFreeSpaceExW(&wide, Some(&mut free), None, None) }.is_ok();
    if ok {
        free
    } else {
        0
    }
}

/// Path of `fatal.log`, once the handler has been installed.
pub fn fatal_log_path() -> Option<PathBuf> {
    DUMP_DIR.get().map(|dir| dir.join("fatal.log"))
}

/// Raise a real unhandled exception on purpose.
///
/// Exists so the dump/log chain can be proven to work, instead of assuming that "no dump
/// appeared" means "no crash happened". Reached only through the hidden `--crash-test`
/// switch; it never runs in normal use.
pub fn deliberate_crash() -> ! {
    // SAFETY: writing through a null pointer is exactly the fault we want to provoke, in a
    // process whose only job here is to prove the handler fires.
    unsafe {
        std::ptr::null_mut::<u8>().write_volatile(1);
    }
    // Unreachable; the fault above is not caught in-process.
    std::process::abort()
}

unsafe extern "system" fn fatal_filter(info: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Win32 passes a valid EXCEPTION_POINTERS for the duration of the call. Every
    // read is null-checked, and nothing here takes a lock or logs through the shared logger,
    // so it cannot deadlock a process that is already in a bad state.
    unsafe {
        let (code, address) = match info.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) {
            Some(record) => (
                record.ExceptionCode.0 as u32,
                record.ExceptionAddress as usize,
            ),
            None => (0, 0),
        };
        let pid = GetCurrentProcessId();
        let tid = GetCurrentThreadId();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let Some(dir) = DUMP_DIR.get() else {
            return EXCEPTION_CONTINUE_SEARCH;
        };

        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("fatal.log"))
        {
            let _ = writeln!(
                file,
                "{stamp} pid={pid} tid={tid} exception=0x{code:08X} address=0x{address:016X}"
            );
            let _ = file.flush();
        }

        let dump = dir.join(format!("fatal-{pid}-{stamp}.dmp"));
        // A full-memory dump can be hundreds of megabytes. Never be the reason a disk fills.
        if free_bytes(dir) < 2 * 1024 * 1024 * 1024 {
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("fatal.log"))
            {
                let _ = writeln!(
                    file,
                    "  dump skipped: less than 2 GiB free at {}",
                    dir.display()
                );
                let _ = file.flush();
            }
            return EXCEPTION_CONTINUE_SEARCH;
        }
        if let Ok(target) = std::fs::File::create(&dump) {
            use std::os::windows::io::AsRawHandle;
            let exception = MINIDUMP_EXCEPTION_INFORMATION {
                ThreadId: tid,
                ExceptionPointers: info as *mut EXCEPTION_POINTERS,
                ClientPointers: false.into(),
            };
            // MiniDumpWithFullMemory is WER's DumpType 2: everything needed to analyse the
            // fault without a live debugger.
            let _ = MiniDumpWriteDump(
                GetCurrentProcess(),
                pid,
                HANDLE(target.as_raw_handle()),
                MiniDumpWithFullMemory,
                Some(&exception),
                None,
                None,
            );
        }
        EXCEPTION_CONTINUE_SEARCH
    }
}
