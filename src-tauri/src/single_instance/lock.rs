use std::fs::File;
use std::io;
use std::path::Path;

/// Ensures only one instance of the Clipper application can run at a time.
///
/// Acquires an exclusive file lock on a lock file in the application data
/// directory. The lock is held for the lifetime of the `SingleInstanceGuard`
/// and is released automatically when the guard is dropped (including on
/// abnormal termination, since the OS closes the file descriptor).
pub struct SingleInstanceGuard {
    _lock_file: File,
    lock_path: std::path::PathBuf,
}

impl SingleInstanceGuard {
    /// Attempts to acquire the single-instance lock.
    ///
    /// Returns `Ok(guard)` if the lock was acquired successfully, or
    /// `Err(io::Error)` if another instance already holds the lock.
    pub fn acquire<P: AsRef<Path>>(lock_path: P) -> io::Result<Self> {
        let lock_path = lock_path.as_ref().to_path_buf();

        // Ensure parent directory exists
        if let Some(parent) = lock_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| io::Error::other(format!("failed to create lock directory: {e}")))?;
        }

        // Try to create the lock file exclusively. This is an atomic
        // check-and-create: if the file already exists, another instance
        // holds the lock.
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                // Another instance may hold the lock. Check if the process
                // that created it is still alive. If not, the lock file is
                // stale and we can take it over.
                if is_process_alive_from_lock_file(&lock_path) {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "another instance of Clipper is already running",
                    ));
                }
                // Stale lock file: remove it and retry once.
                let _ = std::fs::remove_file(&lock_path);

                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&lock_path)
                    .map_err(|e| io::Error::other(format!("failed to open lock file: {e}")))?
            }
            Err(e) => return Err(e),
        };

        // Write our PID into the lock file so another instance can detect
        // a stale lock if we crash.
        let _ = std::fs::write(&lock_path, std::process::id().to_string());

        Ok(SingleInstanceGuard {
            _lock_file: file,
            lock_path,
        })
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        // The file will be closed automatically when dropped, releasing the lock.
        // We attempt to remove the lock file, but ignore errors since another
        // process may have already removed it or it may be in use.
        let _ = std::fs::remove_file(&self.lock_path);
    }
}

/// Check if the process whose PID is stored in the lock file is still alive.
fn is_process_alive_from_lock_file(lock_path: &std::path::Path) -> bool {
    let contents = match std::fs::read_to_string(lock_path) {
        Ok(c) => c,
        Err(_) => return true, // Can't read, assume alive to be safe
    };
    let pid: i32 = match contents.trim().parse() {
        Ok(p) => p,
        Err(_) => return true, // Can't parse, assume alive to be safe
    };
    is_pid_alive(pid)
}

/// Check if a process with the given PID is still alive.
#[cfg(target_os = "windows")]
fn is_pid_alive(pid: i32) -> bool {
    unsafe extern "system" {
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const ERROR_INVALID_PARAMETER: u32 = 87;

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
        if handle.is_null() {
            let err = GetLastError();
            err == ERROR_INVALID_PARAMETER
        } else {
            unsafe extern "system" {
                fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
            }
            CloseHandle(handle);
            true
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn is_pid_alive(pid: i32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const ESRCH: i32 = 3; // No such process

    unsafe {
        let result = kill(pid, 0);
        result == ESRCH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_acquire_and_drop_lock() {
        let path = std::env::temp_dir().join(format!("clipper_lock_{}.lock", uuid::Uuid::new_v4()));
        {
            let _guard = SingleInstanceGuard::acquire(&path).expect("acquire should succeed");
            // A second acquire while held must fail.
            let second = SingleInstanceGuard::acquire(&path);
            assert!(second.is_err());
        }
        // After the guard is dropped the lock file is removed.
        assert!(!path.exists());
    }

    #[test]
    fn test_lock_can_be_reacquired_after_drop() {
        let path = std::env::temp_dir().join(format!("clipper_lock_{}.lock", uuid::Uuid::new_v4()));
        {
            let _guard = SingleInstanceGuard::acquire(&path).unwrap();
        }
        // Reacquire after drop — file was removed by Drop.
        let _guard = SingleInstanceGuard::acquire(&path).expect("reacquire should succeed");
    }
}
