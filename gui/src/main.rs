//! sv-gui: search and replace in a folder, looking before leaping.

mod layout;
mod pane;
mod plan;
mod preview;
mod text;
mod window;
mod work;

use std::env;
use std::error::Error;
use std::path::PathBuf;

use wimp::crash::{self, Destination};
use wimp::frontend;

use window::Window;

const APP: &str = "sv-gui";
/// Where crash reports go; without the CI's settings they stay on disk.
const CRASH_REPORTS: Option<Destination> = wimp::crash_destination!();
const WINDOW_SIZE: (u32, u32) = (900, 600);

fn main() -> Result<(), Box<dyn Error>> {
    let about = wimp::about!(APP);
    crash::init(about.name, about.version, CRASH_REPORTS);
    let arg = env::args_os().nth(1);
    if arg.as_ref().is_some_and(|a| a == "--help" || a == "-h") {
        println!("usage: {APP} [--help] [folder]");
        return Ok(());
    }
    let folder = arg.map_or_else(env::current_dir, |arg| Ok(PathBuf::from(arg)))?;
    let folder = folder
        .canonicalize()
        .map_err(|error| format!("{}: {error}", folder.display()))?;
    if !folder.is_dir() {
        return Err(format!("{}: not a folder", folder.display()).into());
    }
    let clipboard = frontend::system_clipboard();
    let window = Window::new(folder, clipboard, frontend::wake);
    frontend::run(APP, WINDOW_SIZE, vec![window])
}
