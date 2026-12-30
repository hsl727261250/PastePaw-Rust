//! Shared system file read/write/sync module for history partitions and app settings.
//!
//! Provides:
//! - App data directory resolution (`~/.pastepaw-rust/`)
//! - Process-wide per-path serialization for mutating operations (write/remove)
//! - Crash-safe atomic writes (`flush` + `sync_data` + `rename` + Linux parent dir `sync_all`)
//! - Uniform byte, JSON, and streaming JSONL helpers with explicit `NotFound` vs `InvalidData` semantics

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

const IO_BUFFER_CAPACITY: usize = 64 * 1024;
const JSONL_LINE_CAPACITY: usize = 4 * 1024;
const LOCK_CLEANUP_THRESHOLD: usize = 64;

/// Result of a tolerant streaming JSONL read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonlRead<T> {
    pub items: Vec<T>,
    pub skipped_lines: usize,
}

impl<T> Default for JsonlRead<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            skipped_lines: 0,
        }
    }
}

/// Returns the PastePaw application data root (`~/.pastepaw-rust/`).
pub fn app_data_dir() -> io::Result<PathBuf> {
    let home = dirs::home_dir()
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "home directory unavailable"))?;
    Ok(home.join(".pastepaw-rust"))
}

fn normalize_lock_key(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut normalized = PathBuf::new();
    for component in abs.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    normalized.push(component.as_os_str());
                }
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn path_write_lock(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Weak<Mutex<()>>>>> = OnceLock::new();
    let registry = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = normalize_lock_key(path);

    let mut map = registry.lock().unwrap_or_else(|e| e.into_inner());
    if map.len() > LOCK_CLEANUP_THRESHOLD {
        map.retain(|_, weak| weak.strong_count() > 0);
    }

    if let Some(existing) = map.get(&key).and_then(Weak::upgrade) {
        return existing;
    }

    let lock = Arc::new(Mutex::new(()));
    map.insert(key, Arc::downgrade(&lock));
    lock
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        File::open(dir)?.sync_all()
    }

    #[cfg(target_os = "windows")]
    {
        let _ = dir;
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

fn non_empty_parent(path: &Path) -> Option<&Path> {
    path.parent().filter(|parent| !parent.as_os_str().is_empty())
}

/// Atomically writes `path` under a per-path in-process write lock via a unique sibling temp file,
/// `flush`, `sync_data`, atomic `rename`, and parent directory sync on Linux.
pub fn atomic_write(
    path: &Path,
    write_fn: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    let lock = path_write_lock(path);
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());

    let parent = non_empty_parent(path);
    if let Some(dir) = parent {
        fs::create_dir_all(dir)?;
    }

    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("data");
    let tmp_path = path.with_file_name(format!(".{filename}.{}.tmp", Uuid::new_v4()));

    let write_result = (|| -> io::Result<()> {
        let file = File::create(&tmp_path)?;
        let mut writer = BufWriter::with_capacity(IO_BUFFER_CAPACITY, file);
        write_fn(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_data()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Some(dir) = parent {
        sync_dir(dir)?;
    }

    Ok(())
}

/// Reads the raw bytes of `path`, returning `Ok(None)` when the file does not exist.
pub fn read_bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Atomically writes raw bytes to `path`.
pub fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write(path, |writer| writer.write_all(bytes))
}

/// Reads and deserializes a JSON file.
/// Returns `Ok(None)` when missing and `Err(ErrorKind::InvalidData)` when JSON parsing fails.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };

    let reader = BufReader::new(file);
    serde_json::from_reader(reader)
        .map(Some)
        .map_err(|err| io::Error::new(ErrorKind::InvalidData, err))
}

/// Atomically writes a value as pretty-printed JSON with a trailing newline.
pub fn write_json_pretty<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    atomic_write(path, |writer| {
        serde_json::to_writer_pretty(&mut *writer, value).map_err(io::Error::other)?;
        writer.write_all(b"\n")
    })
}

/// Streams a JSONL file line by line, logging and skipping invalid UTF-8 or corrupted JSON lines.
/// Returns an empty [`JsonlRead`] when the file does not exist yet.
pub fn read_jsonl<T: DeserializeOwned>(path: &Path) -> io::Result<JsonlRead<T>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(JsonlRead::default()),
        Err(err) => return Err(err),
    };

    let mut reader = BufReader::with_capacity(IO_BUFFER_CAPACITY, file);
    let mut line = String::with_capacity(JSONL_LINE_CAPACITY);
    let mut items = Vec::new();
    let mut skipped_lines = 0usize;
    let mut line_no = 0usize;

    loop {
        line.clear();
        let bytes_read = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(err) if err.kind() == ErrorKind::InvalidData => {
                line_no += 1;
                skipped_lines += 1;
                tracing::warn!(
                    path = %path.display(),
                    line_no,
                    error = %err,
                    "skipping invalid UTF-8 JSONL line"
                );
                continue;
            }
            Err(err) => return Err(err),
        };
        if bytes_read == 0 {
            break;
        }
        line_no += 1;
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<T>(trimmed) {
            Ok(item) => items.push(item),
            Err(err) => {
                skipped_lines += 1;
                tracing::warn!(
                    path = %path.display(),
                    line_no,
                    error = %err,
                    "skipping corrupted JSONL line"
                );
            }
        }
    }

    Ok(JsonlRead {
        items,
        skipped_lines,
    })
}

/// Atomically rewrites `items` as one JSON object per line.
pub fn write_jsonl<T: Serialize>(path: &Path, items: &[T]) -> io::Result<()> {
    atomic_write(path, |writer| {
        for item in items {
            serde_json::to_writer(&mut *writer, item).map_err(io::Error::other)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    })
}

/// Removes `path` under the same per-path write lock, ignoring `NotFound`.
/// On Linux, syncs the parent directory when a file was actually removed.
pub fn remove_if_exists(path: &Path) -> io::Result<()> {
    let lock = path_write_lock(path);
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());

    match fs::remove_file(path) {
        Ok(()) => {
            if let Some(dir) = non_empty_parent(path) {
                sync_dir(dir)?;
            }
            Ok(())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use serde::{Deserialize, Serialize};

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pastepaw-file-sync-{label}-{}", Uuid::new_v4()));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Sample {
        id: u32,
        text: String,
    }

    #[test]
    fn bytes_and_remove_round_trip_and_handle_missing() {
        let dir = TempDir::new("bytes");
        let file = dir.path().join("nested").join("blob.bin");

        assert_eq!(read_bytes(&file).unwrap(), None);
        remove_if_exists(&file).unwrap();

        write_bytes(&file, b"hello").unwrap();
        assert_eq!(read_bytes(&file).unwrap().as_deref(), Some(b"hello".as_slice()));

        write_bytes(&file, b"updated").unwrap();
        assert_eq!(read_bytes(&file).unwrap().as_deref(), Some(b"updated".as_slice()));

        remove_if_exists(&file).unwrap();
        assert_eq!(read_bytes(&file).unwrap(), None);
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 0);
    }

    #[test]
    fn json_distinguishes_missing_from_invalid_data() {
        let dir = TempDir::new("json");
        let file = dir.path().join("config.json");

        assert_eq!(read_json::<Sample>(&file).unwrap(), None);

        let sample = Sample {
            id: 42,
            text: "ok".into(),
        };
        write_json_pretty(&file, &sample).unwrap();
        assert_eq!(read_json::<Sample>(&file).unwrap(), Some(sample));

        write_bytes(&file, b"{not valid json").unwrap();
        let err = read_json::<Sample>(&file).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn jsonl_round_trips_and_counts_skipped_corrupted_or_invalid_utf8_lines() {
        let dir = TempDir::new("jsonl");
        let file = dir.path().join("items.jsonl");

        assert_eq!(read_jsonl::<Sample>(&file).unwrap(), JsonlRead::default());

        let items = vec![
            Sample {
                id: 1,
                text: "first".into(),
            },
            Sample {
                id: 2,
                text: "second".into(),
            },
        ];
        write_jsonl(&file, &items).unwrap();
        assert_eq!(
            read_jsonl::<Sample>(&file).unwrap(),
            JsonlRead {
                items,
                skipped_lines: 0,
            }
        );

        let mut raw = Vec::new();
        raw.extend_from_slice(br#"{"id":1,"text":"ok"}"#);
        raw.push(b'\n');
        raw.extend_from_slice(b"not-json\n");
        raw.extend_from_slice(&[0xff, 0xfe, b'\n']);
        raw.push(b'\n');
        raw.extend_from_slice(br#"{"id":2,"text":"tail"}"#);
        raw.push(b'\n');
        write_bytes(&file, &raw).unwrap();

        let loaded = read_jsonl::<Sample>(&file).unwrap();
        assert_eq!(loaded.skipped_lines, 2);
        assert_eq!(
            loaded.items,
            vec![
                Sample {
                    id: 1,
                    text: "ok".into(),
                },
                Sample {
                    id: 2,
                    text: "tail".into(),
                },
            ]
        );
    }

    #[test]
    fn failed_atomic_write_cleans_up_temp_file() {
        let dir = TempDir::new("cleanup");
        let file = dir.path().join("target.bin");

        let err = atomic_write(&file, |writer| {
            writer.write_all(b"partial")?;
            Err(io::Error::other("simulated write failure"))
        })
        .unwrap_err();

        assert_eq!(err.kind(), ErrorKind::Other);
        assert!(!file.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn concurrent_writes_to_same_path_leave_valid_json_and_no_temp_files() {
        let dir = TempDir::new("concurrent");
        let file = Arc::new(dir.path().join("shared.json"));

        let mut handles = Vec::new();
        for id in 0..8u32 {
            let file = file.clone();
            handles.push(thread::spawn(move || {
                for iter in 0..10u32 {
                    let value = Sample {
                        id: id * 100 + iter,
                        text: "payload".repeat(32),
                    };
                    write_json_pretty(&file, &value).unwrap();
                }
            }));
        }

        for handle in handles {
            handle.join().unwrap();
        }

        let loaded = read_json::<Sample>(&file).unwrap().unwrap();
        assert_eq!(loaded.text.len(), "payload".len() * 32);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
