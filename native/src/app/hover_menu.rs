use eframe::egui::{self, Id, Rect};
use std::time::Duration;

#[derive(Clone, Default)]
struct HoverState {
    open: bool,
    last_inside: f64,
    rectangle: Option<Rect>,
}

/// 顶部次级菜单统一悬停展开；菜单内移动保持打开，离开后短暂缓冲关闭，点击项目正常执行。
pub(super) fn show<R>(
    ui: &mut egui::Ui,
    label: &str,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let response = ui.button(format!("{label}   "));
    from_response(ui, response, content)
}

/// 创建固定尺寸的悬停入口，文字截断时为箭头保留位置并悬停显示完整名称。
pub(super) fn show_sized<R>(
    ui: &mut egui::Ui,
    label: &str,
    size: egui::Vec2,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let response = ui
        .add_sized(size, egui::Button::new(""))
        .on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let mut job = egui::text::LayoutJob::simple(
        label.to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
        (response.rect.width() - 24.0).max(0.0),
    );
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let position = egui::pos2(
        response.rect.left() + 6.0,
        response.rect.center().y - galley.size().y / 2.0,
    );
    ui.painter()
        .galley(position, galley, ui.visuals().text_color());
    from_response(ui, response, content)
}

/// 所有入口共享悬停保持、离开关闭与单个活动菜单状态。
fn from_response<R>(
    ui: &mut egui::Ui,
    response: egui::Response,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> (egui::Response, Option<egui::InnerResponse<R>>) {
    let center = egui::pos2(response.rect.right() - 8.0, response.rect.center().y);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            center + egui::vec2(-3.0, -1.5),
            center + egui::vec2(3.0, -1.5),
            center + egui::vec2(0.0, 2.0),
        ],
        ui.visuals().text_color(),
        egui::Stroke::NONE,
    ));
    let id = response.id.with("hover-menu");
    let active_id = Id::unique("active-top-hover-menu");
    let ctx = ui.ctx().clone();
    let now = ctx.input(|input| input.time);
    let mut state = ctx.data_mut(|data| data.get_temp::<HoverState>(id).unwrap_or_default());
    if response.hovered() {
        state.open = true;
        state.last_inside = now;
        ctx.data_mut(|data| data.insert_temp(active_id, id));
    }
    let active = ctx.data_mut(|data| data.get_temp::<Id>(active_id));
    if active != Some(id) {
        state.open = false;
    }
    let pointer = ctx.pointer_hover_pos();
    let inside = pointer.is_some_and(|position| {
        response.rect.expand(2.0).contains(position)
            || state
                .rectangle
                .is_some_and(|rectangle| rectangle.expand(4.0).contains(position))
    });
    if inside {
        state.last_inside = now;
    }
    if now - state.last_inside > 0.18 || ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        state.open = false;
    }
    let popup = egui::Popup::from_response(&response)
        .id(id.with("popup"))
        .gap(0.0)
        .open(state.open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(150.0);
            content(ui)
        });
    if let Some(popup) = &popup {
        state.rectangle = Some(popup.response.rect);
        if popup.response.should_close() {
            state.open = false;
        }
        if popup.response.contains_pointer() {
            state.last_inside = now;
        }
    }
    if state.open {
        ctx.request_repaint_after(Duration::from_millis(190));
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    (response, popup)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 无点击悬停展开、进入次级区域保持、离开关闭，并验证次级按钮能执行实际操作。
    #[test]
    fn hover_opens_tracks_pointer_and_executes_submenu() {
        let ctx = egui::Context::default();
        let mut trigger = egui::Pos2::ZERO;
        let mut item = egui::Pos2::ZERO;
        let mut clicked = false;
        for frame in 0..10 {
            let point = match frame {
                1 | 2 | 5 | 6 => trigger,
                3 | 7 | 8 => item,
                _ => egui::pos2(700.0, 500.0),
            };
            let mut events = vec![egui::Event::PointerMoved(point)];
            if frame == 7 || frame == 8 {
                events.push(egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 7,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let mut open = false;
            let input = egui::RawInput {
                time: Some(frame as f64 * 0.3),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                let (response, popup) = show(ui, "Styles", |ui| {
                    let response = ui.button("Heading");
                    item = response.rect.center();
                    if response.clicked() {
                        clicked = true;
                        ui.close();
                    }
                });
                trigger = response.rect.center();
                open = popup.is_some();
            });
            if [1, 2, 3].contains(&frame) {
                assert!(open, "hover must open and retain popup, frame {frame}");
            }
            if frame == 4 {
                assert!(!open, "leaving menu must close it without a click");
            }
            output.drop_without_applying_deltas();
        }
        assert!(clicked, "submenu action must execute");
    }
}
