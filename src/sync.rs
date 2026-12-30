mod blocks;
mod engine;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::sample_review;

use crate::cloud;
pub use crate::cloud::Provider;
use anyhow::{Result, bail};
pub use blocks::generate_key;
use engine::{Remote, digest};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use zeroize::Zeroizing;

use engine::Mode;
pub use engine::{RemovalReview, original_for_conflict};

#[derive(Clone, Copy, PartialEq)]
pub enum Setup {
    Existing,
    New,
}

enum Event {
    Status(String),
    Done(Result<(String, bool)>),
}
#[derive(Default)]
pub struct Sync {
    pub success: bool,
    pub reload: bool,
    pub status: String,
    pub review: Option<RemovalReview>,
    pub reviewed: bool,
    rx: Option<Receiver<Event>>,
}

impl Sync {
    pub fn locked(&self) -> bool {
        // A sync reads a saved snapshot and uses expected-content writes on apply.
        // The editor can keep accepting changes while the worker is in flight.
        false
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    fn run(
        &mut self,
        p: Provider,
        worker: impl FnOnce(&Sender<Event>) -> Result<(String, bool)> + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.review = None;
        self.reviewed = false;
        self.success = false;
        self.reload = false;
        self.status = format!("Connecting to {p:?}…");
        std::thread::spawn(move || {
            let result = worker(&tx);
            let _ = tx.send(Event::Done(result));
        });
    }

    fn account(
        &mut self,
        p: Provider,
        worker: impl FnOnce(&Sender<Event>) -> Result<String> + Send + 'static,
    ) {
        self.run(p, move |tx| worker(tx).map(|s| (s, false)));
    }

    pub fn configure(&mut self, p: Provider, id: String, secret: String) {
        let secret = Zeroizing::new(secret);
        self.account(p, move |_| {
            cloud::save_client(p, &id, &secret)?;
            Ok(format!("Saved {p:?} sign-in settings."))
        });
    }

    pub fn token(&mut self, token: String) {
        let token = Zeroizing::new(token);
        self.account(Provider::Github, move |_| {
            cloud::login_token(&token)?;
            Ok("Connected to GitHub. Unlock encrypted sync to merge notes.".into())
        });
    }

    pub fn unlock(&mut self, root: &Path, p: Provider, recovery_key: &str, setup: Setup) {
        let key = Zeroizing::new(recovery_key.trim().to_owned());
        let root = root.to_path_buf();
        self.run(p, move |tx| {
            engine::synchronize(&root, p, &p, Some((&key, setup)), Mode::Manual, |s| {
                let _ = tx.send(Event::Status(s));
            })
        });
    }

    pub fn start(&mut self, root: &Path, p: Provider, action: &str) {
        let root = root.to_path_buf();
        let action = action.to_owned();
        self.run(p, move |tx| {
            let progress = |s| {
                let _ = tx.send(Event::Status(s));
            };
            match action.as_str() {
                "login" => cloud::login(p, progress)
                    .map(|_| format!("Connected to {p:?}. Unlock encrypted sync to merge notes.")),
                "gh" => cloud::login_gh().map(|_| {
                    "Connected to GitHub CLI. Unlock encrypted sync to merge notes.".into()
                }),
                "logout" => {
                    cloud::logout(p).map(|_| format!("Signed out of {p:?} on this device."))
                }
                "sync" | "auto" => {
                    let mode = if action == "auto" {
                        Mode::Automatic
                    } else {
                        Mode::Manual
                    };
                    return engine::synchronize(&root, p, &p, None, mode, progress);
                }
                _ => bail!("Unknown action"),
            }
            .map(|s| (s, false))
        });
    }

    pub fn confirm_removals(&mut self, root: &Path, p: Provider) {
        if self.busy()
            || !self.reviewed
            || self
                .review
                .as_ref()
                .is_none_or(|review| review.provider != p)
        {
            return;
        }
        let Some(review) = self.review.take() else {
            return;
        };
        let root = root.to_path_buf();
        self.run(p, move |tx| {
            engine::synchronize(&root, p, &p, None, Mode::Approved(&review), |s| {
                let _ = tx.send(Event::Status(s));
            })
        });
    }

    /// True exactly once for each completed operation, including failed attempts.
    pub fn poll(&mut self) -> bool {
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Event::Status(s)) => self.status = s,
                Ok(Event::Done(result)) => {
                    self.success = result.is_ok();
                    (self.status, self.reload) =
                        result.unwrap_or_else(|e| match e.downcast::<RemovalReview>() {
                            Ok(review) => {
                                let status = review.to_string();
                                self.review = Some(review);
                                (status, false)
                            }
                            Err(e) => (format!("{e:#}"), true),
                        });
                    self.rx = None;
                    return true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.rx = None;
                    self.success = false;
                    self.reload = true;
                    self.status = "Connection interrupted. Check notes before retrying.".into();
                    return true;
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        false
    }
}
