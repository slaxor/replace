//! Finding the old text and deciding what replaces it.

use std::io;
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use regex::bytes::{Regex, RegexBuilder};

use crate::files;
use crate::variants::{Variants, variants};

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
    new: String,
    variants: Variants,
    exceptions: Vec<String>,
}

impl Replacer {
    /// `exceptions` are texts to leave alone, always as given: with
    /// `concatenate` among them, `cat` is not replaced inside that word.
    pub fn new(
        old: &str,
        new: &str,
        matching: Matching,
        exceptions: &[String],
    ) -> Result<Replacer, regex::Error> {
        let variants = match matching {
            Matching::Subvert => variants(old, new),
            _ => Variants::new(),
        };
        let pattern = match matching {
            Matching::Subvert => alternatives(&variants),
            _ => regex::escape(old),
        };
        Ok(Replacer {
            pattern: RegexBuilder::new(&pattern)
                .case_insensitive(ignores_case(old, matching))
                .build()?,
            new: new.to_owned(),
            variants,
            exceptions: exceptions.to_vec(),
        })
    }

    /// Every replacement to make in `text`, in order.
    pub fn edits(&self, text: &[u8]) -> Vec<Edit> {
        self.pattern
            .find_iter(text)
            .filter(|found| !self.is_exception(text, &found.range()))
            .map(|found| Edit {
                with: self.replacement(text, &found.range()).to_owned(),
                range: found.range(),
            })
            .filter(|edit| edit.with.as_bytes() != &text[edit.range.clone()])
            .collect()
    }

    /// Where the file or directory at `path` gets renamed to, if its name
    /// contains the old text.
    pub fn new_path(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        let Some(name) = path.file_name().map(OsStrExt::as_bytes) else {
            return Ok(None);
        };
        let edits = self.edits(name);
        if edits.is_empty() {
            return Ok(None);
        }
        files::with_name(path, &apply(name, &edits)).map(Some)
    }

    fn replacement(&self, text: &[u8], range: &Range<usize>) -> &str {
        std::str::from_utf8(&text[range.clone()])
            .ok()
            .and_then(|found| self.variants.get(found))
            .map_or(&self.new, |variant| variant.at(text, range))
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

fn ignores_case(old: &str, matching: Matching) -> bool {
    match matching {
        Matching::IgnoreCase => true,
        Matching::SmartCase => !old.contains(char::is_uppercase),
        Matching::Exact | Matching::Subvert => false,
    }
}

/// A pattern for any of `variants`, trying longer ones first.
fn alternatives(variants: &Variants) -> String {
    let mut spellings: Vec<&String> = variants.keys().collect();
    spellings.sort_by_key(|spelling| std::cmp::Reverse(spelling.len()));
    let escaped: Vec<String> = spellings.iter().map(|s| regex::escape(s)).collect();
    escaped.join("|")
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
        let edits = replacer.edits(text.as_bytes());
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
        assert_eq!(apply(text, &replacer.edits(text)), b"\xe4 Bar \xff");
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
        assert_eq!(replacer.edits(b"foo"), []);
    }
}
