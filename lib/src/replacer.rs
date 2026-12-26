//! Finding the old text and deciding what replaces it.

use std::ffi::OsStr;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use fancy_regex::Regex;

use crate::files;
use crate::pattern;
use crate::template::Template;
use crate::variants::{Variants, in_style_of, variants};

/// Which spellings of the old text match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matching {
    /// The old text as given.
    #[default]
    Exact,
    /// Any capitalization.
    IgnoreCase,
    /// Any capitalization, unless the old text contains a capital.
    SmartCase,
    /// Every naming style, each replaced in its own style.
    Subvert,
}

/// One replacement in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub with: String,
}

/// Replaces one text with another.
#[derive(Debug)]
pub struct Replacer {
    pattern: Regex,
    new: New,
    exceptions: Vec<String>,
}

/// What a match becomes.
#[derive(Debug)]
enum New {
    /// Always the same.
    Text(String),
    /// What there is for that spelling.
    Variant(Variants),
    /// Text with parts of the match in it.
    Template(Template),
    /// The same words, in the naming style of the match.
    Styled(String),
}

impl Replacer {
    /// `exceptions` are texts to leave alone, always as given: with
    /// `concatenate` among them, `cat` is not replaced inside that word.
    pub fn new(
        old: &str,
        new: &str,
        matching: Matching,
        exceptions: &[String],
    ) -> io::Result<Replacer> {
        let (pattern, new) = match matching {
            Matching::Subvert => {
                let variants = variants(old, new);
                (alternatives(&variants), New::Variant(variants))
            }
            _ => (escape(old), New::Text(new.to_owned())),
        };
        let ignore_case = match matching {
            Matching::IgnoreCase => true,
            Matching::SmartCase => !old.contains(char::is_uppercase),
            Matching::Exact | Matching::Subvert => false,
        };
        Ok(Replacer {
            pattern: pattern::compile(&pattern, ignore_case)?,
            new,
            exceptions: exceptions.to_vec(),
        })
    }

    /// Like [`Replacer::new`], but `old` is a regular expression, in the
    /// syntax of the crate `fancy-regex`. `^` and `$` match at every line,
    /// `.` anything but a line end. In `new`, `\1` to `\9` are what the
    /// groups matched, `\0` is the whole match, and `\n`, `\t` and `\\`
    /// are a newline, a tab and a backslash.
    ///
    /// [`Matching::Subvert`] ignores case, and an `_`, `-` or space in
    /// `old` stands for the step from one word to the next in any naming
    /// style. `new` then has to do without groups, as it is `new` that
    /// takes on the style of the match.
    pub fn with_regex(
        old: &str,
        new: &str,
        matching: Matching,
        exceptions: &[String],
    ) -> io::Result<Replacer> {
        let template = Template::parse(new);
        let pattern = match matching {
            Matching::Exact => pattern::compile(old, false)?,
            Matching::IgnoreCase => pattern::compile(old, true)?,
            Matching::SmartCase => pattern::compile(old, !pattern::has_capital(old))?,
            Matching::Subvert => pattern::compile(&pattern::in_every_style(old), true)?,
        };
        check_groups(&template, &pattern, matching)?;
        let new = match matching {
            Matching::Subvert => New::Styled(new.to_owned()),
            _ => New::Template(template),
        };
        Ok(Replacer {
            pattern,
            new,
            exceptions: exceptions.to_vec(),
        })
    }

    /// Every replacement to make in `text`, in order. Fails if a regular
    /// expression takes too many attempts to match.
    pub fn edits(&self, text: &[u8]) -> io::Result<Vec<Edit>> {
        let mut edits = match &self.new {
            New::Text(new) => self.replace_each(text, |_| new.clone()),
            New::Variant(variants) => self.replace_each(text, |at| spelled(variants, text, at)),
            New::Styled(new) => self.replace_each(text, |at| in_style_of(text, at, new)),
            New::Template(template) => self.expand_each(text, template),
        }?;
        edits.retain(|edit| {
            let changes = edit.with.as_bytes() != &text[edit.range.clone()];
            changes && !splits_char(text, &edit.range) && !self.is_exception(text, &edit.range)
        });
        Ok(edits)
    }

    /// An edit for each match, with what `new` says for its range.
    fn replace_each(
        &self,
        text: &[u8],
        new: impl Fn(&Range<usize>) -> String,
    ) -> io::Result<Vec<Edit>> {
        let matches = self.pattern.find_iter(text);
        matches
            .map(|found| {
                let range = found.map_err(pattern::error)?.range();
                let with = new(&range);
                Ok(Edit { range, with })
            })
            .collect()
    }

    /// An edit for each match, with its groups in `template`. Finding the
    /// groups takes longer than finding only the match.
    fn expand_each(&self, text: &[u8], template: &Template) -> io::Result<Vec<Edit>> {
        let matches = self.pattern.captures_iter(text);
        matches
            .map(|found| {
                let found = found.map_err(pattern::error)?;
                let group = |number| found.get(number).map_or(&b""[..], |group| group.as_bytes());
                let with = String::from_utf8(template.expand(group)).map_err(io::Error::other)?;
                let range = found.get(0).map(|whole| whole.range()).unwrap_or_default();
                Ok(Edit { range, with })
            })
            .collect()
    }

    /// Where the file or directory at `path` gets renamed to, if its name
    /// contains the old text.
    pub fn new_path(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        let Some(name) = path.file_name().map(OsStr::as_encoded_bytes) else {
            return Ok(None);
        };
        let edits = self.edits(name)?;
        if edits.is_empty() {
            return Ok(None);
        }
        files::with_name(path, &apply(name, &edits)).map(Some)
    }

    fn is_exception(&self, text: &[u8], range: &Range<usize>) -> bool {
        self.exceptions
            .iter()
            .any(|exception| overlaps(text, range, exception.as_bytes()))
    }
}

/// `text` with `edits` made, which have to be in order.
pub fn apply(text: &[u8], edits: &[Edit]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut done = 0;
    for edit in edits {
        out.extend_from_slice(&text[done..edit.range.start]);
        out.extend_from_slice(edit.with.as_bytes());
        done = edit.range.end;
    }
    out.extend_from_slice(&text[done..]);
    out
}

/// What the spelling at `range` becomes; one not in `variants` stays.
fn spelled(variants: &Variants, text: &[u8], range: &Range<usize>) -> String {
    let found = String::from_utf8_lossy(&text[range.clone()]);
    match variants.get(found.as_ref()) {
        Some(variant) => variant.at(text, range).to_owned(),
        None => found.into_owned(),
    }
}

/// Whether `template` only refers to what there is.
fn check_groups(template: &Template, pattern: &Regex, matching: Matching) -> io::Result<()> {
    let groups = pattern.captures_len() - 1;
    let problem = match template.highest_group() {
        Some(_) if matching == Matching::Subvert => {
            "NEW cannot have groups like \\1 if it is to follow the naming style".to_owned()
        }
        Some(highest) if highest > groups => {
            format!("NEW refers to group \\{highest}, but OLD has only {groups}")
        }
        _ => return Ok(()),
    };
    Err(io::Error::new(io::ErrorKind::InvalidInput, problem))
}

/// A pattern for any of `variants`, trying longer ones first.
fn alternatives(variants: &Variants) -> String {
    let mut spellings: Vec<&String> = variants.keys().collect();
    spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
    let escaped: Vec<String> = spellings.iter().map(|s| escape(s)).collect();
    escaped.join("|")
}

fn escape(text: &str) -> String {
    fancy_regex::escape(text).into_owned()
}

/// Whether `range` is empty and inside a character of several bytes,
/// where a regular expression like `a*` finds nothing just as well.
fn splits_char(text: &[u8], range: &Range<usize>) -> bool {
    let continues = |byte: &u8| byte & 0b1100_0000 == 0b1000_0000;
    range.is_empty() && text.get(range.start).is_some_and(continues)
}

/// Whether `needle` occurs in `text` sharing at least a byte with `range`.
fn overlaps(text: &[u8], range: &Range<usize>, needle: &[u8]) -> bool {
    let first = (range.start + 1).saturating_sub(needle.len());
    !needle.is_empty() && (first..range.end).any(|at| text[at..].starts_with(needle))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replace(old: &str, new: &str, matching: Matching, except: &[&str], text: &str) -> String {
        let except: Vec<String> = except.iter().map(|&e| e.to_owned()).collect();
        let replacer = Replacer::new(old, new, matching, &except).expect("a pattern");
        let edits = replacer.edits(text.as_bytes()).expect("edits");
        String::from_utf8(apply(text.as_bytes(), &edits)).expect("UTF-8")
    }

    #[test]
    fn matching_decides_what_is_found() {
        use Matching::*;
        let cases = [
            (Exact, "foo", "foo Foo FOO", "bar Foo FOO"),
            (IgnoreCase, "foo", "foo Foo FOO", "bar bar bar"),
            (IgnoreCase, "Foo", "foo Foo FOO", "bar bar bar"),
            (SmartCase, "foo", "foo Foo FOO", "bar bar bar"),
            (SmartCase, "Foo", "foo Foo FOO", "foo bar FOO"),
            (Subvert, "foo", "foo Foo FOO", "bar Bar BAR"),
            (Exact, "a.b", "a.b axb", "bar axb"),
            (Exact, "a\nb", "a\nb a b", "bar a b"),
            (IgnoreCase, "größe", "GRÖSSE Größe GRÖßE", "GRÖSSE bar bar"),
        ];
        for (matching, old, text, want) in cases {
            let got = replace(old, "bar", matching, &[], text);
            assert_eq!(got, want, "{matching:?} {old:?}");
        }
    }

    #[test]
    fn subvert_replaces_each_style_in_its_own() {
        let cases = [
            (
                "FooBar",
                "BarFoo",
                "foo-bar FOO_BAR FooBar fooBar foobar",
                "bar-foo BAR_FOO BarFoo barFoo barfoo",
            ),
            (
                "old_string",
                "new_string",
                "old string. old_string. OldString. Old String. OLD STRING. old-string.",
                "new string. new_string. NewString. New String. NEW STRING. new-string.",
            ),
            (
                "old_string",
                "newStringWithAnExtra",
                "Old_String OLD_STRING",
                "New_String_With_An_Extra NEW_STRING_WITH_AN_EXTRA",
            ),
            ("FooBar", "Baz", "foo_bar_id FooBarId", "baz_id BazId"),
            ("foo_bar", "", "x_foo_bar", "x_"),
            ("foo_bar", "bar_foo", "foo.bar foo/bar", "foo.bar foo/bar"),
        ];
        for (old, new, text, want) in cases {
            let got = replace(old, new, Matching::Subvert, &[], text);
            assert_eq!(got, want, "{old} -> {new}");
        }
    }

    #[test]
    fn replacements_are_not_searched_again() {
        for matching in [Matching::Exact, Matching::Subvert] {
            assert_eq!(
                replace("foo", "foofoo", matching, &[], "foo foobar"),
                "foofoo foofoobar"
            );
        }
    }

    #[test]
    fn exceptions_stay() {
        let cases: [(&str, &[&str], &str, &str); 7] = [
            ("FooBar", &["Foo Bar"], "Foo Bar foo bar", "Foo Bar new"),
            (
                "cat",
                &["concatenate"],
                "concatenate cat",
                "concatenate new",
            ),
            (
                "cat",
                &["cats", "bobcat"],
                "cats bobcat cat",
                "cats bobcat new",
            ),
            ("foo", &["foo"], "foo Foo", "foo New"),
            ("foo", &["oof"], "foo oofoo", "new oofoo"),
            ("foo", &["unrelated"], "foo", "new"),
            ("foo", &[""], "foo", "new"),
        ];
        for (old, except, text, want) in cases {
            let got = replace(old, "new", Matching::Subvert, except, text);
            assert_eq!(got, want, "{old} except {except:?}");
        }
    }

    #[test]
    fn text_need_not_be_utf8() {
        let replacer = Replacer::new("foo", "bar", Matching::Subvert, &[]).expect("a pattern");
        let text = b"\xe4 Foo \xff";
        let edits = replacer.edits(text).expect("edits");
        assert_eq!(apply(text, &edits), b"\xe4 Bar \xff");
    }

    #[test]
    fn only_the_last_name_of_a_path_changes() {
        let cases = [
            ("new", "foo/foo-bar.txt", Some("foo/new-bar.txt")),
            ("new", "foo/bar.txt", None),
            ("new", "/", None),
        ];
        for (new, path, want) in cases {
            let replacer = Replacer::new("foo", new, Matching::Exact, &[]).expect("a pattern");
            let got = replacer.new_path(Path::new(path)).expect("a file name");
            assert_eq!(got.as_deref(), want.map(Path::new), "{path}");
        }
        let replacer = Replacer::new("foo", "a/b", Matching::Exact, &[]).expect("a pattern");
        assert!(replacer.new_path(Path::new("foo")).is_err());
    }

    #[test]
    fn replacing_with_the_same_is_no_edit() {
        let replacer = Replacer::new("foo", "foo", Matching::Exact, &[]).expect("a pattern");
        assert_eq!(replacer.edits(b"foo").expect("edits"), []);
    }

    fn replace_regex(old: &str, new: &str, matching: Matching, text: &str) -> String {
        let replacer = Replacer::with_regex(old, new, matching, &[]).expect("a pattern");
        let edits = replacer.edits(text.as_bytes()).expect("edits");
        String::from_utf8(apply(text.as_bytes(), &edits)).expect("UTF-8")
    }

    #[test]
    fn groups_go_into_the_new_text() {
        let cases = [
            (r"(\w+)@(\w+)", r"\2: \1", "root@kea x@y", "kea: root y: x"),
            (r"\d+", r"<\0>", "a1 b22", "a<1> b<22>"),
            (r"(a)|(b)", r"[\1\2]", "ab", "[a][b]"),
            (
                r"(\w+) \1\b",
                r"\1",
                "the the cat sat sat on",
                "the cat sat on",
            ),
            (r"foo(?!bar)", "X", "foobar foobaz", "foobar Xbaz"),
            (r"(?<!\$)foo", "X", "$foo foo", "$foo X"),
            (r", *", r",\n", "a, b,c", "a,\nb,\nc"),
            ("^", "# ", "a\nb\n", "# a\n# b\n"),
            ("$", ";", "a\nb", "a;\nb;"),
            (r"[ \t]+$", "", "a  \n\nb\t\n", "a\n\nb\n"),
            (r"\s+$", "", "a  \n\nb\t\n", "a\nb"),
            (r"b$", "X", "ab\r\nb\r\n", "aX\r\nX\r\n"),
            ("a.*", "X", "ab\nac", "X\nX"),
            ("(?s)a.*", "X", "ab\nac", "X"),
            ("a.b", "X", "a.b axb", "X X"),
            ("a*", "-", "né", "-n-é-"),
        ];
        for (old, new, text, want) in cases {
            assert_eq!(
                replace_regex(old, new, Matching::Exact, text),
                want,
                "{old}"
            );
        }
    }

    #[test]
    fn matching_applies_to_regexes_too() {
        use Matching::*;
        let cases = [
            (Exact, r"f\w+", "foo Foo", "X Foo"),
            (IgnoreCase, r"F\w+", "foo Foo", "X X"),
            (SmartCase, r"f\S+", "foo Foo", "X X"),
            (SmartCase, r"F\S+", "foo Foo", "foo X"),
        ];
        for (matching, old, text, want) in cases {
            let got = replace_regex(old, "X", matching, text);
            assert_eq!(got, want, "{matching:?} {old}");
        }
    }

    #[test]
    fn regexes_match_every_naming_style() {
        let cases = [
            (
                "o[a-z]+_s[a-z]+",
                "new_string",
                "open shut, outward_southward, overcomeSucceed, OvalShape, output signal",
                "new string, new_string, newString, NewString, new string",
            ),
            (
                "o[a-z]+_s[a-z]+",
                "new_string",
                "OPEN_SHUT outside",
                "NEW_STRING outside",
            ),
            (
                "get_(user|group)",
                "load_all",
                "getUser GET_GROUP",
                "loadAll LOAD_ALL",
            ),
            (
                "http_server",
                "web_app",
                "HTTPServer http-server",
                "WebApp web-app",
            ),
            (
                "colou?r",
                "text_ink",
                "color bgColour COLOR-X",
                "text_ink bgTextInk TEXT-INK-X",
            ),
        ];
        for (old, new, text, want) in cases {
            assert_eq!(
                replace_regex(old, new, Matching::Subvert, text),
                want,
                "{old}"
            );
        }
    }

    #[test]
    fn mistakes_in_a_regex_are_reported() {
        use Matching::*;
        let cases = [
            ("(a", "", Exact, "parenthesis"),
            ("[z-a]", "", Exact, "invalid character class range"),
            (
                "a",
                r"\1",
                Exact,
                r"NEW refers to group \1, but OLD has only 0",
            ),
            (
                "(a)",
                r"\2",
                Exact,
                r"NEW refers to group \2, but OLD has only 1",
            ),
            ("(a)", r"\1", Subvert, "naming style"),
        ];
        for (old, new, matching, want) in cases {
            let error = Replacer::with_regex(old, new, matching, &[]).expect_err(old);
            assert!(error.to_string().contains(want), "{old}: {error}");
            assert_eq!(error.to_string().lines().count(), 1, "{old}: {error}");
        }
    }

    #[test]
    fn a_hopeless_regex_is_an_error() {
        let replacer = Replacer::with_regex(r"(a*)*\1b", "", Matching::Exact, &[]);
        let edits = replacer.expect("a pattern").edits(&b"a".repeat(60));
        assert!(edits.is_err());
    }
}
