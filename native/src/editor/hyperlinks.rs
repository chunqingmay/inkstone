use super::model::Leaf;
use eframe::egui::{self, PointerButton};

/// 在文字真实字形范围内命中链接，排除行尾、行间及控件右侧的空白区域。
fn target_at<'a>(
    leaf: &'a Leaf,
    output: &egui::text_edit::TextEditOutput,
    pointer: egui::Pos2,
) -> Option<&'a str> {
    let mut index = 0;
    for row in &output.galley.rows {
        for glyph in &row.glyphs {
            let left_top = output.galley_pos + row.pos.to_vec2() + egui::vec2(glyph.pos.x, 0.0);
            let rectangle =
                egui::Rect::from_min_size(left_top, egui::vec2(glyph.advance_width, row.size.y));
            if rectangle.contains(pointer) {
                return leaf.marks.get(index)?.link.as_deref();
            }
            index += 1;
        }
        if row.ends_with_newline {
            index += 1;
        }
    }
    None
}

/// 可视化编辑中的链接使用 Ctrl+单击激活，普通点击和拖选继续交给原文本框处理。
pub(super) fn interact(ui: &egui::Ui, leaf: &Leaf, output: &egui::text_edit::TextEditOutput) {
    let response = &output.response;
    let id = response.id.with("inkstone-link-press");
    let (pointer, pressed, released, modifier) = ui.input(|input| {
        (
            input.pointer.interact_pos(),
            input.pointer.button_pressed(PointerButton::Primary),
            input.pointer.button_released(PointerButton::Primary),
            input.modifiers.ctrl || input.modifiers.command,
        )
    });
    let target = pointer
        .filter(|point| response.rect.intersect(ui.clip_rect()).contains(*point))
        .and_then(|point| target_at(leaf, output, point));
    if response.hovered() {
        if let Some(target) = target {
            if modifier {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            egui::Response::clone(response).on_hover_text(format!("Ctrl+单击打开链接\n{target}"));
        }
    }
    if pressed {
        ui.ctx().data_mut(|data| {
            data.remove::<String>(id);
            if ui.is_enabled() && modifier && response.hovered() && !output.response.changed() {
                if let Some(target) = target {
                    data.insert_temp(id, target.to_owned());
                }
            }
        });
    }
    if released {
        let start = ui.ctx().data_mut(|data| data.remove_temp::<String>(id));
        if ui.is_enabled() && modifier && response.clicked() && !response.changed() {
            if let (Some(start), Some(target)) = (start, target) {
                if start == target {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(target));
                }
            }
        }
    }
}
