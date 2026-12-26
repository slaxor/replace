//! Names such as `FooBar` or `foo-bar`: splitting them into words and
//! writing the words in another naming style.

/// What joins the words of a name; nothing in `FooBar` and `foobar`.
pub const SEPARATORS: [&str; 4] = ["_", "-", " ", ""];

/// How the words of a name are capitalized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// `foo_bar`
    Lower,
    /// `Foo_Bar`
    Title,
    /// `FOO_BAR`
    Upper,
    /// `foo_Bar`
    Camel,
    /// `Foo_bar`
    Sentence,
}

impl Case {
    pub const ALL: [Case; 5] = [
        Case::Lower,
        Case::Title,
        Case::Upper,
        Case::Camel,
        Case::Sentence,
    ];

    fn write(self, position: usize, word: &str) -> String {
        match (self, position) {
            (Case::Upper, _) => word.to_uppercase(),
            (Case::Title, _) | (Case::Camel, 1..) | (Case::Sentence, 0) => capitalize(word),
            _ => word.to_lowercase(),
        }
    }
}

/// A name taken apart. Separators at its ends, as in `_foo` or `--foo`,
/// belong to the name and survive [`Name::render`].
#[derive(Debug, PartialEq, Eq)]
pub struct Name<'a> {
    prefix: &'a str,
    words: Vec<&'a str>,
    suffix: &'a str,
}

impl<'a> Name<'a> {
    pub fn parse(name: &'a str) -> Name<'a> {
        let rest = name.trim_start_matches(is_separator);
        let core = rest.trim_end_matches(is_separator);
        Name {
            prefix: &name[..name.len() - rest.len()],
            words: core.split(is_separator).flat_map(split_humps).collect(),
            suffix: &rest[core.len()..],
        }
    }

    pub fn words(&self) -> usize {
        self.words.len()
    }

    /// How its words are capitalized, going by the first two.
    pub fn case(&self) -> Case {
        let is_title = |word: &&str| word.starts_with(char::is_uppercase);
        let is_upper = |word: &str| is_title(&word) && !word.contains(char::is_lowercase);
        let first = self.words.first().is_some_and(is_title);
        let second = self.words.get(1).map(is_title);
        match (first, second) {
            (true, _) if self.words.iter().all(|word| is_upper(word)) => Case::Upper,
            (true, Some(false)) => Case::Sentence,
            (true, _) => Case::Title,
            (false, Some(true)) => Case::Camel,
            (false, _) => Case::Lower,
        }
    }

    pub fn render(&self, case: Case, separator: &str) -> String {
        let words: Vec<String> = self
            .words
            .iter()
            .enumerate()
            .map(|(position, word)| case.write(position, word))
            .collect();
        format!("{}{}{}", self.prefix, words.join(separator), self.suffix)
    }
}

/// The separator `name` uses between its words.
pub fn separator_of(name: &str) -> &'static str {
    let core = name.trim_matches(is_separator);
    SEPARATORS
        .into_iter()
        .find(|separator| core.contains(separator))
        .unwrap_or_default()
}

fn is_separator(c: char) -> bool {
    matches!(c, '_' | '-' | ' ')
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

fn split_humps(part: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start = 0;
    for hump in humps(part) {
        words.push(&part[start..hump]);
        start = hump;
    }
    words.push(&part[start..]);
    words.retain(|word| !word.is_empty());
    words
}

/// Where in `part` a capital starts a new word.
fn humps(part: &str) -> Vec<usize> {
    let chars: Vec<(usize, char)> = part.char_indices().collect();
    (1..chars.len())
        .filter(|&i| {
            let next = chars.get(i + 1).map(|&(_, c)| c);
            starts_word(chars[i - 1].1, chars[i].1, next)
        })
        .map(|i| chars[i].0)
        .collect()
}

/// `B` in `fooBar`, but in `HTTPServer` only the `S`.
fn starts_word(previous: char, current: char, next: Option<char>) -> bool {
    current.is_uppercase()
        && previous.is_alphanumeric()
        && (!previous.is_uppercase() || next.is_some_and(char::is_lowercase))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_names_into_words() {
        let cases: [(&str, &[&str]); 13] = [
            ("foo", &["foo"]),
            ("foo_bar", &["foo", "bar"]),
            ("foo-bar", &["foo", "bar"]),
            ("foo bar", &["foo", "bar"]),
            ("fooBar", &["foo", "Bar"]),
            ("FooBar", &["Foo", "Bar"]),
            ("FOO_BAR", &["FOO", "BAR"]),
            ("HTTPServer", &["HTTP", "Server"]),
            ("utf8String", &["utf8", "String"]),
            ("größeÄndern", &["größe", "Ändern"]),
            ("c++", &["c++"]),
            ("__foo--bar_", &["foo", "bar"]),
            ("--", &[]),
        ];
        for (name, want) in cases {
            assert_eq!(Name::parse(name).words, want, "{name}");
        }
    }

    #[test]
    fn renders_every_style() {
        let cases = [
            ("FooBar", Case::Lower, "_", "foo_bar"),
            ("FooBar", Case::Lower, "-", "foo-bar"),
            ("FooBar", Case::Lower, "", "foobar"),
            ("foo-bar", Case::Title, "", "FooBar"),
            ("foo-bar", Case::Title, "-", "Foo-Bar"),
            ("foo-bar", Case::Upper, "_", "FOO_BAR"),
            ("foo-bar", Case::Camel, "", "fooBar"),
            ("foo-bar", Case::Sentence, " ", "Foo bar"),
            ("HTTPServer", Case::Title, "", "HttpServer"),
            ("_foo_bar", Case::Camel, "", "_fooBar"),
            ("--foo-bar", Case::Upper, "_", "--FOO_BAR"),
            ("", Case::Title, "_", ""),
        ];
        for (name, case, separator, want) in cases {
            let got = Name::parse(name).render(case, separator);
            assert_eq!(got, want, "{name} {case:?} {separator:?}");
        }
    }

    #[test]
    fn recognizes_the_case() {
        let cases = [
            ("foo_bar", Case::Lower),
            ("foo", Case::Lower),
            ("FooBar", Case::Title),
            ("Foo", Case::Title),
            ("FOO_BAR_2", Case::Title),
            ("FOO_BAR", Case::Upper),
            ("FOO", Case::Upper),
            ("HTTPServer", Case::Title),
            ("fooBar", Case::Camel),
            ("Foo bar", Case::Sentence),
            ("", Case::Lower),
        ];
        for (name, want) in cases {
            assert_eq!(Name::parse(name).case(), want, "{name}");
        }
    }

    #[test]
    fn finds_the_separator() {
        let cases = [
            ("foo_bar", "_"),
            ("foo-bar", "-"),
            ("foo bar", " "),
            ("FooBar", ""),
            ("_foo", ""),
        ];
        for (name, want) in cases {
            assert_eq!(separator_of(name), want, "{name}");
        }
    }
}
