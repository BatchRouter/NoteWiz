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
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name)
        .clicked()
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
        let wide = ui.ctx().content_rect().width() >= 950.;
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
                            if self.prefs.word_count && ui.available_width() > 188. {
                                ui.label(
                                    RichText::new(format!(
                                        "{} words   {} characters",
                                        self.body.split_whitespace().count(),
                                        self.body.chars().count()
                                    ))
                                    .size(12.)
                                    .color(colors.muted),
                                );
                            }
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
        let details_visible = self.right
            && (wide || !self.left)
            && self.current().is_some()
            && self.view != View::Graph;
        if details_visible {
            Panel::right("info")
                .default_size(232.)
                .size_range(170.0..=310.)
                .frame(panel(colors.panel, 14, 9))
                .show_inside(ui, |ui| self.details(ui));
        }
        egui::CentralPanel::default()
            .frame(panel(colors.bg, 0, 0))
            .show_inside(ui, |ui| {
                self.tabs_bar(ui, details_visible, wide);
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
            if self.search_focus && ui.is_enabled() {
                r.request_focus();
                if let Some(mut state) = TextEdit::load_state(ui.ctx(), r.id) {
                    let selected = egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(self.query.chars().count()),
                    );
                    state.cursor.set_char_range(Some(selected));
                    state.store(ui.ctx(), r.id);
                }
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
                self.focus_note(ui);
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
        if self.rows.reveal
            && let Some(i) = self
                .rows
                .entries
                .iter()
                .position(|row| matches!(row,Entry::File(j,_) if self.notes[*j].id==self.id))
        {
            self.rows.reveal = false;
            scroll = scroll.vertical_scroll_offset(
                ((height + 1.) * i as f32 - ui.available_height() / 2.).max(0.),
            );
        }
        if self.rows.entries.is_empty() && searching {
            ui.weak("No matching notes");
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
                            let (r, snippet) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 22.),
                                Sense::click(),
                            );
                            if snippet
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                next = Some(n.id.clone());
                            }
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
            self.focus_note(ui);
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
                    next = Some(format!("/{other}"));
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
            self.focus_note(ui);
        }
        if let Some(t) = tag {
            self.search_focus = true;
            self.query = t;
            self.left = true;
        }
        if let Some(i) = jump {
            self.view = View::Edit;
            self.jump = Some(i);
        }
    }
    pub(super) fn reveal_current(&mut self, ui: &Ui) {
        self.left = true;
        self.query.clear();
        let mut path = self.id.as_str();
        while let Some((folder, _)) = path.rsplit_once('/') {
            self.folded.remove(folder);
            path = folder;
        }
        self.rows.invalidate();
        self.rows.reveal = true;
        ui.ctx().request_repaint();
    }
    fn tabs_bar(&mut self, ui: &mut Ui, visible: bool, wide: bool) {
        let colors = wiz_ui::palette(ui.ctx());
        let mut next = None;
        let mut close = None;
        panel(colors.bg, 8, 5).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                if tool(ui, Icon::Menu, "Toggle explorer   Ctrl+\\", self.left) {
                    self.left = !self.left;
                }
                let details = self.current().is_some();
                let edge = if details {
                    wiz_ui::CONTROL_HEIGHT + ui.spacing().item_spacing.x
                } else {
                    0.
                };
                let width = (ui.available_width() - edge).max(24.);
                let overflow = self.tabs.len() as f32 * 127. > width;
                let space = if overflow {
                    (width - wiz_ui::CONTROL_HEIGHT - 6.).max(60.)
                } else {
                    width
                };
                let count = self.tabs.len().min((space / 127.).floor().max(1.) as usize);
                let current = self
                    .tabs
                    .iter()
                    .position(|t| *t == self.id)
                    .unwrap_or_default();
                let offset = (current + 1).saturating_sub(count);
                let slot = (space / count.max(1) as f32).min(236.);
                let icon = (slot > 172.).then_some(Icon::File);
                let font = wiz_ui::fonts::font(
                    ui.ctx(),
                    egui::TextStyle::Button.resolve(ui.style()).size,
                    wiz_ui::fonts::LABEL,
                );
                let text_width = (slot - if icon.is_some() { 90. } else { 72. }).max(14.);
                ui.allocate_ui_with_layout(
                    vec2(space, wiz_ui::CONTROL_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 3.;
                        for id in self.tabs.iter().skip(offset).take(count) {
                            let active = self.id == *id && self.view != View::Graph;
                            let duplicate = self
                                .tabs
                                .iter()
                                .any(|other| other != id && leaf(other) == leaf(id));
                            let raw = if duplicate { id.as_str() } else { leaf(id) };
                            let label = fit_text(ui, raw, text_width, &font);
                            ui.push_id(id, |ui| {
                                ui.spacing_mut().item_spacing.x = 0.;
                                let tab = ui
                                    .add(wiz_ui::Button::new(
                                        wiz_ui::Role::Tab { selected: active },
                                        icon,
                                        &label,
                                    ))
                                    .on_hover_text(id);
                                let x = ui
                                    .add(wiz_ui::Button::icon(Icon::Close, "Close tab"))
                                    .on_hover_text(format!("Close {id}"));
                                if tab.clicked() {
                                    next = Some(id.clone());
                                }
                                if tab.middle_clicked() || x.clicked() {
                                    close = Some(id.clone());
                                }
                            });
                        }
                    },
                );
                if overflow {
                    let more = ui.add(wiz_ui::Button::icon(Icon::ChevronDown, "All open tabs"));
                    egui::Popup::menu(&more).show(|ui| {
                        ScrollArea::vertical().max_height(275.).show(ui, |ui| {
                            for id in &self.tabs {
                                if ui
                                    .add(wiz_ui::Button::tab(
                                        self.id == *id,
                                        Icon::File,
                                        &short(id, 42),
                                    ))
                                    .on_hover_text(id)
                                    .clicked()
                                {
                                    next = Some(id.clone());
                                    ui.close();
                                }
                            }
                        });
                    });
                }
                if details && tool(ui, Icon::List, "Note details", visible) {
                    self.right = !visible;
                    if self.right {
                        if !wide {
                            self.left = false;
                        }
                        if self.view == View::Graph {
                            self.view = View::Edit;
                        }
                    }
                }
            });
        });
        if let Some(id) = next {
            self.open(id);
            self.focus_note(ui);
        }
        if let Some(id) = close {
            self.close(&id);
            self.focus_note(ui);
        }
    }
}

fn fit_text(ui: &Ui, text: &str, width: f32, font: &egui::FontId) -> String {
    let mut name = short(text, 32);
    let measure = |s: &str| {
        ui.painter()
            .layout_no_wrap(s.to_owned(), font.clone(), Color32::PLACEHOLDER)
            .size()
            .x
    };
    if measure(&name) <= width {
        return name;
    }
    let mut count = name.chars().count();
    while count > 1 {
        count -= 1;
        name = short(text, count);
        if measure(&name) <= width {
            break;
        }
    }
    name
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
    reveal: bool,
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

#[cfg(test)]
mod pointer_tests {
    use super::*;
    use egui::{Context, Event, RawInput};
    struct Harness {
        ctx: Context,
        desk: Desk,
        size: egui::Vec2,
        _tmp: tempfile::TempDir,
    }
    impl Harness {
        fn new(width: f32) -> anyhow::Result<Self> {
            let dir = tempfile::tempdir()?;
            vault::save(
                dir.path(),
                "Welcome",
                "# Start\n\n[[Topic]]\n\n~~~md\n# Hidden\n~~~\n\n## Actual heading\n\n#journal",
                None,
            )?;
            vault::save(dir.path(), "Topic", "distinctive result snippet", None)?;
            let ctx = Context::default();
            ctx.enable_accesskit();
            let desk = Desk::new(dir.path().into());
            Ok(Self {
                ctx,
                desk,
                size: vec2(width, 650.),
                _tmp: dir,
            })
        }
        fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
            self.ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                    events,
                    ..Default::default()
                },
                |ui| self.desk.draw(ui),
            )
        }
        fn click(&mut self, caption: &str) -> anyhow::Result<()> {
            let _ = self.frame(vec![]);
            let out = self.frame(vec![]);
            let Some(tree) = out.platform_output.accesskit_update.as_ref() else {
                anyhow::bail!("Missing accessibility tree");
            };
            let pos = tree
                .nodes
                .iter()
                .find_map(|(_, node)| {
                    let name = node.label().or(node.value())?;
                    if name != caption {
                        return None;
                    }
                    let r = node.bounds()?;
                    Some(pos2(
                        ((r.x0 + r.x1) * 0.5) as f32,
                        ((r.y0 + r.y1) * 0.5) as f32,
                    ))
                })
                .or_else(|| {
                    out.shapes.iter().find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.text() == caption => {
                            Some(t.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                })
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "Missing {caption:?} among {:?}",
                        tree.nodes
                            .iter()
                            .filter_map(|(_, node)| node.label())
                            .collect::<Vec<_>>()
                    )
                })?;
            anyhow::ensure!(
                Rect::from_min_size(egui::Pos2::ZERO, self.size).contains(pos),
                "{caption} out of bounds at {pos}"
            );
            let press = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.frame(vec![Event::PointerMoved(pos), press(true)]);
            self.frame(vec![press(false)]);
            Ok(())
        }
    }

    #[test]
    fn header_buttons_open_real_windows() -> anyhow::Result<()> {
        for width in [760., 1280.] {
            let mut h = Harness::new(width)?;
            for (name, target) in [
                ("Settings", Dialog::Settings),
                ("Accounts & sync", Dialog::Cloud),
                ("New note", Dialog::New),
            ] {
                h.click(name)?;
                anyhow::ensure!(
                    h.desk.dialog == Some(target),
                    "No action after clicking {name} at {width}"
                );
                h.desk.dialog = None;
            }
        }
        Ok(())
    }

    #[test]
    fn details_search_and_note_actions_receive_pointer_input() -> anyhow::Result<()> {
        let mut h = Harness::new(760.)?;
        h.click("Note details")?;
        assert!(h.desk.right && !h.desk.left);
        h.click("Actual heading")?;
        h.frame(vec![Event::Text("Here ".into())]);
        assert!(h.desk.body.contains("Here ## Actual heading"));
        h.click("Notes")?;
        assert!(h.desk.left);
        h.desk.query = "distinctive".into();
        h.click("distinctive result snippet")?;
        assert_eq!(h.desk.id, "Topic");
        h.click("Reading view   Ctrl+E")?;
        assert!(h.desk.view == View::Read);
        h.click("Edit Markdown   Ctrl+E")?;
        assert!(h.desk.view == View::Edit);
        h.click("Note actions")?;
        h.click("Rename or move…")?;
        assert!(h.desk.dialog == Some(Dialog::Rename));
        Ok(())
    }

    #[test]
    fn compact_tabs_never_clip_and_overflow_is_navigable() -> anyhow::Result<()> {
        let mut h = Harness::new(760.)?;
        for name in ["Journal/Field journal", "Projects/Studio garden"] {
            h.desk.create(name.into(), "sample".into());
        }
        let _ = h.frame(vec![]);
        let output = h.frame(vec![]);
        let welcome = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Welcome" => {
                    Some((s.clip_rect, t.visual_bounding_rect()))
                }
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("First compact tab missing"))?;
        assert!(welcome.0.expand(0.5).contains_rect(welcome.1));
        for n in 0..10 {
            h.desk
                .create(format!("Long project title {n}"), "sample".into());
        }
        h.click("All open tabs")?;
        h.click("Welcome")?;
        assert_eq!(h.desk.id, "Welcome");
        Ok(())
    }

    #[test]
    fn clicking_tabs_and_close_keeps_other_tabs_open() -> anyhow::Result<()> {
        let mut h = Harness::new(1280.)?;
        h.desk.open("Topic".into());
        h.click("Welcome")?;
        assert_eq!(h.desk.id, "Welcome");
        h.click("Close tab")?;
        assert_eq!(h.desk.id, "Topic");
        assert_eq!(h.desk.tabs, ["Topic"]);
        Ok(())
    }
}
