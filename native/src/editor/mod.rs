mod caret;
mod clipboard;
mod commands;
mod dialogs;
#[cfg(test)]
mod feature_tests;
#[cfg(test)]
mod hyperlink_tests;
mod hyperlinks;
#[cfg(test)]
mod interaction_tests;
pub mod model;
mod multi;
mod multi_input;
#[cfg(test)]
mod multi_tests;
#[cfg(test)]
mod paragraph_tests;
pub mod selection;
#[cfg(test)]
mod serialization_tests;
mod serialize;
mod table;
use eframe::egui::{self, Color32, FontFamily, FontId, RichText, Stroke, TextFormat};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use model::{Kind, Leaf};
use std::ops::Range;

#[derive(Default)]
pub struct EditorState {
    multi: multi::MultiSelection,
    pub selection: Option<(usize, Range<usize>)>,
    pub epoch: u64,
    pub paste_requested: bool,
    focus_leaf: Option<(usize, Range<usize>)>,
    focus_ready: Option<(usize, Range<usize>)>,
    pub dialog: Option<dialogs::InsertDialog>,
    pub source_selection: Option<Range<usize>>,
    pub jump_to: Option<usize>,
    pub active_heading: Option<usize>,
    pub table_selection: Option<(usize, usize, usize, Range<usize>)>,
    undo: Vec<String>,
    redo: Vec<String>,
    static_cache: CommonMarkCache,
}

impl EditorState {
    /// 切换文档时隔离编辑控件状态与撤销历史，避免撤销恢复另一份文档的内容。
    pub fn reset(&mut self) {
        let epoch = self.epoch + 1;
        *self = Self::default();
        self.epoch = epoch;
    }

    /// 为一次实际内容修改保留撤销快照，最多保存一百步。
    pub fn remember(&mut self, source: &str) {
        if self.undo.last().map(String::as_str) != Some(source) {
            self.undo.push(source.to_owned());
        }
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 恢复上一份源码快照，同时重置旧文本框光标状态。
    pub fn undo(&mut self, current: &str) -> Option<String> {
        let value = self.undo.pop()?;
        self.redo.push(current.to_owned());
        self.epoch += 1;
        self.selection = None;
        self.table_selection = None;
        self.multi = Default::default();
        Some(value)
    }

    /// 重做最近撤销的内容变化。
    pub fn redo(&mut self, current: &str) -> Option<String> {
        let value = self.redo.pop()?;
        self.undo.push(current.to_owned());
        self.epoch += 1;
        self.selection = None;
        self.table_selection = None;
        self.multi = Default::default();
        Some(value)
    }

    /// 为当前选区切换加粗或斜体，返回对应 Markdown 修改。
    pub fn format_selection(&self, source: &str, bold: bool) -> Option<String> {
        self.inline_command(source, if bold { "bold" } else { "italic" }, None)
    }

    /// 绘制无 Markdown 标记的可编辑文字块；复杂块由只读渲染器保留显示。
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        source: &str,
        size: f32,
        image_base: &str,
    ) -> Option<String> {
        let transaction = self.begin_multi(ui, source);
        let source = transaction.as_deref().unwrap_or(source);
        self.focus_ready = self.focus_leaf.take();
        if let Some((index, range)) = &self.focus_ready {
            let id = egui::Id::unique(("visual-leaf", self.epoch, *index));
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(range.start),
                    egui::text::CCursor::new(range.end),
                )));
            state.store(ui.ctx(), id);
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let mut leaves = model::parse(source);
        let mut changed = None;
        let mut consumed = 0;
        let leaf_count = leaves.len();
        let tables = table::parse(source);
        let mut blocks: Vec<_> = leaves
            .iter()
            .enumerate()
            .map(|(i, leaf)| (leaf.display.start, false, i))
            .chain(
                tables
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.range.start, true, i)),
            )
            .collect();
        blocks.sort_by_key(|(start, _, _)| *start);
        for (position, is_table, index) in blocks {
            let start = position.max(consumed);
            self.static_fragment(ui, &source[consumed..start], image_base);
            if is_table {
                self.render_table(ui, source, &tables[index], index, size, &mut changed);
                consumed = consumed.max(tables[index].range.end);
            } else {
                let leaf = &mut leaves[index];
                self.edit_leaf(ui, source, leaf, index, size, &mut changed);
                consumed = consumed.max(leaf.display.end);
            }
        }
        self.static_fragment(ui, &source[consumed..], image_base);
        let mut tail = Leaf::empty_end(source.len());
        self.edit_leaf(ui, source, &mut tail, leaf_count, size, &mut changed);
        self.finish_multi(ui);
        changed.or(transaction)
    }

    /// 显示图片及暂未提供直接编辑的其他原始片段，完全保留其源码。
    fn static_fragment(&mut self, ui: &mut egui::Ui, source: &str, image_base: &str) {
        let trimmed = source.trim();
        if trimmed.is_empty()
            || trimmed.chars().all(|c| c == '>')
            || ["-", "*", "+"].contains(&trimmed)
        {
            return;
        }
        CommonMarkViewer::new()
            .default_implicit_uri_scheme(image_base)
            .show(ui, &mut self.static_cache, source);
    }

    /// 绘制单个排版后的可编辑叶节点，并记录字符选区和任务勾选变化。
    fn edit_leaf(
        &mut self,
        ui: &mut egui::Ui,
        source: &str,
        leaf: &mut Leaf,
        index: usize,
        size: f32,
        changed: &mut Option<String>,
    ) {
        let mut text = leaf.text.clone();
        let snapshot = leaf.clone();
        let font_size = match leaf.kind {
            Kind::Heading(1) => size * 1.85,
            Kind::Heading(2) => size * 1.5,
            Kind::Heading(_) => size * 1.25,
            Kind::Code(_) => size - 2.0,
            _ => size,
        };
        let block = ui.horizontal_top(|ui| {
            ui.add_space((leaf.list_depth.saturating_sub(1) * 18 + leaf.quote_depth * 16) as f32);
            if let Some((range, mut checked)) = leaf.task.clone() {
                if ui.checkbox(&mut checked, "").changed() {
                    let mut value = source.to_owned();
                    value.replace_range(range, if checked { "[x]" } else { "[ ]" });
                    *changed = Some(value);
                }
            } else if leaf.list_depth > 0 {
                ui.label(RichText::new(list_label(source, leaf)).size(size));
            } else if leaf.quote_depth > 0 {
                ui.colored_label(ui.visuals().weak_text_color(), "▎");
            }
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().max(80.0));
                if let Kind::Code(language) = &leaf.kind {
                    ui.label(RichText::new(language).small().weak());
                }
                let key = multi::NodeKey::Leaf(index);
                let global = self.multi.document.is_some();
                let retained = if global {
                    self.multi.ranges.get(&key).cloned()
                } else {
                    self.selection
                        .as_ref()
                        .filter(|(selected, _)| *selected == index)
                        .map(|(_, range)| range.clone())
                };
                let id = egui::Id::unique(("visual-leaf", self.epoch, index));
                let output = selection::text_edit(
                    ui,
                    &snapshot,
                    &mut text,
                    id,
                    font_size,
                    retained,
                    global,
                    false,
                    egui::Align::LEFT,
                );
                self.register_span(ui, key, &output);
                if output.response.has_focus() && !global {
                    self.table_selection = None;
                    if let Some(cursor) = output.cursor_range {
                        let range = cursor.as_sorted_char_range();
                        self.selection = Some((index, range.start.0..range.end.0));
                    }
                }
                if output.response.changed() {
                    leaf.replace_text(text);
                    let updated = leaf.apply(source);
                    if let Some(cursor) = output.cursor_range {
                        if let Some((target, column)) =
                            caret::after_edit(source, &updated, leaf, index, cursor.primary.index.0)
                        {
                            self.focus_leaf = Some((target, column..column));
                        }
                    }
                    *changed = Some(updated);
                }
            });
        });
        if self
            .jump_to
            .is_some_and(|offset| leaf.display.contains(&offset) || leaf.display.start == offset)
        {
            ui.scroll_to_rect_animation(
                block.response.rect,
                Some(egui::Align::TOP),
                egui::style::ScrollAnimation::none(),
            );
            self.jump_to = None;
            ui.ctx().request_repaint();
        }
        ui.add_space(if matches!(leaf.kind, Kind::Heading(_)) {
            12.0
        } else {
            5.0
        });
    }
}

/// 返回保留原编号的列表标记，非有序列表使用圆点。
fn list_label(source: &str, leaf: &Leaf) -> String {
    let start = source[..leaf.content.start]
        .rfind('\n')
        .map(|i| i + 1)
        .unwrap_or(0);
    let prefix = source[start..leaf.content.start].trim_start_matches([' ', '>']);
    let token = prefix.split_whitespace().next().unwrap_or("");
    if token.ends_with(['.', ')']) && token[..token.len() - 1].parse::<u64>().is_ok() {
        token.into()
    } else {
        "•".into()
    }
}

/// 生成可视化编辑文字的富文本布局，字符位置与源码格式标记无关。
fn layout(leaf: &Leaf, ui: &egui::Ui, size: f32, width: f32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let heading = matches!(leaf.kind, Kind::Heading(_));
    for (character, marks) in leaf.text.chars().zip(&leaf.marks) {
        let mono = marks.code || matches!(leaf.kind, Kind::Code(_));
        let family = if mono {
            FontFamily::Monospace
        } else if marks.bold || heading {
            FontFamily::Name("inkstone-bold".into())
        } else {
            ui.style().text_styles[&egui::TextStyle::Body]
                .family
                .clone()
        };
        let color = if marks.link.is_some() {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().text_color()
        };
        let format = TextFormat {
            font_id: FontId::new(size, family),
            color,
            italics: marks.italic,
            underline: if marks.link.is_some() {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            strikethrough: if marks.strike {
                Stroke::new(1.0, color)
            } else {
                Stroke::NONE
            },
            background: if mono {
                ui.visuals().code_bg_color
            } else {
                Color32::TRANSPARENT
            },
            ..Default::default()
        };
        job.append(&character.to_string(), 0.0, format);
    }
    job
}
