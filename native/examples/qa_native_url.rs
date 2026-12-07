#![allow(dead_code)]
#[path = "../src/platform/mod.rs"]
mod platform;

/// 默认只验证无副作用的拒绝路径；仅 --open 指定公开示例 URL 时才进行真实系统派发。
fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if arguments == ["--check-edge"] {
        match platform::edge_browser_status() {
            Ok(status) => println!("{}", serde_json::to_string_pretty(&status).unwrap()),
            Err(error) => {
                eprintln!("FAIL read-only Edge check: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if arguments.is_empty() {
        for invalid in [
            "",
            "javascript:alert(1)",
            "file:///C:/not-a-web-link",
            "https://example.com/\n",
        ] {
            assert!(platform::open_external_url(invalid).is_err(), "{invalid:?}");
        }
        println!("PASS invalid targets rejected before native dispatch; no application launched.");
        println!("Read-only browser check: qa_native_url --check-edge");
        println!(
            "Real dispatch: qa_native_url --open https://example.com/?inkstone-native-check=0.6.3"
        );
        return;
    }
    if arguments.len() != 2 || arguments[0] != "--open" {
        eprintln!(
            "Usage: qa_native_url [--check-edge | --open https://example.com/?inkstone-native-check=0.6.3]"
        );
        std::process::exit(2);
    }
    let target = &arguments[1];
    if target != "https://example.com/?inkstone-native-check=0.6.3"
        && target != "https://example.com/"
    {
        eprintln!("This acceptance entry only opens the fixed public example.com target.");
        std::process::exit(2);
    }
    match platform::open_external_url(target) {
        Ok(()) => println!(
            "PASS Windows Shell accepted URL dispatch: {target}; verify Edge page separately."
        ),
        Err(error) => {
            eprintln!("FAIL Windows Shell URL dispatch: {error}");
            std::process::exit(1);
        }
    }
}
