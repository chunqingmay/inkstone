#![allow(dead_code)]
#[path = "../src/document/mod.rs"]
mod document;

use document::Document;
use eframe::egui::{self, load::BytesPoll};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// 使用仅属于本次验收的临时夹具验证失败保存不破坏原件或编辑缓冲区。
fn save_checks(folder: &Path) {
    let path = folder.join("中文 空格与符号 & 文档.md");
    let original = "\u{feff}# 标题\r\n\r\n原文\r\n";
    fs::write(&path, original).unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.source = "# 修改\n\n**保留**\n".into();
    doc.save_to(&path, false).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "\u{feff}# 修改\r\n\r\n**保留**\r\n"
    );
    assert!(!doc.is_dirty());
    doc.source = "用户尚未保存的修改".into();
    fs::write(&path, "外部修改").unwrap();
    assert!(doc.save_to(&path, false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "外部修改");
    assert!(doc.is_dirty());
    fs::remove_file(&path).unwrap();
    assert!(doc.save_to(&path, false).is_err());
    assert!(!path.exists());
    assert!(doc.is_dirty());
    let other = folder.join("需要明确另存为的目标.md");
    fs::write(&other, "已有目标").unwrap();
    assert!(doc.save_to(&other, false).is_err());
    assert_eq!(fs::read_to_string(&other).unwrap(), "已有目标");
    assert!(doc.save_to(&folder.join("不存在/目标.md"), true).is_err());
    assert!(doc.is_dirty());
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
    doc.save_to(&other, true).unwrap();
    assert!(!doc.is_dirty());
    assert!(
        fs::read_to_string(&other)
            .unwrap()
            .contains("用户尚未保存的修改")
    );
    fs::remove_file(other).unwrap();
    println!(
        "PASS save: Unicode path, encoding, external conflict/deletion, accidental overwrite, missing directory, confirmed Save As"
    );
}

/// 在 Windows 锁住目标文件，验证原子替换失败后清理临时文件而不清除修改。
fn locked_target_check(folder: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let path = folder.join("locked.md");
        fs::write(&path, "原文").unwrap();
        let mut doc = Document::open(&path).unwrap();
        doc.source = "修改".into();
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let error = doc
            .save_to(&path, false)
            .expect_err("locked file must not be replaced");
        assert!(doc.is_dirty());
        assert_eq!(fs::read_to_string(&path).unwrap(), "原文");
        assert_eq!(
            fs::read_dir(folder).unwrap().count(),
            1,
            "failed save must clean its temporary file"
        );
        drop(handle);
        doc.save_to(&path, false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "修改");
        fs::remove_file(path).unwrap();
        println!("PASS locked target cleanup: {error}");
    }
}

/// 读取异步图片加载器的结果，仅访问本次创建的本地图片夹具。
fn load_bytes(ctx: &egui::Context, uri: &str) -> Result<usize, String> {
    for _ in 0..100 {
        match ctx.try_load_bytes(uri) {
            Ok(BytesPoll::Ready { bytes, .. }) => return Ok(bytes.len()),
            Ok(BytesPoll::Pending { .. }) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => return Err(error.to_string()),
        }
    }
    Err("local image load timed out".into())
}

/// 比较生产图片基地址与标准 Windows 本地文件 URI，定位路径兼容性缺陷。
fn image_uri_check(folder: &Path) -> bool {
    let path = folder.join("picture.png");
    fs::write(&path, include_bytes!("../assets/icon.png")).unwrap();
    let doc = Document::parse(
        Some(folder.join("fixture.md")),
        "![本地图片](picture.png)".into(),
    );
    let uri = format!("{}picture.png", doc.image_base());
    let ctx = egui::Context::default();
    let mut cache = CommonMarkCache::default();
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        CommonMarkViewer::new().show(ui, &mut cache, "loader setup");
    });
    out.drop_without_applying_deltas();
    let actual = load_bytes(&ctx, &uri);
    let standard = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
    let expected = load_bytes(&ctx, &standard);
    println!(
        "IMAGE_URI production={uri:?}, result={actual:?}; standard={standard:?}, result={expected:?}"
    );
    assert!(
        expected.is_ok(),
        "valid isolated local PNG must load through standard URI"
    );
    fs::remove_file(path).unwrap();
    if actual.is_err() {
        println!(
            "CONFIRMED functional defect: generated local image URI fails while standard URI succeeds"
        );
    } else {
        println!("PASS generated local image URI");
    }
    actual.is_ok()
}

/// HTML 作为文本展示，不解析为脚本；仅排版链接不会产生外部打开命令。
fn inert_html_check() {
    let ctx = egui::Context::default();
    let mut cache = CommonMarkCache::default();
    let source =
        "<script>SECURITY_TEST_LITERAL</script>\n\n[链接](https://example.invalid/acceptance)\n";
    let out = ctx.run_ui(egui::RawInput::default(), |ui| {
        CommonMarkViewer::new().show(ui, &mut cache, source);
    });
    let visible: String = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.as_str()),
            _ => None,
        })
        .collect();
    let opens = out
        .platform_output
        .commands
        .iter()
        .filter(|c| matches!(c, egui::OutputCommand::OpenUrl(_)))
        .count();
    out.drop_without_applying_deltas();
    assert!(visible.contains("<script>SECURITY_TEST_LITERAL</script>"));
    assert_eq!(opens, 0);
    println!(
        "PASS HTML inert text and links require user click (no system URL command while rendering)"
    );
}

/// 只在隔离临时目录运行安全验收夹具，结束时删除已知夹具并保留控制台证据。
fn main() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let folder: PathBuf =
        std::env::temp_dir().join(format!("inkstone-security-{}-{nonce}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    save_checks(&folder);
    locked_target_check(&folder);
    inert_html_check();
    let images_ok = image_uri_check(&folder);
    fs::remove_dir(folder).unwrap();
    assert!(
        images_ok,
        "SEC-FUNC-01: generated local image URI must load the same fixture as the standard URI"
    );
}
