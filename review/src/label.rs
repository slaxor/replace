//! One row of the list: an item in as many characters as there are.

use std::path::Path;

use crate::plan::{Item, relative};
use crate::preview::printable;
use crate::text::shorten;

/// The path of an item, its new name and how often something is replaced
/// in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    pub path: String,
    /// An arrow and the new name, or just an arrow if the name would cost
    /// the path room.
    pub new_name: String,
    /// Belongs at the right end, with a space before it.
    pub count: String,
}

impl Label {
    /// The label of `item` in `folder`, at most `width` characters long.
    pub fn new(folder: &Path, item: &Item, width: usize) -> Label {
        let count = match item.replacements {
            0 => String::new(),
            n => n.to_string(),
        };
        let taken = if count.is_empty() { 0 } else { count.len() + 1 };
        let room = width.saturating_sub(taken);
        let path = printable(&relative(folder, &item.path).to_string_lossy());
        let new_name = new_name(item, room.saturating_sub(path.chars().count()));
        let room = room.saturating_sub(new_name.chars().count());
        Label {
            path: shorten(&path, room),
            new_name,
            count,
        }
    }
}

fn new_name(item: &Item, room: usize) -> String {
    let Some(name) = item.renamed.as_deref().and_then(Path::file_name) else {
        return String::new();
    };
    let full = format!(" → {}", printable(&name.to_string_lossy()));
    match full.chars().count() <= room {
        true => full,
        false => " →".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_comes_first() {
        let cases = [
            (22, 0, ("a/foo.txt", " → bar.txt", "")),
            (19, 0, ("a/foo.txt", " → bar.txt", "")),
            (18, 0, ("a/foo.txt", " →", "")),
            (22, 12, ("a/foo.txt", " → bar.txt", "12")),
            (21, 12, ("a/foo.txt", " →", "12")),
            (10, 12, ("a/…xt", " →", "12")),
            (0, 12, ("", " →", "12")),
        ];
        for (width, replacements, (path, new_name, count)) in cases {
            let item = Item {
                path: "/x/a/foo.txt".into(),
                replacements,
                renamed: Some("/x/a/bar.txt".into()),
                ..Item::default()
            };
            let want = Label {
                path: path.into(),
                new_name: new_name.into(),
                count: count.into(),
            };
            assert_eq!(Label::new(Path::new("/x"), &item, width), want, "{width}");
        }
    }
}
