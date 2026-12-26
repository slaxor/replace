//! Fitting paths into the space there is.

use std::path::is_separator;

/// `text` in at most `width` characters. What is too long loses its
/// middle: of a path the top and the file name stay, of a name too long
/// itself its start and its end.
pub fn shorten(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_owned();
    }
    let Some(room) = width.checked_sub(1) else {
        return String::new();
    };
    let name = chars
        .iter()
        .rev()
        .take_while(|&&c| !is_separator(c))
        .count();
    let tail = (name + 1).min(room * 2 / 3);
    let head = room - tail;
    let mut short: String = chars[..head].iter().collect();
    short.push('…');
    short.extend(&chars[chars.len() - tail..]);
    short
}

/// All of `path` in lines of at most `width` characters, broken after a
/// slash where there is one.
pub fn wrap(path: &str, width: usize) -> Vec<String> {
    let mut rest: Vec<char> = path.chars().collect();
    let mut lines = Vec::new();
    while rest.len() > width.max(1) {
        let slash = rest[..width.max(1)].iter().rposition(|&c| is_separator(c));
        let end = slash.filter(|&at| at > 0).map_or(width.max(1), |at| at + 1);
        lines.push(rest.drain(..end).collect());
    }
    lines.push(rest.into_iter().collect());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_and_the_file_name_stay() {
        let cases = [
            ("src/main.rs", 11, "src/main.rs"),
            (
                "vendor/github.com/some/one/main.go",
                20,
                "vendor/gith…/main.go",
            ),
            ("vendor/github.com/some/one/main.go", 14, "vendo…/main.go"),
            ("docs/a_file_with_a_long_name.txt", 16, "docs/…g_name.txt"),
            ("a_file_with_a_long_name.txt", 16, "a_fil…g_name.txt"),
            ("größe/änderung/übung.txt", 16, "größe…/übung.txt"),
            ("abc", 2, "a…"),
            ("abc", 1, "…"),
            ("abc", 0, ""),
        ];
        for (text, width, want) in cases {
            let got = shorten(text, width);
            assert_eq!(got, want, "{text} in {width}");
            assert!(got.chars().count() <= width, "{text} in {width}");
        }
    }

    #[test]
    fn wrapping_loses_nothing() {
        let cases: [(&str, usize, &[&str]); 5] = [
            ("/a/b", 10, &["/a/b"]),
            (
                "/home/me/src/main.rs",
                10,
                &["/home/me/", "src/", "main.rs"],
            ),
            ("/abcdefghijkl", 5, &["/abcd", "efghi", "jkl"]),
            ("", 5, &[""]),
            ("ab", 0, &["a", "b"]),
        ];
        for (path, width, want) in cases {
            let got = wrap(path, width);
            assert_eq!(got, want, "{path} in {width}");
            assert_eq!(got.concat(), path);
        }
    }
}
