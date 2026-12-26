//! Regular expressions for the old text.

use std::error::Error;
use std::io;

use fancy_regex::{BytesMode, CompileError, Regex, RegexBuilder};

/// Compiles `pattern`. `^` and `$` are the ends of a line, and the text
/// need not be UTF-8.
pub fn compile(pattern: &str, ignore_case: bool) -> io::Result<Regex> {
    RegexBuilder::new(pattern)
        .case_insensitive(ignore_case)
        .multi_line(true)
        .crlf(true)
        .bytes_mode(BytesMode::UnicodeBytes)
        .disallow_empty_match_at_eof_after_newline(true)
        .build()
        .map_err(error)
}

/// `error` as one for a front end to show, on one line.
pub fn error(error: fancy_regex::Error) -> io::Error {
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

/// What `_` in a pattern stands for if every naming style matches: any
/// separator, or the place where a capital starts the next word.
const ANY_SEPARATOR: &str = concat!(
    r"(?:[_\- ]|(?-i:(?<=[\p{Ll}\p{N}])(?=\p{Lu})",
    r"|(?<=\p{Lu})(?=\p{Lu}\p{Ll})))"
);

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
                out.push_str(ANY_SEPARATOR);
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
            let want = want.replace('@', ANY_SEPARATOR);
            assert_eq!(in_every_style(pattern), want, "{pattern}");
        }
    }
}
