//! How long searching, replacing and showing the changes takes.
//! `just bench` compares with the run before, `just profile` shows where
//! the time goes.

#[cfg(unix)]
mod flamegraph;

use std::fs;
use std::hint::black_box;
use std::path::Path;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use subvert::walk::{Filter, walk};
use subvert::{Matching, Replacer, apply, files, preview};
use tempfile::TempDir;

/// Two of these lines contain a name in some naming style.
const LINES: &str = "\
    let user = config.get_user(id)?; // see the notes on users
    the quick brown fox jumps over the lazy dog
    if (!isValid) { return new GetUserError(\"no such user\"); }
    0123456789 größe += naïve_résumé[i] * 0x7f;
";
const MEGABYTE: usize = 1 << 20;

/// At least `size` bytes of `LINES`.
fn text(size: usize) -> Vec<u8> {
    LINES.repeat(size / LINES.len() + 1).into_bytes()
}

fn plain(old: &str, new: &str, matching: Matching) -> Replacer {
    Replacer::new(old, new, matching, &[]).expect("a pattern")
}

fn regex(old: &str, new: &str, matching: Matching) -> Replacer {
    Replacer::with_regex(old, new, matching, &[]).expect("a pattern")
}

fn finding(c: &mut Criterion) {
    let except = ["get_user(id)".to_owned()];
    let excepting = Replacer::new("get_user", "load", Matching::Subvert, &except);
    let cases = [
        ("exact", plain("get_user", "load", Matching::Exact)),
        ("no match", plain("get_group", "load", Matching::Exact)),
        ("any case", plain("get_user", "load", Matching::IgnoreCase)),
        (
            "naming styles",
            plain("get_user", "load", Matching::Subvert),
        ),
        ("exception", excepting.expect("a pattern")),
        ("regex", regex(r"get_\w+", "load", Matching::Exact)),
        (
            "regex groups",
            regex(r"(\w+)_(\w+)", r"\2_\1", Matching::Exact),
        ),
        (
            "regex styles",
            regex("get_[a-z]+", "load", Matching::Subvert),
        ),
        (
            "regex backreference",
            regex(r"(\w)\1", "<\\1>", Matching::Exact),
        ),
    ];
    let whole = |replacer: Replacer| replacer.whole_words().expect("a pattern");
    let cases = cases.into_iter().chain([
        (
            "whole words",
            whole(plain("get_user", "load", Matching::Exact)),
        ),
        (
            "whole words styles",
            whole(plain("get_user", "load", Matching::Subvert)),
        ),
    ]);
    let text = text(MEGABYTE);
    let mut group = c.benchmark_group("find");
    group.throughput(Throughput::Bytes(text.len() as u64));
    for (name, replacer) in cases {
        group.bench_function(name, |b| b.iter(|| replacer.edits(black_box(&text))));
    }
    group.finish();
}

/// Twice the text should take twice as long, not four times.
fn showing(c: &mut Criterion) {
    let replacer = plain("get_user", "load", Matching::Subvert);
    let mut group = c.benchmark_group("show");
    for (name, size) in [("1 MB", MEGABYTE), ("2 MB", 2 * MEGABYTE)] {
        let text = text(size);
        let edits = replacer.edits(&text).expect("edits");
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_function(name, |b| {
            b.iter(|| preview::changes(black_box(&text), &edits))
        });
    }
    group.finish();
}

fn applying(c: &mut Criterion) {
    let replacer = plain("get_user", "load", Matching::Subvert);
    let text = text(MEGABYTE);
    let edits = replacer.edits(&text).expect("edits");
    let mut group = c.benchmark_group("apply");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("1 MB", |b| b.iter(|| apply(black_box(&text), &edits)));
    group.finish();
}

/// `count` files of 4 KB, 50 to a folder.
fn tree(count: usize) -> TempDir {
    let dir = TempDir::new().expect("a directory");
    for i in 0..count {
        let folder = dir.path().join(format!("folder {}", i / 50));
        fs::create_dir_all(&folder).expect("mkdir");
        fs::write(folder.join(format!("{i}.txt")), text(4096)).expect("write");
    }
    dir
}

/// How many replacements there are below `folder`.
fn count(folder: &Path, replacer: &Replacer) -> usize {
    let entries = walk(&[folder.to_path_buf()], &Filter::default()).expect("a folder");
    let files = entries.filter_map(Result::ok).filter(|entry| entry.is_file);
    files
        .filter_map(|file| files::read_text(&file.path).expect("a file"))
        .map(|text| replacer.edits(&text).expect("edits").len())
        .sum()
}

fn folders(c: &mut Criterion) {
    let dir = tree(1000);
    let replacer = plain("get_user", "load", Matching::Subvert);
    let mut group = c.benchmark_group("folder");
    group.throughput(Throughput::Elements(1000));
    group.bench_function("1000 files", |b| b.iter(|| count(dir.path(), &replacer)));
    group.finish();
}

#[cfg(unix)]
fn criterion() -> Criterion {
    Criterion::default().with_profiler(flamegraph::Flamegraph::default())
}

#[cfg(not(unix))]
fn criterion() -> Criterion {
    Criterion::default()
}

criterion_group! {
    name = speed;
    config = criterion();
    targets = finding, showing, applying, folders
}
criterion_main!(speed);
