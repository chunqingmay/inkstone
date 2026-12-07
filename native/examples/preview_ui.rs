#![allow(dead_code)]
#[path = "../src/app/mod.rs"]
mod app;
#[path = "../src/document/mod.rs"]
mod document;
#[path = "../src/editor/mod.rs"]
mod editor;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/settings/mod.rs"]
mod settings;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

struct Preview {
    reader: app::Reader,
    frames: u32,
    done: Arc<AtomicBool>,
    output: std::path::PathBuf,
}

impl eframe::App for Preview {
    /// 只截取本程序自身的图形帧缓冲，不调用桌面捕获，不读取其他窗口。
    fn ui(&mut self, ui: &mut eframe::egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut self.reader, ui, frame);
        self.frames += 1;
        if self.frames == 6 {
            let output = self.output.clone();
            let done = self.done.clone();
            let ctx = ui.ctx().clone();
            ui.ctx()
                .send_viewport_cmd(eframe::egui::ViewportCommand::Screenshot(
                    eframe::egui::ScreenshotCallback::new(move |capture| {
                        let bytes: Vec<u8> = capture
                            .pixels
                            .iter()
                            .flat_map(|pixel| pixel.to_array())
                            .collect();
                        image::save_buffer(
                            &output,
                            &bytes,
                            capture.width() as u32,
                            capture.height() as u32,
                            image::ColorType::Rgba8,
                        )
                        .expect("save own UI preview");
                        done.store(true, Ordering::SeqCst);
                        ctx.request_repaint();
                    }),
                ));
        }
        if self.done.load(Ordering::SeqCst) || self.frames > 180 {
            ui.ctx()
                .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

/// 在隔离示例会话中输出真实原生功能区截图，完成后自动关闭窗口。
fn main() -> eframe::Result {
    let output = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .expect("output PNG path");
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("墨页界面自检")
            .with_inner_size([1380.0, 900.0])
            .with_icon(platform::window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Inkstone UI Preview",
        options,
        Box::new(move |cc| {
            Ok(Box::new(Preview {
                reader: app::Reader::preview(cc),
                frames: 0,
                done: Arc::new(AtomicBool::new(false)),
                output,
            }))
        }),
    )
}
