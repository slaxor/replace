//! The window from picking a folder to replacing, without a display.

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use subvert_review::State;
use subvert_review::form::{self, Field};
use subvert_review::preview::Row;
use subvert_review::testing::{check_naughty_texts, folder, shows_control_characters};
use tempfile::TempDir;
use wimp::app::View;
use wimp::canvas::{Canvas, Rect};
use wimp::clipboard::Memory;
use wimp::input::{Button, Input};
use wimp::keymap::{Key, Stroke};

use super::{Action, List, Window};
use crate::layout::row_height;

fn window(dir: &TempDir) -> Window {
    let clipboard = Rc::new(RefCell::new(Memory(Some("foo\nnot this".into()))));
    let mut window = Window::new(dir.path().to_path_buf(), clipboard, || {});
    window.handle(Input::Resize { w: 900, h: 600 });
    window
}

fn click(window: &mut Window, r: Rect) -> Action {
    window.handle(Input::Press {
        x: r.x + 2,
        y: r.y + 2,
        button: Button::Select,
    })
}

fn click_row(window: &mut Window, row: i32) -> Action {
    let list = window.places().list;
    let y = list.y + row * row_height(&window.font);
    click(window, Rect::new(list.x, y, 1, 1))
}

fn press_key(window: &mut Window, key: Key) {
    window.handle(Input::Key(Stroke::plain(key)));
}

fn fill_in(window: &mut Window, field: Field, text: &str) {
    let r = window.places().fields[field as usize];
    click(window, r);
    text.chars().for_each(|c| {
        window.handle(Input::Char(c));
    });
}

fn names(window: &Window) -> Vec<&str> {
    window.listing.iter().map(|e| e.name.as_str()).collect()
}

fn preview(window: &Window) -> Vec<String> {
    let text = |row: &Row| row.pieces.iter().map(|(t, _)| t.as_str()).collect();
    window.review.preview().iter().map(text).collect()
}

#[test]
fn any_file_can_be_left_out() {
    let names = ["a,b", "a", "b", "c{d,e", "c", "x.js", "x.ts", " y ", "z\\"];
    let cases: [(&str, &[&str]); 9] = [
        ("a, b", &["a", "b"]),
        (r"a\,b", &["a,b"]),
        (r"a\,b, a", &["a,b", "a"]),
        ("a?b", &["a,b"]),
        (r"{a\,b,c}", &["a,b", "c"]),
        (r"c\{d\,e, b", &["c{d,e", "b"]),
        ("*.{js,ts}, c", &["x.js", "x.ts", "c"]),
        (r"\ y\ , b", &[" y ", "b"]),
        (r"z\\, b", &["z\\", "b"]),
    ];
    let dir = folder(&names.map(|name| (name, "foo")));
    for (text, left_out) in cases {
        let mut window = window(&dir);
        fill_in(&mut window, Field::Old, "foo");
        fill_in(&mut window, Field::Exclude, text);
        window.review.wait();
        assert_eq!(window.review.message, None, "{text:?}");
        let listed = |name: &&str| window.review.items().iter().any(|i| i.path.ends_with(name));
        let mut gone: Vec<&str> = names.into_iter().filter(|name| !listed(name)).collect();
        let mut want = left_out.to_vec();
        gone.sort_unstable();
        want.sort_unstable();
        assert_eq!(gone, want, "{text:?}");
    }
}

#[test]
fn clicking_through_folders() {
    let dir = folder(&[
        ("sub/inner.txt", ""),
        ("b.txt", ""),
        (".hidden", ""),
        (".git/config", ""),
    ]);
    let mut window = window(&dir);
    assert_eq!(names(&window), ["^", "sub", ".hidden", "b.txt"]);
    click_row(&mut window, 1);
    assert_eq!(names(&window), ["^", "inner.txt"]);
    assert!(window.text(Field::Folder).ends_with("/sub"));
    click_row(&mut window, 0);
    assert_eq!(names(&window), ["^", "sub", ".hidden", "b.txt"]);
}

#[test]
fn typing_a_folder() {
    let dir = folder(&[("sub/inner.txt", "")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Folder, "");
    press_key(&mut window, Key::End);
    "/nowhere".chars().for_each(|c| {
        window.handle(Input::Char(c));
    });
    press_key(&mut window, Key::Return);
    assert!(window.review.message.is_some(), "no such folder");
    "/nowhere"
        .chars()
        .for_each(|_| press_key(&mut window, Key::Backspace));
    "/sub".chars().for_each(|c| {
        window.handle(Input::Char(c));
    });
    press_key(&mut window, Key::Return);
    assert_eq!(names(&window), ["^", "inner.txt"]);
}

#[test]
fn picking_a_folder_in_the_list() {
    let dir = folder(&[("sub/deep/a.txt", "foo"), ("other/x", ""), ("b.txt", "foo")]);
    let mut window = window(&dir);
    let listed = |window: &Window| match window.list() {
        List::Folders => window.picker.names().to_vec(),
        _ => names(window).into_iter().map(str::to_owned).collect(),
    };
    assert_eq!(listed(&window), ["^", "other", "sub", "b.txt"]);
    fill_in(&mut window, Field::Old, "foo");
    window.review.wait();
    assert_eq!(window.list(), List::Items);

    let places = window.places();
    click(&mut window, places.fields[Field::Folder as usize]);
    assert_eq!(listed(&window), ["^", "other", "sub"]);
    click_row(&mut window, 2);
    assert_eq!(listed(&window), ["^", "deep"]);
    press_key(&mut window, Key::End);
    press_key(&mut window, Key::Backspace);
    assert_eq!(listed(&window), ["^", "other", "sub"]);
    window.handle(Input::Char('d'));
    window.handle(Input::Char('p'));
    assert_eq!(listed(&window), ["sub/deep"]);
    click(&mut window, places.fields[Field::New as usize]);
    window.review.wait();
    assert_eq!(
        window.folder,
        form::folder(dir.path()).expect("it").join("sub/deep")
    );
    assert_eq!(
        (window.list(), window.review.items().len()),
        (List::Items, 1)
    );
}

#[test]
fn a_folder_that_does_not_exist_keeps_the_focus() {
    let dir = folder(&[("sub/x", "")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Folder, "zzz");
    for key in [Key::Tab, Key::Return] {
        press_key(&mut window, key);
        assert_eq!(window.focus, Field::Folder, "{key:?}");
        assert!(window.review.message.is_some(), "{key:?}");
    }
}

#[test]
fn from_a_name_to_replaced_files() {
    let dir = folder(&[
        ("foo_bar/a.txt", "FooBar\nFoo Bar\n"),
        ("b.txt", "foo-bar"),
        ("c.lock", "foo_bar"),
    ]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "FooBar");
    fill_in(&mut window, Field::New, "BarFoo");
    fill_in(&mut window, Field::Exclude, "*.lock, nothing/");
    fill_in(&mut window, Field::Except, "Foo Bar");
    let places = window.places();
    click(&mut window, places.matchings[1]);
    click(&mut window, places.rename);
    window.review.wait();

    assert_eq!(
        window.review.status(),
        "2 replacements in 2 files, 1 new name, 4 looked at"
    );
    click_row(&mut window, 2);
    assert_eq!(preview(&window), ["    1 - FooBar", "    1 + BarFoo"]);
    assert!(dir.path().join("foo_bar/a.txt").exists(), "only a preview");

    click(&mut window, places.replace);
    assert!(window.question.is_some());
    window.handle(Input::Char('r'));
    window.review.wait();

    assert_eq!(
        window.review.status(),
        "Done: 2 replacements in 2 files, 1 new name"
    );
    let cases = [
        ("bar_foo/a.txt", "BarFoo\nFoo Bar\n"),
        ("b.txt", "bar-foo"),
        ("c.lock", "foo_bar"),
    ];
    for (name, want) in cases {
        let got = fs::read_to_string(dir.path().join(name)).expect("the file");
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn whole_words_is_a_tick() {
    let dir = folder(&[("a.txt", "foo foos")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    let whole_words = window.places().whole_words;
    for want in ["2 replacements", "1 replacement", "2 replacements"] {
        window.review.wait();
        let status = window.review.status();
        assert!(status.starts_with(&format!("{want} in")), "{status}");
        click(&mut window, whole_words);
    }
}

#[test]
fn nothing_happens_without_a_yes() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    window.review.wait();
    for no in [Key::Escape, Key::Return] {
        press_key(&mut window, Key::Return);
        assert!(window.question.is_some(), "{no:?}");
        press_key(&mut window, no);
        assert!(window.question.is_none(), "{no:?}");
        assert_eq!(*window.review.state(), State::Ready, "{no:?}");
    }
    let got = fs::read_to_string(dir.path().join("a.txt")).expect("the file");
    assert_eq!(got, "foo");
}

#[test]
fn pasting_takes_one_line() {
    let dir = folder(&[]);
    let mut window = window(&dir);
    window.handle(Input::Key(Stroke {
        key: Key::Char('v'),
        ctrl: true,
        shift: false,
    }));
    assert_eq!(window.text(Field::Old), "foo");
}

#[test]
fn a_replacement_is_not_interrupted() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    window.review.wait();
    window.review.replace();
    assert_eq!(window.handle(Input::CloseRequest), Action::Redraw);
    window.handle(Input::Char('x'));
    assert_eq!(window.text(Field::Old), "foo");
    window.review.wait();
    assert_eq!(window.handle(Input::CloseRequest), Action::Close);
}

#[test]
fn draws_at_any_size() {
    let dir = folder(&[("a.txt", "foo"), ("foo", "")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    window.review.wait();
    for (w, h) in [(120, 120), (400, 200), (900, 600)] {
        window.handle(Input::Resize { w, h });
        let mut pixels = vec![0; (w * h) as usize];
        window.draw(&mut Canvas::new(&mut pixels, w as u32, h as u32));
    }
}

#[test]
fn the_full_path_shows_above_the_preview() {
    let deep = "one/two/three/four/five/six/seven/eight/nine/ten/eleven/twelve/thirteen/a.txt";
    let dir = folder(&[(deep, "foo"), ("b.txt", "")]);
    let mut window = window(&dir);
    assert!(window.heading().is_empty(), "nothing selected");

    click_row(&mut window, 2);
    assert_eq!(
        window.heading().concat(),
        dir.path().join("b.txt").display().to_string()
    );

    fill_in(&mut window, Field::Old, "foo");
    window.review.wait();
    let heading = window.heading();
    assert_eq!(
        heading.concat(),
        dir.path().join(deep).display().to_string()
    );
    assert!(heading.len() > 1);
    let (above, rows) = window.preview_panes();
    assert_eq!(above.bottom(), rows.y);
    assert!(rows.h > row_height(&window.font));
}

/// In every field, in a file and as its name.
#[test]
#[ignore = "see just torture"]
fn naughty_strings_can_be_typed_and_shown() {
    check_naughty_texts(|naughty| {
        let mut pixels = vec![0; 900 * 600];
        let dir = folder(&[("file", &format!("{naughty} foo {naughty}"))]);
        let named = dir.path().join(naughty);
        if !naughty.contains('/') && !named.exists() && naughty.len() < 256 {
            fs::write(named, "foo").expect("write");
        }
        let mut window = window(&dir);
        window.draw(&mut Canvas::new(&mut pixels, 900, 600));
        fill_in(&mut window, Field::Old, "foo");
        window.review.wait();
        for _ in 0..window.review.items().len() {
            assert!(!shows_control_characters(&window.review), "{naughty:?}");
            window.draw(&mut Canvas::new(&mut pixels, 900, 600));
            press_key(&mut window, Key::Down);
        }
        for field in Field::ALL {
            fill_in(&mut window, field, naughty);
            window.draw(&mut Canvas::new(&mut pixels, 900, 600));
        }
        window.review.wait();
        window.draw(&mut Canvas::new(&mut pixels, 900, 600));
    });
}
