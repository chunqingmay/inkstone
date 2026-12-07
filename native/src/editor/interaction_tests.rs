use super::*;

/// 通过 egui 指针和文本事件编辑排版文字，确认真实输入回写 Markdown。
#[test]
fn rendered_text_accepts_real_typing_events() {
    let ctx = egui::Context::default();
    crate::platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    let mut source = "**Editable** paragraph.\n".to_owned();
    let mut position = egui::Pos2::ZERO;
    for frame in 0..3 {
        let events = match frame {
            1 => vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            2 => vec![
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Text("中文".into()),
            ],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let mut change = None;
        let output = ctx.run_ui(input, |ui| {
            change = editor.show(ui, &source, 18.0, "file:///");
        });
        if frame == 0 {
            position = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == "Editable paragraph." => {
                        Some(text.pos + egui::vec2(20.0, 8.0))
                    }
                    _ => None,
                })
                .expect("editable text must actually be painted");
        }
        if let Some(value) = change {
            source = value;
        }
        output.drop_without_applying_deltas();
    }
    assert!(model::parse(&source)[0].text.contains("中文"), "{source}");
    assert!(source.contains("**"));
}

/// 撤销和重做恢复真实源码，切换文档必须隔离旧文档历史。
#[test]
fn history_restores_content_and_resets_between_documents() {
    let mut editor = EditorState::default();
    editor.remember("第一稿");
    assert_eq!(editor.undo("第二稿").as_deref(), Some("第一稿"));
    assert_eq!(editor.redo("第一稿").as_deref(), Some("第二稿"));
    editor.reset();
    assert!(editor.undo("另一份文档").is_none());
}
