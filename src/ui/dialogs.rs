use super::*;

impl Desk {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog else { return };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.dialog = None;
            return;
        }
        let title = match dialog {
            Dialog::New => "New note",
            Dialog::SaveCopy => "Save a separate copy",
            Dialog::Rename => "Rename or move",
            Dialog::Commands => "Command palette",
            Dialog::Trash => "Move to trash?",
            Dialog::Discard => "Discard unsaved edits?",
            Dialog::Cloud => "Accounts & sync",
            Dialog::Settings => "Settings",
            Dialog::SyncGoogle => "Sync with Google Drive?",
            Dialog::SyncGithub => "Sync with GitHub?",
            Dialog::Recovery => "Recover notes & history",
            Dialog::Conflicts => "Review sync conflicts",
        };
        let mut visible = true;
        let width = match dialog {
            Dialog::Conflicts | Dialog::Recovery => {
                (ctx.content_rect().width() - 72.).clamp(510., 988.)
            }
            Dialog::Settings => 490.,
            _ => 430.,
        };
        egui::Window::new(title)
            .id(egui::Id::new(("prompt", dialog as u8)))
            .open(&mut visible)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0., -8.))
            .collapsible(false)
            .resizable(false)
            .default_width(width)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 9.;
                if self.sync.busy()
                    && matches!(
                        dialog,
                        Dialog::Rename | Dialog::Trash | Dialog::Recovery | Dialog::Conflicts
                    )
                {
                    ui.spinner();
                    ui.label("Waiting for sync to finish…");
                    return;
                }
                match dialog {
                    Dialog::Settings => self.settings(ui),
                    Dialog::Commands => self.palette(ui),
                    Dialog::Cloud => self.accounts(ui),
                    Dialog::SyncGoogle | Dialog::SyncGithub => self.confirm_sync(ui, dialog),
                    Dialog::Recovery => self.recovery(ui),
                    Dialog::Conflicts => self.conflicts(ui),
                    Dialog::New | Dialog::SaveCopy | Dialog::Rename => self.name_dialog(ui, dialog),
                    Dialog::Trash => {
                        ui.label(format!("{} will move to .notewiz/trash.", self.id));
                        if ui.button("Move to trash").clicked() && self.flush() {
                            match vault::trash(&self.root, &self.id, &self.body) {
                                Ok(()) => {
                                    self.account.changed();
                                    self.dialog = None;
                                    self.load(self.root.clone());
                                }
                                Err(e) => self.error = Some(e.to_string()),
                            }
                        }
                    }
                    Dialog::Discard => {
                        if ui.button("Discard changes and reload from disk").clicked() {
                            self.dialog = None;
                            self.load(self.root.clone());
                        }
                    }
                }
                if let Some(e) = &self.error {
                    ui.colored_label(wiz_ui::palette(ctx).danger, short(e, 140))
                        .on_hover_text(e);
                }
            });
        if !visible {
            self.dialog = None;
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Appearance");
        let mut follow = self.shared_theme;
        if wiz_ui::switch(ui, &mut follow, "Follow the ShellWiz theme").changed() {
            let result = theme_file()
                .ok_or_else(|| anyhow::anyhow!("No settings folder"))
                .and_then(|path| save_theme(&path, follow));
            match result {
                Ok(()) => {
                    self.shared_theme = follow;
                    apply_theme(ui.ctx(), follow);
                }
                Err(err) => self.error = Some(err.to_string()),
            }
        }
        ui.label(if self.shared_theme {
            "ShellWiz controls the colors of this window."
        } else {
            "NoteWiz uses its own purple palette."
        });
        ui.separator();
        ui.label("Current vault");
        ui.monospace(self.root.display().to_string());
        if ui
            .add(wiz_ui::Button::secondary(
                Icon::Folder,
                "Open another folder",
            ))
            .clicked()
        {
            self.dialog = None;
            self.select_folder();
        }
        if ui.button("Recover notes & history").clicked() {
            self.prompt(Dialog::Recovery, "");
        }
        ui.label(concat!("NoteWiz ", env!("CARGO_PKG_VERSION")));
    }

    fn prompt_field(&mut self, ui: &mut Ui, hint: &str) -> bool {
        let r = ui.add(
            TextEdit::singleline(&mut self.field)
                .desired_width(f32::INFINITY)
                .hint_text(hint),
        );
        if self.focus {
            r.request_focus();
            self.focus = false;
        }
        r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    }

    fn palette(&mut self, ui: &mut Ui) {
        let enter = self.prompt_field(ui, "Find a command");
        let query = self.field.to_lowercase();
        let mut first = true;
        ScrollArea::vertical().max_height(310.).show(ui, |ui| {
            for (label, hint) in [
                ("New note", "Ctrl+N"),
                ("Find note", "Ctrl+O"),
                ("Open folder", ""),
                ("Today's note", "Ctrl+D"),
                ("Graph view", "Ctrl+G"),
                ("Toggle reading view", "Ctrl+E"),
                ("Accounts & sync", ""),
                ("Recover notes & history", ""),
                ("Review sync conflicts", ""),
                ("Attach image", ""),
                ("Paste image", "Ctrl+Shift+V"),
                ("Settings", ""),
                ("Rename or move", ""),
                ("Move to trash", ""),
                ("Reload vault", "Ctrl+R"),
            ] {
                if !label.to_lowercase().contains(&query) {
                    continue;
                }
                if self.id.is_empty()
                    && matches!(
                        label,
                        "Rename or move" | "Move to trash" | "Attach image" | "Paste image"
                    )
                {
                    continue;
                }
                if ui.button(format!("{label}     {hint}")).clicked() || first && enter {
                    self.dialog = None;
                    match label {
                        "New note" => self.prompt(Dialog::New, ""),
                        "Find note" => {
                            self.left = true;
                            self.search_focus = true;
                        }
                        "Open folder" => self.select_folder(),
                        "Today's note" => self.daily(),
                        "Graph view" => self.view = View::Graph,
                        "Toggle reading view" => {
                            self.view = if self.view == View::Edit {
                                View::Read
                            } else {
                                View::Edit
                            }
                        }
                        "Settings" => self.prompt(Dialog::Settings, ""),
                        "Accounts & sync" => self.prompt(Dialog::Cloud, ""),
                        "Rename or move" => self.prompt(Dialog::Rename, &self.id.clone()),
                        "Move to trash" => self.prompt(Dialog::Trash, ""),
                        "Review sync conflicts" => self.prompt(Dialog::Conflicts, ""),
                        "Recover notes & history" => self.prompt(Dialog::Recovery, ""),
                        "Attach image" => self.attach(false),
                        "Paste image" => self.attach(true),
                        _ => {
                            if self.flush() {
                                self.load(self.root.clone());
                            }
                        }
                    }
                    break;
                }
                first = false;
            }
        });
    }

    fn name_dialog(&mut self, ui: &mut Ui, dialog: Dialog) {
        if dialog == Dialog::Rename && !self.flush() {
            return;
        }
        if dialog == Dialog::Rename && self.focus {
            self.review.rename = None;
        }
        let enter = self.prompt_field(ui, "Title or folder/title");
        let name = self.field.trim().trim_end_matches(".md").to_string();
        if dialog == Dialog::Rename {
            if name == self.id {
                ui.label("Enter a new title or folder path to preview link changes.");
                return;
            }
            if self.review.rename.as_ref().is_none_or(|p| p.title != name) {
                match vault::preview_rename(&self.notes, &self.id, &name) {
                    Ok(plan) => {
                        self.review.rename = Some(review::Preview {
                            title: name.clone(),
                            links: plan.count,
                            files: plan.affected,
                        })
                    }
                    Err(e) => {
                        ui.colored_label(wiz_ui::palette(ui.ctx()).danger, e.to_string());
                        return;
                    }
                }
            }
            if let Some(plan) = &self.review.rename {
                ui.label(format!(
                    "Update {} links in {} notes",
                    plan.links,
                    plan.files.len()
                ));
                ScrollArea::vertical()
                    .id_salt("affected links")
                    .max_height(124.)
                    .show(ui, |ui| {
                        for id in &plan.files {
                            ui.label(short(id, 52)).on_hover_text(id);
                        }
                    });
                if ui.button("Rename and update links").clicked() || enter {
                    match vault::preview_rename(&self.notes, &self.id, &name)
                        .and_then(|current| vault::apply_rename(&self.root, &current))
                    {
                        Ok(()) => {
                            self.account.changed();
                            for tab in &mut self.tabs {
                                if *tab == self.id {
                                    tab.clone_from(&name);
                                }
                            }
                            self.review.rename = None;
                            self.id = name;
                            self.dialog = None;
                            self.load(self.root.clone());
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            }
            return;
        }
        if ui
            .button(if dialog == Dialog::New {
                "Create note"
            } else {
                "Save copy"
            })
            .clicked()
            || enter
        {
            if dialog == Dialog::SaveCopy {
                match vault::save(&self.root, &name, &self.body, None) {
                    Ok(()) => {
                        self.account.changed();
                        self.dirty = None;
                        self.id = name;
                        self.dialog = None;
                        self.load(self.root.clone());
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            } else {
                self.create(name.clone(), format!("# {}\n\n", leaf(&name)));
            }
        }
    }
}
