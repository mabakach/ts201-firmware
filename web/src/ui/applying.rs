//! Making the system follow a change. Restarting the services takes a while on
//! the device: the page waits only briefly, then says so and looks again.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

use crate::i18n::{t, Msg};

/// The warnings, or what went wrong.
pub type Outcome = Result<Vec<Msg>, Msg>;

#[derive(Default)]
pub struct Applying {
    running: Option<Receiver<Outcome>>,
    /// Of the last one that took longer than a page waits.
    outcome: Option<Outcome>,
    /// The page the change was made on.
    back: &'static str,
    /// How many were started.
    pub started: u32,
}

impl Applying {
    pub fn busy(&mut self) -> bool {
        if let Some(running) = &self.running {
            match running.try_recv() {
                Ok(outcome) => self.outcome = Some(outcome),
                Err(TryRecvError::Disconnected) => self.outcome = Some(Err(Msg::raw("aborted"))),
                Err(TryRecvError::Empty) => return true,
            }
            self.running = None;
        }
        false
    }

    /// Run `work`, and give its outcome if it comes within `wait`.
    pub fn start(
        &mut self,
        wait: Duration,
        work: impl FnOnce() -> Outcome + Send + 'static,
    ) -> Option<Outcome> {
        let (send, receiver) = channel();
        std::thread::spawn(move || {
            let _ = send.send(work());
        });
        self.started += 1;
        self.outcome = None;
        match receiver.recv_timeout(wait) {
            Ok(outcome) => Some(outcome),
            Err(_) => {
                self.running = Some(receiver);
                None
            }
        }
    }

    pub fn came_from(&mut self, back: &'static str) {
        self.back = back;
    }

    /// The page that stands for a change until it is done, and after.
    pub fn response(&mut self) -> super::Response {
        let busy = self.busy();
        let mut body = if busy {
            format!("<p>{}</p>\n<p><a href=\"/applying\">{}</a></p>\n", t("k.apply.running"), t("k.form.reload"))
        } else {
            match &self.outcome {
                Some(Ok(warnings)) => {
                    let list: String = warnings.iter().map(|w| format!("<li>{}</li>", w.html())).collect();
                    format!("<p>{}</p>\n<ul>{list}</ul>\n", t("k.common.saved"))
                }
                Some(Err(message)) => super::html::message(message),
                None => String::new(),
            }
        };
        let back = if self.back.is_empty() { "/" } else { self.back };
        body.push_str(&format!("<p><a href=\"{back}\">{}</a></p>", t("k.common.back")));
        let mut response = super::page(200, &t("k.apply.title"), &body);
        if busy {
            response.headers.push(("Refresh", "2; url=/applying".into()));
        }
        response
    }
}
