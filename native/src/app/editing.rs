use super::Reader;
use crate::document::Document;
use eframe::egui::{self, Id};
use egui_commonmark::CommonMarkCache;
use std::path::PathBuf;

#[derive(Clone)]
pub enum PendingAction {
    Open(PathBuf),
    New,
    Close,
}

#[derive(Clone, Copy)]
pub enum SaveChoice {
    Save,
    Discard,
    Cancel,
}

impl Reader {
    /// 提交编辑内容，刷新阅读预览，并选择是否记录为可撤销操作。
    pub(super) fn update_source(&mut self, value: String, record: bool) {
        if value == self.document.source {
            return;
        }
        if record {
            self.editor.remember(&self.document.source);
        }
        if self.source {
            self.editor.clear_visual_selection();
        }
        self.document.source = value;
        self.document.refresh_preview();
        self.invalidate_reading_layout();
        self.message.clear();
    }

    /// 请求切换或关闭文档；未保存时先显示模态确认，不丢弃编辑缓冲区。
    pub(super) fn request_action(&mut self, action: PendingAction, ctx: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        if self.document.is_dirty() {
            self.pending = Some(action);
        } else {
            self.perform_action(action, ctx);
        }
    }

    /// 执行已经过未保存检查的操作，并隔离新文档的撤销历史。
    fn perform_action(&mut self, action: PendingAction, ctx: &egui::Context) {
        match action {
            PendingAction::Open(path) => self.open(path, ctx),
            PendingAction::New => {
                self.document = Document::parse(None, String::new());
                self.editor.reset();
                self.cache = CommonMarkCache::default();
                self.visual = true;
                self.source = false;
                self.message.clear();
            }
            PendingAction::Close => {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// 通过系统对话框确定目标，再安全写入源码；失败或取消时保留全部修改。
    pub(super) fn save_current(&mut self, save_as: bool) -> bool {
        let path = if !save_as && self.document.path.is_some() {
            self.document.path.clone()
        } else {
            let mut chooser = rfd::FileDialog::new()
                .add_filter("Markdown", &["md", "markdown"])
                .set_file_name(self.document.title());
            if let Some(parent) = self.document.path.as_ref().and_then(|p| p.parent()) {
                chooser = chooser.set_directory(parent);
            }
            chooser.save_file()
        };
        let Some(path) = path else {
            return false;
        };
        match self.document.save_to(&path, save_as) {
            Ok(()) => {
                self.settings.remember(path);
                self.message = "已保存到文件".into();
                true
            }
            Err(error) => {
                self.message = error;
                false
            }
        }
    }

    /// 处理未保存模态框的选择；保存失败时继续保留原操作及当前文档。
    pub(super) fn resolve_pending(&mut self, choice: SaveChoice, ctx: &egui::Context) {
        if matches!(choice, SaveChoice::Cancel) {
            self.pending = None;
            return;
        }
        if matches!(choice, SaveChoice::Save) && !self.save_current(false) {
            return;
        }
        if let Some(action) = self.pending.take() {
            self.perform_action(action, ctx);
        }
    }

    /// 显示保护修改的模态框，阻止底层文档在确认期间被切换。
    pub(super) fn save_prompt(&mut self, ctx: &egui::Context) {
        if self.pending.is_none() {
            return;
        }
        let mut choice = None;
        egui::Modal::new(Id::unique("unsaved-changes")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading("保存修改？");
            ui.label(format!("“{}”有尚未保存的修改。", self.document.title()));
            if !self.message.is_empty() {
                ui.colored_label(egui::Color32::from_rgb(190, 110, 45), &self.message);
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("保存").clicked() {
                    choice = Some(SaveChoice::Save);
                }
                if ui.button("不保存").clicked() {
                    choice = Some(SaveChoice::Discard);
                }
                if ui.button("取消").clicked() {
                    choice = Some(SaveChoice::Cancel);
                }
            });
        });
        if let Some(choice) = choice {
            self.resolve_pending(choice, ctx);
        }
    }

    /// 同步未保存标记，避免在没有变化时反复提交标题更新。
    pub(super) fn sync_title(&mut self, ctx: &egui::Context) {
        let title = format!(
            "{}{} — 墨页",
            if self.document.is_dirty() { "● " } else { "" },
            self.document.title()
        );
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }
}
