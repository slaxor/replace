//! Drawing the screen, in the colours of the terminal.

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use subvert_review::form::{self, Field};
use subvert_review::label::Label;
use subvert_review::plan::Item;
use subvert_review::preview::{Ink, Row, Side, printable};
use subvert_review::text::{shorten, wrap};

use super::screen::{Focus, GITIGNORE, MATCHINGS, REGEX, RENAME, Screen, WHOLE_WORDS};

/// The width of the names of the fields.
const NAMES: u16 = 10;
const FAINT: Style = Style::new().add_modifier(Modifier::DIM);
const KEYS: &str = "Tab field  ↑↓ file  PgUp/PgDn Shift-←→ scroll  Enter replace  Esc quit";

impl Screen {
    pub fn draw(&mut self, frame: &mut Frame) {
        let [
            folder,
            texts,
            filters,
            matchings,
            ticks,
            panes,
            status,
            help,
            keys,
        ] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        self.draw_field(frame, folder, Field::Folder);
        self.draw_pair(frame, texts, Field::Old, Field::New);
        self.draw_pair(frame, filters, Field::Exclude, Field::Except);
        self.draw_switches(frame, matchings, ticks);
        self.draw_panes(frame, panes);
        frame.render_widget(self.status(), status);
        frame.render_widget(self.help(), help);
        frame.render_widget(Line::styled(KEYS, FAINT), keys);
    }

    fn draw_pair(&self, frame: &mut Frame, area: Rect, left: Field, right: Field) {
        let halves = Layout::horizontal([Constraint::Fill(1); 2]).spacing(1);
        let [left_area, right_area] = halves.areas(area);
        self.draw_field(frame, left_area, left);
        self.draw_field(frame, right_area, right);
    }

    /// A field, scrolled so that the cursor shows if it is there.
    fn draw_field(&self, frame: &mut Frame, area: Rect, field: Field) {
        let [name, area] =
            Layout::horizontal([Constraint::Length(NAMES), Constraint::Fill(1)]).areas(area);
        let input = &self.fields[field as usize];
        let focused = self.focus == Focus::Field(field);
        frame.render_widget(Line::styled(field.label(), name_style(focused)), name);
        let scroll = input.visual_scroll(usize::from(area.width).saturating_sub(1));
        let text = Paragraph::new(input.value()).underlined();
        frame.render_widget(text.scroll((0, short(scroll))), area);
        if focused && self.question.is_none() {
            let x = area.x + short(input.visual_cursor().saturating_sub(scroll));
            frame.set_cursor_position((x, area.y));
        }
    }

    fn draw_switches(&self, frame: &mut Frame, matchings: Rect, ticks: Rect) {
        let focused = self.focus == Focus::Switches;
        let heading = format!("{:1$}", "Options", usize::from(NAMES));
        let mut first = vec![Span::styled(heading, name_style(focused))];
        for (option, matching) in MATCHINGS {
            let name = form::MATCHINGS.iter().find(|(m, _)| *m == matching);
            let name = name.map_or("", |(_, name)| name);
            first.extend(switch(
                option,
                name,
                self.choices.matching == matching,
                focused,
            ));
        }
        first.extend(switch(REGEX, form::REGEX, self.choices.regex, focused));
        let mut second = vec![Span::raw(" ".repeat(usize::from(NAMES)))];
        second.extend(switch(
            WHOLE_WORDS,
            form::WHOLE_WORDS,
            self.choices.whole_words,
            focused,
        ));
        second.extend(switch(RENAME, form::RENAME, self.choices.rename, focused));
        second.extend(switch(
            GITIGNORE,
            form::GITIGNORE,
            self.choices.gitignore,
            focused,
        ));
        frame.render_widget(Line::from(first), matchings);
        frame.render_widget(Line::from(second), ticks);
    }

    fn draw_panes(&mut self, frame: &mut Frame, area: Rect) {
        let top_edge = Block::new().borders(Borders::TOP).dim();
        let halves = Layout::horizontal([Constraint::Fill(2), Constraint::Fill(3)]);
        let [list, preview] = halves.areas(top_edge.inner(area));
        let right_edge = Block::new().borders(Borders::RIGHT).dim();
        let list_inner = right_edge.inner(list);
        frame.render_widget(top_edge, area);
        frame.render_widget(right_edge, list);
        self.draw_list(frame, list_inner);
        self.draw_preview(frame, preview);
    }

    /// The files that would change, or the folders to pick from.
    fn draw_list(&mut self, frame: &mut Frame, area: Rect) {
        let height = usize::from(area.height);
        let width = usize::from(area.width);
        let selected = match self.is_picking() {
            true => self.picker.selected(),
            false => self.review.selected(),
        };
        self.top = first_shown(self.top, selected.unwrap_or_default(), height);
        let shown = self.top..self.top + height;
        let lines: Vec<Line> = match self.is_picking() {
            true => visible(self.picker.names(), &shown, |name| folder(name, width)),
            false => visible(self.review.items(), &shown, |item| self.item(item, width)),
        };
        let highlighted = |(line, row): (Line<'static>, usize)| match selected == Some(row) {
            true => line.reversed(),
            false => line,
        };
        let lines: Vec<Line> = lines.into_iter().zip(shown).map(highlighted).collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn item(&self, item: &Item, width: usize) -> Line<'static> {
        let label = Label::new(&self.folder, item, width);
        let used = label.path.chars().count() + label.new_name.chars().count();
        let gap = width.saturating_sub(used);
        let path = match item.problem {
            Some(_) => label.path.red(),
            None => Span::raw(label.path),
        };
        let count = Span::raw(format!("{:>gap$}", label.count));
        Line::from(vec![path, label.new_name.green(), count])
    }

    /// The full path of the item selected and what happens to it.
    fn draw_preview(&mut self, frame: &mut Frame, area: Rect) {
        let heading = self.heading(usize::from(area.width));
        let heading_height = short(heading.len()).min(area.height.saturating_sub(1));
        let [heading_area, area] =
            Layout::vertical([Constraint::Length(heading_height), Constraint::Fill(1)]).areas(area);
        frame.render_widget(Paragraph::new(heading), heading_area);

        self.page = usize::from(area.height);
        let rows = self.review.preview();
        self.down = self.down.min(rows.len().saturating_sub(self.page));
        let widest = rows.iter().map(Row::width).max().unwrap_or_default();
        self.across = self
            .across
            .min(widest.saturating_sub(usize::from(area.width)));
        let lines: Vec<Line> = rows
            .iter()
            .skip(self.down)
            .take(self.page)
            .map(line)
            .collect();
        let text = Paragraph::new(lines).scroll((0, short(self.across)));
        frame.render_widget(text, area);
    }

    fn heading(&self, width: usize) -> Vec<Line<'static>> {
        let Some(item) = self.review.selected_item() else {
            return Vec::new();
        };
        wrap(&printable(&item.path.to_string_lossy()), width)
            .into_iter()
            .map(|line| Line::from(line).bold())
            .collect()
    }

    /// How to answer the question, or else what to do here.
    fn help(&self) -> Line<'static> {
        match self.question {
            Some(_) => Line::from("y: yes, any other key: no").yellow().bold(),
            None => Line::styled(purpose(self.focus, self.choices.regex), FAINT),
        }
    }

    fn status(&self) -> Line<'static> {
        match (&self.question, &self.review.message) {
            (Some(question), _) => Line::from(question.clone()).yellow().bold(),
            (None, Some(message)) => Line::from(message.clone()).red(),
            (None, None) => Line::from(self.review.status()),
        }
    }
}

/// Those of `all` in the rows `shown`, as lines.
fn visible<T>(
    all: &[T],
    shown: &Range<usize>,
    line: impl Fn(&T) -> Line<'static>,
) -> Vec<Line<'static>> {
    all.iter()
        .skip(shown.start)
        .take(shown.len())
        .map(line)
        .collect()
}

fn folder(name: &str, width: usize) -> Line<'static> {
    Line::from(shorten(&printable(name), width)).blue()
}

/// What to do where the focus is.
fn purpose(focus: Focus, regex: bool) -> &'static str {
    let Focus::Field(field) = focus else {
        return "Press the letter of an option to switch it on or off";
    };
    if let (true, Some(help)) = (regex, form::regex_help(field)) {
        return help;
    }
    match field {
        Field::Folder => "↑↓ or type parts of a path, Enter goes there; Backspace: one folder up",
        Field::Old => "The text to replace",
        Field::New => "What to put in its place",
        Field::Exclude => "Files not to touch, as for -x: *.lock, vendor/, /docs, a\\,b",
        Field::Except => "Text that stays, as for -e: Foo Bar, foobar, f(a\\, b)",
    }
}

fn name_style(focused: bool) -> Style {
    match focused {
        true => Style::new().bold(),
        false => Style::new(),
    }
}

/// A switch, with its letter standing out while that is a key.
fn switch(option: char, name: &'static str, on: bool, focused: bool) -> [Span<'static>; 4] {
    let mark = if on { "[x] " } else { "[ ] " };
    let letter = match focused {
        true => option.to_string().bold().reversed(),
        false => option.to_string().bold(),
    };
    [mark.into(), letter, format!(" {name}").into(), "  ".into()]
}

fn line(row: &Row) -> Line<'_> {
    let spans = row.pieces.iter();
    Line::from_iter(spans.map(|(text, ink)| Span::styled(text.as_str(), style(*ink, row.side))))
}

/// As in the output of `subvert --dry-run`.
fn style(ink: Ink, side: Option<Side>) -> Style {
    match (ink, side) {
        (Ink::Plain, _) => Style::new(),
        (Ink::Faint, _) => FAINT,
        (Ink::Changed, Some(Side::After)) => Style::new().fg(Color::Green).bold(),
        (Ink::Changed, _) => Style::new().fg(Color::Red).bold(),
        (Ink::Problem, _) => Style::new().fg(Color::Red),
    }
}

/// The first of `height` rows to show, moved from `top` just enough for
/// `row` to be among them.
fn first_shown(top: usize, row: usize, height: usize) -> usize {
    top.clamp((row + 1).saturating_sub(height.max(1)), row)
}

fn short(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_scrolls_only_if_needed() {
        let cases = [(5, 7, 5), (5, 2, 2), (5, 15, 6), (0, 0, 0)];
        for (top, row, want) in cases {
            assert_eq!(first_shown(top, row, 10), want, "{row} from {top}");
        }
        assert_eq!(first_shown(0, 3, 0), 3, "no room at all");
    }
}
