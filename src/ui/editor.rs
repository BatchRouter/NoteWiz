use super::*;
use regex::Regex;
use std::sync::LazyLock;

impl Desk {
    pub(super) fn editor(&mut self, ui: &mut Ui) {
        let colors = wiz_ui::palette(ui.ctx());
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add_space(16.);
            if self.view == View::Graph {
                ui.heading("Graph view");
            } else if !self.id.is_empty() {
                let parent = self.id.rsplit_once('/').map(|(p, _)| p).unwrap_or("Notes");
                ui.label(RichText::new(short(parent, 22)).color(colors.muted));
                draw(
                    ui,
                    ui.next_widget_position() + vec2(8., 10.),
                    Icon::ChevronRight,
                    colors.muted,
                );
                ui.add_space(18.);
                ui.label(
                    RichText::new(short(
                        leaf(&self.id),
                        ((ui.available_width() - 144.) / 8.).max(5.) as usize,
                    ))
                    .strong(),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.);
                if !self.id.is_empty() {
                    ui.menu_button("•••", |ui| {
                        if ui.button("Attach image…").clicked() {
                            ui.close();
                            self.attach(false);
                        }
                        if ui.button("Paste image     Ctrl+Shift+V").clicked() {
                            ui.close();
                            self.attach(true);
                        }
                        if ui.button("History & trash…").clicked() {
                            self.prompt(Dialog::Recovery, "");
                            ui.close();
                        }
                        if ui.button("Review sync conflicts…").clicked() {
                            self.prompt(Dialog::Conflicts, "");
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Rename or move…").clicked() {
                            self.prompt(Dialog::Rename, &self.id.clone());
                            ui.close();
                        }
                        if ui.button("Move to trash…").clicked() {
                            self.prompt(Dialog::Trash, "");
                            ui.close();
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
        let margin = ((ui.available_width() - 760.) * 0.5).clamp(22., 124.) as i8;
        Frame::new()
            .inner_margin(egui::Margin::symmetric(margin, 18))
            .show(ui, |ui| {
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(17.));
                ui.style_mut()
                    .text_styles
                    .insert(egui::TextStyle::Heading, egui::FontId::proportional(30.));
                ui.spacing_mut().item_spacing.y = 7.;
                let mut scroll = ScrollArea::vertical()
                    .id_salt((&self.id, self.view == View::Edit, self.epoch))
                    .auto_shrink([false, false]);
                if self.jump.is_some() {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show(ui, |ui| {
                    if self.view == View::Read {
                        self.render(ui);
                    } else {
                        let width = ui.available_width();
                        let mut layouter = highlight;
                        let edit = TextEdit::multiline(&mut self.body)
                            .id_salt(("editor", &self.id, self.epoch))
                            .frame(Frame::NONE)
                            .desired_width(width)
                            .desired_rows(25)
                            .hint_text("Start writing…")
                            .layouter(&mut layouter);
                        let mut output = edit.show(ui);
                        if output.response.changed() {
                            self.dirty = Some(Instant::now());
                        }
                        if ui.is_enabled()
                            && let Some((note, epoch, markdown)) = self.review.image_insert.take()
                            && note == self.id
                            && epoch == self.epoch
                        {
                            let range = output
                                .state
                                .cursor
                                .char_range()
                                .map(|r| r.as_sorted_char_range());
                            let cursor = insert_markdown(&mut self.body, range, &markdown);
                            let range =
                                egui::text::CCursorRange::one(egui::text::CCursor::new(cursor));
                            output.state.cursor.set_char_range(Some(range));
                            output.state.store(ui.ctx(), output.response.id);
                            output.response.request_focus();
                            self.dirty = Some(Instant::now());
                            ui.ctx().request_repaint();
                        } else if let Some(i) = self.jump.take() {
                            let mut offset = 0;
                            let mut headings = 0;
                            for line in self.body.split_inclusive('\n') {
                                if line.trim_start().starts_with('#')
                                    && line.trim_start().trim_start_matches('#').starts_with(' ')
                                {
                                    if headings == i {
                                        break;
                                    }
                                    headings += 1;
                                }
                                offset += line.chars().count();
                            }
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
            });
    }
    fn render(&mut self, ui: &mut Ui) {
        static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\]\n]+)\]\]").unwrap());
        let mut targets = Vec::new();
        self.cache.link_hooks_clear();
        let body = WIKI.replace_all(&self.body, |c: &regex::Captures<'_>| {
            let (target, name) = c[1].split_once('|').unwrap_or((&c[1], &c[1]));
            let target = target.split('#').next().unwrap_or_default().trim();
            let key = format!("notewiz://link/{}", targets.len());
            self.cache.add_link_hook(&key);
            targets.push((key.clone(), target.to_owned()));
            format!("[{name}]({key})")
        });
        show_attachments(ui, &self.root, &body, &mut self.review, &mut self.cache);
        for (key, target) in targets {
            if self.cache.get_link_hook(&key) == Some(true) {
                self.follow(&target);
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
        for (i, n) in self.notes.iter().enumerate() {
            let theta = i as f32 * 2.399963;
            let radius = if n.id == self.id {
                0.
            } else {
                ((i + 1) as f32 / len as f32).sqrt() * 0.39
            };
            nodes.push(r.center() + vec2(size.x * theta.cos(), size.y * theta.sin()) * radius);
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
        for (i, n) in self.notes.iter().enumerate() {
            let c = nodes[i];
            let h = ui
                .interact(
                    Rect::from_center_size(c, vec2(30., 30.)),
                    ui.id().with(i),
                    Sense::click(),
                )
                .on_hover_text(&n.id);
            let active = n.id == self.id;
            ui.painter().circle_filled(
                c,
                if active || h.hovered() { 9. } else { 6. },
                if active {
                    colors.success
                } else {
                    colors.accent
                },
            );
            if len < 35 || active || h.hovered() {
                ui.painter().text(
                    c + vec2(0., 13.),
                    egui::Align2::CENTER_TOP,
                    short(leaf(&n.id), 21),
                    egui::FontId::proportional(13.),
                    colors.text,
                );
            }
            if h.clicked() {
                next = Some(n.id.clone());
            }
        }
        if let Some(id) = next {
            self.open(id);
        }
    }
}

fn highlight(ui: &Ui, text: &dyn egui::TextBuffer, width: f32) -> std::sync::Arc<egui::Galley> {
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
        let base = egui::TextFormat {
            font_id: if code || fence {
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
) {
    static IMAGE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!\[([^\]\n]*)\]\(([^)\n]+)\)").unwrap());
    // Resolve only managed vault attachments. Never give Markdown a file or network image URI.
    let mut start = 0;
    let markdown = |ui: &mut Ui, cache: &mut egui_commonmark::CommonMarkCache, fragment: &str| {
        if !fragment.trim().is_empty() {
            egui_commonmark::CommonMarkViewer::new()
                .explicit_image_uri_scheme(true)
                .show(ui, cache, fragment);
        }
    };
    let mut attachments = 0;
    for capture in IMAGE.captures_iter(body) {
        let Some(full) = capture.get(0) else { continue };
        markdown(ui, cache, &body[start..full.start()]);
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
    markdown(ui, cache, &body[start..]);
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
