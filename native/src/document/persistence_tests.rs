use super::Document;

/// 注入大纲锚点时只去掉合法关闭标记，不能删除 C#、转义井号等真实标题文字。
#[test]
fn heading_preview_preserves_literal_hash_characters() {
    for source in ["# C#\n", "# C\\#\n", "# C# ###\n"] {
        let document = Document::parse(None, source.into());
        let visible =
            pulldown_cmark::Parser::new_ext(&document.rendered, pulldown_cmark::Options::all())
                .filter_map(|event| {
                    if let pulldown_cmark::Event::Text(text) = event {
                        Some(text.to_string())
                    } else {
                        None
                    }
                })
                .collect::<String>();
        assert_eq!(visible, "C#");
    }
}

/// 验证保存保留 BOM、CRLF 与 Markdown，预览锚点不能泄漏到文件。
#[test]
fn saves_original_encoding_without_preview_artifacts() {
    let path = std::env::temp_dir().join(format!("inkstone-save-{}.md", std::process::id()));
    std::fs::write(&path, "\u{feff}# 标题\r\n\r\n原文\r\n").unwrap();
    let mut document = Document::open(&path).unwrap();
    document.source = "# 修改后的标题\n\n**中文**\n".into();
    document.refresh_preview();
    assert!(document.is_dirty());
    document.save_to(&path, false).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "\u{feff}# 修改后的标题\r\n\r\n**中文**\r\n"
    );
    assert_eq!(Document::open(&path).unwrap().source, document.source);
    std::fs::remove_file(path).unwrap();
}

/// 冲突和写入失败不得破坏磁盘文件或清除编辑；成功另存为后才清除修改状态。
#[test]
fn conflicts_and_failed_saves_keep_edits() {
    let folder = std::env::temp_dir().join(format!("inkstone-conflict-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("中文 文档.md");
    std::fs::write(&path, "原文").unwrap();
    let mut document = Document::open(&path).unwrap();
    document.source = "我的修改".into();
    std::fs::write(&path, "外部修改").unwrap();
    assert!(document.save_to(&path, false).is_err());
    assert!(document.is_dirty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "外部修改");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    assert!(
        document
            .save_to(&folder.join("不存在的目录/文件.md"), true)
            .is_err()
    );
    assert!(document.is_dirty());
    let copy = folder.join("另存为.md");
    document.save_to(&copy, true).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "我的修改");
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(copy).unwrap();
    std::fs::remove_dir(folder).unwrap();
}
