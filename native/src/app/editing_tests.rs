use super::editing::SaveChoice;
use super::*;

/// 创建无需真实桌面窗口的文档编辑会话，测试修改保护流程。
pub(super) fn reader(document: Document) -> Reader {
    Reader {
        document,
        ribbon_tab: ribbon::Tab::Home,
        clipboard_text: None,
        settings: Settings::default(),
        cache: CommonMarkCache::default(),
        focus: false,
        source: false,
        visual: true,
        editor: EditorState::default(),
        pending: None,
        closing: false,
        last_title: String::new(),
        find: false,
        focus_search: false,
        message: String::new(),
    }
}

/// 取消切换应保留修改，明确不保存才允许清空，并隔离旧文档的撤销历史。
#[test]
fn cancel_and_discard_protect_document_switching() {
    let ctx = egui::Context::default();
    let mut reader = reader(Document::parse(None, "原文".into()));
    reader.update_source("修改后的正文".into(), true);
    reader.request_action(PendingAction::New, &ctx);
    assert!(reader.pending.is_some());
    assert_eq!(reader.document.source, "修改后的正文");
    reader.resolve_pending(SaveChoice::Cancel, &ctx);
    assert!(reader.pending.is_none());
    assert!(reader.document.is_dirty());
    reader.request_action(PendingAction::New, &ctx);
    reader.resolve_pending(SaveChoice::Discard, &ctx);
    assert!(reader.document.source.is_empty());
    assert!(reader.editor.undo("").is_none());
}

/// 关闭前保存发生冲突时必须停留在当前文档，不得关闭或丢弃编辑。
#[test]
fn failed_save_keeps_pending_close_and_edits() {
    let path = std::env::temp_dir().join(format!("inkstone-close-{}.md", std::process::id()));
    std::fs::write(&path, "原文").unwrap();
    let mut reader = reader(Document::open(&path).unwrap());
    let ctx = egui::Context::default();
    reader.update_source("我的修改".into(), true);
    std::fs::write(&path, "外部修改").unwrap();
    reader.request_action(PendingAction::Close, &ctx);
    reader.resolve_pending(SaveChoice::Save, &ctx);
    assert!(reader.pending.is_some());
    assert!(!reader.closing);
    assert!(reader.document.is_dirty());
    assert_eq!(reader.document.source, "我的修改");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "外部修改");
    std::fs::remove_file(path).unwrap();
}

/// 保存成功后才继续切换文档，磁盘内容与可视化编辑缓冲区一致。
#[test]
fn save_then_switch_persists_visual_edits() {
    let path = std::env::temp_dir().join(format!("inkstone-switch-{}.md", std::process::id()));
    std::fs::write(&path, "原文").unwrap();
    let mut reader = reader(Document::open(&path).unwrap());
    let ctx = egui::Context::default();
    reader.update_source("# 已修改\n\n**正文**".into(), true);
    reader.request_action(PendingAction::New, &ctx);
    reader.resolve_pending(SaveChoice::Save, &ctx);
    assert!(reader.pending.is_none());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# 已修改\n\n**正文**"
    );
    assert!(reader.document.source.is_empty());
    std::fs::remove_file(path).unwrap();
}
