//! What a replacement would do to a folder, and doing exactly that.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use subvert::walk::{Entry, Filter};
use subvert::{Replacer, apply, files};

use crate::form::Choices;

/// Everything the user chose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub folder: PathBuf,
    /// Where patterns with a slash start, the folder if None.
    pub base: Option<PathBuf>,
    pub old: String,
    pub new: String,
    pub choices: Choices,
    pub exclude: Vec<String>,
    pub except: Vec<String>,
}

impl Job {
    pub fn replacer(&self) -> io::Result<Replacer> {
        let new = match self.choices.regex {
            true => Replacer::with_regex,
            false => Replacer::new,
        };
        let replacer = new(&self.old, &self.new, self.choices.matching, &self.except)?;
        match self.choices.whole_words {
            true => replacer.whole_words(),
            false => Ok(replacer),
        }
    }

    pub fn filter(&self) -> Filter {
        Filter {
            gitignore: self.choices.gitignore,
            exclude: self.exclude.clone(),
            exclude_from: Vec::new(),
            base: self.base.clone().or_else(|| Some(self.folder.clone())),
        }
    }
}

/// What happens to one file or folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    pub is_file: bool,
    /// How many times the old text gets replaced in the file.
    pub replacements: usize,
    /// The new path, if the name changes.
    pub renamed: Option<PathBuf>,
    /// Why it will not work.
    pub problem: Option<String>,
    pub(crate) fingerprint: u64,
}

impl Item {
    /// Something that could not even be looked at.
    pub fn broken(path: &Path, problem: String) -> Item {
        Item {
            path: path.to_path_buf(),
            problem: Some(problem),
            ..Item::default()
        }
    }
}

/// What came of a plan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub replacements: usize,
    pub files: usize,
    pub renamed: usize,
    pub problems: Vec<String>,
}

impl Outcome {
    /// What `items` promise.
    pub fn expected(items: &[Item]) -> Outcome {
        let mut sum = Outcome::default();
        for item in items.iter().filter(|item| item.problem.is_none()) {
            sum.replacements += item.replacements;
            sum.files += usize::from(item.replacements > 0);
            sum.renamed += usize::from(item.renamed.is_some());
        }
        sum
    }

    pub fn is_nothing(&self) -> bool {
        self.replacements + self.renamed == 0
    }
}

/// What `job` does to `entry`, None if nothing. The folder itself keeps
/// its name.
pub fn plan(job: &Job, replacer: &Replacer, entry: &Entry) -> Option<Item> {
    let mut item = Item {
        path: entry.path.clone(),
        is_file: entry.is_file,
        ..Item::default()
    };
    if let Err(error) = examine(job, replacer, &mut item) {
        item.problem = Some(error.to_string());
    }
    let happens = item.replacements > 0 || item.renamed.is_some() || item.problem.is_some();
    happens.then_some(item)
}

fn examine(job: &Job, replacer: &Replacer, item: &mut Item) -> io::Result<()> {
    if item.is_file
        && let Some(content) = files::read_text(&item.path)?
    {
        item.replacements = replacer.edits(&content)?.len();
        item.fingerprint = fingerprint(&content);
    }
    if item.replacements > 0 {
        files::ensure_writable(&item.path)?;
    }
    if job.choices.rename && item.path != job.folder {
        item.renamed = replacer.new_path(&item.path)?;
    }
    match &item.renamed {
        Some(to) => files::ensure_free(&item.path, to),
        None => Ok(()),
    }
}

/// Does what `items` say, which have to list folders before what is in
/// them. Items with a problem are left alone, and so are files that
/// changed since they were planned.
pub fn carry_out(job: &Job, items: &[Item]) -> io::Result<Outcome> {
    let replacer = job.replacer()?;
    let items: Vec<&Item> = items.iter().filter(|i| i.problem.is_none()).collect();
    let mut outcome = Outcome::default();
    for item in items.iter().filter(|item| item.replacements > 0) {
        match replace_in(&replacer, item) {
            Ok(()) => {
                outcome.files += 1;
                outcome.replacements += item.replacements;
            }
            Err(error) => outcome.problems.push(problem(job, &item.path, &error)),
        }
    }
    for item in items.iter().rev() {
        let Some(to) = &item.renamed else { continue };
        match files::rename(&item.path, to) {
            Ok(()) => outcome.renamed += 1,
            Err(error) => outcome.problems.push(problem(job, &item.path, &error)),
        }
    }
    Ok(outcome)
}

fn replace_in(replacer: &Replacer, item: &Item) -> io::Result<()> {
    let content = files::read_text(&item.path)?.unwrap_or_default();
    if fingerprint(&content) != item.fingerprint {
        return Err(io::Error::other("changed since the preview, left alone"));
    }
    files::write(&item.path, &apply(&content, &replacer.edits(&content)?))
}

fn problem(job: &Job, path: &Path, error: &io::Error) -> String {
    format!("{}: {error}", relative(&job.folder, path).display())
}

/// `path` as seen from `folder`.
pub fn relative<'a>(folder: &Path, path: &'a Path) -> &'a Path {
    path.strip_prefix(folder).unwrap_or(path)
}

fn fingerprint(content: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::folder;
    use std::fs;
    use subvert::Matching;
    use subvert::walk::walk;
    use tempfile::TempDir;

    fn job(dir: &TempDir) -> Job {
        Job {
            folder: dir.path().to_path_buf(),
            old: "foo".into(),
            new: "bar".into(),
            choices: Choices {
                matching: Matching::Subvert,
                rename: true,
                ..Choices::default()
            },
            ..Job::default()
        }
    }

    fn items(job: &Job) -> Vec<Item> {
        let replacer = job.replacer().expect("a pattern");
        walk(std::slice::from_ref(&job.folder), &job.filter())
            .expect("valid patterns")
            .filter_map(|entry| plan(job, &replacer, &entry.expect("readable")))
            .collect()
    }

    #[test]
    fn plans_contents_and_names() {
        let dir = folder(&[
            ("foo/a.txt", "foo Foo"),
            ("foo/foo.bin", "foo\0"),
            ("other.txt", "nothing"),
            ("taken/bar", ""),
            ("taken/foo", "foo"),
        ]);
        let job = job(&dir);
        let shown: Vec<_> = items(&job)
            .iter()
            .map(|i| {
                let name = |path: &Path| relative(&job.folder, path).display().to_string();
                let to = i.renamed.as_deref().map(name).unwrap_or_default();
                (name(&i.path), i.replacements, to, i.problem.is_some())
            })
            .collect();
        let want = [
            ("foo", 0, "bar", false),
            ("foo/a.txt", 2, "", false),
            ("foo/foo.bin", 0, "foo/bar.bin", false),
            ("taken/foo", 1, "taken/bar", true),
        ];
        let want = want.map(|(path, n, to, bad)| (path.to_owned(), n, to.to_owned(), bad));
        assert_eq!(shown, want);
    }

    #[test]
    fn carries_out_what_was_planned() {
        let dir = folder(&[("foo/foo.txt", "a foo"), ("foo/late.txt", "foo")]);
        let job = job(&dir);
        let items = items(&job);
        let late = dir.path().join("foo/late.txt");
        fs::write(&late, "foo foo").expect("write");
        fs::write(dir.path().join("foo/new.txt"), "foo").expect("write");

        let outcome = carry_out(&job, &items).expect("a pattern");

        let want = Outcome {
            replacements: 1,
            files: 1,
            renamed: 2,
            problems: vec!["foo/late.txt: changed since the preview, left alone".into()],
        };
        assert_eq!(outcome, want);
        let cases = [
            ("bar/bar.txt", "a bar"),
            ("bar/late.txt", "foo foo"),
            ("bar/new.txt", "foo"),
        ];
        for (name, content) in cases {
            let got = fs::read_to_string(dir.path().join(name)).expect("the file");
            assert_eq!(got, content, "{name}");
        }
    }

    #[test]
    fn patterns_start_from_the_base() {
        let dir = folder(&[("sub/gen/foo", ""), ("sub/sub/gen/foo", "")]);
        let sub = dir.path().join("sub");
        let cases = [(None, "gen/foo"), (Some(dir.path().into()), "sub/gen/foo")];
        for (base, left) in cases {
            let job = Job {
                folder: sub.clone(),
                exclude: vec!["/sub/gen".into()],
                base,
                ..job(&dir)
            };
            let items = items(&job);
            assert_eq!(items.len(), 1, "{:?}", job.base);
            assert_eq!(items[0].path, sub.join(left), "{:?}", job.base);
        }
    }

    #[test]
    fn the_folder_itself_keeps_its_name() {
        let dir = folder(&[("foo/foo", "")]);
        let job = Job {
            folder: dir.path().join("foo"),
            ..job(&dir)
        };
        let items = items(&job);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].renamed, Some(dir.path().join("foo/bar")));
    }
}
