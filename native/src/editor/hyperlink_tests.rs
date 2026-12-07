use super::*;
use std::sync::Arc;

struct Session {
    ctx: egui::Context,
    editor: EditorState,
    source: String,
    reading: bool,
    width: f32,
    time: f64,
    text: Vec<(egui::Pos2, Arc<egui::Galley>)>,
    cache: CommonMarkCache,
}

impl Session {
    /// 以生产编辑器或阅读器和真实字体建立隔离输入测试，浏览器命令只收集而不实际访问网络。
    fn new(source: &str, reading: bool, width: f32) -> Self {
        let ctx = egui::Context::default();
        crate::platform::configure_fonts(&ctx);
        let mut session = Self {
            ctx,
            editor: Default::default(),
            source: source.into(),
            reading,
            width,
            time: 0.0,
            text: Vec::new(),
            cache: Default::default(),
        };
        session.frame(Vec::new());
        session
    }

    /// 运行一帧真实指针事件并读取系统打开链接请求，立即释放纹理输出后再进行断言。
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<String> {
        self.time += 0.15;
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(self.width, 600.0),
                )),
                events,
                time: Some(self.time),
                ..Default::default()
            },
            |ui| {
                if self.reading {
                    CommonMarkViewer::new().show(ui, &mut self.cache, &self.source);
                } else if let Some(source) = self.editor.show(ui, &self.source, 18.0, "file:///") {
                    self.source = source;
                }
            },
        );
        self.text = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((text.pos, text.galley.clone())),
                _ => None,
            })
            .collect();
        let opened = output
            .platform_output
            .commands
            .iter()
            .filter_map(|command| match command {
                egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        opened
    }

    /// 取得实际已绘制字符串中的某个Unicode字形中心，能够定位换行后的链接字符。
    fn point(&self, shown: &str, offset: usize) -> egui::Pos2 {
        let (origin, galley) = self
            .text
            .iter()
            .find(|(_, g)| g.job.text == shown)
            .unwrap_or_else(|| panic!("missing text {shown:?}"));
        let mut index = 0;
        for row in &galley.rows {
            for glyph in &row.glyphs {
                if index == offset {
                    return *origin
                        + row.pos.to_vec2()
                        + egui::vec2(glyph.pos.x + glyph.advance_width / 2.0, row.size.y / 2.0);
                }
                index += 1;
            }
            if row.ends_with_newline {
                index += 1;
            }
        }
        panic!("missing glyph {offset}")
    }

    /// 使用分开的按下与释放事件点击链接，修饰键持续时间与真实操作相同。
    fn click(&mut self, point: egui::Pos2, control: bool) -> Vec<String> {
        let modifiers = if control {
            egui::Modifiers::CTRL
        } else {
            egui::Modifiers::NONE
        };
        self.frame(vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(point),
            button(point, true, modifiers),
        ]);
        self.frame(vec![
            egui::Event::ModifiersChanged(modifiers),
            button(point, false, modifiers),
        ])
    }
}

/// 创建测试鼠标按下或释放事件。
fn button(pos: egui::Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        pressed,
        modifiers,
        button: egui::PointerButton::Primary,
    }
}

/// 阅读视图现有链接应在单击后发出正确URL，确认浏览器打开路径没有被破坏。
#[test]
fn reading_click_dispatches_link_url() {
    let source = "前文 [点击中文](https://example.com/?q=test&x=1) 后文\n";
    let mut s = Session::new(source, true, 700.0);
    let point = s.point("点击中文", 2);
    assert_eq!(s.click(point, false), ["https://example.com/?q=test&x=1"]);
    assert_eq!(s.source, source);
}

/// 编辑链接需Ctrl激活，普通点击仍只编辑；打开动作不得改写文本或Markdown格式。
#[test]
fn editor_control_click_dispatches_url_without_changing_source() {
    let source = "前文 [**点击中文**](https://example.com/path) 后文\n";
    let mut s = Session::new(source, false, 700.0);
    let point = s.point("前文 点击中文 后文", 6);
    assert!(s.click(point, false).is_empty());
    assert_eq!(s.click(point, true), ["https://example.com/path"]);
    assert_eq!(s.source, source);
}

/// 单元格和自动换行后的最后一个链接字形均能打开，不能只命中段落第一行。
#[test]
fn table_and_wrapped_links_are_interactive() {
    let source = "| A | B |\n|---|---|\n| [表内中文](https://example.com/table) | 保留 |\n";
    let mut table = Session::new(source, false, 500.0);
    let point = table.point("表内中文", 3);
    assert_eq!(table.click(point, true), ["https://example.com/table"]);
    assert_eq!(table.source, source);
    let source = "前文 [这是一段会自动换行的超链接文字](https://example.com/wrapped) 后文\n";
    let mut wrapped = Session::new(source, false, 180.0);
    let shown = "前文 这是一段会自动换行的超链接文字 后文";
    let point = wrapped.point(shown, 17);
    assert_eq!(wrapped.click(point, true), ["https://example.com/wrapped"]);
    assert_eq!(wrapped.source, source);
}

/// 拖选链接、未链接文字以及行尾留白均不得打开浏览器，避免编辑时误跳转。
#[test]
fn dragging_or_clicking_non_link_space_does_not_open_url() {
    let source = "普通 [链接内容](https://example.com/) 结尾\n";
    let mut s = Session::new(source, false, 700.0);
    let shown = "普通 链接内容 结尾";
    let start = s.point(shown, 3);
    let end = s.point(shown, 6);
    let modifiers = egui::Modifiers::CTRL;
    assert!(
        s.frame(vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(start),
            button(start, true, modifiers)
        ])
        .is_empty()
    );
    assert!(s.frame(vec![egui::Event::PointerMoved(end)]).is_empty());
    assert!(s.frame(vec![button(end, false, modifiers)]).is_empty());
    let ordinary = s.point(shown, 0);
    assert!(s.click(ordinary, true).is_empty());
    let blank = egui::pos2(600.0, ordinary.y);
    assert!(s.click(blank, true).is_empty());
    assert_eq!(s.source, source);
}
