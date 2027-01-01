//! A question that may take long. It runs in its own thread; whoever asks
//! waits only briefly, and finds the answer on a later request.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// An answer nobody came back for is forgotten.
const KEPT: Duration = Duration::from_secs(30);

pub struct Question<T> {
    /// The unanswered question and when it was asked.
    pending: Option<(Receiver<T>, Instant)>,
    /// The pending answer tells of a time that no longer counts.
    stale: bool,
    answer: Option<(T, Instant)>,
}

impl<T> Default for Question<T> {
    fn default() -> Question<T> {
        Question { pending: None, stale: false, answer: None }
    }
}

impl<T: Send + 'static> Question<T> {
    /// The answer on hand, or a new one if it comes within `wait`; otherwise
    /// since when the disks have been asked. No second question starts while
    /// one is unanswered.
    pub fn ask(
        &mut self,
        wait: Duration,
        question: impl FnOnce() -> T + Send + 'static,
    ) -> Result<&T, Instant> {
        if let Some((receiver, _)) = &self.pending {
            match receiver.try_recv() {
                Ok(answer) => {
                    if !std::mem::take(&mut self.stale) {
                        self.answer = Some((answer, Instant::now()));
                    }
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => self.pending = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.answer.as_ref().is_some_and(|(_, at)| at.elapsed() > KEPT) {
            self.answer = None;
        }
        if self.answer.is_none() {
            let (receiver, asked) = match self.pending.take() {
                Some(pending) => pending,
                None => {
                    let (send, receiver) = channel();
                    std::thread::spawn(move || {
                        let _ = send.send(question());
                    });
                    self.stale = false;
                    // Only a new question is waited for.
                    if let Ok(answer) = receiver.recv_timeout(wait) {
                        self.answer = Some((answer, Instant::now()));
                    }
                    (receiver, Instant::now())
                }
            };
            if self.answer.is_none() {
                self.pending = Some((receiver, asked));
                return Err(asked);
            }
        }
        match &self.answer {
            Some((answer, _)) => Ok(answer),
            None => unreachable!("answered above"),
        }
    }

    /// The answer is used up: the next one to ask gets a new one.
    pub fn take(&mut self) -> Option<T> {
        self.answer.take().map(|(answer, _)| answer)
    }

    /// Only an answer to come counts from here on.
    pub fn forget(&mut self) {
        self.stale = self.pending.is_some();
        self.answer = None;
    }
}
