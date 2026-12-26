//! What differs between Unix and Windows.

#[cfg(unix)]
mod system {
    use std::ffi::OsString;
    use std::fs::{File, Metadata};
    use std::io;
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::fs::{MetadataExt, fchown};

    /// Names that differ in case are different files.
    pub const IGNORES_CASE: bool = false;

    /// The file name made of `bytes`, None if there cannot be one.
    pub fn name(bytes: &[u8]) -> Option<OsString> {
        Some(OsString::from_vec(bytes.to_vec()))
    }

    /// Gives `file` the owner that `like` has.
    pub fn copy_owner(file: &File, like: &Metadata) -> io::Result<()> {
        let own = file.metadata()?;
        if (own.uid(), own.gid()) == (like.uid(), like.gid()) {
            return Ok(());
        }
        fchown(file, Some(like.uid()), Some(like.gid()))
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::OsString;
    use std::fs::{File, Metadata};
    use std::io;

    /// `Foo` and `foo` name the same file.
    pub const IGNORES_CASE: bool = true;

    /// The file name made of `bytes`, None if there cannot be one.
    pub fn name(bytes: &[u8]) -> Option<OsString> {
        std::str::from_utf8(bytes).ok().map(OsString::from)
    }

    /// New files get their owner from Windows.
    pub fn copy_owner(_file: &File, _like: &Metadata) -> io::Result<()> {
        Ok(())
    }
}

pub use system::{IGNORES_CASE, copy_owner, name};
