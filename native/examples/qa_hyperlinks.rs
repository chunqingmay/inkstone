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

    /// 设置实际阅读或可视化编辑模式，验收不会触及用户配置。
    pub(super) fn mode(reader: &mut Reader, visual: bool) {
        reader.visual = visual;
        reader.source = false;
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

#[derive(Default)]
struct ResultFrame {
    urls: Vec<String>,
    copies: Vec<String>,
    cursor: egui::CursorIcon,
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
    fn frame(&mut self, mut events: Vec<egui::Event>) -> ResultFrame {
        self.time += 0.25;
        let modifiers = events
            .iter()
            .find_map(|e| match e {
                egui::Event::PointerButton { modifiers, .. }
                | egui::Event::Key { modifiers, .. } => Some(*modifiers),
                egui::Event::ModifiersChanged(modifiers) => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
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
        let mut result = ResultFrame {
            cursor: output.platform_output.cursor_icon,
            ..Default::default()
        };
        for command in &output.platform_output.commands {
            match command {
                egui::OutputCommand::OpenUrl(url) => result.urls.push(url.url.clone()),
                egui::OutputCommand::CopyText(text) => result.copies.push(text.clone()),
                _ => {}
            }
        }
        output.drop_without_applying_deltas();
        result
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

    /// 从完整文字或富文本片段中取得字符内部坐标，兼容阅读分段排版和编辑单个文字块。
    fn link_point(&self, text: &str, offset: usize) -> egui::Pos2 {
        let (job, shown) = self
            .shapes
            .iter()
            .filter(|(job, _)| job.contains(text))
            .flat_map(|(job, shown)| shown.iter().map(move |shown| (job, shown)))
            .find(|(_, shown)| shown.position.x > 250.0 && shown.position.y > 200.0)
            .unwrap_or_else(|| panic!("body text {text} should be painted"));
        let start = job[..job.find(text).unwrap()].chars().count() + offset;
        let left = shown.galley.pos_from_cursor(CCursor::new(start)).center();
        let right = shown
            .galley
            .pos_from_cursor(CCursor::new(start + 1))
            .center();
        let position = if (left.y - right.y).abs() < 1.0 {
            egui::pos2((left.x + right.x) / 2.0, left.y)
        } else {
            left + egui::vec2(3.0, 0.0)
        };
        shown.position + position.to_vec2()
    }

    /// 使用真实按下和释放收集整次点击的浏览器打开命令。
    fn click_at(&mut self, point: egui::Pos2, ctrl: bool) -> Vec<String> {
        let modifiers = if ctrl {
            egui::Modifiers::CTRL
        } else {
            egui::Modifiers::NONE
        };
        let mut urls = Vec::new();
        for pressed in [true, false] {
            urls.extend(
                self.frame(vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers,
                    },
                ])
                .urls,
            );
        }
        urls
    }

    /// 切到阅读模式并稳定缓存布局，避免把首次布局偏差当作链接命中问题。
    fn reading(source: &str) -> Self {
        let mut s = Self::new(source, "超链接验收.md", 1380.0);
        app::mode(&mut s.reader, false);
        for _ in 0..4 {
            s.frame(vec![]);
        }
        s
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

/// 阅读模式的HTTP和HTTPS链接单击应各产生一次正确的浏览器打开命令。
fn reading_clicks() {
    for url in [
        "https://example.com/reading?a=1&b=2",
        "http://example.com/plain",
    ] {
        let source = format!("前缀 [普通链接](<{url}>) 后缀\n");
        let mut s = Session::reading(&source);
        let point = s.link_point("普通链接", 1);
        assert_eq!(
            s.click_at(point, false),
            [url],
            "reading click should produce OpenUrl"
        );
        assert_eq!(app::source(&s.reader), source);
    }
    println!("PASS reading HTTP(S) single click emits correct OpenUrl without changing source");
}

/// 可视化编辑默认可选字，只有Ctrl加单击才打开链接，表格单元格使用相同约定。
fn editing_clicks() {
    for source in [
        "前缀 [格内**链接**](https://example.com/edit) 后缀\n",
        "| 表头 | 备注 |\n|---|---|\n| [格内**链接**](https://example.com/edit) | 保留 |\n",
    ] {
        let mut s = Session::new(source, "超链接验收.md", 1380.0);
        let point = s.link_point("格内链接", 2);
        assert!(
            s.click_at(point, false).is_empty(),
            "normal editor click must only place caret"
        );
        assert_eq!(app::source(&s.reader), source);
        assert_eq!(
            s.click_at(point, true),
            ["https://example.com/edit"],
            "Ctrl+click must open correct target, source={source}"
        );
        assert_eq!(app::source(&s.reader), source);
    }
    println!(
        "PASS editor and table Ctrl+click opens target; ordinary click retains editing behavior"
    );
}

/// 链接跨粗体斜体且换行时，不同行的字符内部点击仍对应同一正确链接。
fn formatted_wrapped_links() {
    let tail = "跨行导航链接".repeat(22);
    let source =
        format!("前缀 [跨格式**加粗**与*斜体*的长链接{tail}](https://example.com/wrapped) 后缀\n");
    let display = format!("跨格式加粗与斜体的长链接{tail}");
    for visual in [false, true] {
        let mut s = if visual {
            Session::new(&source, "超链接验收.md", 1380.0)
        } else {
            Session::reading(&source)
        };
        let rows = s
            .shapes
            .iter()
            .filter(|(text, _)| text.contains(&display))
            .flat_map(|(_, shown)| shown.iter())
            .map(|shown| shown.galley.rows.len())
            .max()
            .unwrap();
        assert!(rows > 1, "fixture must actually wrap");
        for offset in [1, 4, 9, display.chars().count() - 2] {
            let point = s.link_point(&display, offset);
            assert_eq!(
                s.click_at(point, visual),
                ["https://example.com/wrapped"],
                "wrapped link hit must be correct visual={visual}, offset={offset}"
            );
        }
        assert_eq!(app::source(&s.reader), source);
    }
    println!("PASS link hit positions remain correct across inline formats and wrapped rows");
}

/// 普通拖选、非链接文字及文字右侧空白不能触发浏览器打开。
fn negative_hits_and_drag() {
    let source = "前缀 [可选链接](https://example.com/select) 后缀\n";
    for visual in [false, true] {
        let mut s = if visual {
            Session::new(source, "超链接验收.md", 1380.0)
        } else {
            Session::reading(source)
        };
        let start = s.link_point("可选链接", 0);
        let end = s.link_point("后缀", 1);
        let mut urls = s
            .frame(vec![egui::Event::PointerMoved(start), pointer(start, true)])
            .urls;
        urls.extend(s.frame(vec![egui::Event::PointerMoved(end)]).urls);
        urls.extend(s.frame(vec![pointer(end, false)]).urls);
        assert!(
            urls.is_empty(),
            "dragging selection must not open link visual={visual}"
        );
        let outside = s.link_point("后缀", 1);
        assert!(
            s.click_at(outside, true).is_empty(),
            "non-link text must not open link"
        );
        assert_eq!(app::source(&s.reader), source);
    }
    let mut s = Session::new(
        "[只有链接](https://example.com/blank)\n",
        "超链接验收.md",
        1380.0,
    );
    let shown = s.shapes["只有链接"]
        .iter()
        .find(|s| s.position.x > 250.0)
        .unwrap();
    let blank = shown.position
        + egui::vec2(
            shown.galley.rect.right() + 40.0,
            shown.galley.rect.center().y,
        );
    assert!(
        s.click_at(blank, true).is_empty(),
        "right-side editor padding is not part of link"
    );
    println!("PASS ordinary drag, non-link text and editor right-side padding do not open URLs");
}

/// 悬停链接应显示目标或打开说明；编辑提示应解释Ctrl加单击，避免普通选字误打开。
fn hover_hints() {
    let source = "[提示链接](https://example.com/hover)\n";
    for visual in [false, true] {
        let mut s = if visual {
            Session::new(source, "超链接验收.md", 1380.0)
        } else {
            Session::reading(source)
        };
        let point = s.link_point("提示链接", 1);
        s.frame(vec![egui::Event::PointerMoved(point)]);
        for _ in 0..8 {
            s.frame(vec![]);
        }
        let texts = s.shapes.keys().cloned().collect::<Vec<_>>().join("\n");
        assert!(
            texts.contains("https://example.com/hover"),
            "hover must reveal destination visual={visual}, {texts}"
        );
        if visual {
            assert!(
                texts.contains("Ctrl"),
                "editing hint must explain modifier activation: {texts}"
            );
        }
    }
    println!("PASS link hover reveals destination and editor Ctrl+click hint");
}

/// 阅读跨链接选择继续能复制可见文字，内部标题链接仍走滚动逻辑而不是外部打开。
fn reading_selection_and_anchor() {
    let mut s = Session::reading("前文\n\n[可选链接](https://example.com/select)\n\n后文\n");
    let start = s.body_point("前文", 1);
    let end = s.body_point("后文", 1);
    let mut urls = s
        .frame(vec![egui::Event::PointerMoved(start), pointer(start, true)])
        .urls;
    urls.extend(s.frame(vec![egui::Event::PointerMoved(end)]).urls);
    urls.extend(s.frame(vec![pointer(end, false)]).urls);
    assert!(urls.is_empty());
    assert_eq!(
        s.frame(vec![egui::Event::Copy]).copies,
        ["文\n\n可选链接\n\n后"]
    );
    let paragraphs = "填充文字用于使目标初始位于屏幕外。\n\n".repeat(45);
    let source =
        format!("# 起点\n\n[跳转到目标](#inkstone-heading-1)\n\n{paragraphs}## 目标章节\n\n尾部\n");
    let mut s = Session::reading(&source);
    let point = s.link_point("跳转到目标", 1);
    assert!(
        s.click_at(point, false).is_empty(),
        "internal anchor must not be sent to browser"
    );
    for _ in 0..25 {
        s.frame(vec![]);
    }
    assert!(
        s.shapes.get("目标章节").is_some_and(|shown| shown
            .iter()
            .any(|shown| shown.position.x > 250.0 && shown.clip.contains(shown.position))),
        "internal anchor must still scroll heading into view"
    );
    assert_eq!(app::source(&s.reader), source);
    println!(
        "PASS reading link selection copies visible text and internal heading anchor still scrolls"
    );
}

/// 对生产Reader实际交互进行独立链接验收；所有URL只检查输出命令，不访问网络。
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("reading") => reading_clicks(),
        Some("editing") => editing_clicks(),
        _ => {
            reading_clicks();
            editing_clicks();
            formatted_wrapped_links();
            negative_hits_and_drag();
            hover_hints();
            reading_selection_and_anchor();
        }
    }
}
