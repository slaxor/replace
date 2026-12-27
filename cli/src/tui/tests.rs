//! The screen from the command line to replaced files, without a terminal.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use clap::Parser;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use subvert_review::State;
use subvert_review::form::Field;
use subvert_review::testing::{check_naughty_texts, folder, shows_control_characters};

use super::screen::{Focus, Screen};
use crate::args::Args;

/// The screen that `subvert --tui` with `options` shows for `folder`.
fn screen(folder: &Path, options: &[&str]) -> Screen {
    let folder = folder.to_str().expect("valid unicode");
    let args = [&["subvert", "--tui"], options, &[folder]].concat();
    Screen::new(&Args::parse_from(args)).expect("a screen")
}

fn press(screen: &mut Screen, code: KeyCode, modifiers: KeyModifiers) {
    screen.handle(&Event::Key(KeyEvent::new(code, modifiers)));
}

fn press_key(screen: &mut Screen, code: KeyCode) {
    press(screen, code, KeyModifiers::NONE);
}

fn write(screen: &mut Screen, text: &str) {
    for c in text.chars() {
        press_key(screen, KeyCode::Char(c));
    }
}

fn drawn(screen: &mut Screen, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal");
    terminal.draw(|frame| screen.draw(frame)).expect("drawn");
    let buffer = terminal.backend().buffer();
    let rows = buffer.content().chunks(usize::from(width));
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}

#[test]
fn from_options_to_replaced_files() {
    let dir = folder(&[
        ("foo_bar/a.txt", "FooBar\nFoo Bar\n"),
        ("b.txt", "foo-bar"),
        ("c.lock", "foo_bar"),
    ]);
    let options = ["-sm", "-x", "*.lock", "-e", "Foo Bar", "FooBar", "BarFoo"];
    let mut screen = screen(dir.path(), &options);
    screen.review.wait();
    let status = "2 replacements in 2 files, 1 new name, 4 looked at";
    assert_eq!(screen.review.status(), status);

    press_key(&mut screen, KeyCode::Enter);
    assert!(screen.question.is_some());
    press_key(&mut screen, KeyCode::Char('y'));
    while screen.is_busy() {
        screen.hear();
    }

    let cases = [
        ("bar_foo/a.txt", "BarFoo\nFoo Bar\n"),
        ("b.txt", "bar-foo"),
        ("c.lock", "foo_bar"),
    ];
    for (name, want) in cases {
        let got = fs::read_to_string(dir.path().join(name)).expect("the file");
        assert_eq!(got, want, "{name}");
    }
    let outcomes = screen.into_outcomes();
    assert_eq!(outcomes.len(), 1);
    assert_eq!((outcomes[0].replacements, outcomes[0].renamed), (2, 1));
}

#[test]
fn only_y_replaces() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    screen.review.wait();
    for no in [KeyCode::Char('n'), KeyCode::Enter, KeyCode::Esc] {
        press_key(&mut screen, KeyCode::Enter);
        assert!(screen.question.is_some(), "{no:?}");
        screen.handle(&Event::Paste("y".into()));
        press_key(&mut screen, no);
        assert!(screen.question.is_none(), "{no:?}");
        assert_eq!(*screen.review.state(), State::Ready, "{no:?}");
    }
    assert!(!screen.is_closed());
}

#[test]
fn filling_in_the_form() {
    let dir = folder(&[("a.txt", "foo Foo"), ("b.lock", "foo")]);
    let mut screen = screen(dir.path(), &["", ""]);
    assert_eq!(*screen.review.state(), State::Idle);
    screen.handle(&Event::Paste("foo\ny".into()));
    press_key(&mut screen, KeyCode::Tab);
    write(&mut screen, "bar");
    press_key(&mut screen, KeyCode::Tab);
    write(&mut screen, "*.lock");
    screen.review.wait();
    let one = "1 replacement in 1 file, 2 looked at";
    let two = "2 replacements in 1 file, 2 looked at";
    assert_eq!(screen.review.status(), one);
    press_key(&mut screen, KeyCode::Tab);
    press_key(&mut screen, KeyCode::Tab);
    assert_eq!(screen.focus, Focus::Switches);
    screen.handle(&Event::Paste("s".into()));
    assert_eq!(screen.review.status(), one, "only a key is a switch");
    for (option, want) in [('s', two), ('i', two), ('i', one), ('S', two), ('x', two)] {
        press_key(&mut screen, KeyCode::Char(option));
        screen.review.wait();
        assert_eq!(screen.review.status(), want, "{option}");
    }
}

#[test]
fn starts_where_something_is_missing() {
    let dir = folder(&[]);
    let cases = [
        (["", ""], Field::Old),
        (["foo", ""], Field::New),
        (["", "bar"], Field::Old),
        (["foo", "bar"], Field::Old),
    ];
    for (options, want) in cases {
        let screen = screen(dir.path(), &options);
        assert_eq!(screen.focus, Focus::Field(want), "{options:?}");
    }
}

#[test]
fn tab_goes_around() {
    let dir = folder(&[]);
    let mut screen = screen(dir.path(), &["", ""]);
    let mut there = vec![screen.focus];
    for _ in 0..6 {
        press_key(&mut screen, KeyCode::Tab);
        there.push(screen.focus);
    }
    assert_eq!(there[4], Focus::Switches);
    let mut back = vec![screen.focus];
    for _ in 0..6 {
        press(&mut screen, KeyCode::BackTab, KeyModifiers::SHIFT);
        back.push(screen.focus);
    }
    back.reverse();
    assert_eq!(there, back);
    assert_eq!(there[0], there[6]);
}

#[test]
fn pasting_takes_one_line() {
    let dir = folder(&[]);
    for text in ["foo", "foo\ny", "foo\r\ny", "foo\ry"] {
        let mut screen = screen(dir.path(), &["", ""]);
        screen.handle(&Event::Paste(text.into()));
        let old = screen.fields[Field::Old as usize].value();
        assert_eq!(old, "foo", "{text:?}");
    }
}

#[test]
fn how_to_answer_always_shows() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    screen.review.wait();
    press_key(&mut screen, KeyCode::Enter);
    let rows = drawn(&mut screen, 30, 12);
    let hint = "y: yes, any other key: no";
    assert!(rows[10].starts_with(hint), "{rows:?}");
}

#[test]
fn a_regex_with_groups() {
    let dir = folder(&[("a.txt", "root@kea\n")]);
    let mut screen = screen(dir.path(), &["-E", r"(\w+)@(", r"\2: \1"]);
    screen.review.wait();
    assert!(screen.review.message.is_some(), "not a regex yet");
    write(&mut screen, r"\w+)");
    screen.review.wait();
    assert_eq!(screen.review.message, None);
    let rows = drawn(&mut screen, 80, 24);
    for want in ["[x] E Regex", "- root@kea", "+ kea: root"] {
        let found = rows.iter().any(|row| row.contains(want));
        assert!(found, "{want:?} in\n{}", rows.join("\n"));
    }
}

#[test]
fn every_switch_fits_and_works() {
    let dir = folder(&[("a.txt", "foo foos")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    while screen.focus != Focus::Switches {
        press_key(&mut screen, KeyCode::Tab);
    }
    let cases = [
        ('w', "[x] w Whole words"),
        ('E', "[x] E Regex"),
        ('m', "[x] m Rename files too"),
        ('g', "[x] g Skip what git ignores"),
    ];
    for (option, want) in cases {
        press_key(&mut screen, KeyCode::Char(option));
        let rows = drawn(&mut screen, 80, 24);
        let found = rows.iter().any(|row| row.contains(want));
        assert!(found, "{want:?} in\n{}", rows.join("\n"));
    }
    screen.review.wait();
    let status = "1 replacement in 1 file, 2 looked at";
    assert_eq!(screen.review.status(), status);
}

#[test]
fn typing_a_folder() {
    let dir = folder(&[("sub/a.txt", "foo"), ("b.txt", "foo")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    press(&mut screen, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(screen.focus, Focus::Field(Field::Folder));
    write(&mut screen, "/nowhere");
    press_key(&mut screen, KeyCode::Enter);
    assert!(screen.review.message.is_some(), "no such folder");
    press(&mut screen, KeyCode::Char('u'), KeyModifiers::CONTROL);
    screen.handle(&Event::Paste(dir.path().join("sub").display().to_string()));
    press_key(&mut screen, KeyCode::Enter);
    screen.review.wait();
    assert_eq!(screen.review.message, None);
    assert_eq!(screen.review.items().len(), 1);
}

#[test]
fn keys_in_the_folder_field() {
    use KeyCode::{BackTab, Backspace, Char, Down, Enter, Left, Tab, Up};
    let dir = folder(&[
        ("cli/src/tui/a", ""),
        ("cli/tests/a", ""),
        ("gui/src/a", ""),
    ]);
    let root = dir.path().canonicalize().expect("a folder");
    let [slash, t, u, x] = ['/', 't', 'u', 'x'].map(Char);
    let folder = Focus::Field(Field::Folder);
    let next = Focus::Field(Field::Old);
    let cases: [(&[KeyCode], &str, &str, Focus); 18] = [
        (&[Backspace], "", "", folder),
        (&[Left, Backspace], "/ci", "/cli", folder),
        (&[t], "/cli/t", "/cli", folder),
        (&[slash, t], "/cli/t", "/cli", folder),
        (&[t, Backspace], "/cli/", "/cli", folder),
        (&[t, Backspace, Backspace], "/cli", "/cli", folder),
        (&[Down, Enter], "", "", folder),
        (&[Down, Down, Enter], "/cli/src", "/cli/src", folder),
        (&[Down, Down, Up, Enter], "", "", folder),
        (&[Down, Down, Tab], "/cli/src", "/cli/src", next),
        (&[t, u, Enter], "/cli/src/tui", "/cli/src/tui", folder),
        (&[t, u, Tab], "/cli/src/tui", "/cli/src/tui", next),
        (
            &[t, u, BackTab],
            "/cli/src/tui",
            "/cli/src/tui",
            Focus::Switches,
        ),
        (&[slash, Tab], "/cli", "/cli", next),
        (&[slash, Down, Enter], "/cli/src", "/cli/src", folder),
        (&[Backspace, u, Down, Enter], "/gui/src", "/gui/src", folder),
        (&[x, x, Enter], "/cli/xx", "/cli", folder),
        (&[x, x, Tab], "/cli/xx", "/cli", folder),
    ];
    for (keys, shown, searched, focus) in cases {
        let mut screen = screen(&root.join("cli"), &["foo", "bar"]);
        press_key(&mut screen, BackTab);
        for key in keys {
            press_key(&mut screen, *key);
        }
        let inside = |path: &str| format!("{}{path}", root.display());
        let field = screen.fields[Field::Folder as usize].value();
        assert_eq!(field, inside(shown), "{keys:?}");
        assert_eq!(screen.folder, Path::new(&inside(searched)), "{keys:?}");
        assert_eq!(screen.focus, focus, "{keys:?}");
    }
}

#[test]
fn folders_take_the_place_of_the_files() {
    let dir = folder(&[("sub/a.txt", "foo"), ("other/x", "")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    screen.review.wait();
    let listed = |screen: &mut Screen| {
        let rows = drawn(screen, 80, 24);
        let list = rows[6..].iter().map_while(|row| row.split_once('│'));
        let names = list.filter_map(|(left, _)| left.split_whitespace().next());
        names.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(listed(&mut screen), ["sub/a.txt"]);
    press_key(&mut screen, KeyCode::BackTab);
    assert_eq!(listed(&mut screen), ["^", "other", "sub"]);
    write(&mut screen, "s");
    assert_eq!(listed(&mut screen), ["sub"]);
    press_key(&mut screen, KeyCode::Tab);
    screen.review.wait();
    assert_eq!(listed(&mut screen), ["a.txt"]);
}

#[test]
fn shows_the_form_the_files_and_the_lines() {
    let dir = folder(&[("a.txt", "one\nfoo\n"), ("foo.txt", "")]);
    let mut screen = screen(dir.path(), &["-m", "foo", "bar"]);
    screen.review.wait();
    let rows = drawn(&mut screen, 80, 24);
    let shown = [
        "Old       foo",
        "New       bar",
        "[ ] s All naming styles",
        "[ ] E Regex",
        "[x] m Rename files too",
        "a.txt                         1│",
        "foo.txt → bar.txt",
        "    2 - foo",
        "    2 + bar",
        "1 replacement in 1 file, 1 new name, 3 looked at",
        "Esc quit",
    ];
    for want in shown {
        let found = rows.iter().any(|row| row.contains(want));
        assert!(found, "{want:?} in\n{}", rows.join("\n"));
    }
}

#[test]
fn draws_at_any_size() {
    let dir = folder(&[("a.txt", "foo"), ("foo", "")]);
    let mut screen = screen(dir.path(), &["-m", "foo", "bar"]);
    screen.review.wait();
    for (width, height) in [(1, 1), (7, 5), (45, 12), (200, 60)] {
        drawn(&mut screen, width, height);
    }
}

#[test]
fn a_replacement_is_not_interrupted() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut screen = screen(dir.path(), &["foo", "bar"]);
    screen.review.wait();
    screen.review.replace();
    press_key(&mut screen, KeyCode::Esc);
    write(&mut screen, "x");
    assert!(!screen.is_closed());
    assert_eq!(screen.fields[Field::Old as usize].value(), "foo");
    screen.review.wait();
    press_key(&mut screen, KeyCode::Esc);
    assert!(screen.is_closed());
}

/// However much there is to show, a key has to feel immediate.
#[test]
#[ignore = "see just torture"]
fn huge_results_stay_responsive() {
    let line = "foo ".repeat(250_000);
    let lines = "foo and more\n".repeat(80_000);
    let dir = folder(&[("a line", &line), ("lines", &lines)]);
    for i in 0..50_000 {
        fs::write(dir.path().join(format!("x{i}")), "foo").expect("write");
    }
    let mut screen = screen(dir.path(), &["-m", "foo", "bar"]);
    screen.review.wait();
    let keys = [
        ("first draw", KeyCode::F(1)),
        ("end of a line", KeyCode::End),
        ("next file", KeyCode::Down),
        ("page down", KeyCode::PageDown),
        ("small file", KeyCode::Down),
        ("question", KeyCode::Enter),
        ("answer", KeyCode::Char('n')),
    ];
    for (name, key) in keys {
        let start = Instant::now();
        press_key(&mut screen, key);
        drawn(&mut screen, 200, 60);
        let time = start.elapsed();
        println!("{name:15} {time:.1?}");
        assert!(time < Duration::from_secs(1), "{name}: {time:?}");
    }
}

/// In every field, in a file and as its name.
#[test]
#[ignore = "see just torture"]
fn naughty_strings_can_be_typed_and_shown() {
    check_naughty_texts(|naughty| {
        let dir = folder(&[("file", &format!("{naughty} foo {naughty}"))]);
        let named = dir.path().join(naughty);
        if !naughty.contains('/') && !named.exists() && naughty.len() < 256 {
            fs::write(named, "foo").expect("write");
        }
        let mut screen = screen(dir.path(), &["foo", "bar"]);
        screen.review.wait();
        for _ in 0..screen.review.items().len() {
            assert!(!shows_control_characters(&screen.review), "{naughty:?}");
            drawn(&mut screen, 80, 24);
            press_key(&mut screen, KeyCode::Down);
        }
        for field in Field::ALL {
            screen.focus = Focus::Field(field);
            screen.handle(&Event::Paste(naughty.to_owned()));
            let text = screen.fields[field as usize].value();
            let line = naughty.split('\r').next().unwrap_or_default();
            assert!(text.contains(line), "{naughty:?} in {field:?}: {text:?}");
        }
        screen.review.wait();
        drawn(&mut screen, 80, 24);
    });
}
