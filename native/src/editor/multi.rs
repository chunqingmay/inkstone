use super::{
    EditorState,
    model::{self, Kind, Leaf, Marks},
    table,
};
use eframe::egui;
use std::{collections::HashMap, ops::Range, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum NodeKey {
    Leaf(usize),
    Cell(usize, usize, usize),
}

impl NodeKey {
    /// 为正文或表格文字生成稳定的原生控件标识。
    pub fn id(self, epoch: u64) -> egui::Id {
        match self {
            Self::Leaf(i) => egui::Id::unique(("visual-leaf", epoch, i)),
            Self::Cell(t, r, c) => egui::Id::unique(("table-cell", epoch, t, r, c)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    pub key: NodeKey,
    pub offset: usize,
}

#[derive(Clone, Copy)]
pub(super) struct DocumentSelection {
    pub anchor: Position,
    pub focus: Position,
    pub entire: bool,
}

pub(super) struct Node {
    pub key: NodeKey,
    pub leaf: Leaf,
}

pub(super) struct Span {
    pub key: NodeKey,
    pub rect: egui::Rect,
    pub clip: egui::Rect,
    pub origin: egui::Pos2,
    pub galley: Arc<egui::Galley>,
    pub cursor: Option<egui::text::CCursorRange>,
}

#[derive(Default)]
pub(super) struct MultiSelection {
    pub document: Option<DocumentSelection>,
    pub ranges: HashMap<NodeKey, Range<usize>>,
    pub spans: Vec<Span>,
    pub drag: Option<Position>,
    pub pending_focus: Option<Position>,
    pub scroll_focus: bool,
}

/// 将正文和可编辑表格单元格合并为按源码顺序排列的文字节点，末尾保留输入位置。
pub(super) fn nodes(source: &str) -> Vec<Node> {
    let mut result: Vec<_> = model::parse(source)
        .into_iter()
        .enumerate()
        .map(|(i, leaf)| Node {
            key: NodeKey::Leaf(i),
            leaf,
        })
        .collect();
    let tail = result.len();
    for (t, table) in table::parse(source).into_iter().enumerate() {
        for (r, row) in table.rows.into_iter().enumerate() {
            for (c, cell) in row.into_iter().enumerate() {
                if let Some(leaf) = cell.leaf {
                    result.push(Node {
                        key: NodeKey::Cell(t, r, c),
                        leaf,
                    });
                }
            }
        }
    }
    result.sort_by_key(|node| node.leaf.display.start);
    result.push(Node {
        key: NodeKey::Leaf(tail),
        leaf: Leaf::empty_end(source.len()),
    });
    result
}

impl DocumentSelection {
    /// 将双向拖选端点转换为文档顺序的节点和字符坐标，并限制在当前文字范围内。
    pub fn bounds(self, nodes: &[Node]) -> Option<(usize, usize, usize, usize)> {
        let a = nodes.iter().position(|n| n.key == self.anchor.key)?;
        let b = nodes.iter().position(|n| n.key == self.focus.key)?;
        let start = (a, self.anchor.offset.min(nodes[a].leaf.marks.len()));
        let end = (b, self.focus.offset.min(nodes[b].leaf.marks.len()));
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        Some((start.0, start.1, end.0, end.1))
    }
}

impl EditorState {
    /// 提取全局选区覆盖的节点及各自字符范围，供复制、格式和删除共享。
    pub(super) fn selected_nodes(&self, source: &str) -> Vec<(Node, Range<usize>)> {
        if self.multi.document.is_none() {
            return Vec::new();
        }
        let all = nodes(source);
        let Some((a, start, b, end)) = self.multi.document.and_then(|s| s.bounds(&all)) else {
            return Vec::new();
        };
        all.into_iter()
            .enumerate()
            .filter_map(|(i, node)| {
                if i < a || i > b {
                    return None;
                }
                let range = if i == a { start } else { 0 }..if i == b {
                    end
                } else {
                    node.leaf.marks.len()
                };
                Some((node, range))
            })
            .collect()
    }

    /// 按段落换行、表格同行制表符的顺序复制可见文字，正反向选区结果一致。
    pub(super) fn multi_text(&self, source: &str) -> String {
        let mut text = String::new();
        let mut previous = None;
        for (node, range) in self.selected_nodes(source) {
            if let Some(key) = previous {
                text.push(match (key, node.key) {
                    (NodeKey::Cell(t, r, _), NodeKey::Cell(t2, r2, _)) if t == t2 && r == r2 => {
                        '\t'
                    }
                    _ => '\n',
                });
            }
            text.extend(node.leaf.text.chars().skip(range.start).take(range.len()));
            previous = Some(node.key);
        }
        text
    }

    /// 替换跨段落选区并合并首尾剩余文字；含表格时只改选中的单元格文字，保留网格。
    pub(super) fn replace_multi(&self, source: &str, replacement: &str) -> Option<String> {
        let selected = self.selected_nodes(source);
        let (first, range) = selected.first()?;
        if self.multi.document?.entire {
            let mut leaf = Leaf::empty_end(0);
            leaf.edit_range(0..0, replacement);
            return Some(leaf.markdown());
        }
        if selected.len() == 1 {
            let mut leaf = first.leaf.clone();
            let replacement = if matches!(first.key, NodeKey::Cell(..)) {
                replacement.replace(['\r', '\n'], " ")
            } else {
                replacement.to_owned()
            };
            leaf.edit_range(range.clone(), &replacement);
            return Some(apply_node(source, first.key, &leaf));
        }
        if selected
            .iter()
            .any(|(n, _)| matches!(n.key, NodeKey::Cell(..)))
        {
            let mut value = source.to_owned();
            for (i, (node, range)) in selected.iter().enumerate().rev() {
                let mut leaf = node.leaf.clone();
                let inserted = if i == 0 { replacement } else { "" };
                let inserted = if matches!(node.key, NodeKey::Cell(..)) {
                    inserted.replace(['\r', '\n'], " ")
                } else {
                    inserted.to_owned()
                };
                leaf.edit_range(range.clone(), &inserted);
                value = apply_node(&value, node.key, &leaf);
            }
            return Some(value);
        }
        let (last, last_range) = selected.last()?;
        let mut merged = first.leaf.clone();
        merged.edit_range(range.start..merged.marks.len(), replacement);
        merged
            .text
            .extend(last.leaf.text.chars().skip(last_range.end));
        merged
            .marks
            .extend_from_slice(&last.leaf.marks[last_range.end..]);
        let end = last.leaf.display.end;
        if merged.text.is_empty() {
            let start = if first.leaf.list_depth > 0 || first.leaf.quote_depth > 0 {
                source[..first.leaf.display.start]
                    .rfind('\n')
                    .map_or(0, |i| i + 1)
            } else {
                first.leaf.display.start
            };
            return Some(format!("{}{}", &source[..start], &source[end..]));
        }
        let mut value = merged.apply(&source[..first.leaf.display.end]);
        if matches!(merged.kind, Kind::Code(_)) && !value.ends_with('\n') {
            value.push('\n');
        }
        value.push_str(&source[end..]);
        Some(value)
    }

    /// 在替换后重新定位插入点，处理空行或列表换行把一个文本框拆成多个节点的情况。
    pub(super) fn replacement_caret(
        &self,
        source: &str,
        updated: &str,
        replacement: &str,
    ) -> Option<Position> {
        let selected = self.selected_nodes(source);
        let (first, range) = selected.first()?;
        let all = nodes(updated);
        if self.multi.document?.entire {
            let last = all
                .iter()
                .rev()
                .find(|n| !n.leaf.display.is_empty())
                .or_else(|| all.first())?;
            return Some(Position {
                key: last.key,
                offset: last.leaf.marks.len(),
            });
        }
        if matches!(first.key, NodeKey::Cell(..)) {
            return Some(Position {
                key: first.key,
                offset: range.start + replacement.chars().count(),
            });
        }
        let (last, last_range) = if selected
            .iter()
            .any(|(n, _)| matches!(n.key, NodeKey::Cell(..)))
        {
            (first, range)
        } else {
            let (last, r) = selected.last()?;
            (last, r)
        };
        let suffix = last.leaf.marks.len() - last_range.end;
        let end = if last.key == first.key {
            let mut edited = first.leaf.clone();
            edited.edit_range(range.clone(), replacement);
            first.leaf.display.end as isize + edited.apply(source).len() as isize
                - source.len() as isize
        } else {
            updated.len() as isize - (source.len() - last.leaf.display.end) as isize
        };
        let target = all
            .iter()
            .rev()
            .find(|n| n.leaf.display.start < end.max(0) as usize && !n.leaf.display.is_empty())
            .or_else(|| {
                all.iter()
                    .find(|n| n.leaf.display.start >= first.leaf.display.start)
            })?;
        Some(Position {
            key: target.key,
            offset: target.leaf.marks.len().saturating_sub(suffix),
        })
    }

    /// 源码发生实际修改后清除失效的可视化坐标，保留当前源码输入控件及其光标。
    pub fn clear_visual_selection(&mut self) {
        self.selection = None;
        self.table_selection = None;
        self.focus_leaf = None;
        self.focus_ready = None;
        self.multi = Default::default();
    }

    /// 段落样式拆分文字块后按可见字符重新映射选区，避免后续命令落到错误段落。
    pub fn remap_block_selection(&mut self, before: &str, after: &str) {
        self.remap_block_positions(before, after, false);
    }

    /// 恢复正文时剔除被转换代码块的终止换行计数，避免选区多覆盖后文一个字符。
    pub fn remap_body_selection(&mut self, before: &str, after: &str) {
        self.remap_block_positions(before, after, true);
    }

    /// 按当前选择重建段落变换后的逻辑端点，仅正文恢复需要修正代码终止换行。
    fn remap_block_positions(&mut self, before: &str, after: &str, normal_body: bool) {
        let mut old = nodes(before);
        let selection = self.multi.document.or_else(|| {
            self.selection.as_ref().map(|(i, r)| DocumentSelection {
                anchor: Position {
                    key: NodeKey::Leaf(*i),
                    offset: r.start,
                },
                focus: Position {
                    key: NodeKey::Leaf(*i),
                    offset: r.end,
                },
                entire: false,
            })
        });
        let Some(mut selection) = selection else {
            return;
        };
        if normal_body {
            if let Some((first, start, last, end)) = selection.bounds(&old) {
                for (index, node) in old.iter_mut().enumerate().take(last + 1).skip(first) {
                    let range = if index == first { start } else { 0 }..if index == last {
                        end
                    } else {
                        node.leaf.marks.len()
                    };
                    if range.is_empty()
                        && !node.leaf.text.is_empty()
                        && selection.anchor != selection.focus
                    {
                        continue;
                    }
                    if matches!(node.leaf.kind, Kind::Code(_)) {
                        let (normalized, _) = body_code_text(&node.leaf, None);
                        for position in [&mut selection.anchor, &mut selection.focus] {
                            if position.key == node.key {
                                if let (_, Some(offset)) =
                                    body_code_text(&node.leaf, Some(position.offset))
                                {
                                    position.offset = offset.min(normalized.chars().count());
                                }
                            }
                        }
                        node.leaf
                            .marks
                            .resize(normalized.chars().count(), Default::default());
                        node.leaf.text = normalized;
                    }
                }
            }
        }
        let updated = nodes(after);
        let anchor = map_position(&old, &updated, selection.anchor);
        let focus = map_position(&old, &updated, selection.focus);
        self.epoch += 1;
        self.selection = None;
        self.table_selection = None;
        self.multi.document = Some(DocumentSelection {
            anchor,
            focus,
            entire: selection.entire,
        });
        self.multi.pending_focus = Some(focus);
    }

    /// 对全部选中文字统一切换格式；混合格式选区第一次统一开启，第二次统一关闭。
    pub(super) fn format_multi(
        &self,
        source: &str,
        format: &str,
        url: Option<&str>,
    ) -> Option<String> {
        let selected = self.selected_nodes(source);
        let active = self.multi_format_active(source, format);
        let mut value = source.to_owned();
        let mut edited = false;
        for (node, range) in selected.into_iter().rev() {
            if range.is_empty() || matches!(node.leaf.kind, Kind::Code(_)) {
                continue;
            }
            let mut leaf = node.leaf;
            for m in &mut leaf.marks[range] {
                match format {
                    "bold" => m.bold = !active,
                    "italic" => m.italic = !active,
                    "strike" => m.strike = !active,
                    "code" => m.code = !active,
                    "link" => m.link = url.map(str::to_owned),
                    _ => return None,
                }
            }
            if !super::serialize::equivalent(&leaf, &super::serialize::encode(&leaf)) {
                return None;
            }
            value = apply_node(&value, node.key, &leaf);
            edited = true;
        }
        edited.then_some(value)
    }

    /// 只有所有被选中的可格式化字符都具有指定样式时，功能区才显示该样式已开启。
    pub(super) fn multi_format_active(&self, source: &str, format: &str) -> bool {
        let marks: Vec<_> = self
            .selected_nodes(source)
            .into_iter()
            .filter(|(n, _)| !matches!(n.leaf.kind, Kind::Code(_)))
            .flat_map(|(n, r)| {
                n.leaf
                    .text
                    .chars()
                    .zip(n.leaf.marks)
                    .skip(r.start)
                    .take(r.len())
                    .filter(|(ch, _)| !ch.is_whitespace())
                    .map(|(_, m)| m)
                    .collect::<Vec<_>>()
            })
            .collect();
        !marks.is_empty() && marks.iter().all(|m| mark_active(m, format))
    }

    /// 将跨段落的段落样式操作按源码逆序执行，避免前一次替换使后续坐标错位。
    pub(super) fn block_multi(&self, source: &str, format: &str) -> Option<String> {
        let mut value = source.to_owned();
        let mut edited = false;
        for (node, range) in self.selected_nodes(source).into_iter().rev() {
            if range.is_empty()
                && !node.leaf.text.is_empty()
                && self
                    .multi
                    .document
                    .is_some_and(|selection| selection.anchor != selection.focus)
            {
                continue;
            }
            if let NodeKey::Leaf(index) = node.key {
                if node.leaf.display.is_empty() {
                    continue;
                }
                let single = EditorState {
                    selection: Some((index, 0..0)),
                    ..Default::default()
                };
                value = single.set_block_kind(&value, format)?;
                edited = true;
            }
        }
        edited.then_some(value)
    }

    /// 修改后清除全局范围并重新定位插入点，旧文本框撤销状态不再恢复被删除的文字。
    pub(super) fn collapse_multi(&mut self, source: &str) {
        let position = self.selected_nodes(source).first().map(|(n, r)| Position {
            key: n.key,
            offset: r.start,
        });
        let Some(selection) = self.multi.document.take() else {
            return;
        };
        let position = position.unwrap_or(selection.anchor);
        self.multi.ranges.clear();
        self.multi.drag = None;
        self.epoch += 1;
        self.set_caret(position);
    }

    /// 保存一个全局操作后的原生光标位置，供下一次绘制恢复键盘和输入法焦点。
    pub(super) fn set_caret(&mut self, position: Position) {
        self.selection = None;
        self.table_selection = None;
        match position.key {
            NodeKey::Leaf(i) => self.selection = Some((i, position.offset..position.offset)),
            NodeKey::Cell(t, r, c) => {
                self.table_selection = Some((t, r, c, position.offset..position.offset))
            }
        }
        self.multi.pending_focus = Some(position);
    }
}

/// 依据正文实际解析结果计算代码块的逻辑文字和光标，代码空行变段间结构后不重复计数。
fn body_code_text(leaf: &Leaf, position: Option<usize>) -> (String, Option<usize>) {
    let mut body = leaf.clone();
    body.kind = Kind::Paragraph;
    if body.text.ends_with('\n') {
        body.text.pop();
        body.marks.pop();
    }
    let mut marker = "\u{e000}".to_owned();
    while body.text.contains(&marker) {
        marker.push('\u{e001}');
    }
    if let Some(position) = position {
        let position = position.min(body.marks.len());
        body.edit_range(position..position, &marker);
    }
    let text = model::parse(&super::serialize::encode(&body))
        .into_iter()
        .map(|leaf| leaf.text)
        .collect::<Vec<_>>()
        .join("\n");
    let offset = position.and_then(|_| {
        text.find(&marker)
            .map(|index| text[..index].chars().count())
    });
    (
        if position.is_some() {
            text.replacen(&marker, "", 1)
        } else {
            text
        },
        offset,
    )
}

/// 将已修改节点写回原始位置；从后向前调用时字节范围不会被其他节点的修改影响。
fn apply_node(source: &str, key: NodeKey, leaf: &Leaf) -> String {
    match key {
        NodeKey::Leaf(_) => leaf.apply(source),
        NodeKey::Cell(t, r, c) => table::parse(source)[t].apply_cell(source, r, c, leaf),
    }
}

/// 返回一个字符的行内格式状态。
fn mark_active(mark: &Marks, format: &str) -> bool {
    match format {
        "bold" => mark.bold,
        "italic" => mark.italic,
        "strike" => mark.strike,
        "code" => mark.code,
        _ => false,
    }
}

/// 使用段间换行参与计数的逻辑字符位置映射样式变换前后的端点。
fn map_position(before: &[Node], after: &[Node], position: Position) -> Position {
    let mut offset = before
        .iter()
        .find(|node| node.key == position.key)
        .map_or(position.offset, |node| {
            position.offset.min(node.leaf.marks.len())
        });
    for node in before {
        if node.key == position.key {
            break;
        }
        offset += node.leaf.marks.len() + 1;
    }
    for node in after {
        if offset <= node.leaf.marks.len() {
            return Position {
                key: node.key,
                offset,
            };
        }
        offset = offset.saturating_sub(node.leaf.marks.len() + 1);
    }
    Position {
        key: after.last().unwrap().key,
        offset: 0,
    }
}
