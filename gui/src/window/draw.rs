//! Drawing the window.

use subvert_review::form::{Field, GITIGNORE, MATCHINGS, REGEX, RENAME, WHOLE_WORDS, regex_help};
use subvert_review::label::Label;
use subvert_review::plan::Item;
use subvert_review::preview::{Ink, Side};
use subvert_review::text::shorten;
use wimp::button;
use wimp::canvas::{Canvas, Rect};
use wimp::furniture::{self, Furniture, draw_tick, slider};
use wimp::icons;
use wimp::palette::{ARMY_GREEN, BLACK, DARK_BLUE, GREY1, GREY3, GREY4, GREY5, RED, WHITE};

use super::{Bar, List, Window};
use crate::layout::{PAD, Places, REPLACE, help, row_height};

const ICON: i32 = 16;
const REMOVED: u32 = 0xFFE4E4;
const ADDED: u32 = 0xE4FFE4;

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
            let on = self.choices.matching == matching;
            self.paint_switch(canvas, *r, label, |canvas, knob| {
                if on {
                    canvas.fill(knob.inset(4), RED);
                }
            });
        }
        let ticks = [
            (places.whole_words, WHOLE_WORDS, self.choices.whole_words),
            (places.regex, REGEX, self.choices.regex),
            (places.rename, RENAME, self.choices.rename),
            (places.gitignore, GITIGNORE, self.choices.gitignore),
        ];
        for (r, label, on) in ticks {
            self.paint_switch(canvas, r, label, |canvas, knob| {
                if on {
                    draw_tick(canvas, knob, BLACK);
                }
            });
        }
        let ready = self.review.question().is_ok();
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
        for (row, r) in self.visible_rows(pane, self.list_scroll.offset, self.rows()) {
            let chosen = self.selected() == Some(row);
            if chosen {
                canvas.fill(r, DARK_BLUE);
            }
            match self.list() {
                List::Folders => {
                    self.paint_entry(canvas, r, &self.picker.names()[row], true, chosen)
                }
                List::Listing => {
                    let entry = &self.listing[row];
                    self.paint_entry(canvas, r, &entry.name, entry.dir, chosen);
                }
                List::Items => self.paint_item(canvas, r, &self.review.items()[row], chosen),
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

    fn paint_entry(&self, canvas: &mut Canvas, r: Rect, name: &str, dir: bool, chosen: bool) {
        let ink = if chosen { WHITE } else { BLACK };
        self.paint_icon(canvas, r, name, dir);
        self.paint_text(canvas, after_icon(r), name, ink);
    }

    fn paint_item(&self, canvas: &mut Canvas, r: Rect, item: &Item, chosen: bool) {
        let ink = |ink: u32| if chosen { WHITE } else { ink };
        let colour = if item.problem.is_some() { RED } else { BLACK };
        let font = &self.font;
        let text = after_icon(r);
        let label = Label::new(&self.folder, item, self.chars(text.w));
        self.paint_icon(canvas, r, &item.path.to_string_lossy(), !item.is_file);
        let y = text.y + 1;
        let x = text.x + font.draw_str(canvas, text.x, y, &label.path, ink(colour));
        font.draw_str(canvas, x, y, &label.new_name, ink(ARMY_GREEN));
        let x = text.right() - font.str_width(&label.count);
        font.draw_str(canvas, x, y, &label.count, ink(GREY5));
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
        for (row, r) in self.visible_rows(pane, self.down.offset, self.review.preview().len()) {
            let row = &self.review.preview()[row];
            canvas.fill(r, back(row.side));
            let mut skip = usize::try_from(self.across.offset).unwrap_or_default();
            let mut x = r.x + PAD;
            for (text, ink) in &row.pieces {
                let shown: String = text.chars().skip(skip).collect();
                skip = skip.saturating_sub(text.chars().count());
                x += self
                    .font
                    .draw_str(canvas, x, r.y + 1, &shown, colour(*ink, row.side));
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
        let (status, ink) = match &self.review.message {
            Some(message) => (message.clone(), RED),
            None => (self.review.status(), BLACK),
        };
        self.paint_text(canvas, line(0), &status, ink);
        let regex_help = self.choices.regex.then(|| regex_help(self.focus)).flatten();
        let help = regex_help.unwrap_or_else(|| help(self.focus));
        self.paint_text(canvas, line(1), help, GREY5);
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

    /// How many characters fit into `w`.
    fn chars(&self, w: i32) -> usize {
        usize::try_from(w / self.font.width).unwrap_or_default()
    }

    /// `text` in `r`, without its middle if it is too long.
    fn paint_text(&self, canvas: &mut Canvas, r: Rect, text: &str, ink: u32) {
        let shown = shorten(text, self.chars(r.w));
        let y = r.y + (r.h - self.font.height) / 2;
        self.font.draw_str(canvas, r.x, y, &shown, ink);
    }
}

fn back(side: Option<Side>) -> u32 {
    match side {
        None => WHITE,
        Some(Side::Before) => REMOVED,
        Some(Side::After) => ADDED,
    }
}

fn colour(ink: Ink, side: Option<Side>) -> u32 {
    match (ink, side) {
        (Ink::Plain, _) => BLACK,
        (Ink::Faint, _) => GREY5,
        (Ink::Changed, Some(Side::After)) => ARMY_GREEN,
        (Ink::Changed | Ink::Problem, _) => RED,
    }
}

fn after_icon(r: Rect) -> Rect {
    let x = r.x + 2 * PAD + ICON;
    Rect::new(x, r.y, r.right() - x - PAD, r.h)
}
