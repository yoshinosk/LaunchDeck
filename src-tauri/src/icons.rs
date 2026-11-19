use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub fn cache_key(path: &str, modified_at: i64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path.as_bytes());
    hasher.update(modified_at.to_string().as_bytes());
    hex::encode(hasher.finalize())
}

fn normalize_category_name(name: &str) -> String {
    name.chars()
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

fn category_icon_art(key: &str) -> (&'static str, &'static str) {
    // 统一的内置线性图标集。颜色只用于区分语义，不依赖系统 Emoji 字体。
    let rules: &[(&[&str], &str, &str)] = &[
        (
            &["开发", "编程", "代码", "dev", "code", "program"],
            "#79b8ff",
            r#"<path d="m9.5 7-4.2 5 4.2 5M14.5 7l4.2 5-4.2 5"/>"#,
        ),
        (
            &["终端", "命令行", "shell", "terminal", "powershell"],
            "#5eead4",
            r#"<rect x="4" y="5.2" width="16" height="13.6" rx="2.2"/><path d="m7.2 10 2.8 2.3-2.8 2.3M12.3 15h4.2"/>"#,
        ),
        (
            &["文件", "目录", "资源管理", "file", "folder"],
            "#93c5fd",
            r#"<path d="M6.8 3.8h6.4l4 4V20H6.8z"/><path d="M13.2 3.8v4h4M9.5 12h5M9.5 15.5h5"/>"#,
        ),
        (
            &["办公", "文档", "office", "word", "excel", "ppt"],
            "#fcd34d",
            r#"<rect x="3.8" y="7.8" width="16.4" height="11.4" rx="2.2"/><path d="M8.8 7.8V6a1.8 1.8 0 0 1 1.8-1.8h2.8A1.8 1.8 0 0 1 15.2 6v1.8M3.8 12h16.4"/>"#,
        ),
        (
            &["效率", "快捷", "productivity", "launcher"],
            "#facc15",
            r#"<path d="M13.2 3.5 7 13h4l-1 7.5L17 10h-4z"/>"#,
        ),
        (
            &["音乐", "音频", "audio", "music", "sound"],
            "#c4b5fd",
            r#"<path d="M9.2 17V6.2l8-2v10.8"/><circle cx="6.7" cy="17" r="2.4"/><circle cx="14.7" cy="15" r="2.4"/>"#,
        ),
        (
            &["视频", "影音", "播放", "媒体", "video", "media", "movie"],
            "#a78bfa",
            r#"<circle cx="12" cy="12" r="8"/><path d="m10 8.7 5.2 3.3-5.2 3.3z"/>"#,
        ),
        (
            &["游戏", "game", "steam"],
            "#f9a8d4",
            r#"<rect x="3.5" y="9" width="17" height="7.5" rx="3.7"/><path d="M7.5 12.8h3M9 11.3v3"/><circle cx="15.5" cy="11.8" r=".7"/><circle cx="17.2" cy="13.4" r=".7"/>"#,
        ),
        (
            &["设计", "绘图", "创作", "design", "draw"],
            "#fdba74",
            r#"<path d="M4 20l1-4 11-11a2.8 2.8 0 0 1 4 4l-11 11z"/><path d="m13.5 7.5 3 3"/>"#,
        ),
        (
            &["通讯", "社交", "聊天", "翻译", "语言", "chat", "social", "message", "translate", "language"],
            "#86efac",
            r#"<path d="M4 5.5h12a3 3 0 0 1 3 3v4a3 3 0 0 1-3 3H9l-5 3v-3.4A3 3 0 0 1 4 12.5z"/>"#,
        ),
        (
            &["数据库", "database", "sql", "db"],
            "#2dd4bf",
            r#"<ellipse cx="12" cy="6.2" rx="6.2" ry="2.6"/><path d="M5.8 6.2v5.2c0 1.4 2.8 2.6 6.2 2.6s6.2-1.2 6.2-2.6V6.2"/><path d="M5.8 11.4v5.2c0 1.4 2.8 2.6 6.2 2.6s6.2-1.2 6.2-2.6v-5.2"/>"#,
        ),
        (
            &["网络", "浏览器", "代理", "network", "browser", "web", "internet"],
            "#67e8f9",
            r#"<circle cx="12" cy="12" r="8"/><path d="M4.2 12h15.6M12 4c2.2 2.4 3.2 5 3.2 8s-1 5.6-3.2 8M12 4c-2.2 2.4-3.2 5-3.2 8s1 5.6 3.2 8"/>"#,
        ),
        (
            &["服务器", "运维", "server", "nas", "host"],
            "#94a3b8",
            r#"<rect x="4" y="4.2" width="16" height="6" rx="1.8"/><rect x="4" y="13.8" width="16" height="6" rx="1.8"/><circle cx="7.5" cy="7.2" r=".7"/><circle cx="7.5" cy="16.8" r=".7"/>"#,
        ),
        (
            &["系统", "桌面", "system", "desktop"],
            "#94a3b8",
            r#"<circle cx="12" cy="12" r="3.2"/><path d="M12 3.8v2M12 18.2v2M3.8 12h2M18.2 12h2M6.2 6.2l1.4 1.4M16.4 16.4l1.4 1.4M17.8 6.2l-1.4 1.4M7.6 16.4 6.2 17.8"/>"#,
        ),
        (
            &["安全", "隐私", "防护", "security", "vpn", "password"],
            "#fca5a5",
            r#"<path d="M12 3.6 18.6 6v4.7c0 4.5-3 7.3-6.6 8.7-3.6-1.4-6.6-4.2-6.6-8.7V6z"/><path d="m9 11.8 2 2 4-4"/>"#,
        ),
        (
            &["学习", "教育", "阅读", "book", "edu", "learn"],
            "#a3e635",
            r#"<path d="M4.5 6.3c3-1.4 5.4-1.5 7.5-.7 2.1-.8 4.5-.7 7.5.7v11.8c-3-1.4-5.4-1.5-7.5-.7-2.1-.8-4.5-.7-7.5.7z"/><path d="M12 5.6v11.8"/>"#,
        ),
        (
            &["下载", "download"],
            "#5eead4",
            r#"<path d="M12 3.8v9.7M8.3 10l3.7 3.7 3.7-3.7M5 18.8h14"/>"#,
        ),
        (
            &["云", "存储", "cloud", "storage", "drive"],
            "#67e8f9",
            r#"<path d="M7.2 18h9.6a4 4 0 0 0 .9-7.9A6 6 0 0 0 6.3 8.6 4.7 4.7 0 0 0 .9 9.4z"/>"#,
        ),
        (
            &["图像", "图片", "image", "photo", "picture"],
            "#f0abfc",
            r#"<rect x="3.8" y="5" width="16.4" height="14" rx="2.4"/><circle cx="8.6" cy="9.6" r="1.3"/><path d="m5.4 16.8 4.2-4.2 3 3 2.2-2.2 3.8 3.8"/>"#,
        ),
        (
            &["邮件", "邮箱", "mail", "email"],
            "#fcd34d",
            r#"<rect x="3.8" y="5.4" width="16.4" height="13.2" rx="2.2"/><path d="m4.5 7 7.5 5.5 7.5-5.5"/>"#,
        ),
        (
            &["智能", "人工智能", "ai", "gpt", "llm"],
            "#5eead4",
            r#"<path d="M12 3.6 13.4 8.6 18.4 10 13.4 11.4 12 16.4 10.6 11.4 5.6 10 10.6 8.6z"/><path d="M5 15.5v3M3.5 17h3"/>"#,
        ),
        (
            &["虚拟", "容器", "虚拟机", "virtual", "vm", "docker"],
            "#c4b5fd",
            r#"<path d="m12 3.8 7 4v8.4l-7 4-7-4V7.8z"/><path d="m5 7.8 7 4 7-4M12 11.8v8.4"/>"#,
        ),
        (
            &["压缩", "解压", "归档", "archive", "zip"],
            "#f0b67f",
            r#"<path d="M4 7h16v13H4z"/><path d="M3 4.5h18V8H3zM9 11h6"/>"#,
        ),
        (
            &["硬件", "驱动", "显卡", "hardware", "driver", "chip"],
            "#7dd3fc",
            r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3"/>"#,
        ),
        (
            &["财务", "记账", "钱包", "finance", "wallet", "money"],
            "#86efac",
            r#"<rect x="3.8" y="6.2" width="16.4" height="12.6" rx="2.4"/><path d="M3.8 9.8h16.4M15.8 14h2.5"/>"#,
        ),
        (
            &["医疗", "健康", "health", "medical"],
            "#fb7185",
            r#"<path d="M12 19.5S4.5 15 4.5 9.5a4 4 0 0 1 7.5-1.7 4 4 0 0 1 7.5 1.7C19.5 15 12 19.5 12 19.5z"/>"#,
        ),
        (
            &["截图", "录屏", "screenshot", "capture", "camera"],
            "#fbbf24",
            r#"<path d="M4 8h3l1.2-2h7.6L17 8h3v11H4z"/><circle cx="12" cy="13.2" r="3.2"/>"#,
        ),
        (
            &["远程", "控制", "remote", "rdp"],
            "#93c5fd",
            r#"<rect x="3.8" y="4.5" width="16.4" height="12" rx="2"/><path d="M9 20h6M12 16.5V20"/>"#,
        ),
    ];
    for (keywords, color, art) in rules {
        if keywords.iter().any(|keyword| key.contains(keyword)) {
            return (color, art);
        }
    }
    (
        "#94a3b8",
        r#"<rect x="4" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5"/>"#,
    )
}

/// 分类自动图标：应用内置的 SVG 线性图标，不依赖系统 Emoji 字体。
///
/// 返回值是可以直接写入 `CategoryData.icon` 的 data URL；用户手动设置的
/// Emoji 或图片不会被这个函数覆盖。
pub fn category_icon(name: &str) -> String {
    let key = normalize_category_name(name);
    let (color, art) = category_icon_art(&key);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><rect x="1.2" y="1.2" width="21.6" height="21.6" rx="5.8" fill="#0f172a" stroke="{color}" stroke-opacity=".28"/><g fill="none" stroke="{color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{art}</g></svg>"##
    );
    format!(
        "data:image/svg+xml;base64,{}",
        BASE64.encode(svg.as_bytes())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(icon: &str) -> String {
        let payload = icon
            .strip_prefix("data:image/svg+xml;base64,")
            .expect("auto icon should be a base64 SVG data URL");
        String::from_utf8(BASE64.decode(payload).expect("valid base64")).expect("valid utf-8")
    }

    #[test]
    fn category_icons_are_semantic_svgs() {
        let code = category_icon("开发工具");
        assert!(code.starts_with("data:image/svg+xml;base64,"));
        let svg = decode(&code);
        assert!(svg.contains("<svg"));
        assert!(svg.contains("9.5 7"));

        let database = decode(&category_icon("数据库工具"));
        assert!(database.contains("ellipse"));

        let fallback = decode(&category_icon("某个未知分类"));
        assert!(fallback.contains("<rect"));
        assert!(!fallback.contains("📦"));
    }
}


fn cache_file(cache_dir: &Path, key: &str) -> PathBuf {
    cache_dir.join(format!("{key}.png"))
}

/// 图标按「路径 + 修改时间」缓存到本地。文件更新后 key 会变化，自动重新抽取。
pub fn get_or_create(cache_dir: &Path, path: &str, modified_at: i64) -> Option<String> {
    let key = cache_key(path, modified_at);
    let file = cache_file(cache_dir, &key);

    let bytes = if file.is_file() {
        std::fs::read(&file).ok()?
    } else {
        let png = crate::platform::extract_icon_png(path)?;
        if std::fs::write(&file, &png).is_err() {
            return None;
        }
        png
    };

    Some(format!("data:image/png;base64,{}", BASE64.encode(bytes)))
}
