use super::{
    EditorState,
    model::{self, Leaf},
    selection,
};
use eframe::egui;
use pulldown_cmark::{Alignment, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub(super) struct Cell {
    pub range: Range<usize>,
    pub leaf: Option<Leaf>,
}
pub(super) struct Table {
    pub range: Range<usize>,
    pub rows: Vec<Vec<Cell>>,
    pub alignment: Vec<Alignment>,
}

/// 从单元格的原始范围构造行内编辑模型，空单元格也能获得光标。
fn cell(source: &str, range: Range<usize>) -> Cell {
    let raw = &source[range.clone()];
    let mut leaf = if raw.trim().is_empty() {
        Some(Leaf::empty_end(0))
    } else {
        model::parse(raw).into_iter().next()
    };
    if let Some(leaf) = &mut leaf {
        leaf.content.start += range.start;
        leaf.content.end += range.start;
        leaf.display = range.clone();
    }
    Cell { range, leaf }
}

/// 解析表头、行列和对齐方式，保留每个单元格的源码范围以局部更新。
pub(super) fn parse(source: &str) -> Vec<Table> {
    let mut tables = Vec::new();
    let mut current: Option<Table> = None;
    for (event, range) in Parser::new_ext(source, Options::all()).into_offset_iter() {
        match event {
            Event::Start(Tag::Table(alignment)) => {
                current = Some(Table {
                    range,
                    rows: Vec::new(),
                    alignment,
                })
            }
            Event::Start(Tag::TableHead | Tag::TableRow) => {
                if let Some(table) = &mut current {
                    table.rows.push(Vec::new());
                }
            }
            Event::Start(Tag::TableCell) => {
                if let Some(row) = current.as_mut().and_then(|table| table.rows.last_mut()) {
                    row.push(cell(source, range));
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(table) = current.take() {
                    tables.push(table);
                }
            }
            _ => {}
        }
    }
    tables
}

/// 转义尚未转义的竖线，保证单元格输入不会意外增加表格列数。
fn escape_pipes(value: &str) -> String {
    let mut result = String::new();
    let mut escaped = false;
    for character in value.chars() {
        if character == '|' && !escaped {
            result.push('\\');
        }
        result.push(character);
        escaped = character == '\\' && !escaped;
    }
    result
}

impl Table {
    /// 仅替换一个单元格的行内 Markdown，其他行列的源码保持原样。
    pub(super) fn apply_cell(
        &self,
        source: &str,
        row: usize,
        column: usize,
        leaf: &Leaf,
    ) -> String {
        let mut value = source.to_owned();
        let cell = &self.rows[row][column];
        value.replace_range(
            cell.range.clone(),
            &format!(" {} ", escape_pipes(&leaf.markdown())),
        );
        value
    }

    /// 增删行列或修改对齐后重新生成表格，未修改单元格继续使用原始行内标记。
    pub(super) fn operate(
        &self,
        source: &str,
        row: usize,
        column: usize,
        action: &str,
    ) -> Option<String> {
        self.rows.get(row)?.get(column)?;
        let mut rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| source[cell.range.clone()].trim().to_owned())
                    .collect()
            })
            .collect();
        let mut alignment = self.alignment.clone();
        let width = alignment.len();
        match action {
            "row-before" => rows.insert(row.max(1), vec![String::new(); width]),
            "row-after" => rows.insert((row + 1).min(rows.len()), vec![String::new(); width]),
            "row-delete" if row > 0 => {
                rows.remove(row);
            }
            "column-before" | "column-after" => {
                let position = (column + usize::from(action == "column-after")).min(width);
                for row in &mut rows {
                    row.insert(position, String::new());
                }
                alignment.insert(position, Alignment::None);
            }
            "column-delete" if width > 1 => {
                for row in &mut rows {
                    row.remove(column);
                }
                alignment.remove(column);
            }
            "left" => alignment[column] = Alignment::Left,
            "center" => alignment[column] = Alignment::Center,
            "right" => alignment[column] = Alignment::Right,
            _ => return None,
        }
        let separator: Vec<_> = alignment
            .iter()
            .map(|align| match align {
                Alignment::Left => ":---",
                Alignment::Center => ":---:",
                Alignment::Right => "---:",
                Alignment::None => "---",
            })
            .collect();
        let mut markdown = String::new();
        for (index, row) in rows.iter().enumerate() {
            markdown.push_str(&format!("| {} |\n", row.join(" | ")));
            if index == 0 {
                markdown.push_str(&format!("| {} |\n", separator.join(" | ")));
            }
        }
        let mut value = source.to_owned();
        let start = source[..self.range.start]
            .rfind('\n')
            .map(|p| p + 1)
            .unwrap_or(0);
        let prefix = &source[start..self.range.start];
        if !prefix.chars().all(|c| c.is_whitespace() || c == '>') {
            return None;
        }
        if !prefix.is_empty() {
            markdown = format!(
                "{}\n",
                markdown
                    .lines()
                    .collect::<Vec<_>>()
                    .join(&format!("\n{prefix}"))
            );
        }
        value.replace_range(self.range.clone(), &markdown);
        Some(value)
    }
}

impl EditorState {
    /// 将表格绘制为可直接输入的网格；表头加粗、选区失焦保留，单元格内容共享正文格式操作。
    pub(super) fn render_table(
        &mut self,
        ui: &mut egui::Ui,
        source: &str,
        table: &Table,
        index: usize,
        size: f32,
        changed: &mut Option<String>,
    ) {
        let width = ((ui.available_width() - 32.0) / table.alignment.len().max(1) as f32)
            .clamp(100.0, 320.0);
        egui::Grid::new(("editable-table", self.epoch, index))
            .striped(true)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                for (row_index, row) in table.rows.iter().enumerate() {
                    for (column, cell) in row.iter().enumerate() {
                        ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                            if let Some(mut leaf) = cell.leaf.clone() {
                                let mut shown = leaf.clone();
                                if row_index == 0 {
                                    for marks in &mut shown.marks {
                                        marks.bold = true;
                                    }
                                }
                                let mut text = leaf.text.clone();
                                let key = super::multi::NodeKey::Cell(index, row_index, column);
                                let global = self.multi.document.is_some();
                                let retained = if global {
                                    self.multi.ranges.get(&key).cloned()
                                } else {
                                    self.table_selection
                                        .as_ref()
                                        .filter(|(t, r, c, _)| {
                                            (*t, *r, *c) == (index, row_index, column)
                                        })
                                        .map(|(_, _, _, range)| range.clone())
                                };
                                let output = selection::text_edit(
                                    ui,
                                    &shown,
                                    &mut text,
                                    egui::Id::unique((
                                        "table-cell",
                                        self.epoch,
                                        index,
                                        row_index,
                                        column,
                                    )),
                                    size,
                                    retained,
                                    global,
                                    true,
                                    match table.alignment[column] {
                                        Alignment::Center => egui::Align::Center,
                                        Alignment::Right => egui::Align::RIGHT,
                                        _ => egui::Align::LEFT,
                                    },
                                );
                                self.register_span(ui, key, &output);
                                if output.response.has_focus() && !global {
                                    self.selection = None;
                                    if let Some(cursor) = output.cursor_range {
                                        let range = cursor.as_sorted_char_range();
                                        self.table_selection = Some((
                                            index,
                                            row_index,
                                            column,
                                            range.start.0..range.end.0,
                                        ));
                                    }
                                }
                                if output.response.changed() {
                                    leaf.replace_text(text.replace(['\r', '\n'], " "));
                                    *changed =
                                        Some(table.apply_cell(source, row_index, column, &leaf));
                                }
                            } else {
                                self.static_fragment(ui, &source[cell.range.clone()], "file:///");
                            }
                        });
                    }
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
    }
}
