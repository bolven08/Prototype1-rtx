use crate::sync::SrwLock;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameA;

static LOG_FILE: SrwLock<Option<File>> = SrwLock::new(None);
static LOG_INIT_ATTEMPTED: AtomicBool = AtomicBool::new(false);
static LOG_TO_STDOUT: AtomicBool = AtomicBool::new(false);

/// Redirects log output to stdout (useful for standalone test runners).
pub fn set_log_to_stdout(enabled: bool) {
    LOG_TO_STDOUT.store(enabled, Ordering::Relaxed);
}

pub fn log_str(msg: &str) {
    if LOG_TO_STDOUT.load(Ordering::Relaxed) {
        print!("{msg}");
        let _ = std::io::stdout().flush();
        return;
    }
    let mut guard = LOG_FILE.write();
    if guard.is_none() && !LOG_INIT_ATTEMPTED.swap(true, Ordering::Relaxed) {
        let mut buf = [0u8; 260];
        let len = unsafe { GetModuleFileNameA(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len > 0 && len < buf.len() {
            let exe = String::from_utf8_lossy(&buf[..len]);
            let dir = match exe.rfind('\\') {
                Some(pos) => &exe[..=pos],
                None => "",
            };
            let path = format!("{dir}prototype_rtx.log");
            if let Ok(file) = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
                .open(&path)
            {
                *guard = Some(file);
            }
        }
    }
    if let Some(file) = guard.as_mut() {
        let _ = file.write_all(msg.as_bytes());
        let _ = file.flush();
    }
}

pub fn log_args(args: fmt::Arguments<'_>) {
    log_str(&format!("{args}"));
}

#[macro_export]
macro_rules! log_msg {
    ($($arg:tt)*) => {
        $crate::log::log_args(format_args!($($arg)*))
    };
}
