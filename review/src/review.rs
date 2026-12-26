//! The way from a job to replaced text.

use std::path::PathBuf;

use crate::plan::{Item, Job, Outcome};
use crate::preview::{self, Ink, Row};
use crate::work::{News, Work};

/// How far a [`Review`] has come.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Nothing to replace yet.
    #[default]
    Idle,
    /// Items keep coming.
    Searching,
    /// The items are all that would change.
    Ready,
    Replacing,
    Done(Outcome),
}

/// What a job would change, one item of it in detail, and doing it.
pub struct Review {
    wake: fn(),
    job: Job,
    state: State,
    work: Option<Work>,
    items: Vec<Item>,
    looked_at: usize,
    selected: Option<usize>,
    /// The item selected before the search started anew.
    wanted: Option<PathBuf>,
    preview: Vec<Row>,
    /// What the user should know, a mistake mostly.
    pub message: Option<String>,
}

impl Review {
    /// `wake` is called, from another thread, when [`Review::hear`] has
    /// something to hear.
    pub fn new(wake: fn()) -> Review {
        Review {
            wake,
            job: Job::default(),
            state: State::default(),
            work: None,
            items: Vec::new(),
            looked_at: 0,
            selected: None,
            wanted: None,
            preview: Vec::new(),
            message: None,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether a thread is at work that will have news.
    pub fn is_busy(&self) -> bool {
        matches!(self.state, State::Searching | State::Replacing)
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn selected_item(&self) -> Option<&Item> {
        self.items.get(self.selected?)
    }

    /// What happens to the selected item, or went wrong at the end.
    pub fn preview(&self) -> &[Row] {
        &self.preview
    }

    /// Searches for what `job` would change, if it has something to replace.
    pub fn start(&mut self, job: Job) {
        if let Some(item) = self.selected_item() {
            self.wanted = Some(item.path.clone());
        }
        self.items.clear();
        self.looked_at = 0;
        self.job = job;
        self.select(None);
        if self.job.old.is_empty() {
            self.state = State::Idle;
            self.work = None;
        } else {
            self.state = State::Searching;
            self.work = Some(Work::search(self.job.clone(), self.wake));
        }
    }

    /// Selects an item and works out its preview.
    pub fn select(&mut self, row: Option<usize>) {
        self.selected = row;
        self.preview = match (self.selected_item(), self.job.replacer()) {
            (Some(item), Ok(replacer)) => preview::rows(&replacer, item),
            _ => Vec::new(),
        };
    }

    /// Takes in what the thread at work found. Whether it was anything.
    pub fn hear(&mut self) -> bool {
        let news = self.work.as_ref().map(Work::news).unwrap_or_default();
        self.take(news)
    }

    /// Like [`Review::hear`], but waits until the thread is through.
    pub fn wait(&mut self) -> bool {
        let news = self.work.as_ref().map(Work::all_news).unwrap_or_default();
        self.take(news)
    }

    fn take(&mut self, news: Vec<News>) -> bool {
        let any = !news.is_empty();
        news.into_iter().for_each(|news| self.learn(news));
        any
    }

    fn learn(&mut self, news: News) {
        match news {
            News::Found { items, looked_at } => {
                self.items.extend(items);
                self.looked_at = looked_at;
                self.select_wanted();
            }
            News::Searched => {
                self.state = State::Ready;
                if self.selected.is_none() && !self.items.is_empty() {
                    self.select(Some(0));
                }
            }
            News::Replaced(outcome) => self.finish(outcome),
            News::Failed(reason) => {
                self.state = State::Ready;
                self.message = Some(reason);
            }
        }
    }

    fn select_wanted(&mut self) {
        if self.selected.is_some() || self.wanted.is_none() {
            return;
        }
        let wanted = self.wanted.as_deref();
        let is_wanted = |item: &Item| Some(item.path.as_path()) == wanted;
        let row = self.items.iter().position(is_wanted);
        if row.is_some() {
            self.select(row);
        }
    }

    fn finish(&mut self, outcome: Outcome) {
        self.wanted = None;
        self.preview = outcome
            .problems
            .iter()
            .map(|problem| Row::plain(problem, Ink::Problem))
            .collect();
        self.state = State::Done(outcome);
    }

    /// What to ask before [`Review::replace`], or why there is nothing to.
    pub fn question(&self) -> Result<String, &'static str> {
        let expected = Outcome::expected(&self.items);
        match self.state {
            State::Ready if !expected.is_nothing() => {
                let left = match self.problems() {
                    0 => String::new(),
                    n => format!(" {} left alone.", count(n, "problem")),
                };
                Ok(format!("{}?{left} There is no undo.", summary(&expected)))
            }
            State::Idle => Err("First say what to replace, under Old"),
            State::Searching => Err("Still searching"),
            State::Replacing => Err("Already at it"),
            State::Ready | State::Done(_) => Err("There is nothing to replace"),
        }
    }

    /// Does what the items say.
    pub fn replace(&mut self) {
        let items = std::mem::take(&mut self.items);
        self.select(None);
        self.state = State::Replacing;
        self.work = Some(Work::replace(self.job.clone(), items, self.wake));
    }

    /// How things stand.
    pub fn status(&self) -> String {
        let expected = summary(&Outcome::expected(&self.items));
        let looked_at = self.looked_at;
        let problems = and_problems(self.problems());
        match &self.state {
            State::Idle => "Pick a folder, then say what to replace".into(),
            State::Searching => format!("Searching: {expected}{problems}, {looked_at} looked at"),
            State::Ready if self.items.is_empty() => {
                format!("Nothing to replace, {looked_at} looked at")
            }
            State::Ready => format!("{expected}{problems}, {looked_at} looked at"),
            State::Replacing => "Replacing".into(),
            State::Done(outcome) => {
                let problems = and_problems(outcome.problems.len());
                format!("Done: {}{problems}", summary(outcome))
            }
        }
    }

    /// How many items will be left alone.
    fn problems(&self) -> usize {
        self.items.iter().filter(|i| i.problem.is_some()).count()
    }
}

/// `outcome` in words.
fn summary(outcome: &Outcome) -> String {
    let replaced = format!(
        "{} in {}",
        count(outcome.replacements, "replacement"),
        count(outcome.files, "file")
    );
    match outcome.renamed {
        0 => replaced,
        n => format!("{replaced}, {}", count(n, "new name")),
    }
}

fn and_problems(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {}", count(n, "problem")),
    }
}

fn count(n: usize, noun: &str) -> String {
    let ending = if n == 1 { "" } else { "s" };
    format!("{n} {noun}{ending}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::folder;
    use std::fs;
    use std::path::Path;

    fn job(folder: &Path, new: &str) -> Job {
        Job {
            folder: folder.to_path_buf(),
            old: "foo".into(),
            new: new.into(),
            ..Job::default()
        }
    }

    #[test]
    fn from_a_job_to_replaced_text() {
        let dir = folder(&[("a.txt", "foo"), ("b.txt", "foo foo")]);
        let mut review = Review::new(|| {});
        assert_eq!(
            review.question(),
            Err("First say what to replace, under Old")
        );
        review.start(job(dir.path(), "bar"));
        assert_eq!(review.question(), Err("Still searching"));
        review.wait();
        assert_eq!(review.status(), "3 replacements in 2 files, 3 looked at");
        let question = "3 replacements in 2 files? There is no undo.";
        assert_eq!(review.question(), Ok(question.to_owned()));

        review.replace();
        assert_eq!(review.question(), Err("Already at it"));
        review.wait();
        assert_eq!(review.status(), "Done: 3 replacements in 2 files");
        let got = fs::read_to_string(dir.path().join("b.txt")).expect("the file");
        assert_eq!(got, "bar bar");
    }

    #[test]
    fn the_selection_survives_a_new_search() {
        let dir = folder(&[("a.txt", "foo"), ("b.txt", "foo")]);
        let mut review = Review::new(|| {});
        review.start(job(dir.path(), "bar"));
        review.wait();
        assert_eq!(review.selected(), Some(0));
        review.select(Some(1));
        review.start(job(dir.path(), "x"));
        assert_eq!(review.selected(), None);
        review.wait();
        assert_eq!(review.selected(), Some(1));
    }
}
