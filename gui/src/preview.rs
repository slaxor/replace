//! The text of the preview: what happens to one file or folder.

use std::path::Path;

use replace::preview::{Line, changes};
use replace::{Replacer, files};
use wimp::palette::{ARMY_GREEN, BLACK, GREY5, RED};

use crate::plan::Item;

const REMOVED: u32 = 0xFFE4E4;
const ADDED: u32 = 0xE4FFE4;

/// A line of coloured text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub pieces: Vec<(String, u32)>,
    /// The colour behind it, white if None.
    pub back: Option<u32>,
}

impl Row {
    pub fn plain(text: &str, ink: u32) -> Row {
        Row {
            pieces: vec![(printable(text), ink)],
            back: None,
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
        rows.push(Row::plain(&format!("Left alone: {problem}"), RED));
    }
    if let Some(to) = &item.renamed {
        rows.push(Row::plain("New name:", GREY5));
        rows.push(marked(" - ", &name(&item.path), RED, REMOVED));
        rows.push(marked(" + ", &name(to), ARMY_GREEN, ADDED));
    }
    if item.replacements > 0 {
        rows.extend(content(replacer, &item.path));
    }
    rows
}

fn content(replacer: &Replacer, path: &Path) -> Vec<Row> {
    let text = match files::read_text(path) {
        Ok(text) => text.unwrap_or_default(),
        Err(error) => return vec![Row::plain(&error.to_string(), RED)],
    };
    changes(&text, &replacer.edits(&text))
        .iter()
        .flat_map(|change| {
            let before = numbered(change.number, '-', &change.before, RED, REMOVED);
            let after = numbered(change.number, '+', &change.after, ARMY_GREEN, ADDED);
            before.into_iter().chain(after)
        })
        .collect()
}

fn numbered(first: usize, sign: char, lines: &[Line], ink: u32, back: u32) -> Vec<Row> {
    let row = |(i, line): (usize, &Line)| {
        let mut pieces = vec![(format!("{:>5} {sign} ", first + i), GREY5)];
        pieces.extend(line.iter().map(|piece| {
            let ink = if piece.changed { ink } else { BLACK };
            (printable(&piece.text), ink)
        }));
        Row {
            pieces,
            back: Some(back),
        }
    };
    lines.iter().enumerate().map(row).collect()
}

fn marked(sign: &str, text: &str, ink: u32, back: u32) -> Row {
    Row {
        pieces: vec![(sign.to_owned(), GREY5), (printable(text), ink)],
        back: Some(back),
    }
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `text` with tabs as spaces and other control characters as dots.
pub fn printable(text: &str) -> String {
    text.trim_end_matches('\r')
        .replace('\t', "    ")
        .replace(char::is_control, "·")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Job, plan, tests::folder};
    use replace::walk::Entry;

    #[test]
    fn shows_the_name_and_the_lines() {
        let dir = folder(&[("foo.txt", "one\n\ttwo foo\r\n")]);
        let job = Job {
            folder: dir.path().to_path_buf(),
            old: "foo".into(),
            new: "bar".into(),
            rename: true,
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
