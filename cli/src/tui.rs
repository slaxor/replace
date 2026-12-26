//! `subvert --tui`: the whole job on one screen, looked at before it is done.

mod draw;
mod screen;
#[cfg(test)]
mod tests;

use std::error::Error;
use std::io::{self, IsTerminal};
use std::time::Duration;

use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event};
use ratatui::crossterm::execute;
use ratatui::{DefaultTerminal, Frame};
use subvert_review::plan::Outcome;

use crate::args::Args;
use screen::Screen;

/// How often to look for news while a thread is at work.
const TICK: Duration = Duration::from_millis(50);

/// Shows the screen until the user is done, and returns what came of
/// each replacement.
pub fn run(args: &Args) -> Result<Vec<Outcome>, Box<dyn Error>> {
    if !io::stdout().is_terminal() {
        return Err("--tui needs a terminal".into());
    }
    let mut screen = Screen::new(args)?;
    let mut terminal = ratatui::try_init()?;
    let shown = show(&mut terminal, &mut screen);
    ratatui::try_restore()?;
    shown?;
    Ok(screen.into_outcomes())
}

/// Pasted text comes as such, so that a line end in it is not Return.
fn show(terminal: &mut DefaultTerminal, screen: &mut Screen) -> io::Result<()> {
    execute!(io::stdout(), EnableBracketedPaste)?;
    let shown = event_loop(terminal, screen);
    execute!(io::stdout(), DisableBracketedPaste)?;
    shown
}

fn event_loop(terminal: &mut DefaultTerminal, screen: &mut Screen) -> io::Result<()> {
    while !screen.is_closed() {
        terminal.draw(|frame: &mut Frame| screen.draw(frame))?;
        if let Some(event) = next_event(screen.is_busy())? {
            screen.handle(&event);
        }
        screen.hear();
    }
    Ok(())
}

/// The next event. While `busy` there may be none for a while.
fn next_event(busy: bool) -> io::Result<Option<Event>> {
    match busy && !event::poll(TICK)? {
        true => Ok(None),
        false => event::read().map(Some),
    }
}
