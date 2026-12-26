//! Search and replace that can keep the naming style of what it
//! replaces, after the `:Subvert` command of Tim Pope's vim-abolish.
//!
//! ```
//! use replace::{Matching, Replacer, apply};
//!
//! let replacer = Replacer::new("FooBar", "BarFoo", Matching::Subvert, &[])?;
//! let text = b"foo-bar FOO_BAR fooBar";
//! assert_eq!(apply(text, &replacer.edits(text)), b"bar-foo BAR_FOO barFoo");
//! # Ok::<(), regex::Error>(())
//! ```

pub mod files;
mod name;
mod platform;
pub mod preview;
mod replacer;
mod variants;
pub mod walk;

pub use replacer::{Edit, Matching, Replacer, apply};
