//! Scrolling along one axis, in rows or characters.

use wimp::canvas::Rect;
use wimp::furniture::{self, Extent};

/// Where a pane is scrolled to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub offset: i32,
}

impl Scroll {
    pub fn extent(self, total: usize, visible: i32) -> Extent {
        Extent {
            total: i32::try_from(total).unwrap_or(i32::MAX),
            visible,
            offset: self.offset,
        }
    }

    /// Scrolls by `by`, staying inside `e`.
    pub fn by(&mut self, by: i32, e: Extent) {
        self.offset = (self.offset + by).clamp(0, (e.total - e.visible).max(0));
    }

    /// Scrolls just enough to show `row`.
    pub fn show(&mut self, row: i32, visible: i32) {
        self.offset = self.offset.clamp((row - visible + 1).max(0), row.max(0));
    }

    /// Scrolls so that the slider in `well` starts at `edge`.
    pub fn drag(&mut self, well: Rect, e: Extent, vertical: bool, edge: i32) {
        self.offset = furniture::offset_at(well, e, vertical, edge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_stays_inside() {
        let cases = [(0, 5, 5), (0, -1, 0), (8, 5, 10), (3, -9, 0)];
        for (offset, by, want) in cases {
            let mut scroll = Scroll { offset };
            scroll.by(by, scroll.extent(30, 20));
            assert_eq!(scroll.offset, want, "{offset} by {by}");
        }
    }

    #[test]
    fn showing_scrolls_only_if_needed() {
        let cases = [(5, 7, 5), (5, 2, 2), (5, 15, 6)];
        for (offset, row, want) in cases {
            let mut scroll = Scroll { offset };
            scroll.show(row, 10);
            assert_eq!(scroll.offset, want, "{row} from {offset}");
        }
    }
}
