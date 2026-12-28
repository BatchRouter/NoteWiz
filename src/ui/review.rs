use super::*;
use std::time::SystemTime;

pub(super) struct Preview {
    pub(super) title: String,
    pub(super) links: usize,
    pub(super) files: Vec<String>,
}

#[derive(Default)]
pub(super) struct Review {
    pub(super) rename: Option<Preview>,
    versions: Vec<vault::Version>,
    selected: Option<usize>,
    preview: String,
    name: String,
    trash: bool,
    filter: String,
    conflicts: Vec<(String, String)>,
    current: usize,
    draft: Option<String>,
    pub(super) image_insert: Option<(String, u64, String)>,
    pub(super) textures: std::collections::HashMap<String, Result<egui::TextureHandle, String>>,
}

#[derive(Clone, Copy)]
enum Keep {
    Local,
    Cloud,
    Merge,
}

fn show_text(ui: &mut Ui, key: impl std::hash::Hash, mut text: &str, height: f32) {
    ScrollArea::vertical()
        .id_salt(key)
        .max_height(height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                TextEdit::multiline(&mut text)
                    .frame(Frame::NONE)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace),
            );
        });
}

fn timestamp(t: SystemTime) -> String {
    jiff::Timestamp::try_from(t)
        .map(|t| {
            t.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

impl Desk {
    pub(super) fn recovery(&mut self, ui: &mut Ui) {
        if self.focus {
            if !self.flush() {
                self.dialog = None;
                return;
            }
            self.focus = false;
            self.review.filter.clear();
            self.review.selected = None;
            self.review.preview.clear();
            self.review.versions = match vault::versions(&self.root) {
                Ok(items) => items,
                Err(err) => {
                    self.error = Some(err.to_string());
                    vec![]
                }
            };
            self.review
                .versions
                .sort_by_key(|v| std::cmp::Reverse(v.modified));
            self.review.trash = self.review.versions.iter().any(|v| v.trashed)
                && !self
                    .review
                    .versions
                    .iter()
                    .any(|v| !v.trashed && v.id == self.id);
        }
        let area = (ui.ctx().content_rect().height() - 258.).clamp(124., 465.);
        let review = &mut self.review;
        ui.horizontal(|ui| {
            let old = review.trash;
            ui.selectable_value(&mut review.trash, false, "Version history");
            ui.selectable_value(&mut review.trash, true, "Trash");
            if old != review.trash {
                review.selected = None;
            }
            ui.add(
                TextEdit::singleline(&mut review.filter)
                    .hint_text("Filter by title")
                    .desired_width(200.),
            );
        });
        let needle = review.filter.to_lowercase();
        let indices: Vec<_> = review
            .versions
            .iter()
            .enumerate()
            .filter(|(_, v)| v.trashed == review.trash && v.id.to_lowercase().contains(&needle))
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            ui.label("No matching versions in this vault.");
            return;
        }
        let mut selected = review
            .selected
            .filter(|i| indices.contains(i))
            .unwrap_or_else(|| {
                indices
                    .iter()
                    .copied()
                    .find(|&i| review.versions[i].id == self.id)
                    .unwrap_or(indices[0])
            });
        ui.columns(2, |columns| {
            ScrollArea::vertical()
                .id_salt("versions")
                .auto_shrink([false, false])
                .max_height(area)
                .show(&mut columns[0], |ui| {
                    for &i in &indices {
                        let v = &review.versions[i];
                        let label = format!("{}\n{}", short(&v.id, 32), timestamp(v.modified));
                        if ui
                            .selectable_label(i == selected, label)
                            .on_hover_text(&v.id)
                            .clicked()
                        {
                            selected = i;
                        }
                    }
                });
            if review.selected != Some(selected) {
                review.selected = Some(selected);
                let version = &review.versions[selected];
                review.name = format!("{} restored", version.id);
                review.preview = match vault::read_version(&self.root, version) {
                    Ok(body) => {
                        self.error = None;
                        body
                    }
                    Err(e) => {
                        self.error = Some(e.to_string());
                        String::new()
                    }
                };
            }
            show_text(
                &mut columns[1],
                ("version", selected),
                &review.preview,
                area,
            );
        });
        ui.separator();
        ui.label("Restore to a new note");
        let mut restore = false;
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut review.name).desired_width(ui.available_width() - 145.),
            );
            restore = ui.button("Restore copy").clicked();
        });
        if restore {
            let name = review.name.trim().trim_end_matches(".md").to_owned();
            match vault::restore(&self.root, &review.versions[selected], &name) {
                Ok(()) => {
                    self.dialog = None;
                    self.account.changed();
                    self.id = name;
                    self.view = View::Edit;
                    self.load(self.root.clone());
                }
                Err(e) => self.error = Some(e.to_string()),
            }
        }
    }

    pub(super) fn conflicts(&mut self, ui: &mut Ui) {
        if self.focus {
            if !self.flush() {
                self.dialog = None;
                return;
            }
            self.focus = false;
            self.review.conflicts = self
                .notes
                .iter()
                .filter(|n| n.id.starts_with("Conflicts/"))
                .filter_map(|n| {
                    crate::sync::original_for_conflict(&self.root, &n.id)
                        .map(|id| (n.id.clone(), id))
                })
                .collect();
            self.review.current = self
                .review
                .conflicts
                .iter()
                .position(|(copy, source)| *copy == self.id || *source == self.id)
                .unwrap_or_default();
            self.review.draft = None;
        }
        let review = &mut self.review;
        if review.conflicts.is_empty() {
            ui.label("No sync conflicts to review in this vault.");
            return;
        }
        let mut selected = review.current;
        let width = ui.available_width();
        ui.horizontal(|ui| {
            ui.label(format!("{} of {}", selected + 1, review.conflicts.len()));
            ui.add_enabled_ui(review.draft.is_none(), |ui| {
                egui::ComboBox::from_id_salt("cloud copies")
                    .width(width - 120.)
                    .selected_text(short(&review.conflicts[selected].0, 55))
                    .show_ui(ui, |ui| {
                        for (i, (copy, _)) in review.conflicts.iter().enumerate() {
                            ui.selectable_value(&mut selected, i, copy);
                        }
                    });
            });
        });
        if selected != review.current {
            review.current = selected;
            review.draft = None;
        }
        let (copy, source) = &review.conflicts[selected];
        let Some(remote) = self.notes.iter().find(|n| n.id == *copy) else {
            return;
        };
        let Some(local) = self.notes.iter().find(|n| n.id == *source) else {
            ui.label(format!(
                "{} is missing. Rename the cloud copy to keep it as a regular note.",
                short(source, 42)
            ));
            if ui.button("Open cloud copy").clicked() {
                let id = copy.clone();
                self.dialog = None;
                self.open(id);
            }
            return;
        };
        let height = (ui.ctx().content_rect().height() - 272.).clamp(118., 475.);
        ui.columns(2, |cols| {
            cols[0]
                .label(RichText::new(format!("Original · {}", short(source, 25))).strong())
                .on_hover_text(source);
            cols[1]
                .label(RichText::new("Cloud copy").strong())
                .on_hover_text(copy);
            let section = if review.draft.is_some() {
                height * 0.40
            } else {
                height
            };
            show_text(&mut cols[0], (source, "before"), &local.body, section);
            show_text(&mut cols[1], (copy, "after"), &remote.body, section);
        });
        let mut action = None;
        if let Some(draft) = &mut review.draft {
            ui.strong("Merged note");
            ScrollArea::vertical()
                .max_height(height * 0.55)
                .id_salt(("merge", selected))
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(draft)
                            .desired_rows(5)
                            .desired_width(f32::INFINITY)
                            .id_salt(("merge draft", copy)),
                    );
                });
            ui.horizontal(|ui| {
                if ui.button("Save merged note").clicked() {
                    action = Some(Keep::Merge);
                }
                if ui.button("Cancel merge").clicked() {
                    review.draft = None;
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Keep original").clicked() {
                    action = Some(Keep::Local);
                }
                if ui.button("Keep cloud copy").clicked() {
                    action = Some(Keep::Cloud);
                }
                if ui.button("Edit a merge").clicked() {
                    review.draft = Some(format!("{}\n\n{}", local.body, remote.body));
                }
                if ui.button("Leave both").clicked() {
                    self.dialog = None;
                }
            });
        }
        ui.label(
            "Resolving moves the conflict copy to Trash. Previous edits stay in version history.",
        );
        if let Some(choice) = action {
            let result = vault::resolve_conflict(
                &self.root,
                local,
                remote,
                match choice {
                    Keep::Local => &local.body,
                    Keep::Cloud => &remote.body,
                    Keep::Merge => review.draft.as_deref().unwrap_or(&local.body),
                },
            );
            match result {
                Ok(()) => {
                    self.account.changed();
                    self.id = source.clone();
                    self.view = View::Edit;
                    self.dialog = None;
                    self.load(self.root.clone());
                }
                Err(err) => self.error = Some(err.to_string()),
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, RawInput};
    fn frame(ctx: &Context, desk: &mut Desk, events: Vec<Event>) -> egui::FullOutput {
        ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(760., 500.))),
                events,
                ..Default::default()
            },
            |ui| desk.draw(ui),
        )
    }
    fn click(ctx: &Context, desk: &mut Desk, label: &str) -> anyhow::Result<()> {
        frame(ctx, desk, vec![]);
        let output = frame(ctx, desk, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("Missing dialog button {label}"))?;
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(ctx, desk, vec![Event::PointerMoved(pos), button(true)]);
        frame(ctx, desk, vec![button(false)]);
        Ok(())
    }

    #[test]
    fn history_and_trash_restore_as_new_then_rename_with_links() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        vault::save(root, "Welcome", "older", None)?;
        vault::save(root, "Welcome", "current", Some("older"))?;
        let mut desk = Desk::new(root.to_path_buf());
        let ctx = Context::default();
        desk.prompt(Dialog::Recovery, "");
        frame(&ctx, &mut desk, vec![]);
        assert_eq!(desk.review.preview, "older");
        desk.review.name = "Restored".to_string();
        click(&ctx, &mut desk, "Restore copy")?;
        assert_eq!(std::fs::read_to_string(root.join("Restored.md"))?, "older");
        assert_eq!(std::fs::read_to_string(root.join("Welcome.md"))?, "current");
        desk.prompt(Dialog::Trash, "");
        click(&ctx, &mut desk, "Move to trash")?;
        assert!(!root.join("Restored.md").exists());
        desk.prompt(Dialog::Recovery, "");
        click(&ctx, &mut desk, "Trash")?;
        frame(&ctx, &mut desk, vec![]);
        assert_eq!(desk.review.preview, "older");
        desk.review.name = "Recovered".to_string();
        click(&ctx, &mut desk, "Restore copy")?;
        vault::save(root, "Reference", "[[Recovered]]", None)?;
        desk.load(root.into());
        desk.prompt(Dialog::Rename, "Moved");
        click(&ctx, &mut desk, "Rename and update links")?;
        assert_eq!(desk.id, "Moved");
        assert_eq!(std::fs::read_to_string(root.join("Moved.md"))?, "older");
        assert!(std::fs::read_to_string(root.join("Reference.md"))?.contains("Moved"));
        Ok(())
    }

    #[test]
    fn resolve_cloud_copy_through_compare_and_edit() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let cloud = "Conflicts/Welcome - Cloud 123456789abc-1";
        vault::save(root, "Welcome", "Mine", None)?;
        vault::save(root, cloud, "Theirs", None)?;
        std::fs::create_dir_all(root.join(".notewiz"))?;
        let manifest = serde_json::json!({"account":"test","vault":"test","hashes":{},"conflicts":{(cloud):"Welcome"}});
        std::fs::write(root.join(".notewiz/Google.json"), manifest.to_string())?;
        let mut desk = Desk::new(root.into());
        let ctx = Context::default();
        desk.prompt(Dialog::Conflicts, "");
        click(&ctx, &mut desk, "Edit a merge")?;
        assert_eq!(desk.review.draft.as_deref(), Some("Mine\n\nTheirs"));
        desk.review.draft = Some("Merged safely".to_string());
        click(&ctx, &mut desk, "Save merged note")?;
        assert_eq!(
            std::fs::read_to_string(root.join("Welcome.md"))?,
            "Merged safely"
        );
        assert!(!root.join(format!("{cloud}.md")).exists());
        assert!(
            vault::versions(root)?
                .iter()
                .any(|v| v.trashed && v.id == cloud)
        );
        Ok(())
    }
}
