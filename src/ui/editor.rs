use super::*;
use regex::Regex;
use std::sync::LazyLock;

impl Desk {
    pub(super) fn editor(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        ui.add_space(5.);
        ui.horizontal(|ui| {
            ui.add_space(12.);
            let actions = if self.id.is_empty() {
                0.
            } else {
                3. * wiz_ui::CONTROL_HEIGHT + 30.
            };
            let width = (ui.available_width() - actions).max(16.);
            if self.view == View::Graph {
                ui.heading("Graph view");
            } else if !self.id.is_empty() {
                let folder = self.id.rsplit_once('/').map_or("Notes", |(p, _)| p);
                let label = leaf(&self.id).to_owned();
                let (r, _) =
                    ui.allocate_exact_size(vec2(width, wiz_ui::CONTROL_HEIGHT), Sense::hover());
                let font = egui::FontId::proportional(14.);
                let mut start = r.left();
                if r.width() > 148. {
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        folder.into(),
                        font.clone(),
                        colors.muted,
                    );
                    job.wrap.max_width = (width * 0.43).max(44.);
                    job.wrap.max_rows = 1;
                    let parent = ui.fonts_mut(|f| f.layout_job(job));
                    let rect = Rect::from_min_size(r.min, vec2(parent.size().x + 8., r.height()));
                    let response = ui
                        .interact(rect, ui.id().with("reveal note"), Sense::click())
                        .on_hover_text("Show in explorer")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Button,
                            ui.is_enabled(),
                            "Show in explorer",
                        )
                    });
                    if response.hovered() {
                        ui.painter().rect_filled(rect, 4, colors.hover);
                    }
                    ui.painter()
                        .galley(rect.center() - parent.size() * 0.5, parent, colors.muted);
                    if response.clicked() {
                        self.reveal_current(ui);
                    }
                    let chevron = Rect::from_center_size(
                        pos2(rect.right() + 11., r.center().y),
                        vec2(18., 18.),
                    );
                    draw(ui, chevron.center(), Icon::ChevronRight, colors.muted);
                    start = chevron.right() + 5.;
                }
                let rect = Rect::from_min_max(pos2(start, r.top()), r.max);
                let mut job = egui::text::LayoutJob::simple_singleline(label, font, colors.text);
                job.wrap.max_width = rect.width().max(1.);
                job.wrap.max_rows = 1;
                let title = ui.fonts_mut(|f| f.layout_job(job));
                ui.painter_at(rect).galley(
                    rect.left_center() - vec2(0., title.size().y * 0.5),
                    title,
                    colors.text,
                );
                if ui
                    .interact(rect, ui.id().with("rename note"), Sense::click())
                    .on_hover_text("Rename or move")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.prompt(Dialog::Rename, &self.id.clone());
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(8.);
                if !self.id.is_empty() {
                    let menu = ui.add(wiz_ui::Button::icon(Icon::More, "Note actions"));
                    egui::Popup::menu(&menu).show(|ui| {
                        ui.set_min_width(210.);
                        for (icon, title) in [
                            (Icon::Image, "Attach image…"),
                            (Icon::Clipboard, "Paste image    Ctrl+Shift+V"),
                            (Icon::Recovery, "History & trash…"),
                            (Icon::Drive, "Review sync conflicts…"),
                            (Icon::Edit, "Rename or move…"),
                            (Icon::Trash, "Move to trash…"),
                        ] {
                            if icon == Icon::Edit {
                                ui.separator();
                            }
                            if ui.add(wiz_ui::Button::quiet(icon, title)).clicked() {
                                ui.close();
                                match icon {
                                    Icon::Image => self.attach(false),
                                    Icon::Clipboard => self.attach(true),
                                    Icon::Recovery => self.prompt(Dialog::Recovery, ""),
                                    Icon::Drive => self.prompt(Dialog::Conflicts, ""),
                                    Icon::Edit => self.prompt(Dialog::Rename, &self.id.clone()),
                                    _ => self.prompt(Dialog::Trash, ""),
                                }
                            }
                        }
                    });
                    if tool(
                        ui,
                        Icon::View,
                        "Reading view   Ctrl+E",
                        self.view == View::Read,
                    ) {
                        self.view = View::Read;
                    }
                    if tool(
                        ui,
                        Icon::Edit,
                        "Edit Markdown   Ctrl+E",
                        self.view == View::Edit,
                    ) {
                        self.view = View::Edit;
                        self.focus_note(ui);
                    }
                }
            });
        });
        ui.separator();
        if self.view == View::Graph {
            self.graph(ui);
            return;
        }
        if self.id.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                ui.heading("NoteWiz");
                ui.add_space(14.);
                if ui.button("New note     Ctrl+N").clicked() {
                    self.prompt(Dialog::New, "");
                }
                if ui.button("Open folder").clicked() {
                    self.select_folder();
                }
                if ui.button("Command palette     Ctrl+P").clicked() {
                    self.prompt(Dialog::Commands, "");
                }
            });
            return;
        }
        if ui.is_enabled()
            && self.dialog.is_none()
            && ui
                .input_mut(|input| input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::V))
        {
            self.attach(true);
        }
        let margin = if self.prefs.line_width {
            ((ui.available_width() - 760.) * 0.5).max(22.)
        } else {
            22.
        };
        let font_size = f32::from(self.prefs.font_size);
        let mono = self.prefs.mono;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(0, 18))
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space((margin - ui.spacing().item_spacing.x).max(0.));
                    ui.allocate_ui_with_layout(
                        vec2(
                            (ui.available_width() - margin).max(60.),
                            ui.available_height(),
                        ),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.style_mut().text_styles.insert(
                                egui::TextStyle::Body,
                                egui::FontId::proportional(font_size),
                            );
                            ui.style_mut().text_styles.insert(
                                egui::TextStyle::Heading,
                                egui::FontId::proportional(font_size * 1.78),
                            );
                            ui.spacing_mut().item_spacing.y = 7.;
                            let scroll = ScrollArea::vertical()
                                .id_salt((&self.id, self.view == View::Edit, self.epoch))
                                .auto_shrink([false, false]);

                            scroll.show(ui, |ui| {
                                if self.view == View::Read {
                                    self.render(ui);
                                } else {
                                    let width = ui.available_width();
                                    let mut layouter =
                                        |ui: &Ui, body: &dyn egui::TextBuffer, width: f32| {
                                            highlight(ui, body, width, font_size, mono)
                                        };
                                    let edit = TextEdit::multiline(&mut self.body)
                                        .id_salt(("editor", &self.id, self.epoch))
                                        .frame(Frame::NONE)
                                        .desired_width(width)
                                        .desired_rows(25)
                                        .hint_text("Start writing…")
                                        .layouter(&mut layouter);
                                    let mut output = edit.show(ui);
                                    if ui.is_enabled()
                                        && ui.ctx().data_mut(|d| {
                                            d.remove_temp::<bool>(egui::Id::new("focus note"))
                                                .unwrap_or_default()
                                        })
                                    {
                                        output.response.request_focus();
                                    }
                                    if output.response.changed() {
                                        self.dirty = Some(Instant::now());
                                    }
                                    if ui.is_enabled()
                                        && let Some((note, epoch, markdown)) =
                                            self.review.image_insert.take()
                                        && note == self.id
                                        && epoch == self.epoch
                                    {
                                        let range = output
                                            .state
                                            .cursor
                                            .char_range()
                                            .map(|r| r.as_sorted_char_range());
                                        let cursor =
                                            insert_markdown(&mut self.body, range, &markdown);
                                        let range = egui::text::CCursorRange::one(
                                            egui::text::CCursor::new(cursor),
                                        );
                                        output.state.cursor.set_char_range(Some(range));
                                        output.state.store(ui.ctx(), output.response.id);
                                        output.response.request_focus();
                                        self.dirty = Some(Instant::now());
                                        ui.ctx().request_repaint();
                                    } else if let Some(i) = self.jump.take() {
                                        let Some(offset) = heading_offset(&self.body, i) else {
                                            return;
                                        };
                                        let cursor = egui::text::CCursor::new(offset);
                                        let range = egui::text::CCursorRange::one(cursor);
                                        output.state.cursor.set_char_range(Some(range));
                                        output.state.store(ui.ctx(), output.response.id);
                                        output.response.request_focus();
                                        let rect = output
                                            .galley
                                            .pos_from_cursor(cursor)
                                            .translate(output.galley_pos.to_vec2());
                                        ui.scroll_to_rect(rect, Some(Align::Min));
                                    }
                                }
                            });
                        },
                    );
                });
            });
    }
    pub(super) fn focus_note(&self, ui: &Ui) {
        if self.view == View::Edit {
            ui.ctx()
                .data_mut(|d| d.insert_temp(egui::Id::new("focus note"), true));
            ui.ctx().request_repaint();
        }
    }
    fn render(&mut self, ui: &mut Ui) {
        static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]\n]+)\]\]").unwrap());
        let mut targets = Vec::new();
        self.cache.link_hooks_clear();
        // Each replacement changes byte positions. Keep the end of each rewritten
        // span in both strings so we can recover a checkbox's original position.
        let mut offsets = vec![(0, 0)];
        let mut body = String::with_capacity(self.body.len());
        let mut start = 0;
        for c in WIKI.captures_iter(&self.body) {
            let span = c.get(0).expect("regex always includes its full match");
            body.push_str(&self.body[start..span.start()]);
            let (target, name) = c[1].split_once('|').unwrap_or((&c[1], &c[1]));
            let target = target.trim();
            let key = format!("notewiz://link/{}", targets.len());
            self.cache.add_link_hook(&key);
            targets.push((key.clone(), target.to_owned()));
            body.push_str(&format!("[{name}]({key})"));
            start = span.end();
            offsets.push((body.len(), start));
        }
        body.push_str(&self.body[start..]);
        let edits = show_attachments(ui, &self.root, &body, &mut self.review, &mut self.cache);
        for (byte, mark) in edits {
            let i = offsets.partition_point(|(rendered, _)| *rendered <= byte) - 1;
            let (rendered, raw) = offsets[i];
            let at = raw + (byte - rendered);
            if let Some(marker) = self.body.as_bytes().get(at.saturating_sub(1)..at + 2)
                && matches!(marker, b"[ ]" | b"[x]" | b"[X]")
                && self.body.as_bytes()[at] == body.as_bytes()[byte]
            {
                self.body.replace_range(at..at + 1, mark);
                self.dirty = Some(Instant::now());
                ui.ctx().request_repaint();
            }
        }
        for (key, target) in targets {
            if self.cache.get_link_hook(&key) == Some(true) {
                let (note, heading) = target
                    .split_once('#')
                    .map_or((target.as_str(), None), |(n, h)| (n, Some(h)));
                let before = self.id.clone();
                let destination = if note.trim().is_empty() {
                    Some(before.clone())
                } else {
                    self.index.resolve(&before, note).map(str::to_string)
                };
                if !note.trim().is_empty() {
                    self.follow(note);
                }
                if let Some(title) = heading
                    && destination.as_deref() == Some(&self.id)
                    && let Some(i) = self.current().and_then(|n| {
                        n.headings
                            .iter()
                            .position(|(_, h)| h.eq_ignore_ascii_case(title.trim()))
                    })
                {
                    self.view = View::Edit;
                    self.jump = Some(i);
                }
                ui.ctx().request_repaint();
                break;
            }
        }
    }
    fn graph(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        let size = ui.available_size();
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let mut nodes = Vec::new();
        let len = self.notes.len().max(1);
        let mut rank = 0;
        let peers = len.saturating_sub(usize::from(!self.id.is_empty())).max(1);
        for n in &self.notes {
            if n.id == self.id {
                nodes.push(r.center());
                continue;
            }
            let theta = if peers <= 12 {
                std::f32::consts::TAU * rank as f32 / peers as f32 - std::f32::consts::FRAC_PI_2
            } else {
                rank as f32 * 2.399963
            };
            let radius = if peers <= 12 {
                0.35
            } else {
                ((rank + 1) as f32 / peers as f32).sqrt() * 0.39
            };
            nodes.push(r.center() + vec2(size.x * theta.cos(), size.y * theta.sin()) * radius);
            rank += 1;
        }
        for (i, n) in self.notes.iter().enumerate() {
            for link in &n.links {
                if let Some(id) = self.index.resolve(&n.id, link)
                    && let Some(j) = self.index.position(id)
                {
                    ui.painter()
                        .line_segment([nodes[i], nodes[j]], Stroke::new(1.3_f32, colors.line));
                }
            }
        }
        let mut next = None;
        let mut labels = Vec::new();
        for (i, n) in self.notes.iter().enumerate() {
            let c = nodes[i];
            let title = short(leaf(&n.id), 21);
            let text =
                ui.painter()
                    .layout_no_wrap(title, egui::FontId::proportional(13.), colors.text);
            let x = r.left()
                + text.size().x * 0.5
                + (c.x - r.left() - text.size().x * 0.5)
                    .clamp(0., (r.width() - text.size().x).max(0.));
            let top = if c.y + 15. + text.size().y > r.bottom() {
                c.y - 14. - text.size().y
            } else {
                c.y + 13.
            };
            let label = Rect::from_min_size(pos2(x - text.size().x * 0.5, top), text.size());
            let active = n.id == self.id;
            let visible = (len < 35 || active)
                && (active || !labels.iter().any(|a: &Rect| a.intersects(label.expand(3.))));
            let hit = Rect::from_center_size(c, vec2(28., 28.));
            let h = ui
                .interact(
                    if visible { hit.union(label) } else { hit },
                    ui.id().with(i),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(&n.id);
            h.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &n.id)
            });
            ui.painter().circle_filled(
                c,
                if active || h.hovered() { 9. } else { 6. },
                if active {
                    colors.success
                } else {
                    colors.accent
                },
            );
            if visible || h.hovered() {
                labels.push(label);
                ui.painter().rect_filled(label.expand(2.), 3, colors.bg);
                ui.painter().galley(label.min, text, colors.text);
            }
            if h.clicked() {
                next = Some(n.id.clone());
            }
        }
        if let Some(id) = next {
            self.open(id);
            self.focus_note(ui);
        }
    }
}

// Match the parser and source ranges used by the outline, including code fences and Unicode.
fn heading_offset(source: &str, index: usize) -> Option<usize> {
    use pulldown_cmark::{Event, Parser, Tag};
    Parser::new(source)
        .into_offset_iter()
        .filter_map(|(event, span)| {
            if !matches!(event, Event::Start(Tag::Heading { .. })) {
                return None;
            }
            let text = &source[span.clone()];
            let body = text.trim_start();
            body.starts_with('#')
                .then_some(span.start + text.len() - body.len())
        })
        .nth(index)
        .map(|byte| source[..byte].chars().count())
}

fn highlight(
    ui: &Ui,
    text: &dyn egui::TextBuffer,
    width: f32,
    font_size: f32,
    mono: bool,
) -> std::sync::Arc<egui::Galley> {
    let colors = wiz_ui::palette(ui.ctx());
    static INLINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[\[[^\]\n]+\]\]|#[\w/-]+|\x60[^\x60\n]+\x60|\*\*[^*\n]+\*\*|\[[ xX]\]")
            .unwrap()
    });
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let mut code = false;
    for line in text.as_str().split_inclusive('\n') {
        let hashes = line.chars().take_while(|c| *c == '#').count();
        let fence = line.trim_start().starts_with("```");
        let (size, color) = if code || fence {
            (15., colors.success)
        } else if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            (
                match hashes {
                    1 => 30.,
                    2 => 23.,
                    _ => 19.,
                },
                colors.text,
            )
        } else if line.starts_with('>') {
            (17., colors.muted)
        } else {
            (17., colors.text)
        };
        let size = size * font_size / 16.;
        let base = egui::TextFormat {
            font_id: if mono || code || fence {
                egui::FontId::monospace(size)
            } else {
                egui::FontId::proportional(size)
            },
            color,
            line_height: Some(size * 1.52),
            ..Default::default()
        };
        if fence {
            code = !code;
        }
        let mut last = 0;
        if !code && !fence {
            for m in INLINE.find_iter(line) {
                job.append(&line[last..m.start()], 0., base.clone());
                let mut fmt = base.clone();
                fmt.color = if m.as_str().starts_with('#') || m.as_str().starts_with('`') {
                    colors.success
                } else {
                    colors.accent
                };
                job.append(m.as_str(), 0., fmt);
                last = m.end();
            }
        }
        job.append(&line[last..], 0., base);
    }
    ui.fonts_mut(|f| f.layout_job(job))
}
impl Desk {
    pub(super) fn attach(&mut self, clipboard: bool) {
        if self.id.is_empty() || self.sync.locked() {
            return;
        }
        let result = if clipboard {
            clipboard_png().and_then(|bytes| vault::import_image_bytes(&self.root, &bytes))
        } else {
            let Some(file) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
                .pick_file()
            else {
                return;
            };
            vault::import_image(&self.root, &file)
        };
        match result {
            Ok(path) => {
                self.view = View::Edit;
                self.review.image_insert =
                    Some((self.id.clone(), self.epoch, format!("![Image]({path})")));
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
}

fn clipboard_png() -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut cb = arboard::Clipboard::new()?;
    let image = cb
        .get_image()
        .map_err(|_| anyhow::anyhow!("Copy an image to the clipboard first."))?;
    let (width, height) = (u32::try_from(image.width)?, u32::try_from(image.height)?);
    anyhow::ensure!(
        width > 0
            && height > 0
            && width <= 8192
            && height <= 8192
            && u64::from(width) * u64::from(height) <= 16_000_000,
        "Clipboard image exceeds 8192 pixels per side or 16 megapixels"
    );
    anyhow::ensure!(
        image.bytes.len() == image.width * image.height * 4,
        "Invalid clipboard image"
    );
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes).write_image(
        &image.bytes,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(bytes)
}

// egui stores cursor positions as character counts, while replace_range takes byte offsets.
fn insert_markdown(
    body: &mut String,
    selection: Option<std::ops::Range<usize>>,
    insert: &str,
) -> usize {
    let mut chars = body.char_indices();
    let Some(range) = selection else {
        body.push_str(insert);
        return body.chars().count();
    };
    let start = chars.nth(range.start).map(|p| p.0).unwrap_or(body.len());
    let end = if range.is_empty() {
        start
    } else {
        chars
            .nth(range.len() - 1)
            .map(|p| p.0)
            .unwrap_or(body.len())
    };
    body.replace_range(start..end, insert);
    range.start + insert.chars().count()
}

fn texture(
    ctx: &egui::Context,
    root: &std::path::Path,
    id: &str,
) -> anyhow::Result<egui::TextureHandle> {
    let bytes = vault::read_attachment(root, id)?;
    let mut input = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    input.limits(limits);
    let mut decoded = input.decode()?;
    if decoded.width() > 1050 || decoded.height() > 780 {
        decoded = decoded.thumbnail(1050, 780);
    }
    let rgba = decoded.to_rgba8();
    let pixels = egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    Ok(ctx.load_texture(id, pixels, egui::TextureOptions::LINEAR))
}

fn show_attachments(
    ui: &mut Ui,
    root: &std::path::Path,
    body: &str,
    review: &mut review::Review,
    cache: &mut egui_commonmark::CommonMarkCache,
) -> Vec<(usize, &'static str)> {
    static IMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!\[([^\]\n]*)\]\(([^)\n]+)\)").unwrap());
    // Resolve only managed vault attachments. Never give Markdown a file or network image URI.
    let mut start = 0;
    let mut toggles = Vec::new();
    let mut markdown = |ui: &mut Ui,
                        cache: &mut egui_commonmark::CommonMarkCache,
                        span: std::ops::Range<usize>| {
        let text = &body[span.clone()];
        if text.trim().is_empty() {
            return;
        }
        let mut edited = text.to_owned();
        let response = egui_commonmark::CommonMarkViewer::new()
            .explicit_image_uri_scheme(true)
            .show_mut(ui, cache, &mut edited);
        if response.response.changed() && text.len() == edited.len() {
            for (i, (old, new)) in text.bytes().zip(edited.bytes()).enumerate() {
                if old != new
                    && matches!(new, b' ' | b'x')
                    && i > 0
                    && text.as_bytes().get(i - 1) == Some(&b'[')
                    && text.as_bytes().get(i + 1) == Some(&b']')
                {
                    toggles.push((span.start + i, if new == b'x' { "x" } else { " " }));
                }
            }
        }
    };
    let mut attachments = 0;
    for capture in IMAGE.captures_iter(body) {
        let Some(full) = capture.get(0) else { continue };
        markdown(ui, cache, start..full.start());
        start = full.end();
        let id = &capture[2];
        if !id.starts_with("Attachments/") {
            ui.weak(format!(
                "External image hidden · {}",
                short(&capture[1], 32)
            ));
            continue;
        }
        if attachments >= 16 {
            ui.weak("Additional images hidden in this reading view.");
            continue;
        }
        attachments += 1;
        if review.textures.len() >= 32 && !review.textures.contains_key(id) {
            review.textures.clear();
        }
        let decoded = review
            .textures
            .entry(id.to_owned())
            .or_insert_with(|| texture(ui.ctx(), root, id).map_err(|e| e.to_string()));
        match decoded {
            Ok(handle) => {
                ui.add(
                    egui::Image::new(&*handle)
                        .max_width(ui.available_width())
                        .max_height(510.),
                )
                .on_hover_text(&capture[1]);
            }
            Err(e) => {
                ui.weak("Image unavailable").on_hover_text(e.as_str());
            }
        }
    }
    markdown(ui, cache, start..body.len());
    toggles
}

#[cfg(test)]
mod attachment_tests {
    use super::*;
    #[test]
    fn imported_png_inserts_at_cursor_and_previews_only_verified_vault_bytes() -> anyhow::Result<()>
    {
        use image::ImageEncoder;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        vault::save(root, "Welcome", "# Home\n", None)?;
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(
            &[72, 33, 96, 255],
            1,
            1,
            image::ExtendedColorType::Rgba8,
        )?;
        let id = vault::import_image_bytes(root, &bytes)?;
        let mut desk = Desk::new(root.into());
        let ctx = egui::Context::default();
        let frame = |desk: &mut Desk| ctx.run_ui(egui::RawInput::default(), |ui| desk.draw(ui));
        desk.jump = Some(0);
        let _ = frame(&mut desk);
        let markdown = format!("![Image]({id})");
        desk.review.image_insert = Some((desk.id.clone(), desk.epoch, markdown.clone()));
        let _ = frame(&mut desk);
        assert!(desk.body.starts_with(&markdown));
        assert!(desk.flush());
        assert_eq!(std::fs::read_to_string(root.join("Welcome.md"))?, desk.body);
        desk.view = View::Read;
        let _ = frame(&mut desk);
        assert!(desk.review.textures.get(&id).is_some_and(Result::is_ok));
        assert!(texture(&ctx, root, "../other.png").is_err());
        std::fs::write(root.join(&id), b"tampered")?;
        assert!(texture(&ctx, root, &id).is_err());
        Ok(())
    }

    #[test]
    fn reading_view_pointer_toggle_preserves_all_other_markdown_bytes() -> anyhow::Result<()> {
        use egui::{Context, Event, RawInput};
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let original = "# Ångström 🌿\r\n\r\n[[Topic|alias]] [[Roadmap#Part]]\r\n\r\n- [X] Earlier\r\n\r\n![photo](Attachments/unknown.png)\r\n\r\n- [ ] Selected 🧭 [[Topic]]\r\n- [ ] Another\r\n";
        vault::save(root, "Welcome", original, None)?;
        let mut desk = Desk::new(root.into());
        desk.view = View::Read;
        let ctx = Context::default();
        ctx.enable_accesskit();
        let frame = |desk: &mut Desk, events| {
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280., 820.))),
                    events,
                    ..Default::default()
                },
                |ui| desk.draw(ui),
            )
        };
        let _ = frame(&mut desk, vec![]);
        let out = frame(&mut desk, vec![]);
        let tree = out
            .platform_output
            .accesskit_update
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No accessibility tree"))?;
        let mut boxes = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                if node.role() != egui::accesskit::Role::CheckBox {
                    return None;
                }
                let bounds = node.bounds()?;
                Some(pos2(
                    ((bounds.x0 + bounds.x1) * 0.5) as f32,
                    ((bounds.y0 + bounds.y1) * 0.5) as f32,
                ))
            })
            .collect::<Vec<_>>();
        boxes.sort_by(|a, b| a.y.total_cmp(&b.y));
        assert_eq!(boxes.len(), 3);
        let pos = boxes[1];
        let press = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let _ = frame(&mut desk, vec![Event::PointerMoved(pos), press(true)]);
        let _ = frame(&mut desk, vec![press(false)]);
        assert_eq!(
            desk.body,
            original.replacen("[ ] Selected", "[x] Selected", 1)
        );
        assert!(desk.dirty.is_some() && desk.flush());
        assert_eq!(std::fs::read_to_string(root.join("Welcome.md"))?, desk.body);
        let _ = frame(&mut desk, vec![press(true)]);
        let _ = frame(&mut desk, vec![press(false)]);
        assert_eq!(desk.body, original);
        Ok(())
    }

    #[test]
    fn cursor_and_unicode_selection_are_character_offsets() {
        let mut body = "Ä😀 local".to_owned();
        let pos = insert_markdown(&mut body, Some(1..2), "图");
        assert_eq!(body, "Ä图 local");
        assert_eq!(pos, 2);
        let cursor = insert_markdown(&mut body, Some(pos..pos), "🎉");
        assert_eq!(body, "Ä图🎉 local");
        assert_eq!(cursor, 3);
    }
}
