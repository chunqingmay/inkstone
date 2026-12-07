/// 将网页或邮件地址交给系统关联处理；成功仅表示系统接受派发，不代表页面已经加载。
pub fn open_external_url(url: &str) -> Result<(), String> {
    let target = prepare_url(url)?;
    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("inkstone-open-url".into())
            .spawn(move || windows::open(&target))
            .map_err(|error| format!("无法创建系统链接启动线程：{error}"))?
            .join()
            .map_err(|_| "系统链接启动线程异常，尚未确认链接是否打开。".to_owned())?
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Err("此版本的系统链接打开功能仅支持 Windows。".into())
    }
}

#[derive(Debug, Default, serde::Serialize)]
pub struct UrlHandlerStatus {
    pub executable: Option<String>,
    pub prog_id: Option<String>,
    pub is_edge: Option<bool>,
}

#[derive(Debug, Default, serde::Serialize)]
pub struct EdgeBrowserStatus {
    pub http: UrlHandlerStatus,
    pub https: UrlHandlerStatus,
    pub elevated_edge_pids: Vec<u32>,
    pub unchecked_edge_processes: usize,
    pub process_scan_available: bool,
}

/// 只读查询网页处理器和同一会话中的已提升 Edge；不启动、关闭或更改任何程序。
pub fn edge_browser_status() -> Result<EdgeBrowserStatus, String> {
    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("inkstone-edge-check".into())
            .spawn(windows::inspect_edge)
            .map_err(|error| format!("无法创建浏览器状态查询线程：{error}"))?
            .join()
            .map_err(|_| "浏览器状态查询线程异常。".to_owned())?
    }
    #[cfg(not(windows))]
    {
        Err("此版本的浏览器状态检查仅支持 Windows。".into())
    }
}

/// 只有默认处理器已确认为 Edge 且有明确已提升进程证据时，才要求用户自行重启浏览器。
fn elevation_error(default_is_edge: Option<bool>, elevated_pids: &[u32]) -> Option<String> {
    (default_is_edge == Some(true) && !elevated_pids.is_empty())
        .then(|| "Edge 正以管理员权限运行，请保存浏览器工作并将 Edge 以普通权限重启后重试。".into())
}

/// 有效 EXE 优先于残留 ProgId；通用选择器只有有效 Edge ProgId 才能判定为 Edge。
fn handler_is_edge(executable: Option<&str>, prog_id: Option<&str>) -> Option<bool> {
    executable
        .and_then(|path| {
            let name = path.rsplit(['\\', '/']).next()?.trim_matches('"');
            if name.eq_ignore_ascii_case("msedge.exe") {
                Some(true)
            } else if name.eq_ignore_ascii_case("openwith.exe")
                || name.eq_ignore_ascii_case("launchwinapp.exe")
            {
                None
            } else {
                Some(false)
            }
        })
        .or_else(|| prog_id.map(|name| name.to_ascii_lowercase().starts_with("msedgehtm")))
}

/// 检查支持的外部地址并编码原始 URI 非法字符，保持查询参数与已有百分号转义不变。
fn prepare_url(url: &str) -> Result<String, String> {
    if url.is_empty() {
        return Err("链接地址为空。".into());
    }
    if url.chars().any(char::is_control) {
        return Err("链接地址包含控制字符，无法打开。".into());
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return Err("链接缺少协议；请使用完整的 http:// 或 https:// 网页地址。".into());
    };
    let scheme = scheme.to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => {
            let Some(authority_and_path) = rest.strip_prefix("//") else {
                return Err("网页链接格式无效：协议后需要 //。".into());
            };
            let authority = authority_and_path
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("");
            if authority.is_empty()
                || authority.chars().any(|character| {
                    character.is_whitespace() || ['"', '<', '>', '\\'].contains(&character)
                })
            {
                return Err("网页链接格式无效：缺少有效的网站地址。".into());
            }
        }
        "mailto" if !rest.is_empty() && !rest.starts_with('?') => {}
        "mailto" => return Err("邮件链接缺少收件地址。".into()),
        _ => return Err("此处仅支持 HTTP、HTTPS 网页链接和 mailto 邮件链接。".into()),
    }
    let mut prepared = format!("{scheme}:");
    for character in rest.chars() {
        match character {
            ' ' => prepared.push_str("%20"),
            '"' => prepared.push_str("%22"),
            '<' => prepared.push_str("%3C"),
            '>' => prepared.push_str("%3E"),
            '`' => prepared.push_str("%60"),
            '{' => prepared.push_str("%7B"),
            '}' => prepared.push_str("%7D"),
            '|' => prepared.push_str("%7C"),
            '\\' => prepared.push_str("%5C"),
            _ => prepared.push(character),
        }
    }
    Ok(prepared)
}

#[cfg(windows)]
mod windows {
    use super::{EdgeBrowserStatus, UrlHandlerStatus, elevation_error, handler_is_edge};
    use std::{io, mem::size_of, ptr};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::{
            Com::{
                COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                GetCurrentProcessId, OpenProcess, OpenProcessToken,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Shell::{
                ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_EXECUTABLE, ASSOCSTR_PROGID,
                AssocQueryStringW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
                ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };

    struct ComApartment;

    struct OwnedHandle(HANDLE);

    impl OwnedHandle {
        /// 仅接管系统返回的真实有效句柄，排除空句柄和无效快照标记。
        fn new(handle: HANDLE) -> Option<Self> {
            (!handle.is_null() && handle != INVALID_HANDLE_VALUE).then_some(Self(handle))
        }
    }

    impl Drop for OwnedHandle {
        /// 快照、进程和令牌的查询句柄在全部返回路径中自动释放。
        fn drop(&mut self) {
            // SAFETY: 构造时已排除空值与无效句柄，此对象独占该句柄。
            unsafe { CloseHandle(self.0) };
        }
    }

    impl ComApartment {
        /// 当前专用线程以 STA 初始化 COM，避免依赖主界面的既有 COM 单元类型。
        fn initialize() -> Result<Self, String> {
            // SAFETY: 线程刚创建，保留指针必须为空；成功后由本对象在同一线程反初始化。
            let status = unsafe {
                CoInitializeEx(
                    ptr::null(),
                    (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
                )
            };
            if status < 0 {
                Err(format!(
                    "无法初始化系统链接上下文（HRESULT 0x{:08X}）。",
                    status as u32
                ))
            } else {
                Ok(Self)
            }
        }
    }

    impl Drop for ComApartment {
        /// 只有初始化成功才会创建该对象，并在 Shell 派发结束后配对释放当前线程 COM。
        fn drop(&mut self) {
            // SAFETY: 本对象仅由成功的 CoInitializeEx 创建，且未移出当前派发线程。
            unsafe { CoUninitialize() };
        }
    }

    /// 查询关联的可执行路径或 ProgId，只读取元信息，不解析或执行注册命令。
    fn association(protocol: &str, kind: ASSOCSTR) -> Option<String> {
        let protocol: Vec<u16> = protocol.encode_utf16().chain(Some(0)).collect();
        let mut required = 0;
        // SAFETY: 输入以 NUL 结尾，空输出缓冲用于查询系统要求的长度。
        unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                kind,
                protocol.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
                &mut required,
            );
        }
        if required == 0 || required > 32_768 {
            return None;
        }
        let mut output = vec![0; required as usize];
        // SAFETY: 分配了系统要求的 UTF-16 缓冲容量，长度指针在调用期间有效。
        let result = unsafe {
            AssocQueryStringW(
                ASSOCF_IS_PROTOCOL,
                kind,
                protocol.as_ptr(),
                ptr::null(),
                output.as_mut_ptr(),
                &mut required,
            )
        };
        if result < 0 {
            return None;
        }
        let length = output
            .iter()
            .position(|character| *character == 0)
            .unwrap_or(output.len());
        String::from_utf16(&output[..length])
            .ok()
            .filter(|value| !value.is_empty())
    }

    /// 根据系统实际 EXE 或有效 ProgId 确认 Edge；通用 OpenWith 和查询失败保持未知。
    fn handler(protocol: &str) -> UrlHandlerStatus {
        let executable = association(protocol, ASSOCSTR_EXECUTABLE);
        let prog_id = association(protocol, ASSOCSTR_PROGID);
        let is_edge = handler_is_edge(executable.as_deref(), prog_id.as_deref());
        UrlHandlerStatus {
            executable,
            prog_id,
            is_edge,
        }
    }

    /// 读取指定进程的会话号，无法查询时不推断它属于当前用户交互会话。
    fn session(process: u32) -> Option<u32> {
        let mut id = 0;
        // SAFETY: 仅查询数值会话号，输出指针指向有效的局部变量。
        (unsafe { ProcessIdToSessionId(process, &mut id) } != 0).then_some(id)
    }

    /// 使用最小查询权限读取 Edge 令牌的提升标志，拒绝访问或退出的进程保持未知。
    fn elevated(process: u32) -> Option<bool> {
        // SAFETY: 只请求有限信息读取，不申请终止、写内存或提权权限。
        let process = OwnedHandle::new(unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process)
        })?;
        let mut token = ptr::null_mut();
        // SAFETY: 进程句柄有效，仅请求 TOKEN_QUERY，输出由系统填入后交 RAII 释放。
        if unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) } == 0 {
            return None;
        }
        let token = OwnedHandle::new(token)?;
        let mut information = TOKEN_ELEVATION::default();
        let mut written = 0;
        // SAFETY: 输出类型和长度与 TokenElevation 对应，两个输出指针均有效。
        if unsafe {
            GetTokenInformation(
                token.0,
                TokenElevation,
                (&mut information as *mut TOKEN_ELEVATION).cast(),
                size_of::<TOKEN_ELEVATION>() as u32,
                &mut written,
            )
        } == 0
        {
            return None;
        }
        Some(information.TokenIsElevated != 0)
    }

    /// 仅记录当前会话 Edge 的明确提升证据，其余进程信息不输出，读取失败不视为已提升。
    fn scan_edge(status: &mut EdgeBrowserStatus) {
        // SAFETY: 获取当前进程标识没有额外前置条件。
        let Some(current_session) = session(unsafe { GetCurrentProcessId() }) else {
            return;
        };
        // SAFETY: 创建只读进程快照，不指定任何进程的写入权限。
        let Some(snapshot) =
            OwnedHandle::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) })
        else {
            return;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: 结构大小已设置，快照句柄有效。
        let mut present = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
        status.process_scan_available = present;
        while present {
            let length = entry
                .szExeFile
                .iter()
                .position(|character| *character == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..length])
                .eq_ignore_ascii_case("msedge.exe")
            {
                match session(entry.th32ProcessID) {
                    Some(id) if id == current_session => match elevated(entry.th32ProcessID) {
                        Some(true) => status.elevated_edge_pids.push(entry.th32ProcessID),
                        Some(false) => {}
                        None => status.unchecked_edge_processes += 1,
                    },
                    Some(_) => {}
                    None => status.unchecked_edge_processes += 1,
                }
            }
            // SAFETY: 同一快照和有效可写结构继续只读遍历。
            present = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
        }
        status.elevated_edge_pids.sort_unstable();
        status.elevated_edge_pids.dedup();
    }

    /// 输出只读诊断，只有 HTTP 或 HTTPS 实际关联 Edge 时才检查 Edge 进程状态。
    pub(super) fn inspect_edge() -> Result<EdgeBrowserStatus, String> {
        let _apartment = ComApartment::initialize()?;
        let mut status = EdgeBrowserStatus {
            http: handler("http"),
            https: handler("https"),
            ..Default::default()
        };
        if status.http.is_edge == Some(true) || status.https.is_edge == Some(true) {
            scan_edge(&mut status);
        }
        Ok(status)
    }

    /// 使用系统 Shell 的 URL 委托，不自行解析注册命令，也不继承浏览器启动参数。
    pub(super) fn open(url: &str) -> Result<(), String> {
        let _apartment = ComApartment::initialize()?;
        let protocol = url.split_once(':').map(|(scheme, _)| scheme).unwrap_or("");
        if protocol == "http" || protocol == "https" {
            let handler = handler(protocol);
            if handler.is_edge == Some(true) {
                let mut status = EdgeBrowserStatus::default();
                scan_edge(&mut status);
                if let Some(error) = elevation_error(handler.is_edge, &status.elevated_edge_pids) {
                    return Err(error);
                }
            }
        }
        let target: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        let operation = [b'o' as u16, b'p' as u16, b'e' as u16, b'n' as u16, 0];
        let mut information = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // 等待无消息循环的专用线程完成派发；错误交回界面，不弹系统错误选择框。
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpVerb: operation.as_ptr(),
            lpFile: target.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: 结构大小与系统定义一致，字符串以 NUL 结尾且在同步调用期间保持有效。
        let accepted = unsafe { ShellExecuteExW(&mut information) };
        if accepted != 0 {
            return Ok(());
        }
        // SAFETY: 必须紧接失败的 ShellExecuteExW 读取同一线程错误，尚未调用其他 Win32 API。
        let code = unsafe { GetLastError() };
        if code == 0 {
            Err("系统默认应用未能接受链接，Windows 没有返回详细错误。".into())
        } else {
            Err(format!(
                "无法使用系统默认应用打开链接：{}（Windows 错误 {code}）。",
                io::Error::from_raw_os_error(code as i32)
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 网页、Unicode 路径、参数和邮件地址按单个完整 URL 保留，不拆成浏览器参数。
    #[test]
    fn valid_external_addresses_preserve_meaning() {
        for (raw, expected) in [
            (
                "https://example.com/?a=1&b=2#章节",
                "https://example.com/?a=1&b=2#章节",
            ),
            ("HTTP://example.com/a%20b", "http://example.com/a%20b"),
            (
                "https://example.com/中文 空格/\"引号\"",
                "https://example.com/中文%20空格/%22引号%22",
            ),
            (
                "mailto:reader@example.com?subject=hello world",
                "mailto:reader@example.com?subject=hello%20world",
            ),
        ] {
            assert_eq!(prepare_url(raw).as_deref(), Ok(expected));
        }
    }

    /// 控制字符和非外部网页协议在调用系统前拒绝，测试不会启动任何程序。
    #[test]
    fn invalid_addresses_are_rejected_without_dispatch() {
        for address in [
            "",
            "example.com",
            "https:",
            "https:///path",
            "https://?query",
            "https://bad host/",
            "https://example.com/\0x",
            "https://example.com/\r\nx",
            "https://example.com/\u{85}x",
            "javascript:alert(1)",
            "file:///C:/a.cmd",
            "cmd.exe /c echo nope",
            "#heading",
            "mailto:",
            "mailto:?subject=x",
        ] {
            assert!(open_external_url(address).is_err(), "{address:?}");
        }
    }

    /// 未提升或状态未知不拦截，其他默认浏览器也不受已有管理员 Edge 影响。
    #[test]
    fn edge_guard_requires_confirmed_handler_and_elevation() {
        assert!(elevation_error(Some(true), &[42]).is_some());
        assert!(elevation_error(Some(true), &[]).is_none());
        assert!(elevation_error(None, &[42]).is_none());
        assert!(elevation_error(Some(false), &[42]).is_none());
        let message = elevation_error(Some(true), &[42]).unwrap();
        assert!(message.contains("保存浏览器工作"));
        assert!(message.contains("普通权限重启"));
    }

    /// 其他浏览器和无法解析的关联不能被残留注册信息误判为当前默认 Edge。
    #[test]
    fn handler_identity_prefers_effective_executable() {
        assert_eq!(
            handler_is_edge(Some("C:/Edge/MSEDGE.EXE"), None),
            Some(true)
        );
        assert_eq!(
            handler_is_edge(Some("C:/Chrome/chrome.exe"), Some("MSEdgeHTM")),
            Some(false)
        );
        assert_eq!(handler_is_edge(None, Some("MSEdgeHTM.profile")), Some(true));
        assert_eq!(handler_is_edge(Some("C:/Windows/OpenWith.exe"), None), None);
        assert_eq!(
            handler_is_edge(Some("C:/Windows/OpenWith.exe"), Some("ChromeHTML")),
            Some(false)
        );
        assert_eq!(handler_is_edge(None, None), None);
    }
}
