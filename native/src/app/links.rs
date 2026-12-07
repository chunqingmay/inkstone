use eframe::egui::{self, OutputCommand};
use std::collections::HashSet;

#[derive(Clone, Default)]
struct DispatchedUrls {
    frame: u64,
    seen: HashSet<String>,
}

/// 接管链接请求交给系统委托，移除旧库的直接进程启动命令，保留剪贴板等其他输出。
pub(super) fn dispatch(
    ctx: &egui::Context,
    message: &mut String,
    mut opener: impl FnMut(&str) -> Result<(), String>,
) -> usize {
    let mut requested = Vec::new();
    ctx.output_mut(|output| {
        output.commands.retain(|command| {
            if let OutputCommand::OpenUrl(url) = command {
                requested.push(url.url.clone());
                false
            } else {
                true
            }
        });
    });
    let id = egui::Id::unique("inkstone-native-url-dispatch");
    let frame = ctx.cumulative_frame_nr();
    let mut state = ctx.data_mut(|data| data.get_temp::<DispatchedUrls>(id).unwrap_or_default());
    if state.frame != frame {
        state = DispatchedUrls {
            frame,
            ..Default::default()
        };
    }
    let mut count = 0;
    let mut failure = None;
    for url in requested {
        if !state.seen.insert(url.clone()) {
            continue;
        }
        count += 1;
        match opener(&url) {
            Ok(()) => {}
            Err(error) => {
                failure = Some(error);
            }
        }
    }
    if let Some(error) = failure {
        *message = format!("无法打开链接：{error}");
        ctx.request_repaint();
    } else if count > 0 && message.starts_with("无法打开链接：") {
        message.clear();
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    count
}
