use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Paragraph,
    Heading(usize),
    Code(String),
    Item,
}

#[derive(Clone)]
pub struct Leaf {
    pub kind: Kind,
    pub display: Range<usize>,
    pub content: Range<usize>,
    pub text: String,
    pub marks: Vec<Marks>,
    pub quote_depth: usize,
    pub list_depth: usize,
    pub task: Option<(Range<usize>, bool)>,
    continuation: String,
    end: TagEnd,
    unsupported: bool,
}

impl Leaf {
    /// 按字符范围删除或插入文字，同时精确增删格式数组，不保留已被删去字符的格式位置。
    pub fn edit_range(&mut self, range: Range<usize>, replacement: &str) {
        let mut chars: Vec<_> = self.text.chars().collect();
        let end = range.end.min(chars.len());
        let start = range.start.min(end);
        let inherited = self
            .marks
            .get(start)
            .or_else(|| self.marks.get(start.saturating_sub(1)))
            .cloned()
            .unwrap_or_default();
        self.marks
            .splice(start..end, replacement.chars().map(|_| inherited.clone()));
        chars.splice(start..end, replacement.chars());
        self.text = chars.into_iter().collect();
    }
    /// 为文档结尾提供一个可输入的新段落，首次输入后自然成为普通编辑节点。
    pub fn empty_end(offset: usize) -> Self {
        Self {
            kind: Kind::Paragraph,
            display: offset..offset,
            content: offset..offset,
            text: String::new(),
            marks: Vec::new(),
            quote_depth: 0,
            list_depth: 0,
            task: None,
            continuation: String::new(),
            end: TagEnd::Paragraph,
            unsupported: false,
        }
    }
    /// 创建一个可编辑叶节点；结构标记保留在原始文档中，编辑仅替换内容范围。
    fn new(
        kind: Kind,
        display: Range<usize>,
        end: TagEnd,
        quote_depth: usize,
        list_depth: usize,
    ) -> Self {
        Self {
            kind,
            content: display.end..display.start,
            display,
            text: String::new(),
            marks: Vec::new(),
            quote_depth,
            list_depth,
            task: None,
            continuation: String::new(),
            end,
            unsupported: false,
        }
    }

    /// 扩展包含行内格式标记的源码范围，保证替换时不会遗留半个加粗或链接标记。
    fn include(&mut self, range: Range<usize>) {
        self.content.start = self.content.start.min(range.start);
        self.content.end = self.content.end.max(range.end);
    }

    /// 添加可见字符及格式映射，字符下标与编辑光标一致，避免中文按字节错位。
    fn push(&mut self, text: &str, marks: &Marks, range: Range<usize>) {
        self.include(range);
        self.text.push_str(text);
        self.marks.extend(text.chars().map(|_| marks.clone()));
    }

    /// 根据新旧可见文本的共同前后缀继承插入处格式，同时保留未修改区域的行内样式。
    pub fn replace_text(&mut self, value: String) {
        let before: Vec<_> = self.text.chars().collect();
        let after: Vec<_> = value.chars().collect();
        let prefix = before
            .iter()
            .zip(&after)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = before[prefix..]
            .iter()
            .rev()
            .zip(after[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let inherited = self
            .marks
            .get(prefix.saturating_sub(1))
            .or_else(|| self.marks.get(prefix))
            .cloned()
            .unwrap_or_default();
        let mut marks = self.marks[..prefix].to_vec();
        marks.extend((prefix..after.len() - suffix).map(|_| inherited.clone()));
        marks.extend_from_slice(&self.marks[before.len() - suffix..]);
        self.text = value;
        self.marks = marks;
    }

    /// 对选中文本切换加粗或斜体，不向可视化编辑框暴露 Markdown 标记。
    #[cfg(test)]
    pub fn toggle_mark(&mut self, selection: Range<usize>, bold: bool) {
        let end = selection.end.min(self.marks.len());
        let start = selection.start.min(end);
        if start == end {
            return;
        }
        let active = self.marks[start..end]
            .iter()
            .all(|m| if bold { m.bold } else { m.italic });
        for marks in &mut self.marks[start..end] {
            if bold {
                marks.bold = !active;
            } else {
                marks.italic = !active;
            }
        }
    }

    /// 序列化当前叶节点的可见文字，格式仅作用于非空白文本，保留外围块结构。
    pub fn markdown(&self) -> String {
        if matches!(self.kind, Kind::Code(_)) {
            return self.text.clone();
        }
        super::serialize::encode(self).replace('\n', &format!("\n{}", self.continuation))
    }

    /// 在原始源码副本上替换当前叶节点；未编辑的复杂语法和图片保持原样。
    pub fn apply(&self, source: &str) -> String {
        let mut result = source.to_owned();
        if self.list_depth > 0 && self.text.contains('\n') && !matches!(self.kind, Kind::Code(_)) {
            let start = source[..self.content.start]
                .rfind('\n')
                .map(|i| i + 1)
                .unwrap_or(0);
            let prefix = &source[start..self.content.start];
            let marker_start = prefix
                .find(|c: char| c == '-' || c == '+' || c == '*' || c.is_ascii_digit())
                .unwrap_or(prefix.len());
            let indent = &prefix[..marker_start];
            let number = prefix[marker_start..]
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(['.', ')'])
                .parse::<u64>()
                .ok();
            let mut offset = 0;
            let mut replacement = String::new();
            for (index, line) in self.text.split('\n').enumerate() {
                if index > 0 {
                    let marker = if self.task.is_some() {
                        "- [ ]".into()
                    } else if let Some(number) = number {
                        format!("{}.", number + index as u64)
                    } else {
                        "-".into()
                    };
                    replacement.push_str(&format!("\n{indent}{marker} "));
                }
                let mut part = self.clone();
                let length = line.chars().count();
                part.text = line.to_owned();
                part.marks = self.marks[offset..offset + length].to_vec();
                replacement.push_str(&part.markdown());
                offset += length + 1;
            }
            result.replace_range(self.content.clone(), &replacement);
            return result;
        }
        if let Kind::Code(language) = &self.kind {
            if self.quote_depth == 0 && self.list_depth == 0 {
                let longest = self
                    .text
                    .split(|c| c != '`')
                    .map(str::len)
                    .max()
                    .unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                let newline = if self.text.ends_with('\n') { "" } else { "\n" };
                result.replace_range(
                    self.display.clone(),
                    &format!("{fence}{language}\n{}{newline}{fence}", self.text),
                );
                return result;
            }
        }
        let mut value = self.markdown();
        if self.content.is_empty() && self.content.start == source.len() && !source.is_empty() {
            let separator = if source.ends_with("\n\n") {
                ""
            } else if source.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            value = format!("{separator}{value}");
        }
        result.replace_range(self.content.clone(), &value);
        result
    }
}

/// 完成叶节点，忽略带图片、HTML、数学公式等复杂行内元素的只读片段。
fn finish(current: &mut Option<Leaf>, result: &mut Vec<Leaf>, source: &str) {
    if let Some(mut leaf) = current.take() {
        if leaf.unsupported {
            return;
        }
        if matches!(leaf.kind, Kind::Item) {
            if ["[ ]", "[x]", "[X]"].contains(&leaf.text.trim()) {
                if let Some(position) = source[leaf.display.clone()].find('[') {
                    let start = leaf.display.start + position;
                    leaf.task = Some((start..start + 3, &source[start + 1..start + 2] != " "));
                    leaf.text.clear();
                    leaf.marks.clear();
                }
            }
            if leaf.content.start > leaf.content.end || leaf.text.is_empty() {
                let first = source[leaf.display.clone()]
                    .split('\n')
                    .next()
                    .unwrap_or("");
                let position = leaf.display.start + first.len();
                leaf.content = position..position;
            }
        } else if leaf.content.start > leaf.content.end || leaf.text.is_empty() {
            return;
        }
        let line = source[..leaf.content.start]
            .rfind('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let prefix = &source[line..leaf.content.start];
        // 引用和列表的后续行必须保留容器缩进，普通段落不需要额外前缀。
        if leaf.quote_depth > 0 || leaf.list_depth > 0 {
            let quote = "> ".repeat(leaf.quote_depth);
            let indentation = prefix.chars().count().saturating_sub(quote.len());
            leaf.continuation = format!("{quote}{}", " ".repeat(indentation));
        }
        result.push(leaf);
    }
}

/// 从 Markdown 事件与源码范围生成富文本编辑叶节点；未支持的块留给阅读渲染器。
pub fn parse(source: &str) -> Vec<Leaf> {
    let mut result = Vec::new();
    let mut current: Option<Leaf> = None;
    let mut marks = Marks::default();
    let mut quote_depth = 0;
    let mut list_depth = 0;
    let mut table_depth = 0;
    for (event, range) in Parser::new_ext(source, Options::all()).into_offset_iter() {
        match event {
            Event::Start(Tag::Table(_)) => {
                finish(&mut current, &mut result, source);
                table_depth += 1;
            }
            Event::End(TagEnd::Table) => table_depth -= 1,
            _ if table_depth > 0 => {}
            Event::Start(Tag::BlockQuote(_)) => quote_depth += 1,
            Event::End(TagEnd::BlockQuote(_)) => quote_depth -= 1,
            Event::Start(Tag::List(_)) => {
                if let Some(leaf) = current.as_mut() {
                    leaf.display.end = range.start;
                }
                finish(&mut current, &mut result, source);
                list_depth += 1;
            }
            Event::End(TagEnd::List(_)) => list_depth -= 1,
            Event::Start(
                tag @ (Tag::Paragraph | Tag::Heading { .. } | Tag::CodeBlock(_) | Tag::Item),
            ) => {
                if current
                    .as_ref()
                    .is_some_and(|leaf| matches!(leaf.kind, Kind::Item) && leaf.text.is_empty())
                {
                    current = None;
                }
                finish(&mut current, &mut result, source);
                let kind = match &tag {
                    Tag::Heading { level, .. } => Kind::Heading(*level as usize),
                    Tag::CodeBlock(CodeBlockKind::Fenced(lang)) => Kind::Code(lang.to_string()),
                    Tag::CodeBlock(_) => Kind::Code(String::new()),
                    Tag::Item => Kind::Item,
                    _ => Kind::Paragraph,
                };
                marks = Marks::default();
                current = Some(Leaf::new(
                    kind,
                    range,
                    tag.to_end(),
                    quote_depth,
                    list_depth,
                ));
            }
            Event::End(end) if current.as_ref().is_some_and(|leaf| leaf.end == end) => {
                finish(&mut current, &mut result, source)
            }
            Event::Start(Tag::Strong) => {
                marks.bold = true;
                if let Some(leaf) = &mut current {
                    leaf.include(range);
                }
            }
            Event::End(TagEnd::Strong) => marks.bold = false,
            Event::Start(Tag::Emphasis) => {
                marks.italic = true;
                if let Some(leaf) = &mut current {
                    leaf.include(range);
                }
            }
            Event::End(TagEnd::Emphasis) => marks.italic = false,
            Event::Start(Tag::Strikethrough) => {
                marks.strike = true;
                if let Some(leaf) = &mut current {
                    leaf.include(range);
                }
            }
            Event::End(TagEnd::Strikethrough) => marks.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                marks.link = Some(dest_url.to_string());
                if let Some(leaf) = &mut current {
                    leaf.include(range);
                }
            }
            Event::End(TagEnd::Link) => marks.link = None,
            Event::TaskListMarker(checked) => {
                if let Some(leaf) = &mut current {
                    leaf.task = Some((range, checked));
                }
            }
            Event::Text(text) => {
                if let Some(leaf) = &mut current {
                    leaf.push(&text, &marks, range);
                }
            }
            Event::Code(text) => {
                if let Some(leaf) = &mut current {
                    let mut style = marks.clone();
                    style.code = true;
                    leaf.push(&text, &style, range);
                }
            }
            Event::SoftBreak => {
                if let Some(leaf) = &mut current {
                    leaf.push(" ", &marks, range);
                }
            }
            Event::HardBreak => {
                if let Some(leaf) = &mut current {
                    leaf.push("\n", &marks, range);
                }
            }
            Event::InlineHtml(html) if html.as_ref() == super::serialize::BOUNDARY => {
                if let Some(leaf) = &mut current {
                    leaf.include(range);
                }
            }
            Event::Start(Tag::Image { .. })
            | Event::InlineHtml(_)
            | Event::Html(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_) => {
                if let Some(leaf) = &mut current {
                    leaf.unsupported = true;
                }
            }
            _ => {}
        }
    }
    finish(&mut current, &mut result, source);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 词内斜体以及加粗中的局部斜体都应保持可见文字和对应格式。
    #[test]
    fn nested_marks_roundtrip_without_literal_delimiters() {
        for source in ["你好世界\n", "**你好世界**\n", "**hello**\n"] {
            let mut leaf = parse(source).remove(0);
            leaf.toggle_mark(1..3, false);
            let restored = parse(&leaf.apply(source)).remove(0);
            assert_eq!(restored.text, leaf.text);
            assert!(restored.marks[1..3].iter().all(|marks| marks.italic));
        }
    }

    /// 代码中输入反引号围栏后仍需保留完整代码内容；可视化换行在阅读中也应换行。
    #[test]
    fn code_fences_and_visible_breaks_roundtrip() {
        let source = "```rust\nprintln!(\"hello\");\n```\n";
        let mut leaf = parse(source).remove(0);
        leaf.replace_text("text\n```\nmore\n".into());
        let saved = leaf.apply(source);
        let restored = parse(&saved);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].text, "text\n```\nmore\n");
        let mut paragraph = parse("正文").remove(0);
        paragraph.replace_text("第一行\n第二行".into());
        assert_eq!(parse(&paragraph.apply("正文"))[0].text, "第一行\n第二行");
    }

    /// 中文编辑保留段落行内样式，以及邻近的表格、图片和引用结构。
    #[test]
    fn visual_edit_preserves_other_blocks_and_marks() {
        let source = "# 标题 **重点**\n\n> 第一行\n> 第二行\n\n- 列表 *内容*\n- [ ] 任务\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![图](image.png)\n";
        let mut leaves = parse(source);
        assert_eq!(leaves.len(), 4);
        leaves[0].replace_text("标题 中文重点".into());
        let changed = leaves[0].apply(source);
        assert!(changed.contains("**重点**"));
        assert!(changed.ends_with("![图](image.png)\n"));
        let mut quoted = parse(&changed).remove(1);
        quoted.replace_text("引用第一行\n引用第二行".into());
        let edited = quoted.apply(&changed);
        assert!(edited.contains("> 引用第一行  \n> 引用第二行"));
        assert!(edited.contains("| A | B |"));
    }

    /// 可视化选择按 Unicode 字符切换格式，保存时不能改变可见文字。
    #[test]
    fn selection_formats_visible_characters() {
        let source = "你好世界\n";
        let mut leaf = parse(source).remove(0);
        leaf.toggle_mark(1..3, true);
        let saved = leaf.apply(source);
        assert!(saved.contains("你**好世**界"));
        assert_eq!(parse(&saved)[0].text, "你好世界");
    }
}
