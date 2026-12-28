//! Quitting. If something would be lost, the window asks first.

use crate::{app::App, util::lock};
use serde::Serialize;
use std::{
    ops::Range,
    sync::Mutex,
    time::{Duration, Instant},
};

/// Whoever wants to quit again after this time got no answer from the window, so it is not asked again.
const INSISTS: Range<Duration> = Duration::from_secs(2)..Duration::from_secs(60);

/// When the window was asked last.
#[derive(Default)]
pub struct Leaving(Mutex<Option<Instant>>);

impl Leaving {
    /// Notes the question. False if it was asked already, and the user means it.
    fn ask(&self, now: Instant) -> bool {
        let mut asked = lock(&self.0);
        let insists = asked.is_some_and(|at| INSISTS.contains(&(now - at)));
        *asked = (!insists).then_some(now);
        !insists
    }

    /// The user goes on, so the next time is a new question.
    pub fn answered(&self) {
        lock(&self.0).take();
    }

    fn is_open(&self, now: Instant) -> bool {
        lock(&self.0).is_some_and(|at| now - at < INSISTS.end)
    }
}

/// What quitting would lose.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Loss {
    /// Videos and downloads that are not finished.
    making: usize,
    /// The open project cannot be saved.
    unsaved: bool,
}

impl App {
    pub fn loss(&self) -> Option<Loss> {
        let loss = Loss {
            making: self.jobs.unfinished(),
            unsaved: self.save_project().is_err(),
        };
        (loss.making > 0 || loss.unsaved).then_some(loss)
    }

    /// The user wants to quit.
    pub fn leave(&self) {
        match self.loss() {
            Some(loss) if self.leaving.ask(Instant::now()) => {
                self.show_window();
                self.tell_window("leaving", || loss);
            }
            _ => self.handle.exit(0),
        }
    }

    /// For a window that was only opened to be asked.
    pub fn open_question(&self) -> Option<Loss> {
        let is_open = self.leaving.is_open(Instant::now());
        self.loss().filter(|_| is_open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_insists_is_not_asked_again() {
        let leaving = Leaving::default();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        assert!(!leaving.is_open(start));
        assert!(leaving.ask(start) && leaving.is_open(after(1)));
        // A double click is no answer.
        assert!(leaving.ask(after(1)));
        assert!(!leaving.ask(after(5)));
        assert!(leaving.ask(after(6)));
        assert!(!leaving.is_open(after(70)) && leaving.ask(after(70)));
        // Somebody who said no is asked again, because something else may be lost by then.
        leaving.answered();
        assert!(!leaving.is_open(after(75)) && leaving.ask(after(75)));
    }
}
