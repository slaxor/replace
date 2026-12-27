//! Picking a folder, by going through them or by typing parts of its path.

use std::path::{Path, PathBuf, is_separator};
use std::time::Duration;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher};

use crate::search::Search;

/// What leads to the parent folder.
pub const PARENT: &str = "^";

/// How long a key may keep the user waiting. The next one goes on from
/// there, so in a huge tree far folders show up a little later.
const PATIENCE: Duration = Duration::from_millis(100);

/// The folders to pick from while the Folder field has the focus.
#[derive(Debug, Default)]
pub struct Picker {
    /// What this shows the folders for.
    typed: Option<String>,
    base: PathBuf,
    below: Option<Search>,
    names: Vec<String>,
    selected: Option<usize>,
}

impl Picker {
    /// Shows what fits `typed`: the folders in `folder` if that is what is
    /// typed, otherwise those anywhere below that look like it. Returns
    /// whether that is something else than before.
    pub fn look(&mut self, folder: &Path, typed: &str) -> bool {
        if self.typed.as_deref() == Some(typed) {
            return false;
        }
        self.typed = Some(typed.to_owned());
        match is_typing(folder, typed) {
            true => self.search(typed),
            false => self.list(folder),
        }
        true
    }

    /// Paths from the folder they are in, or [`PARENT`].
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, row: usize) {
        self.selected = (row < self.names.len()).then_some(row);
    }

    /// Selects the folder that many further on, the first if none is.
    pub fn step(&mut self, by: isize) {
        let Some(last) = self.names.len().checked_sub(1) else {
            return;
        };
        let next = |row: usize| row.saturating_add_signed(by).min(last);
        self.selected = Some(self.selected.map_or(0, next));
    }

    /// The path of the folder selected.
    pub fn picked(&self) -> Option<PathBuf> {
        let name = self.names.get(self.selected?)?;
        match name.as_str() {
            PARENT => self.base.parent().map(Path::to_path_buf),
            name => Some(self.base.join(name)),
        }
    }

    fn list(&mut self, folder: &Path) {
        let up = folder.parent().map(|_| PARENT.to_owned());
        let mut search = Search::new(folder, false);
        search.read_next();
        self.names = up.into_iter().chain(search.found).collect();
        self.selected = None;
        self.base = folder.to_path_buf();
        self.below = None;
    }

    /// Selects the best match, unless `typed` is a folder as it is.
    fn search(&mut self, typed: &str) {
        let (base, rest) = split(typed);
        let hidden = rest.starts_with('.');
        let same = |search: &Search| (search.base.as_path(), search.hidden) == (base, hidden);
        let known = self.below.take().filter(same);
        let mut below = known.unwrap_or_else(|| Search::new(base, hidden));
        below.go_on(PATIENCE);
        self.names = best(&below.found, rest);
        self.below = Some(below);
        self.base = base.to_path_buf();
        self.selected = None;
        if !Path::new(typed).is_dir() {
            self.select(0);
        }
    }
}

/// Whether `typed` is something else than the current `folder`.
pub fn is_typing(folder: &Path, typed: &str) -> bool {
    typed != folder.to_string_lossy()
}

/// `folder` as text, ready for a name in it to follow.
pub fn ready_for_name(folder: &Path) -> String {
    let mut text = folder.to_string_lossy().into_owned();
    if !text.ends_with(is_separator) {
        text.push(std::path::MAIN_SEPARATOR);
    }
    text
}

/// The longest part of `typed` that is a folder, and what comes after it.
fn split(typed: &str) -> (&Path, &str) {
    let ends = typed.rmatch_indices(is_separator).map(|(at, _)| at + 1);
    let mut parts = ends.map(|end| typed.split_at(end));
    let found = parts.find(|(base, _)| Path::new(base).is_dir());
    let (base, rest) = found.unwrap_or(("", typed));
    let base = if base.is_empty() { "." } else { base };
    (Path::new(base), rest)
}

/// Those of `folders` that `typed` fits, the best first.
fn best(folders: &[String], typed: &str) -> Vec<String> {
    let pattern = Pattern::parse(typed, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let matches = pattern.match_list(folders, &mut matcher);
    matches.into_iter().map(|(name, _)| name.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::folder;
    use tempfile::TempDir;

    fn project() -> TempDir {
        folder(&[
            (".gitignore", "target/"),
            (".gitea/workflows/ci.yml", ""),
            (".git/hooks/x", ""),
            ("target/doc/x", ""),
            ("cli/src/tui/draw.rs", ""),
            ("cli/tests/x", ""),
            ("gui/src/window/draw.rs", ""),
            ("client", ""),
        ])
    }

    #[test]
    fn what_is_typed_need_not_be_exact() {
        let dir = project();
        let all = [
            "cli",
            "gui",
            "cli/src",
            "cli/tests",
            "gui/src",
            "cli/src/tui",
            "gui/src/window",
        ];
        let cases: [(&str, &[&str], Option<&str>); 11] = [
            ("", &["^", "cli", "gui"], None),
            ("/", &all, None),
            ("/tui", &["cli/src/tui"], Some("cli/src/tui")),
            ("/clui", &["cli/src/tui"], Some("cli/src/tui")),
            ("/g/w", &["gui/src/window"], Some("gui/src/window")),
            ("/cli/s", &["src", "src/tui", "tests"], Some("cli/src")),
            ("/cli/src", &["src", "src/tui"], None),
            ("/.gt", &[".gitea", ".gitea/workflows"], Some(".gitea")),
            ("/target", &[], None),
            ("/client", &[], None),
            ("/nope/window", &[], None),
        ];
        let base = dir.path();
        for (typed, names, picked) in cases {
            let mut picker = Picker::default();
            picker.look(base, &format!("{}{typed}", base.display()));
            assert_eq!(picker.names(), names, "{typed:?}");
            assert_eq!(
                picker.picked(),
                picked.map(|path| base.join(path)),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn one_after_the_other_is_the_same_as_at_once() {
        let dir = project();
        let base = dir.path().display();
        let mut typing = Picker::default();
        for typed in [
            "", "/", "/c", "/cl", "/cli", "/cli/", "/cli/t", "/.g", "/g", "",
        ] {
            let typed = format!("{base}{typed}");
            typing.look(dir.path(), &typed);
            let mut at_once = Picker::default();
            at_once.look(dir.path(), &typed);
            assert_eq!(typing.names(), at_once.names(), "{typed:?}");
            assert_eq!(typing.picked(), at_once.picked(), "{typed:?}");
        }
    }

    #[test]
    fn going_through_the_folders() {
        let dir = project();
        let mut picker = Picker::default();
        picker.look(dir.path(), &dir.path().display().to_string());
        let parent = dir.path().parent().expect("a parent");
        let (cli, gui) = (dir.path().join("cli"), dir.path().join("gui"));
        for (step, want) in [(1, parent), (1, &cli), (1, &gui), (1, &gui), (-1, &cli)] {
            picker.step(step);
            assert_eq!(picker.picked().as_deref(), Some(want));
        }
    }
}
