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

/// 从生产功能区按钮检查跨段落选区高亮保留与加粗切换。
fn check_selection_ribbon() {
    let mut s = Session::new("甲乙丙\n\n丁戊己\n\n庚辛壬\n", "UI验收.md", 1380.0);
    s.drag(("甲乙丙", 1), ("庚辛壬", 2));
    assert!(
        s.highlighted("丁戊己"),
        "middle paragraph selection must be visibly highlighted"
    );
    s.click("B");
    let leaves = editor::model::parse(app::source(&s.reader));
    assert_eq!(
        leaves.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(),
        ["甲乙丙", "丁戊己", "庚辛壬"]
    );
    assert!(!leaves[0].marks[0].bold);
    assert!(leaves[0].marks[1..].iter().all(|m| m.bold));
    assert!(leaves[1].marks.iter().all(|m| m.bold));
    assert!(leaves[2].marks[..2].iter().all(|m| m.bold));
    assert!(s.highlighted("甲乙丙") && s.highlighted("丁戊己") && s.highlighted("庚辛壬"));
    s.click("B");
    assert!(
        editor::model::parse(app::source(&s.reader))
            .iter()
            .all(|n| n.marks.iter().all(|m| !m.bold))
    );
    println!(
        "PASS production ribbon B toggles cross-paragraph selection and retains visible highlight"
    );
}

/// 最小窗口及长标题状态下，三种模式入口必须能在当前窗口内访问。
fn check_mode_controls() {
    for width in [820.0, 1380.0] {
        for title in [
            "示例.md".to_owned(),
            format!(
                "{}.md",
                "这是一份很长的 Markdown 文件名含中英文 Mixed ".repeat(8)
            ),
        ] {
            let mut s = Session::new("# 标题\n\n正文\n", &title, width);
            s.frame(vec![]);
            let modes: Vec<_> = ["阅读", "编辑", "源码"]
                .iter()
                .map(|name| (*name, s.control(name).is_some()))
                .collect();
            println!(
                "width={width}, title_chars={}, mode_controls={modes:?}",
                title.chars().count()
            );
            assert!(
                modes.iter().all(|(_, visible)| *visible),
                "all mode controls must remain visible with long title"
            );
        }
    }
}

/// 悬停生产字体入口必须自动展开次级界面，移到正文后自动关闭。
fn check_font_hover() {
    let mut s = Session::new("# 标题\n\n可编辑正文\n", "悬停验收.md", 1380.0);
    let label = s
        .shapes
        .keys()
        .find(|text| text.contains("微软雅黑"))
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "font dropdown must exist: {:?}",
                s.shapes.keys().collect::<Vec<_>>()
            )
        });
    let target = s.control(&label).expect("font dropdown must be visible");
    s.frame(vec![egui::Event::PointerMoved(target)]);
    s.frame(vec![egui::Event::PointerMoved(target)]);
    assert!(
        s.control("宋体").is_some(),
        "font submenu must open with hover alone"
    );
    s.frame(vec![egui::Event::PointerMoved(egui::pos2(1000.0, 800.0))]);
    s.frame(vec![egui::Event::PointerMoved(egui::pos2(1000.0, 800.0))]);
    assert!(
        s.control("宋体").is_none(),
        "font submenu must close after leaving"
    );
    println!("PASS production font submenu opens on hover and closes on leave");
}

/// 窄窗口功能区可横向滚动，位于右侧的段落样式能进入可见范围。
fn check_narrow_ribbon_scroll() {
    let mut s = Session::new("正文\n", "窄窗口.md", 820.0);
    let before = s.control("标题 1");
    let pointer = egui::pos2(700.0, 120.0);
    s.frame(vec![
        egui::Event::PointerMoved(pointer),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(-700.0, 0.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        },
    ]);
    for _ in 0..4 {
        s.frame(vec![]);
    }
    let after = s.control("标题 1");
    assert!(
        after.is_some(),
        "ribbon horizontal scrolling must expose heading styles"
    );
    println!("PASS narrow ribbon horizontal scrolling, before={before:?}, after={after:?}");
}

/// 对实际生产 UI 运行独立验收，失败时保留精确断言和输入用例供主 Agent 复测。
fn main() {
    let mode_only = std::env::args().nth(1).as_deref() == Some("mode");
    if mode_only {
        check_mode_controls();
        return;
    }
    check_selection_ribbon();
    check_font_hover();
    check_narrow_ribbon_scroll();
    check_mode_controls();
}
