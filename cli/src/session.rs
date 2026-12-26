//! One run: changing contents, then names, and reporting both.

use std::fmt::Display;
use std::io::{self, BufRead, Write};
use std::iter::Sum;
use std::path::Path;

use subvert::preview::visible;
use subvert::walk::Entry;
use subvert::{Edit, Replacer, apply, files};

use subvert_review::plan::Outcome;

use crate::approval::Approval;
use crate::preview::shown;

/// What a run did.
#[derive(Debug, Default)]
pub struct Totals {
    pub replacements: usize,
    pub files: usize,
    pub renamed: usize,
    pub failures: usize,
}

impl<'a> Sum<&'a Outcome> for Totals {
    fn sum<I: Iterator<Item = &'a Outcome>>(outcomes: I) -> Totals {
        outcomes.fold(Totals::default(), |sum, outcome| Totals {
            replacements: sum.replacements + outcome.replacements,
            files: sum.files + outcome.files,
            renamed: sum.renamed + outcome.renamed,
            failures: sum.failures + outcome.problems.len(),
        })
    }
}

/// Replaces in files with the changes that `approval` lets through.
///
/// A file that cannot be changed is reported and counted, and the run
/// goes on. Only errors of the output itself end it.
pub struct Session<R, W> {
    replacer: Replacer,
    approval: Approval<R, W>,
    rehearsal: files::Rehearsal,
    totals: Totals,
}

impl<R: BufRead, W: Write> Session<R, W> {
    pub fn new(replacer: Replacer, approval: Approval<R, W>) -> Session<R, W> {
        Session {
            replacer,
            approval,
            rehearsal: files::Rehearsal::default(),
            totals: Totals::default(),
        }
    }

    pub fn into_totals(self) -> Totals {
        self.totals
    }

    /// Reports `error` and counts it.
    pub fn fail(&mut self, error: impl Display) {
        eprintln!("subvert: {}", visible(&error.to_string()));
        self.totals.failures += 1;
    }

    /// Replaces in the contents of all files among `entries`.
    pub fn change_contents(&mut self, entries: &[Entry]) -> io::Result<()> {
        for entry in entries.iter().filter(|entry| entry.is_file) {
            if self.approval.has_quit() {
                break;
            }
            self.change_content(&entry.path)?;
        }
        Ok(())
    }

    /// Replaces in the names of `entries`, which have to list parents
    /// before their children: those are renamed first, so that every
    /// path is still valid when its turn comes.
    pub fn rename_all(&mut self, entries: &[Entry]) -> io::Result<()> {
        for entry in entries.iter().rev() {
            if self.approval.has_quit() {
                break;
            }
            self.rename(&entry.path)?;
        }
        Ok(())
    }

    fn change_content(&mut self, path: &Path) -> io::Result<()> {
        let content = match files::read_text(path) {
            Ok(Some(content)) => content,
            Ok(None) => return Ok(()),
            Err(error) => return self.fail_at(path, error),
        };
        let edits = match self.replacer.edits(&content) {
            Ok(edits) => edits,
            Err(error) => return self.fail_at(path, error),
        };
        if edits.is_empty() {
            return Ok(());
        }
        let edits = self.approval.edits(path, &content, edits)?;
        match self.write(path, &content, &edits) {
            Ok(()) => self.report_edits(path, edits.len()),
            Err(error) => self.fail_at(path, error),
        }
    }

    fn write(&self, path: &Path, content: &[u8], edits: &[Edit]) -> io::Result<()> {
        if edits.is_empty() || self.approval.is_dry_run() {
            return Ok(());
        }
        files::write(path, &apply(content, edits))
    }

    fn rename(&mut self, from: &Path) -> io::Result<()> {
        let to = match self.replacer.new_path(from) {
            Ok(Some(to)) => to,
            Ok(None) => return Ok(()),
            Err(error) => return self.fail_at(from, error),
        };
        if !self.approval.rename(from, &to)? {
            return Ok(());
        }
        let renamed = match self.approval.is_dry_run() {
            true => self.rehearsal.rename(from, &to),
            false => files::rename(from, &to),
        };
        if let Err(error) = renamed {
            return self.fail_at(from, error);
        }
        self.totals.renamed += 1;
        writeln!(self.approval.output, "{} -> {}", shown(from), shown(&to))
    }

    fn report_edits(&mut self, path: &Path, count: usize) -> io::Result<()> {
        if count == 0 {
            return Ok(());
        }
        self.totals.files += 1;
        self.totals.replacements += count;
        if self.approval.is_dry_run() {
            return Ok(());
        }
        writeln!(self.approval.output, "{}: {count}", shown(path))
    }

    fn fail_at(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
        self.fail(format_args!("{}: {error}", path.display()));
        Ok(())
    }
}
