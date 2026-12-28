//! Debug-only screenshots, using a disposable example vault and no account access.
use super::*;
const SCENES: &[&str] = &[
    "workspace",
    "appearance",
    "editor",
    "sync",
    "github",
    "vault",
    "shortcuts",
    "about",
    "commands",
    "new",
    "graph",
    "reading",
];
pub(super) struct Capture {
    out: PathBuf,
    scene: usize,
    at: Instant,
    requested: bool,
}
pub(super) fn start(desk: &mut Desk, ctx: &egui::Context) -> bool {
    let Some(out) = std::env::var_os("NOTEWIZ_SHOTS") else {
        return false;
    };
    if std::env::args_os().nth(1).is_none()
        || !desk.root.join(".notewiz-screenshot-fixture").is_file()
    {
        return false;
    }
    apply_theme(ctx, false);
    desk.open("Journal/Field journal".to_owned());
    desk.open("Projects/Studio garden".to_owned());
    desk.capture = Some(Capture {
        out: PathBuf::from(out),
        scene: 0,
        at: Instant::now(),
        requested: false,
    });
    true
}
impl Desk {
    pub(super) fn capture_step(&mut self, ctx: &egui::Context) {
        let Some(c) = self.capture.as_mut() else {
            return;
        };
        if let Some(image) = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        }) {
            let dest = c.out.join(format!("{}.png", SCENES[c.scene]));
            wiz_ui::save_screenshot(dest, &image).expect("Write screenshot");
            c.scene += 1;
            c.requested = false;
            c.at = Instant::now();
            let Some(&next) = SCENES.get(c.scene) else {
                self.capture = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            };
            match next {
                "commands" => self.prompt(Dialog::Commands, ""),
                "new" => self.prompt(Dialog::New, "Projects/Window boxes"),
                "graph" => {
                    self.dialog = None;
                    self.view = View::Graph;
                }
                "reading" => {
                    self.dialog = None;
                    self.view = View::Read;
                }
                _ => {
                    let next = if next == "github" {
                        self.account.preview_github();
                        "sync"
                    } else {
                        next
                    };
                    self.prompt(
                        if next == "sync" {
                            Dialog::Cloud
                        } else {
                            Dialog::Settings
                        },
                        "",
                    );
                    self.pages = wiz_ui::settings::SettingsState::on_page(next);
                }
            }
        } else if c.at.elapsed() > Duration::from_millis(650) && !c.requested {
            c.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(35));
    }
}
