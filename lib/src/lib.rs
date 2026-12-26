//! Search and replace that can keep the naming style of what it
//! replaces, after the `:Subvert` command of Tim Pope's vim-abolish.
//!
//! ```
//! use subvert::{Matching, Replacer, apply};
//!
//! let replacer = Replacer::new("FooBar", "BarFoo", Matching::Subvert, &[])?;
//! let text = b"foo-bar FOO_BAR fooBar";
//! assert_eq!(apply(text, &replacer.edits(text)?), b"bar-foo BAR_FOO barFoo");
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! With a regular expression, `\1` in the new text is what the first
//! group matched:
//!
//! ```
//! use subvert::{Matching, Replacer, apply};
//!
//! let replacer = Replacer::with_regex(r"(\w+)@(\w+)", r"\2: \1", Matching::Exact, &[])?;
//! let text = b"root@kea";
//! assert_eq!(apply(text, &replacer.edits(text)?), b"kea: root");
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! For files there are [`walk`] to find them, [`files`] to read, write and
//! rename them safely, and [`preview`] to show the changes first. The
//! example `folder.rs` puts them together.

pub mod files;
mod name;
mod pattern;
mod platform;
pub mod preview;
mod replacer;
mod template;
mod variants;
pub mod walk;

pub use replacer::{Edit, Matching, Replacer, apply};

/// Compiles and runs the examples in the README.
#[cfg(doctest)]
#[doc = include_str!(concat!("../", env!("CARGO_PKG_README")))]
struct Readme;
