//! The naming styles of a pair of names: what `foo-bar`, `FOO_BAR` and
//! the others become when `FooBar` becomes `BarFoo`.

use std::collections::HashMap;
use std::ops::Range;

use crate::name::{Case, Name, SEPARATORS, separator_of};

/// Every spelling of the old name, with what it becomes.
pub type Variants = HashMap<String, Variant>;

/// What one spelling of the old name becomes.
///
/// A single word like `foo` does not show which style it is in. If it
/// becomes `bar_baz`, then `foo-client` should become `bar-baz-client`,
/// so there is a spelling for each separator found around it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Variant {
    default: String,
    by_separator: Vec<(&'static str, String)>,
}

impl Variant {
    fn fixed(default: String) -> Variant {
        Variant {
            default,
            by_separator: Vec::new(),
        }
    }

    /// Makes `new` the spelling. The surroundings may still choose another
    /// separator, but only if `new` is in one of their styles: the case of
    /// `ARGLkark` or `HTTPServer` is there on purpose.
    fn set_as_typed(&mut self, new: &str) {
        if self
            .by_separator
            .iter()
            .all(|(_, spelling)| spelling != new)
        {
            self.by_separator.clear();
        }
        self.default = new.to_owned();
    }

    /// The spelling that fits the text around `range`.
    pub fn at(&self, text: &[u8], range: &Range<usize>) -> &str {
        let surrounding = surrounding_separator(text, range);
        self.by_separator
            .iter()
            .find(|(separator, _)| Some(*separator) == surrounding)
            .map_or(&self.default, |(_, spelling)| spelling)
    }
}

/// All variants of `old`, which itself always becomes `new` as given.
pub fn variants(old: &str, new: &str) -> Variants {
    let old_name = Name::parse(old);
    let mut variants = match old_name.words() {
        0 => Variants::new(),
        1 => single_word(&old_name, new),
        _ => many_words(&old_name, &Name::parse(new)),
    };
    variants
        .entry(old.to_owned())
        .or_default()
        .set_as_typed(new);
    variants
}

/// `new` in the naming style of whatever is at `range`.
pub fn in_style_of(text: &[u8], range: &Range<usize>, new: &str) -> String {
    let found = String::from_utf8_lossy(&text[range.clone()]);
    let name = Name::parse(&found);
    match name.words() {
        0 => new.to_owned(),
        1 => word_variant(name.case(), new).at(text, range).to_owned(),
        _ => Name::parse(new).render(name.case(), separator_of(&found)),
    }
}

fn many_words(old: &Name, new: &Name) -> Variants {
    let mut variants = Variants::new();
    for case in Case::ALL {
        for separator in SEPARATORS {
            variants
                .entry(old.render(case, separator))
                .or_insert_with(|| Variant::fixed(new.render(case, separator)));
        }
    }
    variants
}

fn single_word(old: &Name, new: &str) -> Variants {
    let mut variants = Variants::new();
    for case in [Case::Lower, Case::Title, Case::Upper] {
        variants
            .entry(old.render(case, ""))
            .or_insert_with(|| word_variant(case, new));
    }
    variants
}

fn word_variant(case: Case, new: &str) -> Variant {
    let name = Name::parse(new);
    let spell = |separator: &str| match (case, separator) {
        (Case::Lower, "") => name.render(Case::Camel, ""),
        _ => name.render(case, separator),
    };
    Variant {
        default: spell(usual_separator(case, separator_of(new))),
        by_separator: SEPARATORS.map(|s| (s, spell(s))).into(),
    }
}

/// The separator for a word standing alone: `Foo` is most likely a type
/// and `FOO` a constant, unless the new name is prose.
fn usual_separator(case: Case, typed: &'static str) -> &'static str {
    match (case, typed) {
        (_, " ") => " ",
        (Case::Title, _) => "",
        (Case::Upper, _) => "_",
        _ => typed,
    }
}

/// The separator of the name that `range` is a part of, if any.
fn surrounding_separator(text: &[u8], range: &Range<usize>) -> Option<&'static str> {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    match (before, after) {
        (_, [b'_', next, ..]) if is_word(*next) => Some("_"),
        (_, [b'-', next, ..]) if is_word(*next) => Some("-"),
        ([.., previous, b'_'], _) if is_word(*previous) => Some("_"),
        ([.., previous, b'-'], _) if is_word(*previous) => Some("-"),
        _ if is_hump(before, &text[range.clone()]) || is_hump(&text[range.clone()], after) => {
            Some("")
        }
        _ => None,
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || !byte.is_ascii()
}

fn is_hump(left: &[u8], right: &[u8]) -> bool {
    left.last().is_some_and(u8::is_ascii_lowercase)
        && right.first().is_some_and(u8::is_ascii_uppercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_style_of_names() {
        let cases = [
            ("foo_bar", "bar_foo"),
            ("foo-bar", "bar-foo"),
            ("foo bar", "bar foo"),
            ("foobar", "barfoo"),
            ("fooBar", "barFoo"),
            ("foo_Bar", "bar_Foo"),
            ("FooBar", "BarFoo"),
            ("Foo_Bar", "Bar_Foo"),
            ("Foo-Bar", "Bar-Foo"),
            ("Foo Bar", "Bar Foo"),
            ("Foo bar", "Bar foo"),
            ("Foobar", "Barfoo"),
            ("FOO_BAR", "BAR_FOO"),
            ("FOO-BAR", "BAR-FOO"),
            ("FOO BAR", "BAR FOO"),
            ("FOOBAR", "BARFOO"),
        ];
        for typed in ["FooBar", "foo_bar", "foo-bar"] {
            let variants = variants(typed, "bar_foo");
            for (old, new) in cases.iter().filter(|(old, _)| *old != typed) {
                assert_eq!(variants[*old].default, *new, "{typed}: {old}");
            }
        }
    }

    #[test]
    fn old_as_typed_becomes_new_as_typed() {
        let cases = [
            ("FooBar", "HTTPServer"),
            ("HTTPServer", "WebServer"),
            ("foo_bar", "BarFoo"),
            ("foo.bar", "baz"),
            ("foo_bar", ""),
            ("--", "=="),
        ];
        for (old, new) in cases {
            assert_eq!(variants(old, new)[old].default, new, "{old}");
        }
    }

    #[test]
    fn separators_at_the_ends_are_part_of_the_name() {
        let variants = variants("_foo", "_bar");
        assert!(!variants.contains_key("foo"));
        assert_eq!(variants["_FOO"].default, "_BAR");
    }

    #[test]
    fn single_words_follow_the_name_around_them() {
        let cases = [
            ("bar_baz", "foo", "bar_baz"),
            ("bar_baz", "foo_client", "bar_baz_client"),
            ("bar_baz", "foo-client", "bar-baz-client"),
            ("bar_baz", "my-foo", "my-bar-baz"),
            ("bar_baz", "fooClient", "barBazClient"),
            ("bar_baz", "foos", "bar_bazs"),
            ("bar_baz", "--foo", "--bar_baz"),
            ("bar_baz", "Foo", "BarBaz"),
            ("bar_baz", "myFoo", "myBarBaz"),
            ("bar_baz", "FOO", "BAR_BAZ"),
            ("bar_baz", "X-FOO-ID", "X-BAR-BAZ-ID"),
            ("BarBaz", "foo", "BarBaz"),
            ("BarBaz", "foo_client", "BarBaz_client"),
            ("BarBaz", "Foo_Client", "Bar_Baz_Client"),
            ("ARGLkark!!!", "replace-foo", "replace-ARGLkark!!!"),
            ("ARGLkark!!!", "foo_x", "ARGLkark!!!_x"),
            ("HTTPServer", "my-foo", "my-HTTPServer"),
            ("HTTPServer", "MY_FOO", "MY_HTTP_SERVER"),
            ("barBaz", "foo-client", "bar-baz-client"),
            ("bar baz", "the Foo is", "the Bar Baz is"),
            ("bar baz", "getFoo()", "getBarBaz()"),
        ];
        for (new, text, want) in cases {
            let variants = variants("foo", new);
            let start = text.to_lowercase().find("foo").expect("foo in the text");
            let range = start..start + 3;
            let got = variants[&text[range.clone()]].at(text.as_bytes(), &range);
            let got = format!("{}{got}{}", &text[..range.start], &text[range.end..]);
            assert_eq!(got, want, "foo -> {new} in {text}");
        }
    }
}
