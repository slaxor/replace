//! The command line.

use std::io;
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Parser};
use subvert::walk::Filter;
use subvert::{Matching, Replacer};

const EXAMPLES: &str = "\
Examples:
  subvert -n colour color                 show what would change below .
  subvert -s FooBar BarFoo src docs       foo-bar to bar-foo, FOO_BAR to BAR_FOO, ...
  subvert -smg foo_bar bar_foo            rename files too, honor .gitignore
  subvert -sc -e 'Foo Bar' FooBar BarFoo  ask each time, leave \"Foo Bar\" alone
  subvert -x '*.lock' -x vendor/ foo bar  leave out files and directories
  subvert -E '(\\w+)@(\\w+)' '\\2: \\1'       swap what the groups matched
  subvert -s foo bar - < in > out         filter standard input
  subvert -t -s FooBar BarFoo src         look at every change first, full screen
  subvert -- --old --new                  text starting with a dash";

const USAGE: &str = "\
subvert [OPTIONS] <OLD> <NEW> [PATHS]...
       subvert --tui [OPTIONS] [OLD] [NEW] [FOLDER]";

/// Replace text in files, recursively and in place.
///
/// Binary files, .git and the like are left out. Links are not followed.
#[derive(Debug, Parser)]
#[command(name = "subvert", version, after_help = EXAMPLES, override_usage = USAGE)]
#[command(group = ArgGroup::new("matching"))]
pub struct Args {
    /// Text to replace
    #[arg(
        required_unless_present = "tui",
        default_value = "",
        hide_default_value = true
    )]
    pub old: String,

    /// Replacement
    #[arg(
        required_unless_present = "tui",
        default_value = "",
        hide_default_value = true
    )]
    pub new: String,

    /// Files and directories to work on, or - to filter standard input
    #[arg(default_value = ".")]
    pub paths: Vec<PathBuf>,

    /// Replace every naming style of OLD (foo-bar, FOO_BAR, ...) in its own
    #[arg(short, long, group = "matching")]
    pub subvert: bool,

    /// Ignore case
    #[arg(short, long, group = "matching")]
    pub ignore_case: bool,

    /// Ignore case unless OLD contains a capital
    #[arg(short = 'S', long, group = "matching")]
    pub smart_case: bool,

    /// Only whole words; with -s also those within a name, as foo in fooBar
    #[arg(short, long)]
    pub whole_words: bool,

    /// OLD is a regular expression, and \1 in NEW what its first group matched
    #[arg(short = 'E', long)]
    pub regex: bool,

    /// Replace in the names of files and directories too
    #[arg(short = 'm', long)]
    pub rename: bool,

    /// Ask before each change
    #[arg(short, long)]
    pub confirm: bool,

    /// Show the changes without making them
    #[arg(short = 'n', long, conflicts_with = "confirm")]
    pub dry_run: bool,

    /// Fill in and look at everything full screen, then replace
    #[arg(short, long, conflicts_with_all = ["confirm", "dry_run", "exclude_from"])]
    pub tui: bool,

    /// Leave out what git ignores
    #[arg(short, long)]
    pub gitignore: bool,

    /// Leave out files and directories, in .gitignore syntax
    #[arg(short = 'x', long, value_name = "PATTERN")]
    pub exclude: Vec<String>,

    /// Read such patterns from a file
    #[arg(short = 'X', long, value_name = "FILE")]
    pub exclude_from: Vec<PathBuf>,

    /// Leave this text alone, as in -e concatenate for replacing cat
    #[arg(short, long, value_name = "TEXT", allow_hyphen_values = true)]
    pub except: Vec<String>,
}

impl Args {
    pub fn matching(&self) -> Matching {
        match self {
            Args { subvert: true, .. } => Matching::Subvert,
            Args {
                ignore_case: true, ..
            } => Matching::IgnoreCase,
            Args {
                smart_case: true, ..
            } => Matching::SmartCase,
            _ => Matching::Exact,
        }
    }

    pub fn replacer(&self) -> io::Result<Replacer> {
        let new = match self.regex {
            true => Replacer::with_regex,
            false => Replacer::new,
        };
        let replacer = new(&self.old, &self.new, self.matching(), &self.except)?;
        match self.whole_words {
            true => replacer.whole_words(),
            false => Ok(replacer),
        }
    }

    pub fn filter(&self) -> Filter {
        Filter {
            gitignore: self.gitignore,
            exclude: self.exclude.clone(),
            exclude_from: self.exclude_from.clone(),
            base: None,
        }
    }

    pub fn reads_stdin(&self) -> bool {
        self.paths.iter().any(|path| path == Path::new("-"))
    }

    /// What clap cannot check on its own.
    pub fn problem(&self) -> Option<&'static str> {
        if self.tui {
            let one_folder = self.paths.len() == 1 && !self.reads_stdin();
            return (!one_folder).then_some("--tui works on one folder");
        }
        if self.old.is_empty() {
            return Some("OLD is empty");
        }
        let needs_files = self.confirm || self.rename || self.dry_run || self.paths.len() > 1;
        (self.reads_stdin() && needs_files)
            .then_some("- goes with neither other paths nor --confirm, --dry-run or --rename")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn definition_is_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn flags_that_contradict_are_refused() {
        let cases: [(&[&str], bool); 17] = [
            (&["-smg", "a", "b"], true),
            (&["-e", "--a", "a", "b"], true),
            (&["a", "b", "-"], true),
            (&["-s", "-i", "a", "b"], false),
            (&["-n", "-c", "a", "b"], false),
            (&["-c", "a", "b", "-"], false),
            (&["a", "b", "-", "file"], false),
            (&["", "b"], false),
            (&["a"], false),
            (&["-t"], true),
            (&["-t", "a"], true),
            (&["-tsmg", "-x", "c", "-e", "d", "a", "b", "."], true),
            (&["-t", "a", "b", "c", "d"], false),
            (&["-t", "a", "b", "-"], false),
            (&["-tn", "a", "b"], false),
            (&["-tc", "a", "b"], false),
            (&["-t", "-X", "file", "a", "b"], false),
        ];
        for (args, want) in cases {
            let parsed = Args::try_parse_from([&["subvert"], args].concat());
            let ok = parsed.is_ok_and(|args| args.problem().is_none());
            assert_eq!(ok, want, "{args:?}");
        }
    }
}
