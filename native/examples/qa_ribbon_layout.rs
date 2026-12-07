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
    pub(super) fn render(reader: &mut Reader, ui: &mut egui::Ui) -> f32 {
        reader.toolbar(ui);
        let toolbar_bottom = ui.available_rect_before_wrap().top();
        reader.sidebar(ui);
        reader.body(ui);
        toolbar_bottom
    }

    /// 读取生产文档缓冲区，只用于检查可见文字和格式的实际结果。
    pub(super) fn source(reader: &Reader) -> &str {
        &reader.document.source
    }

    /// 设置显示字体供最长菜单文本布局验收，不改变任何用户配置。
    pub(super) fn font(reader: &mut Reader, font: &str) {
        reader.settings.font_name = font.into();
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
    rectangles: Vec<egui::Rect>,
    toolbar_bottom: f32,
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
            rectangles: Vec::new(),
            toolbar_bottom: 0.0,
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
            |ui| self.toolbar_bottom = app::render(&mut self.reader, ui),
        );
        self.shapes.clear();
        self.rectangles.clear();
        for shape in &output.shapes {
            if let egui::Shape::Rect(rectangle) = &shape.shape {
                self.rectangles.push(rectangle.rect);
            }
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

    /// 从实际绘制文字与按钮背景取得几何，避免凭实现内的尺寸常量判定对齐。
    fn button(&self, label: &str, pick_leftmost: bool) -> egui::Rect {
        let mut candidates: Vec<_> = self
            .shapes
            .iter()
            .filter(|(text, _)| text.trim() == label)
            .flat_map(|(_, shown)| shown.iter())
            .filter_map(|shown| {
                let text = shown.galley.rect.translate(shown.position.to_vec2());
                if text.center().y >= self.toolbar_bottom
                    || !shown.clip.contains_rect(text.shrink(0.5))
                {
                    return None;
                }
                self.rectangles
                    .iter()
                    .filter(|rect| rect.contains_rect(text.shrink(0.5)))
                    .min_by(|a, b| a.area().total_cmp(&b.area()))
                    .copied()
            })
            .collect();
        candidates.sort_by(|a, b| {
            if pick_leftmost {
                a.left().total_cmp(&b.left())
            } else {
                a.area().total_cmp(&b.area())
            }
        });
        *candidates
            .first()
            .unwrap_or_else(|| panic!("visible untruncated button {label} must exist"))
    }

    /// 取得组标题的实际基线位置，每种名称只匹配功能区底部的小字号标题。
    fn caption(&self, name: &str) -> egui::Pos2 {
        self.shapes[name]
            .iter()
            .filter(|shown| shown.position.y < self.toolbar_bottom)
            .max_by(|a, b| a.position.y.total_cmp(&b.position.y))
            .unwrap()
            .position
    }

    /// 在字体组首行定位字号和字体控件，从绘制的按钮矩形而非字符串宽度取得可点击范围。
    fn font_row(&self) -> Vec<egui::Rect> {
        let baseline = self.button("• ≡", true).top();
        let center = self.caption("字体").x;
        let left = (self.caption("剪贴板").x + center) / 2.0;
        let right = (self.caption("段落").x + center) / 2.0;
        let mut buttons: Vec<_> = self
            .rectangles
            .iter()
            .copied()
            .filter(|rect| {
                (rect.top() - baseline).abs() < 1.1
                    && rect.center().x > left
                    && rect.center().x < right
                    && rect.height() < 45.0
                    && rect.width() > 45.0
            })
            .collect();
        buttons.sort_by(|a, b| a.left().total_cmp(&b.left()));
        buttons.dedup_by(|a, b| a.left() == b.left() && a.top() == b.top());
        buttons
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

/// 输出当前生产功能区的实际几何，作为紧凑调整前后的独立对比证据。
fn measurements(s: &Session) {
    let rows: Vec<_> = [
        "• ≡",
        "1. ≡",
        "任务",
        "正文",
        "引用",
        "代码块",
        "B",
        "I",
        "ab",
        "<>",
    ]
    .into_iter()
    .map(|label| (label, s.button(label, true)))
    .collect();
    let captions: Vec<_> = ["剪贴板", "字体", "段落", "样式", "编辑"]
        .into_iter()
        .map(|name| (name, s.caption(name)))
        .collect();
    println!(
        "MEASURE toolbar_bottom={}, buttons={rows:?}, captions={captions:?}",
        s.toolbar_bottom
    );
}

/// 组内尺寸、行基线、列位置、样式卡片和分组标题应一致，文字实际位于按钮和裁剪区中。
fn check_geometry(s: &Session) {
    let labels = ["• ≡", "1. ≡", "任务", "正文", "引用", "代码块"];
    let buttons: Vec<_> = labels
        .into_iter()
        .map(|name| s.button(name, true))
        .collect();
    let reference = buttons[0];
    for button in &buttons {
        assert!(
            (button.width() - reference.width()).abs() < 1.1
                && (button.height() - reference.height()).abs() < 1.1,
            "paragraph controls must have equal dimensions: {buttons:?}"
        );
    }
    for row in buttons.chunks(3) {
        assert!(
            row.iter().all(|r| (r.top() - row[0].top()).abs() < 1.1),
            "row baselines differ: {row:?}"
        );
        let gap = row[1].left() - row[0].right();
        assert!(
            gap > 0.0 && (row[2].left() - row[1].right() - gap).abs() < 1.1,
            "paragraph column gaps must be consistent: {row:?}"
        );
    }
    for i in 0..3 {
        assert!(
            (buttons[i].left() - buttons[i + 3].left()).abs() < 1.1,
            "paragraph columns must line up"
        );
    }
    for label in ["B", "I", "ab", "<>", "复制"] {
        let rect = s.button(label, true);
        assert!(
            (rect.top() - buttons[3].top()).abs() < 1.1
                && (rect.height() - reference.height()).abs() < 1.1,
            "second-row font/clipboard buttons must align: {label} {rect:?}"
        );
    }
    let cut = s.button("剪切", true);
    assert!(
        (cut.top() - reference.top()).abs() < 1.1
            && (cut.height() - reference.height()).abs() < 1.1
    );
    let font_row = s.font_row();
    assert_eq!(
        font_row.len(),
        2,
        "font and size controls must remain two visible first-row controls: {font_row:?}"
    );
    assert!(
        font_row
            .iter()
            .all(|r| (r.height() - reference.height()).abs() < 1.1)
    );
    let format_right = s.button("<>", true).right();
    assert!(
        reference.left() - format_right < reference.height(),
        "font group must not leave an extra button-width of horizontal emptiness"
    );
    let captions: Vec<_> = ["剪贴板", "字体", "段落", "样式", "编辑"]
        .into_iter()
        .map(|name| s.caption(name).y)
        .collect();
    assert!(
        captions.iter().all(|y| (y - captions[0]).abs() < 1.1),
        "caption baselines must align: {captions:?}"
    );
    let blank = s.caption("段落").y - buttons[3].bottom();
    assert!(
        blank >= 0.0 && blank < reference.height() / 2.0,
        "caption cannot be separated by a large empty row: {blank}"
    );
    for label in ["标题 1", "标题 2", "标题 3", "代码"] {
        let card = s.button(label, false);
        assert!(
            (card.top() - reference.top()).abs() < 1.1
                && (card.bottom() - buttons[3].bottom()).abs() < 1.1,
            "style gallery should align with two control rows: {label} {card:?}"
        );
    }
    println!(
        "PASS consistent paragraph columns, font/size/clipboard row baselines, compact gaps, aligned captions and style cards"
    );
}

/// 最长字体名称不改变组宽或挤走邻组，字体入口仍能仅通过悬停打开并关闭菜单。
fn check_long_font() {
    let mut s = Session::new("验收文字\n", "布局验收.md", 1380.0);
    let before = s.button("正文", true);
    let height = s.toolbar_bottom;
    app::font(&mut s.reader, "Times New Roman");
    for _ in 0..3 {
        s.frame(vec![]);
    }
    assert_eq!(
        before,
        s.button("正文", true),
        "long font name cannot move paragraph group"
    );
    assert!(
        (height - s.toolbar_bottom).abs() < 1.1,
        "long font name cannot enlarge ribbon"
    );
    check_geometry(&s);
    let font = s.font_row()[0];
    s.frame(vec![egui::Event::PointerMoved(font.center())]);
    s.frame(vec![egui::Event::PointerMoved(font.center())]);
    assert!(
        s.control("宋体").is_some(),
        "font menu must open on hover, including truncated long-name trigger"
    );
    s.frame(vec![egui::Event::PointerMoved(egui::pos2(1000.0, 800.0))]);
    s.frame(vec![egui::Event::PointerMoved(egui::pos2(1000.0, 800.0))]);
    assert!(
        s.control("宋体").is_none(),
        "font menu must close after leaving"
    );
    println!("PASS long Times New Roman trigger keeps compact layout and font menu hover behavior");
}

/// 820宽窗口保留模式入口，横向滚动后右侧样式仍能到达，长字体不阻塞段落按钮。
fn check_narrow() {
    let mut s = Session::new(
        "验收文字\n",
        &format!("{}.md", "很长的文件名 Mixed ".repeat(12)),
        820.0,
    );
    app::font(&mut s.reader, "Times New Roman");
    for _ in 0..3 {
        s.frame(vec![]);
    }
    for mode in ["阅读", "编辑", "源码"] {
        assert!(
            s.control(mode).is_some(),
            "narrow window must keep {mode} visible"
        );
    }
    assert!(
        s.control("正文").is_some(),
        "paragraph body button should be reachable in initial compact ribbon"
    );
    let pointer = egui::pos2(700.0, s.button("正文", true).center().y);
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
    assert!(
        s.control("标题 3").is_some() && s.control("代码").is_some(),
        "rightmost style cards must be reachable by horizontal scroll"
    );
    println!(
        "PASS narrow 820-point window preserves modes and horizontal access to right-side styles"
    );
}

/// 共用分组容器变紧凑后，文件和插入页的大按钮也不能把本组标题挤到另一条基线。
fn check_other_tabs() {
    let mut s = Session::new("验收文字\n", "布局验收.md", 1380.0);
    for (tab, groups) in [
        ("文件", vec!["文件", "位置"]),
        ("插入", vec!["表格", "插图与链接", "段落与标记"]),
    ] {
        s.click(tab);
        let captions: Vec<_> = groups
            .iter()
            .map(|name| (*name, s.caption(name).y))
            .collect();
        assert!(
            captions
                .iter()
                .all(|(_, y)| (y - captions[0].1).abs() < 1.1),
            "shared group layout must retain caption alignment on {tab}: {captions:?}"
        );
        println!("PASS {tab} tab shared-group caption baselines: {captions:?}");
    }
}

/// 运行生产功能区快照，仅为独立验收采集排版几何。
fn main() {
    let session = Session::new("# 验收标题\n\n可编辑文字\n", "布局验收.md", 1380.0);
    measurements(&session);
    check_geometry(&session);
    check_long_font();
    check_narrow();
    check_other_tabs();
}
