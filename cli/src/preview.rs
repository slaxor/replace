//! Changes as text for the terminal.

use anstyle::{AnsiColor, Style};
use std::path::Path;
use subvert::preview::{Change, Line, visible};

const OLD: Style = AnsiColor::Red.on_default().bold();
const NEW: Style = AnsiColor::Green.on_default().bold();

/// The lines of `change`, before and after, with their numbers.
pub fn render(change: &Change) -> String {
    numbered(change.number, '-', &change.before, OLD)
        + &numbered(change.number, '+', &change.after, NEW)
}

fn numbered(first: usize, sign: char, lines: &[Line], style: Style) -> String {
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| format!("{}{sign} {}\n", first + i, styled(line, style)))
        .collect()
}

fn styled(line: &Line, style: Style) -> String {
    line.iter()
        .map(|piece| match piece.changed {
            true => format!("{style}{}{style:#}", visible(&piece.text)),
            false => visible(piece.text.trim_end_matches('\r')),
        })
        .collect()
}

/// `path` on one line, whatever is in it.
pub fn shown(path: &Path) -> String {
    visible(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;
    use subvert::{Matching, Replacer, preview};

    #[test]
    fn numbers_and_signs_the_lines() {
        let replacer = Replacer::new("foo", "X", Matching::Exact, &[]).expect("a pattern");
        let text = b"a\nfoo b foo\n";
        let shown: String = preview::changes(text, &replacer.edits(text).expect("edits"))
            .iter()
            .map(render)
            .collect();
        let plain = anstream::adapter::strip_str(&shown).to_string();
        assert_eq!(plain, "2- foo b foo\n2+ X b X\n");
    }
}
