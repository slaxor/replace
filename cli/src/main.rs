//! subvert: replaces text in files, recursively, in every naming style.

mod approval;
mod args;
mod preview;
mod session;
mod tui;

use std::error::Error;
use std::io::{self, ErrorKind, Read, Write};
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use subvert::preview::visible;
use subvert::walk::walk;
use subvert::{Replacer, apply};

use approval::{Approval, Mode};
use args::Args;
use session::{Session, Totals};

fn main() -> ExitCode {
    let args = Args::parse();
    if let Some(problem) = args.problem() {
        Args::command()
            .error(clap::error::ErrorKind::ArgumentConflict, problem)
            .exit();
    }
    match run(&args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) if is_closed_pipe(error.as_ref()) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("subvert: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Does what `args` ask for and returns the number of failures.
fn run(args: &Args) -> Result<usize, Box<dyn Error>> {
    if args.tui {
        return replace_full_screen(args);
    }
    let replacer = args.replacer()?;
    if args.reads_stdin() {
        filter_stdin(&replacer)?;
        return Ok(0);
    }
    let totals = replace_in_files(args, replacer)?;
    eprintln!("{}", summary(&totals, args.dry_run));
    Ok(totals.failures)
}

fn replace_full_screen(args: &Args) -> Result<usize, Box<dyn Error>> {
    let outcomes = tui::run(args)?;
    for problem in outcomes.iter().flat_map(|outcome| &outcome.problems) {
        eprintln!("subvert: {}", visible(problem));
    }
    let totals: Totals = outcomes.iter().sum();
    eprintln!("{}", summary(&totals, false));
    Ok(totals.failures)
}

fn filter_stdin(replacer: &Replacer) -> io::Result<()> {
    let mut text = Vec::new();
    io::stdin().read_to_end(&mut text)?;
    io::stdout().write_all(&apply(&text, &replacer.edits(&text)?))
}

fn replace_in_files(args: &Args, replacer: Replacer) -> Result<Totals, Box<dyn Error>> {
    let output = anstream::AutoStream::auto(io::stdout().lock());
    let approval = Approval::new(mode(args), io::stdin().lock(), output);
    let mut session = Session::new(replacer, approval);
    let mut entries = Vec::new();
    for entry in walk(&args.paths, &args.filter())? {
        match entry {
            Ok(entry) => entries.push(entry),
            Err(error) => session.fail(error),
        }
    }
    session.change_contents(&entries)?;
    if args.rename {
        session.rename_all(&entries)?;
    }
    Ok(session.into_totals())
}

fn mode(args: &Args) -> Mode {
    match (args.dry_run, args.confirm) {
        (true, _) => Mode::DryRun,
        (_, true) => Mode::Confirm,
        _ => Mode::Apply,
    }
}

fn summary(totals: &Totals, dry_run: bool) -> String {
    let renamed = match totals.renamed {
        0 => String::new(),
        n => format!(", {n} renamed"),
    };
    format!(
        "{}{} in {}{renamed}",
        if dry_run { "dry run: " } else { "" },
        plural(totals.replacements, "replacement"),
        plural(totals.files, "file"),
    )
}

fn plural(count: usize, noun: &str) -> String {
    let ending = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{ending}")
}

fn is_closed_pipe(error: &(dyn Error + 'static)) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|error| error.kind() == ErrorKind::BrokenPipe)
}
