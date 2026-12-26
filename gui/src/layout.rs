//! What the window holds and where it is.

use replace::Matching;
use wimp::button;
use wimp::canvas::Rect;
use wimp::font::Font;
use wimp::furniture::TOOL;

pub const PAD: i32 = 6;

/// The text fields, in the order Tab visits them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Folder,
    Old,
    New,
    Exclude,
    Except,
}

impl Field {
    pub const ALL: [Field; 5] = [
        Field::Folder,
        Field::Old,
        Field::New,
        Field::Exclude,
        Field::Except,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Field::Folder => "Folder",
            Field::Old => "Old",
            Field::New => "New",
            Field::Exclude => "Leave out",
            Field::Except => "Keep",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Field::Folder => "Type a folder and press Return, or click through the list",
            Field::Old => "The text to replace; leave it empty to look around",
            Field::New => "What to put in its place",
            Field::Exclude => {
                "Files and folders not to touch, as in .gitignore: *.lock, vendor/, /docs, a\\,b"
            }
            Field::Except => "Text that stays as it is: Foo Bar, foobar, f(a\\, b)",
        }
    }

    /// The field `by` places further on, around the end.
    pub fn step(self, by: usize) -> Field {
        Field::ALL[(self as usize + by) % Field::ALL.len()]
    }
}

/// The ways to match, with what they are called here.
pub const MATCHINGS: [(Matching, &str); 4] = [
    (Matching::Exact, "Exactly"),
    (Matching::Subvert, "Every naming style"),
    (Matching::IgnoreCase, "Any case"),
    (Matching::SmartCase, "Smart case"),
];

pub const RENAME: &str = "Rename files and folders too";
pub const GITIGNORE: &str = "Leave out what git ignores";
pub const REPLACE: &str = "Replace";

/// Where everything is in the work area. In a window too low for it all,
/// the panes stay high enough for a scroll bar and the status covers them.
pub struct Places {
    pub fields: [Rect; 5],
    pub matchings: [Rect; 4],
    pub rename: Rect,
    pub gitignore: Rect,
    pub replace: Rect,
    pub list: Rect,
    pub list_bar: Rect,
    pub preview: Rect,
    pub status: Rect,
}

impl Places {
    pub fn new(work: Rect, font: &Font) -> Places {
        let line = font.height + PAD;
        let row = |n: i32| work.y + PAD + n * (line + PAD);
        let label = font.str_width(Field::Exclude.label()) + 2 * PAD;
        let half = work.w / 2;
        let field = |column: i32, n: i32, w: i32| {
            let x = work.x + column * half;
            Rect::new(x + label, row(n), w - label - PAD, line)
        };
        let button = button::width(font, REPLACE);
        let status_h = 2 * font.height + PAD;
        let panes_y = row(5);
        let panes_h = (work.bottom() - status_h - panes_y).max(2 * TOOL);
        let list_w = work.w * 2 / 5;
        Places {
            fields: [
                field(0, 0, work.w),
                field(0, 1, half),
                field(1, 1, half),
                field(0, 2, half),
                field(1, 2, half),
            ],
            matchings: in_a_row(
                MATCHINGS.map(|(_, label)| label),
                work.x + PAD,
                row(3),
                font,
            ),
            rename: switch(RENAME, work.x + PAD, row(4), font),
            gitignore: switch(
                GITIGNORE,
                switch(RENAME, work.x + PAD, row(4), font).right(),
                row(4),
                font,
            ),
            replace: Rect::new(
                work.right() - button - 2 * PAD,
                row(3) + PAD,
                button,
                button::height(font),
            ),
            list: Rect::new(work.x, panes_y, list_w - TOOL, panes_h),
            list_bar: Rect::new(work.x + list_w - TOOL, panes_y, TOOL, panes_h),
            preview: Rect::new(work.x + list_w, panes_y, work.w - list_w, panes_h),
            status: Rect::new(work.x, work.bottom() - status_h, work.w, status_h),
        }
    }
}

/// The height of a row in the panes.
pub fn row_height(font: &Font) -> i32 {
    font.height + 2
}

/// How many whole rows fit into `pane`.
pub fn rows_in(pane: Rect, font: &Font) -> i32 {
    (pane.h / row_height(font)).max(1)
}

fn in_a_row<const N: usize>(labels: [&str; N], x: i32, y: i32, font: &Font) -> [Rect; N] {
    let mut x = x;
    labels.map(|label| {
        let r = switch(label, x, y, font);
        x = r.right();
        r
    })
}

/// A tick or radio icon with its label.
fn switch(label: &str, x: i32, y: i32, font: &Font) -> Rect {
    let w = font.height + PAD + font.str_width(label) + 3 * PAD;
    Rect::new(x, y, w, font.height + PAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps() {
        for (w, h) in [(700, 420), (900, 600), (1920, 1080)] {
            let work = Rect::new(1, 22, w, h);
            let p = Places::new(work, &Font::spleen());
            let mut all = vec![
                p.rename,
                p.gitignore,
                p.replace,
                p.list,
                p.list_bar,
                p.preview,
                p.status,
            ];
            all.extend(p.fields);
            all.extend(p.matchings);
            for (i, a) in all.iter().enumerate() {
                assert_eq!(a.intersect(&work), *a, "{a:?} in {w}x{h}");
                for b in &all[i + 1..] {
                    assert!(a.intersect(b).is_empty(), "{a:?} and {b:?} in {w}x{h}");
                }
            }
        }
    }

    #[test]
    fn tab_goes_around() {
        assert_eq!(Field::Folder.step(1), Field::Old);
        assert_eq!(Field::Except.step(1), Field::Folder);
        assert_eq!(Field::Folder.step(Field::ALL.len() - 1), Field::Except);
    }
}
