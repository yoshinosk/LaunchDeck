use pinyin::ToPinyinMulti;
use std::collections::HashSet;

/// 单字多音最多保留的读音数，避免长名称组合爆炸。
const MAX_READINGS: usize = 3;
/// 一个名称最多保留的拼音变体数。
const MAX_VARIANTS: usize = 12;

/// 为一个名称生成中文检索词：紧凑全拼和首字母缩写。
/// 多音字会生成少量变体，例如「音乐」同时支持 yinyue 和 yinle。
/// 纯英文名称不产生额外词，交给现有的别名规则处理。
pub fn tokens(text: &str) -> Vec<String> {
    let mut variants: Vec<(String, String)> = vec![(String::new(), String::new())];
    let mut has_chinese = false;

    for ch in text.chars() {
        let readings: Vec<(String, String)> = if let Some(multi) = ch.to_pinyin_multi() {
            has_chinese = true;
            let mut seen = HashSet::new();
            multi
                .into_iter()
                .filter_map(|py| {
                    let plain = py.plain().to_string();
                    if seen.insert(plain.clone()) {
                        Some((plain, py.first_letter().to_string()))
                    } else {
                        None
                    }
                })
                .take(MAX_READINGS)
                .collect()
        } else if ch.is_ascii_alphanumeric() {
            let lower = ch.to_ascii_lowercase().to_string();
            vec![(lower.clone(), lower)]
        } else {
            Vec::new()
        };

        if readings.is_empty() {
            continue;
        }

        let mut next = Vec::new();
        'outer: for (full, initials) in variants.iter() {
            for (plain, initial) in readings.iter() {
                if next.len() >= MAX_VARIANTS {
                    break 'outer;
                }
                next.push((format!("{full}{plain}"), format!("{initials}{initial}")));
            }
        }
        variants = next;
    }

    let mut result = Vec::new();
    let mut seen = HashSet::new();
    if has_chinese {
        for (full, initials) in variants {
            for token in [full, initials] {
                if token.chars().count() >= 2 && seen.insert(token.clone()) {
                    result.push(token);
                }
            }
        }
    }
    result
}

/// 把名称本身和拼音词追加到已有别名串，重复词会被跳过。
pub fn append_keywords(keywords: &str, text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return keywords.to_string();
    }

    let mut list: Vec<String> = keywords.split_whitespace().map(str::to_string).collect();
    let mut seen: HashSet<String> = list.iter().cloned().collect();

    let lower = trimmed.to_lowercase();
    if lower.chars().count() >= 2 && seen.insert(lower.clone()) {
        list.push(lower);
    }
    for token in tokens(trimmed) {
        if seen.insert(token.clone()) {
            list.push(token);
        }
    }
    list.join(" ")
}

/// 手动项目、开始菜单项目等没有版本资源的场景，用名称直接生成别名串。
pub fn synth_keywords(text: &str) -> String {
    append_keywords("", text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_full_pinyin_and_initials() {
        let result = tokens("微信");
        assert!(result.iter().any(|token| token == "weixin"));
        assert!(result.iter().any(|token| token == "wx"));
    }

    #[test]
    fn handles_polyphonic_names() {
        let result = tokens("QQ音乐");
        assert!(result.iter().any(|token| token == "qqyinyue"));
        assert!(result.iter().any(|token| token == "qqyinle"));
        assert!(result.iter().any(|token| token == "qqyy"));
    }

    #[test]
    fn append_is_idempotent() {
        let keywords = append_keywords("wechat wx", "微信");
        let again = append_keywords(&keywords, "微信");
        assert_eq!(keywords, again);
        assert!(keywords.split_whitespace().any(|token| token == "weixin"));
    }
}
