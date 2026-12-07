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
    use crate::editor;
    use std::sync::Arc;

    struct BusinessSession {
        ctx: egui::Context,
        reader: Reader,
        text: Vec<(String, egui::Pos2, Arc<egui::Galley>)>,
        time: f64,
    }

    impl BusinessSession {
        /// 使用隔离配置和指定测试文档创建生产 Reader，不读取或保存用户偏好。
        fn new(document: Document) -> Self {
            let ctx = egui::Context::default();
            platform::configure_fonts(&ctx);
            ctx.set_theme(egui::Theme::Light);
            let reader = Reader {
                document,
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
            };
            let mut session = Self {
                ctx,
                reader,
                text: Vec::new(),
                time: 0.0,
            };
            session.frame(Vec::new());
            session
        }

        /// 按生产顺序处理快捷键、功能区、侧栏、正文、粘贴和保存确认，收集真实复制输出。
        fn frame(&mut self, mut events: Vec<egui::Event>) -> Vec<String> {
            self.time += 0.13;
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
                        egui::vec2(1380.0, 900.0),
                    )),
                    time: Some(self.time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let ctx = ui.ctx().clone();
                    self.reader.handle_input(&ctx);
                    self.reader.toolbar(ui);
                    self.reader.sidebar(ui);
                    self.reader.body(ui);
                    if let Some(text) = self.reader.clipboard_text.take() {
                        ctx.copy_text(text);
                    }
                    self.reader.editor.deliver_paste(
                        &ctx,
                        &self.reader.document.source,
                        self.reader.source,
                    );
                    self.reader.save_prompt(&ctx);
                },
            );
            self.text = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(text) => {
                        Some((text.galley.job.text.clone(), text.pos, text.galley.clone()))
                    }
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

        /// 根据排版后的正文文本定位指定 Unicode 字符，不依赖选区私有实现。
        fn point(&self, text: &str, offset: usize) -> egui::Pos2 {
            let (_, pos, galley) = self
                .text
                .iter()
                .find(|(t, p, _)| t == text && p.x > 260.0 && p.y > 180.0)
                .unwrap_or_else(|| {
                    panic!(
                        "missing body {text:?}; text={:?}",
                        self.text.iter().map(|t| &t.0).collect::<Vec<_>>()
                    )
                });
            *pos + galley
                .pos_from_cursor(egui::text::CCursor::new(offset))
                .center()
                .to_vec2()
        }

        /// 在功能区或模态框点击指定文字按钮，使用实际按下和释放事件。
        fn click(&mut self, label: &str) -> Vec<String> {
            self.frame(Vec::new());
            let (_, pos, galley) = self
                .text
                .iter()
                .find(|(t, _, _)| t == label)
                .unwrap_or_else(|| panic!("missing button {label:?}"));
            let point = *pos + galley.rect.center().to_vec2();
            self.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
            self.frame(vec![pointer(point, false)])
        }

        /// 正向或反向拖出跨段落选区。
        fn drag(&mut self, from: (&str, usize), to: (&str, usize)) {
            let a = self.point(from.0, from.1);
            let b = self.point(to.0, to.1);
            self.frame(vec![egui::Event::PointerMoved(a), pointer(a, true)]);
            self.frame(vec![egui::Event::PointerMoved(b)]);
            self.frame(vec![pointer(b, false)]);
        }

        /// 返回真实文档缓冲区的可见文字，排除 Markdown 分隔符。
        fn visible(&self) -> Vec<String> {
            editor::model::parse(&self.reader.document.source)
                .into_iter()
                .map(|n| n.text)
                .collect()
        }
    }

    /// 生成普通主键事件。
    fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// 生成 Windows 命令快捷键，包含平台通用 command 标志。
    fn command(key: egui::Key, shift: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                shift,
                ..Default::default()
            },
        }
    }

    /// 对当前跨段选区统一开关四种行内格式，检查正文、复制范围和撤销重做。
    fn format_and_history() {
        let original = "# 验收\n\n甲乙丙\n\n丁戊己\n\n保留\n";
        let mut session = BusinessSession::new(Document::parse(None, original.into()));
        session.drag(("甲乙丙", 1), ("丁戊己", 2));
        assert_eq!(session.frame(vec![egui::Event::Copy]), ["乙丙\n丁戊"]);
        assert_eq!(session.click("复制"), ["乙丙\n丁戊"]);
        for format in ["bold", "italic", "strike", "code"] {
            let before = session.visible();
            let value = session
                .reader
                .editor
                .inline_command(&session.reader.document.source, format, None)
                .unwrap();
            session.reader.update_source(value, true);
            session.frame(Vec::new());
            assert!(
                session
                    .reader
                    .editor
                    .format_active(&session.reader.document.source, format)
            );
            assert_eq!(session.visible(), before);
            let value = session
                .reader
                .editor
                .inline_command(&session.reader.document.source, format, None)
                .unwrap();
            session.reader.update_source(value, true);
            assert!(
                !session
                    .reader
                    .editor
                    .format_active(&session.reader.document.source, format)
            );
        }
        session.frame(vec![command(egui::Key::B, false)]);
        assert!(
            session
                .reader
                .editor
                .format_active(&session.reader.document.source, "bold")
        );
        let bold_source = session.reader.document.source.clone();
        session.frame(vec![command(egui::Key::Z, false)]);
        assert!(!session.reader.document.source.contains("**"));
        session.frame(vec![command(egui::Key::Z, true)]);
        assert_eq!(session.reader.document.source, bold_source);
        println!("PASS formats/copy/toolbar copy/keyboard bold/undo/redo");
    }

    /// 剪切和删除共用跨块选区，之后粘贴或输入必须发生在首尾合并后的正确位置。
    fn cut_delete_and_paste() {
        for reverse in [false, true] {
            let mut session =
                BusinessSession::new(Document::parse(None, "甲乙丙\n\n丁戊己\n\n保留\n".into()));
            if reverse {
                session.drag(("丁戊己", 2), ("甲乙丙", 1));
            } else {
                session.drag(("甲乙丙", 1), ("丁戊己", 2));
            }
            assert_eq!(session.click("剪切"), ["乙丙\n丁戊"]);
            assert_eq!(session.visible(), ["甲己", "保留"]);
            session.click("粘贴");
            session.frame(vec![egui::Event::Paste("新\n\n段".into())]);
            session.frame(vec![egui::Event::Text("!".into())]);
            assert_eq!(session.visible(), ["甲新", "段!己", "保留"]);
        }
        let mut session =
            BusinessSession::new(Document::parse(None, "甲乙丙\n\n丁戊己\n\n保留\n".into()));
        session.drag(("甲乙丙", 1), ("丁戊己", 2));
        session.frame(vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(session.visible(), ["甲己", "保留"]);
        session.frame(vec![egui::Event::Text("新".into())]);
        assert_eq!(session.visible(), ["甲新己", "保留"]);
        println!("PASS toolbar cut/paste/delete and caret, both directions");
    }

    /// 真正点击源码切换按钮并输入 Markdown，确认另一视图同步且过期选区已清除。
    fn source_switch() {
        let mut session = BusinessSession::new(Document::parse(None, "甲乙丙\n\n丁戊己\n".into()));
        session.drag(("甲乙丙", 1), ("丁戊己", 2));
        session.click("源码");
        assert!(session.reader.source);
        let point = session.point(&session.reader.document.source, 0);
        session.frame(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
        session.frame(vec![pointer(point, false)]);
        session.frame(vec![command(egui::Key::A, false)]);
        session.frame(vec![egui::Event::Text("## 源码更改\n\n**正文**\n".into())]);
        assert_eq!(session.reader.document.source, "## 源码更改\n\n**正文**\n");
        assert!(
            session
                .reader
                .editor
                .selected_text(&session.reader.document.source, false)
                .is_none()
        );
        session.click("阅读");
        assert!(!session.reader.source && !session.reader.visual);
        assert!(session.text.iter().any(|(t, _, _)| t == "源码更改"));
        session.click("编辑");
        assert_eq!(session.visible(), ["源码更改", "正文"]);
        session.frame(vec![command(egui::Key::Z, false)]);
        assert_eq!(session.visible(), ["甲乙丙", "丁戊己"]);
        println!("PASS source/read/edit switch, stale selection clearing, undo");
    }

    /// 使用隔离临时文件验证保存编码、外部冲突、未保存取消和文件打开失败保护。
    fn file_workflows() {
        let folder = std::env::temp_dir().join(format!(
            "inkstone-business-acceptance-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("验收.md");
        let second = folder.join("第二份.md");
        std::fs::write(&path, "\u{feff}甲乙丙\r\n\r\n丁戊己\r\n").unwrap();
        std::fs::write(&second, "第二份文档\n").unwrap();
        let mut session = BusinessSession::new(Document::open(&path).unwrap());
        session.drag(("甲乙丙", 1), ("丁戊己", 2));
        session.frame(vec![egui::Event::Text("新".into())]);
        session.frame(vec![command(egui::Key::S, false)]);
        assert!(!session.reader.document.is_dirty());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "\u{feff}甲新己\r\n"
        );
        session.frame(vec![egui::Event::Text("再".into())]);
        let buffer = session.reader.document.source.clone();
        std::fs::write(&path, "外部修改").unwrap();
        session.frame(vec![command(egui::Key::S, false)]);
        assert!(session.reader.document.is_dirty());
        assert_eq!(session.reader.document.source, buffer);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "外部修改");
        assert!(!session.reader.message.is_empty());
        session.frame(vec![command(egui::Key::N, false)]);
        assert!(session.reader.pending.is_some());
        session.click("取消");
        assert!(session.reader.pending.is_none());
        assert_eq!(session.reader.document.source, buffer);
        session
            .reader
            .request_action(PendingAction::Open(second.clone()), &session.ctx);
        assert!(session.reader.pending.is_some());
        session
            .reader
            .resolve_pending(editing::SaveChoice::Discard, &session.ctx);
        assert_eq!(session.reader.document.source, "第二份文档\n");
        assert!(session.reader.editor.undo("第二份文档\n").is_none());
        session.reader.open(folder.join("不存在.md"), &session.ctx);
        assert_eq!(session.reader.document.source, "第二份文档\n");
        std::fs::write(folder.join("无效编码.md"), [255, 254, 0]).unwrap();
        session
            .reader
            .open(folder.join("无效编码.md"), &session.ctx);
        assert_eq!(session.reader.document.source, "第二份文档\n");
        for name in ["验收.md", "第二份.md", "无效编码.md"] {
            std::fs::remove_file(folder.join(name)).unwrap();
        }
        std::fs::remove_dir(folder).unwrap();
        println!(
            "PASS save BOM/CRLF, conflict retention, unsaved cancel, open/discard/invalid-file protection"
        );
    }

    /// 按显式参数执行单个业务流程，便于失败后独立复现和复测。
    pub fn acceptance() {
        match std::env::args().nth(1).as_deref() {
            Some("formats") => format_and_history(),
            Some("clipboard") => cut_delete_and_paste(),
            Some("source") => source_switch(),
            Some("files") => file_workflows(),
            _ => {
                format_and_history();
                cut_delete_and_paste();
                source_switch();
                file_workflows();
            }
        }
    }
}

/// 只运行固定测试文档，不启动桌面、不读写用户设置或注册表。
fn main() {
    app::acceptance();
}
