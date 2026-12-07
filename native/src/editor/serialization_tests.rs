use super::*;

/// 查找完整短语能跨过不可见格式边界，内部注释本身不能成为搜索结果。
#[test]
fn search_matches_visible_text_across_format_boundaries() {
    let mut editor = EditorState::default();
    editor.selection = Some((0, 0..5));
    let source = editor.inline_command("Ctrl+F\n", "bold", None).unwrap();
    let id = egui::Id::unique("search-regression");
    let mut cache = CommonMarkCache::default();
    *cache.search_query_mut(&id) = "Ctrl+F".into();
    cache.update_search_matches(&id, &source);
    assert_eq!(cache.search_ranges(&id).len(), 1);
    *cache.search_query_mut(&id) = "inkstone:format".into();
    cache.update_search_matches(&id, &source);
    assert!(cache.search_ranges(&id).is_empty());
}

/// 真实 Backspace 事件删除格式尾部字符时，不得把分隔符插入编辑文字。
#[test]
fn native_backspace_at_formatted_boundary_keeps_body_text() {
    let ctx = egui::Context::default();
    crate::platform::configure_fonts(&ctx);
    let mut editor = EditorState::default();
    let mut source = "**Ctrl+F**tail\n".to_owned();
    for frame in 0..3 {
        if frame == 1 {
            let id = egui::Id::unique(("visual-leaf", 0_u64, 0_usize));
            let mut state = egui::text_edit::TextEditState::load(&ctx, id).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(5),
                    egui::text::CCursor::new(6),
                )));
            state.store(&ctx, id);
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        let events = if frame == 1 {
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]
        } else {
            Vec::new()
        };
        let mut changed = None;
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                changed = editor.show(ui, &source, 18.0, "file:///");
            },
        );
        if let Some(value) = changed {
            source = value;
        }
        output.drop_without_applying_deltas();
    }
    assert_eq!(model::parse(&source)[0].text, "Ctrl+tail");
}

/// 标点、中文和既有格式的任意短选区应用四种格式，都必须保持可见文字完全一致。
#[test]
fn all_punctuation_ranges_keep_text() {
    for source in [
        "Ctrl+F\n",
        "**Ctrl+F**tail\n",
        "*Ctrl+F*\n",
        "~~Ctrl+F~~\n",
        "`Ctrl+F`\n",
        "中文，文本\n",
        "A &amp; B\n",
    ] {
        let expected = model::parse(source)[0].text.clone();
        for start in 0..expected.chars().count().min(8) {
            for end in start + 1..=expected.chars().count().min(8) {
                for format in ["bold", "italic", "strike", "code"] {
                    let mut editor = EditorState::default();
                    editor.selection = Some((0, start..end));
                    let result = editor
                        .inline_command(source, format, None)
                        .unwrap_or_else(|| {
                            panic!("valid selection was rejected: {source} {format} {start}..{end}")
                        });
                    assert_eq!(model::parse(&result)[0].text, expected, "{result}");
                }
            }
        }
    }
}

/// 连续格式操作不得累计标记为正文，也不能改变选区的字符含义。
#[test]
fn repeated_overlapping_formats_do_not_accumulate_markers() {
    let mut source = "Ctrl+F\n".to_owned();
    let mut editor = EditorState::default();
    for step in 0..80 {
        let start = step % 4;
        let end = 5 + step % 2;
        editor.selection = Some((0, start..end));
        source = editor
            .inline_command(
                &source,
                ["bold", "strike", "italic", "code"][step % 4],
                None,
            )
            .unwrap();
        assert_eq!(
            model::parse(&source)[0].text,
            "Ctrl+F",
            "step {step}: {source}"
        );
    }
}

/// 删除改变格式边界时必须同时调整正文和格式；输入的实体样式字符串仍是普通文字。
#[test]
fn deleting_formatted_boundary_and_typing_entities_keep_text() {
    let source = "**Ctrl+F**tail\n";
    let mut leaf = model::parse(source).remove(0);
    leaf.edit_range(5..6, "");
    assert_eq!(model::parse(&leaf.apply(source))[0].text, "Ctrl+tail");
    leaf.replace_text("Ctrl&copy;+tail".into());
    assert_eq!(model::parse(&leaf.apply(source))[0].text, "Ctrl&copy;+tail");
}

/// 用户本来输入的星号、波浪号和格式边界注释文字不能被误删或当成应用标记隐藏。
#[test]
fn literal_symbols_remain_literal() {
    let original = "文字\n";
    let mut leaf = model::parse(original).remove(0);
    let literal = "**原有星号** ~~波浪号~~ <!--inkstone:format--> &copy;";
    leaf.replace_text(literal.into());
    assert_eq!(model::parse(&leaf.apply(original))[0].text, literal);
}

/// 剪切精确删除选中字符并保留其余文字格式，之后的收缩选区不会删除相邻字符。
#[test]
fn cut_selection_has_explicit_delete_semantics() {
    let source = "**Ctrl+F**tail\n";
    let mut editor = EditorState::default();
    editor.selection = Some((0, 5..6));
    assert_eq!(editor.selected_text(source, false).as_deref(), Some("F"));
    let cut = editor.replace_selection(source, "", false).unwrap();
    editor.collapse_selection(source, false);
    assert_eq!(model::parse(&cut)[0].text, "Ctrl+tail");
    let inserted = editor.replace_selection(&cut, "Z", false).unwrap();
    assert_eq!(model::parse(&inserted)[0].text, "Ctrl+Ztail");
}
