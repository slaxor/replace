//! Showing what edits do to the lines they touch, for front ends to
//! draw as they like.

use std::ops::Range;

use crate::Edit;

/// A stretch of a line, either replaced or as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub changed: bool,
}

/// A line in the order of its pieces.
pub type Line = Vec<Piece>;

/// Neighbouring lines before and after the edits in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The number of the first line, counting from 1.
    pub number: usize,
    pub before: Vec<Line>,
    pub after: Vec<Line>,
}

/// `text` with a dot for each character that could make it look like
/// something else: those a terminal obeys, and those that turn around the
/// direction of what follows. Tabs stay.
pub fn visible(text: &str) -> String {
    let deceives = |c: char| match c {
        '\t' => false,
        '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => true,
        _ => c.is_control(),
    };
    text.replace(deceives, "·")
}

/// The changes `edits` make to `text`, one for each group of edits that
/// share lines. The edits have to be in order.
pub fn changes(text: &[u8], edits: &[Edit]) -> Vec<Change> {
    let mut number = 1;
    let mut counted = 0;
    edits
        .chunk_by(|a, b| !text[a.range.end..b.range.start].contains(&b'\n'))
        .filter_map(|edits| {
            let start = line_start(text, edits.first()?.range.start);
            number += newlines(&text[counted..start]);
            counted = start;
            change_at(number, text, edits)
        })
        .collect()
}

/// The change `edits` make together, nothing without edits.
pub fn change(text: &[u8], edits: &[Edit]) -> Option<Change> {
    let start = line_start(text, edits.first()?.range.start);
    change_at(newlines(&text[..start]) + 1, text, edits)
}

/// The change `edits` make together, the first in line `number`.
fn change_at(number: usize, text: &[u8], edits: &[Edit]) -> Option<Change> {
    let (first, last) = (edits.first()?, edits.last()?);
    let lines = line_start(text, first.range.start)..line_end(text, last.range.end);
    Some(Change {
        number,
        before: split(text, &lines, edits, |edit| lossy(&text[edit.range.clone()])),
        after: split(text, &lines, edits, |edit| edit.with.clone()),
    })
}

/// `lines` of `text` in pieces, with what `show` says for each edit.
fn split(
    text: &[u8],
    lines: &Range<usize>,
    edits: &[Edit],
    show: impl Fn(&Edit) -> String,
) -> Vec<Line> {
    let mut out = vec![Line::new()];
    let mut done = lines.start;
    for edit in edits {
        push(&mut out, &lossy(&text[done..edit.range.start]), false);
        push(&mut out, &show(edit), true);
        done = edit.range.end;
    }
    push(&mut out, &lossy(&text[done..lines.end]), false);
    out
}

/// Adds `text` to the last of `lines`, and a line for each newline in it.
fn push(lines: &mut Vec<Line>, text: &str, changed: bool) {
    for (i, part) in text.split('\n').enumerate() {
        if i > 0 {
            lines.push(Line::new());
        }
        if let (Some(line), false) = (lines.last_mut(), part.is_empty()) {
            line.push(Piece {
                text: part.to_owned(),
                changed,
            });
        }
    }
}

fn newlines(text: &[u8]) -> usize {
    text.iter().filter(|&&byte| byte == b'\n').count()
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn line_start(text: &[u8], at: usize) -> usize {
    let newline = text[..at].iter().rposition(|&b| b == b'\n');
    newline.map_or(0, |i| i + 1)
}

fn line_end(text: &[u8], at: usize) -> usize {
    let newline = text[at..].iter().position(|&b| b == b'\n');
    newline.map_or(text.len(), |i| at + i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Matching, Replacer};

    /// Lines as text, what changed in brackets.
    fn shown(lines: &[Line]) -> Vec<String> {
        let piece = |p: &Piece| match p.changed {
            true => format!("[{}]", p.text),
            false => p.text.clone(),
        };
        lines
            .iter()
            .map(|line| line.iter().map(piece).collect())
            .collect()
    }

    #[test]
    fn deceptive_characters_become_visible() {
        let cases = [
            ("a\tß 🐝 👩\u{200d}🦰", "a\tß 🐝 👩\u{200d}🦰"),
            ("\x1b[2K\rgone\x07", "·[2K·gone·"),
            ("a\nb\u{85}c\x7f", "a·b·c·"),
            ("ok\u{202e} } \u{2066}// no\u{2069}", "ok· } ·// no·"),
        ];
        for (text, want) in cases {
            assert_eq!(visible(text), want, "{text:?}");
        }
    }

    #[test]
    fn shows_whole_lines_before_and_after() {
        type Shown<'a> = (usize, &'a [&'a str], &'a [&'a str]);
        let cases: [(&str, &str, &str, &[Shown]); 6] = [
            ("foo", "X", "foo", &[(1, &["[foo]"], &["[X]"])]),
            (
                "foo",
                "X",
                "a\nfoo b foo\nc\n",
                &[(2, &["[foo] b [foo]"], &["[X] b [X]"])],
            ),
            (
                "foo",
                "X",
                "foo\nfoo\n",
                &[(1, &["[foo]"], &["[X]"]), (2, &["[foo]"], &["[X]"])],
            ),
            ("foo", "", "a foo", &[(1, &["a [foo]"], &["a "])]),
            (
                "a\nb",
                "X",
                "1 a\nb 2",
                &[(1, &["1 [a]", "[b] 2"], &["1 [X] 2"])],
            ),
            ("foo", "X", "nothing", &[]),
        ];
        for (old, new, text, want) in cases {
            let replacer = Replacer::new(old, new, Matching::Exact, &[]).expect("a pattern");
            let changes = changes(
                text.as_bytes(),
                &replacer.edits(text.as_bytes()).expect("edits"),
            );
            assert_eq!(changes.len(), want.len(), "{text:?}");
            for (change, (number, before, after)) in changes.iter().zip(want) {
                assert_eq!(change.number, *number, "{text:?}");
                assert_eq!(shown(&change.before), *before, "{text:?}");
                assert_eq!(shown(&change.after), *after, "{text:?}");
            }
        }
    }
}
