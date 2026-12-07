#![allow(dead_code)]
#[path = "../src/platform/mod.rs"]
mod platform;
use eframe::egui::{self, text::CCursor};
use egui_commonmark::{CommonMarkCache, CommonMarkScrollOptions, CommonMarkViewer};
use std::{collections::HashMap, sync::Arc};

struct Session {
    ctx: egui::Context,
    cache: CommonMarkCache,
    source: String,
    layout: HashMap<String, (egui::Pos2, Arc<egui::Galley>)>,
    time: f64,
}

impl Session {
    /// 建立与生产阅读页相同的 CommonMark 显示与滚动环境。
    fn new(source: &str) -> Self {
        let ctx = egui::Context::default();
        platform::configure_fonts(&ctx);
        let mut session = Self {
            ctx,
            cache: Default::default(),
            source: source.into(),
            layout: HashMap::new(),
            time: 0.0,
        };
        session.frame(Vec::new());
        session
    }

    /// 对真实阅读渲染器发送系统输入并收集复制结果与文字坐标。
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
                CommonMarkViewer::new().show_scrollable(
                    egui::Id::unique("reader-body"),
                    ui,
                    &mut self.cache,
                    &CommonMarkScrollOptions::default().horizontal_scrolling(true),
                    &self.source,
                );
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

    /// 根据实际阅读文字几何定位 Unicode 字符光标。
    fn point(&self, text: &str, offset: usize) -> egui::Pos2 {
        let (origin, galley) = self
            .layout
            .get(text)
            .unwrap_or_else(|| panic!("missing {text:?}, available={:?}", self.layout.keys()));
        *origin
            + galley
                .pos_from_cursor(CCursor::new(offset))
                .center()
                .to_vec2()
    }

    /// 按下、跨文字控件拖动、释放，并发送真实复制事件。
    fn drag_copy(&mut self, from: (&str, usize), to: (&str, usize)) -> Vec<String> {
        let a = self.point(from.0, from.1);
        let b = self.point(to.0, to.1);
        self.frame(vec![egui::Event::PointerMoved(a), pointer(a, true)]);
        self.frame(vec![egui::Event::PointerMoved(b)]);
        self.frame(vec![pointer(b, false)]);
        self.frame(vec![egui::Event::Copy])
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

/// 代码选择改用共享标签后，语法颜色、搜索匹配和整块复制按钮仍应正常。
fn check_code_tools() {
    let code = "let answer = 42;\nprintln!(\"ok\");";
    let mut session = Session::new(&format!("```rust\n{code}\n```\n"));
    let galley = &session.layout.get(code).unwrap().1;
    let colors: std::collections::HashSet<_> =
        galley.job.sections.iter().map(|s| s.format.color).collect();
    assert!(
        colors.len() > 1,
        "syntax colors must survive the selection renderer change"
    );
    let id = egui::Id::unique("reader-body");
    *session.cache.search_query_mut(&id) = "answer".into();
    session.cache.update_search_matches(&id, &session.source);
    assert_eq!(session.cache.search_ranges(&id).len(), 1);
    session.frame(Vec::new());
    let icon = session.point("🗐", 0) + egui::vec2(3.0, 0.0);
    session.frame(vec![egui::Event::PointerMoved(icon), pointer(icon, true)]);
    let copied = session.frame(vec![pointer(icon, false)]);
    assert_eq!(copied, [code]);
    println!("code syntax colors, search and full-block copy button passed");
}

/// 独立验证阅读模式的普通段落、代码块和表格跨块选中，失败时保留所有诊断输出。
fn main() {
    let cases = [
        ("paragraphs", "AA\n\nBB\n", ("AA", 1), ("BB", 1), "A\n\nB"),
        (
            "inline-format",
            "AA **bold** ZZ\n\nBB\n",
            ("AA ", 1),
            ("BB", 1),
            "A bold ZZ\n\nB",
        ),
        (
            "code",
            "AA\n\n```rust\ncode\nline\n```\n\nBB\n",
            ("AA", 1),
            ("BB", 1),
            "A\n\ncode\nline\n\nB",
        ),
        (
            "table",
            "AA\n\n| H | I |\n|---|---|\n| C | D |\n\nBB\n",
            ("AA", 1),
            ("BB", 1),
            "A\n\nH  I\nC  D\n\nB",
        ),
    ];
    for (name, source, from, to, expected) in cases {
        for reverse in [false, true] {
            let mut session = Session::new(source);
            let copied = if reverse {
                session.drag_copy(to, from)
            } else {
                session.drag_copy(from, to)
            };
            println!("{name}, reverse={reverse}: {copied:?}");
            assert_eq!(copied, [expected]);
        }
    }
    check_code_tools();
}
