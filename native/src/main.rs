#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod document;
mod editor;
mod platform;
mod settings;

/// 启动原生阅读器；命令行文件路径支持 Windows 默认打开方式。
fn main() -> eframe::Result {
    let argument = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("墨页 · Markdown 阅读器")
            .with_icon(platform::window_icon())
            .with_inner_size([1380.0, 900.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Inkstone Reader",
        options,
        Box::new(move |cc| Ok(Box::new(app::Reader::new(cc, argument)))),
    )
}
