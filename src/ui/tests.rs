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
