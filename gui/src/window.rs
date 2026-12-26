//! The window: a folder, what to replace, and what that would change.

mod draw;
mod input;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use replace::Matching;
use replace::walk::is_version_control;
use wimp::about::InfoBox;
use wimp::app::View;
use wimp::canvas::{Canvas, Rect};
use wimp::clipboard::Clipboard;
use wimp::dialog::Dialog;
use wimp::field::TextField;
use wimp::font::Font;
use wimp::furniture::Layout;
use wimp::input::Input;
use wimp::palette::RED;
use wimp::store::{self, Entry};

use crate::layout::{Field, PAD, Places, row_height};
use crate::pane::Scroll;
use crate::plan::{Item, Job, Outcome};
use crate::preview::{self, Row};
use crate::text::wrap;
use crate::work::{News, Work};

type Action = wimp::app::Action<Window>;

/// The entry that leads to the parent folder.
const PARENT: &str = "^";

/// Where the user is on the way from a folder to replaced text.
#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    /// Nothing to replace yet: the list shows the folder.
    Browsing,
    /// The list fills with what would change.
    Searching,
    /// The list shows everything that would change.
    Ready,
    Replacing,
    Done(Outcome),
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
    wake: fn(),

    folder: PathBuf,
    fields: [TextField; 5],
    focus: Field,
    matching: Matching,
    rename: bool,
    gitignore: bool,

    state: State,
    work: Option<Work>,
    listing: Vec<Entry>,
    items: Vec<Item>,
    looked_at: usize,
    selected: Option<usize>,
    /// The file selected before the search started anew.
    wanted: Option<PathBuf>,
    preview: Vec<Row>,

    list: Scroll,
    down: Scroll,
    across: Scroll,
    /// The bar being dragged, and where its slider was taken hold of.
    drag: Option<(Bar, i32)>,
    pointer: (i32, i32),

    message: Option<String>,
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
            wake,
            folder: PathBuf::new(),
            fields: Default::default(),
            focus: Field::Old,
            matching: Matching::Exact,
            rename: false,
            gitignore: false,
            state: State::Browsing,
            work: None,
            listing: Vec::new(),
            items: Vec::new(),
            looked_at: 0,
            selected: None,
            wanted: None,
            preview: Vec::new(),
            list: Scroll::default(),
            down: Scroll::default(),
            across: Scroll::default(),
            drag: None,
            pointer: (0, 0),
            message: None,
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
        Job {
            folder: self.folder.clone(),
            old: self.text(Field::Old).to_owned(),
            new: self.text(Field::New).to_owned(),
            matching: self.matching,
            rename: self.rename,
            gitignore: self.gitignore,
            exclude: patterns(self.text(Field::Exclude)),
            except: texts(self.text(Field::Except)),
        }
    }

    /// Goes to `folder`, or says why not.
    fn enter(&mut self, folder: &Path) {
        let listed = folder
            .canonicalize()
            .and_then(|folder| Ok((listing(&folder)?, folder)));
        match listed {
            Ok((listing, folder)) => {
                self.fields[Field::Folder as usize].set(&folder.to_string_lossy());
                self.folder = folder;
                self.listing = listing;
                self.wanted = None;
                self.refresh();
            }
            Err(error) => self.message = Some(format!("{}: {error}", folder.display())),
        }
    }

    /// Starts over with what the user chose: lists the folder, or
    /// searches it if there is something to replace.
    fn refresh(&mut self) {
        if let Some(item) = self.selected_item() {
            self.wanted = Some(item.path.clone());
        }
        self.items.clear();
        self.looked_at = 0;
        self.list = Scroll::default();
        self.select(None);
        if self.text(Field::Old).is_empty() {
            self.state = State::Browsing;
            self.work = None;
        } else {
            self.state = State::Searching;
            self.work = Some(Work::search(self.job(), self.wake));
        }
    }

    /// The number of rows in the list.
    fn rows(&self) -> usize {
        match self.state {
            State::Browsing => self.listing.len(),
            _ => self.items.len(),
        }
    }

    fn selected_item(&self) -> Option<&Item> {
        self.items.get(self.selected?)
    }

    /// The path of the row selected.
    fn selected_path(&self) -> Option<PathBuf> {
        let row = self.selected?;
        match self.state {
            State::Browsing => Some(self.folder.join(&self.listing.get(row)?.name)),
            _ => Some(self.items.get(row)?.path.clone()),
        }
    }

    /// The full path of the row selected, in the lines it takes above the
    /// preview; none without a selection.
    fn heading(&self) -> Vec<String> {
        let pane = self.places().preview;
        let width = usize::try_from((pane.w - 2 * PAD) / self.font.width).unwrap_or_default();
        self.selected_path().map_or_else(Vec::new, |path| {
            wrap(&preview::printable(&path.to_string_lossy()), width)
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
        self.selected = row;
        self.down = Scroll::default();
        self.across = Scroll::default();
        self.preview = match (self.selected_item(), self.job().replacer()) {
            (Some(item), Ok(replacer)) => preview::rows(&replacer, item),
            _ => Vec::new(),
        };
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Found { items, looked_at } => {
                self.items.extend(items);
                self.looked_at = looked_at;
                self.select_wanted();
            }
            News::Searched => {
                self.state = State::Ready;
                if self.selected.is_none() && !self.items.is_empty() {
                    self.select(Some(0));
                }
            }
            News::Replaced(outcome) => self.finish(outcome),
            News::Failed(reason) => {
                self.state = State::Ready;
                self.message = Some(reason);
            }
        }
    }

    fn select_wanted(&mut self) {
        if self.selected.is_some() || self.wanted.is_none() {
            return;
        }
        let wanted = self.wanted.as_deref();
        let row = self
            .items
            .iter()
            .position(|item| Some(item.path.as_path()) == wanted);
        if row.is_some() {
            self.select(row);
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        self.items.clear();
        self.wanted = None;
        self.select(None);
        self.preview = outcome
            .problems
            .iter()
            .map(|problem| Row::plain(problem, RED))
            .collect();
        self.state = State::Done(outcome);
        if let Ok(listing) = listing(&self.folder) {
            self.listing = listing;
        }
    }

    /// How many items will be left alone.
    fn problems(&self) -> usize {
        self.items.iter().filter(|i| i.problem.is_some()).count()
    }

    /// Asks whether to go ahead, if there is anything to do.
    fn ask(&mut self) {
        let expected = Outcome::expected(&self.items);
        self.message = match self.state {
            State::Ready if !expected.is_nothing() => {
                self.question = Some(question(&expected, self.problems()));
                return;
            }
            State::Browsing => Some("First say what to replace, under Old".into()),
            State::Searching => Some("Still searching".into()),
            State::Replacing => Some("Already at it".into()),
            State::Ready | State::Done(_) => Some("There is nothing to replace".into()),
        };
    }

    fn replace(&mut self) {
        let items = std::mem::take(&mut self.items);
        self.select(None);
        self.state = State::Replacing;
        self.work = Some(Work::replace(self.job(), items, self.wake));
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
        format!("sv: {}", self.folder.display())
    }

    fn report(&mut self, message: String) {
        self.message = Some(message);
    }

    fn woken(&mut self) -> Action {
        let news = self.work.as_ref().map(Work::news).unwrap_or_default();
        if news.is_empty() {
            return Action::None;
        }
        for news in news {
            self.hear(news);
        }
        Action::Redraw
    }
}

/// The patterns in `text`, separated by commas. Those in braces, as in
/// `*.{js,ts}`, and those after a backslash belong to the pattern, which
/// understands both itself.
fn patterns(text: &str) -> Vec<String> {
    let mut escaped = false;
    let mut open = 0;
    let is_separator = |c| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        match c {
            '\\' => escaped = true,
            '{' => open += 1,
            '}' => open -= 1,
            _ => {}
        }
        c == ',' && open <= 0
    };
    text.split(is_separator)
        .map(str::trim_start)
        .filter(|pattern| !pattern.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The texts in `text`, separated by commas. `\,` is a comma in one and
/// `\\` a backslash; before anything else a backslash is just that.
fn texts(text: &str) -> Vec<String> {
    let mut texts = Vec::new();
    let mut current = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let escaped = match c {
            '\\' => chars.next_if(|next| matches!(next, ',' | '\\')),
            _ => None,
        };
        if c == ',' {
            texts.push(std::mem::take(&mut current));
        } else {
            current.push(escaped.unwrap_or(c));
        }
    }
    texts.push(current);
    texts
        .iter()
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect()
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

fn question(expected: &Outcome, problems: usize) -> Dialog<bool> {
    let left = match problems {
        0 => String::new(),
        n => format!(" {} left alone.", count(n, "problem")),
    };
    let text = format!("{}?{left} There is no undo.", summary(expected));
    Dialog::new("Replace", &text)
        .button("Replace", true)
        .button("Cancel", false)
        .cancel()
        .default()
}

/// `outcome` in words.
fn summary(outcome: &Outcome) -> String {
    let replaced = format!(
        "{} in {}",
        count(outcome.replacements, "replacement"),
        count(outcome.files, "file")
    );
    match outcome.renamed {
        0 => replaced,
        n => format!("{replaced}, {}", count(n, "new name")),
    }
}

fn count(n: usize, noun: &str) -> String {
    let ending = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{ending}")
}
