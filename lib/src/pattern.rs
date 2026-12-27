//! Regular expressions for the old text.

use std::error::Error;
use std::io;
use std::ops::Range;

use fancy_regex::{
    BytesMode, Captures, CompileError, Regex, RegexBuilder, RegexInput, RuntimeError,
};

/// How many attempts a search may take in any text, however short.
const ATTEMPTS: usize = 1_000_000;

/// How many more it may take for each byte of a long one. Look-around and
/// `\1` cost an attempt or more wherever a match could start.
const ATTEMPTS_PER_BYTE: usize = 20;

/// What to search for.
#[derive(Debug)]
pub struct Pattern {
    source: String,
    ignore_case: bool,
    words: Words,
    finder: Finder,
}

/// Where a match may start and end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    /// Anywhere.
    Parts,
    /// Where a word does, as `grep -w` has it.
    Whole,
    /// Where a word in a name does, too: `foo` is one in `foo_bar`,
    /// `my-foo` and `fooBar`, but not in `foobar`.
    WholeInNames,
}

impl Pattern {
    /// `^` and `$` are the ends of a line, and the text need not be UTF-8.
    pub fn new(source: &str, ignore_case: bool) -> io::Result<Pattern> {
        let words = Words::Parts;
        Ok(Pattern {
            source: source.to_owned(),
            ignore_case,
            words,
            finder: Finder::new(source, ignore_case, words, ATTEMPTS)?,
        })
    }

    pub fn only(self, words: Words) -> io::Result<Pattern> {
        Ok(Pattern {
            words,
            finder: Finder::new(&self.source, self.ignore_case, words, ATTEMPTS)?,
            ..self
        })
    }

    /// How many groups it has.
    pub fn groups(&self) -> usize {
        self.finder.regex.captures_len() - 1
    }

    /// Where it matches in `text`.
    pub fn find_all(&self, text: &[u8]) -> io::Result<Vec<Range<usize>>> {
        self.search(text, |finder| finder.find_all(text))
    }

    /// Like [`Pattern::find_all`], but with the groups of each match, which
    /// takes longer.
    pub fn captures_all<'t>(&self, text: &'t [u8]) -> io::Result<Vec<Captures<'t, [u8]>>> {
        self.search(text, |finder| finder.captures_all(text))
    }

    /// What `find` finds. If it gives up in a long text, it gets another
    /// go with as many attempts as that text may take.
    fn search<T>(
        &self,
        text: &[u8],
        find: impl Fn(&Finder) -> fancy_regex::Result<T>,
    ) -> io::Result<T> {
        let attempts = text.len().saturating_mul(ATTEMPTS_PER_BYTE);
        let found = match find(&self.finder) {
            Err(error) if gave_up(&error) && attempts > ATTEMPTS => {
                let Pattern {
                    source,
                    ignore_case,
                    words,
                    ..
                } = self;
                find(&Finder::new(source, *ignore_case, *words, attempts)?)
            }
            found => found,
        };
        found.map_err(error)
    }
}

/// A pattern ready to use.
#[derive(Debug)]
struct Finder {
    regex: Regex,
    /// The same between the edges of a word, if only whole ones count. It
    /// is slow, so it only looks where `regex` matches.
    whole: Option<Regex>,
}

impl Finder {
    fn new(source: &str, ignore_case: bool, words: Words, attempts: usize) -> io::Result<Finder> {
        let whole = between_edges(source, words);
        Ok(Finder {
            regex: compile(source, ignore_case, attempts)?,
            whole: whole
                .map(|source| compile(&source, ignore_case, attempts))
                .transpose()?,
        })
    }

    fn find_all(&self, text: &[u8]) -> fancy_regex::Result<Vec<Range<usize>>> {
        let Some(whole) = &self.whole else {
            let matches = self.regex.find_iter(text);
            return matches.map(|found| Ok(found?.range())).collect();
        };
        self.all_whole(
            text,
            |input| Ok(whole.find_input(input)?.map(|found| found.range())),
            Range::clone,
        )
    }

    fn captures_all<'t>(&self, text: &'t [u8]) -> fancy_regex::Result<Vec<Captures<'t, [u8]>>> {
        let Some(whole) = &self.whole else {
            return self.regex.captures_iter(text).collect();
        };
        self.all_whole(text, |input| whole.captures_input(input), whole_match)
    }

    /// Every match of `find` that starts where `regex` matches as well.
    fn all_whole<'t, M>(
        &self,
        text: &'t [u8],
        find: impl Fn(RegexInput<'t, [u8]>) -> fancy_regex::Result<Option<M>>,
        range: impl Fn(&M) -> Range<usize>,
    ) -> fancy_regex::Result<Vec<M>> {
        let mut all = Vec::new();
        let mut from = 0;
        while from <= text.len()
            && let Some(candidate) = self.regex.find_from_pos(text, from)?
        {
            let start = candidate.start();
            from = next_char(text, start);
            let here = RegexInput::new(text).from_pos(start).anchored(true);
            if let Some(found) = find(here)? {
                from = from.max(range(&found).end);
                all.push(found);
            }
        }
        Ok(all)
    }
}

/// Where the groups of a match lie altogether.
pub fn whole_match(captures: &Captures<'_, [u8]>) -> Range<usize> {
    captures.get(0).map(|all| all.range()).unwrap_or_default()
}

/// Where the character after the one at `at` starts.
fn next_char(text: &[u8], at: usize) -> usize {
    let rest = text.iter().skip(at + 1);
    at + 1
        + rest
            .take_while(|byte| *byte & 0b1100_0000 == 0b1000_0000)
            .count()
}

/// `source` where `words` lets it match, None if that is anywhere.
fn between_edges(source: &str, words: Words) -> Option<String> {
    let (start, end) = (r"\b{start-half}", r"\b{end-half}");
    match words {
        Words::Parts => None,
        Words::Whole => Some(format!("{start}(?:{source}){end}")),
        Words::WholeInNames => Some(format!(
            "(?:{start}|(?<=_)|{HUMP})(?:{source})(?:{end}|(?=_)|{HUMP})"
        )),
    }
}

fn compile(source: &str, ignore_case: bool, attempts: usize) -> io::Result<Regex> {
    RegexBuilder::new(source)
        .case_insensitive(ignore_case)
        .multi_line(true)
        .crlf(true)
        .bytes_mode(BytesMode::UnicodeBytes)
        .disallow_empty_match_at_eof_after_newline(true)
        .backtrack_limit(attempts)
        .build()
        .map_err(error)
}

fn gave_up(error: &fancy_regex::Error) -> bool {
    matches!(
        error,
        fancy_regex::Error::RuntimeError(RuntimeError::BacktrackLimitExceeded)
    )
}

/// `error` as one for a front end to show, on one line.
fn error(error: fancy_regex::Error) -> io::Error {
    let reason = match &error {
        fancy_regex::Error::CompileError(compile) => match compile.as_ref() {
            CompileError::InnerError(inner) => root_cause(inner),
            other => other.to_string(),
        },
        other => other.to_string(),
    };
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

/// The last line of the innermost error; those before it draw the pattern.
fn root_cause(error: &dyn Error) -> String {
    if let Some(source) = error.source() {
        return root_cause(source);
    }
    let message = error.to_string();
    let reason = message.lines().last().unwrap_or_default();
    reason.trim_start_matches("error: ").to_owned()
}

/// Whether `pattern` asks for a capital, which `\W` or `\S` does not.
pub fn has_capital(pattern: &str) -> bool {
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if c.is_uppercase() {
            return true;
        }
    }
    false
}

/// The place where a capital starts the next word, as in `fooBar` and
/// `HTTPServer`.
const HUMP: &str = r"(?-i:(?<=[\p{Ll}\p{N}])(?=\p{Lu})|(?<=\p{Lu})(?=\p{Lu}\p{Ll}))";

/// What `_` in a pattern stands for if every naming style matches.
fn any_separator() -> String {
    format!(r"(?:[_\- ]|{HUMP})")
}

/// `pattern` with each `_`, `-` and space between its words matching the
/// separators of every naming style. In brackets, after a backslash and in
/// the head of a group, as in `(?<first_name>`, they stay what they are.
pub fn in_every_style(pattern: &str) -> String {
    let mut out = String::new();
    let mut brackets = 0;
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '_' | '-' | ' ' if brackets == 0 => {
                out.push_str(&any_separator());
                continue;
            }
            '[' => brackets += 1,
            ']' if brackets > 0 => brackets -= 1,
            _ => {}
        }
        out.push(c);
        if c == '\\' {
            out.extend(chars.next());
        }
        if c == '(' && brackets == 0 && chars.peek() == Some(&'?') {
            while let Some(head) = chars.next_if(|c| !matches!(c, ':' | '>' | '=' | '!' | ')')) {
                out.push(head);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_may_take_more_attempts() {
        let long = "ab ".repeat(ATTEMPTS / 6);
        let hopeless = "a".repeat(60);
        let cases = [
            ("(?<=x)a|(?<=x)b|(?<=x) ", &long, Some(0)),
            (r"(a*)*\1b", &hopeless, None),
        ];
        for (source, text, want) in cases {
            let pattern = Pattern::new(source, false).expect("a pattern");
            let found = pattern.find_all(text.as_bytes());
            assert_eq!(found.ok().map(|found| found.len()), want, "{source}");
        }
    }

    #[test]
    fn escapes_are_no_capitals() {
        let cases = [
            (r"\w+_\S", false),
            ("a|B", true),
            (r"\\B", true),
            ("a\\", false),
        ];
        for (pattern, want) in cases {
            assert_eq!(has_capital(pattern), want, "{pattern}");
        }
    }

    #[test]
    fn only_separators_between_words_are_loosened() {
        let cases = [
            ("foo_bar", "foo@bar"),
            ("a-b c", "a@b@c"),
            ("[a-z_]+_[^ -]", "[a-z_]+@[^ -]"),
            (r"a\_b\-c\ d", r"a\_b\-c\ d"),
            ("(?<first_name>a_b)", "(?<first_name>a@b)"),
            ("(?i-u:a_b)(?<=x_)", "(?i-u:a@b)(?<=x@)"),
            ("(a_b)", "(a@b)"),
            ("a\\", "a\\"),
        ];
        for (pattern, want) in cases {
            let want = want.replace('@', &any_separator());
            assert_eq!(in_every_style(pattern), want, "{pattern}");
        }
    }
}
