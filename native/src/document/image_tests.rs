use super::{Document, paths};
use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 在实际 Markdown 渲染器中等待图片纹理出现，避免只检查字符串却没验证加载。
fn renders_image(document: &Document) -> bool {
    let ctx = egui::Context::default();
    let mut cache = CommonMarkCache::default();
    for frame in 0..100 {
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 400.0),
                )),
                time: Some(frame as f64 * 0.02),
                ..Default::default()
            },
            |ui| {
                CommonMarkViewer::new()
                    .default_implicit_uri_scheme(document.image_base())
                    .show(ui, &mut cache, &document.rendered);
            },
        );
        let image = output.shapes.iter().any(|shape| match &shape.shape {
            egui::Shape::Rect(rect) => rect.brush.is_some(),
            egui::Shape::Mesh(mesh) => mesh.texture_id != egui::TextureId::default(),
            _ => false,
        });
        output.drop_without_applying_deltas();
        if image {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// 相对图片、插入的绝对地址和原始盘符图片都必须显示，特殊文件名不能被 URL 实体改写。
#[test]
fn local_images_render_with_unicode_spaces_and_literal_percent_names() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("inkstone-image-{}-{nonce}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("中文 空格 # %20 &copy;.png");
    image::RgbaImage::from_pixel(2, 3, image::Rgba([0, 180, 255, 255]))
        .save(&path)
        .unwrap();
    let same_folder = Document::parse(Some(folder.join("文档.md")), String::new());
    let other_folder = Document::parse(Some(folder.join("other/文档.md")), String::new());
    let cases = [
        same_folder.image_reference(&path),
        other_folder.image_reference(&path),
        paths::markdown_address(&path.to_string_lossy().replace('\\', "/")),
    ];
    let mut failed = Vec::new();
    for address in cases {
        let document = Document::parse(
            Some(folder.join("文档.md")),
            format!("![本地图片](<{address}>)"),
        );
        if !renders_image(&document) {
            failed.push(address);
        }
    }
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&folder).unwrap();
    assert!(failed.is_empty(), "images did not render: {failed:?}");
}

/// 新建文档和相对文档路径也使用绝对图片基址，不能退回 file://C: 主机形式。
#[test]
fn image_base_is_absolute_for_unsaved_and_relative_documents() {
    for path in [None, Some(Path::new("relative/文档.md").to_path_buf())] {
        let doc = Document::parse(path, String::new());
        let base = doc.image_base();
        assert!(base.starts_with("file:///"), "{base}");
        assert!(base.ends_with('/'));
    }
}
