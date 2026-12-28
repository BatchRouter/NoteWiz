#![cfg_attr(windows, windows_subsystem = "windows")]
mod cloud;
mod sync;
mod ui;
mod vault;
use anyhow::{Context, Result};
use eframe::egui;
use std::path::PathBuf;

fn initial_folder(arg: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = arg {
        anyhow::ensure!(
            path.is_dir(),
            "Choose an existing folder to open as a vault."
        );
        return Ok(path);
    }
    if let Some(file) = last_vault()
        && let Ok(data) = std::fs::read(file)
        && let Ok(path) = serde_json::from_slice::<PathBuf>(&data)
        && path.is_dir()
    {
        return Ok(path);
    }
    let folder = std::env::home_dir()
        .context("No home directory")?
        .join("NoteWiz");
    if !folder.try_exists()? {
        std::fs::create_dir_all(&folder)?;
        vault::save(
            &folder,
            "Welcome",
            include_str!("../assets/welcome.md"),
            None,
        )?;
        vault::save(
            &folder,
            "Field notes/Ideas",
            "# Ideas\n\nWhat would you like to learn this year?\n\n- [ ] Pick one question to explore\n- [ ] Link it to [[Welcome]]\n\n#ideas\n",
            None,
        )?;
    }
    Ok(folder)
}
fn last_vault() -> Option<PathBuf> {
    Some(wiz_base::folders::base(wiz_base::folders::Base::Roaming)?.join("NoteWiz/last-vault.json"))
}
#[cfg(not(test))]
fn remember(root: &std::path::Path) {
    if std::env::args_os().nth(1).is_none()
        && let Some(file) = last_vault()
        && let Ok(bytes) = serde_json::to_vec(root)
        && let Some(dir) = file.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = wiz_base::save::replace(&file, &bytes);
    }
}
fn run() -> Result<()> {
    let root = initial_folder(std::env::args_os().nth(1).map(PathBuf::from))?;
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/notewiz.png"))?;
    let options = eframe::NativeOptions {
        viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
            .with_title("NoteWiz")
            .with_app_id("com.batchrouter.NoteWiz")
            .with_inner_size(
                if cfg!(debug_assertions)
                    && std::env::var("NOTEWIZ_PREVIEW").as_deref() == Ok("Compact")
                {
                    [760., 500.]
                } else {
                    [1280., 820.]
                },
            )
            .with_min_inner_size([760., 500.])
            .with_icon(icon),
        centered: true,
        ..Default::default()
    };
    wiz_ui::start::run(
        "NoteWiz",
        options,
        Box::new(move |cc| Ok(ui::app(cc, root))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some("--version".as_ref()) {
        println!("notewiz {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("NoteWiz")
            .set_level(rfd::MessageLevel::Error)
            .set_description(format!("{e:#}"))
            .show();
    }
}
