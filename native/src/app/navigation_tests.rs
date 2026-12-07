use super::*;

/// 格式边界保护在阅读视图中也必须零显示，不能只修好编辑文本却在预览泄漏标记。
#[test]
fn format_boundaries_are_invisible_in_reading_view() {
    let ctx = egui::Context::default();
    platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    editor.selection = Some((0, 0..5));
    let source = editor.inline_command("Ctrl+F\n", "bold", None).unwrap();
    let mut reader = editing_tests::reader(Document::parse(None, source));
    reader.visual = false;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..Default::default()
        },
        |ui| reader.body(ui),
    );
    let labels = output
        .shapes
        .iter()
        .filter_map(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                Some(text.galley.job.text.as_str())
            } else {
                None
            }
        })
        .collect::<String>();
    output.drop_without_applying_deltas();
    assert!(labels.contains("Ctrl+F"), "{labels}");
    assert!(
        !labels.contains("inkstone:format") && !labels.contains("**"),
        "{labels}"
    );
}

/// 通过真实侧栏点击驱动长文档滚动，检查目标光标或标题实际进入正文裁剪区域。
fn check_navigation(mode: &str) {
    let context = egui::Context::default();
    platform::configure_fonts(&context);
    let before = (0..35)
        .map(|i| format!("这是前面的正文段落 {i}，用于检查实际滚动。\n\n"))
        .collect::<String>();
    let after = (0..20)
        .map(|i| format!("后续段落 {i}。\n\n"))
        .collect::<String>();
    let source = format!("# 顶部\n\n{before}## 导航目标\n\n{after}");
    let mut reader = editing_tests::reader(Document::parse(None, source.clone()));
    reader.visual = mode == "visual";
    reader.source = mode == "source";
    let offset = reader.document.headings[1].source_start;
    let mut point = egui::Pos2::ZERO;
    let mut visible = false;
    for frame in 0..7 {
        let events = match frame {
            1 | 2 => vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            time: Some(frame as f64 * 0.3),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 650.0),
            )),
            events,
            ..Default::default()
        };
        let output = context.run_ui(input, |ui| {
            reader.toolbar(ui);
            reader.sidebar(ui);
            reader.body(ui);
        });
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                if frame == 0 && text.galley.job.text == "导航目标" && text.pos.x < 240.0 {
                    point = text.pos + egui::vec2(8.0, 8.0);
                }
                if frame == 6 {
                    if reader.source && text.galley.job.text == source {
                        let cursor = text.galley.pos_from_cursor(egui::text::CCursor::new(
                            source[..offset].chars().count(),
                        ));
                        visible = shape
                            .clip_rect
                            .contains(text.pos + cursor.center().to_vec2());
                    } else if !reader.source
                        && text.galley.job.text == "导航目标"
                        && text.pos.x > 240.0
                    {
                        visible = shape.clip_rect.contains(text.pos + egui::vec2(2.0, 8.0));
                    }
                }
            }
        }
        output.drop_without_applying_deltas();
    }
    assert_eq!(
        reader.editor.active_heading,
        Some(1),
        "侧栏点击应到达目标：{mode}"
    );
    assert_eq!(reader.source, mode == "source", "导航不应强制切换视图");
    assert!(visible, "目标必须实际进入正文可见区域：{mode}");
}

/// 阅读预览的锚点导航必须真正滚动。
#[test]
fn outline_navigates_reading_view() {
    check_navigation("reading");
}

/// 可视化编辑中的目录需要驱动编辑区，而非仅通知阅读缓存。
#[test]
fn outline_navigates_visual_view() {
    check_navigation("visual");
}

/// 源码模式使用 UTF-8 字节偏移转换字符光标后定位，不能跳到错误中文位置。
#[test]
fn outline_navigates_source_view() {
    check_navigation("source");
}
