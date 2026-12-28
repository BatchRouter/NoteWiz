mod accounts;
#[cfg(debug_assertions)]
mod captures;
mod dialogs;
mod editor;
mod icons;
mod review;
mod settings;
mod workspace;
use crate::{
    sync::{Provider, Sync},
    vault::{self, Note},
};
use eframe::egui::{
    self, Align, Color32, Frame, Key, Layout, Modifiers, Panel, Rect, RichText, ScrollArea, Sense,
    Stroke, TextEdit, Ui, pos2, vec2,
};
use icons::{Icon, draw, tool};
use std::{
    collections::BTreeSet,
    path::PathBuf,
    time::{Duration, Instant},
};

fn leaf(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}
fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!(
            "{}…",
            s.chars().take(n.saturating_sub(1)).collect::<String>()
        )
    } else {
        s.into()
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    New,
    SaveCopy,
    Rename,
    Trash,
    Settings,
    Commands,
    Cloud,
    Discard,
    SyncGoogle,
    SyncGithub,
    Conflicts,
    Recovery,
}
#[derive(Clone, Copy, PartialEq)]
enum View {
    Edit,
    Read,
    Graph,
}
struct Desk {
    root: PathBuf,
    notes: Vec<Note>,
    tabs: Vec<String>,
    id: String,
    body: String,
    dirty: Option<Instant>,
    failed_save: Option<Instant>,
    error: Option<String>,
    sync: Sync,
    account: accounts::Accounts,
    review: review::Review,
    index: vault::LinkIndex,
    rows: workspace::Rows,
    query: String,
    search_focus: bool,
    left: bool,
    right: bool,
    folded: BTreeSet<String>,
    dialog: Option<Dialog>,
    field: String,
    command_index: usize,
    focus: bool,
    view: View,
    cache: egui_commonmark::CommonMarkCache,
    jump: Option<usize>,
    epoch: u64,
    shared_theme: bool,
    prefs: settings::Preferences,
    pages: wiz_ui::settings::SettingsState,
    settings_error: Option<String>,
    #[cfg(debug_assertions)]
    capture: Option<captures::Capture>,
}

fn theme_file() -> Option<PathBuf> {
    Some(
        wiz_base::folders::base(wiz_base::folders::Base::Roaming)?
            .join("NoteWiz/shared-theme.json"),
    )
}
fn apply_theme(ctx: &egui::Context, shared: bool) {
    if shared {
        wiz_ui::configure_product(ctx, wiz_ui::Product::NoteWiz);
    } else {
        wiz_ui::configure_product_local(ctx, wiz_ui::Product::NoteWiz);
    }
}
fn save_theme(path: &std::path::Path, shared: bool) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    wiz_base::save::replace(path, &serde_json::to_vec(&shared)?)?;
    Ok(())
}
fn shared_theme(path: Option<PathBuf>) -> bool {
    path.and_then(|file| std::fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(false)
}
pub fn app(cc: &eframe::CreationContext<'_>, root: PathBuf) -> Box<dyn eframe::App> {
    let mut desk = Desk::new(root);
    #[cfg(debug_assertions)]
    if captures::start(&mut desk, &cc.egui_ctx) {
        return Box::new(desk);
    }
    desk.shared_theme = shared_theme(theme_file());
    desk.prefs = settings::Preferences::load();
    apply_theme(&cc.egui_ctx, desk.shared_theme);
    Box::new(desk)
}
impl Desk {
    fn new(root: PathBuf) -> Self {
        let mut desk = Desk {
            root: root.clone(),
            notes: vec![],
            tabs: vec![],
            id: String::new(),
            body: String::new(),
            dirty: None,
            failed_save: None,
            error: None,
            sync: Sync::default(),
            account: accounts::Accounts::load(&root),
            review: Default::default(),
            index: vault::LinkIndex::new(&[]),
            rows: Default::default(),
            query: String::new(),
            search_focus: false,
            left: true,
            right: true,
            folded: BTreeSet::new(),
            dialog: None,
            field: String::new(),
            command_index: 0,
            focus: false,
            view: View::Edit,
            cache: Default::default(),
            jump: None,
            epoch: 0,
            shared_theme: false,
            prefs: Default::default(),
            pages: Default::default(),
            settings_error: None,
            #[cfg(debug_assertions)]
            capture: None,
        };
        desk.load(desk.root.clone());
        desk
    }
}

impl Desk {
    fn current(&self) -> Option<&Note> {
        self.index
            .position(&self.id)
            .and_then(|i| self.notes.get(i))
    }
    fn load(&mut self, root: PathBuf) {
        match vault::scan(&root) {
            Ok(notes) => {
                if self.root != root {
                    self.account = accounts::Accounts::load(&root);
                    self.sync = Sync::default();
                    self.review = Default::default();
                    self.root = root;
                    self.tabs.clear();
                    self.id.clear();
                    self.query.clear();
                    self.folded.clear();
                }
                #[cfg(not(test))]
                crate::remember(&self.root);
                self.index = vault::LinkIndex::new(&notes);
                self.rows.invalidate();
                self.notes = notes;
                self.tabs
                    .retain(|id| self.notes.iter().any(|n| n.id == *id));
                self.epoch += 1;
                self.dirty = None;
                self.error = None;
                if self.current().is_none() {
                    self.id = self
                        .tabs
                        .last()
                        .cloned()
                        .or_else(|| {
                            self.notes
                                .iter()
                                .find(|n| n.id == "Welcome")
                                .or(self.notes.first())
                                .map(|n| n.id.clone())
                        })
                        .unwrap_or_default();
                }
                self.open(self.id.clone());
            }
            Err(err) => self.error = Some(err.to_string()),
        }
    }
    fn flush(&mut self) -> bool {
        if self.dirty.is_none() {
            return true;
        }
        let Some(index) = self.index.position(&self.id) else {
            return false;
        };
        self.failed_save = None;
        match vault::save(
            &self.root,
            &self.id,
            &self.body,
            Some(&self.notes[index].body),
        ) {
            Ok(()) => {
                self.notes[index] = vault::index(&self.id, &self.body);
                self.index.update(&self.notes, index);
                self.rows.invalidate_search();
                self.account.changed();
                self.dirty = None;
                self.error = None;
                true
            }
            Err(err) => {
                self.failed_save = self.dirty;
                self.error = Some(err.to_string());
                false
            }
        }
    }
    fn open(&mut self, id: String) {
        if !self.flush() {
            return;
        }
        self.id = id;
        self.body = self.current().map(|n| n.body.clone()).unwrap_or_default();
        if !self.id.is_empty() && !self.tabs.contains(&self.id) {
            self.tabs.push(self.id.clone());
        }
        if self.view == View::Graph {
            self.view = View::Edit;
        }
        self.jump = None;
    }
    fn close(&mut self, id: &str) {
        if !self.flush() {
            return;
        }
        self.tabs.retain(|t| t != id);
        if self.id == id {
            self.open(self.tabs.last().cloned().unwrap_or_default());
        }
    }
    fn prompt(&mut self, dialog: Dialog, value: &str) {
        if matches!(dialog, Dialog::Cloud | Dialog::Settings) {
            self.pages = wiz_ui::settings::SettingsState::on_page(if dialog == Dialog::Cloud {
                "sync"
            } else {
                "appearance"
            });
            self.settings_error = None;
        }
        self.dialog = Some(dialog);
        self.field = value.into();
        self.command_index = 0;
        self.focus = true;
    }
    fn daily(&mut self) {
        let date = jiff::Zoned::now().date().to_string();
        let id = format!("Daily/{date}");
        if self.notes.iter().any(|n| n.id == id) {
            self.open(id);
        } else {
            self.create(id, format!("# {date}\n\n- [ ] "));
        }
    }
    fn create(&mut self, id: String, body: String) {
        if !self.flush() {
            return;
        }
        match vault::save(&self.root, &id, &body, None) {
            Ok(()) => {
                self.notes.push(vault::index(&id, &body));
                self.notes.sort_by(|a, b| a.id.cmp(&b.id));
                self.index = vault::LinkIndex::new(&self.notes);
                self.rows.invalidate();
                self.account.changed();
                self.view = View::Edit;
                self.error = None;
                self.dialog = None;
                self.query.clear();
                self.open(id);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    fn select_folder(&mut self) {
        if self.sync.busy() {
            self.error =
                Some("Wait for the account operation to finish before changing folders.".into());
            return;
        }
        if self.flush()
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Open Markdown vault")
                .pick_folder()
        {
            self.load(path);
        }
    }
    fn follow(&mut self, target: &str) {
        if let Some(id) = self.index.resolve(&self.id, target) {
            self.open(id.to_owned());
        } else {
            self.prompt(Dialog::New, target);
        }
    }
    fn keys(&mut self, ui: &Ui) {
        if self.dialog.is_some() || self.sync.locked() {
            return;
        }
        let key = |key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if key(Key::Comma) {
            self.prompt(Dialog::Settings, "");
            return;
        }
        if key(Key::N) {
            self.prompt(Dialog::New, "");
        }
        if key(Key::P) {
            self.prompt(Dialog::Commands, "");
        }
        if key(Key::O) || key(Key::F) {
            self.left = true;
            self.search_focus = true;
        }
        if key(Key::G) {
            self.view = View::Graph;
        }
        if key(Key::D) {
            self.daily();
        }
        if key(Key::S) {
            self.flush();
        }
        if key(Key::E) {
            self.jump = None;
            self.view = if self.view == View::Edit {
                View::Read
            } else {
                View::Edit
            };
        }
        if key(Key::W) {
            self.close(&self.id.clone());
        }
        if key(Key::R) && self.flush() {
            self.load(self.root.clone());
        }
        if key(Key::Backslash) {
            self.left = !self.left;
            if self.left && ui.ctx().content_rect().width() < 950. {
                self.right = false;
            }
        }
    }
}

impl eframe::App for Desk {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}
impl Desk {
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.tick_accounts(&ctx);
        if self.sync.busy() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if self.sync.locked() {
            ui.disable();
        }
        if ctx.input(|i| i.viewport().close_requested()) && (self.sync.locked() || !self.flush()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        // A failed write waits for a new edit or a manual retry. Unrelated alerts
        // (such as an image import error) must never disable autosave.
        if let Some(at) = self.dirty
            && self.failed_save != Some(at)
        {
            let delay = Duration::from_millis(self.prefs.autosave_ms);
            if at.elapsed() >= delay {
                self.flush();
            } else {
                ctx.request_repaint_after(delay.saturating_sub(at.elapsed()));
            }
        }
        self.keys(ui);
        if self.dialog.is_some() {
            ui.disable();
        }
        self.workspace(ui);
        self.dialogs(&ctx);
        #[cfg(debug_assertions)]
        self.capture_step(&ctx);
    }
}

#[cfg(test)]
mod tests;
