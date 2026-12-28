use super::*;
use egui::{Context, Event, RawInput};

fn frame(ctx: &Context, desk: &mut Desk, events: Vec<Event>) {
    let output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280., 820.))),
            events,
            ..Default::default()
        },
        |ui| desk.draw(ui),
    );
    assert!(!output.shapes.is_empty());
}

fn shortcut(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

#[test]
fn edit_render_and_navigate_vault() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    vault::save(root, "Welcome", "# Home\n\n[[Topic]] #notes", None)?;
    vault::save(root, "Topic", "Second page", None)?;
    let mut desk = Desk::new(root.to_path_buf());
    let ctx = Context::default();
    frame(&ctx, &mut desk, vec![]);
    assert_eq!(desk.id, "Welcome");
    desk.jump = Some(0);
    frame(&ctx, &mut desk, vec![]);
    frame(&ctx, &mut desk, vec![Event::Text("New text ".into())]);
    assert!(desk.body.contains("New text "));
    assert!(desk.dirty.is_some());
    frame(&ctx, &mut desk, vec![shortcut(Key::S)]);
    assert!(desk.dirty.is_none());
    assert_eq!(std::fs::read_to_string(root.join("Welcome.md"))?, desk.body);
    frame(&ctx, &mut desk, vec![shortcut(Key::E)]);
    assert!(desk.view == View::Read);
    frame(&ctx, &mut desk, vec![shortcut(Key::G)]);
    assert!(desk.view == View::Graph);
    desk.follow("Topic");
    assert_eq!(desk.id, "Topic");
    assert_eq!(desk.tabs, ["Welcome", "Topic"]);
    frame(&ctx, &mut desk, vec![shortcut(Key::P)]);
    assert!(desk.dialog == Some(Dialog::Commands));
    frame(&ctx, &mut desk, vec![Event::Text("graph".into())]);
    assert_eq!(desk.field, "graph");
    Ok(())
}

#[test]
fn conflict_preserves_both_versions_and_stops_navigation() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    vault::save(root, "Welcome", "Before", None)?;
    vault::save(root, "Other", "Other", None)?;
    let mut desk = Desk::new(root.into());
    desk.body = "My edit".into();
    desk.dirty = Some(Instant::now());
    std::fs::write(root.join("Welcome.md"), "External edit")?;
    desk.open("Other".into());
    assert_eq!(desk.id, "Welcome");
    assert_eq!(desk.body, "My edit");
    assert!(desk.dirty.is_some() && desk.error.is_some());
    assert_eq!(
        std::fs::read_to_string(root.join("Welcome.md"))?,
        "External edit"
    );
    Ok(())
}

#[test]
fn own_palette_is_default_and_following_shell_is_opt_in() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("NoteWiz/shared-theme.json");
    assert!(!shared_theme(Some(path.clone())));
    let ctx = Context::default();
    apply_theme(&ctx, false);
    let palette = wiz_ui::palette(&ctx);
    assert_eq!(palette.bg, Color32::from_rgb(0x16, 0x16, 0x20));
    assert_eq!(palette.accent, Color32::from_rgb(0xbb, 0xa7, 0xff));
    save_theme(&path, true)?;
    assert!(shared_theme(Some(path.clone())));
    save_theme(&path, false)?;
    assert!(!shared_theme(Some(path.clone())));
    std::fs::write(&path, "invalid")?;
    assert!(!shared_theme(Some(path)));
    Ok(())
}

#[test]
fn desktop_dialogs_render_at_minimum_size_and_without_credentials() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    vault::save(dir.path(), "Welcome", "Before", None)?;
    vault::save(dir.path(), "Welcome", "[[Other]] #project", Some("Before"))?;
    vault::save(dir.path(), "Other", "Original", None)?;
    let mut desk = Desk::new(dir.path().into());
    let ctx = Context::default();
    for d in [
        Dialog::Cloud,
        Dialog::SyncGoogle,
        Dialog::SyncGithub,
        Dialog::Recovery,
        Dialog::Conflicts,
        Dialog::Rename,
        Dialog::Commands,
    ] {
        desk.prompt(d, "Next");
        for _ in 0..3 {
            let frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(760., 500.))),
                    ..Default::default()
                },
                |ui| desk.draw(ui),
            );
            assert!(!frame.shapes.is_empty());
            assert!(!desk.sync.busy());
        }
    }
    assert_eq!(desk.index.backlinks("Other"), ["Welcome"]);
    desk.dialog = None;
    desk.body = "[[Next]] #edited".into();
    desk.dirty = Some(Instant::now());
    assert!(desk.flush());
    assert!(desk.index.backlinks("Other").is_empty());
    assert!(desk.index.search("#project").is_empty());
    assert_eq!(desk.index.search("#edit").len(), 1);
    Ok(())
}

#[test]
fn settings_navigation_and_controls_respond_to_clicks() -> anyhow::Result<()> {
    for size in [vec2(760., 500.), vec2(1280., 820.)] {
        let dir = tempfile::tempdir()?;
        vault::save(dir.path(), "Welcome", "Example", None)?;
        let ctx = Context::default();
        apply_theme(&ctx, false);
        let mut desk = Desk::new(dir.path().into());
        let mut time = 0.;
        let mut render = |d: &mut Desk, events: Vec<Event>| {
            time += 0.12;
            ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| d.draw(ui),
            )
        };
        render(&mut desk, vec![]);
        render(&mut desk, vec![shortcut(Key::Comma)]);
        assert!(desk.dialog == Some(Dialog::Settings));
        let mut click = |d: &mut Desk, label: &str| -> anyhow::Result<()> {
            for _ in 0..4 {
                render(d, vec![]);
            }
            let frame = render(d, vec![]);
            let pos = frame
                .shapes
                .iter()
                .rev() // Foreground modal, never a similarly named button behind it.
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t)
                        if t.galley.text() == label
                            && s.clip_rect.contains(t.visual_bounding_rect().center()) =>
                    {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .ok_or_else(|| anyhow::anyhow!("Missing visible {label} at {size:?}"))?;
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            render(d, vec![Event::PointerMoved(pos), button(true)]);
            render(d, vec![button(false)]);
            render(d, vec![]);
            Ok(())
        };
        click(&mut desk, "Show word and character counts")?;
        assert!(!desk.prefs.word_count);
        click(&mut desk, "Editor")?;
        click(&mut desk, "20")?;
        assert_eq!(desk.prefs.font_size, 20);
        click(&mut desk, "Accounts & sync")?;
        assert!(desk.dialog == Some(Dialog::Cloud));
        click(&mut desk, "Vault")?;
        click(&mut desk, "History & trash")?;
        assert!(desk.dialog == Some(Dialog::Recovery));
        desk.prompt(Dialog::Settings, "");
        click(&mut desk, "Close")?;
        assert!(desk.dialog.is_none());
    }
    Ok(())
}

#[test]
fn autosave_survives_unrelated_errors_and_preserves_conflicting_changes() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    vault::save(dir.path(), "Welcome", "old", None)?;
    let mut desk = Desk::new(dir.path().into());
    let ctx = Context::default();
    desk.error = Some("Image unavailable".into());
    desk.body = "typed".into();
    desk.dirty = Some(Instant::now() - Duration::from_secs(3));
    frame(&ctx, &mut desk, vec![]);
    let path = dir.path().join("Welcome.md");
    assert_eq!(std::fs::read_to_string(&path)?, "typed");
    assert!(desk.dirty.is_none());
    std::fs::write(&path, "outside")?;
    desk.body = "conflicting edit".into();
    desk.dirty = Some(Instant::now() - Duration::from_secs(3));
    frame(&ctx, &mut desk, vec![]);
    assert!(desk.error.is_some() && desk.dirty.is_some());
    assert_eq!(desk.failed_save, desk.dirty);
    assert_eq!(std::fs::read_to_string(&path)?, "outside");
    Ok(())
}

#[test]
fn palette_arrows_and_enter_follow_filtered_results() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    vault::save(dir.path(), "Welcome", "Here", None)?;
    let ctx = Context::default();
    apply_theme(&ctx, false);
    let mut desk = Desk::new(dir.path().into());
    let press = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&ctx, &mut desk, vec![shortcut(Key::P)]);
    frame(&ctx, &mut desk, vec![press(Key::ArrowDown)]);
    assert_eq!(desk.command_index, 1);
    frame(&ctx, &mut desk, vec![Event::Text("settings".into())]);
    assert_eq!(desk.field, "settings");
    assert_eq!(desk.command_index, 0);
    frame(&ctx, &mut desk, vec![press(Key::Enter)]);
    assert!(desk.dialog == Some(Dialog::Settings));
    // Let the new modal take focus from the command palette.
    frame(&ctx, &mut desk, vec![]);
    frame(&ctx, &mut desk, vec![]);
    frame(&ctx, &mut desk, vec![press(Key::Escape)]);
    assert!(desk.dialog.is_none());
    Ok(())
}
