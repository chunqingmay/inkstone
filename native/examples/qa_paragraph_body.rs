#![allow(dead_code)]
#[path = "../src/document/mod.rs"]
mod document;
#[path = "../src/editor/mod.rs"]
mod editor;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/settings/mod.rs"]
mod settings;

mod app {
    include!("../src/app/mod.rs");

    /// 在独立验收程序内构造生产 Reader，不读取用户偏好或打开任何用户文件。
    pub(super) fn session(source: &str, title: &str) -> Reader {
        Reader {
            document: Document::parse(Some(PathBuf::from(title)), source.into()),
            ribbon_tab: ribbon::Tab::Home,
            clipboard_text: None,
            settings: Settings::default(),
            cache: CommonMarkCache::default(),
            focus: false,
            source: false,
            visual: true,
            editor: EditorState::default(),
            pending: None,
            closing: false,
            last_title: String::new(),
            find: false,
            focus_search: false,
            message: String::new(),
        }
    }

    /// 绘制真实功能区、侧栏和正文，在验收脚本中保留对生产交互的完整调用。
    pub(super) fn render(reader: &mut Reader, ui: &mut egui::Ui) {
        reader.toolbar(ui);
        reader.sidebar(ui);
        reader.body(ui);
    }

    /// 读取生产文档缓冲区，只用于检查可见文字和格式的实际结果。
    pub(super) fn source(reader: &Reader) -> &str {
        &reader.document.source
    }

    /// 读取当前逻辑选中文字，确认恢复段落样式没有丢失跨块选区。
    pub(super) fn selected(reader: &Reader) -> Option<String> {
        reader.editor.selected_text(&reader.document.source, false)
    }

    /// 切换生产模式，仅供验证正文按钮在只读及源码模式不触发修改。
    pub(super) fn mode(reader: &mut Reader, source: bool, visual: bool) {
        reader.source = source;
        reader.visual = visual;
    }
}

use eframe::egui::{self, text::CCursor};
use std::{collections::HashMap, sync::Arc};

struct Shown {
    position: egui::Pos2,
    clip: egui::Rect,
    galley: Arc<egui::Galley>,
}

struct Session {
    ctx: egui::Context,
    reader: app::Reader,
    shapes: HashMap<String, Vec<Shown>>,
    size: egui::Vec2,
    time: f64,
}

impl Session {
    /// 使用真实字体、主题及生产 UI 建立独立的验收会话。
    fn new(source: &str, title: &str, width: f32) -> Self {
        let ctx = egui::Context::default();
        platform::configure_fonts(&ctx);
        ctx.set_theme(egui::Theme::Light);
        let mut value = Self {
            ctx,
            reader: app::session(source, title),
            shapes: HashMap::new(),
            size: egui::vec2(width, 900.0),
            time: 0.0,
        };
        value.frame(vec![]);
        value.frame(vec![]);
        value.frame(vec![]);
        value
    }

    /// 发送真实 egui 事件并获取最终绘制坐标；不控制桌面，也不写入用户配置。
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.25;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui| app::render(&mut self.reader, ui),
        );
        self.shapes.clear();
        for shape in &output.shapes {
            if let egui::Shape::Text(text) = &shape.shape {
                self.shapes
                    .entry(text.galley.job.text.clone())
                    .or_default()
                    .push(Shown {
                        position: text.pos,
                        clip: shape.clip_rect,
                        galley: text.galley.clone(),
                    });
            }
        }
        output.drop_without_applying_deltas();
    }

    /// 返回生产正文中指定 Unicode 光标的坐标。
    fn body_point(&self, text: &str, offset: usize) -> egui::Pos2 {
        let shown = self.shapes[text]
            .iter()
            .find(|s| s.position.x > 250.0)
            .unwrap();
        shown.position
            + shown
                .galley
                .pos_from_cursor(CCursor::new(offset))
                .center()
                .to_vec2()
    }

    /// 读取一个真正位于裁剪区域内的按钮文字中心，防止向不可见控件发送事件。
    fn control(&self, text: &str) -> Option<egui::Pos2> {
        self.shapes.get(text)?.iter().find_map(|s| {
            let point = s.position + s.galley.rect.center().to_vec2();
            s.clip.contains(point).then_some(point)
        })
    }

    /// 从一段正文拖到另一段，操作生产多块选区控制器。
    fn drag(&mut self, from: (&str, usize), to: (&str, usize)) {
        let start = self.body_point(from.0, from.1);
        let end = self.body_point(to.0, to.1);
        self.frame(vec![egui::Event::PointerMoved(start), pointer(start, true)]);
        self.frame(vec![egui::Event::PointerMoved(end)]);
        self.frame(vec![pointer(end, false)]);
    }

    /// 检查当前正文文字是否实际绘制了原生选区背景，而不仅保存了逻辑范围。
    fn highlighted(&self, text: &str) -> bool {
        let color = self
            .ctx
            .style_of(self.ctx.theme())
            .visuals
            .selection
            .bg_fill;
        self.shapes.get(text).is_some_and(|shown| {
            shown.iter().filter(|s| s.position.x > 250.0).any(|s| {
                s.galley
                    .rows
                    .iter()
                    .flat_map(|r| &r.row.visuals.mesh.vertices)
                    .any(|v| v.color == color)
            })
        })
    }

    /// 对可见生产控件发送按下和释放，覆盖真正的按钮激活路径。
    fn click(&mut self, text: &str) {
        let point = self
            .control(text)
            .unwrap_or_else(|| panic!("visible control {text} must exist"));
        self.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        self.frame(vec![pointer(point, false)]);
        self.frame(vec![]);
    }

    /// 精确点击段落组内的正文小按钮，排除右侧样式库中同名的大卡片。
    fn body_button(&self) -> egui::Pos2 {
        let paragraph = self
            .control("段落")
            .expect("paragraph group caption must be shown");
        self.shapes["正文"]
            .iter()
            .find_map(|s| {
                let point = s.position + s.galley.rect.center().to_vec2();
                (s.clip.contains(point)
                    && (point.x - paragraph.x).abs() < 78.0
                    && point.y < paragraph.y)
                    .then_some(point)
            })
            .expect("body button must be inside paragraph group, independent of styles gallery")
    }

    /// 从真实按钮坐标发出一组指针按下和释放事件，模拟用户撤销段落样式。
    fn restore_body(&mut self) {
        let point = self.body_button();
        self.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        self.frame(vec![pointer(point, false)]);
        self.frame(vec![]);
    }
}

/// 生成主键指针事件。
fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }
}

/// 当前光标段落可以从标题、引用或代码恢复为正文，文字与强调格式保留且支持撤销重做。
fn single_paragraphs() {
    for (source, shown) in [
        ("## **标题文字**\n\n保留内容\n", "标题文字"),
        ("> **引用文字**\n\n保留内容\n", "引用文字"),
        (
            "```rust\nlet a = 1;\nlet b = 2;\n```\n\n保留内容\n",
            "let a = 1;\nlet b = 2;\n",
        ),
    ] {
        let mut s = Session::new(source, "正文按钮验收.md", 1380.0);
        let point = s.body_point(shown, 1);
        s.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        s.frame(vec![pointer(point, false)]);
        let before = app::source(&s.reader).to_owned();
        s.restore_body();
        let result = app::source(&s.reader).to_owned();
        let leaves = editor::model::parse(&result);
        assert!(
            matches!(leaves[0].kind, editor::model::Kind::Paragraph),
            "{result}"
        );
        assert_eq!(leaves[0].list_depth, 0, "{result}");
        assert_eq!(leaves[0].quote_depth, 0, "{result}");
        assert_eq!(
            leaves[0].text.trim_end_matches('\n'),
            shown.trim_end_matches('\n'),
            "{result}"
        );
        assert_eq!(leaves[1].text, "保留内容", "{result}");
        if !source.starts_with('`') {
            assert!(leaves[0].marks.iter().all(|m| m.bold));
        }
        s.click("撤销");
        assert_eq!(
            app::source(&s.reader),
            before,
            "undo must restore original paragraph structure"
        );
        s.click("重做");
        assert_eq!(
            app::source(&s.reader),
            result,
            "redo must reproduce body conversion"
        );
    }
    println!(
        "PASS paragraph-group body button restores heading/quote/code, preserves text and inline marks, undo/redo"
    );
}

/// 恢复中间一项时，前后列表仍保留类型与文字，目标真正脱离列表而不是懒续行。
fn adjacent_lists() {
    for source in [
        "- 甲\n- **乙**\n- 丙\n",
        "1. 甲\n2. **乙**\n3. 丙\n",
        "- [ ] 甲\n- [x] **乙**\n- [ ] 丙\n",
    ] {
        let mut s = Session::new(source, "正文按钮验收.md", 1380.0);
        let point = s.body_point("乙", 1);
        s.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        s.frame(vec![pointer(point, false)]);
        s.restore_body();
        let result = app::source(&s.reader);
        let leaves = editor::model::parse(result);
        assert_eq!(
            leaves.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
            ["甲", "乙", "丙"],
            "{result}"
        );
        assert!(
            leaves[0].list_depth > 0 && leaves[2].list_depth > 0,
            "{result}"
        );
        assert_eq!(leaves[1].list_depth, 0, "target must exit list: {result}");
        assert!(
            matches!(leaves[1].kind, editor::model::Kind::Paragraph),
            "{result}"
        );
        assert!(leaves[1].marks[0].bold, "inline bold must remain");
        s.click("撤销");
        assert_eq!(app::source(&s.reader), source);
    }
    println!(
        "PASS middle bullet/numbered/task item exits list while neighbours and inline bold remain intact"
    );
}

/// 跨段选区恢复正文后仍覆盖相同字符，未选段落和行内格式保持，点击字体功能继续有效。
fn multiple_paragraphs() {
    let source = "# 标题\n\n- **列表**\n- 尾项\n\n> 引文\n\n保留内容\n";
    let mut s = Session::new(source, "正文按钮验收.md", 1380.0);
    s.drag(("标题", 1), ("引文", 1));
    let selection = app::selected(&s.reader);
    assert_eq!(selection.as_deref(), Some("题\n列表\n尾项\n引"));
    s.restore_body();
    let result = app::source(&s.reader);
    let leaves = editor::model::parse(result);
    assert_eq!(
        leaves.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
        ["标题", "列表", "尾项", "引文", "保留内容"],
        "{result}"
    );
    assert!(
        leaves
            .iter()
            .all(|n| matches!(n.kind, editor::model::Kind::Paragraph)
                && n.list_depth == 0
                && n.quote_depth == 0),
        "{result}"
    );
    assert!(leaves[1].marks.iter().all(|m| m.bold));
    assert_eq!(
        app::selected(&s.reader),
        selection,
        "logical selection must survive body conversion"
    );
    assert!(
        s.highlighted("列表") && s.highlighted("尾项"),
        "selected paragraphs must remain visibly highlighted"
    );
    s.click("I");
    assert!(
        editor::model::parse(app::source(&s.reader))[1]
            .marks
            .iter()
            .all(|m| m.italic)
    );
    println!(
        "PASS multiple paragraph conversion preserves selection, visible highlight, inline marks and subsequent font action"
    );
}

/// 阅读与源码模式中的正文按钮不得误改文档，只有可视化编辑模式可操作。
fn disabled_modes() {
    for (source_mode, visual) in [(false, false), (true, true)] {
        let source = "# 标题文字\n\n保留内容\n";
        let mut s = Session::new(source, "正文按钮验收.md", 1380.0);
        let point = s.body_point("标题文字", 1);
        s.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        s.frame(vec![pointer(point, false)]);
        app::mode(&mut s.reader, source_mode, visual);
        s.frame(vec![]);
        s.frame(vec![]);
        s.restore_body();
        assert_eq!(
            app::source(&s.reader),
            source,
            "disabled mode must not convert paragraph"
        );
    }
    println!("PASS body button does not change reading or source documents");
}

/// 代码围栏末尾结构换行被移除后，跨块选区不得向后多选一个可见字符。
fn code_selection_endpoints() {
    for (source, shown, selected_before, selected_after, expected_text) in [
        (
            "```\nabc\n```\n\ndef\n",
            "abc\n",
            "bc\n\nde",
            "bc\nde",
            vec!["abc", "def"],
        ),
        (
            "```\nabc\n\nghi\n```\n\ndef\n",
            "abc\n\nghi\n",
            "bc\n\nghi\n\nde",
            "bc\nghi\nde",
            vec!["abc", "ghi", "def"],
        ),
    ] {
        for reverse in [false, true] {
            let mut s = Session::new(source, "正文按钮验收.md", 1380.0);
            if reverse {
                s.drag(("def", 2), (shown, 1));
            } else {
                s.drag((shown, 1), ("def", 2));
            }
            assert_eq!(app::selected(&s.reader).as_deref(), Some(selected_before));
            s.restore_body();
            assert_eq!(
                app::selected(&s.reader).as_deref(),
                Some(selected_after),
                "body conversion must not select f, reverse={reverse}, source={}",
                app::source(&s.reader)
            );
            s.click("I");
            let leaves = editor::model::parse(app::source(&s.reader));
            assert_eq!(
                leaves.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
                expected_text
            );
            assert!(!leaves[0].marks[0].italic);
            assert!(leaves[0].marks[1..].iter().all(|m| m.italic));
            let last = leaves.last().unwrap();
            assert!(last.marks[..2].iter().all(|m| m.italic));
            for middle in &leaves[1..leaves.len() - 1] {
                assert!(middle.marks.iter().all(|m| m.italic));
            }
            assert!(
                !last.marks[2].italic,
                "f must remain outside restored selection, reverse={reverse}"
            );
        }
    }
    println!(
        "PASS code trailing structural newline removal preserves exact cross-block endpoints in both directions"
    );
}

/// 运行仅针对本次正文按钮的独立生产交互验收，不涉及桌面或用户文件。
fn main() {
    let mode = std::env::args().nth(1);
    match mode.as_deref() {
        Some("single") => single_paragraphs(),
        Some("lists") => adjacent_lists(),
        Some("multi") => multiple_paragraphs(),
        Some("disabled") => disabled_modes(),
        Some("code-selection") => code_selection_endpoints(),
        _ => {
            single_paragraphs();
            adjacent_lists();
            multiple_paragraphs();
            disabled_modes();
            code_selection_endpoints();
        }
    }
}
