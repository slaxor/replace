//! Random texts, and texts made to be hard, only for `just torture`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::sample::select;
use subvert::{Edit, Matching, Replacer, apply, preview};

const MATCHINGS: [Matching; 4] = [
    Matching::Exact,
    Matching::IgnoreCase,
    Matching::SmartCase,
    Matching::Subvert,
];

/// Matches nothing much, everywhere, or in a hard way.
const REGEXES: [&str; 14] = [
    "",
    "^",
    "$",
    r"\b",
    "a*",
    "(a|b)*?",
    "(?s).*",
    r"[^\n]*$",
    r"(.)\1",
    r"(?<=a)b?",
    r"(?!a).",
    r"(a*)(b*)\n?",
    r"\w+[-_ ]\w+",
    r"[^a]\s*",
];

fn replacer(old: &str, new: &str, matching: Matching) -> Replacer {
    Replacer::new(old, new, matching, &[]).expect("a pattern")
}

fn regex(old: &str, new: &str, matching: Matching) -> Replacer {
    Replacer::with_regex(old, new, matching, &[]).expect("a regex")
}

fn replace(replacer: &Replacer, text: &str) -> String {
    let edits = replacer.edits(text.as_bytes()).expect("edits");
    String::from_utf8(apply(text.as_bytes(), &edits)).expect("UTF-8")
}

/// Text with so few different characters that everything repeats.
fn repetitive() -> impl Strategy<Value = String> {
    "[aAbB_ \\-\né]{0,60}"
}

/// `lines` as text again.
fn joined(lines: &[preview::Line]) -> String {
    let text = |line: &preview::Line| line.iter().map(|piece| piece.text.as_str()).collect();
    let lines: Vec<String> = lines.iter().map(text).collect();
    lines.join("\n")
}

/// `text` with the lines of each change replaced by those after it.
fn patched(text: &str, changes: &[preview::Change]) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut done = 0;
    for change in changes {
        let start = change.number - 1;
        let end = start + change.before.len();
        assert_eq!(joined(&change.before), lines[start..end].join("\n"));
        out.extend(lines[done..start].iter().map(|&line| line.to_owned()));
        out.push(joined(&change.after));
        done = end;
    }
    out.extend(lines[done..].iter().map(|&line| line.to_owned()));
    out.join("\n")
}

fn assert_in_order(text: &[u8], edits: &[Edit]) {
    let ranges = edits.iter().map(|edit| &edit.range);
    let end = ranges.fold(0, |done, range| {
        assert!(done <= range.start && range.start <= range.end, "{edits:?}");
        range.end
    });
    assert!(end <= text.len(), "{edits:?}");
}

proptest! {
    #[test]
    #[ignore = "see just torture"]
    fn exact_is_what_a_naive_replacement_does(
        old in "[ab_é]{1,3}",
        new in "[abc]{0,4}",
        text in repetitive(),
    ) {
        let got = replace(&replacer(&old, &new, Matching::Exact), &text);
        prop_assert_eq!(got, text.replace(&old, &new));
    }

    #[test]
    #[ignore = "see just torture"]
    fn whole_words_are_what_lies_between_other_characters(
        old in "[ab_é]{1,3}",
        text in repetitive(),
        as_regex in any::<bool>(),
    ) {
        let new = if as_regex { regex } else { replacer };
        let whole = new(&old, "x", Matching::Exact).whole_words().expect("a pattern");
        let is_other = |c: char| !c.is_alphanumeric() && c != '_';
        let words = text.split_inclusive(is_other).map(|part| {
            let word = part.trim_end_matches(is_other);
            let rest = &part[word.len()..];
            format!("{}{rest}", if word == old { "x" } else { word })
        });
        prop_assert_eq!(replace(&whole, &text), words.collect::<String>());
    }

    #[test]
    #[ignore = "see just torture"]
    fn an_escaped_regex_is_plain_text(
        old in r"[aA.*+?(){}\[\]\\^$|]{1,4}",
        new in r"[a1\\]{0,4}",
        text in r"[aA.*+?(){}\[\]\\^$|]{0,60}",
        matching in select(&MATCHINGS[..3]),
    ) {
        let escaped: String = old.chars().flat_map(|c| match c.is_alphanumeric() {
            true => vec![c],
            false => vec!['\\', c],
        }).collect();
        let as_regex = regex(&escaped, &new.replace('\\', r"\\"), matching);
        let got = replace(&as_regex, &text);
        prop_assert_eq!(got, replace(&replacer(&old, &new, matching), &text));
    }

    #[test]
    #[ignore = "see just torture"]
    fn any_bytes_can_be_searched(
        old in select(&REGEXES[..]),
        matching in select(&MATCHINGS[..]),
        text in proptest::collection::vec(select(&b"aAb_- \n\r\xc3\xa9\xff"[..]), 0..60),
    ) {
        let whole = regex(old, "x", matching).whole_words().expect("a pattern");
        for replacer in [regex(old, "x", matching), whole] {
            let edits = replacer.edits(&text).expect("edits");
            assert_in_order(&text, &edits);
            apply(&text, &edits);
            preview::changes(&text, &edits);
        }
    }

    #[test]
    #[ignore = "see just torture"]
    fn the_preview_shows_what_happens(
        old in select(&REGEXES[..]),
        new in select(&["", "x", r"\0\n\0", r"\n"][..]),
        text in repetitive(),
    ) {
        let edits = regex(old, new, Matching::Exact).edits(text.as_bytes()).expect("edits");
        let changes = preview::changes(text.as_bytes(), &edits);
        let want = String::from_utf8(apply(text.as_bytes(), &edits)).expect("UTF-8");
        prop_assert_eq!(patched(&text, &changes), want);
    }

    #[test]
    #[ignore = "see just torture"]
    fn exceptions_survive(
        except in "[ab_]{1,4}",
        text in "[ab_]{0,60}",
        matching in select(&MATCHINGS[..]),
    ) {
        let all = [except.clone()];
        let replacer = Replacer::new("a", "X", matching, &all).expect("a pattern");
        let kept = text.match_indices(&except).count();
        prop_assert_eq!(replace(&replacer, &text).match_indices(&except).count(), kept);
    }

    #[test]
    #[ignore = "see just torture"]
    fn naming_styles_can_be_undone(
        names in proptest::collection::vec(select(&[
            "foo_bar", "foo-bar", "foo bar", "fooBar", "FooBar", "FOO_BAR",
            "FOO-BAR", "Foo Bar", "Foo bar", "foobar", "FOOBAR", "other",
        ][..]), 0..12),
        between in select(&[", ", "\n", "::", "(", "/"][..]),
    ) {
        let text = names.join(between);
        let there = replace(&replacer("foo_bar", "red_hat_box", Matching::Subvert), &text);
        prop_assert!(!there.to_lowercase().contains("foo"), "{there}");
        let back = replace(&replacer("red_hat_box", "foo_bar", Matching::Subvert), &there);
        prop_assert_eq!(back, text);
    }
}

fn quickest(run: impl Fn()) -> Duration {
    let time = |_| {
        let start = Instant::now();
        run();
        start.elapsed()
    };
    (0..3).map(time).min().unwrap_or_default()
}

/// Eight times the text may take a bit more than eight times as long, but
/// not 64 times. Only the ratio counts, so it does not matter how fast
/// the machine is.
#[test]
#[ignore = "see just torture"]
fn time_grows_with_the_text_only() {
    let lines = "let get_user = GetUser::new(get_user);\n";
    let one_line = "get_user(get_user) ";
    let no_match = "nothing here at all, not even close\n";
    let near_misses = "get_use get_us get_u get_\n";
    let styles = replacer("get_user", "load_all", Matching::Subvert);
    let except = ["get_user(".to_owned()];
    let excepting = Replacer::new("get_user", "x", Matching::Exact, &except).expect("a pattern");
    let whole = replacer("get_user", "load_all", Matching::Subvert)
        .whole_words()
        .expect("a pattern");
    let cases = [
        ("whole words", &whole, lines),
        ("lines", &styles, lines),
        ("one line", &styles, one_line),
        ("no match", &styles, no_match),
        ("near misses", &styles, near_misses),
        ("exceptions", &excepting, one_line),
        (
            "groups",
            &regex(r"(\w+)_(\w+)", r"\2_\1", Matching::Exact),
            lines,
        ),
        (
            "backreference",
            &regex(r"(\w)\1", r"\1", Matching::Exact),
            lines,
        ),
        (
            "regex styles",
            &regex("get_[a-z]+", "x", Matching::Subvert),
            lines,
        ),
        ("every line", &regex("^", "> ", Matching::Exact), lines),
        ("everywhere", &regex("", "-", Matching::Exact), one_line),
    ];
    for (name, replacer, text) in cases {
        let time = |size: usize| {
            let text = text.repeat(size / text.len()).into_bytes();
            quickest(|| {
                let edits = replacer.edits(&text).expect("edits");
                black_box(apply(&text, &edits));
                black_box(preview::changes(&text, &edits));
            })
        };
        let (small, big) = (time(100_000), time(800_000));
        let ratio = big.as_secs_f64() / small.as_secs_f64();
        println!("{name:15} {small:9.1?} {big:9.1?}  x{ratio:.1}");
        assert!(ratio < 24.0, "{name}: {small:?}, then {big:?}");
    }
}

/// Patterns that take forever end in an error instead.
#[test]
#[ignore = "see just torture"]
fn hopeless_regexes_give_up() {
    let text = "a".repeat(100_000);
    for old in [r"(a+)+\1b", r"(a|aa)+\1b", r"(a*)*\1z", r"((a+)\2)+z"] {
        let start = Instant::now();
        let edits = regex(old, "", Matching::Exact).edits(text.as_bytes());
        assert!(edits.is_err(), "{old}");
        assert!(start.elapsed() < Duration::from_secs(10), "{old}");
    }
}
