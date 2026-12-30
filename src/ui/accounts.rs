use super::*;

use crate::sync::Setup;
use std::sync::mpsc;
use wiz_ui::{Button as Action, Icon as Glyph, Row, settings::settings_card};

#[derive(Clone, Copy, PartialEq, Default)]
enum Method {
    #[default]
    Token,
    Browser,
    Cli,
}
#[derive(Clone, Copy)]
struct LocalState {
    signed_in: bool,
    browser_ready: bool,
}
type Probe = Result<LocalState, String>;

#[derive(Default)]
struct Connection {
    reply: Option<mpsc::Receiver<Probe>>,
    state: Option<Probe>,
}

impl Connection {
    fn check(&mut self, ctx: &egui::Context, p: Provider) {
        if let Some(rx) = &self.reply {
            match rx.try_recv() {
                Ok(state) => self.state = Some(state),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.state = Some(Err("Account check interrupted.".into()))
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
            }
            self.reply = None;
        }
        if self.state.is_some() {
            return;
        }
        if cfg!(test) || (cfg!(debug_assertions) && std::env::var_os("NOTEWIZ_PREVIEW").is_some()) {
            self.state = Some(Ok(LocalState {
                signed_in: false,
                browser_ready: false,
            }));
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.reply = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let state = crate::cloud::connection(p)
                .map(|(signed_in, browser_ready)| LocalState {
                    signed_in,
                    browser_ready,
                })
                .map_err(|e| format!("Unlock your device credential store and retry. {e}"));
            let _ = tx.send(state);
            ctx.request_repaint();
        });
    }
}

fn action(ui: &mut Ui, button: Action<'_>, id: &str) -> bool {
    let response = ui.add(button);
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(id), response.rect));
    let _ = id;
    response.clicked()
}

fn muted(ui: &mut Ui, label: &str) {
    ui.label(
        RichText::new(label)
            .color(wiz_ui::palette(ui.ctx()).muted)
            .small(),
    );
}

fn input(ui: &mut Ui, label: &str, value: &mut String, password: bool) {
    ui.label(label);
    ui.add(
        egui::TextEdit::singleline(value)
            .password(password)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(10, 7)),
    );
}

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use zeroize::Zeroize;

#[derive(Default, Serialize, Deserialize)]
struct Schedule {
    // Opt-in belongs to this device, never to a downloaded or copied vault.
    provider: Option<String>,
    last: Option<String>,
    enabled: bool,
}
fn name(p: Provider) -> &'static str {
    match p {
        Provider::Github => "GitHub",
        Provider::Google => "Google Drive",
    }
}
impl Schedule {
    fn provider(&self) -> Option<Provider> {
        match self.provider.as_deref() {
            Some("Google Drive") => Some(Provider::Google),
            Some("GitHub") => Some(Provider::Github),
            _ => None,
        }
    }
    fn save(&self, path: Option<&Path>) -> anyhow::Result<()> {
        let file = path.ok_or_else(|| anyhow::anyhow!("No local configuration folder"))?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        wiz_base::save::replace(file, &serde_json::to_vec(self)?)?;
        Ok(())
    }
}
#[derive(Default)]
struct Fields {
    id: String,
    secret: String,
    token: String,
    key: String,
    creating: bool,
    recorded: bool,
    reveal: bool,
    copied: bool,
}
impl Drop for Fields {
    fn drop(&mut self) {
        self.secret.zeroize();
        self.token.zeroize();
        self.key.zeroize();
    }
}

pub(super) struct Accounts {
    schedule: Schedule,
    file: Option<PathBuf>,
    selected: Provider,
    fields: Fields,
    running: Option<Provider>,
    due: Instant,
    failures: u32,
    pending: bool,
    signing_out: Option<Provider>,
    connection: Connection,
    method: Method,
    manual: bool,
    message: Option<String>,
    schedule_error: Option<String>,
}
impl Accounts {
    #[cfg(debug_assertions)]
    pub(super) fn preview_github(&mut self) {
        self.selected = Provider::Github;
        self.connection = Connection::default();
    }
    pub(super) fn load(root: &Path) -> Self {
        let file = root
            .canonicalize()
            .ok()
            .and_then(|path| {
                let hash = Sha256::digest(path.as_os_str().as_encoded_bytes());
                Some(theme_file()?.with_file_name(format!("sync-{hash:x}.json")))
            })
            .filter(|_| !cfg!(test));
        let schedule: Schedule = file
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            selected: schedule.provider().unwrap_or(Provider::Google),
            schedule,
            file,
            fields: Fields::default(),
            running: None,
            due: Instant::now() + Duration::from_secs(30),
            failures: 0,
            pending: false,
            signing_out: None,
            connection: Connection::default(),
            method: Method::Token,
            manual: false,
            message: None,
            schedule_error: None,
        }
    }
    pub(super) fn changed(&mut self) {
        self.pending = true;
        if self.failures == 0 {
            self.due = self.due.min(Instant::now() + Duration::from_secs(15));
        }
    }
    fn begin(&mut self, p: Provider) {
        self.running = Some(p);
        self.pending = false;
    }
    fn finish(&mut self, success: bool) {
        let Some(p) = self.running.take() else { return };
        if success {
            if self.schedule.provider() != Some(p) {
                self.schedule.enabled = false;
            }
            self.schedule.provider = Some(name(p).into());
            self.schedule.last = Some(jiff::Zoned::now().strftime("%Y-%m-%d %H:%M").to_string());
            self.failures = 0;
        } else {
            self.pending = true;
            self.failures = self.failures.saturating_add(1);
        }
        let delay = if success && self.pending {
            15
        } else {
            60u64 << self.failures.min(4)
        };
        self.due = Instant::now() + Duration::from_secs(delay);
    }
}
impl Desk {
    fn persist_schedule(&mut self) -> bool {
        if let Err(e) = self.account.schedule.save(self.account.file.as_deref()) {
            self.account.schedule.enabled = false;
            self.account.schedule_error = Some(format!(
                "Could not save sync preferences. Automatic sync is off for this session. Check folder permissions and retry. {e}"
            ));
            return false;
        }
        self.account.schedule_error = None;
        true
    }
    fn stop_auto(&mut self) -> bool {
        if self.account.schedule.enabled || self.account.schedule_error.is_some() {
            self.account.schedule.enabled = false;
            return self.persist_schedule();
        }
        true
    }
    fn prepare_sync(&mut self, p: Provider) -> bool {
        if self.sync.busy() || !self.flush() {
            return false;
        }
        // A transfer can fail after applying some files. Disable the previous
        // destination on disk before any of those files can enter this vault.
        if self.account.schedule.provider() != Some(p) && !self.stop_auto() {
            return false;
        }
        self.account.begin(p);
        true
    }
    pub(super) fn tick_accounts(&mut self, ctx: &egui::Context) {
        if !matches!(
            self.dialog,
            Some(Dialog::Cloud | Dialog::SyncGoogle | Dialog::SyncGithub)
        ) {
            self.sync.reviewed = false;
            self.account.fields = Fields::default();
            self.account.connection = Connection::default();
            self.account.message = None;
            self.account.manual = false;
        }
        let done = self.sync.poll();
        if done && self.account.running.is_none() {
            self.account.connection = Connection::default();
            if self.sync.success {
                self.account.fields = Fields::default();
                self.account.manual = false;
                self.account.message = None;
            }
            let signout = self.account.signing_out.take();
            if self.sync.success
                && signout.is_some_and(|p| self.account.schedule.provider() == Some(p))
            {
                self.account.schedule = Schedule::default();
                self.persist_schedule();
            }
        }
        if done && self.account.running.is_some() {
            self.account.finish(self.sync.success);
            if self.sync.success {
                self.persist_schedule();
            }
            // Flush against the original disk version. Never replace a dirty editor on conflict.
            if self.sync.reload && self.flush() {
                if matches!(
                    self.dialog,
                    Some(Dialog::Recovery | Dialog::Conflicts | Dialog::Rename | Dialog::Trash)
                ) {
                    self.dialog = None;
                }
                self.load(self.root.clone());
            }
        }
        if !self.account.schedule.enabled || self.sync.busy() || self.sync.review.is_some() {
            return;
        }
        let Some(p) = self.account.schedule.provider() else {
            return;
        };
        let wait = self.account.due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
        } else if self.dialog.is_none() && self.dirty.is_none() && self.error.is_none() {
            self.account.begin(p);
            self.sync.start(&self.root, p, "auto");
        } else {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }
    pub(super) fn sync_label(&self) -> String {
        if self.sync.busy() || self.sync.review.is_some() {
            return self.sync.status.clone();
        }
        if let Some(error) = &self.account.schedule_error {
            return error.clone();
        }
        if self.account.schedule.enabled {
            if self.account.failures > 0 {
                return format!("Sync paused · retry scheduled · {}", self.sync.status);
            }
            if self.account.pending || self.dirty.is_some() {
                return "Changes pending · automatic sync".into();
            }
            return format!(
                "Auto · {} · {}",
                self.account
                    .schedule
                    .provider
                    .as_deref()
                    .unwrap_or_default(),
                self.account.schedule.last.as_deref().unwrap_or("Waiting")
            );
        }
        if self.sync.status.is_empty() {
            "Local vault".into()
        } else {
            self.sync.status.clone()
        }
    }
    fn removal_review(&mut self, ui: &mut Ui) {
        let Some(plan) = &self.sync.review else {
            return;
        };
        let p = plan.provider;
        let mut approve = false;
        let mut cancel = false;
        settings_card(
            ui,
            "Review cloud removals",
            Some("Sync paused before publishing changes."),
            |ui| {
                ui.label(format!("{} · {}", name(p), self.root.display()));
                let count = plan.notes.len();
                ui.colored_label(
                    wiz_ui::palette(ui.ctx()).danger,
                    format!(
                        "{count} cloud notes would be deleted. {} have no recent match in Trash.",
                        plan.unexplained
                    ),
                );
                ui.label("A disconnected folder can look like a deletion. Check the drive, subfolders and backup first. Other devices can lose these notes on their next sync.");
                egui::ScrollArea::vertical()
                    .id_salt("cloud-removals")
                    .max_height(155.)
                    .show(ui, |ui| {
                        for title in &plan.notes {
                            // Render untrusted titles as plain text with controls escaped.
                            ui.add(egui::Label::new(format!("{}.md", title.escape_debug())).wrap());
                        }
                    });
                ui.label(
                    "To recover cloud notes, open a fresh empty folder and use the existing key.",
                );
                wiz_ui::checkbox(
                    ui,
                    &mut self.sync.reviewed,
                    "I checked this folder and every listed removal.",
                );
                ui.horizontal_wrapped(|ui| {
                    cancel = action(
                        ui,
                        Action::secondary(Glyph::Back, "Keep cloud notes"),
                        "keep-cloud",
                    );
                    approve = ui
                        .add_enabled_ui(self.sync.reviewed, |ui| {
                            action(
                                ui,
                                Action::secondary(
                                    Glyph::Warning,
                                    "Delete listed cloud notes and sync",
                                ),
                                "approve-removals",
                            )
                        })
                        .inner;
                });
            },
        );
        if cancel {
            self.sync.review = None;
            self.sync.reviewed = false;
            self.sync.status = "Review closed. Check the folder before syncing again.".into();
            self.stop_auto();
        } else if approve && self.sync.reviewed && self.prepare_sync(p) {
            self.sync.confirm_removals(&self.root, p);
        }
    }

    pub(super) fn accounts(&mut self, ui: &mut Ui) {
        if self.sync.review.is_some() {
            self.removal_review(ui);
            return;
        }
        ui.spacing_mut().item_spacing.y = 7.;
        if self.sync.busy() {
            settings_card(ui, "Sync activity", None, |ui| {
                wiz_ui::working(ui, "Sync activity");
                ui.label(&self.sync.status);
                if action(
                    ui,
                    Action::secondary(Glyph::Edit, "Continue writing"),
                    "continue",
                ) {
                    self.dialog = None;
                }
            });
            return;
        }
        self.sync_alerts(ui);
        if wiz_ui::tabs(
            ui,
            "Cloud provider",
            &mut self.account.selected,
            &[
                (Provider::Google, Glyph::Drive, "Google Drive"),
                (Provider::Github, Glyph::Code, "GitHub"),
            ],
        )
        .changed()
        {
            self.account.fields = Fields::default();
            self.account.connection = Connection::default();
            self.account.method = Method::Token;
            self.account.message = None;
            self.account.manual = false;
            self.sync.status.clear();
        }
        let p = self.account.selected;
        self.account.connection.check(ui.ctx(), p);
        ui.add_space(5.);
        if !self.sync.status.is_empty() {
            let color = wiz_ui::palette(ui.ctx());
            ui.colored_label(
                if self.sync.success {
                    color.accent
                } else {
                    color.danger
                },
                &self.sync.status,
            );
        }
        // A locked or missing login must not block a local opt-out.
        if self.account.schedule.enabled
            && self.account.schedule.provider() == Some(p)
            && !matches!(&self.account.connection.state, Some(Ok(info)) if info.signed_in)
            && action(
                ui,
                Action::secondary(Glyph::Power, "Turn off automatic sync"),
                "stop-auto",
            )
        {
            self.stop_auto();
        }
        let Some(state) = self.account.connection.state.clone() else {
            settings_card(ui, "Checking saved sign-in", None, |ui| {
                wiz_ui::working(ui, "Reading account settings");
                muted(ui, "Unlock your system credential store if prompted.");
            });
            return;
        };
        let local = match state {
            Ok(info) => info,
            Err(report) => {
                settings_card(ui, "Account settings unavailable", Some(&report), |ui| {
                    if action(
                        ui,
                        Action::secondary(Glyph::Refresh, "Check again"),
                        "retry",
                    ) {
                        self.account.connection = Connection::default();
                    }
                });
                return;
            }
        };
        if local.signed_in {
            self.connected(ui, p);
        } else {
            self.setup_provider(ui, p, local.browser_ready);
        }
        if self
            .notes
            .iter()
            .any(|note| note.id.starts_with("Conflicts/"))
            && action(
                ui,
                Action::secondary(Glyph::Warning, "Review conflicts"),
                "conflicts",
            )
        {
            self.prompt(Dialog::Conflicts, "");
        }
    }

    fn sync_alerts(&mut self, ui: &mut Ui) {
        let danger = wiz_ui::palette(ui.ctx()).danger;
        if let Some(error) = &self.account.schedule_error {
            ui.colored_label(danger, error);
            if action(
                ui,
                Action::secondary(Glyph::Refresh, "Retry saving preferences"),
                "retry-prefs",
            ) {
                self.persist_schedule();
            }
        }
        if self.dirty.is_some()
            && self.failed_save == self.dirty
            && let Some(error) = &self.error
        {
            ui.colored_label(danger, format!("Could not save the open note. {error}"));
            if action(
                ui,
                Action::quiet(Glyph::Back, "Return to editor"),
                "return-editor",
            ) {
                self.dialog = None;
            }
        }
    }

    fn connected(&mut self, ui: &mut Ui, p: Provider) {
        let synced =
            self.account.schedule.provider() == Some(p) && self.account.schedule.last.is_some();
        let target = if p == Provider::Google {
            "Private Drive app folder"
        } else {
            "Private notewiz-vault repository"
        };
        settings_card(ui, &format!("{} connected", name(p)), None, |ui| {
            Row::new(target)
                .icon(Glyph::Success)
                .line("Signed in on this device")
                .show(ui);
            ui.horizontal_wrapped(|ui| {
                if action(
                    ui,
                    Action::primary(
                        Glyph::Refresh,
                        if synced { "Sync now" } else { "Set up sync" },
                    ),
                    "setup-sync",
                ) {
                    self.account.fields = Fields::default();
                    self.prompt(
                        if p == Provider::Google {
                            Dialog::SyncGoogle
                        } else {
                            Dialog::SyncGithub
                        },
                        "",
                    );
                }
                if action(ui, Action::quiet(Glyph::Power, "Sign out"), "sign-out") {
                    if self.account.schedule.provider() == Some(p) {
                        self.stop_auto();
                    }
                    self.account.fields = Fields::default();
                    self.account.signing_out = Some(p);
                    self.sync.start(&self.root, p, "logout");
                }
            });
        });
        if synced {
            settings_card(ui, "Automatic sync", None, |ui| {
                let last = self.account.schedule.last.as_deref().unwrap_or_default();
                if Row::new("Sync while this vault is open")
                    .icon(Glyph::Refresh)
                    .line(&format!("Last sync · {last}"))
                    .show_with(ui, |ui| {
                        wiz_ui::switch(ui, &mut self.account.schedule.enabled, "Automatic sync")
                    })
                    .inner
                    .changed()
                {
                    self.account.due = Instant::now() + Duration::from_secs(15);
                    self.persist_schedule();
                }
                if self.account.schedule.enabled {
                    muted(
                        ui,
                        "Checks every minute. Missing notes without a recent Trash entry pause sync for review.",
                    );
                }
            });
        } else {
            settings_card(
                ui,
                "Vault encryption",
                Some(
                    "Create a recovery key for your first sync or enter the key from another device. Automatic sync is available after the first transfer.",
                ),
                |ui| {
                    Row::new("Local folder")
                        .icon(Glyph::Folder)
                        .line(&self.root.display().to_string())
                        .show(ui);
                },
            );
        }
    }

    fn setup_provider(&mut self, ui: &mut Ui, p: Provider, configured: bool) {
        let google = p == Provider::Google;
        if !google {
            if wiz_ui::tabs(
                ui,
                "GitHub login method",
                &mut self.account.method,
                &[
                    (Method::Token, Glyph::Lock, "Token"),
                    (Method::Browser, Glyph::Network, "Browser"),
                    (Method::Cli, Glyph::Code, "CLI"),
                ],
            )
            .changed()
            {
                self.account.fields = Fields::default();
                self.account.message = None;
                self.sync.status.clear();
            }
            if self.account.method == Method::Token {
                self.token_setup(ui);
                self.local_info(ui);
                return;
            }
            if self.account.method == Method::Cli {
                settings_card(
                    ui,
                    "Use GitHub CLI",
                    Some(
                        "Connect the active gh account on this computer. Its token may have access to other repositories. NoteWiz copies it to the system credential store.",
                    ),
                    |ui| {
                        ui.label("Run gh auth status to check the account. The first upload can create a private notewiz-vault repository.");
                        if action(
                            ui,
                            Action::primary(Glyph::Link, "Connect GitHub CLI"),
                            "cli",
                        ) {
                            self.sync.start(&self.root, p, "gh");
                        }
                        ui.hyperlink_to("Install GitHub CLI", "https://cli.github.com/");
                    },
                );
                self.local_info(ui);
                return;
            }
        }
        if configured && !self.account.manual {
            settings_card(
                ui,
                &format!("Connect {}", name(p)),
                Some(if google {
                    "Use your private Drive app folder. NoteWiz only requests access to its own data."
                } else {
                    "Install the GitHub App on your private notewiz-vault repository. Enter the code in your browser when prompted."
                }),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if action(
                            ui,
                            Action::primary(Glyph::Link, "Sign in with browser"),
                            "sign-in",
                        ) {
                            self.account.fields = Fields::default();
                            self.sync.start(&self.root, p, "login");
                        }
                        if action(
                            ui,
                            Action::quiet(Glyph::Settings, "Edit setup"),
                            "edit-client",
                        ) {
                            self.account.manual = true;
                        }
                    });
                },
            );
        } else {
            self.browser_setup(ui, p, configured);
        }
        self.local_info(ui);
    }

    fn local_info(&self, ui: &mut Ui) {
        let folder = self.root.file_name().unwrap_or_default().to_string_lossy();
        settings_card(ui, "This vault", None, |ui| {
            Row::new(&folder)
                .icon(Glyph::Folder)
                .line(&self.root.display().to_string())
                .show(ui);
            Row::new("End-to-end encryption")
                .icon(Glyph::Lock)
                .line("Keep the recovery key outside your vault.")
                .show(ui);
        });
    }

    fn token_setup(&mut self, ui: &mut Ui) {
        settings_card(
            ui,
            "Connect GitHub",
            Some("Give NoteWiz access to one private repository with a fine-grained token."),
            |ui| {
                ui.hyperlink_to(
                    "1. Create a private notewiz-vault repository",
                    "https://github.com/new?name=notewiz-vault&visibility=private&readme=true",
                );
                muted(ui, "Use your personal account and include a README.");
                ui.hyperlink_to(
                    "2. Create a fine-grained token",
                    "https://github.com/settings/personal-access-tokens/new",
                );
                muted(
                    ui,
                    "Select only notewiz-vault and grant Contents read and write.",
                );
                ui.add_space(4.);
                input(
                    ui,
                    "Fine-grained token",
                    &mut self.account.fields.token,
                    true,
                );
                ui.horizontal_wrapped(|ui| {
                    let ready = self.account.fields.token.trim().starts_with("github_pat_");
                    if ui
                        .add_enabled(ready, Action::primary(Glyph::Link, "Connect GitHub"))
                        .clicked()
                    {
                        self.sync
                            .token(std::mem::take(&mut self.account.fields.token));
                    }
                    if !ready && !self.account.fields.token.trim().is_empty() {
                        muted(ui, "Use a token starting with github_pat_");
                    }
                });
            },
        );
    }

    fn browser_setup(&mut self, ui: &mut Ui, p: Provider, configured: bool) {
        let google = p == Provider::Google;
        let title = if google {
            "Set up Google Drive"
        } else {
            "Set up a GitHub App"
        };
        let detail = if google {
            "Import a Google desktop client once to enable browser sign-in on this device."
        } else {
            "Enable device flow and grant Contents read and write. Install the app only on your private notewiz-vault repository."
        };
        settings_card(ui, title, Some(detail), |ui| {
            if google {
                ui.hyperlink_to(
                    "1. Enable Drive API",
                    "https://console.cloud.google.com/apis/library/drive.googleapis.com",
                );
                ui.hyperlink_to(
                    "2. Create desktop client",
                    "https://console.cloud.google.com/auth/clients/create",
                );
                muted(
                    ui,
                    "Choose Desktop app and download its JSON file. Use the same project on every device.",
                );
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    if action(
                        ui,
                        Action::primary(Glyph::Open, "Import client JSON…"),
                        "import",
                    ) && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Google OAuth client", &["json"])
                        .pick_file()
                    {
                        match desktop_client(&path) {
                            Ok((id, secret)) => {
                                self.account.fields = Fields::default();
                                self.account.fields.id = id;
                                self.account.fields.secret = secret;
                                self.account.manual = true;
                                self.account.message = Some(
                                    "Imported client details. Save them to enable browser sign-in."
                                        .into(),
                                );
                            }
                            Err(e) => self.account.message = Some(e.to_string()),
                        }
                    }
                    if action(
                        ui,
                        Action::secondary(
                            if self.account.manual {
                                Glyph::ChevronDown
                            } else {
                                Glyph::Edit
                            },
                            if self.account.manual {
                                "Hide details"
                            } else {
                                "Enter manually"
                            },
                        ),
                        "manual",
                    ) {
                        self.account.manual = !self.account.manual;
                        self.account.message = None;
                        self.account.fields = Fields::default();
                    }
                });
            } else {
                ui.hyperlink_to(
                    "Open GitHub App settings",
                    "https://github.com/settings/apps",
                );
            }
            if let Some(message) = &self.account.message {
                ui.label(message);
            }
            if self.account.manual || !google {
                let f = &mut self.account.fields;
                input(ui, "Client ID", &mut f.id, false);
                if google {
                    input(ui, "Desktop client secret", &mut f.secret, true);
                }
                ui.horizontal_wrapped(|ui| {
                    let ready = !f.id.trim().is_empty() && (!google || !f.secret.trim().is_empty());
                    if ui
                        .add_enabled(ready, Action::primary(Glyph::Check, "Save on this device"))
                        .clicked()
                    {
                        let mut fields = std::mem::take(f);
                        self.sync.configure(
                            p,
                            fields.id.trim().into(),
                            std::mem::take(&mut fields.secret),
                        );
                        self.account.manual = false;
                        self.account.message = None;
                    }
                });
            }
            if configured
                && action(
                    ui,
                    Action::quiet(Glyph::Back, "Back to sign-in"),
                    "back-to-login",
                )
            {
                self.account.manual = false;
                self.account.fields = Fields::default();
                self.account.message = None;
            }
        });
    }

    pub(super) fn confirm_sync(&mut self, ui: &mut Ui, dialog: Dialog) {
        if self.sync.review.is_some() {
            self.dialog = Some(Dialog::Cloud);
            self.removal_review(ui);
            return;
        }
        let p = if dialog == Dialog::SyncGoogle {
            Provider::Google
        } else {
            Provider::Github
        };
        ui.spacing_mut().item_spacing.y = 7.;
        if self.sync.busy() {
            self.accounts(ui);
            return;
        }
        if action(ui, Action::quiet(Glyph::Back, "Back to accounts"), "back") {
            self.account.fields = Fields::default();
            self.dialog = Some(Dialog::Cloud);
            return;
        }
        self.sync_alerts(ui);
        let title = format!("Sync with {}", name(p));
        let known =
            self.account.schedule.provider() == Some(p) && self.account.schedule.last.is_some();
        settings_card(ui, &title, None, |ui| {
            Row::new("This folder")
                .icon(Glyph::Folder)
                .line(&self.root.display().to_string())
                .show(ui);
            ui.label("Edits and deletions sync both ways. Check missing notes before confirming cloud removals. Start with an empty folder on a second device.");
            if self.account.schedule.enabled
                && let Some(previous) = self.account.schedule.provider().filter(|old| *old != p)
            {
                ui.colored_label(wiz_ui::palette(ui.ctx()).danger, format!(
                    "Starting this transfer turns off automatic sync with {} even if the transfer fails. Use a separate folder to keep your notes apart.",
                    name(previous)
                ));
            }
            if known
                && action(
                    ui,
                    Action::primary(Glyph::Refresh, "Sync with saved key"),
                    "saved-sync",
                )
                && self.prepare_sync(p)
            {
                self.account.fields = Fields::default();
                self.sync.start(&self.root, p, "sync");
                self.dialog = Some(Dialog::Cloud);
            }
        });
        if self.sync.busy() {
            return;
        }
        let mut mode = if self.account.fields.creating {
            Setup::New
        } else {
            Setup::Existing
        };
        settings_card(
            ui,
            "Recovery key",
            Some("The key unlocks your cloud copy. NoteWiz cannot reset a lost key."),
            |ui| {
                let f = &mut self.account.fields;
                if wiz_ui::tabs(
                    ui,
                    "Recovery method",
                    &mut mode,
                    &[
                        (Setup::Existing, Glyph::Unlock, "Use existing key"),
                        (Setup::New, Glyph::Create, "New vault"),
                    ],
                )
                .changed()
                {
                    *f = Fields::default();
                    f.creating = mode == Setup::New;
                }
                if f.creating && f.key.is_empty() {
                    ui.label("Generate a key to create a cloud vault or upgrade an older unencrypted vault.");
                    if action(
                        ui,
                        Action::primary(Glyph::Lock, "Generate recovery key"),
                        "generate",
                    ) {
                        f.key = crate::sync::generate_key();
                        f.reveal = true;
                        f.recorded = false;
                    }
                }
                if !f.creating || !f.key.is_empty() {
                    ui.label(if f.creating {
                        "Save this key outside the vault"
                    } else {
                        "Paste the key saved on your first device"
                    });
                    let changed = ui
                        .add(
                            egui::TextEdit::singleline(&mut f.key)
                                .interactive(!f.creating)
                                .password(!f.reveal)
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(10, 7)),
                        )
                        .changed();
                    if changed {
                        f.recorded = false;
                        f.copied = false;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut f.reveal, "Show key");
                        if f.reveal
                            && !f.key.is_empty()
                            && action(ui, Action::secondary(Glyph::Copy, "Copy key"), "copy-key")
                        {
                            ui.ctx().copy_text(f.key.clone());
                            f.copied = true;
                        }
                        if f.copied {
                            muted(ui, "Copied to clipboard");
                        }
                    });
                    if f.creating {
                        ui.checkbox(&mut f.recorded, "I saved this key outside the vault.");
                    }
                    let ready = valid_key(&f.key) && (!f.creating || f.recorded);
                    if !f.creating && !f.key.is_empty() && !valid_key(&f.key) {
                        muted(
                            ui,
                            "Paste the entire 44-character key, including the final = sign.",
                        );
                    }
                    muted(
                        ui,
                        "Sync upgrades older vaults. Earlier provider revisions can still contain readable notes.",
                    );
                    let requested = ui
                        .add_enabled(ready, Action::primary(Glyph::Unlock, "Unlock and sync"))
                        .clicked();
                    if requested && self.prepare_sync(p) {
                        self.sync
                            .unlock(&self.root, p, self.account.fields.key.trim(), mode);
                        self.account.fields = Fields::default();
                        self.dialog = Some(Dialog::Cloud);
                    }
                }
            },
        );
    }
}
fn valid_key(key: &str) -> bool {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut buffer = zeroize::Zeroizing::new([0u8; 32]);
    let key = key.trim();
    key.len() == 44 && STANDARD.decode_slice(key, &mut *buffer).ok() == Some(32)
}

fn desktop_client(file: &Path) -> anyhow::Result<(String, String)> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Desktop {
        client_id: String,
        client_secret: String,
    }
    #[derive(Deserialize)]
    struct Registration {
        installed: Desktop,
    }
    let mut buffer = zeroize::Zeroizing::new(Vec::new());
    std::fs::File::open(file)?
        .take(65537)
        .read_to_end(&mut buffer)?;
    anyhow::ensure!(
        buffer.len() <= 65536,
        "Choose a Google Desktop app client file under 64 KiB."
    );
    let config: Registration = serde_json::from_slice(&buffer).map_err(|_| {
        anyhow::anyhow!("Choose a Desktop app client JSON file downloaded from Google Cloud.")
    })?;
    Ok((config.installed.client_id, config.installed.client_secret))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sync_frame(ctx: &egui::Context, desk: &mut Desk, events: Vec<egui::Event>) {
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(420., 970.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                match desk.dialog.unwrap() {
                    Dialog::Cloud => desk.accounts(ui),
                    dialog @ (Dialog::SyncGoogle | Dialog::SyncGithub) => {
                        desk.confirm_sync(ui, dialog)
                    }
                    _ => panic!("Unexpected destination"),
                }
                assert!(
                    ui.min_rect().width() <= 421.,
                    "Settings content is wider than its page"
                );
            },
        );
    }

    fn click(ctx: &egui::Context, desk: &mut Desk, id: &str) {
        sync_frame(ctx, desk, vec![]);
        let point = ctx
            .data(|data| data.get_temp::<egui::Rect>(egui::Id::new(id)))
            .unwrap_or_else(|| panic!("Missing {id}"))
            .center();
        sync_frame(ctx, desk, vec![egui::Event::PointerMoved(point)]);
        for pressed in [true, false] {
            sync_frame(
                ctx,
                desk,
                vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    }
    #[test]
    fn removal_review_blocks_manual_bypass_and_repeated_background_work() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let ctx = egui::Context::default();
        let mut desk = Desk::new(root.to_path_buf());
        desk.account.file = Some(root.join(".schedule-test.json"));
        desk.sync.review = Some(crate::sync::sample_review(root)?);
        desk.sync.status = desk.sync.review.as_ref().unwrap().to_string();
        desk.account.schedule.enabled = true;
        desk.account.schedule.provider = Some(name(Provider::Google).into());
        desk.account.schedule.last = Some("previous transfer".into());
        desk.account.due = Instant::now();
        desk.tick_accounts(&ctx);
        assert!(desk.sync_label().contains("Sync paused"));
        assert!(!desk.sync.busy());
        desk.dialog = Some(Dialog::SyncGoogle);
        sync_frame(&ctx, &mut desk, vec![]);
        assert!(desk.dialog == Some(Dialog::Cloud));
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("saved-sync")))
                .is_none()
        );
        click(&ctx, &mut desk, "approve-removals");
        assert!(!desk.sync.busy() && !desk.sync.reviewed && desk.sync.review.is_some());
        click(&ctx, &mut desk, "keep-cloud");
        assert!(desk.sync.review.is_none() && !desk.sync.busy());
        assert!(!desk.account.schedule.enabled);
        Ok(())
    }

    #[test]
    fn disconnected_setup_and_saved_login_take_distinct_paths() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut desk = Desk::new(temp.path().to_path_buf());
        desk.dialog = Some(Dialog::Cloud);
        click(&ctx, &mut desk, "manual");
        assert!(desk.account.manual);
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("sign-out")))
                .is_none()
        );
        assert!(
            ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new("setup-sync")))
                .is_none()
        );
        click(&ctx, &mut desk, "manual");
        assert!(!desk.account.manual);
        desk.account.connection.state = Some(Ok(LocalState {
            signed_in: true,
            browser_ready: true,
        }));
        click(&ctx, &mut desk, "setup-sync");
        assert!(desk.dialog == Some(Dialog::SyncGoogle));
        desk.account.fields.key = "partial".into();
        click(&ctx, &mut desk, "back");
        assert!(desk.dialog == Some(Dialog::Cloud));
        assert!(desk.account.fields.key.is_empty() && !desk.sync.busy());
        Ok(())
    }
    #[test]
    fn github_setup_and_recovery_key_prerequisites() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let ctx = egui::Context::default();
        let mut desk = Desk::new(temp.path().to_path_buf());
        desk.dialog = Some(Dialog::Cloud);
        desk.account.selected = Provider::Github;
        sync_frame(&ctx, &mut desk, vec![]);
        desk.account.method = Method::Browser;
        desk.account.connection.state = Some(Ok(LocalState {
            signed_in: false,
            browser_ready: true,
        }));
        click(&ctx, &mut desk, "edit-client");
        assert!(desk.account.manual);
        click(&ctx, &mut desk, "back-to-login");
        assert!(!desk.account.manual && !desk.sync.busy());
        desk.dialog = Some(Dialog::SyncGithub);
        desk.account.fields.creating = true;
        click(&ctx, &mut desk, "generate");
        assert!(valid_key(&desk.account.fields.key));
        assert!(!desk.account.fields.recorded && !desk.sync.busy());
        assert!(!valid_key("invalid"));
        Ok(())
    }
    #[test]
    fn import_accepts_only_desktop_client_files() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("client.json");
        std::fs::write(
            &file,
            r#"{"web":{"client_id":"web","client_secret":"example"}}"#,
        )?;
        assert!(desktop_client(&file).is_err());
        std::fs::write(
            &file,
            r#"{"installed":{"client_id":"sample","client_secret":"example"}}"#,
        )?;
        assert_eq!(desktop_client(&file)?, ("sample".into(), "example".into()));
        std::fs::write(&file, vec![0; 65537])?;
        assert!(desktop_client(&file).is_err());
        Ok(())
    }
    #[test]
    fn locked_login_still_allows_turning_off_automatic_sync() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("schedule.json");
        let mut desk = Desk::new(temp.path().into());
        desk.account.file = Some(file.clone());
        desk.account.begin(Provider::Google);
        desk.account.finish(true);
        desk.account.schedule.enabled = true;
        desk.account.connection.state = Some(Err("Locked".into()));
        desk.dialog = Some(Dialog::Cloud);
        click(&egui::Context::default(), &mut desk, "stop-auto");
        let saved: Schedule = serde_json::from_slice(&std::fs::read(file)?)?;
        assert!(!saved.enabled && !desk.sync.busy());
        Ok(())
    }

    #[test]
    fn failed_switch_cannot_retry_against_the_previous_provider() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let file = temp.path().join("schedule.json");
        let mut desk = Desk::new(temp.path().into());
        desk.account.file = Some(file.clone());
        desk.account.begin(Provider::Google);
        desk.account.finish(true);
        desk.account.schedule.enabled = true;
        assert!(desk.persist_schedule());
        assert!(desk.prepare_sync(Provider::Github));
        let saved: Schedule = serde_json::from_slice(&std::fs::read(file)?)?;
        assert!(!saved.enabled);
        desk.account.finish(false);
        assert!(!desk.account.schedule.enabled);
        desk.account.due = Instant::now();
        desk.tick_accounts(&egui::Context::default());
        assert!(!desk.sync.busy());
        Ok(())
    }

    #[test]
    fn provider_switch_waits_for_durable_preference_update() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let mut desk = Desk::new(temp.path().into());
        desk.account.begin(Provider::Google);
        desk.account.finish(true);
        desk.account.schedule.enabled = true;
        assert!(desk.account.file.is_none());
        for _ in 0..2 {
            assert!(!desk.prepare_sync(Provider::Github));
            assert!(desk.account.running.is_none());
            assert!(
                desk.sync_label()
                    .contains("Could not save sync preferences")
            );
        }
        desk.account.file = Some(temp.path().join("schedule.json"));
        assert!(desk.prepare_sync(Provider::Github));
        assert!(desk.account.schedule_error.is_none());
        Ok(())
    }

    #[test]
    fn failed_local_save_blocks_sync_and_offers_the_editor() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        vault::save(temp.path(), "Note", "before", None)?;
        let mut desk = Desk::new(temp.path().into());
        desk.account.begin(Provider::Google);
        desk.account.finish(true);
        desk.dialog = Some(Dialog::SyncGoogle);
        desk.body = "unsaved".into();
        desk.dirty = Some(Instant::now());
        std::fs::write(temp.path().join("Note.md"), "external")?;
        let ctx = egui::Context::default();
        click(&ctx, &mut desk, "saved-sync");
        assert!(desk.account.running.is_none() && !desk.sync.busy());
        assert_eq!(desk.body, "unsaved");
        assert_eq!(
            std::fs::read_to_string(temp.path().join("Note.md"))?,
            "external"
        );
        click(&ctx, &mut desk, "return-editor");
        assert!(desk.dialog.is_none());
        Ok(())
    }

    #[test]
    fn auto_sync_requires_opt_in_and_backs_off_after_failure() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let mut a = Accounts::load(temp.path());
        assert!(!a.schedule.enabled && a.schedule.provider().is_none());
        a.begin(Provider::Google);
        a.finish(false);
        assert!(a.pending && a.schedule.last.is_none());
        assert!(a.due.saturating_duration_since(Instant::now()) > Duration::from_secs(110));
        a.begin(Provider::Google);
        a.finish(true);
        assert!(!a.schedule.enabled && a.schedule.last.is_some());
        a.schedule.enabled = true;
        a.begin(Provider::Google);
        a.changed();
        a.finish(true);
        assert!(a.pending && a.schedule.enabled);
        assert!(a.due.saturating_duration_since(Instant::now()) <= Duration::from_secs(15));
        a.begin(Provider::Github);
        a.finish(true);
        assert!(!a.schedule.enabled);
        let path = temp.path().join("preferences.json");
        a.fields.key = "sensitive-field".into();
        a.schedule.save(Some(&path))?;
        let json = std::fs::read_to_string(path)?;
        assert!(!json.contains("sensitive-field"));
        let saved: Schedule = serde_json::from_str(&json)?;
        assert_eq!(saved.provider(), Some(Provider::Github));
        Ok(())
    }
}
