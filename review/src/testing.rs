//! What the tests of the front ends share.

use std::fs;

use tempfile::TempDir;

/// A folder with files of the given names and contents.
///
/// # Panics
///
/// If the files cannot be written.
pub fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().expect("a directory");
    for (name, content) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }
    dir
}
