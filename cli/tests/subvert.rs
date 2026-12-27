//! Runs subvert on a small tree and compares the files it leaves behind.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

type Files<'a> = &'a [(&'a str, &'a str)];
/// Arguments, input and the files wanted afterwards.
type Case<'a> = (&'a [&'a str], &'a str, Vec<(String, String)>);

const TREE: Files = &[
    (".git/config", "foo_bar"),
    (".gitignore", "/target\n"),
    ("foo_bar/foo-bar.txt", "foo-bar FooBar"),
    ("foo_bar/logo.bin", "foo_bar\0"),
    ("notes.md", "Foo Bar, foo_bar, FOO_BAR\n"),
    ("target/out.txt", "foo_bar"),
];

fn tree(files: Files) -> TempDir {
    let dir = TempDir::new().expect("a directory");
    for (name, content) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        fs::write(path, content).expect("write");
    }
    dir
}

fn subvert(dir: &TempDir, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_subvert"))
        .args(args)
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("subvert starts");
    let mut stdin = child.stdin.take().expect("piped");
    stdin.write_all(input.as_bytes()).expect("subvert reads");
    drop(stdin);
    child.wait_with_output().expect("subvert ends")
}

fn contents(dir: &Path, root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).expect("a directory") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files.extend(contents(&path, root));
        } else {
            let name = path.strip_prefix(root).expect("below the root");
            let content = fs::read_to_string(&path).expect("read");
            files.push((name.display().to_string(), content));
        }
    }
    files.sort();
    files
}

/// `TREE` with some files replaced: name before, name after, content after.
fn changed(changes: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = TREE
        .iter()
        .map(|&(name, content)| {
            let change = changes.iter().find(|(before, ..)| *before == name);
            let (name, content) = change.map_or((name, content), |&(_, after, new)| (after, new));
            (name.to_owned(), content.to_owned())
        })
        .collect();
    files.sort();
    files
}

#[test]
fn changes_the_files_it_should() {
    let text = "foo_bar/foo-bar.txt";
    let logo = "foo_bar/logo.bin";
    let out = "target/out.txt";
    let cases: [Case; 12] = [
        (
            &["foo_bar", "baz"],
            "",
            changed(&[
                ("notes.md", "notes.md", "Foo Bar, baz, FOO_BAR\n"),
                (out, out, "baz"),
            ]),
        ),
        (
            &["-s", "FooBar", "BarFoo"],
            "",
            changed(&[
                (text, text, "bar-foo BarFoo"),
                ("notes.md", "notes.md", "Bar Foo, bar_foo, BAR_FOO\n"),
                (out, out, "bar_foo"),
            ]),
        ),
        (
            &["-smg", "-e", "Foo Bar", "FooBar", "BarFoo"],
            "",
            changed(&[
                (text, "bar_foo/bar-foo.txt", "bar-foo BarFoo"),
                (logo, "bar_foo/logo.bin", "foo_bar\0"),
                ("notes.md", "notes.md", "Foo Bar, bar_foo, BAR_FOO\n"),
            ]),
        ),
        (
            &["-i", "-x", "/foo_bar/", "-x", "*.md", "foo_bar", "baz"],
            "",
            changed(&[(out, out, "baz")]),
        ),
        (
            &["-S", "-X", ".gitignore", "foo_bar", "baz"],
            "",
            changed(&[("notes.md", "notes.md", "Foo Bar, baz, baz\n")]),
        ),
        (
            &["-S", "FOO_BAR", "baz"],
            "",
            changed(&[("notes.md", "notes.md", "Foo Bar, foo_bar, baz\n")]),
        ),
        (
            &["FooBar", "Baz", "./foo_bar", "notes.md"],
            "",
            changed(&[(text, text, "foo-bar Baz")]),
        ),
        (
            &["-sw", "foo", "x"],
            "",
            changed(&[
                (text, text, "x-bar XBar"),
                ("notes.md", "notes.md", "X Bar, x_bar, X_BAR\n"),
                (out, out, "x_bar"),
            ]),
        ),
        (&["-smn", "FooBar", "BarFoo"], "", changed(&[])),
        (
            &["-smc", "FooBar", "BarFoo"],
            "n\ny\ns\nq\n",
            changed(&[(text, text, "foo-bar BarFoo")]),
        ),
        (&["-sc", "FooBar", "BarFoo"], "", changed(&[])),
        (&["nothing", "like this"], "", changed(&[])),
    ];
    for (args, input, want) in cases {
        let dir = tree(TREE);
        let output = subvert(&dir, args, input);
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert_eq!(contents(dir.path(), dir.path()), want, "{args:?}");
    }
}

#[test]
fn filters_standard_input() {
    let dir = tree(&[]);
    let output = subvert(&dir, &["-s", "foo_bar", "baz", "-"], "FooBar foo-bar\n");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"Baz baz\n");
}

#[test]
fn a_dry_run_shows_lines_and_new_names() {
    let dir = tree(&[("foo.txt", "a\nfoo Foo\n")]);
    let output = subvert(&dir, &["-smn", "foo", "bar"], "");
    let shown = String::from_utf8(output.stdout).expect("UTF-8");
    let want = "./foo.txt\n2- foo Foo\n2+ bar Bar\n./foo.txt -> ./bar.txt\n";
    assert_eq!(shown, want);
    let summary = String::from_utf8(output.stderr).expect("UTF-8");
    assert_eq!(summary, "dry run: 2 replacements in 1 file, 1 renamed\n");
}

#[test]
fn failures_do_not_stop_the_rest() {
    let cases: [(&[&str], &str); 4] = [
        (&["-m", "foo", "bar"], "bar.txt exists"),
        (&["-mn", "foo", "bar"], "bar.txt exists"),
        (&["-m", "foo", "a/b"], "is not a file name"),
        (&["foo", "bar", "missing", "other.txt"], "missing"),
    ];
    for (args, message) in cases {
        let dir = tree(&[("foo.txt", ""), ("bar.txt", "taken"), ("other.txt", "foo")]);
        let output = subvert(&dir, args, "");
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let errors = String::from_utf8(output.stderr).expect("UTF-8");
        assert!(errors.contains(message), "{args:?}: {errors}");
        assert!(
            errors.contains("1 replacement in 1 file"),
            "{args:?}: {errors}"
        );
        let taken = fs::read_to_string(dir.path().join("bar.txt")).expect("read");
        assert_eq!(taken, "taken", "{args:?}");
    }
}

#[test]
fn regexes_change_contents_and_names() {
    let dir = tree(&[("img_01.txt", "root@kea\n")]);
    let args = ["-Em", r"^(\w+)[@_](\w+)", r"\2-\1"];
    let output = subvert(&dir, &args, "");
    assert!(output.status.success(), "{output:?}");
    let got = fs::read_to_string(dir.path().join("01-img.txt")).expect("the new name");
    assert_eq!(got, "kea-root\n");
}

#[test]
fn text_that_is_not_utf8_stays_as_it_is() {
    let dir = tree(&[]);
    let file = dir.path().join("latin-1.txt");
    fs::write(&file, b"gr\xfc\xdfe foo \xff").expect("write");
    let output = subvert(&dir, &["foo", "bar"], "");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(&file).expect("read"), b"gr\xfc\xdfe bar \xff");
}

/// Looking at a change has to be safe, whoever wrote the file.
#[test]
fn a_preview_cannot_be_forged() {
    let dir = tree(&[("foo", "foo\x1b[2K\rnothing\r\n")]);
    let output = subvert(&dir, &["-n", "foo", "bar"], "");
    let shown = String::from_utf8(output.stdout).expect("UTF-8");
    assert_eq!(shown, "./foo\n1- foo·[2K·nothing\n1+ bar·[2K·nothing\n");
}
