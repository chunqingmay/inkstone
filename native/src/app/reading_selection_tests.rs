use super::*;
use std::{collections::HashMap, sync::Arc};

/// 从生产阅读页运行一帧输入并返回实际文字几何和剪贴板输出。
fn frame(
    ctx: &egui::Context,
    reader: &mut Reader,
    time: f64,
    events: Vec<egui::Event>,
) -> (
    HashMap<String, (egui::Pos2, Arc<egui::Galley>)>,
    Vec<String>,
) {
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 700.0),
            )),
            events,
            time: Some(time),
            ..Default::default()
        },
        |ui| reader.body(ui),
    );
    let layout = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(text) => Some((
                text.galley.job.text.clone(),
                (text.pos, text.galley.clone()),
            )),
            _ => None,
        })
        .collect();
    let copied = output
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    output.drop_without_applying_deltas();
    (layout, copied)
}

/// 生成普通指针主键事件。
fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }
}

/// 阅读页正反向跨段落拖选都应复制正文、行内样式、代码和表格，代码不得被漏掉。
#[test]
fn reading_selection_includes_every_visible_block() {
    for (source, first, expected) in [
        ("AA\n\nBB\n", "AA", "A\n\nB"),
        ("AA **bold** ZZ\n\nBB\n", "AA ", "A bold ZZ\n\nB"),
        (
            "AA\n\n```rust\ncode\nline\n```\n\nBB\n",
            "AA",
            "A\n\ncode\nline\n\nB",
        ),
        (
            "AA\n\n| H | I |\n|---|---|\n| C | D |\n\nBB\n",
            "AA",
            "A\n\nH  I\nC  D\n\nB",
        ),
    ] {
        for reverse in [false, true] {
            let ctx = egui::Context::default();
            platform::configure_fonts(&ctx);
            let mut reader = editing_tests::reader(Document::parse(None, source.into()));
            reader.visual = false;
            let (layout, _) = frame(&ctx, &mut reader, 0.0, Vec::new());
            let point = |text: &str| {
                let (pos, galley) = layout.get(text).unwrap();
                *pos + galley
                    .pos_from_cursor(egui::text::CCursor::new(1))
                    .center()
                    .to_vec2()
            };
            let (a, b) = if reverse {
                (point("BB"), point(first))
            } else {
                (point(first), point("BB"))
            };
            frame(
                &ctx,
                &mut reader,
                0.1,
                vec![egui::Event::PointerMoved(a), pointer(a, true)],
            );
            frame(&ctx, &mut reader, 0.2, vec![egui::Event::PointerMoved(b)]);
            frame(&ctx, &mut reader, 0.3, vec![pointer(b, false)]);
            let (_, copied) = frame(&ctx, &mut reader, 0.4, vec![egui::Event::Copy]);
            assert_eq!(copied, [expected], "source={source:?}, reverse={reverse}");
            assert_eq!(
                reader.document.source, source,
                "selection must never change the document"
            );
        }
    }
}
