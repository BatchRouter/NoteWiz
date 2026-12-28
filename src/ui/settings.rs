use super::*;
use serde::{Deserialize, Serialize};
use wiz_ui::{
    Button,
    settings::{SettingsPage, SettingsView, SettingsWindow, settings_card as card},
};

const PAGES: &[SettingsPage] = &[
    SettingsPage {
        id: "appearance",
        title: "Appearance",
        keywords: &[
            "colors",
            "theme",
            "purple",
            "shellwiz",
            "status",
            "word count",
        ],
    },
    SettingsPage {
        id: "editor",
        title: "Editor",
        keywords: &[
            "type",
            "font",
            "size",
            "autosave",
            "text",
            "monospace",
            "line width",
        ],
    },
    SettingsPage {
        id: "vault",
        title: "Vault",
        keywords: &[
            "folder", "path", "backups", "files", "history", "trash", "restore", "notes",
        ],
    },
    SettingsPage {
        id: "sync",
        title: "Accounts & sync",
        keywords: &[
            "cloud",
            "google",
            "drive",
            "github",
            "sign in",
            "recovery key",
            "encrypted",
            "token",
        ],
    },
    SettingsPage {
        id: "shortcuts",
        title: "Shortcuts",
        keywords: &["keyboard", "keys", "commands", "hotkeys"],
    },
    SettingsPage {
        id: "about",
        title: "About",
        keywords: &[
            "license", "help", "privacy", "version", "updates", "website",
        ],
    },
];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub(super) struct Preferences {
    pub font_size: u8,
    pub mono: bool,
    pub line_width: bool,
    pub word_count: bool,
    pub autosave_ms: u64,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            font_size: 16,
            mono: false,
            line_width: true,
            word_count: true,
            autosave_ms: 450,
        }
    }
}
impl Preferences {
    fn path() -> Option<PathBuf> {
        Some(theme_file()?.with_file_name("editor.json"))
    }
    fn read(path: &std::path::Path) -> Option<Self> {
        let mut prefs: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        if !matches!(prefs.font_size, 14 | 16 | 18 | 20) {
            prefs.font_size = 16;
        }
        if !matches!(prefs.autosave_ms, 450 | 1000 | 2000) {
            prefs.autosave_ms = 450;
        }
        Some(prefs)
    }
    pub(super) fn load() -> Self {
        Self::path()
            .and_then(|path| Self::read(&path))
            .unwrap_or_default()
    }
    fn save(self, file: &std::path::Path) -> anyhow::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        wiz_base::save::replace(file, &serde_json::to_vec(&self)?)?;
        Ok(())
    }
}
fn page_icon(id: &str) -> Icon {
    match id {
        "appearance" => Icon::Display,
        "editor" => Icon::Text,
        "vault" => Icon::Folder,
        "sync" => Icon::Drive,
        "shortcuts" => Icon::Keyboard,
        _ => Icon::Info,
    }
}
impl Desk {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context, dialog: Dialog) {
        if self.focus {
            self.focus = false;
            if matches!(
                dialog,
                Dialog::Cloud | Dialog::SyncGoogle | Dialog::SyncGithub
            ) {
                self.pages = wiz_ui::settings::SettingsState::on_page("sync");
            }
        }
        let mut pages = std::mem::take(&mut self.pages);
        let before = self.prefs;
        let palette = wiz_ui::palette(ctx);
        let groups = [("WORKSPACE", &PAGES[..4]), ("REFERENCE", &PAGES[4..])];
        let close = SettingsWindow::new()
            .size(900., 556.)
            .title("Settings")
            .show(ctx, |ui| {
                SettingsView::new(&groups)
                    .pictures(&|p, r, id| {
                        wiz_ui::icons::paint(p, r, page_icon(id), palette.accent, palette.accent)
                    })
                    .show(ui, &mut pages, |ui, id| {
                        ui.spacing_mut().item_spacing.y = 8.;
                        if id == "sync" {
                            if !matches!(dialog, Dialog::SyncGoogle | Dialog::SyncGithub) {
                                self.dialog = Some(Dialog::Cloud);
                                self.accounts(ui);
                            } else {
                                self.confirm_sync(ui, dialog);
                            }
                        } else {
                            self.dialog = Some(Dialog::Settings);
                            if let Some(err) = &self.settings_error {
                                ui.colored_label(palette.danger, err);
                            }
                            match id {
                                "appearance" => self.appearance(ui),
                                "editor" => self.editor_settings(ui),
                                "vault" => self.vault_settings(ui),
                                "shortcuts" => shortcuts(ui),
                                _ => about(ui),
                            }
                        }
                    });
            });
        self.pages = pages;
        if self.prefs != before && !cfg!(test) {
            let result = Preferences::path()
                .ok_or_else(|| anyhow::anyhow!("No local configuration folder"))
                .and_then(|path| self.prefs.save(&path));
            self.settings_error = result
                .err()
                .map(|e| format!("Could not save your preferences. {e}"));
        }
        if close {
            self.dialog = None;
        }
    }
    fn appearance(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        card(
            ui,
            "Color theme",
            Some("Choose where NoteWiz gets its window and editor colors."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (shared, label, icon) in [
                        (false, "NoteWiz", Icon::Moon),
                        (true, "Follow ShellWiz", Icon::Display),
                    ] {
                        if ui
                            .add(Button::tab(self.shared_theme == shared, icon, label))
                            .clicked()
                            && shared != self.shared_theme
                        {
                            let result = if cfg!(test) {
                                Ok(())
                            } else {
                                theme_file()
                                    .ok_or_else(|| anyhow::anyhow!("No settings folder"))
                                    .and_then(|file| save_theme(&file, shared))
                            };
                            match result {
                                Ok(()) => {
                                    self.shared_theme = shared;
                                    apply_theme(ui.ctx(), shared);
                                    self.settings_error = None;
                                }
                                Err(err) => self.settings_error = Some(err.to_string()),
                            }
                        }
                    }
                });
                ui.add_space(2.);
                Frame::new()
                    .fill(colors.bg)
                    .corner_radius(7)
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Field notes")
                                    .size(17.)
                                    .strong()
                                    .color(colors.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for c in [colors.accent, colors.success, colors.text, colors.muted]
                                {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(14., 14.), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 6., c);
                                }
                            });
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.;
                            ui.label("Plan the next walk in ");
                            ui.colored_label(colors.accent, "[[Garden]]");
                            ui.label("  ");
                            ui.colored_label(colors.success, "#ideas");
                        });
                    });
                if self.shared_theme {
                    ui.small("Uses your ShellWiz colors when available. Otherwise, NoteWiz keeps its own theme.");
                }
            },
        );
        card(
            ui,
            "Status bar",
            Some("Keep writing statistics in view as you type."),
            |ui| {
                wiz_ui::switch(
                    ui,
                    &mut self.prefs.word_count,
                    "Show word and character counts",
                );
            },
        );
    }
    fn editor_settings(&mut self, ui: &mut Ui) {
        card(
            ui,
            "Text size",
            Some("Applies to editing and reading."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (n, label) in [(14, "14"), (16, "16"), (18, "18"), (20, "20")] {
                        wiz_ui::radio_value(ui, &mut self.prefs.font_size, n, label);
                    }
                });
                let text = RichText::new("The first page of a new notebook.")
                    .size(self.prefs.font_size as f32);
                ui.label(if self.prefs.mono {
                    text.monospace()
                } else {
                    text
                });
            },
        );
        card(ui, "Writing space", None, |ui| {
            wiz_ui::switch(
                ui,
                &mut self.prefs.mono,
                "Use a monospace font while editing",
            );
            wiz_ui::switch(
                ui,
                &mut self.prefs.line_width,
                "Limit line length on wide screens",
            );
        });
        card(
            ui,
            "Autosave",
            Some("Save after you pause typing. You can also save immediately."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (n, label) in [(450, "450 ms"), (1000, "1 second"), (2000, "2 seconds")] {
                        wiz_ui::radio_value(ui, &mut self.prefs.autosave_ms, n, label);
                    }
                });
            },
        );
    }
    fn vault_settings(&mut self, ui: &mut Ui) {
        let name = self
            .root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        card(ui, "Current vault", None, |ui| {
            ui.strong(&name);
            ui.add(egui::Label::new(self.root.display().to_string()).wrap());
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !self.sync.busy(),
                        Button::secondary(Icon::Folder, "Open another folder"),
                    )
                    .on_disabled_hover_text("Wait for sync to finish.")
                    .clicked()
                {
                    let root = self.root.clone();
                    self.select_folder();
                    if self.root != root || self.dirty.is_some() {
                        self.dialog = None;
                    }
                }
                if ui.add(Button::quiet(Icon::Refresh, "Reload")).clicked() {
                    if self.flush() {
                        self.load(self.root.clone());
                    }
                    self.dialog = None;
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(wiz_ui::palette(ui.ctx()).danger, e);
            }
        });
        card(
            ui,
            "Recovery",
            Some(
                "Restore a previous version or a deleted note as a new file. History and trash stay on this device.",
            ),
            |ui| {
                if ui
                    .add(Button::secondary(Icon::Recovery, "History & trash"))
                    .clicked()
                {
                    self.prompt(Dialog::Recovery, "");
                }
                if self.notes.iter().any(|n| n.id.starts_with("Conflicts/"))
                    && ui
                        .add(Button::secondary(Icon::Link, "Review sync conflicts"))
                        .clicked()
                {
                    self.prompt(Dialog::Conflicts, "");
                }
            },
        );
    }
}
fn shortcuts(ui: &mut Ui) {
    let key = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    for (group, bindings) in [
        (
            "Notes",
            &[
                ("New note", "N"),
                ("Today's note", "D"),
                ("Save", "S"),
                ("Close tab", "W"),
                ("Paste image", "Shift+V"),
            ][..],
        ),
        (
            "Navigation",
            &[
                ("Search notes", "O"),
                ("Command palette", "P"),
                ("Toggle reading view", "E"),
                ("Graph view", "G"),
                ("Toggle explorer", "\\"),
                ("Reload vault", "R"),
                ("Settings", ","),
            ][..],
        ),
    ] {
        card(ui, group, None, |ui| {
            for &(label, k) in bindings {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.monospace(format!("{key}+{k}"));
                    });
                });
            }
        });
    }
}
fn about(ui: &mut Ui) {
    card(
        ui,
        concat!("NoteWiz ", env!("CARGO_PKG_VERSION")),
        Some("A free Markdown notebook from BatchRouter."),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.hyperlink_to("Website", "https://batchrouter.github.io/NoteWiz/");
                ui.hyperlink_to(
                    "Releases",
                    "https://github.com/BatchRouter/NoteWiz/releases",
                );
                ui.hyperlink_to(
                    "Report an issue",
                    "https://github.com/BatchRouter/NoteWiz/issues",
                );
                ui.hyperlink_to(
                    "Apache 2.0",
                    "https://github.com/BatchRouter/NoteWiz/blob/main/LICENSE",
                );
            });
        },
    );
    card(
        ui,
        "Your data",
        Some(
            "Local files stay readable in your vault. If you enable sync, NoteWiz encrypts the cloud copy before sending it to your provider.",
        ),
        |ui| {
            ui.hyperlink_to(
                "Read the sync and recovery guide",
                "https://github.com/BatchRouter/NoteWiz/blob/main/CLOUD.md",
            );
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_roundtrip_and_reject_invalid_values() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("prefs.json");
        let p = Preferences {
            font_size: 20,
            mono: true,
            autosave_ms: 2000,
            ..Default::default()
        };
        p.save(&path)?;
        assert_eq!(Preferences::read(&path), Some(p));
        std::fs::write(&path, r#"{"font_size":0,"autosave_ms":0}"#)?;
        assert_eq!(Preferences::read(&path), Some(Preferences::default()));
        Ok(())
    }
}
