//! One run: changing contents, then names, and reporting both.

use std::fmt::Display;
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use replace::walk::Entry;
use replace::{Edit, Replacer, apply, files};

use crate::approval::Approval;

/// What a run did.
#[derive(Debug, Default)]
pub struct Totals {
    pub replacements: usize,
    pub files: usize,
    pub renamed: usize,
    pub failures: usize,
}

/// Replaces in files with the changes that `approval` lets through.
///
/// A file that cannot be changed is reported and counted, and the run
/// goes on. Only errors of the output itself end it.
pub struct Session<R, W> {
    replacer: Replacer,
    approval: Approval<R, W>,
    totals: Totals,
}

impl<R: BufRead, W: Write> Session<R, W> {
    pub fn new(replacer: Replacer, approval: Approval<R, W>) -> Session<R, W> {
        Session {
            replacer,
            approval,
            totals: Totals::default(),
        }
    }

    pub fn into_totals(self) -> Totals {
        self.totals
    }

    /// Reports `error` and counts it.
    pub fn fail(&mut self, error: impl Display) {
        eprintln!("sv: {error}");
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
        let content = match fs::read(path) {
            Ok(content) => content,
            Err(error) => return self.fail_at(path, error),
        };
        if files::is_binary(&content) {
            return Ok(());
        }
        let edits = self.replacer.edits(&content);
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
        let to = match self.new_path(from) {
            Ok(Some(to)) => to,
            Ok(None) => return Ok(()),
            Err(error) => return self.fail_at(from, error),
        };
        if !self.approval.rename(from, &to)? {
            return Ok(());
        }
        let renamed = match self.approval.is_dry_run() {
            true => files::ensure_free(&to),
            false => files::rename(from, &to),
        };
        if let Err(error) = renamed {
            return self.fail_at(from, error);
        }
        self.totals.renamed += 1;
        writeln!(
            self.approval.output,
            "{} -> {}",
            from.display(),
            to.display()
        )
    }

    /// Where `path` gets renamed to, if its name contains the old text.
    fn new_path(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        let Some(name) = path.file_name().map(OsStrExt::as_bytes) else {
            return Ok(None);
        };
        let edits = self.replacer.edits(name);
        if edits.is_empty() {
            return Ok(None);
        }
        files::with_name(path, &apply(name, &edits)).map(Some)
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
        writeln!(self.approval.output, "{}: {count}", path.display())
    }

    fn fail_at(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
        self.fail(format_args!("{}: {error}", path.display()));
        Ok(())
    }
}
