//! Finding the folders below another one, the nearest first.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use ignore::Match;
use ignore::gitignore::Gitignore;
use subvert::walk::is_version_control;

/// A search that can be interrupted. It leaves out what git ignores.
#[derive(Debug)]
pub struct Search {
    pub base: PathBuf,
    /// Whether it finds hidden folders too.
    pub hidden: bool,
    /// Paths from `base`.
    pub found: Vec<String>,
    to_read: VecDeque<Folder>,
}

#[derive(Debug)]
struct Folder {
    path: PathBuf,
    rules: Option<Rc<Rules>>,
}

/// The `.gitignore` in a folder, and those in the folders above.
#[derive(Debug)]
struct Rules {
    here: Gitignore,
    above: Option<Rc<Rules>>,
}

impl Search {
    pub fn new(base: &Path, hidden: bool) -> Search {
        let start = Folder {
            path: base.to_path_buf(),
            rules: rules_above(base),
        };
        Search {
            base: base.to_path_buf(),
            hidden,
            found: Vec::new(),
            to_read: [start].into(),
        }
    }

    /// Searches until there is nothing left, or `time` is up.
    pub fn go_on(&mut self, time: Duration) {
        let start = Instant::now();
        while start.elapsed() < time && self.read_next() {}
    }

    /// Reads one more folder, if there is one.
    pub fn read_next(&mut self) -> bool {
        let Some(folder) = self.to_read.pop_front() else {
            return false;
        };
        for inside in folder.folders(self.hidden) {
            let name = inside.path.strip_prefix(&self.base).ok();
            self.found
                .extend(name.and_then(Path::to_str).map(str::to_owned));
            self.to_read.push_back(inside);
        }
        true
    }
}

impl Folder {
    /// The folders in this one, by name. Links do not count.
    fn folders(&self, hidden: bool) -> Vec<Folder> {
        let entries: Vec<_> = fs::read_dir(&self.path)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        let has_rules = entries.iter().any(|e| e.file_name() == ".gitignore");
        let rules = match has_rules {
            true => Some(Rules::add(&self.path, self.rules.clone())),
            false => self.rules.clone(),
        };
        let mut paths: Vec<PathBuf> = entries
            .iter()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .filter(|entry| !is_version_control(&entry.file_name()))
            .filter(|entry| hidden || !entry.file_name().as_encoded_bytes().starts_with(b"."))
            .map(fs::DirEntry::path)
            .filter(|path| !rules.as_ref().is_some_and(|rules| rules.ignore(path)))
            .collect();
        paths.sort();
        let folder = |path| Folder {
            path,
            rules: rules.clone(),
        };
        paths.into_iter().map(folder).collect()
    }
}

impl Rules {
    fn add(folder: &Path, above: Option<Rc<Rules>>) -> Rc<Rules> {
        let (here, _) = Gitignore::new(folder.join(".gitignore"));
        Rc::new(Rules { here, above })
    }

    fn ignore(&self, folder: &Path) -> bool {
        match self.here.matched(folder, true) {
            Match::Ignore(_) => true,
            Match::Whitelist(_) => false,
            Match::None => self
                .above
                .as_ref()
                .is_some_and(|above| above.ignore(folder)),
        }
    }
}

/// What the project that `folder` is in says about ignoring it.
fn rules_above(folder: &Path) -> Option<Rc<Rules>> {
    let above: Vec<&Path> = folder.ancestors().skip(1).collect();
    let root = above.iter().position(|path| path.join(".git").exists())?;
    let with_rules = above[..=root]
        .iter()
        .rev()
        .filter(|path| path.join(".gitignore").is_file());
    with_rules.fold(None, |rules, path| Some(Rules::add(path, rules)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::folder;

    #[test]
    fn near_folders_come_first_and_ignored_ones_never() {
        let dir = folder(&[
            (".git/hooks/x", ""),
            (".gitignore", "target/\n/out\n*.d\n"),
            (".cache/x", ""),
            ("a/.gitignore", "!keep.d\nlocal\n"),
            ("a/b/c/x", ""),
            ("a/keep.d/x", ""),
            ("a/lose.d/x", ""),
            ("a/local/x", ""),
            ("a/out/x", ""),
            ("a/target/x", ""),
            ("out/x", ""),
            ("z/local/x", ""),
            ("file", ""),
        ]);
        let cases: [(&str, bool, &[&str]); 5] = [
            (
                "",
                false,
                &["a", "z", "a/b", "a/keep.d", "a/out", "z/local", "a/b/c"],
            ),
            (
                "",
                true,
                &[
                    ".cache", "a", "z", "a/b", "a/keep.d", "a/out", "z/local", "a/b/c",
                ],
            ),
            ("a", false, &["b", "keep.d", "out", "b/c"]),
            ("z", false, &["local"]),
            ("nowhere", false, &[]),
        ];
        for (base, hidden, want) in cases {
            let mut search = Search::new(&dir.path().join(base), hidden);
            while search.read_next() {}
            assert_eq!(search.found, want, "{base:?} {hidden}");
        }
    }

    #[test]
    fn an_interrupted_search_goes_on() {
        let dir = folder(&[("a/b/c/d/x", "")]);
        let mut search = Search::new(dir.path(), false);
        search.go_on(Duration::ZERO);
        assert!(search.found.is_empty());
        search.read_next();
        assert_eq!(search.found, ["a"]);
        search.go_on(Duration::from_secs(10));
        assert_eq!(search.found, ["a", "a/b", "a/b/c", "a/b/c/d"]);
    }
}
