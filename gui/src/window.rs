//! The window: a folder, what to replace, and what that would change.

mod draw;
mod input;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use subvert::walk::is_version_control;
use subvert_review::folders::{PARENT, Picker};
use subvert_review::form::{self, Choices, Field};
use subvert_review::plan::Job;
use subvert_review::preview::printable;
use subvert_review::text::wrap;
use subvert_review::{Review, State};
use wimp::about::InfoBox;
use wimp::app::View;
use wimp::canvas::{Canvas, Rect};
use wimp::clipboard::Clipboard;
use wimp::dialog::Dialog;
use wimp::field::TextField;
use wimp::font::Font;
use wimp::furniture::Layout;
use wimp::input::Input;
use wimp::store::{self, Entry};

use crate::layout::{PAD, Places, row_height};
use crate::pane::Scroll;

type Action = wimp::app::Action<Window>;

/// What the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    /// The folders to pick from, while Folder has the focus.
    Folders,
    /// What is in the folder, as long as there is nothing to replace.
    Listing,
    /// What would change.
    Items,
}

/// The scroll bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    List,
    Down,
    Across,
}

pub struct Window {
    font: Font,
    layout: Layout,
    active: bool,
    clipboard: Rc<RefCell<dyn Clipboard>>,

    folder: PathBuf,
    fields: [TextField; 5],
    focus: Field,
    choices: Choices,

    picker: Picker,
    listing: Vec<Entry>,
    review: Review,

    list_scroll: Scroll,
    down: Scroll,
    across: Scroll,
    /// The bar being dragged, and where its slider was taken hold of.
    drag: Option<(Bar, i32)>,
    pointer: (i32, i32),

    question: Option<Dialog<bool>>,
    info: InfoBox,
}

impl Window {
    /// A window on `folder`. `wake` has [`View::woken`] called, from any thread.
    pub fn new(folder: PathBuf, clipboard: Rc<RefCell<dyn Clipboard>>, wake: fn()) -> Window {
        let mut window = Window {
            font: Font::spleen(),
            layout: Layout { w: 900, h: 600 },
            active: true,
            clipboard,
            folder: PathBuf::new(),
            fields: Default::default(),
            focus: Field::Old,
            choices: Choices::default(),
            picker: Picker::default(),
            listing: Vec::new(),
            review: Review::new(wake),
            list_scroll: Scroll::default(),
            down: Scroll::default(),
            across: Scroll::default(),
            drag: None,
            pointer: (0, 0),
            question: None,
            info: InfoBox::default(),
        };
        window.enter(&folder);
        window
    }

    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.layout.w, self.layout.h)
    }

    fn places(&self) -> Places {
        Places::new(self.layout.work_inner(), &self.font)
    }

    fn text(&self, field: Field) -> &str {
        self.fields[field as usize].text()
    }

    fn job(&self) -> Job {
        form::job(&self.folder, |field| self.text(field), self.choices)
    }

    /// Goes to `folder`, or says why not.
    fn enter(&mut self, folder: &Path) {
        let listed = form::folder(folder).and_then(|folder| Ok((listing(&folder)?, folder)));
        match listed {
            Ok((listing, folder)) => {
                self.fields[Field::Folder as usize].set(&folder.to_string_lossy());
                self.folder = folder;
                self.listing = listing;
                self.picker = Picker::default();
                self.refresh();
            }
            Err(error) => self.review.message = Some(format!("{}: {error}", folder.display())),
        }
    }

    /// Starts over with what the user chose: lists the folder, or
    /// searches it if there is something to replace.
    fn refresh(&mut self) {
        self.review.start(self.job());
        self.list_scroll = Scroll::default();
        self.scroll_back();
    }

    fn list(&self) -> List {
        match self.review.state() {
            _ if self.focus == Field::Folder => List::Folders,
            State::Idle => List::Listing,
            _ => List::Items,
        }
    }

    /// The number of rows in the list.
    fn rows(&self) -> usize {
        match self.list() {
            List::Folders => self.picker.names().len(),
            List::Listing => self.listing.len(),
            List::Items => self.review.items().len(),
        }
    }

    /// The row selected in the list.
    fn selected(&self) -> Option<usize> {
        match self.list() {
            List::Folders => self.picker.selected(),
            _ => self.review.selected(),
        }
    }

    /// The path of the row selected.
    fn selected_path(&self) -> Option<PathBuf> {
        match self.review.state() {
            State::Idle => {
                let entry = self.listing.get(self.review.selected()?)?;
                Some(self.folder.join(&entry.name))
            }
            _ => Some(self.review.selected_item()?.path.clone()),
        }
    }

    /// The full path of the row selected, in the lines it takes above the
    /// preview; none without a selection.
    fn heading(&self) -> Vec<String> {
        let pane = self.places().preview;
        let width = usize::try_from((pane.w - 2 * PAD) / self.font.width).unwrap_or_default();
        self.selected_path().map_or_else(Vec::new, |path| {
            wrap(&printable(&path.to_string_lossy()), width)
        })
    }

    /// The preview pane, divided into the heading and the rows below it.
    fn preview_panes(&self) -> (Rect, Rect) {
        let pane = self.places().preview;
        let lines = i32::try_from(self.heading().len()).unwrap_or(i32::MAX);
        let h = match lines {
            0 => 0,
            n => n.saturating_mul(self.font.height).saturating_add(PAD),
        };
        let h = h.min(pane.h - row_height(&self.font)).max(0);
        let heading = Rect { h, ..pane };
        let rows = Rect::new(pane.x, pane.y + h, pane.w, pane.h - h);
        (heading, rows)
    }

    /// Selects a row and shows what happens to it.
    fn select(&mut self, row: Option<usize>) {
        self.review.select(row);
        self.scroll_back();
    }

    /// Scrolls the preview to its start.
    fn scroll_back(&mut self) {
        self.down = Scroll::default();
        self.across = Scroll::default();
    }

    /// Asks whether to go ahead, if there is anything to do.
    fn ask(&mut self) {
        match self.review.question() {
            Ok(text) => self.question = Some(question(&text)),
            Err(reason) => self.review.message = Some(reason.into()),
        }
    }

    /// Takes in the news, and the folder's new names after a replacement.
    fn hear(&mut self) -> bool {
        let any = self.review.hear();
        if any
            && let State::Done(_) = self.review.state()
            && let Ok(listing) = listing(&self.folder)
        {
            self.listing = listing;
        }
        any
    }
}

impl View for Window {
    fn handle(&mut self, input: Input) -> Action {
        self.take(input)
    }

    fn draw(&self, canvas: &mut Canvas) {
        self.paint(canvas);
    }

    fn title(&self) -> String {
        format!("subvert: {}", self.folder.display())
    }

    fn report(&mut self, message: String) {
        self.review.message = Some(message);
    }

    fn woken(&mut self) -> Action {
        match self.hear() {
            true => Action::Redraw,
            false => Action::None,
        }
    }
}

/// What is in `folder`: the way up, folders, then files. Version control
/// folders are left out, as nothing gets replaced in them.
fn listing(folder: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries = store::list(folder)?;
    entries.retain(|entry| !is_version_control(entry.name.as_ref()));
    entries.sort_by_key(|entry| (!entry.dir, entry.name.to_lowercase()));
    if folder.parent().is_some() {
        let up = Entry {
            name: PARENT.into(),
            dir: true,
        };
        entries.insert(0, up);
    }
    Ok(entries)
}

fn question(text: &str) -> Dialog<bool> {
    Dialog::new("Replace", text)
        .button("Replace", true)
        .button("Cancel", false)
        .cancel()
        .default()
}
