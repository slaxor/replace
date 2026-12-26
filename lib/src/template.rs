//! The replacement for a regular expression: text with `\1` in it.

/// Text with references to the groups of a match.
#[derive(Debug, PartialEq, Eq)]
pub struct Template(Vec<Part>);

#[derive(Debug, PartialEq, Eq)]
enum Part {
    Text(String),
    Group(usize),
}

impl Template {
    /// `\1` to `\9` are the groups and `\0` the whole match, `\n` is a
    /// newline, `\t` a tab and `\\` a backslash. Before anything else a
    /// backslash is just that.
    pub fn parse(template: &str) -> Template {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            let escaped = match c {
                '\\' => chars.next_if(|next| matches!(next, '0'..='9' | 'n' | 't' | '\\')),
                _ => None,
            };
            match escaped {
                None => text.push(c),
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                Some('\\') => text.push('\\'),
                Some(digit) => {
                    parts.push(Part::Text(std::mem::take(&mut text)));
                    parts.push(Part::Group(digit as usize - '0' as usize));
                }
            }
        }
        parts.push(Part::Text(text));
        Template(parts)
    }

    /// The highest group it refers to, None if there is no reference.
    pub fn highest_group(&self) -> Option<usize> {
        let groups = self.0.iter().filter_map(|part| match part {
            Part::Group(group) => Some(*group),
            Part::Text(_) => None,
        });
        groups.max()
    }

    /// The text with what `group` says for each reference.
    pub fn expand<'a>(&'a self, group: impl Fn(usize) -> &'a [u8]) -> Vec<u8> {
        let parts = self.0.iter().map(|part| match part {
            Part::Text(text) => text.as_bytes(),
            Part::Group(number) => group(*number),
        });
        parts.collect::<Vec<_>>().concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_references_and_escapes() {
        let cases = [
            ("", ""),
            ("plain", "plain"),
            (r"\2-\1", "two-one"),
            (r"<\0>", "<zero>"),
            (r"\10", "one0"),
            (r"a\nb\tc", "a\nb\tc"),
            (r"\\1", r"\1"),
            (r"\\\1", r"\one"),
            (r"C:\dir", r"C:\dir"),
            ("$1 & end\\", "$1 & end\\"),
        ];
        let groups = ["zero", "one", "two"];
        for (template, want) in cases {
            let got = Template::parse(template).expand(|group| groups[group].as_bytes());
            assert_eq!(String::from_utf8_lossy(&got), want, "{template}");
        }
    }

    #[test]
    fn knows_its_highest_group() {
        let cases = [
            ("a", None),
            (r"\\1", None),
            (r"\0", Some(0)),
            (r"\3\1", Some(3)),
        ];
        for (template, want) in cases {
            assert_eq!(
                Template::parse(template).highest_group(),
                want,
                "{template}"
            );
        }
    }
}
