use std::path::Path;

/// 将本地路径转为加载器可识别的文件地址，区分 Windows 盘符与 UNC 主机。
pub(super) fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if let Some(unc) = text.strip_prefix("\\\\?\\UNC\\") {
        format!("//{unc}")
    } else {
        text.strip_prefix("\\\\?\\").unwrap_or(&text).to_owned()
    }
    .replace('\\', "/");
    if text.starts_with("//") {
        format!("file:{text}")
    } else if text.as_bytes().get(1) == Some(&b':') {
        format!("file:///{text}")
    } else {
        format!("file://{text}")
    }
}

/// 为 Markdown 尖括号地址保留真实文件名，防止 &copy; 等片段被当成实体改写。
pub(super) fn markdown_address(path: &str) -> String {
    path.replace('&', "&amp;")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 盘符、扩展路径与 UNC 不能落入错误的主机名分支。
    #[test]
    fn file_uris_distinguish_drives_and_unc_hosts() {
        for (path, expected) in [
            ("C:/中文 空格/%20 #.png", "file:///C:/中文 空格/%20 #.png"),
            ("\\\\?\\C:\\Pictures\\a.png", "file:///C:/Pictures/a.png"),
            ("\\\\server\\share\\a.png", "file://server/share/a.png"),
            (
                "\\\\?\\UNC\\server\\share\\a.png",
                "file://server/share/a.png",
            ),
        ] {
            assert_eq!(file_uri(Path::new(path)), expected);
        }
    }

    /// 本地文件中的百分号、井号、空格和 Unicode 保持原样，实体文字仍解析为原始文件名。
    #[test]
    fn markdown_image_address_preserves_literal_names() {
        let raw = "中文 空格 # %20 &copy;.png";
        let markdown = format!("![图片](<{}>)", markdown_address(raw));
        let destination = pulldown_cmark::Parser::new(&markdown)
            .find_map(|event| {
                if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image {
                    dest_url, ..
                }) = event
                {
                    Some(dest_url.into_string())
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(destination, raw);
    }
}
