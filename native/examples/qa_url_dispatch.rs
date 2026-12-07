#![allow(dead_code)]
#[path = "../src/document/mod.rs"]
mod document;
#[path = "../src/editor/mod.rs"]
mod editor;
#[path = "../src/platform/mod.rs"]
mod platform;
#[path = "../src/settings/mod.rs"]
mod settings;

mod guard_policy {
    include!("../src/platform/browser.rs");

    /// 仅暴露同一生产源码中的纯决策函数，独立QA不查询或改变真实浏览器状态。
    pub(super) fn decide(default_is_edge: Option<bool>, elevated_pids: &[u32]) -> Option<String> {
        elevation_error(default_is_edge, elevated_pids)
    }
}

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
    pub(super) fn render(
        reader: &mut Reader,
        ui: &mut egui::Ui,
        opener: impl FnMut(&str) -> Result<(), String>,
    ) {
        reader.ui_with_url_opener(ui, opener);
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
    dispatched: Vec<String>,
    next_error: Option<String>,
}

#[derive(Default)]
struct ResultFrame {
    urls: Vec<String>,
    copies: Vec<String>,
    cursor: egui::CursorIcon,
    dispatched: Vec<String>,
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
            dispatched: Vec::new(),
            next_error: None,
        };
        value.frame(vec![]);
        value.frame(vec![]);
        value.frame(vec![]);
        value
    }

    /// 发送真实 egui 事件并获取最终绘制坐标；不控制桌面，也不写入用户配置。
    fn frame(&mut self, events: Vec<egui::Event>) -> ResultFrame {
        self.frame_with_commands(events, &[], None)
    }

    /// 用同一生产UI流程处理输入与输出，注入记录型系统派发器避免测试主动唤起浏览器。
    fn frame_with_commands(
        &mut self,
        mut events: Vec<egui::Event>,
        urls: &[&str],
        copy: Option<&str>,
    ) -> ResultFrame {
        self.time += 0.25;
        let count = self.dispatched.len();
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
        let reader = &mut self.reader;
        let dispatched = &mut self.dispatched;
        let next_error = &mut self.next_error;
        let mut injected = false;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui| {
                if !injected {
                    for url in urls {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(*url));
                    }
                    if let Some(copy) = copy {
                        ui.ctx().copy_text(copy.to_owned());
                    }
                    injected = true;
                }
                app::render(reader, ui, |url| {
                    dispatched.push(url.to_owned());
                    match next_error.take() {
                        Some(error) => Err(error),
                        None => Ok(()),
                    }
                });
            },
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
        result.dispatched = self.dispatched[count..].to_vec();
        assert!(
            result.urls.is_empty(),
            "production UI must consume legacy OpenUrl rather than handing it to webbrowser: {:?}",
            result.urls
        );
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
                .dispatched,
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

/// 阅读HTTP(S)以及邮件链接通过完整生产UI进入系统派发入口，不遗留旧OpenUrl。
fn reading_dispatch() {
    for url in [
        "https://example.com/dispatch?a=1&b=2",
        "http://example.com/dispatch",
        "mailto:qa@example.com?subject=hello",
    ] {
        let source = format!("前缀 [系统派发链接](<{url}>) 后缀\n");
        let mut s = Session::reading(&source);
        let point = s.link_point("系统派发链接", 2);
        assert_eq!(
            s.click_at(point, false),
            [url],
            "production UI must send each reading target once to the injected system opener"
        );
        for _ in 0..3 {
            assert!(
                s.frame(vec![]).dispatched.is_empty(),
                "idle frames must not reopen the browser"
            );
        }
        assert_eq!(
            s.click_at(point, false),
            [url],
            "later intentional click must remain usable"
        );
        assert_eq!(app::source(&s.reader), source);
    }
    println!(
        "PASS complete Reader UI dispatches reading HTTP/HTTPS/mailto once, consumes OpenUrl, idles do not repeat, later clicks work"
    );
}

/// 编辑与表格Ctrl单击通过同一真实UI进入新派发器，普通点击不派发且源文件不变。
fn editing_dispatch() {
    for source in [
        "前缀 [编辑**系统链接**](https://example.com/editor-dispatch) 后缀\n",
        "| 名称 | 备注 |\n|---|---|\n| [编辑**系统链接**](https://example.com/editor-dispatch) | 保留 |\n",
    ] {
        let mut s = Session::new(source, "URL派发验收.md", 1380.0);
        let point = s.link_point("编辑系统链接", 3);
        assert!(
            s.click_at(point, false).is_empty(),
            "ordinary editor click must not dispatch externally"
        );
        assert_eq!(
            s.click_at(point, true),
            ["https://example.com/editor-dispatch"]
        );
        assert!(s.frame(vec![]).dispatched.is_empty());
        assert_eq!(app::source(&s.reader), source);
    }
    println!(
        "PASS complete Reader UI dispatches editor/table Ctrl+click without changing source or ordinary editing"
    );
}

/// 系统启动失败必须成为可见状态栏错误，不再只消失在发布版无控制台日志中。
fn visible_dispatch_error() {
    let source = "[失败提示验收](https://example.com/failure)\n";
    let mut s = Session::reading(source);
    s.next_error = Some("QA_SYSTEM_DISPATCH_FAILURE Win32=4321".into());
    let point = s.link_point("失败提示验收", 2);
    assert_eq!(s.click_at(point, false), ["https://example.com/failure"]);
    s.frame(vec![]);
    let text = s.shapes.keys().cloned().collect::<Vec<_>>().join("\n");
    assert!(
        text.contains("QA_SYSTEM_DISPATCH_FAILURE")
            && text.contains("4321")
            && text.contains("无法打开链接"),
        "native opener error must be visible in production status UI: {text}"
    );
    assert_eq!(app::source(&s.reader), source);
    assert!(
        s.frame(vec![]).dispatched.is_empty(),
        "error repaint must not trigger a retry by itself"
    );
    assert_eq!(s.click_at(point, false), ["https://example.com/failure"]);
    s.frame(vec![]);
    assert!(
        !s.shapes
            .keys()
            .any(|text| text.contains("QA_SYSTEM_DISPATCH_FAILURE")),
        "later successful action should clear stale opener error"
    );
    println!(
        "PASS failed native dispatch appears in status bar, no auto-retry, later success clears stale failure"
    );
}

/// 同帧重复链接请求仅派发一次，不同目标保留顺序，剪贴板输出不能被清空。
fn dedupe_preserves_other_outputs() {
    let source = "派发队列测试正文\n";
    let mut s = Session::reading(source);
    let a = "https://example.com/duplicate";
    let b = "http://example.com/second";
    let result = s.frame_with_commands(vec![], &[a, a, b, a, b], Some("COPY_OUTPUT_MUST_SURVIVE"));
    assert_eq!(result.dispatched, [a, b]);
    assert_eq!(result.copies, ["COPY_OUTPUT_MUST_SURVIVE"]);
    for _ in 0..3 {
        assert!(s.frame(vec![]).dispatched.is_empty());
    }
    assert_eq!(s.frame_with_commands(vec![], &[a], None).dispatched, [a]);
    assert_eq!(app::source(&s.reader), source);
    println!(
        "PASS per-frame URL dedupe preserves order and CopyText; consumed events cannot repeat on later frames"
    );
}

/// 非法输入直接由真实native入口拒绝，所有用例均不能进入Shell或启动应用。
fn native_rejections() {
    for url in [
        "",
        "example.com",
        " https://example.com/",
        "javascript:alert(1)",
        "file:///C:/qa.txt",
        "https://",
        "http:///empty",
        "mailto:",
        "mailto:?subject=empty",
        "https://example.com/\0",
        "https://example.com/\n",
        "https://exa mple.com/",
        "http:example.com",
    ] {
        let error = platform::open_external_url(url)
            .expect_err("invalid input must be refused before shell dispatch");
        assert!(
            !error.trim().is_empty(),
            "invalid native input must return an actionable error"
        );
    }
    println!(
        "PASS real native opener rejects unsupported/empty/malformed/control-character targets with nonempty errors and no shell call"
    );
}

/// 只有已确认默认Edge和提升实例才阻止派发；普通Edge、非Edge或未知不能误拦。
fn elevation_guard_decisions_and_ui() {
    let blocked = guard_policy::decide(Some(true), &[42])
        .expect("confirmed elevated default Edge must provide a blocking explanation");
    assert!(
        blocked.contains("管理员权限") && blocked.contains("保存") && blocked.contains("普通权限"),
        "blocking message must explain existing browser conflict and user-controlled recovery: {blocked}"
    );
    for (handler, elevated) in [
        (Some(false), vec![42]),
        (Some(true), vec![]),
        (None, vec![42]),
        (None, vec![]),
    ] {
        assert!(
            guard_policy::decide(handler, &elevated).is_none(),
            "unconfirmed conflict must not block unrelated or ordinary browsers"
        );
    }
    let source = "[权限冲突说明](https://example.com/elevation-check)\n";
    let mut s = Session::reading(source);
    s.next_error = Some(blocked.clone());
    let point = s.link_point("权限冲突说明", 2);
    assert_eq!(
        s.click_at(point, false),
        ["https://example.com/elevation-check"]
    );
    s.frame(vec![]);
    let text = s.shapes.keys().cloned().collect::<Vec<_>>().join("\n");
    assert!(
        text.contains(&blocked),
        "production status UI must expose the exact guard recovery message"
    );
    for _ in 0..4 {
        assert!(
            s.frame(vec![]).dispatched.is_empty(),
            "guard must not automatically retry or reopen elevation prompts"
        );
    }
    assert_eq!(app::source(&s.reader), source);
    println!(
        "PASS production elevation guard blocks only confirmed elevated default Edge; non-Edge/ordinary/unknown states continue; exact recovery hint visible without idle retry"
    );
}

/// 只验收完整生产控制器与无副作用的native输入，不把stub成功冒充真实Edge出现。
fn main() {
    reading_dispatch();
    editing_dispatch();
    visible_dispatch_error();
    dedupe_preserves_other_outputs();
    native_rejections();
    elevation_guard_decisions_and_ui();
    println!("CONTROLLER_ACCEPTANCE_PASS; REAL_SHELL_AND_EDGE_REMAIN_SEPARATE_HOST_CHECKS");
}
