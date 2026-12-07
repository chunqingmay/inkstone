use eframe::egui;
mod browser;
pub use browser::{edge_browser_status, open_external_url};

/// 从内嵌 PNG 读取窗口图标，部署时不依赖旁边存在图像文件。
pub fn window_icon() -> egui::IconData {
    let image = image::load_from_memory(include_bytes!("../../assets/icon.png"))
        .expect("embedded icon must be valid PNG")
        .into_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

/// 加载 Windows 中文字体，避免中文正文显示为缺字方框。
pub fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in ["C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/simhei.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("chinese".into(), egui::FontData::from_owned(bytes).into());
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, "chinese".into());
            }
            break;
        }
    }
    let mut bold_family = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/msyhbd.ttc") {
        fonts.font_data.insert(
            "chinese-bold".into(),
            egui::FontData::from_owned(bytes).into(),
        );
        bold_family.insert(0, "chinese-bold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("inkstone-bold".into()), bold_family);
    for (name, regular, bold) in [
        (
            "宋体",
            "C:/Windows/Fonts/simsun.ttc",
            "C:/Windows/Fonts/simsun.ttc",
        ),
        (
            "Times New Roman",
            "C:/Windows/Fonts/times.ttf",
            "C:/Windows/Fonts/timesbd.ttf",
        ),
    ] {
        for (family, path) in [(name.to_owned(), regular), (format!("{name}-bold"), bold)] {
            let mut fallback = fonts.families[&egui::FontFamily::Proportional].clone();
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert(family.clone(), egui::FontData::from_owned(bytes).into());
                fallback.insert(0, family.clone());
            }
            fonts
                .families
                .insert(egui::FontFamily::Name(family.into()), fallback);
        }
    }
    ctx.set_fonts(fonts);
}

/// 获取显示字体族；默认中文字体走比例字体，确保测试及未安装字体的机器仍有后备字体。
pub fn display_font(name: &str) -> egui::FontFamily {
    match name {
        "宋体" | "Times New Roman" => egui::FontFamily::Name(name.into()),
        _ => egui::FontFamily::Proportional,
    }
}

/// 打开 Windows 默认应用设置，由用户完成受系统保护的默认程序选择。
pub fn open_default_apps() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps")
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
