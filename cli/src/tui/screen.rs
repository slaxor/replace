//! What is on the screen, and what keys do to it.

use std::env;
use std::path::{Path, PathBuf, is_separator};

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use subvert::Matching;
use subvert_review::folders::{Picker, is_typing, ready_for_name};
use subvert_review::form::{self, Choices, Field};
use subvert_review::plan::{Job, Outcome};
use subvert_review::{Review, State};
use tui_input::backend::crossterm::EventHandler;
use tui_input::{Input, InputRequest};

use crate::args::Args;

/// How many characters the preview moves sideways at once.
const STEP: usize = 8;

/// The matchings that can be switched on, with the option for each.
pub const MATCHINGS: [(char, Matching); 3] = [
    ('s', Matching::Subvert),
    ('i', Matching::IgnoreCase),
    ('S', Matching::SmartCase),
];
pub const WHOLE_WORDS: char = 'w';
pub const REGEX: char = 'E';
pub const RENAME: char = 'm';
pub const GITIGNORE: char = 'g';

/// Where the keys go, in the order Tab visits it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Field(Field),
    /// Letters flip switches here. With Alt they would do so anywhere,
    /// but tmux and window managers like to keep those keys.
    Switches,
}

impl Focus {
    fn next(self) -> Focus {
        match self {
            Focus::Field(Field::Except) => Focus::Switches,
            Focus::Field(field) => Focus::Field(field.next()),
            Focus::Switches => Focus::Field(Field::Folder),
        }
    }

    fn previous(self) -> Focus {
        match self {
            Focus::Field(Field::Folder) => Focus::Switches,
            Focus::Field(field) => Focus::Field(field.previous()),
            Focus::Switches => Focus::Field(Field::Except),
        }
    }
}

pub struct Screen {
    /// Where subvert was started.
    start: PathBuf,
    pub(super) folder: PathBuf,
    pub(super) fields: [Input; 5],
    pub(super) focus: Focus,
    pub(super) choices: Choices,
    pub(super) review: Review,
    /// What the list shows while Folder has the focus.
    pub(super) picker: Picker,
    /// What the user is being asked.
    pub(super) question: Option<String>,
    outcomes: Vec<Outcome>,
    closed: bool,

    /// The first item listed.
    pub(super) top: usize,
    /// How far the preview is scrolled.
    pub(super) down: usize,
    pub(super) across: usize,
    /// How many rows of the preview were drawn.
    pub(super) page: usize,
}

impl Screen {
    /// The screen with what `args` say filled in.
    pub fn new(args: &Args) -> Result<Screen, String> {
        let path = args.paths.first().map_or(Path::new("."), PathBuf::as_path);
        let folder = open(path)?;
        let exclude = form::write_patterns(&args.exclude)
            .ok_or("--tui cannot show one of the patterns to exclude")?;
        let except =
            form::write_texts(&args.except).ok_or("--tui cannot show one of the exceptions")?;
        let folder_text = folder.to_string_lossy().into_owned();
        let texts = [
            folder_text,
            args.old.clone(),
            args.new.clone(),
            exclude,
            except,
        ];
        let mut screen = Screen {
            start: open(&env::current_dir().map_err(|error| error.to_string())?)?,
            folder,
            fields: texts.map(Input::new),
            focus: Focus::Field(first_to_fill_in(args)),
            choices: Choices {
                matching: args.matching(),
                whole_words: args.whole_words,
                regex: args.regex,
                rename: args.rename,
                gitignore: args.gitignore,
            },
            review: Review::new(|| {}),
            picker: Picker::default(),
            question: None,
            outcomes: Vec::new(),
            closed: false,
            top: 0,
            down: 0,
            across: 0,
            page: 0,
        };
        screen.search();
        Ok(screen)
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    pub fn is_busy(&self) -> bool {
        self.review.is_busy()
    }

    /// What came of each replacement.
    pub fn into_outcomes(self) -> Vec<Outcome> {
        self.outcomes
    }

    /// Takes in what the thread at work found.
    pub fn hear(&mut self) {
        if self.review.hear()
            && let State::Done(outcome) = self.review.state()
        {
            self.outcomes.push(outcome.clone());
        }
    }

    pub fn handle(&mut self, event: &Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.key(*key),
            Event::Paste(text) => self.paste(text),
            _ => {}
        }
        if self.is_picking() {
            let typed = self.fields[Field::Folder as usize].value();
            self.picker.look(&self.folder, typed);
        }
    }

    /// Whether the user is about to choose another folder.
    pub(super) fn is_picking(&self) -> bool {
        self.focus == Focus::Field(Field::Folder)
    }

    fn key(&mut self, key: KeyEvent) {
        if self.question.take().is_some() {
            if key.code == KeyCode::Char('y') {
                self.replace();
            }
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc => self.close(),
            KeyCode::Char('c') if ctrl => self.close(),
            KeyCode::Char('r') if ctrl => self.enter(&self.folder.clone()),
            KeyCode::Tab => self.leave(self.focus.next()),
            KeyCode::BackTab => self.leave(self.focus.previous()),
            KeyCode::Enter => self.accept(),
            KeyCode::Up if self.is_picking() => self.picker.step(-1),
            KeyCode::Down if self.is_picking() => self.picker.step(1),
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::Backspace if self.is_after_folder() => self.go_up(),
            KeyCode::PageUp => self.down = self.down.saturating_sub(self.page.max(1)),
            KeyCode::PageDown => self.down += self.page.max(1),
            KeyCode::Left if shift => self.across = self.across.saturating_sub(STEP),
            KeyCode::Right if shift => self.across += STEP,
            KeyCode::Char(option) if self.focus == Focus::Switches => self.switch(option),
            KeyCode::Char(c) if !ctrl && self.is_after_folder() => self.type_in_folder(c),
            _ => self.edit(|field| {
                field.handle_event(&Event::Key(key));
            }),
        }
    }

    /// Leaves, but not in the middle of a replacement.
    fn close(&mut self) {
        self.closed = !self.refuses();
    }

    /// Whether a replacement is under way, which the user gets told.
    fn refuses(&mut self) -> bool {
        let replacing = *self.review.state() == State::Replacing;
        self.review.message = replacing.then(|| "Still replacing, one moment".into());
        replacing
    }

    /// Flips what the option of that letter stands for.
    fn switch(&mut self, option: char) {
        self.change(|screen| {
            let choices = &mut screen.choices;
            match option {
                WHOLE_WORDS => choices.whole_words = !choices.whole_words,
                REGEX => choices.regex = !choices.regex,
                RENAME => choices.rename = !choices.rename,
                GITIGNORE => choices.gitignore = !choices.gitignore,
                _ => choices.matching = flipped(choices.matching, option),
            }
        });
    }

    /// Changes the text of the field that has the focus, if one has.
    fn edit(&mut self, change: impl FnOnce(&mut Input)) {
        if let Focus::Field(field) = self.focus {
            self.change(|screen| change(&mut screen.fields[field as usize]));
        }
    }

    /// Changes the form with `change`, and searches again if that makes
    /// another job of it.
    fn change(&mut self, change: impl FnOnce(&mut Screen)) {
        if self.refuses() {
            return;
        }
        let before = self.job();
        change(self);
        if self.job() != before {
            self.search();
        }
    }

    /// Inserts the first line of `text`. Terminals send line ends as `\r`.
    fn paste(&mut self, text: &str) {
        if self.question.is_some() {
            return;
        }
        let line = text.split(['\r', '\n']).next().unwrap_or_default();
        self.edit(|field| {
            for c in line.chars() {
                field.handle(InputRequest::InsertChar(c));
            }
        });
    }

    fn text(&self, field: Field) -> &str {
        self.fields[field as usize].value()
    }

    /// Patterns with a slash start where subvert was started, as without
    /// --tui, unless the folder is somewhere else.
    fn job(&self) -> Job {
        let inside = self.folder.starts_with(&self.start);
        Job {
            base: inside.then(|| self.start.clone()),
            ..form::job(&self.folder, |field| self.text(field), self.choices)
        }
    }

    fn search(&mut self) {
        self.review.start(self.job());
        self.top = 0;
        self.scroll_back();
    }

    fn scroll_back(&mut self) {
        self.down = 0;
        self.across = 0;
    }

    fn is_typing_folder(&self) -> bool {
        is_typing(&self.folder, self.text(Field::Folder))
    }

    /// Whether the cursor is right after the current folder.
    fn is_after_folder(&self) -> bool {
        let input = &self.fields[Field::Folder as usize];
        let at_end = input.cursor() == input.value().chars().count();
        self.is_picking() && !self.is_typing_folder() && at_end
    }

    fn go_up(&mut self) {
        let parent = self.folder.parent().map(Path::to_path_buf);
        if let Some(parent) = parent {
            self.enter(&parent);
        }
    }

    /// Starts to type the path of a folder in the current one.
    fn type_in_folder(&mut self, c: char) {
        if self.refuses() {
            return;
        }
        let mut text = ready_for_name(&self.folder);
        if !is_separator(c) {
            text.push(c);
        }
        self.fields[Field::Folder as usize] = text.into();
    }

    /// Goes to the folder picked, or else the one typed.
    fn enter_picked(&mut self) {
        let typed = || PathBuf::from(self.text(Field::Folder));
        self.enter(&self.picker.picked().unwrap_or_else(typed));
    }

    /// Whether the user chose another folder, by typing or in the list.
    fn has_picked(&self) -> bool {
        self.is_picking() && (self.is_typing_folder() || self.picker.selected().is_some())
    }

    /// Moves on to `focus`, unless a folder is typed that does not exist.
    fn leave(&mut self, focus: Focus) {
        if self.has_picked() {
            self.enter_picked();
        }
        if !self.is_typing_folder() {
            self.focus = focus;
        }
    }

    /// Goes to another folder, or asks whether to replace.
    fn accept(&mut self) {
        if self.refuses() {
            return;
        }
        if self.has_picked() {
            return self.enter_picked();
        }
        match self.review.question() {
            Ok(question) => self.question = Some(question),
            Err(reason) => self.review.message = Some(reason.into()),
        }
    }

    fn enter(&mut self, folder: &Path) {
        if self.refuses() {
            return;
        }
        match open(folder) {
            Ok(folder) => {
                self.fields[Field::Folder as usize] = folder.to_string_lossy().into_owned().into();
                self.folder = folder;
                self.picker = Picker::default();
                self.search();
            }
            Err(problem) => self.review.message = Some(problem),
        }
    }

    fn step(&mut self, by: isize) {
        let Some(last) = self.review.items().len().checked_sub(1) else {
            return;
        };
        let row = self
            .review
            .selected()
            .map_or(0, |row| row.saturating_add_signed(by).min(last));
        self.review.select(Some(row));
        self.scroll_back();
    }

    fn replace(&mut self) {
        self.review.replace();
        self.scroll_back();
    }
}

fn open(path: &Path) -> Result<PathBuf, String> {
    form::folder(path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The field to start in: New if it is all that is missing.
fn first_to_fill_in(args: &Args) -> Field {
    match !args.old.is_empty() && args.new.is_empty() {
        true => Field::New,
        false => Field::Old,
    }
}

/// The matching after its `option` was given: that one, or none if it
/// was on already.
fn flipped(matching: Matching, option: char) -> Matching {
    let chosen = MATCHINGS.iter().find(|(letter, _)| *letter == option);
    match chosen {
        None => matching,
        Some((_, chosen)) if *chosen == matching => Matching::Exact,
        Some((_, chosen)) => *chosen,
    }
}
