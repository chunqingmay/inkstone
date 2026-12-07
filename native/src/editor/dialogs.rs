use super::EditorState;
use eframe::egui;

pub struct InsertDialog {
    pub image: bool,
    pub address: String,
    pub label: String,
}

impl EditorState {
    /// 开始链接或图片插入，独立输入框不会覆盖先前保存的正文选区。
    pub fn begin_insert(&mut self, image: bool) {
        self.dialog = Some(InsertDialog {
            image,
            address: String::new(),
            label: if image { "图片" } else { "链接文字" }.into(),
        });
    }

    /// 通过模态框插入链接或图片；确认后返回源码修改，取消不改变文档。
    pub fn insertion_dialog(&mut self, ctx: &egui::Context, source: &str) -> Option<String> {
        let dialog = self.dialog.as_mut()?;
        let mut confirm = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("insert-link-image")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(if dialog.image {
                "插入图片"
            } else {
                "插入链接"
            });
            ui.label(if dialog.image {
                "图片路径（支持本地图片预览）"
            } else {
                "链接地址"
            });
            ui.text_edit_singleline(&mut dialog.address);
            ui.label(if dialog.image {
                "图片说明"
            } else {
                "未选中文字时使用的链接名称"
            });
            ui.text_edit_singleline(&mut dialog.label);
            ui.horizontal(|ui| {
                confirm = ui
                    .add_enabled(!dialog.address.trim().is_empty(), egui::Button::new("插入"))
                    .clicked();
                cancel = ui.button("取消").clicked();
            });
        });
        if cancel {
            self.dialog = None;
        }
        if !confirm {
            return None;
        }
        let dialog = self.dialog.take()?;
        let address = dialog
            .address
            .trim()
            .replace(['\r', '\n'], "")
            .replace('>', "%3E")
            .replace('<', "%3C");
        if !dialog.image {
            if let Some(value) = self.inline_command(source, "link", Some(&address)) {
                return Some(value);
            }
        }
        let label = dialog
            .label
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        Some(self.insert_block(
            source,
            &format!(
                "{}[{label}](<{address}>)",
                if dialog.image { "!" } else { "" }
            ),
        ))
    }
}
