use super::{
    EditorState,
    model::{self, Kind},
    multi::{DocumentSelection, NodeKey, Position},
};

/// 只恢复列表中某项时必须真正退出列表，前后未选项目的文字和格式保持不变。
#[test]
fn normal_body_detaches_one_adjacent_list_item() {
    for source in [
        "- **甲**\n- *乙*\n- 丙\n",
        "1. **甲**\n2. *乙*\n3. 丙\n",
        "- [x] **甲**\n- [ ] *乙*\n- [ ] 丙\n",
    ] {
        for index in 0..3 {
            let editor = EditorState {
                selection: Some((index, 0..1)),
                ..Default::default()
            };
            let changed = editor.set_block_kind(source, "p").unwrap();
            let leaves = model::parse(&changed);
            assert_eq!(
                leaves
                    .iter()
                    .map(|leaf| leaf.text.as_str())
                    .collect::<Vec<_>>(),
                ["甲", "乙", "丙"],
                "{changed}"
            );
            for (position, leaf) in leaves.iter().enumerate() {
                if position == index {
                    assert_eq!(leaf.list_depth, 0, "{changed}");
                    assert!(matches!(leaf.kind, Kind::Paragraph), "{changed}");
                    assert!(leaf.task.is_none(), "{changed}");
                } else {
                    assert_eq!(leaf.list_depth, 1, "{changed}");
                }
            }
            assert!(leaves[0].marks[0].bold, "{changed}");
            assert!(leaves[1].marks[0].italic, "{changed}");
        }
    }
}

/// 引用的段内换行退出引用后不重新生成容器前缀，同时保留可见换行和强调。
#[test]
fn normal_body_removes_quote_continuation_from_hard_lines() {
    let source = "> 第一行  \n> **第二行**\n\n后文\n";
    let editor = EditorState {
        selection: Some((0, 0..2)),
        ..Default::default()
    };
    let changed = editor.set_block_kind(source, "p").unwrap();
    let leaves = model::parse(&changed);
    assert_eq!(leaves[0].text, "第一行\n第二行", "{changed}");
    assert_eq!(leaves[0].quote_depth, 0, "{changed}");
    assert!(leaves[0].marks[4..].iter().all(|m| m.bold), "{changed}");
    assert_eq!(leaves[1].text, "后文", "{changed}");
}

/// 从代码块恢复正文时星号等符号仍是原文字，前后相邻正文不能被合并。
#[test]
fn normal_body_keeps_literal_code_and_separate_neighboring_paragraphs() {
    let source = "前文\n```text\n**字面星号**\n第二行\n```\n后文\n";
    let editor = EditorState {
        selection: Some((1, 0..3)),
        ..Default::default()
    };
    let changed = editor.set_block_kind(source, "p").unwrap();
    let leaves = model::parse(&changed);
    assert_eq!(
        leaves
            .iter()
            .map(|leaf| leaf.text.as_str())
            .collect::<Vec<_>>(),
        ["前文", "**字面星号**\n第二行", "后文"],
        "{changed}"
    );
    assert!(matches!(leaves[1].kind, Kind::Paragraph));
    assert!(leaves[1].marks.iter().all(|m| !m.bold), "{changed}");
}

/// 跨多个列表项目恢复正文必须保留各段和选区文字，末尾零宽选区不更改下一标题。
#[test]
fn normal_body_resets_selected_items_without_touching_endpoint_heading() {
    let source = "- **甲**\n- *乙*\n\n## 保留标题\n";
    let mut editor = EditorState::default();
    editor.multi.document = Some(DocumentSelection {
        anchor: Position {
            key: NodeKey::Leaf(0),
            offset: 0,
        },
        focus: Position {
            key: NodeKey::Leaf(2),
            offset: 0,
        },
        entire: false,
    });
    let changed = editor.set_block_kind(source, "p").unwrap();
    editor.remap_block_selection(source, &changed);
    let leaves = model::parse(&changed);
    assert_eq!(leaves.len(), 3, "{changed}");
    assert!(
        leaves[..2]
            .iter()
            .all(|leaf| matches!(leaf.kind, Kind::Paragraph) && leaf.list_depth == 0),
        "{changed}"
    );
    assert!(matches!(leaves[2].kind, Kind::Heading(2)), "{changed}");
    assert_eq!(
        editor.selected_text(&changed, false).as_deref(),
        Some("甲\n乙\n")
    );
}

/// 重复点击已是正文的段落不会改写源码，也不会意外去掉行内格式。
#[test]
fn normal_body_on_existing_paragraph_is_idempotent() {
    let source = "**普通正文**\n软换行\n\n后文\n";
    let editor = EditorState {
        selection: Some((0, 0..2)),
        ..Default::default()
    };
    assert_eq!(editor.set_block_kind(source, "p").as_deref(), Some(source));
}

/// 代码终止换行恢复正文后不再计入字符偏移，跨段部分选区不能额外覆盖后文。
#[test]
fn normal_body_keeps_partial_selection_after_code_endings() {
    for (source, expected) in [
        ("```\nabc\n```\n\ndef\n", "bc\nde"),
        ("```\nabc\n\nghi\n```\n\ndef\n", "bc\nghi\nde"),
    ] {
        for reverse in [false, true] {
            let start = Position {
                key: NodeKey::Leaf(0),
                offset: 1,
            };
            let end = Position {
                key: NodeKey::Leaf(1),
                offset: 2,
            };
            let mut editor = EditorState::default();
            editor.multi.document = Some(DocumentSelection {
                anchor: if reverse { end } else { start },
                focus: if reverse { start } else { end },
                entire: false,
            });
            let changed = editor.set_block_kind(source, "p").unwrap();
            editor.remap_body_selection(source, &changed);
            assert_eq!(
                editor.selected_text(&changed, false).as_deref(),
                Some(expected),
                "{changed}"
            );
        }
    }
}
