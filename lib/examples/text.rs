//! Replacing in text that is in memory: `cargo run -p subvert --example text`

use std::io;

use subvert::{Edit, Matching, Replacer, apply};

fn main() -> io::Result<()> {
    let keep = ["Foo Bar".to_owned()];
    let cases = [
        (
            "naming styles, except for one text",
            Replacer::new("foo_bar", "new_name", Matching::Subvert, &keep)?,
            "fooBar FOO_BAR, but not Foo Bar",
        ),
        (
            "smart case",
            Replacer::new("foo", "bar", Matching::SmartCase, &[])?,
            "foo Foo FOO",
        ),
        (
            "groups of a regular expression",
            Replacer::with_regex(r"(\w+)@(\w+)", r"\2: \1", Matching::Exact, &[])?,
            "root@kea slash@taz",
        ),
    ];
    for (name, replacer, text) in &cases {
        println!("{name}\n  {text}\n  {}", replaced(replacer, text)?);
    }
    only_the_long_ones()
}

fn replaced(replacer: &Replacer, text: &str) -> io::Result<String> {
    let edits = replacer.edits(text.as_bytes())?;
    Ok(applied(text, &edits))
}

fn applied(text: &str, edits: &[Edit]) -> String {
    String::from_utf8_lossy(&apply(text.as_bytes(), edits)).into_owned()
}

/// Edits are just ranges with new text: leave out or change what you like
/// before you apply them.
fn only_the_long_ones() -> io::Result<()> {
    let text = "7 1234 42 98765";
    let mut edits =
        Replacer::with_regex(r"\d+", "<number>", Matching::Exact, &[])?.edits(text.as_bytes())?;
    edits.retain(|edit| edit.range.len() > 2);
    println!(
        "only some of the edits\n  {text}\n  {}",
        applied(text, &edits)
    );
    Ok(())
}
