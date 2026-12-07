mod editing;
#[cfg(test)]
mod editing_tests;
mod hover_menu;
mod links;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod reading_selection_tests;
mod ribbon;
#[cfg(test)]
mod sidebar_tests;
mod toolbar;
use crate::editor::EditorState;
use crate::{document::Document, platform, settings::Settings};
use editing::PendingAction;
use eframe::egui::{self, Id, RichText};
use egui_commonmark::{CommonMarkCache, CommonMarkScrollOptions, CommonMarkViewer};
use std::path::PathBuf;

pub struct Reader {
    document: Document,
    ribbon_tab: ribbon::Tab,
    clipboard_text: Option<String>,
    settings: Settings,
    cache: CommonMarkCache,
    focus: bool,
    source: bool,
    visual: bool,
    editor: EditorState,
    pending: Option<PendingAction>,
    closing: bool,
    last_title: String,
    find: bool,
    focus_search: bool,
    message: String,
}

impl Reader {
    /// 原生界面自检使用固定示例文档，不打开用户文档或展示最近文件。
    #[allow(dead_code)]
    pub fn preview(cc: &eframe::CreationContext<'_>) -> Self {
        let mut reader = Self::new(cc, None);
        reader.document=Document::parse(None,"# 让阅读与写作，回到文字本身\n\n欢迎使用 **墨页**。熟悉的功能区，让每个操作都有自己的位置。\n\n## 从这里开始\n\n选中文字后，在「开始」选项卡中应用加粗、斜体或段落样式。正文内容会保持不变。\n\n- 按照熟悉的方式编辑 Markdown\n- 在目录中快速定位章节\n- 保留源码与可视化双向切换\n\n> 专注于文字，也保留你熟悉的操作习惯。\n\n## 一个小计划\n\n| 事项 | 状态 |\n| --- | --- |\n| 文字排版 | 已就绪 |\n| 表格编辑 | 已就绪 |\n".into());
        reader.settings = Settings::default();
        reader.visual = true;
        reader.source = false;
        reader.editor.reset();
        cc.egui_ctx.set_theme(egui::Theme::Light);
        reader
    }
    /// 初始化字体、配置和欢迎页，并优先打开命令行指定的文档。
    pub fn new(cc: &eframe::CreationContext<'_>, argument: Option<PathBuf>) -> Self {
        platform::configure_fonts(&cc.egui_ctx);
        let mut reader = Self {
            document: Document::parse(None, include_str!("../../assets/welcome.md").into()),
            ribbon_tab: ribbon::Tab::Home,
            clipboard_text: None,
            settings: Settings::load(),
            cache: CommonMarkCache::default(),
            focus: false,
            source: false,
            visual: false,
            editor: EditorState::default(),
            pending: None,
            closing: false,
            last_title: String::new(),
            find: false,
            focus_search: false,
            message: String::new(),
        };
        if let Some(path) = argument {
            reader.open(path, &cc.egui_ctx);
        }
        cc.egui_ctx.set_theme(if reader.settings.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        reader
    }

    /// 打开文件成功后替换阅读内容并清除前一份文档的搜索和滚动缓存。
    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        match Document::open(&path) {
            Ok(document) => {
                self.document = document;
                self.editor.reset();
                self.cache = CommonMarkCache::default();
                self.settings.remember(path);
                self.message.clear();
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
                    "{} — 墨页阅读器",
                    self.document.title()
                )));
            }
            Err(error) => self.message = error,
        }
    }

    /// 显示系统文件选择器；取消操作不影响当前文档。
    fn choose_file(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown", "mdown", "txt"])
            .pick_file()
        {
            self.request_action(PendingAction::Open(path), ctx);
        }
    }

    /// 处理打开、查找、刷新、专注快捷键以及文件拖放。
    fn handle_input(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.document.is_dirty()
            && !self.closing
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_action(PendingAction::Close, ctx);
        }
        if self.pending.is_some() || self.editor.dialog.is_some() {
            return;
        }
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::S)
        }) {
            self.save_current(true);
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::S)) {
            self.save_current(false);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::N)) {
            self.request_action(PendingAction::New, ctx);
        }
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Z)
        }) {
            if let Some(value) = self.editor.redo(&self.document.source) {
                self.update_source(value, false);
            }
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::Z)) {
            if let Some(value) = self.editor.undo(&self.document.source) {
                self.update_source(value, false);
            }
        }
        if self.visual && !self.source {
            for (key, bold) in [(egui::Key::B, true), (egui::Key::I, false)] {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, key)) {
                    if let Some(value) = self.editor.format_selection(&self.document.source, bold) {
                        self.update_source(value, true);
                    }
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.choose_file(ctx);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::F)) {
            self.find = true;
            self.focus_search = true;
            self.source = false;
            self.visual = false;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.find = false;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F8)) {
            self.focus = !self.focus;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F5)) {
            if let Some(path) = self.document.path.clone() {
                self.request_action(PendingAction::Open(path), ctx);
            }
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.request_action(PendingAction::Open(path), ctx);
        }
    }

    /// 字号变化时重建正文布局缓存，并保留查找内容，防止旧字号的高度参与滚动布局。
    fn invalidate_reading_layout(&mut self) {
        let id = Id::unique("reader-body");
        let query = self.cache.search_query_mut(&id).clone();
        self.cache = CommonMarkCache::default();
        *self.cache.search_query_mut(&id) = query;
        self.cache
            .update_search_matches(&id, &self.document.rendered);
    }

    /// 渲染全文搜索框，并将匹配导航交给 Markdown 渲染缓存。
    fn searchbar(&mut self, ui: &mut egui::Ui) {
        if !self.find {
            return;
        }
        let id = Id::unique("reader-body");
        egui::Panel::top("search").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("查找");
                let response = ui.text_edit_singleline(self.cache.search_query_mut(&id));
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
                if response.changed() {
                    self.cache
                        .update_search_matches(&id, &self.document.rendered);
                }
                if ui.button("上一处").clicked() {
                    self.cache.go_to_match(&id, -1);
                }
                if ui.button("下一处").clicked() {
                    self.cache.go_to_match(&id, 1);
                }
                let count = self.cache.search_ranges(&id).len();
                let active = self.cache.active_match(&id).map(|n| n + 1).unwrap_or(0);
                ui.label(format!("{active} / {count}"));
                if ui.button("关闭").clicked() {
                    self.find = false;
                    self.cache.search_query_mut(&id).clear();
                    self.cache
                        .update_search_matches(&id, &self.document.rendered);
                }
            });
        });
    }

    /// 显示大纲和最近文件；选择标题后滚动到对应的内部锚点。
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        if self.focus {
            return;
        }
        let ctx = ui.ctx().clone();
        egui::Panel::left("navigation")
            .default_size(240.0)
            .min_size(100.0)
            .max_size(520.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.add_space(16.0);
                ui.heading("文档大纲");
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .id_salt("outline")
                    .max_height(ui.available_height() * 0.65)
                    .show(ui, |ui| {
                        for (index, heading) in self.document.headings.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let indent = ((heading.level - 1) as f32 * 12.0)
                                    .min((ui.available_width() - 48.0).max(0.0));
                                ui.add_space(indent);
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 24.0],
                                        egui::Button::selectable(
                                            self.editor.active_heading == Some(index),
                                            &heading.title,
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&heading.title)
                                    .clicked()
                                {
                                    self.cache.scroll_to_heading(
                                        &Id::unique("reader-body"),
                                        Some(heading.id.clone()),
                                    );
                                    self.editor.jump_to = Some(heading.source_start);
                                    self.editor.active_heading = Some(index);
                                    ctx.request_repaint();
                                }
                            });
                        }
                    });
                ui.separator();
                ui.label(RichText::new("最近阅读").strong());
                let mut selected = None;
                for path in &self.settings.recent {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if ui
                        .add_sized(
                            [ui.available_width(), 24.0],
                            egui::Button::new(name.as_ref()).truncate(),
                        )
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        selected = Some(path.clone());
                    }
                }
                if let Some(path) = selected {
                    self.request_action(PendingAction::Open(path), &ctx);
                }
            });
    }

    /// 按阅读、可视化或源码模式绘制同一份文档，并将修改提交到编辑缓冲区。
    fn body(&mut self, ui: &mut egui::Ui) {
        let dark = self.settings.dark;
        let desk = if dark {
            egui::Color32::from_rgb(26, 27, 31)
        } else {
            egui::Color32::from_rgb(232, 233, 237)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(desk).inner_margin(12))
            .show(ui, |ui| {
                let width = ui.available_width().min(980.0);
                let margin = ((ui.available_width() - width) / 2.0).max(0.0);
                let height = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.add_space(margin);
                    ui.allocate_ui_with_layout(
                        egui::vec2(width, height),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            let paper = if dark {
                                egui::Color32::from_rgb(36, 37, 42)
                            } else {
                                egui::Color32::WHITE
                            };
                            egui::Frame::new()
                                .fill(paper)
                                .inner_margin(28)
                                .corner_radius(3)
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(if self.source {
                                            "Markdown 源码"
                                        } else if self.visual {
                                            "编辑文档"
                                        } else {
                                            "阅读视图"
                                        })
                                        .size(11.0)
                                        .weak(),
                                    );
                                    ui.add_space(12.0);
                                    // 正文字号仅作用于当前子 UI，工具栏、侧栏和下一帧根 UI 保持固定尺寸。
                                    let size = self.settings.font_size;
                                    ui.style_mut().text_styles.insert(
                                        egui::TextStyle::Body,
                                        egui::FontId::new(
                                            size,
                                            crate::platform::display_font(&self.settings.font_name),
                                        ),
                                    );
                                    ui.style_mut().text_styles.insert(
                                        egui::TextStyle::Monospace,
                                        egui::FontId::monospace(size - 2.0),
                                    );
                                    ui.style_mut().url_in_tooltip = true;
                                    if self.source {
                                        let mut value = self.document.source.clone();
                                        egui::ScrollArea::both().id_salt("source").show(ui, |ui| {
                                            let id =
                                                Id::unique(("source-editor", self.editor.epoch));
                                            let retained = self.editor.source_selection.clone();
                                            let mut layouter =
                        |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| {
                            let mut job = egui::text::LayoutJob::simple(
                                buffer.as_str().to_owned(),
                                egui::FontId::monospace(size - 2.0),
                                ui.visuals().text_color(),
                                width,
                            );
                            job.wrap.max_width = width;
                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                            crate::editor::selection::highlight(
                                ui,
                                galley,
                                if ui.memory(|m| m.has_focus(id)) {
                                    None
                                } else {
                                    retained.clone()
                                },
                            )
                        };
                                            let output = egui::TextEdit::multiline(&mut value)
                                                .id(id)
                                                .code_editor()
                                                .desired_width(f32::INFINITY)
                                                .desired_rows(30)
                                                .layouter(&mut layouter)
                                                .show(ui);
                                            if output.response.has_focus() {
                                                if let Some(cursor) = output.cursor_range {
                                                    let range = cursor.as_sorted_char_range();
                                                    self.editor.source_selection =
                                                        Some(range.start.0..range.end.0);
                                                }
                                            }
                                            if let Some(offset) = self.editor.jump_to.take() {
                                                let index = value
                                                    .get(..offset)
                                                    .map(|text| text.chars().count())
                                                    .unwrap_or(0);
                                                let rectangle = output
                                                    .galley
                                                    .pos_from_cursor(egui::text::CCursor::new(
                                                        index,
                                                    ))
                                                    .translate(output.galley_pos.to_vec2());
                                                ui.scroll_to_rect_animation(
                                                    rectangle,
                                                    Some(egui::Align::TOP),
                                                    egui::style::ScrollAnimation::none(),
                                                );
                                                ui.ctx().request_repaint();
                                            }
                                            if output.response.changed() {
                                                self.update_source(value.clone(), true);
                                            }
                                        });
                                    } else if self.visual {
                                        egui::ScrollArea::both()
                    .id_salt("visual-editor")
                    .show(ui, |ui| {
                        let base = self.document.image_base();
                        if let Some(value) =
                            self.editor.show(ui, &self.document.source, size, &base)
                        {
                            self.update_source(value, true);
                        }
                        ui.weak("可直接编辑文字与表格；悬停顶部菜单可插入列表、图片等内容。");
                    });
                                    } else {
                                        if let Some(offset) = self.editor.jump_to.take() {
                                            if let Some(heading) = self
                                                .document
                                                .headings
                                                .iter()
                                                .find(|heading| heading.source_start == offset)
                                            {
                                                self.cache.scroll_to_heading(
                                                    &Id::unique("reader-body"),
                                                    Some(heading.id.clone()),
                                                );
                                            }
                                        }
                                        CommonMarkViewer::new()
                                            .enable_scroll_to_heading(true)
                                            .default_implicit_uri_scheme(self.document.image_base())
                                            .show_scrollable(
                                                Id::unique("reader-body"),
                                                ui,
                                                &mut self.cache,
                                                &CommonMarkScrollOptions::default()
                                                    .horizontal_scrolling(true),
                                                &self.document.rendered,
                                            );
                                    }
                                });
                        },
                    );
                });
            });
    }
}

impl Reader {
    /// 完整生产界面共享可注入的链接派发入口，真实运行走系统委托，验收可观察调用与错误。
    pub(super) fn ui_with_url_opener(
        &mut self,
        ui: &mut egui::Ui,
        opener: impl FnMut(&str) -> Result<(), String>,
    ) {
        let ctx = ui.ctx().clone();
        self.handle_input(&ctx);
        self.toolbar(ui);
        self.searchbar(ui);
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} 字符 · UTF-8 · {}",
                    self.document.source.chars().count(),
                    if self.document.is_dirty() {
                        "未保存"
                    } else {
                        "已保存 / 未修改"
                    }
                ));
                if !self.message.is_empty() {
                    ui.colored_label(egui::Color32::from_rgb(190, 110, 45), &self.message);
                } else {
                    ui.weak("Ctrl+S 保存 · Ctrl+Z 撤销 · Ctrl+O 打开 · F8 专注");
                }
            });
        });
        self.sidebar(ui);
        self.body(ui);
        if let Some(text) = self.clipboard_text.take() {
            ctx.copy_text(text);
        }
        self.editor
            .deliver_paste(&ctx, &self.document.source, self.source);
        self.sync_title(&ctx);
        if self.pending.is_none() {
            if let Some(value) = self.editor.insertion_dialog(&ctx, &self.document.source) {
                self.update_source(value, true);
            }
        }
        self.save_prompt(&ctx);
        links::dispatch(&ctx, &mut self.message, opener);
    }
}

impl eframe::App for Reader {
    /// 每帧绘制界面，并通过平台系统URL委托处理阅读和编辑链接。
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.ui_with_url_opener(ui, platform::open_external_url);
    }

    /// 退出时保存阅读偏好和最近文件，不写入所阅读的 Markdown 文档。
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = self.settings.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 连续缩放后正文应保持目标字号，工具栏高度和根 UI 字号不能随之往返变化。
    #[test]
    fn font_changes_keep_chrome_and_subsequent_frames_stable() {
        let ctx = egui::Context::default();
        let mut reader = Reader {
            document: Document::parse(None, "# Heading\n\nZoom probe paragraph.\n".into()),
            ribbon_tab: ribbon::Tab::Home,
            clipboard_text: None,
            settings: Settings::default(),
            cache: CommonMarkCache::default(),
            focus: false,
            source: false,
            visual: false,
            editor: EditorState::default(),
            pending: None,
            closing: false,
            last_title: String::new(),
            find: false,
            focus_search: false,
            message: String::new(),
        };
        let baseline = ctx.style_of(egui::Theme::Dark).text_styles[&egui::TextStyle::Body].size;
        let mut heights = Vec::new();
        for size in [18.0, 18.0, 14.0, 30.0, 30.0, 30.0, 14.0, 14.0, 24.0, 24.0] {
            if reader.settings.font_size != size {
                reader.settings.font_size = size;
                reader.invalidate_reading_layout();
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 800.0),
                )),
                ..Default::default()
            };
            let output = ctx.run_ui(input, |ui| {
                reader.toolbar(ui);
                heights.push(ui.available_rect_before_wrap().min.y);
                reader.body(ui);
                assert_eq!(
                    ui.style().text_styles[&egui::TextStyle::Body].size,
                    baseline
                );
            });
            let sizes: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| {
                    if let egui::Shape::Text(text) = &shape.shape {
                        if text.galley.job.text == "Zoom probe paragraph." {
                            return Some(text.galley.job.sections[0].format.font_id.size);
                        }
                    }
                    None
                })
                .collect();
            assert!(!sizes.is_empty(), "正文应实际生成文字形状");
            assert!(sizes.iter().all(|actual| (*actual - size).abs() < 0.01));
            output.drop_without_applying_deltas();
        }
        assert!(
            heights[2..]
                .iter()
                .all(|height| (*height - heights[2]).abs() < 0.5),
            "工具栏不能跟随正文字号重排：{heights:?}"
        );
    }

    /// 无桌面环境下运行完整阅读组件，验证中文、表格、代码和搜索布局不发生 panic。
    #[test]
    fn reading_components_render_and_search() {
        let ctx = egui::Context::default();
        platform::configure_fonts(&ctx);
        let mut reader = Reader {
            document: Document::parse(None, include_str!("../../assets/welcome.md").into()),
            ribbon_tab: ribbon::Tab::Home,
            clipboard_text: None,
            settings: Settings::default(),
            cache: CommonMarkCache::default(),
            focus: false,
            source: false,
            visual: false,
            editor: EditorState::default(),
            pending: None,
            closing: false,
            last_title: String::new(),
            find: true,
            focus_search: false,
            message: String::new(),
        };
        let id = Id::unique("reader-body");
        *reader.cache.search_query_mut(&id) = "阅读".into();
        reader
            .cache
            .update_search_matches(&id, &reader.document.rendered);
        assert!(!reader.cache.search_ranges(&id).is_empty());
        let original = reader.document.source.clone();
        for _ in 0..2 {
            let output = ctx.run_ui(Default::default(), |ui| {
                reader.toolbar(ui);
                reader.searchbar(ui);
                reader.sidebar(ui);
                reader.body(ui);
            });
            output.drop_without_applying_deltas();
        }
        assert_eq!(reader.document.source, original);
    }
}
