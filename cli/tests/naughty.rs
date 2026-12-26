//! subvert with the big list of naughty strings, which `just torture` fetches:
//! as text, as patterns and as names.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use subvert::{Matching, Replacer, apply, preview};
use subvert_review::form;
use subvert_review::testing::{naughty_strings, naughty_texts};
use tempfile::TempDir;

fn subvert(folder: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_subvert"))
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("subvert starts");
    let mut stdin = child.stdin.take().expect("piped");
    stdin.write_all(input).expect("subvert reads");
    drop(stdin);
    child.wait_with_output().expect("subvert ends")
}

/// What subvert makes of `text` with `args`.
fn filtered(args: &[&str], text: &str) -> String {
    let output = subvert(Path::new("."), &[args, &["-"]].concat(), text.as_bytes());
    assert!(output.status.success(), "{args:?}: {output:?}");
    String::from_utf8(output.stdout).expect("UTF-8")
}

/// The files in `folder`, which has no folders in it.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let entries = fs::read_dir(folder).expect("a folder");
    let paths = entries.map(|entry| entry.expect("an entry").path());
    paths
        .map(|path| (path.clone(), fs::read(path).expect("a file")))
        .collect()
}

#[test]
#[ignore = "see just torture"]
fn around_what_is_replaced() {
    let dir = TempDir::new().expect("a directory");
    let content =
        |naughty: &[u8], name: &str| [naughty, b"\n", name.as_bytes(), b"\n", naughty].concat();
    let naughty = naughty_strings();
    for (i, naughty) in naughty.iter().enumerate() {
        fs::write(
            dir.path().join(i.to_string()),
            content(naughty, "FooBarBaz"),
        )
        .expect("write");
    }
    let output = subvert(dir.path(), &["-s", "foo_bar_baz", "new_name"], b"");
    assert!(output.status.success(), "{output:?}");
    for (i, naughty) in naughty.iter().enumerate() {
        let name = match naughty.contains(&0) {
            true => "FooBarBaz",
            false => "NewName",
        };
        let got = fs::read(dir.path().join(i.to_string())).expect("read");
        assert!(
            got == content(naughty, name),
            "{:?}",
            String::from_utf8_lossy(naughty)
        );
    }
}

#[test]
#[ignore = "see just torture"]
fn as_old_text() {
    for old in naughty_texts() {
        let text = format!("{old}\n[{old}]{old}{old}");
        let got = filtered(&["--", &old, "new"], &text);
        assert_eq!(got, text.replace(&old, "new"), "{old:?}");
        for option in ["-s", "-i", "-S"] {
            assert_eq!(
                filtered(&[option, "--", &old, "new"], &old),
                "new",
                "{option} {old:?}"
            );
        }
    }
}

#[test]
#[ignore = "see just torture"]
fn as_new_text() {
    for new in naughty_texts() {
        let escaped = new.replace('\\', r"\\");
        let cases: [(&[&str], &str); 5] = [
            (&[], &new),
            (&["-s"], &new),
            (&["-i"], &new),
            (&["-E"], &escaped),
            (&["-e", "unrelated"], &new),
        ];
        for (options, typed) in cases {
            let args = [options, &["--", "foo", typed]].concat();
            assert_eq!(
                filtered(&args, "(foo)"),
                format!("({new})"),
                "{options:?} {new:?}"
            );
        }
    }
}

#[test]
#[ignore = "see just torture"]
fn as_an_exception() {
    for except in naughty_texts() {
        let text = format!("{except}|foo|{except}");
        let got = filtered(&["-e", &except, "foo", "bar"], &text);
        assert_eq!(got, format!("{except}|bar|{except}"), "{except:?}");
        let list = [except.clone(), "foo".to_owned()];
        if let Some(written) = form::write_texts(&list) {
            assert_eq!(form::texts(&written), list, "{written:?}");
        }
    }
}

/// Most are no valid regular expressions, but none may crash or hang subvert.
#[test]
#[ignore = "see just torture"]
fn as_a_regex() {
    let all = naughty_strings().join(&b'\n');
    for old in naughty_texts() {
        for matching in [Matching::Exact, Matching::IgnoreCase, Matching::Subvert] {
            let start = Instant::now();
            let Ok(replacer) = Replacer::with_regex(&old, "new", matching, &[]) else {
                continue;
            };
            if let Ok(edits) = replacer.edits(&all) {
                apply(&all, &edits);
                preview::changes(&all, &edits);
            }
            let time = start.elapsed();
            assert!(time < Duration::from_secs(10), "{old:?} took {time:?}");
        }
    }
}

#[test]
#[ignore = "see just torture"]
fn as_a_pattern_to_exclude() {
    let dir = TempDir::new().expect("a directory");
    fs::write(dir.path().join("file"), "foo").expect("write");
    for pattern in naughty_texts() {
        let exclude = format!("--exclude={pattern}");
        let output = subvert(dir.path(), &["-n", &exclude, "foo", "bar"], b"");
        let code = output.status.code();
        assert!(matches!(code, Some(0 | 1)), "{pattern:?}: {output:?}");
    }
}

/// A file gets the name or keeps its own, but never leaves its folder,
/// whatever `../../../../etc/passwd` says.
#[test]
#[ignore = "see just torture"]
fn as_a_file_name() {
    let mut renamed = 0;
    for name in naughty_texts() {
        let dir = TempDir::new().expect("a directory");
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).expect("mkdir");
        fs::write(folder.join("foo"), "content").expect("write");

        let output = subvert(&folder, &["-m", "--", "foo", &name], b"");
        let done = output.status.success();
        let now = if done { name.as_str() } else { "foo" };
        let want = BTreeMap::from([(folder.join(now), b"content".to_vec())]);
        assert_eq!(files(&folder), want, "{name:?}: {output:?}");
        assert_eq!(
            fs::read_dir(dir.path()).expect("the outside").count(),
            1,
            "{name:?}"
        );
        if done {
            let output = subvert(&folder, &["-m", "--", &name, "foo"], b"");
            assert!(output.status.success(), "{name:?}: {output:?}");
            assert!(folder.join("foo").exists(), "{name:?}: {output:?}");
            renamed += 1;
        }
    }
    assert!(renamed > 100, "only {renamed} of them were names");
}
