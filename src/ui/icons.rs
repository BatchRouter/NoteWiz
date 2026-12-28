use super::*;
pub(super) use wiz_ui::Icon;

pub(super) fn tool(ui: &mut Ui, icon: Icon, hint: &str, selected: bool) -> bool {
    let button = if selected {
        wiz_ui::Button::tab(true, icon, hint).icon_only()
    } else {
        wiz_ui::Button::icon(icon, hint)
    };
    ui.add(button).clicked()
}

pub(super) fn draw(ui: &Ui, center: egui::Pos2, icon: Icon, color: Color32) {
    let rect = Rect::from_center_size(center, vec2(wiz_ui::icons::SIZE, wiz_ui::icons::SIZE));
    wiz_ui::icons::paint(ui.painter(), rect, icon, color, color);
}
