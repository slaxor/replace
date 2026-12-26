//! Deciding which changes to make: all, none, or those the user agrees to.

use std::io::{self, BufRead, Write};
use std::path::Path;

use replace::{Edit, preview};

use crate::preview::render;

/// How changes get approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Apply,
    DryRun,
    Confirm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Yes,
    No,
    All,
    SkipFile,
    Quit,
}

/// Approves changes, writing previews and questions to `output`.
pub struct Approval<R, W> {
    mode: Mode,
    quit: bool,
    input: R,
    pub output: W,
}

impl<R: BufRead, W: Write> Approval<R, W> {
    pub fn new(mode: Mode, input: R, output: W) -> Approval<R, W> {
        Approval {
            mode,
            quit: false,
            input,
            output,
        }
    }

    /// Whether changes are only shown.
    pub fn is_dry_run(&self) -> bool {
        self.mode == Mode::DryRun
    }

    /// Whether the user wants no further changes.
    pub fn has_quit(&self) -> bool {
        self.quit
    }

    /// Those of `edits` to make in `text`, the content of `path`.
    pub fn edits(&mut self, path: &Path, text: &[u8], edits: Vec<Edit>) -> io::Result<Vec<Edit>> {
        match self.mode {
            Mode::Apply => Ok(edits),
            Mode::DryRun => self.show(path, text, edits),
            Mode::Confirm => self.ask_each(path, text, edits),
        }
    }

    /// Whether to rename `from` to `to`.
    pub fn rename(&mut self, from: &Path, to: &Path) -> io::Result<bool> {
        if self.mode != Mode::Confirm {
            return Ok(true);
        }
        writeln!(self.output, "{} -> {}", from.display(), to.display())?;
        Ok(matches!(self.ask()?, Answer::Yes | Answer::All))
    }

    fn show(&mut self, path: &Path, text: &[u8], edits: Vec<Edit>) -> io::Result<Vec<Edit>> {
        writeln!(self.output, "{}", path.display())?;
        for change in preview::changes(text, &edits) {
            write!(self.output, "{}", render(&change))?;
        }
        Ok(edits)
    }

    fn ask_each(&mut self, path: &Path, text: &[u8], edits: Vec<Edit>) -> io::Result<Vec<Edit>> {
        writeln!(self.output, "{}", path.display())?;
        let mut approved = Vec::new();
        let mut edits = edits.into_iter();
        while let Some(edit) = edits.next() {
            if let Some(change) = preview::change(text, std::slice::from_ref(&edit)) {
                write!(self.output, "{}", render(&change))?;
            }
            match self.ask()? {
                Answer::Yes => approved.push(edit),
                Answer::No => {}
                Answer::All => {
                    approved.push(edit);
                    approved.extend(edits);
                    break;
                }
                Answer::SkipFile | Answer::Quit => break,
            }
        }
        Ok(approved)
    }

    /// Asks until there is an answer. The end of the input means to quit.
    fn ask(&mut self) -> io::Result<Answer> {
        let answer = loop {
            write!(self.output, "[y]es, [n]o, [a]ll, [s]kip file, [q]uit? ")?;
            self.output.flush()?;
            let mut line = String::new();
            if self.input.read_line(&mut line)? == 0 {
                writeln!(self.output)?;
                break Answer::Quit;
            }
            if let Some(answer) = parse(line.trim()) {
                break answer;
            }
        };
        match answer {
            Answer::All => self.mode = Mode::Apply,
            Answer::Quit => self.quit = true,
            _ => {}
        }
        Ok(answer)
    }
}

fn parse(answer: &str) -> Option<Answer> {
    match answer {
        "y" | "yes" => Some(Answer::Yes),
        "n" | "no" => Some(Answer::No),
        "a" | "all" => Some(Answer::All),
        "s" | "skip" => Some(Answer::SkipFile),
        "q" | "quit" => Some(Answer::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use replace::{Matching, Replacer, apply};

    #[test]
    fn answers_select_edits() {
        let cases = [
            ("y\ny\ny\n", "X X X", false),
            ("n\ny\nn\n", "foo X foo", false),
            ("n\na\n", "foo X X", false),
            ("y\ns\n", "X foo foo", false),
            ("y\nq\n", "X foo foo", true),
            ("y\n", "X foo foo", true),
            ("what\n\ny\nq\n", "X foo foo", true),
        ];
        let text = b"foo foo foo";
        let replacer = Replacer::new("foo", "X", Matching::Exact, &[]).expect("a pattern");
        for (answers, want, quit) in cases {
            let mut approval = Approval::new(Mode::Confirm, answers.as_bytes(), Vec::new());
            let approved = approval
                .edits(
                    Path::new("file"),
                    text,
                    replacer.edits(text).expect("edits"),
                )
                .expect("answers");
            assert_eq!(apply(text, &approved), want.as_bytes(), "{answers:?}");
            assert_eq!(approval.has_quit(), quit, "{answers:?}");
        }
    }

    #[test]
    fn all_covers_what_follows() {
        let mut approval = Approval::new(Mode::Confirm, "a\n".as_bytes(), Vec::new());
        for name in ["one", "two"] {
            let approved = approval.rename(Path::new(name), Path::new("new"));
            assert!(approved.expect("an answer"), "{name}");
        }
    }
}
