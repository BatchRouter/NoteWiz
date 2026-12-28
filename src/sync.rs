mod blocks;
mod engine;
#[cfg(test)]
mod tests;

use crate::cloud;
pub use crate::cloud::Provider;
use anyhow::{Result, bail};
pub use blocks::generate_key;
use engine::{Remote, digest};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use zeroize::Zeroizing;

pub use engine::original_for_conflict;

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
            engine::synchronize(&root, p, &p, Some((&key, setup)), false, |s| {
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
                    return engine::synchronize(&root, p, &p, None, action == "auto", progress);
                }
                _ => bail!("Unknown action"),
            }
            .map(|s| (s, false))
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
                        result.unwrap_or_else(|e| (format!("{e:#}"), true));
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
