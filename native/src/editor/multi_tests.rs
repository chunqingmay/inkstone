use super::{
    multi::{DocumentSelection, NodeKey, Position},
    *,
};

struct Session {
    ctx: egui::Context,
    editor: EditorState,
    source: String,
    time: f64,
}

impl Session {
    /// 建立使用真实排版、输入事件与字符坐标的编辑会话。
    fn new(source: &str) -> Self {
        let ctx = egui::Context::default();
        crate::platform::configure_fonts(&ctx);
        let mut session = Self {
            ctx,
            editor: EditorState::default(),
            source: source.into(),
            time: 0.0,
        };
        session.frame(vec![]);
        session
    }

    /// 将系统输入送进实际编辑控件并提交修改，返回系统复制命令中的文字。
    fn frame(&mut self, mut events: Vec<egui::Event>) -> Vec<String> {
        self.time += 0.1;
        let modifiers = events
            .iter()
            .find_map(|e| match e {
                egui::Event::Key { modifiers, .. }
                | egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720.0, 600.0),
                )),
                events,
                time: Some(self.time),
                ..Default::default()
            },
            |ui| {
                if let Some(source) = self.editor.show(ui, &self.source, 18.0, "file:///") {
                    self.editor.remember(&self.source);
                    self.source = source;
                }
            },
        );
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
        copied
    }

    /// 从真实文字布局取得指定 Unicode 光标处的窗口位置。
    fn point(&self, key: NodeKey, offset: usize) -> egui::Pos2 {
        let span = self
            .editor
            .multi
            .spans
            .iter()
            .find(|s| s.key == key)
            .unwrap();
        span.origin
            + span
                .galley
                .pos_from_cursor(egui::text::CCursor::new(offset))
                .center()
                .to_vec2()
    }

    /// 使用按下、移动、释放三帧真实指针事件拖出选区。
    fn drag(&mut self, from: (NodeKey, usize), to: (NodeKey, usize)) {
        let start = self.point(from.0, from.1);
        let end = self.point(to.0, to.1);
        self.frame(vec![egui::Event::PointerMoved(start), pointer(start, true)]);
        self.frame(vec![egui::Event::PointerMoved(end)]);
        self.frame(vec![pointer(end, false)]);
    }
}

/// 生成主键按下或释放事件。
fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }
}

/// 生成完整按键事件，包含平台命令修饰键。
fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        modifiers,
        physical_key: None,
        pressed: true,
        repeat: false,
    }
}

/// 正向和反向拖选必须跨越标题、列表和引用，复制的中文及换行完全一致。
#[test]
fn drag_across_blocks_copies_same_text_in_both_directions() {
    for reverse in [false, true] {
        let mut s =
            Session::new("开头 **第一段** 尾部\n\n## 第二段\n\n- 第三项\n- 第四项\n\n> 最后段落\n");
        let (a, b) = ((NodeKey::Leaf(0), 3), (NodeKey::Leaf(4), 2));
        if reverse {
            s.drag(b, a);
        } else {
            s.drag(a, b);
        }
        assert_eq!(
            s.frame(vec![egui::Event::Copy]),
            vec!["第一段 尾部\n第二段\n第三项\n第四项\n最后"]
        );
        assert!(
            s.editor
                .multi
                .ranges
                .get(&NodeKey::Leaf(2))
                .is_some_and(|r| *r == (0..3))
        );
    }
}

/// 跨段落加粗使用统一开关，保留未选中文字和所有原始可见字符。
#[test]
fn multi_format_toggles_uniformly_without_changing_text() {
    let mut s = Session::new("ab**cd**\n\n第二段\n\n结尾EF\n");
    s.drag((NodeKey::Leaf(0), 1), (NodeKey::Leaf(2), 2));
    let original: Vec<_> = model::parse(&s.source)
        .into_iter()
        .map(|n| n.text)
        .collect();
    let formatted = s.editor.inline_command(&s.source, "bold", None).unwrap();
    let leaves = model::parse(&formatted);
    assert_eq!(
        leaves.iter().map(|n| n.text.clone()).collect::<Vec<_>>(),
        original
    );
    assert!(!leaves[0].marks[0].bold);
    assert!(leaves[0].marks[1..].iter().all(|m| m.bold));
    assert!(leaves[1].marks.iter().all(|m| m.bold));
    assert!(leaves[2].marks[..2].iter().all(|m| m.bold));
    assert!(!leaves[2].marks[2].bold);
    let cleared = s.editor.inline_command(&formatted, "bold", None).unwrap();
    assert!(
        model::parse(&cleared)
            .iter()
            .all(|n| n.marks.iter().all(|m| !m.bold))
    );
    assert_eq!(
        s.editor.selected_text(&cleared, false).as_deref(),
        Some("bcd\n第二段\n结尾")
    );
}

/// 跨块删除必须合并首尾未选文字、保留格式；接着输入和撤销都应作用于同一位置。
#[test]
fn deleting_multiblock_selection_merges_and_keeps_caret() {
    for reverse in [false, true] {
        let original = "**甲乙丙**\n\n## 中间段\n\n*丁戊己*\n\n保留\n";
        let mut s = Session::new(original);
        let (a, b) = ((NodeKey::Leaf(0), 1), (NodeKey::Leaf(2), 2));
        if reverse {
            s.drag(b, a);
        } else {
            s.drag(a, b);
        }
        s.frame(vec![key(egui::Key::Delete, egui::Modifiers::NONE)]);
        assert_eq!(model::parse(&s.source)[0].text, "甲己", "{}", s.source);
        assert_eq!(model::parse(&s.source)[1].text, "保留");
        s.frame(vec![egui::Event::Text("新".into())]);
        assert_eq!(model::parse(&s.source)[0].text, "甲新己", "{}", s.source);
        let previous = s.editor.undo(&s.source).unwrap();
        assert_eq!(model::parse(&previous)[0].text, "甲己");
        assert_eq!(s.editor.undo(&previous).as_deref(), Some(original));
    }
}

/// Ctrl+A、系统粘贴和输入法提交必须替换整篇选区，而不是只修改末尾文本框。
#[test]
fn select_all_replaces_document_with_paste_or_ime() {
    for event in [
        egui::Event::Paste("中文 **原样**".into()),
        egui::Event::Ime(egui::ImeEvent::Commit("中文 **原样**".into())),
    ] {
        let mut s = Session::new("# 标题\n\n正文\n\n![图片](example.png)\n");
        s.frame(vec![key(egui::Key::A, egui::Modifiers::COMMAND)]);
        s.frame(vec![event]);
        assert_eq!(
            model::parse(&s.source)[0].text,
            "中文 **原样**",
            "{}",
            s.source
        );
        assert_eq!(model::parse(&s.source).len(), 1);
        assert!(!s.source.contains("example.png"));
    }
}

/// Shift+方向键从段落边缘继续到相邻段落，范围可以继续向前扩展。
#[test]
fn shift_arrow_extends_selection_past_paragraph_boundary() {
    let mut s = Session::new("第一段\n\n第二段\n");
    let position = s.point(NodeKey::Leaf(0), 3);
    s.frame(vec![
        egui::Event::PointerMoved(position),
        pointer(position, true),
    ]);
    s.frame(vec![pointer(position, false)]);
    s.frame(vec![key(egui::Key::ArrowRight, egui::Modifiers::SHIFT)]);
    s.frame(vec![key(egui::Key::ArrowRight, egui::Modifiers::SHIFT)]);
    assert_eq!(s.frame(vec![egui::Event::Copy]), vec!["\n第"]);
}

/// 跨单元格拖选按行列复制；删除选中文字后表格结构和相邻内容保持有效。
#[test]
fn selection_can_cross_table_cells_without_destroying_grid() {
    let mut s = Session::new("| A | B |\n|---|---|\n| 甲乙 | 丙丁 |\n\n结尾\n");
    s.drag((NodeKey::Cell(0, 1, 0), 1), (NodeKey::Cell(0, 1, 1), 1));
    assert_eq!(s.frame(vec![egui::Event::Copy]), vec!["乙\t丙"]);
    let cut = s.editor.replace_selection(&s.source, "", false).unwrap();
    assert_eq!(
        table::parse(&cut)[0].rows[1][0].leaf.as_ref().unwrap().text,
        "甲",
        "{cut}"
    );
    s.frame(vec![egui::Event::Cut]);
    let tables = table::parse(&s.source);
    assert_eq!(tables[0].rows[1].len(), 2);
    assert_eq!(
        tables[0].rows[1][0].leaf.as_ref().unwrap().text,
        "甲",
        "{}",
        s.source
    );
    assert_eq!(tables[0].rows[1][1].leaf.as_ref().unwrap().text, "丁");
    assert!(s.source.ends_with("结尾\n"));
}

/// 只选择部分多行代码与下段文字时，删除不残留代码围栏或吞掉后续正文。
#[test]
fn deleting_from_code_into_paragraph_preserves_valid_blocks() {
    let mut s = Session::new("```rust\n甲乙\n第二行\n```\n\n最后段落\n\n保留\n");
    s.drag((NodeKey::Leaf(0), 1), (NodeKey::Leaf(1), 2));
    s.frame(vec![egui::Event::Text("新".into())]);
    let leaves = model::parse(&s.source);
    assert_eq!(leaves[0].text.trim_end(), "甲新段落", "{}", s.source);
    assert!(matches!(leaves[0].kind, Kind::Code(_)));
    assert_eq!(leaves[1].text, "保留");
}

/// 没有屏幕几何的工具栏剪切同样按文档顺序收缩反向选区。
#[test]
fn reverse_selection_toolbar_cut_uses_document_start() {
    let mut editor = EditorState::default();
    editor.multi.document = Some(DocumentSelection {
        anchor: Position {
            key: NodeKey::Leaf(1),
            offset: 2,
        },
        focus: Position {
            key: NodeKey::Leaf(0),
            offset: 1,
        },
        entire: false,
    });
    let source = "甲乙丙\n\n丁戊己\n";
    let value = editor.replace_selection(source, "", false).unwrap();
    editor.collapse_selection(source, false);
    assert_eq!(editor.selection, Some((0, 1..1)));
    assert_eq!(model::parse(&value)[0].text, "甲己");
}

/// 粘贴多段文字后继续输入必须接在最后插入的段落末尾，不能回到首段。
#[test]
fn paste_with_blank_line_moves_caret_to_last_inserted_paragraph() {
    let mut s = Session::new("AA\n\nBB\n\nCC\n");
    s.drag((NodeKey::Leaf(0), 1), (NodeKey::Leaf(1), 1));
    s.frame(vec![egui::Event::Paste("x\n\ny".into())]);
    s.frame(vec![egui::Event::Text("!".into())]);
    let text: Vec<_> = model::parse(&s.source)
        .iter()
        .map(|n| n.text.clone())
        .collect();
    assert_eq!(text, ["Ax", "y!B", "CC"], "{}", s.source);
}

/// 硬换行拆成多个列表条目后，选择范围仍包含原来的所有文字块。
#[test]
fn block_style_remaps_selection_when_hard_lines_split_into_items() {
    let mut s = Session::new("AA  \nAB\n\nBB\n\nCC\n");
    s.drag((NodeKey::Leaf(0), 0), (NodeKey::Leaf(1), 2));
    let value = s.editor.set_block_kind(&s.source, "list").unwrap();
    s.editor.remap_block_selection(&s.source, &value);
    assert_eq!(
        s.editor.selected_text(&value, false).as_deref(),
        Some("AA\nAB\nBB")
    );
    let cut = s.editor.replace_selection(&value, "", false).unwrap();
    assert_eq!(
        model::parse(&cut)
            .iter()
            .map(|n| n.text.clone())
            .collect::<Vec<_>>(),
        ["CC"]
    );
}

/// 多行选区中的硬换行没有强调样式，也不能让第二次加粗无法取消。
#[test]
fn hard_line_break_does_not_prevent_toggling_bold_off() {
    let mut s = Session::new("AA  \nAB\n\nBB\n");
    s.drag((NodeKey::Leaf(0), 0), (NodeKey::Leaf(1), 2));
    let value = s.editor.inline_command(&s.source, "bold", None).unwrap();
    assert!(s.editor.format_active(&value, "bold"));
    let clear = s.editor.inline_command(&value, "bold", None).unwrap();
    assert!(
        model::parse(&clear)
            .iter()
            .all(|n| n.marks.iter().all(|m| !m.bold))
    );
}

/// 普通光标粘贴含空行文本后，下一帧输入必须接在最后插入的文字后。
#[test]
fn native_paste_maps_caret_after_splitting_a_paragraph() {
    let mut s = Session::new("甲己\n\n保留\n");
    let position = s.point(NodeKey::Leaf(0), 1);
    s.frame(vec![
        egui::Event::PointerMoved(position),
        pointer(position, true),
    ]);
    s.frame(vec![pointer(position, false)]);
    s.frame(vec![egui::Event::Paste("新\n\n段".into())]);
    s.frame(vec![egui::Event::Text("!".into())]);
    let text: Vec<_> = model::parse(&s.source)
        .iter()
        .map(|n| n.text.clone())
        .collect();
    assert_eq!(text, ["甲新", "段!己", "保留"], "{}", s.source);
}

/// 跨段剪切收缩为普通光标后再粘贴多段文本，仍保持正确插入点和剩余格式。
#[test]
fn cut_then_native_paste_keeps_caret_at_inserted_end() {
    let mut s = Session::new("**甲乙丙**\n\n*丁戊己*\n\n保留\n");
    s.drag((NodeKey::Leaf(0), 1), (NodeKey::Leaf(1), 2));
    let cut = s.editor.replace_selection(&s.source, "", false).unwrap();
    s.editor.collapse_selection(&s.source, false);
    s.source = cut;
    s.frame(vec![]);
    s.editor.paste_requested = true;
    s.editor.deliver_paste(&s.ctx, &s.source, false);
    s.frame(vec![egui::Event::Paste("新\n\n段".into())]);
    s.frame(vec![egui::Event::Text("!".into())]);
    let leaves = model::parse(&s.source);
    assert_eq!(
        leaves.iter().map(|n| n.text.clone()).collect::<Vec<_>>(),
        ["甲新", "段!己", "保留"]
    );
    assert!(leaves[0].marks[0].bold);
    assert!(leaves[1].marks.last().unwrap().italic);
}

/// 两次 Enter 拆出新段落后，紧邻下一帧的输入不能同时落进旧段和新段。
#[test]
fn enter_splits_paragraph_before_next_input_event() {
    let mut s = Session::new("甲乙\n\n保留\n");
    let position = s.point(NodeKey::Leaf(0), 1);
    s.frame(vec![
        egui::Event::PointerMoved(position),
        pointer(position, true),
    ]);
    s.frame(vec![pointer(position, false)]);
    s.frame(vec![
        key(egui::Key::Enter, egui::Modifiers::NONE),
        key(egui::Key::Enter, egui::Modifiers::NONE),
    ]);
    s.frame(vec![egui::Event::Text("新".into())]);
    assert_eq!(
        model::parse(&s.source)
            .iter()
            .map(|n| n.text.clone())
            .collect::<Vec<_>>(),
        ["甲", "新乙", "保留"]
    );
}
