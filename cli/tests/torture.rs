//! subvert against files, names and interruptions made to break it, only for
//! `just torture`.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use proptest::sample::select;
use tempfile::TempDir;

fn command(folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_subvert"));
    command.args(args).current_dir(folder).stdin(Stdio::null());
    command
}

fn subvert(folder: &Path, args: &[&str]) -> Output {
    command(folder, args).output().expect("subvert runs")
}

fn lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    text.lines().map(str::to_owned).collect()
}

/// Every file below `folder` with its content.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        match fs::symlink_metadata(&path).expect("metadata") {
            kind if kind.is_dir() => all.extend(files(&path)),
            kind if kind.is_file() => {
                let content = fs::read(&path).expect("a file");
                all.insert(path, content);
            }
            _ => {}
        }
    }
    all
}

/// Names from so few letters that new names collide all the time.
fn paths() -> impl Strategy<Value = Vec<String>> {
    let path = proptest::collection::vec("[abAB_]{1,3}", 1..4).prop_map(|names| names.join("/"));
    proptest::collection::vec(path, 1..25)
}

/// Creates what is possible of `paths`: some are files where others need
/// a folder. The content of each file is its path as it was.
fn grow(folder: &Path, paths: &[String]) {
    for path in paths {
        let file = folder.join(path);
        let parent = file.parent().expect("a parent");
        if fs::create_dir_all(parent).is_ok() && !file.exists() {
            fs::write(&file, format!("#{path}#")).expect("write");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// The renames and problems a dry run announces are those of the real
    /// run, and no file gets lost or overwritten.
    #[test]
    #[ignore = "see just torture"]
    fn a_dry_run_tells_the_truth(
        paths in paths(),
        (old, new) in select(&[
            ("a", "b"), ("b", ""), ("ab", "ba"), ("_", "a"), ("a", "a_a"), ("A", "a"),
        ][..]),
        option in select(&["-m", "-mi", "-mS", "-ms", "-mE"][..]),
    ) {
        let dir = TempDir::new().expect("a directory");
        grow(dir.path(), &paths);
        let before = files(dir.path());
        let is_rename = |line: &String| line.contains(" -> ");
        let is_problem = |line: &String| line.starts_with("subvert: ");

        let dry = subvert(dir.path(), &[option, "-n", old, new]);
        prop_assert_eq!(&files(dir.path()), &before, "a dry run changes nothing");
        let real = subvert(dir.path(), &[option, old, new]);
        let after = files(dir.path());

        let pick = |out: &[u8], wanted: &dyn Fn(&String) -> bool| -> Vec<String> {
            lines(out).into_iter().filter(|line| wanted(line)).collect()
        };
        prop_assert_eq!(pick(&dry.stdout, &is_rename), pick(&real.stdout, &is_rename));
        prop_assert_eq!(pick(&dry.stderr, &is_problem), pick(&real.stderr, &is_problem));
        prop_assert_eq!(dry.status.code(), real.status.code());
        prop_assert_eq!(after.len(), before.len());
        prop_assert!(after.values().all(|content| content.starts_with(b"#")));
    }

    /// Without -m, each file becomes what the filter makes of it.
    #[test]
    #[ignore = "see just torture"]
    fn files_and_the_filter_agree(
        text in "[aAbB_ \\-\r\né]{0,80}",
        (old, new) in select(&[
            ("a", "b"), ("a_b", "xYz"), ("b", ""), ("B a", "_"), ("é", "ee"),
        ][..]),
        option in select(&["-s", "-i", "-S", "-E", "-Es"][..]),
    ) {
        let dir = TempDir::new().expect("a directory");
        let file = dir.path().join("file");
        fs::write(&file, &text).expect("write");
        let input = fs::File::open(&file).expect("the file");
        let filter = command(dir.path(), &[option, old, new, "-"]).stdin(input).output();
        subvert(dir.path(), &[option, old, new]);
        let filtered = filter.expect("subvert runs").stdout;
        prop_assert_eq!(fs::read(&file).expect("read"), filtered);
    }
}

#[test]
#[ignore = "see just torture"]
fn odd_names_and_things_that_are_no_files() {
    let dir = TempDir::new().expect("a directory");
    let at = |name: &[u8]| dir.path().join(OsStr::from_bytes(name));
    let long = [b"foo".as_slice(), &[b'x'; 252]].concat();
    let names: [&[u8]; 7] = [
        b"-foo",
        b"foo -rf *",
        b"foo\nnew line",
        b"foo_\xff\xfe",
        b"$(foo)",
        "foo ß 🦀".as_bytes(),
        &long,
    ];
    for name in names {
        fs::write(at(name), "foo").expect("write");
    }
    symlink(".", at(b"loop")).expect("a link");
    symlink("nowhere", at(b"dangling_foo")).expect("a link");
    let _socket = UnixListener::bind(at(b"socket_foo")).expect("a socket");
    let pipe = Command::new("mkfifo").arg(at(b"pipe_foo")).status();
    assert!(pipe.expect("mkfifo runs").success());

    let output = subvert(dir.path(), &["-m", "foo", "longer"]);

    let errors = lines(&output.stderr);
    let problems = errors.iter().filter(|line| line.starts_with("subvert: "));
    assert_eq!(problems.count(), 1, "only the long name: {errors:?}");
    assert!(
        files(dir.path())
            .values()
            .all(|content| content == b"longer")
    );
    let mut left: Vec<OsString> = fs::read_dir(dir.path())
        .expect("the folder")
        .map(|entry| entry.expect("an entry").file_name())
        .filter(|name| name.as_bytes().windows(3).any(|part| part == b"foo"))
        .collect();
    assert_eq!(left.pop().as_deref(), Some(OsStr::from_bytes(&long)));
    assert!(left.is_empty(), "{left:?}");
}

/// A limit on the size of files is as good as a full disk.
#[test]
#[ignore = "see just torture"]
fn a_full_disk_leaves_the_file_alone() {
    let dir = TempDir::new().expect("a directory");
    let text = "foo\n".repeat(50_000);
    fs::write(dir.path().join("big"), &text).expect("write");
    fs::write(dir.path().join("small"), "foo").expect("write");
    let limited = "trap '' XFSZ; ulimit -f 100; exec \"$0\" foo longer";
    let mut shell = Command::new("sh");
    shell.args(["-c", limited, env!("CARGO_BIN_EXE_subvert")]);
    let output = shell.current_dir(dir.path()).output().expect("sh runs");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let got = files(dir.path());
    assert_eq!(got.len(), 2, "no temporary file: {:?}", got.keys());
    assert!(got[&dir.path().join("big")] == text.as_bytes());
    assert_eq!(got[&dir.path().join("small")], b"longer");
}

#[test]
#[ignore = "see just torture"]
fn unreadable_files_do_not_stop_the_rest() {
    let dir = TempDir::new().expect("a directory");
    for (name, mode) in [("a", 0o000), ("b", 0o444), ("c", 0o644)] {
        let path = dir.path().join(name);
        fs::write(&path, "foo").expect("write");
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("chmod");
    }
    let output = subvert(dir.path(), &["foo", "bar"]);
    assert_eq!(output.status.code(), Some(1));
    let read = |name| fs::read_to_string(dir.path().join(name)).expect("read");
    assert_eq!((read("b").as_str(), read("c").as_str()), ("foo", "bar"));
}

/// Killed at any moment, subvert leaves each file either old or new.
#[test]
#[ignore = "see just torture"]
fn killed_in_the_middle() {
    const COUNT: usize = 1000;
    let (old, new) = ("foo\n".repeat(200), "longer\n".repeat(200));
    let mut in_the_middle = 0;
    for round in 0..60 {
        let dir = TempDir::new().expect("a directory");
        for i in 0..COUNT {
            fs::write(dir.path().join(format!("f{i}")), &old).expect("write");
        }
        let mut child = command(dir.path(), &["foo", "longer"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("subvert starts");
        thread::sleep(Duration::from_millis(round));
        child.kill().expect("killed");
        child.wait().expect("ended");

        let mut got = files(dir.path());
        got.retain(|path, _| {
            let name = path.file_name().unwrap_or_default();
            !name.as_bytes().starts_with(b".subvert-")
        });
        assert_eq!(got.len(), COUNT, "round {round}");
        let changed = got.values().filter(|text| **text == new.as_bytes()).count();
        let unchanged = got.values().filter(|text| **text == old.as_bytes()).count();
        assert_eq!(changed + unchanged, COUNT, "round {round}: half a file");
        in_the_middle += usize::from(changed > 0 && unchanged > 0);
    }
    assert!(in_the_middle > 0, "never killed while it was at work");
}

#[test]
#[ignore = "see just torture"]
fn a_hundred_thousand_files() {
    let dir = TempDir::new().expect("a directory");
    for i in 0..100_000 {
        let folder = dir.path().join(format!("foo {}", i / 500));
        if i % 500 == 0 {
            fs::create_dir(&folder).expect("mkdir");
        }
        fs::write(folder.join(format!("foo {i}")), "foo_bar").expect("write");
    }
    let start = Instant::now();
    let output = subvert(dir.path(), &["-sm", "foo", "x"]);
    println!("100,000 files in {:.1?}", start.elapsed());
    let summary = lines(&output.stderr);
    let want = "100000 replacements in 100000 files, 100200 renamed";
    assert_eq!(summary, [want]);
    assert!(
        files(dir.path())
            .values()
            .all(|content| content == b"x_bar")
    );
}

/// Paths longer than the system takes are reported, and what is above
/// them is done.
#[test]
#[ignore = "see just torture"]
fn folders_deeper_than_a_path_can_be() {
    let dir = TempDir::new().expect("a directory");
    let deep = "mkdir foo_$i; echo foo > foo_$i/file; cd foo_$i || exit 0";
    let script = format!("i=0; while [ $i -lt 700 ]; do {deep}; i=$((i+1)); done");
    let grown = Command::new("sh")
        .args(["-c", &script])
        .current_dir(dir.path())
        .status();
    assert!(grown.expect("sh runs").success());
    let output = subvert(dir.path(), &["-m", "foo", "x"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(dir.path().join("x_0/x_1/x_2/file").exists());
    assert!(!dir.path().join("foo_0").exists());
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(errors.contains("File name too long"), "{errors}");
}
