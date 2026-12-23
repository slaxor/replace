//! Showing a change before it is made.

use std::ops::Range;

use anstyle::{AnsiColor, Style};
use replace::Edit;

const OLD: Style = AnsiColor::Red.on_default().bold();
const NEW: Style = AnsiColor::Green.on_default().bold();

/// `edits` split into groups that share lines of `text`.
pub fn by_line<'a>(text: &[u8], edits: &'a [Edit]) -> impl Iterator<Item = &'a [Edit]> {
    edits.chunk_by(|a, b| !text[a.range.end..b.range.start].contains(&b'\n'))
}

/// The lines that `edits` touch, before and after, with their number.
pub fn change(text: &[u8], edits: &[Edit]) -> String {
    let (Some(first), Some(last)) = (edits.first(), edits.last()) else {
        return String::new();
    };
    let lines = line_start(text, first.range.start)..line_end(text, last.range.end);
    let number = 1 + text[..lines.start].iter().filter(|&&b| b == b'\n').count();
    let before = highlight(text, &lines, edits, OLD, |edit| {
        lossy(&text[edit.range.clone()])
    });
    let after = highlight(text, &lines, edits, NEW, |edit| edit.with.clone());
    numbered(number, '-', &before) + &numbered(number, '+', &after)
}

fn highlight(
    text: &[u8],
    lines: &Range<usize>,
    edits: &[Edit],
    style: Style,
    show: impl Fn(&Edit) -> String,
) -> String {
    let mut out = String::new();
    let mut done = lines.start;
    for edit in edits {
        out += &lossy(&text[done..edit.range.start]);
        out += &format!("{style}{}{style:#}", show(edit));
        done = edit.range.end;
    }
    out + &lossy(&text[done..lines.end])
}

fn numbered(first: usize, sign: char, lines: &str) -> String {
    lines
        .split('\n')
        .enumerate()
        .map(|(i, line)| format!("{}{sign} {line}\n", first + i))
        .collect()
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
    use replace::{Matching, Replacer};

    #[test]
    fn shows_whole_lines_before_and_after() {
        let cases = [
            ("foo", "1- foo\n1+ X\n"),
            ("a\nfoo b foo\nc\n", "2- foo b foo\n2+ X b X\n"),
            ("foo\nfoo\n", "1- foo\n1+ X\n2- foo\n2+ X\n"),
            ("nothing", ""),
        ];
        let replacer = Replacer::new("foo", "X", Matching::Exact, &[]).expect("a pattern");
        for (text, want) in cases {
            let edits = replacer.edits(text.as_bytes());
            let shown: String = by_line(text.as_bytes(), &edits)
                .map(|edits| change(text.as_bytes(), edits))
                .collect();
            let plain = anstream::adapter::strip_str(&shown).to_string();
            assert_eq!(plain, want, "{text:?}");
        }
    }
}
