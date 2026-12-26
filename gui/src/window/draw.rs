//! Drawing the window.

use wimp::button;
use wimp::canvas::{Canvas, Rect};
use wimp::furniture::{self, Furniture, draw_tick, slider};
use wimp::icons;
use wimp::palette::{ARMY_GREEN, BLACK, DARK_BLUE, GREY1, GREY3, GREY4, GREY5, RED, WHITE};

use super::{Bar, State, Window, count, summary};
use crate::layout::{Field, GITIGNORE, MATCHINGS, PAD, Places, RENAME, REPLACE, row_height};
use crate::plan::{Item, Outcome, relative};
use crate::text::shorten;

const ICON: i32 = 16;

impl Window {
    pub(super) fn paint(&self, canvas: &mut Canvas) {
        let places = self.places();
        canvas.fill(self.layout.work_inner(), GREY1);
        self.paint_choices(canvas, &places);
        self.paint_list(canvas, &places);
        self.paint_preview(canvas);
        self.paint_status(canvas, places.status);
        self.paint_furniture(canvas);
        let bounds = self.bounds();
        if let Some(question) = &self.question {
            question.draw(canvas, bounds, &self.font);
        }
        self.info.draw(canvas, bounds, &self.font);
    }

    fn paint_furniture(&self, canvas: &mut Canvas) {
        let title = wimp::app::View::title(self);
        let window = Furniture {
            title: &title,
            focused: self.active,
            vertical: self.bar(Bar::Down).2,
            horizontal: self.bar(Bar::Across).2,
        };
        furniture::draw(canvas, &self.layout, &self.font, &window);
    }

    fn paint_choices(&self, canvas: &mut Canvas, places: &Places) {
        for field in Field::ALL {
            let r = places.fields[field as usize];
            let x = r.x - PAD - self.font.str_width(field.label());
            self.font
                .draw_str(canvas, x, r.y + PAD / 2, field.label(), BLACK);
            let focused = self.active && self.focus == field;
            self.fields[field as usize].draw(canvas, r, &self.font, focused);
        }
        for (r, (matching, label)) in places.matchings.iter().zip(MATCHINGS) {
            let on = self.matching == matching;
            self.paint_switch(canvas, *r, label, |canvas, knob| {
                if on {
                    canvas.fill(knob.inset(4), RED);
                }
            });
        }
        let ticks = [
            (places.rename, RENAME, self.rename),
            (places.gitignore, GITIGNORE, self.gitignore),
        ];
        for (r, label, on) in ticks {
            self.paint_switch(canvas, r, label, |canvas, knob| {
                if on {
                    draw_tick(canvas, knob, BLACK);
                }
            });
        }
        let ready = self.state == State::Ready && !Outcome::expected(&self.items).is_nothing();
        button::draw(canvas, places.replace, &self.font, REPLACE, ready);
    }

    fn paint_switch(
        &self,
        canvas: &mut Canvas,
        r: Rect,
        label: &str,
        mark: impl Fn(&mut Canvas, Rect),
    ) {
        let side = self.font.height;
        let knob = Rect::new(r.x, r.y + (r.h - side) / 2, side, side);
        canvas.fill(knob, WHITE);
        canvas.bevel(knob, GREY4, WHITE);
        mark(canvas, knob);
        self.font
            .draw_str(canvas, knob.right() + PAD, knob.y, label, BLACK);
    }

    fn paint_list(&self, canvas: &mut Canvas, places: &Places) {
        let pane = places.list;
        canvas.fill(pane, WHITE);
        for (row, r) in self.visible_rows(pane, self.list.offset, self.rows()) {
            let chosen = self.selected == Some(row);
            if chosen {
                canvas.fill(r, DARK_BLUE);
            }
            match self.state {
                State::Browsing => self.paint_entry(canvas, r, row, chosen),
                _ => self.paint_item(canvas, r, &self.items[row], chosen),
            }
        }
        canvas.fill(Rect::new(pane.x, pane.y, pane.w, 1), BLACK);
        self.paint_list_bar(canvas);
    }

    fn paint_list_bar(&self, canvas: &mut Canvas) {
        let (well, vertical, extent) = self.bar(Bar::List);
        canvas.fill(well, GREY3);
        canvas.frame(well, BLACK);
        let slider = slider(well, extent, vertical);
        canvas.fill(slider, GREY1);
        canvas.bevel(slider, WHITE, GREY4);
    }

    fn paint_entry(&self, canvas: &mut Canvas, r: Rect, row: usize, chosen: bool) {
        let entry = &self.listing[row];
        let ink = if chosen { WHITE } else { BLACK };
        self.paint_icon(canvas, r, &entry.name, entry.dir);
        self.paint_text(canvas, after_icon(r), &entry.name, ink);
    }

    /// The path, how often something is replaced in it, and its new name,
    /// or just an arrow if that would cost the path room.
    fn paint_item(&self, canvas: &mut Canvas, r: Rect, item: &Item, chosen: bool) {
        let ink = |ink: u32| if chosen { WHITE } else { ink };
        let path = relative(&self.folder, &item.path).display().to_string();
        self.paint_icon(canvas, r, &path, !item.is_file);
        let mut text = after_icon(r);
        if item.replacements > 0 {
            let count = item.replacements.to_string();
            let count_w = self.font.str_width(&count);
            text.w -= count_w + PAD;
            let (x, y) = (text.right() + PAD, text.y + 1);
            self.font.draw_str(canvas, x, y, &count, ink(GREY5));
        }
        let new = self.new_name(item, text.w - self.font.str_width(&path));
        let new_w = self.font.str_width(&new);
        text.w -= new_w;
        let colour = if item.problem.is_some() { RED } else { BLACK };
        self.paint_text(canvas, text, &path, ink(colour));
        let x = text.x + self.font.str_width(&path).min(text.w);
        self.font
            .draw_str(canvas, x, text.y + 1, &new, ink(ARMY_GREEN));
    }

    /// An arrow and the new name of `item`, if it gets one; without the
    /// name if that is wider than `room`.
    pub(super) fn new_name(&self, item: &Item, room: i32) -> String {
        let Some(name) = item.renamed.as_deref().and_then(|to| to.file_name()) else {
            return String::new();
        };
        let full = format!(" → {}", name.to_string_lossy());
        match self.font.str_width(&full) <= room {
            true => full,
            false => " →".to_owned(),
        }
    }

    fn paint_icon(&self, canvas: &mut Canvas, r: Rect, name: &str, dir: bool) {
        let icon = Rect::new(r.x + PAD, r.y + (r.h - ICON) / 2, ICON, ICON);
        icons::draw(canvas, icon, name, dir, &self.font);
    }

    /// The full path in black on grey, so that it is not taken for a line
    /// of the file, and what happens below it.
    fn paint_preview(&self, canvas: &mut Canvas) {
        let (heading, pane) = self.preview_panes();
        canvas.fill(pane, WHITE);
        canvas.fill(heading, GREY1);
        let first = heading.y + PAD / 2 + 1;
        for (line, n) in self.heading().iter().zip(0..) {
            let y = first + n * self.font.height;
            if y + self.font.height <= heading.bottom() {
                self.font.draw_str(canvas, heading.x + PAD, y, line, BLACK);
            }
        }
        for (row, r) in self.visible_rows(pane, self.down.offset, self.preview.len()) {
            let row = &self.preview[row];
            canvas.fill(r, row.back.unwrap_or(WHITE));
            let mut skip = usize::try_from(self.across.offset).unwrap_or_default();
            let mut x = r.x + PAD;
            for (text, ink) in &row.pieces {
                let shown: String = text.chars().skip(skip).collect();
                skip = skip.saturating_sub(text.chars().count());
                x += self.font.draw_str(canvas, x, r.y + 1, &shown, *ink);
            }
        }
        canvas.fill(Rect::new(pane.x, heading.y, pane.w, 1), BLACK);
        canvas.fill(Rect::new(pane.x, pane.y, pane.w, 1), BLACK);
    }

    fn paint_status(&self, canvas: &mut Canvas, r: Rect) {
        canvas.fill(r, GREY1);
        canvas.fill(Rect::new(r.x, r.y, r.w, 1), BLACK);
        let line = |n: i32| {
            let y = r.y + PAD / 2 + n * self.font.height;
            Rect::new(r.x + PAD, y, r.w - 2 * PAD, self.font.height)
        };
        let (status, ink) = match &self.message {
            Some(message) => (message.clone(), RED),
            None => (self.status(), BLACK),
        };
        self.paint_text(canvas, line(0), &status, ink);
        self.paint_text(canvas, line(1), self.focus.help(), GREY5);
    }

    /// How things stand.
    pub(super) fn status(&self) -> String {
        let expected = summary(&Outcome::expected(&self.items));
        let looked_at = self.looked_at;
        let problems = match self.problems() {
            0 => String::new(),
            n => format!(", {}", count(n, "problem")),
        };
        match &self.state {
            State::Browsing => "Pick a folder, then say what to replace".into(),
            State::Searching => format!("Searching: {expected}{problems}, {looked_at} looked at"),
            State::Ready if self.items.is_empty() => {
                format!("Nothing to replace, {looked_at} looked at")
            }
            State::Ready => format!("{expected}{problems}, {looked_at} looked at"),
            State::Replacing => "Replacing".into(),
            State::Done(outcome) => {
                let problems = match outcome.problems.len() {
                    0 => String::new(),
                    n => format!(", {}", count(n, "problem")),
                };
                format!("Done: {}{problems}", summary(outcome))
            }
        }
    }

    /// The rows of `total` that show in `pane`, with where they are.
    fn visible_rows(
        &self,
        pane: Rect,
        offset: i32,
        total: usize,
    ) -> impl Iterator<Item = (usize, Rect)> + use<> {
        let h = row_height(&self.font);
        let first = usize::try_from(offset).unwrap_or_default();
        let rows = usize::try_from(pane.h / h + 1).unwrap_or_default();
        (first..total.min(first + rows))
            .zip(0..)
            .map(move |(row, n)| (row, Rect::new(pane.x, pane.y + 1 + n * h, pane.w, h)))
    }

    /// `text` in `r`, without its middle if it is too long.
    fn paint_text(&self, canvas: &mut Canvas, r: Rect, text: &str, ink: u32) {
        let fits = usize::try_from(r.w / self.font.width).unwrap_or_default();
        let shown = shorten(text, fits);
        let y = r.y + (r.h - self.font.height) / 2;
        self.font.draw_str(canvas, r.x, y, &shown, ink);
    }
}

fn after_icon(r: Rect) -> Rect {
    let x = r.x + 2 * PAD + ICON;
    Rect::new(x, r.y, r.right() - x - PAD, r.h)
}
