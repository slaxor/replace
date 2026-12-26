//! Finding the files and directories to work on.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use ignore::{DirEntry, Error, WalkBuilder};

const VERSION_CONTROL: [&str; 5] = [".git", ".hg", ".svn", ".bzr", ".jj"];

/// What to leave out of a [`walk`].
#[derive(Clone, Debug, Default)]
pub struct Filter {
    /// Leave out what git ignores.
    pub gitignore: bool,
    /// Patterns to leave out, in the syntax of `.gitignore`.
    pub exclude: Vec<String>,
    /// Files with such patterns.
    pub exclude_from: Vec<PathBuf>,
    /// The directory that patterns with a slash start from, the current
    /// one if None.
    pub base: Option<PathBuf>,
}

impl Filter {
    fn excluded(&self) -> Result<Gitignore, Error> {
        let base = self.base.clone().map_or_else(env::current_dir, Ok)?;
        let mut builder = GitignoreBuilder::new(base);
        for file in &self.exclude_from {
            if let Some(error) = builder.add(file) {
                return Err(error);
            }
        }
        for pattern in &self.exclude {
            builder.add_line(None, pattern)?;
        }
        builder.build()
    }
}

/// A file, directory or link found by [`walk`].
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// Whether it is a regular file. Links count only if they were
    /// named in the call, not when found on the way.
    pub is_file: bool,
}

/// Everything in and below `paths`, parents before their children.
///
/// Links are not followed, and version control directories are never
/// entered. Paths that cannot be read are errors among the entries.
///
/// # Panics
///
/// If `paths` is empty.
pub fn walk(
    paths: &[PathBuf],
    filter: &Filter,
) -> Result<impl Iterator<Item = Result<Entry, Error>> + use<>, Error> {
    let excluded = filter.excluded()?;
    let roots = without_nested(paths);
    let (first, rest) = roots.split_first().expect("at least one path");
    let mut builder = WalkBuilder::new(first);
    for path in rest {
        builder.add(path);
    }
    builder
        .standard_filters(false)
        .parents(filter.gitignore)
        .git_ignore(filter.gitignore)
        .git_exclude(filter.gitignore)
        .git_global(filter.gitignore)
        .require_git(false)
        .sort_by_file_name(Ord::cmp)
        .filter_entry(move |entry| entry.depth() == 0 || !is_left_out(entry, &excluded));
    Ok(builder.build().map(|entry| entry.map(Entry::from)))
}

impl From<DirEntry> for Entry {
    fn from(entry: DirEntry) -> Entry {
        let is_file = match entry.depth() {
            0 => entry.path().is_file(),
            _ => entry.file_type().is_some_and(|kind| kind.is_file()),
        };
        Entry {
            is_file,
            path: entry.into_path(),
        }
    }
}

/// Whether `name` is that of a version control directory like `.git`.
pub fn is_version_control(name: &OsStr) -> bool {
    VERSION_CONTROL.iter().any(|known| name == *known)
}

fn is_left_out(entry: &DirEntry, excluded: &Gitignore) -> bool {
    let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
    is_version_control(entry.file_name()) || excluded.matched(entry.path(), is_dir).is_ignore()
}

/// `paths` without those inside another one, which would be visited twice.
fn without_nested(paths: &[PathBuf]) -> Vec<&PathBuf> {
    let real: Vec<PathBuf> = paths.iter().map(|path| real_path(path)).collect();
    let is_nested = |i: usize| {
        real.iter().enumerate().any(|(other, outer)| {
            other != i && real[i].starts_with(outer) && (real[i] != *outer || other < i)
        })
    };
    (0..paths.len())
        .filter(|&i| !is_nested(i))
        .map(|i| &paths[i])
        .collect()
}

fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    const FILES: [&str; 7] = [
        ".git/config",
        ".gitea/ci.yml",
        "a.lock",
        "a.txt",
        "src/b.txt",
        "src/gen/c.txt",
        "target/d.txt",
    ];

    fn tree() -> TempDir {
        let dir = TempDir::new().expect("a directory");
        for file in FILES {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
            fs::write(path, "").expect("write");
        }
        fs::write(dir.path().join(".gitignore"), "/target\n").expect("write");
        fs::write(dir.path().join("excludes"), "# generated\ngen/\n").expect("write");
        symlink("a.txt", dir.path().join("link")).expect("symlink");
        dir
    }

    fn files(dir: &TempDir, paths: &[&str], filter: &Filter) -> Vec<String> {
        let paths: Vec<PathBuf> = paths.iter().map(|path| dir.path().join(path)).collect();
        walk(&paths, filter)
            .expect("a valid filter")
            .map(|entry| entry.expect("a readable entry"))
            .filter(|entry| entry.is_file)
            .map(|entry| {
                let path = entry.path.strip_prefix(dir.path()).expect("in the tree");
                path.display().to_string()
            })
            .filter(|path| path != ".gitignore" && path != "excludes")
            .collect()
    }

    #[test]
    fn filters_leave_files_out() {
        let dir = tree();
        let exclude = |patterns: &[&str]| Filter {
            exclude: patterns.iter().map(|&p| p.to_owned()).collect(),
            ..Filter::default()
        };
        let cases: [(&str, Filter, &[&str]); 7] = [
            (
                "only version control by default",
                Filter::default(),
                &FILES[1..],
            ),
            (
                "gitignore",
                Filter {
                    gitignore: true,
                    ..Filter::default()
                },
                &FILES[1..6],
            ),
            (
                "file pattern",
                exclude(&["*.txt"]),
                &[".gitea/ci.yml", "a.lock"],
            ),
            (
                "directory patterns",
                exclude(&["src/", "target"]),
                &[".gitea/ci.yml", "a.lock", "a.txt"],
            ),
            (
                "pattern with an exception",
                exclude(&["*.txt", "!b.txt"]),
                &[".gitea/ci.yml", "a.lock", "src/b.txt"],
            ),
            (
                "pattern from the base",
                Filter {
                    exclude: vec!["/src/gen/".into(), "/b.txt".into()],
                    base: Some(dir.path().to_path_buf()),
                    ..Filter::default()
                },
                &[
                    ".gitea/ci.yml",
                    "a.lock",
                    "a.txt",
                    "src/b.txt",
                    "target/d.txt",
                ],
            ),
            (
                "patterns from a file",
                Filter {
                    exclude_from: vec![dir.path().join("excludes")],
                    ..Filter::default()
                },
                &[
                    ".gitea/ci.yml",
                    "a.lock",
                    "a.txt",
                    "src/b.txt",
                    "target/d.txt",
                ],
            ),
        ];
        for (name, filter, want) in cases {
            assert_eq!(files(&dir, &[""], &filter), want, "{name}");
        }
    }

    #[test]
    fn visits_every_file_once() {
        let dir = tree();
        let cases: [(&[&str], &[&str]); 5] = [
            (&["src", "src/b.txt"], &["src/b.txt", "src/gen/c.txt"]),
            (&["src/gen", "src"], &["src/b.txt", "src/gen/c.txt"]),
            (&["a.txt", "a.txt"], &["a.txt"]),
            (&["a.txt", "a.lock"], &["a.txt", "a.lock"]),
            (&["link"], &["link"]),
        ];
        for (paths, want) in cases {
            assert_eq!(files(&dir, paths, &Filter::default()), want, "{paths:?}");
        }
    }

    #[test]
    fn missing_paths_and_exclude_files_are_errors() {
        let missing = PathBuf::from("/no/such/path");
        let filter = Filter {
            exclude_from: vec![missing.clone()],
            ..Filter::default()
        };
        assert!(walk(&[".".into()], &filter).is_err());
        let mut entries = walk(&[missing], &Filter::default()).expect("a valid filter");
        assert!(entries.next().expect("an entry").is_err());
    }
}
