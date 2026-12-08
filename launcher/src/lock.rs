use std::{
    fs::{File, TryLockError},
    io,
};

/// holds the single-instance lock for as long as it is alive
pub struct Guard {
    _file: File,
}

pub fn acquire() -> io::Result<Option<Guard>> {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let path = format!("{}/ksdrar.launcher.lock", dir);

    let file = File::create(path)?;

    match file.try_lock() {
        Ok(()) => Ok(Some(Guard { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
