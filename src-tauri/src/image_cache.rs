use base64::Engine;
use flint_clipboard::sha256_hex;
use flint_db::FlintDb;
use image::imageops::FilterType;
use image::{GenericImageView, ImageFormat};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageMetadata {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub size_bytes: u64,
    pub preview_data_url: String,
}

pub fn inspect_image(path: impl AsRef<Path>) -> Result<ImageMetadata, String> {
    let path_ref = path.as_ref();
    let meta = fs::metadata(path_ref).map_err(|e| e.to_string())?;
    let raw = fs::read(path_ref).map_err(|e| e.to_string())?;
    let format = image::guess_format(&raw)
        .or_else(|_| ImageFormat::from_path(path_ref))
        .unwrap_or(ImageFormat::Png);
    let img = image::load_from_memory(&raw).map_err(|e| e.to_string())?;
    let (width, height) = img.dimensions();

    let thumb = if width > 480 || height > 480 {
        img.resize(480, 480, FilterType::Triangle)
    } else {
        img
    };
    let mut thumb_bytes = Vec::new();
    thumb
        .write_to(&mut Cursor::new(&mut thumb_bytes), ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    let preview_data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(thumb_bytes)
    );

    Ok(ImageMetadata {
        path: path_ref.to_string_lossy().to_string(),
        file_name: path_ref
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".to_string()),
        width,
        height,
        format: format!("{format:?}").to_uppercase(),
        size_bytes: meta.len(),
        preview_data_url,
    })
}

#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::MoveFileW};
    unsafe {
        MoveFileW(
            &HSTRING::from(from.as_os_str()),
            &HSTRING::from(to.as_os_str()),
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
}

#[cfg(not(windows))]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)
}

fn write_new_image(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish_new(path, |f| f.write_all(bytes))
}

fn publish_new(dest: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = dest.with_file_name(format!(".flint-{}-{id}.tmp", std::process::id()));
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        write(&mut file)?;
        if file.metadata()?.len() == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "图片内容为空"));
        }
        file.sync_all()
    })();
    drop(file);
    let result = result.and_then(|_| move_new(&tmp, dest));
    #[cfg(windows)]
    if result.is_ok() {
        return result;
    }
    let _ = fs::remove_file(tmp);
    result
}

// Callers hold the application's DB mutex throughout publication or collection.
// Images handed to the paste stack can outlive their history row.
// These session references expire at restart, even after a crash.
pub(crate) struct ImageCache {
    root: PathBuf,
    session: Mutex<HashSet<String>>,
}

fn regular(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false; // FILE_ATTRIBUTE_REPARSE_POINT includes junctions.
        }
    }
    !meta.is_symlink()
}

impl ImageCache {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            session: Mutex::new(HashSet::new()),
        }
    }

    fn guard_root(&self) -> io::Result<Vec<File>> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut guards = Vec::new();
        for dir in self.root.ancestors().collect::<Vec<_>>().into_iter().rev() {
            if !dir.is_absolute() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let meta = fs::symlink_metadata(dir)?;
            if !regular(&meta) || !meta.is_dir() {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // BACKUP_SEMANTICS | OPEN_REPARSE_POINT, no FILE_SHARE_DELETE.
                let guard = File::options()
                    .access_mode(0x80)
                    .share_mode(3)
                    .custom_flags(0x02200000)
                    .open(dir)?;
                if !regular(&guard.metadata()?) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                guards.push(guard);
            }
        }
        Ok(guards)
    }

    pub fn preview<T>(&self, read: impl FnOnce() -> T) -> T {
        // Collection takes the same lock. Do not acquire the DB lock inside read.
        let _guard = self.session.lock().unwrap_or_else(|e| e.into_inner());
        read()
    }

    pub fn retain(&self, path: &Path) {
        if let Some(name) = path.file_name() {
            if let Ok(mut active) = self.session.lock() {
                active.insert(name.to_string_lossy().to_ascii_lowercase());
            }
        }
    }

    pub fn store(&self, db: &FlintDb, prefix: &str, bytes: &[u8]) -> Result<PathBuf, String> {
        let _guards = self.guard_root().map_err(|e| e.to_string())?;
        let digest = sha256_hex(bytes);
        let path = self.root.join(format!("{prefix}{}.png", &digest[..16]));
        let path_str = path.to_str().ok_or("非法缓存路径")?;
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                if !regular(&meta)
                    || !meta.is_file()
                    || sha256_hex(&fs::read(&path).map_err(|e| e.to_string())?) != digest
                {
                    return Err("缓存路径已被其他文件占用".into());
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                db.track_image(path_str, &digest)
                    .map_err(|e| e.to_string())?;
                write_new_image(&path, bytes).map_err(|e| e.to_string())?;
            }
            Err(e) => return Err(e.to_string()),
        }
        if !prefix.is_empty() {
            self.retain(&path);
        }
        Ok(path)
    }

    pub fn collect(&self, db: &FlintDb) {
        let Ok(pending) = db.pending_images() else {
            return;
        };
        if pending.is_empty() {
            return;
        }
        let Ok(_guards) = self.guard_root() else {
            return;
        };
        let Ok(active) = self.session.lock() else {
            return;
        };
        // A portable database can contain paths with earlier drive letters,
        // mixed separators or different case. Never probe arbitrary external paths.
        let Ok(references) = db.image_references() else {
            return;
        };
        let names: HashSet<_> = references
            .iter()
            .filter_map(|s| Path::new(s).file_name())
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .collect();
        for (raw, digest) in pending {
            let path = Path::new(&raw);
            let Some(name) = path.file_name() else {
                continue;
            };
            let name = name.to_string_lossy().to_ascii_lowercase();
            if active.contains(&name)
                || names.contains(&name)
                || digest.len() != 64
                || !digest.bytes().all(|c| c.is_ascii_hexdigit())
            {
                continue;
            }
            // Construct the path independently. Never join a user-controlled path.
            let Some(candidate) = ["", "clip_", "snip_"]
                .iter()
                .map(|prefix| self.root.join(format!("{prefix}{}.png", &digest[..16])))
                .find(|p| p.as_os_str() == path.as_os_str())
            else {
                continue;
            };
            let result = remove_verified(&candidate, &digest);
            if result.is_ok() || result.is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
                let _ = db.forget_image(&raw);
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn remove_verified(path: &Path, digest: &str) -> io::Result<()> {
    use std::ffi::CString;
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let name = CString::new(path.file_name().ok_or(io::ErrorKind::InvalidInput)?.as_encoded_bytes())?;
    let dir = File::options().read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW_ANY).open(parent)?;
    let open = || -> io::Result<File> {
        // The basename has no separators. Both opens and unlink use the same directory.
        let fd = unsafe {
            libc::openat(dir.as_raw_fd(), name.as_ptr(),
                libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NONBLOCK | libc::O_NOFOLLOW)
        };
        if fd < 0 { return Err(io::Error::last_os_error()); }
        Ok(unsafe { File::from_raw_fd(fd) })
    };
    let mut file = open()?;
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if sha256_hex(&bytes) != digest {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let current = open()?.metadata()?;
    if before.dev() != current.dev() || before.ino() != current.ino() ||
        current.nlink() != 1 || before.mtime() != current.mtime() ||
        before.mtime_nsec() != current.mtime_nsec() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn remove_verified(path: &Path, digest: &str) -> io::Result<()> {
    use std::io::Read;
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // GENERIC_READ | DELETE, no sharing with writers or other deleters.
        options
            .access_mode(0x80010000)
            .share_mode(1)
            .custom_flags(0x00200000);
    }
    let meta = fs::symlink_metadata(path)?;
    if !regular(&meta) || !meta.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut file = options.open(path)?;
    if !regular(&file.metadata()?) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if sha256_hex(&bytes) != digest {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
        };
        let disposition = FILE_DISPOSITION_INFO {
            DeleteFile: true.into(),
        };
        // The handle remains open from validation through marking for deletion.
        unsafe {
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileDispositionInfo,
                (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                std::mem::size_of_val(&disposition) as u32,
            )
        }
        .map_err(|_| io::Error::last_os_error())
    }
    #[cfg(not(windows))]
    fs::remove_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(f: impl FnOnce(&Path, &ImageCache, &FlintDb)) {
        let base = std::env::temp_dir().canonicalize().unwrap().join(format!("flint-cache-{}", uuid::Uuid::new_v4()));
        let cache = ImageCache::new(base.join("images"));
        fs::create_dir_all(&cache.root).unwrap();
        let db = FlintDb::open(base.join("test.db")).unwrap();
        f(&base, &cache, &db);
        drop(db);
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_rejects_linked_cache_roots_and_leaf_files() {
        use std::os::unix::fs::symlink;
        fixture(|base, cache, db| {
            let path = cache.store(db, "", b"owned").unwrap();
            let orig = base.join("original.png");
            fs::rename(&path, &orig).unwrap();
            symlink(&orig, &path).unwrap();
            cache.collect(db);
            assert!(path.is_symlink());
            fs::remove_file(&path).unwrap();
            fs::hard_link(&orig, &path).unwrap();
            cache.collect(db);
            assert!(path.exists());
            fs::remove_file(&path).unwrap();
            fs::remove_dir(&cache.root).unwrap();
            symlink(base, &cache.root).unwrap();
            assert!(cache.store(db, "", b"unsafe").is_err());
            assert_eq!(fs::read(orig).unwrap(), b"owned");
        });
    }

    fn record(db: &FlintDb, path: &Path, bytes: &[u8], limit: usize) -> i64 {
        db.upsert_clipboard_item(
            "image",
            path.to_str().unwrap(),
            "sample",
            &sha256_hex(bytes),
            None,
            limit,
        )
        .unwrap()
        .id
    }

    #[test]
    fn interrupted_write_never_publishes_partial_or_empty_output() {
        let dir = std::env::temp_dir().join(format!("flint-write-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let dest = dir.join("out.png");
        let result = publish_new(&dest, |f| {
            f.write_all(b"partial")?;
            Err(io::ErrorKind::Interrupted.into())
        });
        assert!(result.is_err());
        assert!(write_new_image(&dest, b"").is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn single_delete_and_clear_preserve_shared_and_pinned_images() {
        fixture(|_, cache, db| {
            let a = cache.store(db, "", b"shared").unwrap();
            let id = record(db, &a, b"shared", 0);
            let other = record(db, &a, b"alias", 0);
            db.toggle_pin_clipboard(other).unwrap();
            db.delete_clipboard_item(id).unwrap();
            cache.collect(db);
            assert!(a.is_file());
            let b = cache.store(db, "", b"other").unwrap();
            record(db, &b, b"other", 0);
            db.clear_unpinned_clipboard().unwrap();
            cache.collect(db);
            assert!(a.is_file() && !b.exists());
            db.delete_clipboard_item(other).unwrap();
            cache.collect(db);
            assert!(!a.exists());
        });
    }

    #[test]
    fn pruning_and_session_leases_survive_until_restart() {
        fixture(|base, cache, db| {
            let a = cache.store(db, "", b"one").unwrap();
            record(db, &a, b"one", 1);
            let b = cache.store(db, "", b"two").unwrap();
            record(db, &b, b"two", 1);
            cache.collect(db);
            assert!(!a.exists() && b.exists());
            cache.retain(&b);
            db.clear_unpinned_clipboard().unwrap();
            let clip = cache.store(db, "clip_", b"clip").unwrap();
            let snip = cache.store(db, "snip_", b"snip").unwrap();
            cache.collect(db);
            assert!(b.exists() && clip.exists() && snip.exists());
            let reopened = FlintDb::open(base.join("test.db")).unwrap();
            ImageCache::new(cache.root.clone()).collect(&reopened);
            assert!(!b.exists() && !clip.exists() && !snip.exists());
        });
    }

    #[test]
    fn cleanup_ignores_unknown_outputs_external_and_changed_files() {
        fixture(|base, cache, db| {
            let a = cache.store(db, "", b"owned").unwrap();
            fs::write(&a, b"replaced").unwrap();
            let external = base.join(format!("{}.png", &sha256_hex(b"user")[..16]));
            let unknown = cache.root.join("1234567890abcdef.png");
            let output = cache.root.join("x.flint-png.png");
            for path in [&external, &unknown, &output] {
                fs::write(path, b"user").unwrap();
            }
            db.track_image(external.to_str().unwrap(), &sha256_hex(b"user"))
                .unwrap();
            db.track_image(
                cache
                    .root
                    .join("..")
                    .join(external.file_name().unwrap())
                    .to_str()
                    .unwrap(),
                &sha256_hex(b"user"),
            )
            .unwrap();
            db.track_image(output.to_str().unwrap(), &sha256_hex(b"user"))
                .unwrap();
            cache.collect(db);
            assert!(a.exists() && external.exists() && unknown.exists() && output.exists());
        });
    }

    #[cfg(windows)]
    #[test]
    fn junction_root_refuses_publication_and_cleanup() {
        fixture(|base, cache, db| {
            let external = base.join("outside");
            fs::rename(&cache.root, &external).unwrap();
            let name = format!("{}.png", &sha256_hex(b"original")[..16]);
            let original = external.join(&name);
            fs::write(&original, b"original").unwrap();
            let result = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "New-Item -ItemType Junction -Path $env:FLINT_LINK -Target $env:FLINT_REAL -ErrorAction Stop"])
                .env("FLINT_LINK", &cache.root)
                .env("FLINT_REAL", &external)
                .output().unwrap();
            assert!(result.status.success(), "{result:?}");
            db.track_image(
                cache.root.join(name).to_str().unwrap(),
                &sha256_hex(b"original"),
            )
            .unwrap();
            assert!(cache.store(db, "", b"new").is_err());
            cache.collect(db);
            assert_eq!(fs::read(&original).unwrap(), b"original");
            fs::remove_dir(&cache.root).unwrap();
        });
    }

    #[test]
    fn preview_does_not_pin_images_until_restart() {
        fixture(|_, cache, db| {
            let path = cache.store(db, "", b"preview").unwrap();
            let id = record(db, &path, b"preview", 0);
            cache.preview(|| {
                assert!(cache.session.try_lock().is_err());
                assert_eq!(fs::read(&path).unwrap(), b"preview");
            });
            db.delete_clipboard_item(id).unwrap();
            cache.collect(db);
            assert!(!path.exists());
        });
    }

    #[test]
    fn failed_insert_leaves_only_unreferenced_image_for_retry() {
        fixture(|_, cache, db| {
            let path = cache.store(db, "", b"pending").unwrap();
            assert!(db
                .upsert_clipboard_item(
                    "invalid",
                    path.to_str().unwrap(),
                    "test",
                    &sha256_hex(b"pending"),
                    None,
                    1
                )
                .is_err());
            cache.collect(db);
            assert!(!path.exists());
        });
    }

    #[test]
    fn publication_and_reference_are_serialized_with_collection() {
        fixture(|base, cache, _| {
            let lock = Mutex::new(FlintDb::open(base.join("concurrent.db")).unwrap());
            let writer = lock.lock().unwrap();
            let path = cache.store(&writer, "", b"pending").unwrap();
            std::thread::scope(|scope| {
                let collector = scope.spawn(|| cache.collect(&lock.lock().unwrap()));
                record(&writer, &path, b"pending", 0);
                drop(writer);
                collector.join().unwrap();
            });
            let db = lock.lock().unwrap();
            assert!(path.exists());
            let alias = cache.root.join(".").join(path.file_name().unwrap());
            let other = record(&db, &alias, b"alias", 0);
            db.toggle_pin_clipboard(other).unwrap();
            db.clear_unpinned_clipboard().unwrap();
            cache.collect(&db);
            assert!(path.exists());
        });
    }

    #[cfg(windows)]
    #[test]
    fn locked_file_is_retried() {
        use std::os::windows::fs::OpenOptionsExt;
        fixture(|_, cache, db| {
            let path = cache.store(db, "", b"locked").unwrap();
            let lock = File::options()
                .read(true)
                .share_mode(1)
                .open(&path)
                .unwrap();
            cache.collect(db);
            assert!(path.exists() && !db.pending_images().unwrap().is_empty());
            drop(lock);
            cache.collect(db);
            assert!(!path.exists());
        });
    }
}
