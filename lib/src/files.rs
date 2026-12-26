//! Changing files without losing them halfway.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, fchown};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

/// The content of the file at `path`, or None if it is binary, by the
/// same sign git and grep use.
pub fn read_text(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let content = fs::read(path)?;
    Ok((!content.contains(&0)).then_some(content))
}

/// Fails if the file at `path` is read-only.
pub fn ensure_writable(path: &Path) -> io::Result<()> {
    if fs::metadata(path)?.permissions().readonly() {
        return Err(io::Error::new(ErrorKind::PermissionDenied, "read-only"));
    }
    Ok(())
}

/// Replaces the content of the file at `path`, keeping its owner and
/// permissions. The new content goes to a temporary file first, so that
/// a full disk or an interruption leaves the old one intact.
pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    let path = fs::canonicalize(path)?;
    ensure_writable(&path)?;
    let metadata = fs::metadata(&path)?;
    let mut file = NamedTempFile::new_in(path.parent().unwrap_or(Path::new("/")))?;
    file.write_all(content)?;
    let created = file.as_file().metadata()?;
    if (created.uid(), created.gid()) != (metadata.uid(), metadata.gid()) {
        fchown(file.as_file(), Some(metadata.uid()), Some(metadata.gid()))?;
    }
    file.as_file().set_permissions(metadata.permissions())?;
    file.persist(&path)?;
    Ok(())
}

/// `path` with `name` as its last component.
pub fn with_name(path: &Path, name: &[u8]) -> io::Result<PathBuf> {
    if matches!(name, b"" | b"." | b"..") || name.contains(&b'/') {
        let name = String::from_utf8_lossy(name);
        let message = format!("{name:?} is not a file name");
        return Err(io::Error::new(ErrorKind::InvalidInput, message));
    }
    Ok(path.with_file_name(OsStr::from_bytes(name)))
}

/// Fails if there is something at `path`, even a dangling link.
pub fn ensure_free(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        let message = format!("{} exists", path.display());
        return Err(io::Error::new(ErrorKind::AlreadyExists, message));
    }
    Ok(())
}

/// Renames `from` to `to`, unless `to` exists.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    ensure_free(to)?;
    fs::rename(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use tempfile::TempDir;

    fn file(dir: &TempDir, name: &str, mode: u32) -> PathBuf {
        let path = dir.path().join(name);
        fs::write(&path, "old").expect("write");
        fs::set_permissions(&path, Permissions::from_mode(mode)).expect("chmod");
        path
    }

    #[test]
    fn write_keeps_permissions() {
        let dir = TempDir::new().expect("a directory");
        for mode in [0o644, 0o755, 0o600] {
            let path = file(&dir, "file", mode);
            write(&path, b"new").expect("written");
            let metadata = fs::metadata(&path).expect("metadata");
            assert_eq!(metadata.mode() & 0o777, mode, "{mode:o}");
            assert_eq!(fs::read(&path).expect("read"), b"new", "{mode:o}");
        }
    }

    #[test]
    fn write_refuses_read_only_files() {
        let dir = TempDir::new().expect("a directory");
        let path = file(&dir, "file", 0o444);
        let error = write(&path, b"new").expect_err("read-only");
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&path).expect("read"), b"old");
    }

    #[test]
    fn write_goes_through_links() {
        let dir = TempDir::new().expect("a directory");
        let path = file(&dir, "file", 0o644);
        let link = dir.path().join("link");
        symlink("file", &link).expect("symlink");
        write(&link, b"new").expect("written");
        assert!(link.is_symlink());
        assert_eq!(fs::read(&path).expect("read"), b"new");
    }

    #[test]
    fn rename_does_not_overwrite() {
        let dir = TempDir::new().expect("a directory");
        let from = file(&dir, "from", 0o644);
        let taken = file(&dir, "taken", 0o644);
        let dangling = dir.path().join("dangling");
        symlink("nowhere", &dangling).expect("symlink");
        for to in [taken, dangling] {
            let error = rename(&from, &to).expect_err("taken");
            assert_eq!(error.kind(), ErrorKind::AlreadyExists, "{}", to.display());
        }
        rename(&from, &dir.path().join("free")).expect("renamed");
        assert!(!from.exists());
    }

    #[test]
    fn names_stay_in_their_directory() {
        let path = Path::new("dir/old");
        let renamed = with_name(path, b"new").expect("a name");
        assert_eq!(renamed, Path::new("dir/new"));
        for name in ["", ".", "..", "a/b"] {
            assert!(with_name(path, name.as_bytes()).is_err(), "{name:?}");
        }
    }
}
