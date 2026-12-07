use super::{EditorState, model, table};
use eframe::egui;
use std::ops::Range;

/// 用 Unicode 字符下标提取文字，和编辑控件的选区坐标保持一致。
fn slice(text: &str, range: Range<usize>) -> String {
    text.chars()
        .skip(range.start)
        .take(range.end.saturating_sub(range.start))
        .collect()
}

impl EditorState {
    /// 读取选区的可见文字用于剪切或复制，不把 Markdown 格式符复制成正文。
    pub fn selected_text(&self, source: &str, source_mode: bool) -> Option<String> {
        if source_mode {
            return Some(slice(source, self.source_selection.clone()?));
        }
        if self.multi.document.is_some() {
            return Some(self.multi_text(source));
        }
        if let Some((t, r, c, range)) = &self.table_selection {
            return Some(slice(
                &table::parse(source)
                    .get(*t)?
                    .rows
                    .get(*r)?
                    .get(*c)?
                    .leaf
                    .as_ref()?
                    .text,
                range.clone(),
            ));
        }
        let (index, range) = self.selection.as_ref()?;
        Some(slice(
            &model::parse(source).get(*index)?.text,
            range.clone(),
        ))
    }

    /// 显式替换选区字符与对应格式，用于剪切；不会通过格式标记的删除来猜测编辑内容。
    pub fn replace_selection(
        &self,
        source: &str,
        replacement: &str,
        source_mode: bool,
    ) -> Option<String> {
        if source_mode {
            let range = self.source_selection.clone()?;
            let mut chars: Vec<_> = source.chars().collect();
            let end = range.end.min(chars.len());
            chars.splice(range.start.min(end)..end, replacement.chars());
            return Some(chars.into_iter().collect());
        }
        if self.multi.document.is_some() {
            return self.replace_multi(source, replacement);
        }
        if let Some((t, r, c, range)) = &self.table_selection {
            let tables = table::parse(source);
            let table = tables.get(*t)?;
            let mut leaf = table.rows.get(*r)?.get(*c)?.leaf.clone()?;
            leaf.edit_range(range.clone(), replacement);
            return Some(table.apply_cell(source, *r, *c, &leaf));
        }
        let (index, range) = self.selection.as_ref()?;
        let mut leaf = model::parse(source).into_iter().nth(*index)?;
        leaf.edit_range(range.clone(), replacement);
        Some(leaf.apply(source))
    }

    /// 剪切后把选区收缩为删除位置，防止再次操作时误删后面的文字。
    pub fn collapse_selection(&mut self, source: &str, source_mode: bool) {
        if source_mode {
            if let Some(range) = &mut self.source_selection {
                range.end = range.start;
            }
        } else if self.multi.document.is_some() {
            self.collapse_multi(source);
        } else if let Some((_, _, _, range)) = &mut self.table_selection {
            range.end = range.start;
        } else if let Some((_, range)) = &mut self.selection {
            range.end = range.start;
        }
    }

    /// 工具栏处理完毕后恢复目标光标，再请求系统粘贴，使下一帧的粘贴事件进入正确文本框。
    pub fn deliver_paste(&mut self, ctx: &egui::Context, source: &str, source_mode: bool) {
        if !std::mem::take(&mut self.paste_requested) {
            return;
        }
        let (id, range) = if source_mode {
            (
                egui::Id::unique(("source-editor", self.epoch)),
                self.source_selection
                    .clone()
                    .unwrap_or(source.chars().count()..source.chars().count()),
            )
        } else if let Some(selection) = self.multi.document {
            (
                selection.focus.key.id(self.epoch),
                selection.focus.offset..selection.focus.offset,
            )
        } else if let Some((t, r, c, range)) = &self.table_selection {
            (
                egui::Id::unique(("table-cell", self.epoch, *t, *r, *c)),
                range.clone(),
            )
        } else if let Some((index, range)) = &self.selection {
            (
                egui::Id::unique(("visual-leaf", self.epoch, *index)),
                range.clone(),
            )
        } else {
            (
                egui::Id::unique(("visual-leaf", self.epoch, model::parse(source).len())),
                0..0,
            )
        };
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(range.start),
                egui::text::CCursor::new(range.end),
            )));
        state.store(ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
    }
}
