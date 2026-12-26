//! Looking at a replacement before it happens: what subvert-gui and `subvert --tui`
//! have in common. They add the drawing, the keys and the mouse.

pub mod form;
pub mod label;
pub mod plan;
pub mod preview;
mod review;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod text;
mod work;

pub use review::{Review, State};
