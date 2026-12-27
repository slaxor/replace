//! What the window makes of keys and the mouse.

use std::path::{PathBuf, is_separator};

use subvert_review::State;
use subvert_review::folders::{PARENT, is_typing, ready_for_name};
use subvert_review::form::{Field, MATCHINGS};
use wimp::canvas::Rect;
use wimp::dialog::DialogEvent;
use wimp::furniture::{Extent, Layout, Part, slider};
use wimp::input::{Button, Input};
use wimp::keymap::{Key, Stroke};

use super::{Action, Bar, List, Window};
use crate::layout::{row_height, rows_in};
use crate::pane::Scroll;

/// Rows or characters per click on an arrow or notch of the wheel.
const STEP: i32 = 3;

impl Window {
    pub(super) fn take(&mut self, input: Input) -> Action {
        let list = self.list();
        let action = self.act_on(input);
        if self.focus == Field::Folder {
            let typed = self.fields[Field::Folder as usize].text();
            if self.picker.look(&self.folder, typed) {
                self.list_scroll = Scroll::default();
            }
        }
        if self.list() != list {
            self.list_scroll = Scroll::default();
        }
        action
    }

    fn act_on(&mut self, input: Input) -> Action {
        let bounds = self.bounds();
        if let Some(action) = self.info.handle(input, bounds, &self.font) {
            return action;
        }
        if self.question.is_some() && !matches!(input, Input::Resize { .. } | Input::Focus(_)) {
            return self.answer(input);
        }
        match input {
            Input::Resize { w, h } => self.layout = Layout { w, h },
            Input::Focus(active) => self.active = active,
            Input::CloseRequest => return self.close(),
            Input::Char(c) if self.is_after_folder() => self.type_in_folder(c),
            Input::Char(c) => self.edit(|field| field.insert(c)),
            Input::Key(stroke) => self.key(stroke),
            Input::Press { x, y, button } if button != Button::Menu => return self.press(x, y),
            Input::Motion { x, y } => return self.motion(x, y),
            Input::Release { .. } => self.drag = None,
            Input::Wheel(lines) => self.wheel(lines * STEP),
            _ => return Action::None,
        }
        Action::Redraw
    }

    fn answer(&mut self, input: Input) -> Action {
        let bounds = self.bounds();
        let Some(question) = &mut self.question else {
            return Action::None;
        };
        match question.handle(input, bounds, &self.font) {
            DialogEvent::None => return Action::None,
            DialogEvent::Redraw => {}
            DialogEvent::Chosen(yes) => {
                self.question = None;
                if yes {
                    self.review.replace();
                    self.scroll_back();
                }
            }
        }
        Action::Redraw
    }

    /// Closes the window, but not in the middle of a replacement.
    fn close(&mut self) -> Action {
        if *self.review.state() != State::Replacing {
            return Action::Close;
        }
        self.review.message = Some("Still replacing, one moment".into());
        Action::Redraw
    }

    /// Changes the choices with `change` and starts over, unless a
    /// replacement is under way.
    fn choose(&mut self, change: impl FnOnce(&mut Window)) {
        if *self.review.state() == State::Replacing {
            self.review.message = Some("Still replacing, one moment".into());
            return;
        }
        self.review.message = None;
        let before = self.job();
        change(self);
        if self.job() != before {
            self.refresh();
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut wimp::field::TextField)) {
        let focus = self.focus as usize;
        self.choose(|window| change(&mut window.fields[focus]));
    }

    fn key(&mut self, stroke: Stroke) {
        match (stroke.key, stroke.ctrl) {
            (Key::Tab, _) if stroke.shift => self.leave(self.focus.previous()),
            (Key::Tab, _) => self.leave(self.focus.next()),
            (Key::Backspace, false) if self.is_after_folder() => self.go_up(),
            (Key::Return, _) => self.accept(),
            (Key::Up, _) => self.step(-1),
            (Key::Down, _) => self.step(1),
            (Key::PageUp, _) => self.page(Bar::Down, -1),
            (Key::PageDown, _) => self.page(Bar::Down, 1),
            (Key::F(1), _) => self.info.open(&wimp::about!("subvert-gui")),
            (Key::Char('r'), true) if *self.review.state() != State::Replacing => {
                self.enter_again()
            }
            (Key::Char('v'), true) => self.paste(),
            _ => self.edit(|field| {
                field.key(stroke);
            }),
        }
    }

    fn is_typing_folder(&self) -> bool {
        is_typing(&self.folder, self.text(Field::Folder))
    }

    /// Whether the caret is right after the current folder.
    fn is_after_folder(&self) -> bool {
        let field = &self.fields[Field::Folder as usize];
        let at_end = field.caret() == field.text().len();
        self.focus == Field::Folder && !self.is_typing_folder() && at_end
    }

    /// Starts to type the path of a folder in the current one.
    fn type_in_folder(&mut self, c: char) {
        let mut text = ready_for_name(&self.folder);
        if !is_separator(c) {
            text.push(c);
        }
        self.edit(|field| field.set(&text));
    }

    fn go_up(&mut self) {
        let parent = self.folder.parent().map(PathBuf::from);
        parent.into_iter().for_each(|parent| self.go(parent));
    }

    /// Whether the user chose another folder, by typing or in the list.
    fn has_picked(&self) -> bool {
        let is_picking = self.focus == Field::Folder;
        is_picking && (self.is_typing_folder() || self.picker.selected().is_some())
    }

    /// Goes to the folder picked, or else the one typed.
    fn go_to_picked(&mut self) {
        let typed = || PathBuf::from(self.text(Field::Folder));
        self.go(self.picker.picked().unwrap_or_else(typed));
    }

    /// Moves on to `field`, unless a folder is typed that does not exist.
    fn leave(&mut self, field: Field) {
        self.review.message = None;
        if self.has_picked() {
            self.go_to_picked();
        }
        if !self.is_typing_folder() {
            self.focus = field;
        }
    }

    /// Return: goes to the folder picked or selected, or asks to replace.
    fn accept(&mut self) {
        self.review.message = None;
        if self.has_picked() {
            self.go_to_picked();
        } else if let (List::Listing, Some(row)) = (self.list(), self.selected()) {
            self.open(row);
        } else {
            self.ask();
        }
    }

    fn go(&mut self, folder: PathBuf) {
        if *self.review.state() != State::Replacing {
            self.enter(&folder);
        }
    }

    fn enter_again(&mut self) {
        self.review.message = None;
        self.enter(&self.folder.clone());
    }

    /// Pastes the first line of the clipboard.
    fn paste(&mut self) {
        let text = self.clipboard.borrow_mut().get().unwrap_or_default();
        self.edit(|field| {
            let line = text.lines().next().unwrap_or_default();
            line.chars().for_each(|c| field.insert(c));
        });
    }

    fn step(&mut self, by: isize) {
        let Some(last) = self.rows().checked_sub(1) else {
            return;
        };
        let row = match self.selected() {
            Some(row) => row.saturating_add_signed(by).min(last),
            None => 0,
        };
        match self.list() {
            List::Folders => self.picker.select(row),
            _ => self.select(Some(row)),
        }
        let visible = rows_in(self.places().list, &self.font);
        self.list_scroll
            .show(i32::try_from(row).unwrap_or(i32::MAX), visible);
    }

    fn press(&mut self, x: i32, y: i32) -> Action {
        match self.layout.hit(x, y) {
            Some(Part::Back) => return Action::Back,
            Some(Part::Close) => return self.close(),
            Some(Part::Toggle) => return Action::ToggleSize,
            Some(Part::Title) => return Action::Move,
            Some(Part::Resize) => return Action::ResizeDrag,
            Some(Part::Up) => self.scroll(Bar::Down, -STEP),
            Some(Part::Down) => self.scroll(Bar::Down, STEP),
            Some(Part::Left) => self.scroll(Bar::Across, -STEP),
            Some(Part::Right) => self.scroll(Bar::Across, STEP),
            Some(Part::VWell) => self.press_bar(Bar::Down, y),
            Some(Part::HWell) => self.press_bar(Bar::Across, x),
            Some(Part::Work) => self.press_work(x, y),
            None => return Action::None,
        }
        Action::Redraw
    }

    fn press_work(&mut self, x: i32, y: i32) {
        let places = self.places();
        let hit = |r: &Rect| r.contains(x, y);
        if let Some(field) = Field::ALL
            .into_iter()
            .find(|f| hit(&places.fields[*f as usize]))
        {
            if field != self.focus {
                self.leave(field);
            }
            self.fields[field as usize].click(x, places.fields[field as usize], &self.font);
        } else if let Some(i) = places.matchings.iter().position(hit) {
            self.choose(|window| window.choices.matching = MATCHINGS[i].0);
        } else if hit(&places.whole_words) {
            self.choose(|window| window.choices.whole_words = !window.choices.whole_words);
        } else if hit(&places.regex) {
            self.choose(|window| window.choices.regex = !window.choices.regex);
        } else if hit(&places.rename) {
            self.choose(|window| window.choices.rename = !window.choices.rename);
        } else if hit(&places.gitignore) {
            self.choose(|window| window.choices.gitignore = !window.choices.gitignore);
        } else if hit(&places.replace) {
            self.ask();
        } else if hit(&places.list_bar) {
            self.press_bar(Bar::List, y);
        } else if hit(&places.list) {
            let row = (y - places.list.y) / row_height(&self.font) + self.list_scroll.offset;
            self.press_row(usize::try_from(row).unwrap_or_default());
        }
    }

    fn press_row(&mut self, row: usize) {
        if row >= self.rows() {
            return;
        }
        self.review.message = None;
        match self.list() {
            List::Folders => {
                self.picker.select(row);
                self.go_to_picked();
            }
            List::Listing => self.open(row),
            List::Items => self.select(Some(row)),
        }
    }

    /// Goes to the folder in `row` of the listing; a file only gets selected.
    fn open(&mut self, row: usize) {
        let Some(entry) = self.listing.get(row).cloned() else {
            return;
        };
        if !entry.dir {
            self.select(Some(row));
            self.review.message =
                Some("Say what to replace, under Old, to see what changes".into());
        } else if entry.name == PARENT {
            let parent = self.folder.parent().map(PathBuf::from);
            parent.into_iter().for_each(|parent| self.enter(&parent));
        } else {
            self.enter(&self.folder.join(&entry.name));
        }
    }

    /// The well of `bar`, whether it is vertical, and what it scrolls.
    pub(super) fn bar(&self, bar: Bar) -> (Rect, bool, Extent) {
        let places = self.places();
        match bar {
            Bar::List => {
                let visible = rows_in(places.list, &self.font);
                let extent = self.list_scroll.extent(self.rows(), visible);
                (places.list_bar, true, extent)
            }
            Bar::Down => {
                let visible = rows_in(self.preview_panes().1, &self.font);
                let extent = self.down.extent(self.review.preview().len(), visible);
                (self.layout.rect(Part::VWell), true, extent)
            }
            Bar::Across => {
                let widest = self.review.preview().iter().map(|row| row.width()).max();
                let visible = (places.preview.w / self.font.width).max(1);
                let extent = self.across.extent(widest.unwrap_or_default(), visible);
                (self.layout.rect(Part::HWell), false, extent)
            }
        }
    }

    fn scroll_of(&mut self, bar: Bar) -> &mut Scroll {
        match bar {
            Bar::List => &mut self.list_scroll,
            Bar::Down => &mut self.down,
            Bar::Across => &mut self.across,
        }
    }

    fn scroll(&mut self, bar: Bar, by: i32) {
        let (_, _, extent) = self.bar(bar);
        self.scroll_of(bar).by(by, extent);
    }

    fn page(&mut self, bar: Bar, pages: i32) {
        let (_, _, extent) = self.bar(bar);
        self.scroll(bar, pages * (extent.visible - 1).max(1));
    }

    /// Takes hold of the slider at `at`, or scrolls a page towards it.
    fn press_bar(&mut self, bar: Bar, at: i32) {
        let (well, vertical, extent) = self.bar(bar);
        let slider = slider(well, extent, vertical);
        let (start, end) = match vertical {
            true => (slider.y, slider.bottom()),
            false => (slider.x, slider.right()),
        };
        if at < start {
            self.page(bar, -1);
        } else if at >= end {
            self.page(bar, 1);
        } else {
            self.drag = Some((bar, at - start));
        }
    }

    fn motion(&mut self, x: i32, y: i32) -> Action {
        self.pointer = (x, y);
        let Some((bar, held)) = self.drag else {
            return Action::None;
        };
        let (well, vertical, extent) = self.bar(bar);
        let edge = if vertical { y } else { x } - held;
        self.scroll_of(bar).drag(well, extent, vertical, edge);
        Action::Redraw
    }

    fn wheel(&mut self, by: i32) {
        let (x, _) = self.pointer;
        let over_list = x < self.places().preview.x;
        self.scroll(if over_list { Bar::List } else { Bar::Down }, by);
    }
}
