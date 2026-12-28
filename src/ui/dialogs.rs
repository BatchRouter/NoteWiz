use super::*;

impl Desk {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog else { return };
        if matches!(
            dialog,
            Dialog::Settings | Dialog::Cloud | Dialog::SyncGoogle | Dialog::SyncGithub
        ) {
            self.settings_window(ctx, dialog);
            return;
        }
        let colors = wiz_ui::palette(ctx);
        let title = match dialog {
            Dialog::New => "New note",
            Dialog::SaveCopy => "Save a separate copy",
            Dialog::Rename => "Rename or move",
            Dialog::Commands => "Command palette",
            Dialog::Trash => "Move to trash?",
            Dialog::Discard => "Discard unsaved edits?",
            Dialog::Recovery => "Recover notes & history",
            Dialog::Conflicts => "Review sync conflicts",
            _ => return,
        };
        let large = matches!(dialog, Dialog::Conflicts | Dialog::Recovery);
        let width = (ctx.content_rect().width() - 72.).min(if large { 960. } else { 480. });
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new(("notewiz-dialog", dialog as u8)))
            .backdrop_color(colors.bg.gamma_multiply(0.75))
            .frame(
                Frame::new()
                    .fill(colors.panel)
                    .stroke(Stroke::new(1_f32, colors.line))
                    .corner_radius(10)
                    .inner_margin(16),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 9.;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong().size(19.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = ui
                            .add(wiz_ui::Button::quiet(Icon::Close, "Close"))
                            .clicked();
                    });
                });
                ui.separator();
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
                    Dialog::Settings | Dialog::Cloud | Dialog::SyncGoogle | Dialog::SyncGithub => {
                        unreachable!()
                    }
                    Dialog::Commands => self.palette(ui),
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
        if (close || modal.should_close()) && self.dialog == Some(dialog) {
            self.dialog = None;
        }
    }

    fn prompt_field(&mut self, ui: &mut Ui, hint: &str) -> bool {
        let r = ui.add(
            TextEdit::singleline(&mut self.field)
                .margin(egui::Margin::symmetric(10, 8))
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
        let previous = self.field.clone();
        let up = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp));
        let down = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown));
        if up || down {
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            self.focus = true;
        }
        let enter = self.prompt_field(ui, "Find a command");
        let query = self.field.trim().to_lowercase();
        let commands = [
            ("New note", Icon::Plus, "N"),
            ("Find note", Icon::Search, "O"),
            ("Open folder", Icon::Folder, ""),
            ("Today's note", Icon::Calendar, "D"),
            ("Graph view", Icon::Network, "G"),
            ("Toggle reading view", Icon::Text, "E"),
            ("Accounts & sync", Icon::Drive, ""),
            ("Recover notes & history", Icon::Recovery, ""),
            ("Review sync conflicts", Icon::Warning, ""),
            ("Attach image", Icon::Image, ""),
            ("Paste image", Icon::Clipboard, "Shift+V"),
            ("Settings", Icon::Settings, ","),
            ("Rename or move", Icon::Edit, ""),
            ("Move to trash", Icon::Trash, ""),
            ("Reload vault", Icon::Refresh, "R"),
        ];
        let matches = commands
            .into_iter()
            .filter(|(label, _, _)| {
                label.to_lowercase().contains(&query)
                    && !(self.id.is_empty()
                        && matches!(
                            *label,
                            "Rename or move"
                                | "Move to trash"
                                | "Attach image"
                                | "Paste image"
                                | "Toggle reading view"
                        ))
            })
            .collect::<Vec<_>>();
        let count = matches.len();
        if count == 0 {
            ui.weak("No commands match your search.");
            if enter {
                self.focus = true;
            }
            return;
        }
        let reset = previous != self.field || self.command_index >= count;
        self.command_index = if reset {
            0
        } else if down {
            (self.command_index + 1) % count
        } else if up {
            (self.command_index + count - 1) % count
        } else {
            self.command_index
        };
        let key = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let height = 42. * count.min(6) as f32 - 2.;
        ScrollArea::vertical()
            .min_scrolled_height(height)
            .max_height(height)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for (i, (label, icon, hint)) in matches.into_iter().enumerate() {
                    let selected = i == self.command_index;
                    let response = wiz_ui::Row::new(label)
                        .icon(icon)
                        .chosen(selected)
                        .clickable()
                        .show_with(ui, |ui| {
                            if !hint.is_empty() {
                                ui.weak(format!("{key}+{hint}"));
                            }
                        })
                        .response;
                    if selected && (reset || down || up) {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() || selected && enter {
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
                            "Reload vault" => {
                                if self.flush() {
                                    self.load(self.root.clone());
                                }
                            }
                            _ => unreachable!(),
                        }
                        break;
                    }
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            ui.weak(format!("{} of {count}", self.command_index + 1));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak("↑ ↓  Select      Enter  Run      Esc  Close");
            });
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
                if ui
                    .add(wiz_ui::Button::primary(
                        Icon::Edit,
                        "Rename and update links",
                    ))
                    .clicked()
                    || enter
                {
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
            .add_enabled(
                !name.is_empty(),
                if dialog == Dialog::New {
                    wiz_ui::Button::primary(Icon::Plus, "Create note")
                } else {
                    wiz_ui::Button::primary(Icon::Copy, "Save copy")
                },
            )
            .clicked()
            || (enter && !name.is_empty())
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
