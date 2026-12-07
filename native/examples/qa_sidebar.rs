#![allow(dead_code)]
#[path = "../src/platform/mod.rs"]
mod platform;

use eframe::egui::{self, Color32};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const TITLES: [&str; 4] = [
    "DeepSeek Super-agent 与 Weight-Space Programming：技术成果与后续研究方向",
    "一、两项成果概览",
    "二、Super-agent 的核心思路与成果价值边界",
    "三、Weight-Space Programming 与 GPT 修改 Qwen 的实验结果",
];

/// 重现生产侧栏的长标题布局，并测量实际绘制裁剪边界和正文分配边界之间的空隙。
fn render(ui: &mut egui::Ui, fixed: bool, width: f32) -> (f32, f32) {
    let mut clip_right = 0.0;
    let panel = egui::Panel::left(("qa-navigation", fixed, width.to_bits()))
        .default_size(width)
        .resizable(true)
        .show(ui, |ui| {
            clip_right = ui.clip_rect().right();
            ui.add_space(16.0);
            ui.heading("文档大纲");
            ui.add_space(10.0);
            egui::ScrollArea::vertical()
                .id_salt("outline")
                .max_height(ui.available_height() * 0.65)
                .show(ui, |ui| {
                    for (index, title) in TITLES.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(index as f32 * 12.0);
                            if fixed {
                                ui.add_sized(
                                    [ui.available_width(), 24.0],
                                    egui::Button::selectable(false, *title).truncate(),
                                )
                                .on_hover_text(*title);
                            } else {
                                let _ = ui.selectable_label(false, *title);
                            }
                        });
                    }
                });
            ui.separator();
            ui.strong("最近阅读");
            for title in [TITLES[0], "阅读示例.md"] {
                if fixed {
                    ui.add_sized(
                        [ui.available_width(), 24.0],
                        egui::Button::new(title).truncate(),
                    );
                } else {
                    let _ = ui.button(title);
                }
            }
        });
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(232, 233, 237))
                .inner_margin(18),
        )
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(Color32::WHITE)
                .inner_margin(28)
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.heading(if fixed {
                        "侧栏缩窄验证：限制条目宽度后"
                    } else {
                        "侧栏缩窄验证：原有布局"
                    });
                    ui.label("长标题应保持在侧栏内，正文应紧接侧栏，不能留下黑色竖带。");
                });
        });
    (clip_right, panel.response.rect.right())
}

/// 通过 egui 实际布局检查窄侧栏，确认原布局会空出黑带，修复布局不再撑大父区域。
fn verify_layout() {
    let ctx = egui::Context::default();
    platform::configure_fonts(&ctx);
    ctx.set_theme(egui::Theme::Light);
    for width in [240.0, 160.0, 96.0] {
        for fixed in [false, true] {
            let mut metrics = (0.0, 0.0);
            let mut initial_gap = 0.0;
            for frame in 0..3 {
                let output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1380.0, 800.0),
                        )),
                        ..Default::default()
                    },
                    |ui| metrics = render(ui, fixed, width),
                );
                output.drop_without_applying_deltas();
                if frame == 0 {
                    initial_gap = metrics.1 - metrics.0;
                }
            }
            let gap = metrics.1 - metrics.0;
            println!(
                "width={width}, fixed={fixed}: initial_gap={initial_gap}, stable_clip_right={}, stable_allocated_right={}, stable_gap={gap}",
                metrics.0, metrics.1
            );
            if fixed {
                assert!(
                    gap <= 1.1,
                    "narrow sidebar must not allocate an unpainted band"
                );
            } else {
                assert!(
                    initial_gap > 20.0,
                    "the original production layout should reproduce the reported band"
                );
            }
        }
    }
}

/// 连续发送真实按下、拖动和释放事件，复现缩窄时黑带持续存在的生产交互。
fn verify_drag() {
    for fixed in [false, true] {
        let ctx = egui::Context::default();
        platform::configure_fonts(&ctx);
        ctx.set_theme(egui::Theme::Light);
        let mut metrics = (0.0, 0.0);
        let mut edge = 240.0;
        let mut worst_gap = 0.0_f32;
        for frame in 0..9 {
            let target = match frame {
                3 => 160.0,
                4 => 96.0,
                5.. => 180.0,
                _ => edge,
            };
            let point = egui::pos2(target, 600.0);
            let events = match frame {
                2 | 6 => vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 2,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                3..=5 => vec![egui::Event::PointerMoved(point)],
                _ => Vec::new(),
            };
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1380.0, 800.0),
                    )),
                    time: Some(frame as f64 * 0.1),
                    events,
                    ..Default::default()
                },
                |ui| metrics = render(ui, fixed, 240.0),
            );
            output.drop_without_applying_deltas();
            if frame == 1 {
                edge = metrics.1;
            }
            let gap = metrics.1 - metrics.0;
            println!(
                "drag fixed={fixed}, frame={frame}, clip={}, allocated={}, gap={gap}",
                metrics.0, metrics.1
            );
            if (3..=5).contains(&frame) {
                worst_gap = worst_gap.max(gap);
            }
        }
        if fixed {
            assert!(worst_gap <= 1.1);
        } else {
            assert!(worst_gap > 100.0);
        }
    }
}

struct Preview {
    fixed: bool,
    frames: u32,
    done: Arc<AtomicBool>,
    output: std::path::PathBuf,
    edge: f32,
}

impl eframe::App for Preview {
    /// 只保存本验证窗口的图形帧缓冲，不捕获桌面或其他应用。
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let (_, right) = render(ui, self.fixed, 240.0);
        if self.frames == 1 {
            self.edge = right;
        }
        self.frames += 1;
        if self.frames == 6 {
            let output = self.output.clone();
            let done = self.done.clone();
            let ctx = ui.ctx().clone();
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Screenshot(
                    egui::ScreenshotCallback::new(move |capture| {
                        let bytes: Vec<u8> =
                            capture.pixels.iter().flat_map(|p| p.to_array()).collect();
                        image::save_buffer(
                            output,
                            &bytes,
                            capture.width() as u32,
                            capture.height() as u32,
                            image::ColorType::Rgba8,
                        )
                        .unwrap();
                        done.store(true, Ordering::SeqCst);
                        ctx.request_repaint();
                    }),
                ));
        }
        if self.done.load(Ordering::SeqCst) || self.frames > 180 {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }

    /// 对本验证窗口注入连续拖动，截图时保持侧栏处于缩窄的真实交互状态。
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        let point = egui::pos2(if self.frames == 2 { self.edge } else { 160.0 }, 600.0);
        match self.frames {
            2 | 7 => input.events.extend([
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    pressed: self.frames == 2,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                },
            ]),
            3..=6 => input.events.push(egui::Event::PointerMoved(point)),
            _ => {}
        }
    }
}

/// 默认执行无桌面布局断言；提供 PNG 路径和 fixed/original 参数时输出独立窗口预览。
fn main() -> eframe::Result {
    verify_layout();
    verify_drag();
    let Some(output) = std::env::args_os().nth(1) else {
        return Ok(());
    };
    let fixed = std::env::args().nth(2).as_deref() != Some("original");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("墨页侧栏独立验证")
            .with_inner_size([1380.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Inkstone Sidebar QA",
        options,
        Box::new(move |cc| {
            platform::configure_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_theme(egui::Theme::Light);
            Ok(Box::new(Preview {
                fixed,
                frames: 0,
                done: Arc::new(AtomicBool::new(false)),
                output: output.into(),
                edge: 240.0,
            }))
        }),
    )
}
