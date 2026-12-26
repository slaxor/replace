//! Changing files without losing them halfway.

use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf, is_separator};

use tempfile::Builder;

use crate::platform;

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
/// a full disk or an interruption leaves the old one intact. If subvert gets
/// killed, that file stays behind as `.subvert-` and some letters.
pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    let path = fs::canonicalize(path)?;
    ensure_writable(&path)?;
    let metadata = fs::metadata(&path)?;
    let folder = path.parent().unwrap_or(Path::new("/"));
    let mut file = Builder::new().prefix(".subvert-").tempfile_in(folder)?;
    file.write_all(content)?;
    platform::copy_owner(file.as_file(), &metadata)?;
    file.as_file().set_permissions(metadata.permissions())?;
    file.persist(&path)?;
    Ok(())
}

/// `path` with `name` as its last component.
pub fn with_name(path: &Path, name: &[u8]) -> io::Result<PathBuf> {
    let leaves = matches!(name, b"" | b"." | b"..");
    let separated = name.iter().any(|&byte| is_separator(char::from(byte)));
    match platform::name(name) {
        Some(name) if !leaves && !separated => Ok(path.with_file_name(name)),
        _ => {
            let name = String::from_utf8_lossy(name);
            let message = format!("{name:?} is not a file name");
            Err(io::Error::new(ErrorKind::InvalidInput, message))
        }
    }
}

/// Fails if there is something at `to`, even a dangling link, unless it
/// is `from` itself in another case, or if nothing can be there.
pub fn ensure_free(from: &Path, to: &Path) -> io::Result<()> {
    match fs::symlink_metadata(to) {
        Ok(_) if is_same_name(from, to) => Ok(()),
        Ok(_) => Err(taken(to)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// The error for a name that something else has.
pub fn taken(name: &Path) -> io::Error {
    let message = format!("{} exists", name.display());
    io::Error::new(ErrorKind::AlreadyExists, message)
}

/// Tells what a series of renames would do, without doing it.
#[derive(Debug, Default)]
pub struct Rehearsal {
    given_up: HashSet<PathBuf>,
    taken: HashSet<PathBuf>,
}

impl Rehearsal {
    /// Fails if [`rename`] would, after the renames before this one.
    pub fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        if self.taken.contains(to) {
            return Err(taken(to));
        }
        if !self.given_up.contains(to) {
            ensure_free(from, to)?;
        }
        self.given_up.insert(from.to_path_buf());
        self.given_up.remove(to);
        self.taken.insert(to.to_path_buf());
        Ok(())
    }
}

fn is_same_name(a: &Path, b: &Path) -> bool {
    let folded = |path: &Path| path.to_string_lossy().to_lowercase();
    platform::IGNORES_CASE && folded(a) == folded(b)
}

/// Renames `from` to `to`, unless `to` exists.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    ensure_free(from, to)?;
    fs::rename(from, to)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs::Permissions;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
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
