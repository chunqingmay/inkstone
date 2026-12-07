use super::{Reader, editing::PendingAction, hover_menu};
use eframe::egui::{self, Color32, FontId, RichText, Stroke};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    File,
    #[default]
    Home,
    Insert,
    Table,
    View,
    Help,
}

/// 使用矢量线条绘制剪贴板，避免字体缺字把常用操作显示成方框。
fn paste_button(ui: &mut egui::Ui) -> egui::Response {
    let (rectangle, response) =
        ui.allocate_exact_size(egui::vec2(50.0, 60.0), egui::Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rectangle, 4.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let origin = rectangle.min + egui::vec2(14.0, 3.0);
    let border = Stroke::new(1.5, ui.visuals().text_color());
    painter.rect_stroke(
        egui::Rect::from_min_size(origin, egui::vec2(22.0, 29.0)),
        2.0,
        border,
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(origin + egui::vec2(4.0, -2.0), egui::vec2(14.0, 6.0)),
        2.0,
        Color32::from_rgb(213, 132, 42),
    );
    painter.rect_filled(
        egui::Rect::from_min_size(origin + egui::vec2(8.0, 9.0), egui::vec2(19.0, 23.0)),
        1.0,
        ui.visuals().panel_fill,
    );
    painter.rect_stroke(
        egui::Rect::from_min_size(origin + egui::vec2(8.0, 9.0), egui::vec2(19.0, 23.0)),
        1.0,
        border,
        egui::StrokeKind::Inside,
    );
    painter.text(
        rectangle.center_bottom() - egui::vec2(0.0, 13.0),
        egui::Align2::CENTER_CENTER,
        "粘贴",
        FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    response.on_hover_text("粘贴到保留的选区或光标位置")
}

/// 绘制固定高度的 Word 风格功能组，底部分类名与各组分隔线保持一致。
fn group<R>(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let result = ui
        .allocate_ui_with_layout(
            egui::vec2(width, 82.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
                ui.spacing_mut().interact_size.y = 28.0;
                let body = ui
                    .allocate_ui(egui::vec2(width, 60.0), |ui| {
                        ui.set_min_height(60.0);
                        content(ui)
                    })
                    .inner;
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.label(RichText::new(label).size(12.0).weak());
                });
                body
            },
        )
        .inner;
    let (separator, _) = ui.allocate_exact_size(egui::vec2(1.0, 82.0), egui::Sense::hover());
    ui.painter().vline(
        separator.center().x,
        separator.y_range(),
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    result
}

impl Reader {
    /// 绘制文件、开始、插入与视图选项卡，以及固定高度的分组功能区。
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let dark = self.settings.dark;
        let fill = if dark {
            Color32::from_rgb(35, 35, 40)
        } else {
            Color32::from_rgb(241, 238, 236)
        };
        egui::Panel::top("word-ribbon")
            .frame(egui::Frame::new().fill(fill).inner_margin(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let key = egui::Id::unique("brand-icon");
                    let texture = ctx
                        .data_mut(|data| data.get_temp::<egui::TextureHandle>(key))
                        .unwrap_or_else(|| {
                            let icon = crate::platform::window_icon();
                            let texture = ctx.load_texture(
                                "constructivist-brand",
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [icon.width as usize, icon.height as usize],
                                    &icon.rgba,
                                ),
                                egui::TextureOptions::LINEAR,
                            );
                            ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
                            texture
                        });
                    ui.add(egui::Image::new(&texture).fit_to_exact_size(egui::vec2(21.0, 21.0)));
                    ui.label(RichText::new("墨页").strong().size(18.0));
                    if ui.small_button("保存").on_hover_text("Ctrl+S").clicked() {
                        self.save_current(false);
                    }
                    if ui
                        .small_button("撤销")
                        .on_hover_text("撤销 Ctrl+Z")
                        .clicked()
                    {
                        if let Some(value) = self.editor.undo(&self.document.source) {
                            self.update_source(value, false);
                        }
                    }
                    if ui
                        .small_button("重做")
                        .on_hover_text("重做 Ctrl+Shift+Z")
                        .clicked()
                    {
                        if let Some(value) = self.editor.redo(&self.document.source) {
                            self.update_source(value, false);
                        }
                    }
                    ui.separator();
                    let title = self.document.title();
                    let spacing = ui.spacing().item_spacing.x;
                    let mode_font = egui::TextStyle::Button.resolve(ui.style());
                    let mode_text_width = ui.fonts_mut(|fonts| {
                        fonts
                            .layout_no_wrap("源码".into(), mode_font, ui.visuals().text_color())
                            .size()
                            .x
                    });
                    let mode_width = 3.0
                        * (mode_text_width + ui.spacing().button_padding.x * 2.0)
                            .max(ui.spacing().interact_size.x)
                        + spacing * 2.0
                        + 4.0;
                    let dirty = self.document.is_dirty();
                    let dirty_width = if dirty {
                        ui.fonts_mut(|fonts| {
                            fonts
                                .layout_no_wrap(
                                    "未保存".into(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    ui.visuals().text_color(),
                                )
                                .size()
                                .x
                        }) + spacing
                    } else {
                        0.0
                    };
                    let title_width =
                        (ui.available_width() - mode_width - spacing - dirty_width).max(0.0);
                    ui.add_sized(
                        [title_width, ui.spacing().interact_size.y],
                        egui::Label::new(RichText::new(&title).weak()).truncate(),
                    )
                    .on_hover_text(&title);
                    if dirty {
                        ui.colored_label(Color32::from_rgb(190, 110, 45), "未保存");
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(mode_width, ui.spacing().interact_size.y),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui.selectable_label(self.source, "源码").clicked() {
                                self.source = true;
                            }
                            if ui
                                .selectable_label(self.visual && !self.source, "编辑")
                                .clicked()
                            {
                                self.visual = true;
                                self.source = false;
                            }
                            if ui
                                .selectable_label(!self.visual && !self.source, "阅读")
                                .clicked()
                            {
                                self.visual = false;
                                self.source = false;
                            }
                        },
                    );
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    for (tab, label) in [
                        (Tab::File, "文件"),
                        (Tab::Home, "开始"),
                        (Tab::Insert, "插入"),
                        (Tab::Table, "表格"),
                        (Tab::View, "视图"),
                        (Tab::Help, "帮助"),
                    ] {
                        let selected = self.ribbon_tab == tab;
                        let response = ui.add_sized(
                            [62.0, 30.0],
                            egui::Button::new(RichText::new(label).size(17.0).strong())
                                .selected(selected)
                                .frame(false),
                        );
                        if response.clicked() {
                            self.ribbon_tab = tab;
                        }
                        if selected {
                            ui.painter().line_segment(
                                [response.rect.left_bottom(), response.rect.right_bottom()],
                                Stroke::new(3.0, Color32::from_rgb(34, 95, 168)),
                            );
                        }
                    }
                });
                let panel = if dark {
                    Color32::from_rgb(43, 43, 48)
                } else {
                    Color32::WHITE
                };
                egui::Frame::new()
                    .fill(panel)
                    .corner_radius(7)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        egui::ScrollArea::horizontal()
                            .id_salt("ribbon-overflow")
                            .auto_shrink([false, false])
                            .max_height(94.0)
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    match self.ribbon_tab {
                                        Tab::File => self.file_ribbon(ui),
                                        Tab::Home => self.home_ribbon(ui),
                                        Tab::Insert => self.insert_ribbon(ui),
                                        Tab::Table => self.table_ribbon(ui),
                                        Tab::View => self.view_ribbon(ui),
                                        Tab::Help => self.help_ribbon(ui),
                                    }
                                });
                            });
                    });
            });
        if self.settings.dark != dark {
            ctx.set_theme(if self.settings.dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
        }
    }

    /// 文件选项卡只提供已经实现的本地文件操作，避免出现无法使用的 Word 功能。
    fn file_ribbon(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        group(ui, "文件", 260.0, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_sized([74.0, 60.0], egui::Button::new("新建\nCtrl+N"))
                    .clicked()
                {
                    self.request_action(PendingAction::New, &ctx);
                }
                if ui
                    .add_sized([74.0, 60.0], egui::Button::new("打开\nCtrl+O"))
                    .clicked()
                {
                    self.choose_file(&ctx);
                }
                if ui
                    .add_sized([88.0, 60.0], egui::Button::new("另存为\nCtrl+Shift+S"))
                    .clicked()
                {
                    self.save_current(true);
                }
            });
        });
        group(ui, "位置", 470.0, |ui| {
            let location = self
                .document
                .path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "未命名文档，首次保存时选择位置。".into());
            ui.add_sized([470.0, 28.0], egui::Label::new(&location).truncate())
                .on_hover_text(&location);
            if ui.button("设置默认 Markdown 打开方式").clicked() {
                if let Err(error) = crate::platform::open_default_apps() {
                    self.message = error;
                }
            }
        });
    }

    /// 开始选项卡按剪贴板、字体、段落、样式和编辑排列，符合 Word 的常见操作位置。
    fn home_ribbon(&mut self, ui: &mut egui::Ui) {
        let editing = self.source || self.visual;
        group(ui, "剪贴板", 104.0, |ui| {
            ui.add_enabled_ui(editing, |ui| {
                ui.horizontal(|ui| {
                    if paste_button(ui).clicked() {
                        self.editor.paste_requested = true;
                    }
                    ui.vertical(|ui| {
                        if ui
                            .add_sized([48.0, 28.0], egui::Button::new("剪切"))
                            .clicked()
                        {
                            self.clipboard_cut();
                        }
                        if ui
                            .add_sized([48.0, 28.0], egui::Button::new("复制"))
                            .clicked()
                        {
                            if let Some(value) = self
                                .editor
                                .selected_text(&self.document.source, self.source)
                            {
                                ui.ctx().copy_text(value);
                            }
                        }
                    });
                });
            });
        });
        group(ui, "字体", 188.0, |ui| {
            ui.horizontal(|ui| {
                hover_menu::show_sized(
                    ui,
                    &self.settings.font_name.clone(),
                    egui::vec2(114.0, 28.0),
                    |ui| {
                        for name in ["微软雅黑", "宋体", "Times New Roman"] {
                            if ui.button(name).clicked() {
                                self.settings.font_name = name.into();
                                self.invalidate_reading_layout();
                                ui.close();
                            }
                        }
                    },
                );
                let old = self.settings.font_size;
                ui.add_sized(
                    [66.0, 28.0],
                    egui::DragValue::new(&mut self.settings.font_size)
                        .range(12.0..=40.0)
                        .speed(0.25)
                        .suffix(" 磅"),
                );
                if old != self.settings.font_size {
                    self.invalidate_reading_layout();
                }
            });
            ui.add_enabled_ui(self.visual && !self.source, |ui| {
                ui.horizontal(|ui| {
                    for (label, kind, tip) in [
                        ("B", "bold", "加粗 Ctrl+B"),
                        ("I", "italic", "斜体 Ctrl+I"),
                        ("ab", "strike", "删除线"),
                        ("<>", "code", "行内代码"),
                    ] {
                        let mut text = RichText::new(label).size(18.0);
                        if kind == "bold" {
                            text = text.strong();
                        }
                        if kind == "italic" {
                            text = text.italics();
                        }
                        if kind == "strike" {
                            text = text.strikethrough();
                        }
                        let response = ui.add_sized(
                            [42.0, 28.0],
                            egui::Button::new(text)
                                .selected(self.editor.format_active(&self.document.source, kind)),
                        );
                        if response.on_hover_text(tip).clicked() {
                            self.apply_inline(kind);
                        }
                    }
                });
            });
        });
        group(ui, "段落", 156.0, |ui| {
            ui.add_enabled_ui(self.visual && !self.source, |ui| {
                ui.horizontal(|ui| {
                    for (label, kind) in [("• ≡", "list"), ("1. ≡", "ordered"), ("任务", "task")]
                    {
                        if ui
                            .add_sized(
                                [48.0, 28.0],
                                egui::Button::new(RichText::new(label).size(13.0)),
                            )
                            .clicked()
                        {
                            self.apply_block(kind);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [48.0, 28.0],
                            egui::Button::new(RichText::new("正文").size(13.0)),
                        )
                        .on_hover_text("恢复普通正文，取消标题、列表、引用或代码块等段落样式")
                        .clicked()
                    {
                        self.apply_block("p");
                    }
                    if ui
                        .add_sized(
                            [48.0, 28.0],
                            egui::Button::new(RichText::new("引用").size(13.0)),
                        )
                        .clicked()
                    {
                        self.apply_block("quote");
                    }
                    if ui
                        .add_sized(
                            [48.0, 28.0],
                            egui::Button::new(RichText::new("代码块").size(13.0)),
                        )
                        .clicked()
                    {
                        self.apply_block("code");
                    }
                });
            });
        });
        group(ui, "样式", 390.0, |ui| {
            ui.add_enabled_ui(self.visual && !self.source, |ui| {
                ui.horizontal(|ui| {
                    for (label, kind, big) in [
                        ("正文", "p", false),
                        ("标题 1", "h1", true),
                        ("标题 2", "h2", true),
                        ("标题 3", "h3", true),
                        ("引用", "quote", false),
                        ("代码", "code", false),
                    ] {
                        let (rectangle, response) =
                            ui.allocate_exact_size(egui::vec2(60.0, 60.0), egui::Sense::click());
                        let color = if response.hovered() {
                            Color32::from_rgb(225, 237, 250)
                        } else {
                            ui.visuals().panel_fill
                        };
                        ui.painter().rect_filled(rectangle, 3.0, color);
                        ui.painter().text(
                            rectangle.center_top() + egui::vec2(0.0, 20.0),
                            egui::Align2::CENTER_CENTER,
                            "AaBb",
                            FontId::proportional(if big { 23.0 } else { 21.0 }),
                            ui.visuals().text_color(),
                        );
                        ui.painter().text(
                            rectangle.center_bottom() - egui::vec2(0.0, 10.0),
                            egui::Align2::CENTER_CENTER,
                            label,
                            FontId::proportional(13.0),
                            ui.visuals().text_color(),
                        );
                        if response.clicked() {
                            self.apply_block(kind);
                        }
                    }
                });
            });
        });
        group(ui, "编辑", 76.0, |ui| {
            if ui
                .add_sized([76.0, 28.0], egui::Button::new("查找"))
                .clicked()
            {
                self.find = true;
                self.focus_search = true;
                self.source = false;
                self.visual = false;
            }
            if !editing
                && ui
                    .add_sized([76.0, 28.0], egui::Button::new("编辑文档"))
                    .clicked()
            {
                self.visual = true;
                self.source = false;
            }
        });
    }

    /// 插入功能区使用大按钮与悬停子菜单，列表、链接、图片和代码实际写入当前 Markdown。
    fn insert_ribbon(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(self.visual && !self.source, |ui| {
            group(ui, "表格", 105.0, |ui| {
                self.table_menu(ui);
            });
            group(ui, "插图与链接", 260.0, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([78.0, 60.0], egui::Button::new("图片\n本地路径"))
                        .clicked()
                    {
                        self.editor.begin_insert(true);
                    }
                    if ui
                        .add_sized([78.0, 60.0], egui::Button::new("链接\n地址"))
                        .clicked()
                    {
                        self.editor.begin_insert(false);
                    }
                    if ui
                        .add_sized([78.0, 60.0], egui::Button::new("本地图片\n选择文件"))
                        .clicked()
                    {
                        self.insert_local_image();
                    }
                });
            });
            group(ui, "段落与标记", 310.0, |ui| {
                ui.horizontal(|ui| {
                    self.block_menu(ui);
                    self.insert_menu(ui);
                });
            });
        });
    }

    /// 表格选项卡提供上下文行列与对齐菜单，并说明需要先把光标放入单元格。
    fn table_ribbon(&mut self, ui: &mut egui::Ui) {
        group(ui, "表格工具", 270.0, |ui| {
            ui.add_enabled_ui(self.visual && !self.source, |ui| {
                self.table_menu(ui);
                ui.label("先点击单元格，再选择行列操作。");
            });
        });
        group(ui, "单元格", 340.0, |ui| {
            ui.label("单元格文字可直接编辑，也可用「开始」中的字体工具。");
        });
    }

    /// 视图选项卡控制阅读模式、源码、主题、专注和显示字体，不伪装成 Word 排版设置。
    fn view_ribbon(&mut self, ui: &mut egui::Ui) {
        group(ui, "文档视图", 275.0, |ui| {
            ui.horizontal(|ui| {
                if ui.button("阅读预览").clicked() {
                    self.source = false;
                    self.visual = false;
                }
                if ui.button("可视化编辑").clicked() {
                    self.source = false;
                    self.visual = true;
                }
                if ui.button("Markdown 源码").clicked() {
                    self.source = true;
                }
            });
            ui.label("三个视图共享文档内容。");
        });
        group(ui, "显示", 260.0, |ui| {
            ui.checkbox(&mut self.settings.dark, "深色主题");
            ui.checkbox(&mut self.focus, "专注模式（F8）");
        });
    }

    /// 帮助区域说明真实快捷键以及 Markdown 字体和格式边界的保存约定。
    fn help_ribbon(&mut self, ui: &mut egui::Ui) {
        group(ui, "快捷键", 385.0, |ui| {
            ui.label("Ctrl+S 保存 · Ctrl+Z 撤销 · Ctrl+F 查找");
            ui.label("Ctrl+B 加粗 · Ctrl+I 斜体 · F8 专注");
        });
        group(ui, "Markdown", 600.0, |ui| {
            ui.label("字体与字号控制显示，Markdown 保存文字及格式标记。");
            ui.label("特殊格式边界会使用不显示的注释，避免星号、波浪号进入正文。");
        });
    }
}
