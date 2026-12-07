use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dark: bool,
    pub font_size: f32,
    pub font_name: String,
    pub recent: Vec<PathBuf>,
}

impl Default for Settings {
    /// 提供纸张浅色主题和舒适的正文默认字号。
    fn default() -> Self {
        Self {
            dark: false,
            font_size: 18.0,
            font_name: "微软雅黑".into(),
            recent: Vec::new(),
        }
    }
}

impl Settings {
    /// 将配置放在程序旁，保持免安装版本可移动。
    fn path() -> PathBuf {
        std::env::current_exe()
            .unwrap_or_default()
            .with_file_name("reader-settings.json")
    }

    /// 恢复主题、字号和最近文件；损坏配置回退到默认值。
    pub fn load() -> Self {
        let mut settings: Self = std::fs::read(Self::path())
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        settings.font_size = settings.font_size.clamp(12.0, 40.0);
        settings.recent.truncate(12);
        settings
    }

    /// 保存阅读偏好并返回错误供界面显示。
    pub fn save(&self) -> Result<(), String> {
        let content = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::path(), content).map_err(|e| e.to_string())
    }

    /// 去重并将最近打开的文档置顶，最多保留十二项。
    pub fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(12);
    }
}
