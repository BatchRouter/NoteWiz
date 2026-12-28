use super::*;
fn panel(color: Color32, x: i8, y: i8) -> Frame {
    Frame::new()
        .fill(color)
        .inner_margin(egui::Margin::symmetric(x, y))
}
fn heading(ui: &mut Ui, title: &str) {
    let colors = wiz_ui::palette(ui.ctx());
    ui.add_space(12.);
    ui.label(RichText::new(title).size(12.).strong().color(colors.muted));
    ui.add_space(4.);
}
fn row(ui: &mut Ui, icon: Icon, name: &str, selected: bool, depth: usize) -> bool {
    let colors = wiz_ui::palette(ui.ctx());
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let p = ui.painter();
    if selected || response.hovered() {
        p.rect_filled(
            r,
            5,
            if selected {
                colors.active
            } else {
                colors.hover
            },
        );
    }
    let c = if selected { colors.accent } else { colors.text };
    let x = r.left() + 15. + depth as f32 * 13.;
    draw(
        ui,
        pos2(x, r.center().y),
        icon,
        if selected {
            colors.accent
        } else {
            colors.muted
        },
    );
    let max = ((r.right() - x - 19.) / 7.5).max(4.) as usize;
    p.text(
        pos2(x + 16., r.center().y),
        egui::Align2::LEFT_CENTER,
        short(name, max),
        egui::FontId::proportional(14.),
        c,
    );
    response.on_hover_text(name).clicked()
}

impl Desk {
    pub(super) fn workspace(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        let compact = ui.available_width() < 1010.;
        use wiz_ui::Button;
        wiz_ui::Header::new(wiz_ui::Product::NoteWiz)
            .window()
            .show_inside(ui, |bar| {
                bar.leading(|ui| {
                    if ui
                        .add(Button::primary(Icon::Plus, "New note"))
                        .on_hover_text("Ctrl+N")
                        .clicked()
                    {
                        self.prompt(Dialog::New, "");
                    }
                    let today = Button::quiet(Icon::Calendar, "Today");
                    if ui
                        .add(if compact { today.icon_only() } else { today })
                        .on_hover_text("Daily note   Ctrl+D")
                        .clicked()
                    {
                        self.daily();
                    }
                    let graph = Button::tab(self.view == View::Graph, Icon::Network, "Graph");
                    if ui
                        .add(if compact { graph.icon_only() } else { graph })
                        .on_hover_text("Graph view   Ctrl+G")
                        .clicked()
                    {
                        self.view = if self.view == View::Graph {
                            View::Edit
                        } else {
                            View::Graph
                        };
                    }
                });
                bar.trailing(|ui| {
                    if tool(ui, Icon::Settings, "Settings", false) {
                        self.prompt(Dialog::Settings, "");
                    }
                    let sync = Button::quiet(Icon::Drive, "Accounts & sync");
                    if ui
                        .add(if compact { sync.icon_only() } else { sync })
                        .clicked()
                    {
                        self.prompt(Dialog::Cloud, "");
                    }
                    if tool(ui, Icon::Keyboard, "Command palette   Ctrl+P", false) {
                        self.prompt(Dialog::Commands, "");
                    }
                    if tool(ui, Icon::Search, "Find notes   Ctrl+O", false) {
                        self.left = true;
                        self.search_focus = true;
                    }
                    if !compact
                        && tool(ui, Icon::Refresh, "Reload from disk   Ctrl+R", false)
                        && self.flush()
                    {
                        self.load(self.root.clone());
                    }
                });
            });
        let wide = ui.available_width() > 945.;
        Panel::bottom("status")
            .exact_size(34.)
            .resizable(false)
            .frame(panel(colors.bg, 12, 2))
            .show_inside(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    ui.spacing_mut().button_padding.y = 3.;
                    if let Some(message) = &self.error {
                        ui.colored_label(colors.danger, short(message, 56))
                            .on_hover_text(message);
                        if self.dirty.is_some() {
                            if ui.small_button("Save copy").clicked() {
                                self.prompt(Dialog::SaveCopy, &format!("{} copy", self.id));
                            }
                            if ui.small_button("Reload…").clicked() {
                                self.prompt(Dialog::Discard, "");
                            }
                        } else if ui.small_button("Dismiss").clicked() {
                            self.error = None;
                        }
                    } else {
                        let status = self.sync_label();
                        if ui
                            .button(
                                RichText::new(short(&status, 45))
                                    .size(12.)
                                    .color(colors.muted),
                            )
                            .on_hover_text(&status)
                            .clicked()
                        {
                            self.prompt(Dialog::Cloud, "");
                        }
                        ui.label(
                            RichText::new(format!("  {} notes", self.notes.len()))
                                .size(12.)
                                .color(colors.muted),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !self.id.is_empty() {
                            ui.label(
                                RichText::new(if self.dirty.is_some() {
                                    "Unsaved"
                                } else {
                                    "Saved"
                                })
                                .size(12.)
                                .color(colors.success),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} words    {} characters   ",
                                    self.body.split_whitespace().count(),
                                    self.body.chars().count()
                                ))
                                .size(12.)
                                .color(colors.muted),
                            );
                        }
                    });
                });
            });
        if self.left {
            Panel::left("explorer")
                .default_size(232.)
                .size_range(168.0..=340.)
                .frame(panel(colors.panel, 10, 9))
                .show_inside(ui, |ui| self.explorer(ui));
        }
        if self.right
            && (wide || !self.left && ui.available_width() > 640.)
            && self.current().is_some()
            && self.view != View::Graph
        {
            Panel::right("info")
                .default_size(232.)
                .size_range(170.0..=310.)
                .frame(panel(colors.panel, 14, 9))
                .show_inside(ui, |ui| self.details(ui));
        }
        egui::CentralPanel::default()
            .frame(panel(colors.bg, 0, 0))
            .show_inside(ui, |ui| {
                self.tabs_bar(ui);
                self.editor(ui);
            });
    }
    fn explorer(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        ui.horizontal(|ui| {
            if tool(ui, Icon::Folder, "Open another folder", false) {
                self.select_folder();
            }
            let name = self.root.file_name().unwrap_or_default().to_string_lossy();
            if ui
                .button(
                    RichText::new(short(
                        &name,
                        ((ui.available_width() - 54.) / 8.).max(6.) as usize,
                    ))
                    .strong()
                    .size(15.),
                )
                .on_hover_text(self.root.display().to_string())
                .clicked()
            {
                self.select_folder();
            }
        });
        ui.add_space(7.);
        ui.horizontal(|ui| {
            let r = ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Search notes, #tags")
                    .margin(egui::Margin::symmetric(8, 7))
                    .desired_width((ui.available_width() - 35.).max(70.)),
            );
            if self.search_focus {
                r.request_focus();
                self.search_focus = false;
            }
            if !self.query.is_empty()
                && (tool(ui, Icon::Close, "Clear", false)
                    || ui.input(|i| i.key_pressed(Key::Escape)))
            {
                self.query.clear();
            }
            if r.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && !self.query.is_empty()
                && let Some(&first) = self.index.search(&self.query).first()
            {
                self.open(self.notes[first].id.clone());
            }
        });
        let searching = !self.query.is_empty();
        heading(ui, if searching { "SEARCH RESULTS" } else { "FILES" });
        self.rows
            .prepare(&self.notes, &self.index, &self.query, &self.folded);
        let mut next = None;
        let mut toggle = None;
        let height = if searching { 51. } else { 28. };
        ui.spacing_mut().item_spacing.y = 1.;
        let mut scroll = ScrollArea::vertical().id_salt("notes");
        if self.rows.reset_scroll {
            scroll = scroll.vertical_scroll_offset(0.);
            self.rows.reset_scroll = false;
        }
        scroll.show_rows(ui, height, self.rows.entries.len(), |ui, range| {
            for i in range {
                match &self.rows.entries[i] {
                    Entry::Folder(path, depth) => {
                        if row(ui, Icon::Folder, leaf(path), false, *depth) {
                            toggle = Some(path.clone());
                        }
                    }
                    Entry::File(index, depth) => {
                        let n = &self.notes[*index];
                        if row(
                            ui,
                            Icon::File,
                            if searching { &n.id } else { leaf(&n.id) },
                            n.id == self.id,
                            *depth,
                        ) {
                            next = Some(n.id.clone());
                        }
                        if searching {
                            let line = n
                                .body
                                .lines()
                                .find(|line| line.to_lowercase().contains(&self.rows.query))
                                .or_else(|| n.body.lines().find(|line| !line.trim().is_empty()))
                                .unwrap_or("");
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 22.),
                                Sense::hover(),
                            );
                            ui.painter_at(r).text(
                                r.left_center() + vec2(12., 0.),
                                egui::Align2::LEFT_CENTER,
                                short(line.trim(), 48),
                                egui::FontId::proportional(12.),
                                colors.muted,
                            );
                        }
                    }
                }
            }
        });
        if let Some(path) = toggle {
            if !self.folded.remove(&path) {
                self.folded.insert(path);
            }
            self.rows.invalidate();
        }
        if let Some(id) = next {
            self.open(id);
        }
    }
    fn details(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        let n = self.current().unwrap();
        let mut next = None;
        let mut tag = None;
        let mut jump = None;
        ScrollArea::vertical().id_salt("details").show(ui, |ui| {
            heading(ui, "OUTLINE");
            if n.headings.is_empty() {
                ui.colored_label(colors.muted, "No headings");
            }
            for (i, (level, title)) in n.headings.iter().enumerate() {
                if row(
                    ui,
                    Icon::ChevronRight,
                    title,
                    false,
                    level.saturating_sub(1),
                ) {
                    jump = Some(i);
                }
            }
            heading(ui, "LINKS");
            for target in &n.links {
                if row(ui, Icon::File, target, false, 0) {
                    next = Some(target.clone());
                }
            }
            if n.links.is_empty() {
                ui.colored_label(colors.muted, "Type [[note]] to link");
            }
            heading(ui, "BACKLINKS");
            let incoming = self.index.backlinks(&self.id);
            for other in incoming {
                if row(ui, Icon::File, other, false, 0) {
                    next = Some(other.to_string());
                }
            }
            if incoming.is_empty() {
                ui.colored_label(colors.muted, "No incoming links");
            }
            heading(ui, "TAGS");
            ui.horizontal_wrapped(|ui| {
                for t in &n.tags {
                    if ui
                        .button(RichText::new(format!("#{t}")).color(colors.accent))
                        .clicked()
                    {
                        tag = Some(format!("#{t}"));
                    }
                }
            });
            if n.tags.is_empty() {
                ui.colored_label(colors.muted, "No tags");
            }
        });
        if let Some(target) = next {
            self.follow(&target);
        }
        if let Some(t) = tag {
            self.query = t;
            self.left = true;
        }
        if let Some(i) = jump {
            self.view = View::Edit;
            self.jump = Some(i);
        }
    }
    fn tabs_bar(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        panel(colors.bg, 8, 5).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if tool(ui, Icon::Menu, "Toggle explorer   Ctrl+\\", self.left) {
                    self.left = !self.left;
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tool(ui, Icon::List, "Note details", self.right) {
                        self.right = !self.right;
                        if self.right && ui.ctx().content_rect().width() < 950. {
                            self.left = false;
                        }
                    }
                    let mut next = None;
                    let mut close = None;
                    ScrollArea::horizontal()
                        .id_salt("tabs")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), 32.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    for id in &self.tabs {
                                        let active = self.id == *id && self.view != View::Graph;
                                        panel(colors.bg, 7, 0).corner_radius(6).show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let r = ui
                                                    .button(
                                                        RichText::new(short(leaf(id), 24))
                                                            .color(if active {
                                                                colors.text
                                                            } else {
                                                                colors.muted
                                                            })
                                                            .size(14.),
                                                    )
                                                    .on_hover_text(id);
                                                if r.clicked() {
                                                    next = Some(id.clone());
                                                }
                                                if r.middle_clicked()
                                                    || tool(ui, Icon::Close, "Close tab", false)
                                                {
                                                    close = Some(id.clone());
                                                }
                                            });
                                        });
                                    }
                                },
                            );
                        });
                    if let Some(id) = next {
                        self.open(id);
                    }
                    if let Some(id) = close {
                        self.close(&id);
                    }
                });
            });
        });
    }
}

enum Entry {
    Folder(String, usize),
    File(usize, usize),
}

#[derive(Default)]
pub(super) struct Rows {
    entries: Vec<Entry>,
    valid: bool,
    query: String,
    reset_scroll: bool,
}
impl Rows {
    pub(super) fn invalidate(&mut self) {
        self.valid = false;
    }
    pub(super) fn invalidate_search(&mut self) {
        if !self.query.is_empty() {
            self.invalidate();
        }
    }
    fn prepare(
        &mut self,
        notes: &[Note],
        index: &vault::LinkIndex,
        query: &str,
        folded: &BTreeSet<String>,
    ) {
        let q = query.to_lowercase();
        if self.valid && self.query == q {
            return;
        }
        self.reset_scroll = self.query != q;
        self.query = q;
        self.valid = true;
        self.entries.clear();
        if !query.is_empty() {
            self.entries.extend(
                index
                    .search(query)
                    .into_iter()
                    .map(|idx| Entry::File(idx, 0)),
            );
            return;
        }
        let mut shown = BTreeSet::new();
        'files: for (i, n) in notes.iter().enumerate() {
            let mut depth = 0;
            for (end, _) in n.id.match_indices('/') {
                let path = &n.id[..end];
                if shown.insert(path) {
                    self.entries.push(Entry::Folder(path.into(), depth));
                }
                if folded.contains(path) {
                    continue 'files;
                }
                depth += 1;
            }
            self.entries.push(Entry::File(i, depth));
        }
    }
}
