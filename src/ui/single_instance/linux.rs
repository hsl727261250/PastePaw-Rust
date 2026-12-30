//! Ubuntu 26.04+ per-session single-instance lock using `File::try_lock()`.

use std::env;
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::AcquireResult;

const LOCK_FILE_NAME: &str = "pastepaw-rust.lock";

/// Keeps the exclusive lock file descriptor open for the lifetime of the process.
///
/// The lock file is intentionally never unlinked on drop to avoid inode-swap races;
/// closing the descriptor (or process exit/crash) releases the kernel lock atomically.
pub struct InstanceGuard {
    _file: File,
}

fn lock_file_path() -> Result<PathBuf, String> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "XDG_RUNTIME_DIR is not set to an absolute path".to_owned())?;

    Ok(runtime_dir.join(LOCK_FILE_NAME))
}

fn acquire_at_path(path: &Path) -> AcquireResult {
    let file = match OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(err) => {
            return AcquireResult::Failed(format!(
                "failed to open lock file {}: {err}",
                path.display()
            ));
        }
    };

    match file.try_lock() {
        Ok(()) => {
            tracing::debug!(path = %path.display(), "acquired Linux single-instance lock");
            AcquireResult::Acquired(InstanceGuard { _file: file })
        }
        Err(TryLockError::WouldBlock) => {
            tracing::debug!(path = %path.display(), "Linux single-instance lock already held");
            AcquireResult::AlreadyRunning
        }
        Err(TryLockError::Error(err)) => AcquireResult::Failed(format!(
            "failed to lock file {}: {err}",
            path.display()
        )),
    }
}

pub(super) fn acquire() -> AcquireResult {
    match lock_file_path() {
        Ok(path) => acquire_at_path(&path),
        Err(err) => AcquireResult::Failed(err),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    fn unique_test_lock_path(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        env::temp_dir().join(format!(
            "pastepaw-rust-test-{label}-{}-{id}.lock",
            std::process::id()
        ))
    }

    #[test]
    fn lock_rejects_second_holder_and_releases_on_drop() {
        let path = unique_test_lock_path("contention");
        let guard = match acquire_at_path(&path) {
            AcquireResult::Acquired(guard) => guard,
            AcquireResult::AlreadyRunning => panic!("expected first acquire to succeed"),
            AcquireResult::Failed(err) => panic!("unexpected lock failure: {err}"),
        };

        assert!(matches!(acquire_at_path(&path), AcquireResult::AlreadyRunning));

        drop(guard);

        assert!(matches!(acquire_at_path(&path), AcquireResult::Acquired(_)));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn lock_reports_failure_for_missing_parent_directory() {
        let path = unique_test_lock_path("missing-parent")
            .with_extension("nonexistent-dir")
            .join(LOCK_FILE_NAME);
        match acquire_at_path(&path) {
            AcquireResult::Failed(err) => assert!(err.contains("failed to open lock file")),
            AcquireResult::Acquired(_) => panic!("expected failure for invalid directory"),
            AcquireResult::AlreadyRunning => panic!("expected failure, not contention"),
        }
    }
}
