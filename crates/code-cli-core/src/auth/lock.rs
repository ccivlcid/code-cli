#[derive(Debug, thiserror::Error)]
pub enum LockError {
    #[error("credentials externally modified between read and write")]
    ExternallyModified,
    #[error("failed to acquire lock: {0}")]
    Acquire(#[from] std::io::Error),
    #[error("lock acquisition timed out after {0:?}")]
    Timeout(std::time::Duration),
}

pub(crate) struct CredentialsLock {
    #[cfg(unix)]
    fd: std::os::unix::io::OwnedFd,
    #[cfg(windows)]
    handle: std::fs::File,
}

impl CredentialsLock {
    pub fn acquire(
        path: &std::path::Path,
        timeout: std::time::Duration,
    ) -> Result<Self, LockError> {
        let deadline = std::time::Instant::now() + timeout;
        let poll_interval = std::time::Duration::from_millis(100);

        loop {
            match Self::try_lock_once(path) {
                Ok(lock) => return Ok(lock),
                Err(LockTryError::WouldBlock) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(LockError::Timeout(timeout));
                    }
                    std::thread::sleep(poll_interval);
                }
                Err(LockTryError::Io(e)) => return Err(LockError::Acquire(e)),
            }
        }
    }

    #[cfg(unix)]
    fn try_lock_once(path: &std::path::Path) -> Result<Self, LockTryError> {
        use std::os::unix::io::AsRawFd;

        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(LockTryError::Io)?;

        let fd = file.as_raw_fd();
        // SAFETY: `fd` is a valid file descriptor owned by `file`.
        let rc = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            use std::os::unix::io::OwnedFd;
            let owned: OwnedFd = file.into();
            return Ok(CredentialsLock { fd: owned });
        }

        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
            return Err(LockTryError::WouldBlock);
        }
        Err(LockTryError::Io(err))
    }

    #[cfg(windows)]
    fn try_lock_once(path: &std::path::Path) -> Result<Self, LockTryError> {
        let file = open_lock_file(path)?;
        try_lock_windows_file(&file)?;
        Ok(CredentialsLock { handle: file })
    }
}

#[cfg(windows)]
fn open_lock_file(path: &std::path::Path) -> Result<std::fs::File, LockTryError> {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(LockTryError::Io)
}

#[cfg(windows)]
fn try_lock_windows_file(file: &std::fs::File) -> Result<(), LockTryError> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
    };
    use windows_sys::Win32::System::IO::OVERLAPPED;

    let handle = file.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
    // SAFETY: zero-initialized OVERLAPPED is accepted by LockFileEx.
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };

    // SAFETY: `handle` is valid and `overlapped` lives for the call.
    let ok = unsafe {
        LockFileEx(
            handle,
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            u32::MAX,
            u32::MAX,
            &mut overlapped,
        )
    };
    if ok != 0 {
        return Ok(());
    }

    windows_lock_error()
}

#[cfg(windows)]
fn windows_lock_error() -> Result<(), LockTryError> {
    use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, GetLastError};

    // SAFETY: GetLastError is valid immediately after failed Win32 call.
    let err_code = unsafe { GetLastError() };
    if err_code == ERROR_LOCK_VIOLATION {
        return Err(LockTryError::WouldBlock);
    }
    Err(LockTryError::Io(std::io::Error::from_raw_os_error(
        err_code as i32,
    )))
}

#[derive(Debug)]
enum LockTryError {
    WouldBlock,
    Io(std::io::Error),
}

impl Drop for CredentialsLock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            // SAFETY: `fd` is still owned by this lock and LOCK_UN is best-effort.
            unsafe {
                libc::flock(self.fd.as_raw_fd(), libc::LOCK_UN);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Storage::FileSystem::UnlockFileEx;
            use windows_sys::Win32::System::IO::OVERLAPPED;

            let handle = self.handle.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
            // SAFETY: zero-initialized OVERLAPPED is accepted by UnlockFileEx.
            let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
            // SAFETY: unlock is best-effort during Drop.
            unsafe {
                UnlockFileEx(handle, 0, u32::MAX, u32::MAX, &mut overlapped);
            }
        }
    }
}
