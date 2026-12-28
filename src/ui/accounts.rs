use super::*;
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
}
impl Accounts {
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
    fn persist_schedule(&mut self) {
        if let Err(e) = self.account.schedule.save(self.account.file.as_deref()) {
            self.account.schedule.enabled = false;
            self.error = Some(format!("Could not save sync preferences. {e}"));
        }
    }
    fn stop_auto(&mut self) {
        if self.account.schedule.enabled {
            self.account.schedule.enabled = false;
            self.persist_schedule();
        }
    }
    pub(super) fn tick_accounts(&mut self, ctx: &egui::Context) {
        if !matches!(
            self.dialog,
            Some(Dialog::Cloud | Dialog::SyncGoogle | Dialog::SyncGithub)
        ) {
            self.account.fields = Fields::default();
        }
        if self.sync.poll() && self.account.running.is_some() {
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
        if !self.account.schedule.enabled || self.sync.busy() {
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
        if self.sync.busy() {
            return self.sync.status.clone();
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
    pub(super) fn accounts(&mut self, ui: &mut Ui) {
        if self.sync.busy() {
            ui.spinner();
            ui.label(&self.sync.status);
            if ui.button("Continue writing").clicked() {
                self.dialog = None;
            }
            return;
        }
        let height = (ui.ctx().content_rect().height() - 162.).clamp(270., 565.);
        ScrollArea::vertical().id_salt("accounts").max_height(height).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.horizontal(|ui|{
                for p in [Provider::Google,Provider::Github]{
                    if ui.selectable_label(self.account.selected==p,name(p)).clicked(){
                        self.account.selected=p;
                        self.account.fields=Fields::default();
                    }
                }
            });
            let p=self.account.selected;
            let google=p==Provider::Google;
            ui.label(if google{"Your private Drive app folder. Sign in with a Google desktop client."}else{"Use your private notewiz-vault repository. Install the GitHub App on that repository only, or use a fine-grained token."});
            if !self.sync.status.is_empty(){ui.label(&self.sync.status);}
            if self.notes.iter().any(|note|note.id.starts_with("Conflicts/"))
                && ui.button("Review sync conflicts").clicked() {
                self.prompt(Dialog::Conflicts,"");
            }
            ui.horizontal_wrapped(|ui|{
                if ui.button(format!("Sign in with {}",name(p))).clicked(){
                    self.account.fields=Fields::default();
                    self.stop_auto();
                    self.sync.start(&self.root,p,"login");
                }
                if ui.button("Sync now…").clicked(){
                    self.account.fields=Fields::default();
                    self.prompt(if google{Dialog::SyncGoogle}else{Dialog::SyncGithub},"");
                }
                if ui.button("Sign out").clicked(){
                    self.stop_auto();
                    self.account.fields=Fields::default();
                    if self.account.schedule.provider()==Some(p){
                        self.account.schedule=Schedule::default();
                        self.persist_schedule();
                    }
                    self.sync.start(&self.root,p,"logout");
                }
            });
            if self.account.schedule.provider()==Some(p) {
                if let Some(last)=&self.account.schedule.last {ui.small(format!("Last successful sync on this device · {last}"));}
                if wiz_ui::switch(ui,&mut self.account.schedule.enabled,"Sync this folder automatically while open").changed(){
                    self.account.due=Instant::now()+Duration::from_secs(15);
                    self.persist_schedule();
                }
                if self.account.schedule.enabled{
                    ui.small("Checks every minute. Changes and deletions transfer both ways. Failed syncs retry with increasing delays.");
                }
            }else{ui.small("Automatic sync becomes available after your first successful sync.");}
            ui.separator();
            ui.collapsing("Browser sign-in setup",|ui|{
                ui.label(if google{"Enable Drive API and create a Desktop app in Google Cloud. Paste its client details below."}else{"Enter a GitHub App client ID with device flow enabled and Contents read/write permission."});
                ui.hyperlink_to("Open provider settings",if google{"https://console.cloud.google.com/auth/clients"}else{"https://github.com/settings/apps"});
                let f=&mut self.account.fields;
                if google && ui.button("Import Google Desktop client file...").clicked()
                    && let Some(file)=rfd::FileDialog::new().add_filter("Google OAuth client", &["json"]).pick_file(){
                    match desktop_client(&file){
                        Ok((id,secret))=>{
                            f.id=id;
                            f.secret.zeroize();
                            f.secret=secret;
                            self.error=None;
                        }
                        Err(err)=>self.error=Some(err.to_string()),
                    }
                }
                ui.add(TextEdit::singleline(&mut f.id).hint_text("Client ID").desired_width(f32::INFINITY));
                if google{ui.add(TextEdit::singleline(&mut f.secret).password(true).hint_text("Desktop client secret").desired_width(f32::INFINITY));}
                if ui.add_enabled(!f.id.trim().is_empty() && (!google || !f.secret.trim().is_empty()),egui::Button::new("Save on this device")).clicked(){
                    let mut fields=std::mem::take(f);
                    self.stop_auto();
                    self.sync.configure(p,fields.id.trim().into(),std::mem::take(&mut fields.secret));
                }
            });
            if !google{
                ui.collapsing("Connect with a restricted token",|ui|{
                    ui.label("Select only your private notewiz-vault repository and grant Contents read and write. Initialize the repository with a README first.");
                    ui.hyperlink_to("Create a fine-grained token","https://github.com/settings/personal-access-tokens/new");
                    ui.add(TextEdit::singleline(&mut self.account.fields.token).password(true).hint_text("Fine-grained GitHub token").desired_width(f32::INFINITY));
                    if ui.button("Connect token").clicked(){
                        self.stop_auto();
                        self.sync.token(std::mem::take(&mut self.account.fields.token));
                    }
                });
                ui.collapsing("Advanced · GitHub CLI",|ui|{
                    ui.label("Copies the CLI credential to the system keychain. It may have access to other repositories.");
                    if ui.button("Connect existing CLI account").clicked(){
                        self.stop_auto();
                        self.sync.start(&self.root,p,"gh");
                    }
                });
            }
        });
    }
    pub(super) fn confirm_sync(&mut self, ui: &mut Ui, dialog: Dialog) {
        let p = if dialog == Dialog::SyncGoogle {
            Provider::Google
        } else {
            Provider::Github
        };
        let height = (ui.ctx().content_rect().height() - 162.).clamp(270., 565.);
        ScrollArea::vertical().id_salt("confirm-sync").max_height(height).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(self.root.display().to_string());
            ui.label("Merge notes and managed images with this account’s single cloud vault. Deletions sync both ways. Start with an empty folder on a second device.");
            if ui.button("Sync using saved key").clicked() && self.flush(){
                self.account.fields=Fields::default();
                self.account.begin(p);
                self.sync.start(&self.root,p,"sync");
                self.dialog=Some(Dialog::Cloud);
                return;
            }
            ui.separator();
            ui.strong("First sync or another device");
            ui.label("Enter the vault recovery key, or generate one for a new vault. Keep a separate copy. A lost key cannot be reset.");
            let f=&mut self.account.fields;
            if ui.button("Generate a new vault key").clicked(){
                f.key.zeroize();
                f.key=crate::sync::generate_key();
                f.creating=true;
                f.reveal=true;
                f.recorded=false;
            }
            if ui.add(TextEdit::singleline(&mut f.key).password(!f.reveal).hint_text("Recovery key").desired_width(f32::INFINITY)).changed(){
                f.recorded=false;
            }
            ui.horizontal(|ui|{
                ui.checkbox(&mut f.reveal,"Show key");
                if f.reveal && !f.key.is_empty() && ui.button("Copy key").clicked(){
                    ui.ctx().copy_text(f.key.clone());
                }
            });
            if f.creating {ui.checkbox(&mut f.recorded,"I saved this key outside the vault.");}
            ui.small("This will also upgrade an older unencrypted vault. Earlier provider revisions can still contain readable notes. Upgrade all devices before continuing.");
            let ready=!f.key.trim().is_empty() && (!f.creating || f.recorded);
            if ui.add_enabled(ready,egui::Button::new("Unlock and sync")).clicked() && self.flush(){
                self.account.begin(p);
                self.sync.unlock(&self.root,p,self.account.fields.key.trim());
                self.account.fields=Fields::default();
                self.dialog=Some(Dialog::Cloud);
            }
        });
    }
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
