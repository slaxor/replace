//! What `subvert -sgm -x '*.lock' OLD NEW FOLDER` does, as a dry run unless
//! there is a `--write` at the end:
//! `cargo run -p subvert --example folder -- OLD NEW FOLDER [--write]`

use std::env;
use std::error::Error;
use std::io;
use std::path::Path;

use subvert::files::{self, Rehearsal};
use subvert::preview::{self, Line, visible};
use subvert::walk::{Entry, Filter, walk};
use subvert::{Edit, Matching, Replacer, apply};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [old, new, folder] => replace_in(folder, old, new, false),
        [old, new, folder, "--write"] => replace_in(folder, old, new, true),
        _ => Err("usage: folder OLD NEW FOLDER [--write]".into()),
    }
}

fn replace_in(folder: &str, old: &str, new: &str, write: bool) -> Result<(), Box<dyn Error>> {
    let replacer = Replacer::new(old, new, Matching::Subvert, &[])?;
    let filter = Filter {
        gitignore: true,
        exclude: vec!["*.lock".to_owned()],
        ..Filter::default()
    };
    let entries: Vec<Entry> = walk(&[folder.into()], &filter)?.collect::<Result<_, _>>()?;
    for file in entries.iter().filter(|entry| entry.is_file) {
        change_content(&replacer, &file.path, write)?;
    }
    change_names(&replacer, &entries, write)?;
    Ok(())
}

fn change_content(replacer: &Replacer, path: &Path, write: bool) -> io::Result<()> {
    let Some(text) = files::read_text(path)? else {
        return Ok(());
    };
    let edits = replacer.edits(&text)?;
    if edits.is_empty() {
        return Ok(());
    }
    show(path, &text, &edits);
    match write {
        true => files::write(path, &apply(&text, &edits)),
        false => Ok(()),
    }
}

fn show(path: &Path, text: &[u8], edits: &[Edit]) {
    println!("{}", shown(path));
    for change in preview::changes(text, edits) {
        show_lines(change.number, '-', &change.before);
        show_lines(change.number, '+', &change.after);
    }
}

fn shown(path: &Path) -> String {
    visible(&path.to_string_lossy())
}

fn show_lines(first: usize, sign: char, lines: &[Line]) {
    for (i, line) in lines.iter().enumerate() {
        let text: String = line.iter().map(|piece| piece.text.as_str()).collect();
        println!("{:>5} {sign} {}", first + i, visible(&text));
    }
}

/// `entries` list folders before what is in them. From the end, every
/// path is still valid when its turn comes.
fn change_names(replacer: &Replacer, entries: &[Entry], write: bool) -> io::Result<()> {
    let mut rehearsal = Rehearsal::default();
    for from in entries.iter().rev().map(|entry| &entry.path) {
        let Some(to) = replacer.new_path(from)? else {
            continue;
        };
        println!("{} -> {}", shown(from), shown(&to));
        match write {
            true => files::rename(from, &to)?,
            false => rehearsal.rename(from, &to)?,
        }
    }
    Ok(())
}
