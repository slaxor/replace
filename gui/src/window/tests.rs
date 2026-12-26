//! The window from picking a folder to replacing, without a display.

use std::cell::RefCell;
use std::fs;
use std::rc::Rc;

use tempfile::TempDir;
use wimp::app::View;
use wimp::canvas::{Canvas, Rect};
use wimp::clipboard::Memory;
use wimp::input::{Button, Input};
use wimp::keymap::{Key, Stroke};

use super::{Action, State, Window};
use crate::layout::{Field, row_height};
use crate::plan::tests::folder;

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

/// Hears everything the thread at work has to tell.
fn wait(window: &mut Window) {
    let news = window.work.as_ref().expect("a thread").all_news();
    news.into_iter().for_each(|news| window.hear(news));
}

fn names(window: &Window) -> Vec<&str> {
    window.listing.iter().map(|e| e.name.as_str()).collect()
}

fn preview(window: &Window) -> Vec<String> {
    let text = |row: &crate::preview::Row| row.pieces.iter().map(|(t, _)| t.as_str()).collect();
    window.preview.iter().map(text).collect()
}

#[test]
fn commas_separate_texts() {
    let cases: [(&str, &[&str]); 10] = [
        ("", &[]),
        ("Foo Bar", &["Foo Bar"]),
        ("Foo Bar, foobar,, ", &["Foo Bar", "foobar"]),
        (r"f(a\, b), c", &["f(a, b)", "c"]),
        ("fn foo() {, bar", &["fn foo() {", "bar"]),
        (r"C:\foo, \n", &[r"C:\foo", r"\n"]),
        (r"C:\foo\\, bar", &["C:\\foo\\", "bar"]),
        (r"\\\, a", &[r"\, a"]),
        (r"\\\\host", &[r"\\host"]),
        ("a\\", &["a\\"]),
    ];
    for (text, want) in cases {
        assert_eq!(super::texts(text), want, "{text:?}");
    }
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
        wait(&mut window);
        assert_eq!(window.message, None, "{text:?}");
        let listed = |name: &&str| window.items.iter().any(|i| i.path.ends_with(name));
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
    assert!(window.message.is_some(), "no such folder");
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
    wait(&mut window);

    assert_eq!(
        window.status(),
        "2 replacements in 2 files, 1 new name, 4 looked at"
    );
    click_row(&mut window, 2);
    assert_eq!(preview(&window), ["    1 - FooBar", "    1 + BarFoo"]);
    assert!(dir.path().join("foo_bar/a.txt").exists(), "only a preview");

    click(&mut window, places.replace);
    assert!(window.question.is_some());
    window.handle(Input::Char('r'));
    wait(&mut window);

    assert_eq!(
        window.status(),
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
fn nothing_happens_without_a_yes() {
    let dir = folder(&[("a.txt", "foo")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    wait(&mut window);
    for no in [Key::Escape, Key::Return] {
        press_key(&mut window, Key::Return);
        assert!(window.question.is_some(), "{no:?}");
        press_key(&mut window, no);
        assert!(window.question.is_none(), "{no:?}");
        assert_eq!(window.state, State::Ready, "{no:?}");
    }
    let got = fs::read_to_string(dir.path().join("a.txt")).expect("the file");
    assert_eq!(got, "foo");
}

#[test]
fn the_selection_survives_a_new_search() {
    let dir = folder(&[("a.txt", "foo"), ("b.txt", "foo")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    wait(&mut window);
    assert_eq!(window.selected, Some(0));
    click_row(&mut window, 1);
    fill_in(&mut window, Field::New, "x");
    wait(&mut window);
    assert_eq!(window.selected, Some(1));
    assert_eq!(preview(&window), ["    1 - foo", "    1 + x"]);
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
    wait(&mut window);
    window.replace();
    assert_eq!(window.handle(Input::CloseRequest), Action::Redraw);
    window.handle(Input::Char('x'));
    assert_eq!(window.text(Field::Old), "foo");
    wait(&mut window);
    assert_eq!(window.handle(Input::CloseRequest), Action::Close);
}

#[test]
fn draws_at_any_size() {
    let dir = folder(&[("a.txt", "foo"), ("foo", "")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    wait(&mut window);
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
    wait(&mut window);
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

#[test]
fn a_new_name_costs_the_path_no_room() {
    let dir = folder(&[("foo.txt", "")]);
    let mut window = window(&dir);
    fill_in(&mut window, Field::Old, "foo");
    fill_in(&mut window, Field::New, "bar");
    let places = window.places();
    click(&mut window, places.rename);
    wait(&mut window);
    let item = &window.items[0];
    let needed = window.font.str_width(" → bar.txt");
    for (room, want) in [(needed, " → bar.txt"), (needed - 1, " →"), (-5, " →")] {
        assert_eq!(window.new_name(item, room), want, "{room}");
    }
}
