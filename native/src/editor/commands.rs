use super::{
    EditorState,
    model::{self, Kind},
    table,
};

impl EditorState {
    /// 返回选区的活动格式供功能区显示按下状态，空光标使用附近字符的格式。
    pub fn format_active(&self, source: &str, format: &str) -> bool {
        if self.multi.document.is_some() {
            return self.multi_format_active(source, format);
        }
        let pair = if let Some((t, r, c, range)) = &self.table_selection {
            table::parse(source)
                .get(*t)
                .and_then(|table| table.rows.get(*r))
                .and_then(|row| row.get(*c))
                .and_then(|cell| cell.leaf.clone())
                .map(|leaf| (leaf, range.clone()))
        } else if let Some((index, range)) = &self.selection {
            model::parse(source)
                .into_iter()
                .nth(*index)
                .map(|leaf| (leaf, range.clone()))
        } else {
            None
        };
        let Some((leaf, range)) = pair else {
            return false;
        };
        let end = range.end.min(leaf.marks.len());
        let start = if range.is_empty() {
            end.saturating_sub(1)
        } else {
            range.start.min(end)
        };
        active_marks(&leaf, start..end, format)
    }
    /// 将一级列表、引用或普通文字块切换样式，保留行内格式，支持从列表恢复正文。
    pub fn set_block_kind(&self, source: &str, format: &str) -> Option<String> {
        if self.multi.document.is_some() {
            return self.block_multi(source, format);
        }
        let (index, _) = self.selection.as_ref()?;
        let mut leaf = model::parse(source).into_iter().nth(*index)?;
        if leaf.quote_depth > 1 || leaf.list_depth > 1 {
            return None;
        }
        if format == "p" {
            return Some(normal_body(source, leaf));
        }
        if matches!(leaf.kind, Kind::Code(_)) {
            leaf.kind = Kind::Paragraph;
        }
        let text = leaf.markdown();
        let body = match format {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => format!(
                "{} {}\n",
                "#".repeat(format[1..].parse().ok()?),
                text.replace('\n', " ")
            ),
            "list" | "ordered" | "task" => text
                .lines()
                .enumerate()
                .map(|(i, line)| {
                    let marker = match format {
                        "ordered" => format!("{}.", i + 1),
                        "task" => "- [ ]".into(),
                        _ => "-".into(),
                    };
                    format!("{marker} {}\n", line.trim_end())
                })
                .collect(),
            "quote" => format!("> {}\n", text.replace('\n', "\n> ")),
            "code" => {
                let longest = leaf
                    .text
                    .split(|c| c != '`')
                    .map(str::len)
                    .max()
                    .unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                format!("{fence}\n{}\n{fence}\n", leaf.text.trim_end_matches('\n'))
            }
            _ => format!("{text}\n"),
        };
        let mut range = leaf.display;
        if leaf.list_depth > 0 || leaf.quote_depth > 0 {
            range.start = source[..range.start]
                .rfind('\n')
                .map(|p| p + 1)
                .unwrap_or(0);
        }
        let mut value = source.to_owned();
        value.replace_range(range, &body);
        Some(value)
    }

    /// 切换选中正文或表格单元格的行内格式，选区的字符位置保持不变。
    pub fn inline_command(&self, source: &str, format: &str, url: Option<&str>) -> Option<String> {
        if self.multi.document.is_some() {
            return self.format_multi(source, format, url);
        }
        let (mut leaf, range, table_context) = if let Some((t, r, c, range)) = &self.table_selection
        {
            let tables = table::parse(source);
            let leaf = tables.get(*t)?.rows.get(*r)?.get(*c)?.leaf.clone()?;
            (leaf, range.clone(), Some((*t, *r, *c)))
        } else {
            let (index, range) = self.selection.as_ref()?;
            (
                model::parse(source).into_iter().nth(*index)?,
                range.clone(),
                None,
            )
        };
        if range.is_empty() || matches!(leaf.kind, Kind::Code(_)) {
            return None;
        }
        let end = range.end.min(leaf.marks.len());
        let start = range.start.min(end);
        let active = active_marks(&leaf, start..end, format);
        for marks in &mut leaf.marks[start..end] {
            match format {
                "bold" => marks.bold = !active,
                "italic" => marks.italic = !active,
                "strike" => marks.strike = !active,
                "code" => marks.code = !active,
                "link" => marks.link = url.map(str::to_owned),
                _ => return None,
            }
        }
        if !super::serialize::equivalent(&leaf, &super::serialize::encode(&leaf)) {
            return None;
        }
        if let Some((t, r, c)) = table_context {
            Some(table::parse(source)[t].apply_cell(source, r, c, &leaf))
        } else {
            Some(leaf.apply(source))
        }
    }

    /// 在当前选中块之后插入标准 Markdown；没有选区时追加到文档末尾。
    pub fn insert_block(&self, source: &str, block: &str) -> String {
        let position = self
            .selected_nodes(source)
            .last()
            .map(|(n, _)| match n.key {
                super::multi::NodeKey::Cell(t, _, _) => table::parse(source)[t].range.end,
                _ => n.leaf.display.end,
            })
            .or_else(|| {
                self.table_selection
                    .as_ref()
                    .and_then(|(i, _, _, _)| table::parse(source).get(*i).map(|t| t.range.end))
                    .or_else(|| {
                        self.selection.as_ref().and_then(|(i, _)| {
                            model::parse(source).get(*i).map(|leaf| leaf.display.end)
                        })
                    })
            })
            .unwrap_or(source.len());
        let mut value = source.to_owned();
        value.insert_str(position, &format!("\n\n{}\n\n", block.trim()));
        value
    }

    /// 对当前选中的表格执行行列结构或对齐修改，增删行列后映射原选区至新的单元格坐标。
    pub fn table_command(&mut self, source: &str, action: &str) -> Option<String> {
        let (t, r, c, range) = self.table_selection.clone()?;
        let tables = table::parse(source);
        let table = tables.get(t)?;
        let value = table.operate(source, r, c, action)?;
        let mut row = r;
        let mut column = c;
        let mut selection = range;
        match action {
            "row-before" if r > 0 => row += 1,
            "row-delete" => {
                row = row.min(table.rows.len().saturating_sub(2));
                selection = 0..0;
            }
            "column-before" => column += 1,
            "column-delete" => {
                column = column.min(table.alignment.len().saturating_sub(2));
                selection = 0..0;
            }
            _ => {}
        }
        self.table_selection = Some((t, row, column, selection));
        self.epoch += 1;
        Some(value)
    }
}

/// 恢复普通正文并隔离前后段落，防止列表懒续行和旧引用前缀重新吸收文字。
fn normal_body(source: &str, mut leaf: super::model::Leaf) -> String {
    if matches!(leaf.kind, Kind::Paragraph) && leaf.list_depth == 0 && leaf.quote_depth == 0 {
        return source.to_owned();
    }
    if matches!(leaf.kind, Kind::Code(_)) && leaf.text.ends_with('\n') {
        leaf.text.pop();
        leaf.marks.pop();
    }
    leaf.kind = Kind::Paragraph;
    let mut body = format!("{}\n", super::serialize::encode(&leaf));
    let mut range = leaf.display.clone();
    if leaf.list_depth > 0 || leaf.quote_depth > 0 {
        range.start = source[..range.start].rfind('\n').map_or(0, |p| p + 1);
    }
    let before = &source[..range.start];
    let after = &source[range.end..];
    if !before.is_empty() && !before.ends_with("\n\n") {
        body.insert_str(0, if before.ends_with('\n') { "\n" } else { "\n\n" });
    }
    if !after.is_empty() && !after.starts_with('\n') {
        body.push('\n');
    }
    let mut value = source.to_owned();
    value.replace_range(range, &body);
    value
}

/// 空白和硬换行不承载可见强调样式，活动状态只由选区内的非空白字符决定。
fn active_marks(leaf: &super::model::Leaf, range: std::ops::Range<usize>, format: &str) -> bool {
    let flags: Vec<_> = leaf
        .text
        .chars()
        .zip(&leaf.marks)
        .skip(range.start)
        .take(range.len())
        .filter(|(ch, _)| !ch.is_whitespace())
        .map(|(_, m)| match format {
            "bold" => m.bold,
            "italic" => m.italic,
            "strike" => m.strike,
            "code" => m.code,
            _ => false,
        })
        .collect();
    !flags.is_empty() && flags.into_iter().all(|active| active)
}
