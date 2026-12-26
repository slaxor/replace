//! Searching and replacing in the background.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use replace::walk::walk;

use crate::plan::{Item, Job, Outcome, carry_out, plan};

/// How long typing has to pause before a search starts.
const PAUSE: Duration = Duration::from_millis(250);
/// How often a search tells what it found.
const REPORT: Duration = Duration::from_millis(100);

/// What a thread has to tell.
#[derive(Debug, PartialEq, Eq)]
pub enum News {
    /// More items, and how many files and folders were looked at so far.
    Found { items: Vec<Item>, looked_at: usize },
    /// The search is through.
    Searched,
    /// The replacement is through.
    Replaced(Outcome),
    /// The job itself is wrong, a pattern say.
    Failed(String),
}

/// A running thread. It stops searching when this is dropped; a
/// replacement always runs to its end.
pub struct Work {
    news: Receiver<News>,
    unwanted: Arc<AtomicBool>,
}

impl Work {
    /// Looks for what `job` would change. `wake` is called when there is news.
    pub fn search(job: Job, wake: fn()) -> Work {
        Work::start(wake, move |reporter, unwanted| {
            thread::sleep(PAUSE);
            if !unwanted.load(Ordering::Relaxed) {
                search(&job, reporter, unwanted);
            }
        })
    }

    /// Carries out `items`.
    pub fn replace(job: Job, items: Vec<Item>, wake: fn()) -> Work {
        Work::start(wake, move |reporter, _| {
            reporter.tell(match carry_out(&job, &items) {
                Ok(outcome) => News::Replaced(outcome),
                Err(error) => News::Failed(error.to_string()),
            });
        })
    }

    fn start(wake: fn(), run: impl FnOnce(&Reporter, &AtomicBool) + Send + 'static) -> Work {
        let (sender, news) = channel();
        let unwanted = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&unwanted);
        thread::spawn(move || run(&Reporter { sender, wake }, &stop));
        Work { news, unwanted }
    }

    /// The news since the last call.
    pub fn news(&self) -> Vec<News> {
        self.news.try_iter().collect()
    }

    /// All news until the thread ends.
    #[cfg(test)]
    pub fn all_news(&self) -> Vec<News> {
        self.news.iter().collect()
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.unwanted.store(true, Ordering::Relaxed);
    }
}

struct Reporter {
    sender: Sender<News>,
    wake: fn(),
}

impl Reporter {
    /// Sends `news`. If the window is gone, nobody wants to know.
    fn tell(&self, news: News) {
        if self.sender.send(news).is_ok() {
            (self.wake)();
        }
    }
}

fn search(job: &Job, reporter: &Reporter, unwanted: &AtomicBool) {
    let replacer = match job.replacer() {
        Ok(replacer) => replacer,
        Err(error) => return reporter.tell(News::Failed(error.to_string())),
    };
    let entries = match walk(std::slice::from_ref(&job.folder), &job.filter()) {
        Ok(entries) => entries,
        Err(error) => return reporter.tell(News::Failed(error.to_string())),
    };
    let mut items = Vec::new();
    let mut looked_at = 0;
    let mut told = Instant::now();
    for entry in entries {
        if unwanted.load(Ordering::Relaxed) {
            return;
        }
        looked_at += 1;
        items.extend(match entry {
            Ok(entry) => plan(job, &replacer, &entry),
            Err(error) => Some(Item::broken(&job.folder, error.to_string())),
        });
        if told.elapsed() > REPORT {
            let items = std::mem::take(&mut items);
            reporter.tell(News::Found { items, looked_at });
            told = Instant::now();
        }
    }
    reporter.tell(News::Found { items, looked_at });
    reporter.tell(News::Searched);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::tests::folder;

    fn job(folder: &std::path::Path) -> Job {
        Job {
            folder: folder.to_path_buf(),
            old: "foo".into(),
            new: "bar".into(),
            ..Job::default()
        }
    }

    #[test]
    fn a_search_finds_and_ends() {
        let dir = folder(&[("a", "foo"), ("b", "")]);
        let news = Work::search(job(dir.path()), || {}).all_news();
        let [News::Found { items, looked_at }, News::Searched] = &news[..] else {
            panic!("{news:?}");
        };
        assert_eq!((items.len(), *looked_at), (1, 3));
    }

    #[test]
    fn a_bad_pattern_is_told() {
        let dir = folder(&[]);
        let job = Job {
            exclude: vec!["[z-a]".into()],
            ..job(dir.path())
        };
        let news = Work::search(job, || {}).all_news();
        assert!(matches!(&news[..], [News::Failed(_)]), "{news:?}");
    }
}
