#![allow(dead_code)]
#[path = "../src/editor/mod.rs"]
mod editor;
#[path = "../src/platform/mod.rs"]
mod platform;

use eframe::egui::{self, text::CCursor};
use std::{collections::HashMap, sync::Arc};

struct Session {
    ctx: egui::Context,
    editor: editor::EditorState,
    source: String,
    layout: HashMap<String, (egui::Pos2, Arc<egui::Galley>)>,
    time: f64,
}

impl Session {
    /// 使用生产编辑器和真实字体建立独立的输入验证环境。
    fn new(source: &str) -> Self {
        let ctx = egui::Context::default();
        platform::configure_fonts(&ctx);
        let mut session = Self {
            ctx,
            editor: Default::default(),
            source: source.into(),
            layout: HashMap::new(),
            time: 0.0,
        };
        session.frame(Vec::new());
        session
    }

    /// 运行一帧真实输入，保留文字几何并提交生产编辑器返回的修改。
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        self.time += 0.15;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 650.0),
                )),
                events,
                time: Some(self.time),
                ..Default::default()
            },
            |ui| {
                if let Some(value) = self.editor.show(ui, &self.source, 18.0, "file:///") {
                    self.editor.remember(&self.source);
                    self.source = value;
                }
            },
        );
        self.layout = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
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
        copied
    }

    /// 从窗口实际绘制文字中查找指定字符光标的坐标，不访问编辑器私有选区状态。
    fn point(&self, text: &str, offset: usize) -> egui::Pos2 {
        let (origin, galley) = self.layout.get(text).unwrap();
        *origin
            + galley
                .pos_from_cursor(CCursor::new(offset))
                .center()
                .to_vec2()
    }

    /// 真实按下、跨段落移动、释放，模拟用户使用鼠标拖选。
    fn drag(&mut self, from: (&str, usize), to: (&str, usize)) {
        let a = self.point(from.0, from.1);
        let b = self.point(to.0, to.1);
        self.frame(vec![egui::Event::PointerMoved(a), pointer(a, true)]);
        self.frame(vec![egui::Event::PointerMoved(b)]);
        self.frame(vec![pointer(b, false)]);
    }

    /// 读取保存缓冲区的可见文本，兼容格式标记和不同段落结构。
    fn visible(&self) -> Vec<String> {
        editor::model::parse(&self.source)
            .into_iter()
            .map(|leaf| leaf.text)
            .collect()
    }
}

/// 生成指针主键按下或释放事件。
fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }
}

/// 验证多段粘贴后再次输入发生在粘贴末尾，而不是跳回首段。
fn check_multiline_paste_caret() {
    let mut session = Session::new("AA\n\nBB\n\nCC\n");
    session.drag(("AA", 1), ("BB", 1));
    session.frame(vec![egui::Event::Paste("x\n\ny".into())]);
    println!(
        "after multiline paste source={:?} visible={:?}",
        session.source,
        session.visible()
    );
    assert_eq!(session.visible(), ["Ax", "yB", "CC"]);
    session.frame(vec![egui::Event::Text("!".into())]);
    println!(
        "after follow-up typing source={:?} visible={:?}",
        session.source,
        session.visible()
    );
    assert_eq!(
        session.visible(),
        ["Ax", "y!B", "CC"],
        "caret must follow inserted last paragraph"
    );
}

/// 验证快速选择后格式操作、复制和删除的实际输入行为。
fn check_basic_flow() {
    let mut session = Session::new("甲乙丙\n\n丁戊己\n\n庚辛壬\n");
    session.drag(("庚辛壬", 2), ("甲乙丙", 1));
    assert_eq!(
        session.frame(vec![egui::Event::Copy]),
        ["乙丙\n丁戊己\n庚辛"]
    );
    let formatted = session
        .editor
        .inline_command(&session.source, "bold", None)
        .unwrap();
    session.source = formatted;
    session.frame(Vec::new());
    assert_eq!(session.visible(), ["甲乙丙", "丁戊己", "庚辛壬"]);
    session.frame(vec![egui::Event::Cut]);
    assert_eq!(session.visible(), ["甲壬"]);
    session.frame(vec![egui::Event::Text("新".into())]);
    assert_eq!(session.visible(), ["甲新壬"]);
}

/// 段落转列表会拆分硬换行，选区必须继续覆盖转换前选中的全部文字。
fn check_block_conversion_selection() {
    let mut session = Session::new("AA  \nAB\n\nBB\n\nCC\n");
    session.drag(("AA\nAB", 0), ("BB", 2));
    assert_eq!(
        session
            .editor
            .selected_text(&session.source, false)
            .as_deref(),
        Some("AA\nAB\nBB")
    );
    let before = session.source.clone();
    session.source = session
        .editor
        .set_block_kind(&session.source, "list")
        .unwrap();
    session
        .editor
        .remap_block_selection(&before, &session.source);
    session.frame(Vec::new());
    println!(
        "after block conversion source={:?}, selection={:?}",
        session.source,
        session.editor.selected_text(&session.source, false)
    );
    assert_eq!(
        session
            .editor
            .selected_text(&session.source, false)
            .as_deref(),
        Some("AA\nAB\nBB")
    );
}

/// 包含段内硬换行的跨段落选区应能第二次点击取消加粗。
fn check_hardline_format_toggle() {
    let mut session = Session::new("AA  \nAB\n\nBB\n");
    session.drag(("AA\nAB", 0), ("BB", 2));
    session.source = session
        .editor
        .inline_command(&session.source, "bold", None)
        .unwrap();
    println!(
        "first format={:?}, active={}",
        session.source,
        session.editor.format_active(&session.source, "bold")
    );
    session.source = session
        .editor
        .inline_command(&session.source, "bold", None)
        .unwrap();
    println!("second format={:?}", session.source);
    assert!(
        editor::model::parse(&session.source)
            .iter()
            .all(|leaf| leaf.marks.iter().all(|m| !m.bold)),
        "second click must remove bold from all selected characters"
    );
}

/// 独立运行常用编辑流程，不操作用户文档和注册表。
fn main() {
    if std::env::args().nth(1).as_deref() == Some("block") {
        check_block_conversion_selection();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("hardline") {
        check_hardline_format_toggle();
        return;
    }
    check_basic_flow();
    println!("basic flow passed");
    check_multiline_paste_caret();
    println!("multiline paste flow passed");
}
