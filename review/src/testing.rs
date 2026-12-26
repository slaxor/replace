//! What the tests of the front ends share.

use std::{env, fs, thread};

use subvert::preview::visible;
use tempfile::TempDir;

use crate::Review;

/// A folder with files of the given names and contents.
///
/// # Panics
///
/// If the files cannot be written.
pub fn folder(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().expect("a directory");
    for (name, content) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }
    dir
}

/// Sections of the big list of naughty strings about things subvert does not
/// have: a browser, a database, Ruby, numbers, a profanity filter, ...
const NOT_FOR_SV: [&str; 8] = [
    "Numeric Strings",
    "Script Injection",
    "SQL Injection",
    "Command Injection (Ruby)",
    "Known CVEs and Vulnerabilities",
    "Scunthorpe Problem",
    "Human injection",
    "Excel export vulnerabilities",
];

/// The big list of naughty strings, byte for byte, as far as it can mean
/// anything to subvert.
///
/// # Panics
///
/// If the variable `NAUGHTY_STRINGS` does not say where the list is, as
/// it does in `just torture`.
pub fn naughty_strings() -> Vec<Vec<u8>> {
    let path = env::var_os("NAUGHTY_STRINGS").expect("NAUGHTY_STRINGS, see just torture");
    let list = fs::read(path).expect("the list");
    for_subvert(&list)
}

/// The strings in `list`, without the sections in [`NOT_FOR_SV`]. A
/// section starts with its name after `#` and a tab, below an empty line.
fn for_subvert(list: &[u8]) -> Vec<Vec<u8>> {
    let mut strings = Vec::new();
    let mut above: &[u8] = b"";
    let mut wanted = true;
    for line in list.split(|&byte| byte == b'\n') {
        if let (true, Some(name)) = (above.is_empty(), line.strip_prefix(b"#\t")) {
            let is_name = |other: &&str| other.as_bytes() == name.trim_ascii();
            wanted = !NOT_FOR_SV.iter().any(is_name);
        }
        if wanted && !line.is_empty() && !line.starts_with(b"#") {
            strings.push(line.to_vec());
        }
        above = line;
    }
    strings
}

/// Those that can be typed or given to a program: without NUL, and UTF-8.
pub fn naughty_texts() -> Vec<String> {
    naughty_strings()
        .into_iter()
        .filter(|naughty| !naughty.contains(&0))
        .filter_map(|naughty| String::from_utf8(naughty).ok())
        .collect()
}

/// Runs `check` with each of [`naughty_texts`], many at once: a search
/// waits for a pause in typing first.
///
/// # Panics
///
/// If `check` does.
pub fn check_naughty_texts(check: impl Fn(&str) + Sync) {
    let texts = naughty_texts();
    thread::scope(|scope| {
        for some in texts.chunks(texts.len().div_ceil(32)) {
            scope.spawn(|| some.iter().for_each(|text| check(text)));
        }
    });
}

/// Whether the preview has characters that could deceive.
pub fn shows_control_characters(review: &Review) -> bool {
    let mut pieces = review.preview().iter().flat_map(|row| &row.pieces);
    pieces.any(|(text, _)| visible(text) != *text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_can_be_left_out() {
        let list = b"\
#\tReserved Strings
#
#\tSQL Injection is another section

null

#\tSQL Injection
#
#\tStrings which can cause a SQL injection

DROP TABLE users

# A remark

SELECT

#\tA section added later

\x00new
";
        assert_eq!(for_subvert(list), [&b"null"[..], b"\x00new"]);
    }
}
