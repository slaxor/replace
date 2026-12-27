//! What the user fills in, and the job that makes.

use std::io;
use std::path::{Path, PathBuf};

use subvert::Matching;

use crate::plan::Job;

/// The text fields, in the order Tab visits them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Folder,
    Old,
    New,
    Exclude,
    Except,
}

impl Field {
    pub const ALL: [Field; 5] = [
        Field::Folder,
        Field::Old,
        Field::New,
        Field::Exclude,
        Field::Except,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Folder => "Folder",
            Field::Old => "Old",
            Field::New => "New",
            Field::Exclude => "Leave out",
            Field::Except => "Keep",
        }
    }

    /// The field after this one, the first after the last.
    pub fn next(self) -> Field {
        self.step(1)
    }

    /// The field before this one, the last before the first.
    pub fn previous(self) -> Field {
        self.step(Field::ALL.len() - 1)
    }

    fn step(self, by: usize) -> Field {
        Field::ALL[(self as usize + by) % Field::ALL.len()]
    }
}

/// The ways to match, with what they are called here.
pub const MATCHINGS: [(Matching, &str); 4] = [
    (Matching::Exact, "Exactly"),
    (Matching::Subvert, "All naming styles"),
    (Matching::IgnoreCase, "Any case"),
    (Matching::SmartCase, "Smart case"),
];
pub const WHOLE_WORDS: &str = "Whole words";
pub const REGEX: &str = "Regex";
pub const RENAME: &str = "Rename files too";
pub const GITIGNORE: &str = "Skip what git ignores";

/// What is chosen rather than typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub matching: Matching,
    pub whole_words: bool,
    /// The old text is a regular expression.
    pub regex: bool,
    /// Replace in the names of files and folders too.
    pub rename: bool,
    pub gitignore: bool,
}

/// What a field is for if the old text is a regular expression, None if
/// that makes no difference.
pub fn regex_help(field: Field) -> Option<&'static str> {
    match field {
        Field::Old => {
            Some(r"A regular expression: ^ and $ are the ends of a line, \1 a group again")
        }
        Field::New => Some(r"What to put in its place: \1 is the first group, \0 all of it"),
        _ => None,
    }
}

/// The job for `folder` with the text of each field.
pub fn job<'a>(folder: &Path, text: impl Fn(Field) -> &'a str, choices: Choices) -> Job {
    Job {
        folder: folder.to_path_buf(),
        base: None,
        old: text(Field::Old).to_owned(),
        new: text(Field::New).to_owned(),
        choices,
        exclude: patterns(text(Field::Exclude)),
        except: texts(text(Field::Except)),
    }
}

/// The absolute path of `path`, which has to be a folder.
pub fn folder(path: &Path) -> io::Result<PathBuf> {
    let absolute = dunce::canonicalize(path)?;
    match absolute.is_dir() {
        true => Ok(absolute),
        false => Err(io::ErrorKind::NotADirectory.into()),
    }
}

/// The patterns in `text`, separated by commas. Those in braces, as in
/// `*.{js,ts}`, and those after a backslash belong to the pattern, which
/// understands both itself.
pub fn patterns(text: &str) -> Vec<String> {
    let mut commas = Commas::default();
    text.split(|c| commas.separates(c))
        .map(str::trim_start)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Tells the commas between patterns from those in them.
#[derive(Default)]
struct Commas {
    escaped: bool,
    open: i32,
}

impl Commas {
    /// Whether `c`, the next character, separates two patterns.
    fn separates(&mut self, c: char) -> bool {
        if std::mem::take(&mut self.escaped) {
            return false;
        }
        match c {
            '\\' => self.escaped = true,
            '{' => self.open += 1,
            '}' => self.open -= 1,
            _ => {}
        }
        c == ',' && self.open <= 0
    }
}

/// The texts in `text`, separated by commas. `\,` is a comma in one and
/// `\\` a backslash; before anything else a backslash is just that.
pub fn texts(text: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let escaped = match c {
            '\\' => chars.next_if(|next| matches!(next, ',' | '\\')),
            _ => None,
        };
        if c == ',' {
            texts.push(std::mem::take(&mut current));
        } else {
            current.push(escaped.unwrap_or(c));
        }
    }
    texts.push(current);
    texts
        .iter()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
}

/// `list` as [`patterns`] reads it, with commas escaped, None if it cannot
/// be written that way.
pub fn write_patterns(list: &[String]) -> Option<String> {
    let escaped: Vec<String> = list.iter().map(|p| write_pattern(p)).collect();
    let text = escaped.join(", ");
    (patterns(&text) == escaped).then_some(text)
}

fn write_pattern(pattern: &str) -> String {
    let mut commas = Commas::default();
    let mut text = String::new();
    for c in pattern.chars() {
        if commas.separates(c) {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

/// `list` as [`texts`] reads it, None if it cannot be written that way.
pub fn write_texts(list: &[String]) -> Option<String> {
    let escaped = |text: &String| text.replace('\\', r"\\").replace(',', r"\,");
    let text = list.iter().map(escaped).collect::<Vec<_>>().join(", ");
    (texts(&text) == list).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_around() {
        assert_eq!(Field::Folder.next(), Field::Old);
        assert_eq!(Field::Except.next(), Field::Folder);
        assert_eq!(Field::Folder.previous(), Field::Except);
    }

    #[test]
    fn commas_separate_texts() {
        let cases: [(&str, &[&str]); 10] = [
            ("", &[]),
            ("Foo Bar", &["Foo Bar"]),
            ("Foo Bar, foobar,, ", &["Foo Bar", "foobar"]),
            (r"f(a\, b), c", &["f(a, b)", "c"]),
            ("fn foo() {, bar", &["fn foo() {", "bar"]),
            (r"C:\foo, \n", &[r"C:\foo", r"\n"]),
            (r"C:\foo\\, bar", &["C:\\foo\\", "bar"]),
            (r"\\\, a", &[r"\, a"]),
            (r"\\\\host", &[r"\\host"]),
            ("a\\", &["a\\"]),
        ];
        for (text, want) in cases {
            assert_eq!(texts(text), want, "{text:?}");
        }
    }

    #[test]
    fn lists_become_text() {
        type Write = fn(&[String]) -> Option<String>;
        let cases: [(Write, &[&str], Option<&str>); 11] = [
            (write_patterns, &[], Some("")),
            (write_patterns, &["*.lock", "a/"], Some("*.lock, a/")),
            (write_patterns, &["a,b", r"c\,d"], Some(r"a\,b, c\,d")),
            (write_patterns, &["*.{js,ts}", "x"], Some("*.{js,ts}, x")),
            (write_patterns, &["a{b", "c"], None),
            (write_patterns, &[" a"], None),
            (
                write_texts,
                &["Foo Bar", "f(a, b)"],
                Some(r"Foo Bar, f(a\, b)"),
            ),
            (write_texts, &[r"C:\a", r"\\b"], Some(r"C:\\a, \\\\b")),
            (write_texts, &[r"a\", "b"], Some(r"a\\, b")),
            (write_texts, &[" a "], None),
            (write_texts, &[""], None),
        ];
        for (write, list, want) in cases {
            let list: Vec<String> = list.iter().map(|&item| item.to_owned()).collect();
            assert_eq!(write(&list).as_deref(), want, "{list:?}");
        }
    }
}
