use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// 检查磁盘内容是否仍与上次读取相同，拒绝覆盖被外部修改或删除的文件。
fn check_unchanged(path: &Path, expected: Option<&[u8]>) -> Result<(), String> {
    match (fs::read(path), expected) {
        (Ok(actual), Some(original)) if actual == original => Ok(()),
        (Err(error), None) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        (Ok(_), _) | (Err(_), Some(_)) => {
            Err("文件已被其他程序修改、删除或无法读取。为保护磁盘内容，请使用“另存为”。".into())
        }
        (Err(error), None) => Err(format!("无法检查目标文件：{error}")),
    }
}

/// 在目标目录写入并同步临时文件，再原子替换目标；失败时清理临时文件。
pub(super) fn write_atomic(
    path: &Path,
    bytes: &[u8],
    expected: Option<&[u8]>,
) -> Result<(), String> {
    check_unchanged(path, expected)?;
    let mut name = path.file_name().ok_or("保存路径缺少文件名")?.to_os_string();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    name.push(format!(".{}.{}.tmp", std::process::id(), nonce));
    let temporary = path.with_file_name(name);
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| format!("无法创建保存用临时文件：{e}"))?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("写入失败：{e}"))?;
        drop(file);
        check_unchanged(path, expected)?;
        fs::rename(&temporary, path).map_err(|e| format!("无法替换文件，原文件保持不变：{e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}
