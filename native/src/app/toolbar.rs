use super::{Reader, hover_menu};
use eframe::egui;

impl Reader {
    /// 将原选区的行内格式作为受校验事务提交，无法安全转换时保持原文。
    pub(super) fn apply_inline(&mut self, kind: &str) {
        if let Some(value) = self
            .editor
            .inline_command(&self.document.source, kind, None)
        {
            self.update_source(value, true);
        } else {
            self.message = "请先选中文字；无法安全转换的格式不会写入文档。".into();
        }
    }
    /// 将当前块切换为所选 Markdown 样式，保留原有可见文字。
    pub(super) fn apply_block(&mut self, kind: &str) {
        if let Some(value) = self.editor.set_block_kind(&self.document.source, kind) {
            if kind == "p" {
                self.editor
                    .remap_body_selection(&self.document.source, &value);
            } else {
                self.editor
                    .remap_block_selection(&self.document.source, &value);
            }
            self.update_source(value, true);
        } else {
            self.message = "请先将光标放到文字块中。".into();
        }
    }
    /// 剪切只移除所选文字，同时保留其他字符和对应格式。
    pub(super) fn clipboard_cut(&mut self) {
        if let Some(text) = self
            .editor
            .selected_text(&self.document.source, self.source)
        {
            if let Some(value) =
                self.editor
                    .replace_selection(&self.document.source, "", self.source)
            {
                self.editor
                    .collapse_selection(&self.document.source, self.source);
                self.update_source(value, true);
                self.clipboard_text = Some(text);
            }
        }
    }
    /// 打开本地图片选择器并插入相对路径或完整路径。
    pub(super) fn insert_local_image(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
            .pick_file()
        {
            let address = self.document.image_reference(&path);
            let value = self
                .editor
                .insert_block(&self.document.source, &format!("![图片](<{address}>)"));
            self.update_source(value, true);
        }
    }
    /// 悬停显示完整段落样式菜单。
    pub(super) fn block_menu(&mut self, ui: &mut egui::Ui) {
        hover_menu::show(ui, "段落样式", |ui| {
            for (label, kind) in [
                ("正文", "p"),
                ("一级标题", "h1"),
                ("二级标题", "h2"),
                ("三级标题", "h3"),
                ("四级标题", "h4"),
                ("五级标题", "h5"),
                ("六级标题", "h6"),
                ("项目符号", "list"),
                ("编号列表", "ordered"),
                ("任务列表", "task"),
                ("引用", "quote"),
                ("代码块", "code"),
            ] {
                if ui.button(label).clicked() {
                    if let Some(value) = self.editor.set_block_kind(&self.document.source, kind) {
                        if kind == "p" {
                            self.editor
                                .remap_body_selection(&self.document.source, &value);
                        } else {
                            self.editor
                                .remap_block_selection(&self.document.source, &value);
                        }
                        self.update_source(value, true);
                    } else {
                        self.message =
                            "请先将光标放入要修改的文字块；多重嵌套结构可使用源码编辑。".into();
                    }
                    ui.close();
                }
            }
        });
    }
    /// 悬停显示 Markdown 插入命令。
    pub(super) fn insert_menu(&mut self, ui: &mut egui::Ui) {
        hover_menu::show(ui, "插入", |ui| {
            for (label, block) in [
                ("新段落", "新段落"),
                ("项目符号列表", "- 项目一\n- 项目二"),
                ("编号列表", "1. 项目一\n2. 项目二"),
                ("任务列表", "- [ ] 待办事项\n- [x] 已完成事项"),
                ("代码块", "```\n在这里输入代码\n```"),
                ("引用", "> 引用内容"),
                ("分隔线", "---"),
            ] {
                if ui.button(label).clicked() {
                    let value = self.editor.insert_block(&self.document.source, block);
                    self.update_source(value, true);
                    ui.close();
                }
            }
            if ui.button("链接…").clicked() {
                self.editor.begin_insert(false);
                ui.close();
            }
            if ui.button("图片路径…").clicked() {
                self.editor.begin_insert(true);
                ui.close();
            }
            if ui.button("选择本地图片…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp"])
                    .pick_file()
                {
                    let address = self.document.image_reference(&path);
                    let value = self
                        .editor
                        .insert_block(&self.document.source, &format!("![图片](<{address}>)"));
                    self.update_source(value, true);
                }
                ui.close();
            }
        });
    }
    /// 悬停显示表格创建、行列与对齐命令。
    pub(super) fn table_menu(&mut self, ui: &mut egui::Ui) {
        hover_menu::show(ui, "表格", |ui| {
            if ui.button("插入 2 列表格").clicked() {
                let value = self.editor.insert_block(
                    &self.document.source,
                    "| 列一 | 列二 |\n| --- | --- |\n|  |  |\n|  |  |",
                );
                self.update_source(value, true);
                ui.close();
            }
            ui.separator();
            for (label, action) in [
                ("上方插入行", "row-before"),
                ("下方插入行", "row-after"),
                ("删除当前行", "row-delete"),
                ("左侧插入列", "column-before"),
                ("右侧插入列", "column-after"),
                ("删除当前列", "column-delete"),
                ("当前列左对齐", "left"),
                ("当前列居中", "center"),
                ("当前列右对齐", "right"),
            ] {
                if ui.button(label).clicked() {
                    if let Some(value) = self.editor.table_command(&self.document.source, action) {
                        self.update_source(value, true);
                    } else {
                        self.message = "请先选择表格单元格；表头和最后一列需要保留。".into();
                    }
                    ui.close();
                }
            }
        });
    }
}
