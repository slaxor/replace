//! The text of the preview: what happens to one file or folder.

use std::path::Path;

use replace::preview::{Line, changes, visible};
use replace::{Replacer, files};

use crate::plan::Item;

/// What a piece of text is, for the front end to colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Plain,
    /// Line numbers and the like.
    Faint,
    /// What gets replaced, or what replaces it.
    Changed,
    Problem,
}

/// Which of the two versions a line belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Before,
    After,
}

impl Side {
    fn sign(self) -> char {
        match self {
            Side::Before => '-',
            Side::After => '+',
        }
    }
}

/// A line of the preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub pieces: Vec<(String, Ink)>,
    /// None if it is not from the item itself.
    pub side: Option<Side>,
}

impl Row {
    pub fn plain(text: &str, ink: Ink) -> Row {
        Row {
            pieces: vec![(printable(text), ink)],
            side: None,
        }
    }

    pub fn width(&self) -> usize {
        self.pieces
            .iter()
            .map(|(text, _)| text.chars().count())
            .sum()
    }
}

/// What `replacer` does to `item`, a file or folder.
pub fn rows(replacer: &Replacer, item: &Item) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(problem) = &item.problem {
        rows.push(Row::plain(&format!("Left alone: {problem}"), Ink::Problem));
    }
    if let Some(to) = &item.renamed {
        rows.push(Row::plain("New name:", Ink::Faint));
        rows.push(marked(Side::Before, &name(&item.path)));
        rows.push(marked(Side::After, &name(to)));
    }
    if item.replacements > 0 {
        rows.extend(content(replacer, &item.path));
    }
    rows
}

fn content(replacer: &Replacer, path: &Path) -> Vec<Row> {
    let read = files::read_text(path).map(Option::unwrap_or_default);
    let changes = read.and_then(|text| Ok(changes(&text, &replacer.edits(&text)?)));
    let changes = match changes {
        Ok(changes) => changes,
        Err(error) => return vec![Row::plain(&error.to_string(), Ink::Problem)],
    };
    changes
        .iter()
        .flat_map(|change| {
            let before = numbered(change.number, Side::Before, &change.before);
            let after = numbered(change.number, Side::After, &change.after);
            before.into_iter().chain(after)
        })
        .collect()
}

fn numbered(first: usize, side: Side, lines: &[Line]) -> Vec<Row> {
    let row = |(i, line): (usize, &Line)| {
        let mut pieces = vec![(format!("{:>5} {} ", first + i, side.sign()), Ink::Faint)];
        pieces.extend(line.iter().map(|piece| {
            let ink = if piece.changed {
                Ink::Changed
            } else {
                Ink::Plain
            };
            (printable(&piece.text), ink)
        }));
        Row {
            pieces,
            side: Some(side),
        }
    };
    lines.iter().enumerate().map(row).collect()
}

fn marked(side: Side, text: &str) -> Row {
    let sign = format!(" {} ", side.sign());
    Row {
        pieces: vec![(sign, Ink::Faint), (printable(text), Ink::Changed)],
        side: Some(side),
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `text` with tabs as spaces and deceptive characters as dots.
pub fn printable(text: &str) -> String {
    visible(text.trim_end_matches('\r')).replace('\t', "    ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_characters_become_visible() {
        let cases = [
            ("plain ß 🐝", "plain ß 🐝"),
            ("a\tb", "a    b"),
            ("line end\r", "line end"),
            ("\x1b[31mred\x07", "·[31mred·"),
            ("a\rb\u{85}c\x7f", "a·b·c·"),
        ];
        for (text, want) in cases {
            assert_eq!(printable(text), want, "{text:?}");
        }
    }
    use crate::form::Choices;
    use crate::plan::{Job, plan};
    use crate::testing::folder;
    use replace::walk::Entry;

    #[test]
    fn shows_the_name_and_the_lines() {
        let dir = folder(&[("foo.txt", "one\n\ttwo foo\r\n")]);
        let job = Job {
            folder: dir.path().to_path_buf(),
            old: "foo".into(),
            new: "bar".into(),
            choices: Choices {
                rename: true,
                ..Choices::default()
            },
            ..Job::default()
        };
        let replacer = job.replacer().expect("a pattern");
        let entry = Entry {
            path: dir.path().join("foo.txt"),
            is_file: true,
        };
        let item = plan(&job, &replacer, &entry).expect("something happens");
        let shown: Vec<String> = rows(&replacer, &item)
            .iter()
            .map(|row| row.pieces.iter().map(|(text, _)| text.as_str()).collect())
            .collect();
        let want = [
            "New name:",
            " - foo.txt",
            " + bar.txt",
            "    2 -     two foo",
            "    2 +     two bar",
        ];
        assert_eq!(shown, want);
    }
}
