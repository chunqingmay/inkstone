use super::*;
use pulldown_cmark::Alignment;

/// 列表按 Enter 生成新条目，包括空项目与新任务框，有序列表延续编号。
#[test]
fn list_newlines_create_editable_items() {
    for source in ["- 第一项\n", "3. 第一项\n", "- [x] 第一项\n"] {
        let mut leaf = model::parse(source).remove(0);
        leaf.replace_text("第一项\n".into());
        let saved = leaf.apply(source);
        let leaves = model::parse(&saved);
        assert_eq!(leaves.len(), 2, "{saved}");
        assert!(leaves[1].text.is_empty(), "{saved}");
        if source.starts_with("3.") {
            assert!(saved.contains("4. "));
        }
        if source.contains("[x]") {
            assert_eq!(
                leaves[1].task.as_ref().map(|(_, checked)| *checked),
                Some(false)
            );
        }
    }
}

/// 表格中的单元格必须接受真实输入事件，输入竖线也不能破坏相邻列。
#[test]
fn table_grid_accepts_actual_typing() {
    let ctx = egui::Context::default();
    crate::platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    let mut source = "| A | B |\n|---|---|\n| 原值 | 保留 |\n".to_owned();
    let mut position = egui::Pos2::ZERO;
    for frame in 0..4 {
        let events = match frame {
            1 | 2 => vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            3 => vec![egui::Event::Text("|新".into())],
            _ => Vec::new(),
        };
        let mut change = None;
        let output = ctx.run_ui(
            egui::RawInput {
                time: Some(frame as f64 * 0.1),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                change = editor.show(ui, &source, 18.0, "file:///");
            },
        );
        if frame == 0 {
            position = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == "原值" => {
                        Some(text.pos + egui::vec2(10.0, 8.0))
                    }
                    _ => None,
                })
                .expect("table cells must actually be painted");
        }
        if let Some(value) = change {
            source = value;
        }
        output.drop_without_applying_deltas();
    }
    let tables = table::parse(&source);
    assert!(
        tables[0].rows[1][0]
            .leaf
            .as_ref()
            .unwrap()
            .text
            .contains("|新")
    );
    assert_eq!(tables[0].rows[1].len(), 2);
    assert_eq!(tables[0].rows[1][1].leaf.as_ref().unwrap().text, "保留");
}

/// 真实 Enter 与后续文字事件必须进入第二个项目，而不是丢焦点或写回第一个项目。
#[test]
fn typing_after_list_enter_follows_new_item() {
    let ctx = egui::Context::default();
    crate::platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    let mut source = "- 第一项\n".to_owned();
    let mut position = egui::Pos2::ZERO;
    for frame in 0..7 {
        let events = match frame {
            1 | 2 => vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            3 => vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            5 => vec![egui::Event::Text("第二项".into())],
            _ => Vec::new(),
        };
        let mut change = None;
        let output = ctx.run_ui(
            egui::RawInput {
                time: Some(frame as f64 * 0.1),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                change = editor.show(ui, &source, 18.0, "file:///");
            },
        );
        if frame == 0 {
            position = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == "第一项" => Some(
                        text.pos
                            + text
                                .galley
                                .pos_from_cursor(egui::text::CCursor::new(3))
                                .center()
                                .to_vec2(),
                    ),
                    _ => None,
                })
                .unwrap();
        }
        if let Some(value) = change {
            source = value;
        }
        output.drop_without_applying_deltas();
    }
    let leaves = model::parse(&source);
    assert_eq!(leaves.len(), 2, "{source}");
    assert_eq!(leaves[0].text, "第一项");
    assert_eq!(leaves[1].text, "第二项");
}

/// 表格结构修改不得把嵌套引用中的后续行移出引用容器。
#[test]
fn quoted_table_structure_keeps_container() {
    let source = "> | A | B |\n> |---|---|\n> | x | y |\n\n结尾\n";
    let changed = table::parse(source)[0]
        .operate(source, 1, 0, "row-after")
        .unwrap();
    assert_eq!(table::parse(&changed)[0].rows.len(), 3);
    let quotes = pulldown_cmark::Parser::new_ext(&changed, pulldown_cmark::Options::all())
        .filter(|event| {
            matches!(
                event,
                pulldown_cmark::Event::Start(pulldown_cmark::Tag::BlockQuote(_))
            )
        })
        .count();
    assert_eq!(quotes, 1, "{changed}");
    assert!(changed.ends_with("\n结尾\n"));
}

/// 行列增删及对齐应保留其他单元格的链接、加粗、转义竖线，并保护表头及最后一列。
#[test]
fn table_structure_and_inline_content_roundtrip() {
    let source = "| 名称 | 内容 |\n| :--- | ---: |\n| **中文** | a\\|b |\n| [链接](https://example.com) | 后文 |\n\n表格之后\n";
    let table = table::parse(source).remove(0);
    assert_eq!(table.rows.len(), 3);
    let added = table.operate(source, 1, 0, "column-after").unwrap();
    let wider = table::parse(&added).remove(0);
    assert_eq!(wider.alignment.len(), 3);
    assert!(added.contains("**中文**"));
    assert!(added.contains("a\\|b"));
    let aligned = wider.operate(&added, 1, 1, "center").unwrap();
    assert_eq!(table::parse(&aligned)[0].alignment[1], Alignment::Center);
    let removed = table::parse(&aligned)[0]
        .operate(&aligned, 1, 1, "column-delete")
        .unwrap();
    assert_eq!(table::parse(&removed)[0].alignment.len(), 2);
    let row_added = table::parse(&removed)[0]
        .operate(&removed, 1, 0, "row-after")
        .unwrap();
    assert_eq!(table::parse(&row_added)[0].rows.len(), 4);
    assert!(row_added.ends_with("\n表格之后\n"));
    assert!(table.operate(source, 0, 0, "row-delete").is_none());
    assert!(
        table::parse("| A |\n|---|\n| x |\n")[0]
            .operate("| A |\n|---|\n| x |\n", 1, 0, "column-delete")
            .is_none()
    );
}

/// 单元格输入竖线不能新增列，单元格选区可以用相同行内格式工具修改。
#[test]
fn table_cell_text_and_formatting_preserve_columns() {
    let source = "| A | B |\n|---|---|\n| 原值 | 保留 |\n";
    let table = table::parse(source).remove(0);
    let mut leaf = table.rows[1][0].leaf.clone().unwrap();
    leaf.replace_text("新|值".into());
    let changed = table.apply_cell(source, 1, 0, &leaf);
    let mut editor = EditorState::default();
    editor.table_selection = Some((0, 1, 0, 0..3));
    let formatted = editor.inline_command(&changed, "bold", None).unwrap();
    let restored = table::parse(&formatted).remove(0);
    assert_eq!(restored.rows[1].len(), 2);
    assert_eq!(restored.rows[1][0].leaf.as_ref().unwrap().text, "新|值");
    assert!(
        restored.rows[1][0]
            .leaf
            .as_ref()
            .unwrap()
            .marks
            .iter()
            .all(|m| m.bold)
    );
    assert_eq!(restored.rows[1][1].leaf.as_ref().unwrap().text, "保留");
}

/// 普通段落可以转为多种列表，列表和引用也能恢复正文，六级标题保存为正确标记。
#[test]
fn block_styles_support_lists_and_reverse_conversion() {
    for (format, marker) in [
        ("list", "- "),
        ("ordered", "1. "),
        ("task", "- [ ] "),
        ("quote", "> "),
        ("h6", "###### "),
    ] {
        let mut editor = EditorState::default();
        editor.selection = Some((0, 0..2));
        let formatted = editor.set_block_kind("**正文**\n", format).unwrap();
        assert!(formatted.starts_with(marker), "{formatted}");
        assert_eq!(model::parse(&formatted)[0].text, "正文");
        let restored = editor.set_block_kind(&formatted, "p").unwrap();
        assert_eq!(restored, "**正文**\n");
    }
}

/// 拖选后点击格式按钮，逻辑范围及失焦高亮都应保留，操作必须作用于该范围。
#[test]
fn clicking_toolbar_keeps_selection_visible_and_effective() {
    let ctx = egui::Context::default();
    crate::platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    let mut source = "Selected text\n".to_owned();
    let (mut start, mut end, mut button) = (egui::Pos2::ZERO, egui::Pos2::ZERO, egui::Pos2::ZERO);
    let mut highlighted = false;
    for frame in 0..7 {
        let click = |position, pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let events = match frame {
            1 => vec![egui::Event::PointerMoved(start), click(start, true)],
            2 => vec![egui::Event::PointerMoved(end)],
            3 => vec![click(end, false)],
            4 => vec![egui::Event::PointerMoved(button), click(button, true)],
            5 => vec![click(button, false)],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            time: Some(frame as f64 * 0.1),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            let response = ui.button("加粗");
            button = response.rect.center();
            if response.clicked() {
                source = editor
                    .format_selection(&source, true)
                    .expect("toolbar must use prior range");
            }
            if let Some(value) = editor.show(ui, &source, 18.0, "file:///") {
                source = value;
            }
        });
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                if text.galley.job.text == "Selected text" {
                    if frame == 0 {
                        start = text.pos
                            + text
                                .galley
                                .pos_from_cursor(egui::text::CCursor::new(0))
                                .center()
                                .to_vec2();
                        end = text.pos
                            + text
                                .galley
                                .pos_from_cursor(egui::text::CCursor::new(8))
                                .center()
                                .to_vec2();
                    }
                    if frame == 6 {
                        let color = ctx.style_of(ctx.theme()).visuals.selection.bg_fill;
                        highlighted = text
                            .galley
                            .rows
                            .iter()
                            .flat_map(|row| &row.row.visuals.mesh.vertices)
                            .any(|v| v.color == color);
                    }
                }
            }
        }
        output.drop_without_applying_deltas();
    }
    assert!(
        editor
            .selection
            .as_ref()
            .is_some_and(|(_, range)| !range.is_empty())
    );
    assert!(source.contains("**Selected**"), "{source}");
    assert!(highlighted, "unfocused selection must be painted");
}
