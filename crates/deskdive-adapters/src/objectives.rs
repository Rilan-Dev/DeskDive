//! Durable, private storage for objective checkpoints
//! ([`deskdive_core::objective::ObjectiveCheckpoint`]).
//!
//! Design rules inherited from the fork's `journal.rs`:
//!
//! * Profile-scoped file under `<config_dir>/deskdive/objectives/`.
//! * Private permissions: `0o700` directories and `0o600` files on Unix.
//! * Symlinked paths are rejected; only absolute paths without `..` are
//!   accepted.
//! * Size-bounded (256 KiB) and schema-validated on load and save.
//! * Atomic replacement: write a temporary file, `sync_all`, `rename`.
//! * Checkpoints never contain pixels, OCR or screen text.

use deskdive_core::objective::ObjectiveCheckpoint;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Upper bound on the serialized checkpoint size.
pub const MAX_STORED_BYTES: u64 = 256 * 1024;
/// A lock file older than this is considered stale after a crashed writer.
const LOCK_STALE_AFTER: Duration = Duration::from_secs(15);

/// Best-effort advisory lock via an atomically created `session.json.lock`.
struct AdvisoryLock {
    path: PathBuf,
}

impl AdvisoryLock {
    fn acquire(lock_path: PathBuf) -> Self {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock_path)
            {
                Ok(_) => return Self { path: lock_path },
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&lock_path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|at| SystemTime::now().duration_since(at).ok())
                        .is_some_and(|age| age > LOCK_STALE_AFTER);
                    if stale {
                        let _ = fs::remove_file(&lock_path);
                        continue;
                    }
                    if std::time::Instant::now() >= deadline {
                        // Atomic rename keeps concurrent writers safe; the lock
                        // only orders them. Proceed rather than fail the save.
                        return Self { path: lock_path };
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return Self { path: lock_path },
            }
        }
    }
}

impl Drop for AdvisoryLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn reject_symlink(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "symlinked objective checkpoint path rejected",
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn create_private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

/// Private per-profile store for the latest objective checkpoint.
pub struct ObjectiveStore {
    path: PathBuf,
}

impl ObjectiveStore {
    /// Opens (and lazily creates) `<config_root>/objectives/session.json`.
    /// `config_root` must be absolute and free of `..` components.
    pub fn open_in(config_root: &Path) -> io::Result<Self> {
        if !config_root.is_absolute()
            || config_root
                .components()
                .any(|component| component == Component::ParentDir)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected an absolute objective store directory",
            ));
        }
        Ok(Self {
            path: config_root.join("objectives").join("session.json"),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock_path(&self) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(".lock");
        PathBuf::from(name)
    }

    /// Loads and validates the latest checkpoint, if any.
    pub fn load(&self) -> io::Result<Option<ObjectiveCheckpoint>> {
        let _lock = AdvisoryLock::acquire(self.lock_path());
        reject_symlink(&self.path)?;
        let file = match File::open(&self.path) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        if file.metadata()?.len() > MAX_STORED_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "objective checkpoint exceeds the size limit",
            ));
        }
        let mut bytes = Vec::new();
        file.take(MAX_STORED_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_STORED_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "objective checkpoint exceeds the size limit",
            ));
        }
        let checkpoint: ObjectiveCheckpoint = serde_json::from_slice(&bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "objective checkpoint failed schema validation",
            )
        })?;
        checkpoint
            .validate()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;
        Ok(Some(checkpoint))
    }

    /// Validates and atomically persists a checkpoint.
    pub fn save(&self, checkpoint: &ObjectiveCheckpoint) -> io::Result<()> {
        checkpoint
            .validate()
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err.to_string()))?;
        let bytes = serde_json::to_vec(checkpoint).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "objective checkpoint cannot be encoded",
            )
        })?;
        if bytes.len() as u64 > MAX_STORED_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "objective checkpoint exceeds the size limit",
            ));
        }
        let _lock = AdvisoryLock::acquire(self.lock_path());
        let directory = self
            .path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent dir"))?;
        reject_symlink(&self.path)?;
        reject_symlink(directory)?;
        create_private_dir(directory)?;
        let now_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let temporary = directory.join(format!(".session.{}-{}.tmp", std::process::id(), now_ns));
        let result = write_private_file(&temporary, &bytes).and_then(|mut file| {
            file.sync_all()?;
            Ok(file)
        });
        match result {
            Ok(file) => {
                drop(file);
                let renamed = fs::rename(&temporary, &self.path);
                if renamed.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                renamed
            }
            Err(err) => {
                let _ = fs::remove_file(&temporary);
                Err(err)
            }
        }
    }
}

fn write_private_file(path: &Path, bytes: &[u8]) -> io::Result<File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
        Ok(file)
    }
    #[cfg(not(unix))]
    {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)?;
        Ok(file)
    }
}
