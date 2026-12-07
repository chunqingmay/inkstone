use std::{env, fs, path::PathBuf, process::Command};

/// 查找 Windows SDK 资源编译器，支持标准 Visual Studio 安装目录。
fn resource_compiler() -> PathBuf {
    let root = PathBuf::from("C:/Program Files (x86)/Windows Kits/10/bin");
    let mut versions: Vec<_> = fs::read_dir(&root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .collect();
    versions.sort();
    versions.pop().unwrap_or_else(|| PathBuf::from("rc.exe"))
}

/// 将多尺寸图标和版本信息编译进 exe，供 Explorer、快捷方式及任务栏读取。
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest"))
        .join("assets/icon.ico")
        .to_string_lossy()
        .replace('\\', "/");
    let resource = output.join("reader.rc");
    fs::write(
        &resource,
        format!(
            r#"
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION 0,6,3,0
PRODUCTVERSION 0,6,3,0
FILEOS 0x40004L
FILETYPE 1L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Inkstone Markdown Reader\0"
      VALUE "ProductName", "Inkstone Reader\0"
      VALUE "FileVersion", "0.6.3\0"
      VALUE "ProductVersion", "0.6.3\0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .expect("write Windows resources");
    let compiled = output.join("reader.res");
    let status = Command::new(resource_compiler())
        .arg("/nologo")
        .arg("/fo")
        .arg(&compiled)
        .arg(&resource)
        .status()
        .expect("Windows SDK rc.exe");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg={}", compiled.display());
}
