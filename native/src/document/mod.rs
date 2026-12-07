use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};
mod file_io;
#[cfg(test)]
mod image_tests;
mod paths;
#[cfg(test)]
mod persistence_tests;

pub struct Heading {
    pub title: String,
    pub level: usize,
    pub id: String,
    pub source_start: usize,
}

pub struct Document {
    pub path: Option<PathBuf>,
    pub source: String,
    pub rendered: String,
    pub headings: Vec<Heading>,
    saved_source: String,
    original_bytes: Option<Vec<u8>>,
    has_bom: bool,
    crlf: bool,
}

impl Document {
    /// 严格读取 UTF-8 文件并移除可选 BOM；读取失败不覆盖当前文档。
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("无法打开 {}：{e}", path.display()))?;
        let source = String::from_utf8(bytes.clone())
            .map_err(|_| "文档不是 UTF-8 编码，请转换后打开。".to_owned())?;
        let mut document = Self::parse(
            Some(path.to_path_buf()),
            source
                .strip_prefix('\u{feff}')
                .unwrap_or(&source)
                .replace("\r\n", "\n"),
        );
        document.has_bom = source.starts_with('\u{feff}');
        document.crlf = source.contains("\r\n");
        document.original_bytes = Some(bytes);
        Ok(document)
    }

    /// 使用 Markdown 语法树收集标题并为大纲注入稳定锚点，忽略代码块内伪标题。
    pub fn parse(path: Option<PathBuf>, source: String) -> Self {
        let mut headings = Vec::new();
        let mut replacements = Vec::new();
        let mut current: Option<(usize, String, std::ops::Range<usize>)> = None;
        for (event, range) in Parser::new_ext(&source, Options::all()).into_offset_iter() {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    current = Some((level as usize, String::new(), range))
                }
                Event::Text(text) | Event::Code(text) => {
                    if let Some((_, title, _)) = current.as_mut() {
                        title.push_str(&text);
                    }
                }
                Event::End(TagEnd::Heading(_)) => {
                    if let Some((level, title, range)) = current.take() {
                        let id = format!("inkstone-heading-{}", headings.len());
                        let original = source[range.clone()].trim_end();
                        let inline = if original.starts_with('#') {
                            let content = original.trim_start_matches('#').trim();
                            let without_hashes = content.trim_end_matches('#');
                            if without_hashes.is_empty()
                                || without_hashes
                                    .chars()
                                    .last()
                                    .is_some_and(char::is_whitespace)
                            {
                                without_hashes.trim_end()
                            } else {
                                content
                            }
                        } else {
                            original
                                .rsplit_once('\n')
                                .map(|(body, _)| body.trim())
                                .unwrap_or(original)
                        };
                        let inline = inline
                            .rsplit_once(" {#")
                            .map(|(body, _)| body)
                            .unwrap_or(inline);
                        replacements.push((
                            range.clone(),
                            format!("{} {} {{#{}}}\n", "#".repeat(level), inline, id),
                        ));
                        headings.push(Heading {
                            title,
                            level,
                            id,
                            source_start: range.start,
                        });
                    }
                }
                _ => {}
            }
        }
        let mut rendered = source.clone();
        for (range, replacement) in replacements.into_iter().rev() {
            rendered.replace_range(range, &replacement);
        }
        Self {
            path,
            saved_source: source.clone(),
            source,
            rendered,
            headings,
            original_bytes: None,
            has_bom: false,
            crlf: false,
        }
    }

    /// 判断编辑缓冲区是否偏离上次保存内容；切换预览不会清除修改状态。
    pub fn is_dirty(&self) -> bool {
        self.source != self.saved_source
    }

    /// 更新预览和大纲，仅生成显示副本，不把内部导航锚点写入源码。
    pub fn refresh_preview(&mut self) {
        let parsed = Self::parse(self.path.clone(), self.source.clone());
        self.rendered = parsed.rendered;
        self.headings = parsed.headings;
    }

    /// 按原始换行和 BOM 保存源码；仅在另存为对话框确认后允许覆盖另一目标。
    pub fn save_to(&mut self, path: &Path, save_as: bool) -> Result<(), String> {
        let same_file = self.path.as_deref() == Some(path);
        if same_file && !self.is_dirty() {
            return Ok(());
        }
        let other_snapshot;
        let expected = if same_file {
            self.original_bytes.as_deref()
        } else if save_as {
            other_snapshot = match std::fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(format!("无法读取另存为目标：{error}")),
            };
            other_snapshot.as_deref()
        } else {
            None
        };
        let mut content = self.source.replace("\r\n", "\n");
        if self.crlf {
            content = content.replace('\n', "\r\n");
        }
        let mut bytes = if self.has_bom {
            vec![0xef, 0xbb, 0xbf]
        } else {
            Vec::new()
        };
        bytes.extend_from_slice(content.as_bytes());
        file_io::write_atomic(path, &bytes, expected)?;
        self.path = Some(path.to_path_buf());
        self.original_bytes = Some(bytes);
        self.saved_source = self.source.clone();
        Ok(())
    }

    /// 返回标题栏使用的文件名。
    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "未命名.md".into())
    }

    /// 构造图片基地址，保证相对图片从文档目录读取。
    pub fn image_base(&self) -> String {
        let dir = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .unwrap_or(Path::new("."));
        let absolute = std::fs::canonicalize(dir)
            .unwrap_or_else(|_| std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf()));
        format!("{}/", paths::file_uri(&absolute).trim_end_matches('/'))
    }

    /// 生成本地图片的 Markdown 地址，同目录优先使用相对路径，其他位置使用绝对文件地址。
    pub fn image_reference(&self, path: &Path) -> String {
        let relative = self
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|parent| path.strip_prefix(parent).ok())
            .filter(|relative| relative.is_relative());
        let address = if let Some(relative) = relative {
            relative.to_string_lossy().replace('\\', "/")
        } else {
            let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
            paths::file_uri(&absolute)
        };
        paths::markdown_address(&address)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 验证中文、Setext 标题和代码围栏不会产生错误大纲。
    #[test]
    fn headings_follow_markdown_structure() {
        let doc = Document::parse(
            None,
            "# 中文 **标题**\n\n```md\n# 假标题\n```\n\n第二节\n---\n".into(),
        );
        assert_eq!(doc.headings.len(), 2);
        assert_eq!(doc.headings[0].title, "中文 标题");
        assert_eq!(doc.headings[1].level, 2);
        assert!(doc.rendered.contains("# 假标题\n```"));
        assert!(doc.rendered.contains("{#inkstone-heading-1}"));
    }

    /// 验证无效编码被报告，不进行有损乱码替换。
    #[test]
    fn rejects_invalid_utf8() {
        let path =
            std::env::temp_dir().join(format!("inkstone-encoding-{}.md", std::process::id()));
        std::fs::write(&path, [255, 254, 0]).unwrap();
        assert!(Document::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
