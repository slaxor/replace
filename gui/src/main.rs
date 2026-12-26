//! subvert-gui: search and replace in a folder, looking before leaping.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod layout;
mod pane;
mod window;

use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

use subvert_review::form;
use wimp::crash::{self, Destination};
use wimp::{frontend, store};

use window::Window;

const APP: &str = "subvert-gui";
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
    let folder = start_folder(arg)?;
    let clipboard = frontend::system_clipboard();
    let window = Window::new(folder, clipboard, frontend::wake);
    frontend::run(APP, WINDOW_SIZE, vec![window])
}

/// The folder in `arg`, else where the program was started. On Windows
/// that is the program's own folder, so there it is the user's.
fn start_folder(arg: Option<OsString>) -> Result<PathBuf, Box<dyn Error>> {
    let folder = match (arg, store::home()) {
        (Some(arg), _) => PathBuf::from(arg),
        (None, Some(home)) if cfg!(windows) => home,
        (None, _) => env::current_dir()?,
    };
    form::folder(&folder).map_err(|error| format!("{}: {error}", folder.display()).into())
}
