use crate::models::*;
use crate::scanner::ScannedTool;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::{json, Value as JsonValue};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

pub struct Db {
    conn: Mutex<Connection>,
}

fn map_err(error: rusqlite::Error) -> String {
    error.to_string()
}

const INSTALLED_ITEM_READONLY: &str =
    "「已安装程序」是内置只读分类，不能编辑、移动或删除其中的项目";
const INSTALLED_CATEGORY_READONLY: &str =
    "「已安装程序」是内置分类，不能重命名或修改类型";

fn item_category_type(conn: &Connection, item_id: i64) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT c.type FROM items i JOIN categories c ON c.id = i.category_id WHERE i.id = ?1",
        params![item_id],
        |row| row.get::<_, i64>(0),
    )
    .optional()
    .map_err(map_err)
}

fn category_type(conn: &Connection, category_id: i64) -> Result<Option<i64>, String> {
    conn.query_row(
        "SELECT type FROM categories WHERE id = ?1",
        params![category_id],
        |row| row.get::<_, i64>(0),
    )
    .optional()
    .map_err(map_err)
}

fn parse_category_data(value: &str) -> CategoryData {
    serde_json::from_str(value).unwrap_or_default()
}

fn map_category(row: &Row<'_>) -> rusqlite::Result<Category> {
    let data: String = row.get(4)?;
    Ok(Category {
        id: row.get(0)?,
        parent_id: row.get(1)?,
        name: row.get(2)?,
        category_type: row.get(3)?,
        data: parse_category_data(&data),
        shortcut_key: row.get(5)?,
        global_shortcut_key: row.get::<_, i64>(6)? != 0,
        sort_order: row.get(7)?,
        item_count: row.get(8)?,
    })
}

const CATEGORY_COLUMNS: &str =
    "id, parent_id, name, type, data, shortcut_key, global_shortcut_key, sort_order, \
     (CASE WHEN categories.type = 2 THEN \
        (SELECT COUNT(*) FROM items i JOIN categories c ON c.id = i.category_id WHERE c.type != 2) \
      ELSE \
        (SELECT COUNT(*) FROM items WHERE items.category_id = categories.id) \
      END) AS item_count";

fn map_item(row: &Row<'_>) -> rusqlite::Result<Item> {
    let target: String = row.get(6)?;
    let item_type: i64 = row.get(4)?;
    let relative_path = row.get::<_, i64>(13)? != 0;
    let exists = if item_type == ITEM_FILE || item_type == ITEM_FOLDER {
        item_target_exists(&target, relative_path)
    } else {
        true
    };
    Ok(Item {
        id: row.get(0)?,
        category_id: row.get(1)?,
        category_name: row.get(2)?,
        source_id: row.get(3)?,
        item_type,
        name: row.get(5)?,
        target,
        args: row.get(7)?,
        start_location: row.get(8)?,
        run_as_admin: row.get::<_, i64>(9)? != 0,
        icon: row.get(10)?,
        html_icon: row.get(11)?,
        remark: row.get(12)?,
        relative_path,
        fixed_icon: row.get::<_, i64>(14)? != 0,
        open_count: row.get(15)?,
        last_open: row.get(16)?,
        sort_order: row.get(17)?,
        ext: row.get(18)?,
        size: row.get(19)?,
        modified_at: row.get(20)?,
        favorite: row.get::<_, i64>(21)? != 0,
        exists,
        keywords: row.get(22)?,
        aliases: row.get(26)?,
        company: row.get(23)?,
        product_name: row.get(24)?,
        file_version: row.get(25)?,
        origin_item_id: row.get(27)?,
        ai_classified_at: row.get(28)?,
        ai_confidence: row.get(29)?,
        ai_category_id: row.get(30)?,
        latest_version: row.get(31)?,
    })
}

const ITEM_COLUMNS: &str =
    "i.id, i.category_id, COALESCE(c.name, ''), i.source_id, i.item_type, i.name, i.target, \
     i.args, i.start_location, i.run_as_admin, i.icon, i.html_icon, i.remark, i.relative_path, \
     i.fixed_icon, i.open_count, i.last_open, i.sort_order, i.ext, i.size, i.modified_at, i.favorite, \
     i.keywords, i.company, i.product_name, i.file_version, i.aliases, i.origin_item_id, \
     i.ai_classified_at, i.ai_confidence, i.ai_category_id, i.latest_version";

fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    if trimmed.is_empty() {
        path.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn path_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "未命名分类".to_string())
}

fn item_ext(target: &str, item_type: i64) -> String {
    match item_type {
        ITEM_FOLDER => "folder".to_string(),
        ITEM_URL => "url".to_string(),
        ITEM_SYSTEM => "system".to_string(),
        ITEM_APPX => "appx".to_string(),
        ITEM_MULTI => "multi".to_string(),
        _ => Path::new(target)
            .extension()
            .map(|value| value.to_string_lossy().to_lowercase())
            .unwrap_or_default(),
    }
}

fn item_name(target: &str, item_type: i64) -> String {
    match item_type {
        ITEM_URL => target
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("网址")
            .to_string(),
        ITEM_SYSTEM => target.to_string(),
        ITEM_APPX => target.to_string(),
        ITEM_MULTI => "多项目".to_string(),
        _ => Path::new(target)
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| target.to_string()),
    }
}

/// 全局列表去重用的项目标识：同一个可执行文件/文件夹即使被添加到多个分类，也只保留一条。
fn item_dedupe_key(item: &Item) -> String {
    item_dedupe_key_parts(item.item_type, &item.target)
}

fn item_dedupe_key_parts(item_type: i64, target: &str) -> String {
    crate::db::item_target_key(item_type, target)
}

/// 供 AI 缓存/拒绝反馈使用的稳定键。
pub fn item_target_key(item_type: i64, target: &str) -> String {
    let normalized = if matches!(item_type, ITEM_FILE | ITEM_FOLDER | ITEM_APPX) {
        normalize_path(target)
            .replace('/', "\\")
            .to_lowercase()
    } else {
        target.to_string()
    };
    format!("{}|{}", item_type, normalized)
}

/// 同一个程序（项目类型 + 规范化目标）的所有记录，允许分布在不同分类。
fn matching_item_ids(
    conn: &Connection,
    item_type: i64,
    target: &str,
) -> Result<Vec<i64>, String> {
    let key = item_dedupe_key_parts(item_type, target);
    let mut stmt = conn
        .prepare("SELECT id, target FROM items WHERE item_type = ?1")
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![item_type], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(map_err)?;
    let mut ids = Vec::new();
    for row in rows {
        let (id, candidate) = row.map_err(map_err)?;
        if item_dedupe_key_parts(item_type, &candidate) == key {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn find_shared_remark(
    conn: &Connection,
    item_type: i64,
    target: &str,
) -> Result<String, String> {
    let key = item_dedupe_key_parts(item_type, target);
    let mut stmt = conn
        .prepare("SELECT target, remark, created_at FROM items WHERE item_type = ?1 AND trim(remark) <> ''")
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![item_type], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .map_err(map_err)?;
    let mut candidates = Vec::<(String, i64)>::new();
    for row in rows {
        let (candidate, remark, created_at) = row.map_err(map_err)?;
        if item_dedupe_key_parts(item_type, &candidate) == key {
            let cleaned = clean_shared_remark(&remark);
            if !cleaned.is_empty() {
                candidates.push((cleaned, created_at));
            }
        }
    }
    let mut best: Option<(String, usize, i64)> = None;
    for (remark, created_at) in candidates.iter() {
        let count = candidates
            .iter()
            .filter(|(entry, _)| entry == remark)
            .count();
        let replace = match &best {
            None => true,
            Some((best_remark, best_count, best_created)) => {
                count > *best_count
                    || (count == *best_count
                        && (remark.chars().count() < best_remark.chars().count()
                            || (remark.chars().count() == best_remark.chars().count()
                                && *created_at > *best_created)))
            }
        };
        if replace {
            best = Some((remark.clone(), count, *created_at));
        }
    }
    Ok(best.map(|(remark, _, _)| remark).unwrap_or_default())
}

fn write_shared_remark(
    conn: &Connection,
    item_type: i64,
    target: &str,
    remark: &str,
) -> Result<usize, String> {
    let ids = matching_item_ids(conn, item_type, target)?;
    let mut updated = 0usize;
    for id in ids {
        updated += conn
            .execute(
                "UPDATE items SET remark = ?1 WHERE id = ?2",
                params![remark, id],
            )
            .map_err(map_err)?;
    }
    Ok(updated)
}

/// 新插入的同目标记录如果还没有备注，继承该程序已有的共享备注。
/// 只填空备注，不覆盖用户已经写好的备注。
fn inherit_shared_remark(
    conn: &Connection,
    item_type: i64,
    target: &str,
) -> Result<usize, String> {
    let shared = find_shared_remark(conn, item_type, target)?;
    if shared.is_empty() {
        return Ok(0);
    }
    let ids = matching_item_ids(conn, item_type, target)?;
    let mut updated = 0usize;
    for id in ids {
        updated += conn
            .execute(
                "UPDATE items SET remark = ?1
                 WHERE id = ?2 AND trim(remark) = ''",
                params![shared, id],
            )
            .map_err(map_err)?;
    }
    Ok(updated)
}

fn category_contains_target(
    conn: &Connection,
    category_id: i64,
    item_type: i64,
    target: &str,
    exclude_id: Option<i64>,
) -> Result<bool, String> {
    let key = item_dedupe_key_parts(item_type, target);
    let mut stmt = conn
        .prepare("SELECT id, target FROM items WHERE category_id = ?1 AND item_type = ?2")
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![category_id, item_type], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(map_err)?;
    for row in rows {
        let (id, candidate) = row.map_err(map_err)?;
        if exclude_id == Some(id) {
            continue;
        }
        if item_dedupe_key_parts(item_type, &candidate) == key {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 手动项目的目标路径；相对路径按程序所在目录解析。
fn resolve_item_path(target: &str, relative_path: bool) -> std::path::PathBuf {
    if relative_path {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                return parent.join(target);
            }
        }
    }
    Path::new(target).to_path_buf()
}

fn item_target_exists(target: &str, relative_path: bool) -> bool {
    resolve_item_path(target, relative_path).exists()
}

/// 用户输入的别名支持空格、中英文逗号、顿号、分号等分隔符。
fn alias_tokens(aliases: &str) -> Vec<String> {
    aliases
        .split(|ch: char| {
            ch.is_whitespace() || matches!(ch, ',' | '，' | '、' | ';' | '；' | '|' | '/')
        })
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn normalize_aliases(value: &str) -> String {
    alias_tokens(value).join(" ")
}

fn token_score(item: &Item, token: &str) -> f64 {
    let name = item.name.to_lowercase();
    let keywords = item.keywords.to_lowercase();
    let target = item.target.to_lowercase();
    let remark = item.remark.to_lowercase();
    let aliases = item.aliases.to_lowercase();
    let mut score = 0.0;

    if name == token {
        score += 3000.0;
    } else if name.starts_with(token) {
        score += 1600.0;
    } else if name.contains(token) {
        score += 900.0;
    }

    // 用户手写的别名代表明确的快捷入口，命中时优先于模糊包含。
    if alias_tokens(&aliases).iter().any(|alias| alias == token) {
        score += 5000.0;
    } else if aliases.contains(token) {
        score += 1200.0;
    }

    if keywords.split_whitespace().any(|keyword| keyword == token) {
        score += 1200.0;
    } else if keywords.contains(token) {
        score += 700.0;
    }
    if target.contains(token) {
        score += 400.0;
    }
    if remark.contains(token) {
        score += 250.0;
    }
    score
}

fn smart_score(item: &Item, query: &str, now_ms: i64) -> f64 {
    let name = item.name.to_lowercase();
    let mut score = 0.0;

    if !query.is_empty() {
        if name == query {
            score += 8000.0;
        } else if name.starts_with(query) {
            score += 4000.0;
        } else if name.contains(query) {
            score += 2000.0;
        }
        // 空格分词：每个词都必须命中（SQL 层已做 AND 过滤），评分按词累加。
        for token in query.split_whitespace().filter(|token| !token.is_empty()) {
            score += token_score(item, token);
        }
    }

    score += (item.open_count.max(0) as f64 + 1.0).ln() * 420.0;
    if item.favorite {
        score += 1200.0;
    }
    if let Some(last_open) = item.last_open {
        let age_days = ((now_ms - last_open).max(0) as f64) / 86_400_000.0;
        if age_days <= 120.0 {
            score += 800.0 * 0.5_f64.powf(age_days / 21.0);
        }
    }
    score
}

fn canonical_name(value: &str) -> String {
    let tokens = value
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect::<Vec<String>>();
    let mut kept = tokens;
    while let Some(last) = kept.last() {
        let token = last.trim_start_matches('v');
        let numeric = !token.is_empty()
            && token
                .chars()
                .all(|ch| ch.is_ascii_digit() || ch == '.')
            && token.chars().any(|ch| ch.is_ascii_digit());
        let edition = matches!(
            token,
            "x64" | "x86" | "64" | "32" | "bit" | "portable" | "setup" | "beta" | "alpha"
                | "rc" | "release" | "preview"
        );
        let year = token.len() == 4
            && token.chars().all(|ch| ch.is_ascii_digit())
            && (token.starts_with("19") || token.starts_with("20"));
        if numeric || edition || year {
            kept.pop();
        } else {
            break;
        }
    }
    kept.join("")
}

fn half_width_char(ch: char) -> char {
    let code = ch as u32;
    if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else if code == 0x3000 {
        ' '
    } else {
        ch
    }
}

/// 分类名归一化：全角转半角、去空白、小写。用于防止「开发工具 / 开发 工具」重复建类。
pub fn category_name_key(name: &str) -> String {
    name.chars()
        .map(half_width_char)
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

fn clean_ai_category_name(raw: &str) -> Option<String> {
    let mut name = raw
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('“')
        .trim_matches('”')
        .trim_matches('「')
        .trim_matches('」')
        .trim();
    for prefix in ["分类：", "分类:", "分类名：", "分类名:", "category:"] {
        if let Some(stripped) = name.strip_prefix(prefix) {
            name = stripped.trim();
        }
    }
    let name = name
        .trim_end_matches(['。', '，', '；', '：', '.', ',', ';', ':'])
        .trim();
    let name: String = name.chars().take(12).collect();
    if name.is_empty()
        || matches!(
            name.as_str(),
            "所有工具" | "收藏" | "最近使用" | "已安装程序" | "未分类"
        )
    {
        return None;
    }
    Some(name)
}

/// 分类自动图标：由应用内置 SVG 图标集生成，返回可直接存入 `CategoryData.icon`
/// 的 data URL。手动 Emoji 或自定义图片不受影响。
pub fn default_category_icon(name: &str) -> String {
    crate::icons::category_icon(name)
}


#[derive(Debug, Clone)]
pub struct AiCacheEntry {
    pub category_id: i64,
    pub category_name: String,
    pub confidence: f64,
    pub reason: String,
    pub alternatives: Vec<String>,
}

fn ensure_category_icon_conn(
    conn: &Connection,
    category_id: i64,
    category_name: &str,
) -> Result<(), String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT data FROM categories WHERE id = ?1",
            params![category_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_err)?;
    let Some(raw) = raw else {
        return Ok(());
    };
    let mut data: JsonValue = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
    if !data.is_object() {
        data = json!({});
    }
    let current = data
        .get("icon")
        .and_then(JsonValue::as_str)
        .map(str::trim)
        .unwrap_or("");
    // 旧版兜底图标没有语义，可安全替换；用户自己设置的 Emoji 保持不变。
    if !current.is_empty() && current != "📦" {
        return Ok(());
    }
    data["icon"] = json!(default_category_icon(category_name));
    conn.execute(
        "UPDATE categories SET data = ?1 WHERE id = ?2",
        params![data.to_string(), category_id],
    )
    .map_err(map_err)?;
    Ok(())
}

/// 启动时补齐普通分类缺失的自动图标。只处理空图标和旧版无意义的 📦 兜底，
/// 用户手动设置的 Emoji / 图片不会被覆盖。
fn backfill_category_icons(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn
        .prepare("SELECT id, name FROM categories WHERE type = ?1")
        .map_err(map_err)?;
    let rows = stmt
        .query_map(params![CATEGORY_NORMAL], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(map_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_err)?;
    for (id, name) in rows {
        ensure_category_icon_conn(conn, id, &name)?;
    }
    Ok(())
}

fn resolve_ai_category_conn(
    conn: &Connection,
    categories: &mut Vec<(i64, String, i64)>,
    category_id: i64,
    category_name: &str,
    allow_new: bool,
    max_new: usize,
    created: usize,
) -> Result<i64, String> {
    if category_id > 0 {
        let (name, category_type) = categories
            .iter()
            .find(|(id, _, _)| *id == category_id)
            .map(|(_, name, category_type)| (name.clone(), *category_type))
            .ok_or_else(|| "目标分类不存在".to_string())?;
        if category_type != CATEGORY_NORMAL || name.trim() == "未分类" {
            return Err("目标分类不是可用的普通分类".to_string());
        }
        ensure_category_icon_conn(conn, category_id, &name)?;
        return Ok(category_id);
    }
    if category_id != 0 {
        return Err("无效的目标分类".to_string());
    }
    if !allow_new {
        return Err("已禁用自动新建分类".to_string());
    }
    let name =
        clean_ai_category_name(category_name).ok_or_else(|| "新分类名无效".to_string())?;
    let key = category_name_key(&name);
    if let Some((id, existing, category_type)) = categories
        .iter()
        .find(|(_, existing, _)| category_name_key(existing) == key)
    {
        if *category_type == CATEGORY_NORMAL {
            if existing.trim() == "未分类" {
                return Err("不能把项目归入「未分类」".to_string());
            }
            ensure_category_icon_conn(conn, *id, existing)?;
            return Ok(*id);
        }
        return Err(format!("分类名「{name}」与现有文件夹/内置分类冲突"));
    }
    if created >= max_new {
        return Err(format!("本次最多新建 {max_new} 个分类"));
    }
    let sort_order: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM categories WHERE parent_id IS NULL",
            [],
            |row| row.get(0),
        )
        .unwrap_or(1);
    let data = CategoryData {
        icon: Some(default_category_icon(&name)),
        ..Default::default()
    };
    let id = Db::insert_category_conn(
        conn,
        None,
        &name,
        CATEGORY_NORMAL,
        &data,
        None,
        false,
        sort_order,
    )?;
    categories.push((id, name, CATEGORY_NORMAL));
    Ok(id)
}

fn ai_category_rejected(
    conn: &Connection,
    target_key: &str,
    category_id: i64,
) -> Result<bool, String> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM ai_rejections WHERE target_key = ?1 AND category_id = ?2",
            params![target_key, category_id],
            |row| row.get(0),
        )
        .map_err(map_err)?;
    Ok(count > 0)
}

fn record_ai_feedback_conn(
    conn: &Connection,
    target_key: &str,
    product_family: &str,
    category_id: i64,
    action: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO ai_feedback (target_key, product_family, category_id, action, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![target_key, product_family, category_id, action, crate::now_millis()],
    )
    .map_err(map_err)?;
    Ok(())
}

fn keep_rank(item: &Item) -> (u8, u8, i64, i64, i64) {
    (
        item.exists as u8,
        item.favorite as u8,
        item.open_count,
        item.last_open.unwrap_or(0),
        -(item.target.chars().count() as i64),
    )
}

fn duplicate_group(
    candidates: Vec<&Item>,
    reason: &str,
    handled: &mut HashSet<i64>,
) -> Option<DuplicateGroup> {
    let mut fresh: Vec<&Item> = candidates
        .into_iter()
        .filter(|item| !handled.contains(&item.id))
        .collect();
    if fresh.len() < 2 {
        return None;
    }
    fresh.sort_by(|a, b| {
        keep_rank(b)
            .cmp(&keep_rank(a))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let keep = fresh[0];
    let label = keep.name.clone();
    let items = fresh
        .iter()
        .map(|item| DuplicateItem {
            id: item.id,
            name: item.name.clone(),
            target: item.target.clone(),
            category_name: item.category_name.clone(),
            open_count: item.open_count,
            last_open: item.last_open,
            size: item.size,
            favorite: item.favorite,
            exists: item.exists,
        })
        .collect::<Vec<_>>();
    for item in &fresh {
        handled.insert(item.id);
    }
    Some(DuplicateGroup {
        label,
        reason: reason.to_string(),
        keep_id: keep.id,
        items,
    })
}

/// 同一个程序允许出现在多个分类，但同一分类内不应有重复记录；
/// 同一个程序的所有记录共用一套备注。旧数据迁移和后续写入都使用这套规则。
fn clean_shared_remark(text: &str) -> String {
    let trimmed = text
        .trim()
        .trim_matches(|ch| matches!(ch, '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」'))
        .trim_end_matches(['。', '！', '，', '；', '.', '!', ',', ';'])
        .trim();
    trimmed.chars().take(20).collect()
}

struct MigrationItemRow {
    id: i64,
    category_id: i64,
    item_type: i64,
    target: String,
    remark: String,
    favorite: i64,
    open_count: i64,
    last_open: Option<i64>,
    source_id: Option<i64>,
    last_seen_at: i64,
    created_at: i64,
}

fn normalize_duplicate_items(conn: &Connection) -> rusqlite::Result<usize> {
    let rows = {
        let mut stmt = conn.prepare(
            "SELECT id, category_id, item_type, target, remark, favorite, open_count,
                    last_open, source_id, last_seen_at, created_at
             FROM items",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MigrationItemRow {
                id: row.get(0)?,
                category_id: row.get(1)?,
                item_type: row.get(2)?,
                target: row.get(3)?,
                remark: row.get(4)?,
                favorite: row.get(5)?,
                open_count: row.get(6)?,
                last_open: row.get(7)?,
                source_id: row.get(8)?,
                last_seen_at: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        by_key
            .entry(item_dedupe_key_parts(row.item_type, &row.target))
            .or_default()
            .push(index);
    }

    let mut canonical_by_key = HashMap::<String, String>::new();
    for (key, indexes) in &by_key {
        let cleaned = indexes
            .iter()
            .map(|index| clean_shared_remark(&rows[*index].remark))
            .collect::<Vec<_>>();
        let mut best: Option<(String, usize, i64)> = None;
        for (index, remark) in indexes.iter().zip(cleaned.iter()) {
            if remark.is_empty() {
                continue;
            }
            let count = cleaned.iter().filter(|entry| *entry == remark).count();
            let created_at = rows[*index].created_at;
            let replace = match &best {
                None => true,
                Some((best_remark, best_count, best_created)) => {
                    count > *best_count
                        || (count == *best_count
                            && (remark.chars().count() < best_remark.chars().count()
                                || (remark.chars().count() == best_remark.chars().count()
                                    && created_at > *best_created)))
                }
            };
            if replace {
                best = Some((remark.clone(), count, created_at));
            }
        }
        let canonical = best.map(|(remark, _, _)| remark).unwrap_or_default();
        canonical_by_key.insert(key.clone(), canonical.clone());
        for index in indexes {
            if clean_shared_remark(&rows[*index].remark) != canonical {
                conn.execute(
                    "UPDATE items SET remark = ?1 WHERE id = ?2",
                    params![canonical, rows[*index].id],
                )?;
            }
        }
    }

    let mut by_category: HashMap<(i64, String), Vec<usize>> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        by_category
            .entry((
                row.category_id,
                item_dedupe_key_parts(row.item_type, &row.target),
            ))
            .or_default()
            .push(index);
    }

    let mut removed = 0usize;
    for ((_, key), indexes) in &by_category {
        if indexes.len() <= 1 {
            continue;
        }
        let mut keepers = indexes.clone();
        keepers.sort_by(|left, right| {
            let a = &rows[*left];
            let b = &rows[*right];
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| b.open_count.cmp(&a.open_count))
                .then_with(|| b.created_at.cmp(&a.created_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        let keeper = &rows[keepers[0]];
        let favorite = indexes.iter().map(|index| rows[*index].favorite).max().unwrap_or(0);
        let open_count = indexes.iter().map(|index| rows[*index].open_count).max().unwrap_or(0);
        let last_open = indexes
            .iter()
            .filter_map(|index| rows[*index].last_open)
            .max();
        let last_seen_at = indexes
            .iter()
            .map(|index| rows[*index].last_seen_at)
            .max()
            .unwrap_or(keeper.last_seen_at);
        let source_id = indexes.iter().find_map(|index| rows[*index].source_id);
        let canonical = canonical_by_key
            .get(key)
            .cloned()
            .unwrap_or_else(|| clean_shared_remark(&rows[keepers[0]].remark));
        conn.execute(
            "UPDATE items
             SET favorite = ?1, open_count = ?2, last_open = ?3, last_seen_at = ?4,
                 source_id = COALESCE(source_id, ?5), remark = ?6
             WHERE id = ?7",
            params![
                favorite,
                open_count,
                last_open,
                last_seen_at,
                source_id,
                canonical,
                keeper.id
            ],
        )?;
        for index in indexes {
            if rows[*index].id != keeper.id {
                conn.execute("DELETE FROM items WHERE id = ?1", params![rows[*index].id])?;
                removed += 1;
            }
        }
    }

    Ok(removed)
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS sources (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE COLLATE NOCASE,
                enabled INTEGER NOT NULL DEFAULT 1,
                category_id INTEGER,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS categories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                parent_id INTEGER REFERENCES categories(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                type INTEGER NOT NULL DEFAULT 0,
                data TEXT NOT NULL DEFAULT '{}',
                shortcut_key TEXT,
                global_shortcut_key INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                category_id INTEGER NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
                source_id INTEGER REFERENCES sources(id) ON DELETE SET NULL,
                item_type INTEGER NOT NULL DEFAULT 0,
                name TEXT NOT NULL,
                target TEXT NOT NULL,
                args TEXT NOT NULL DEFAULT '',
                start_location TEXT NOT NULL DEFAULT '',
                run_as_admin INTEGER NOT NULL DEFAULT 0,
                icon TEXT,
                html_icon TEXT,
                remark TEXT NOT NULL DEFAULT '',
                aliases TEXT NOT NULL DEFAULT '',
                relative_path INTEGER NOT NULL DEFAULT 0,
                fixed_icon INTEGER NOT NULL DEFAULT 0,
                open_count INTEGER NOT NULL DEFAULT 0,
                last_open INTEGER,
                sort_order INTEGER NOT NULL DEFAULT 0,
                ext TEXT NOT NULL DEFAULT '',
                size INTEGER NOT NULL DEFAULT 0,
                modified_at INTEGER NOT NULL DEFAULT 0,
                favorite INTEGER NOT NULL DEFAULT 0,
                last_seen_at INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL DEFAULT 0,
                origin_item_id INTEGER,
                ai_classified_at INTEGER,
                ai_confidence REAL,
                ai_category_id INTEGER,
                latest_version TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS ai_runs (
                run_id TEXT PRIMARY KEY,
                mode TEXT NOT NULL DEFAULT 'incremental',
                status TEXT NOT NULL DEFAULT 'planned',
                total INTEGER NOT NULL DEFAULT 0,
                categories_version TEXT NOT NULL DEFAULT '',
                plan_json TEXT NOT NULL DEFAULT '{}',
                result_json TEXT NOT NULL DEFAULT '{}',
                undo_json TEXT NOT NULL DEFAULT '{}',
                created_at INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS ai_cache (
                target_key TEXT NOT NULL,
                categories_version TEXT NOT NULL,
                category_id INTEGER,
                category_name TEXT NOT NULL DEFAULT '',
                confidence REAL NOT NULL DEFAULT 0,
                reason TEXT NOT NULL DEFAULT '',
                alternatives TEXT NOT NULL DEFAULT '[]',
                updated_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (target_key, categories_version)
            );

            CREATE TABLE IF NOT EXISTS ai_rejections (
                target_key TEXT NOT NULL,
                category_id INTEGER NOT NULL,
                created_at INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (target_key, category_id)
            );

            CREATE TABLE IF NOT EXISTS ai_feedback (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                target_key TEXT NOT NULL,
                product_family TEXT NOT NULL DEFAULT '',
                category_id INTEGER NOT NULL,
                action TEXT NOT NULL,
                created_at INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS search_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                query TEXT NOT NULL COLLATE NOCASE,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_items_category ON items(category_id);
            CREATE INDEX IF NOT EXISTS idx_items_source ON items(source_id);
            CREATE INDEX IF NOT EXISTS idx_items_name ON items(name COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_items_open ON items(last_open DESC);
            CREATE INDEX IF NOT EXISTS idx_categories_parent ON categories(parent_id);
            CREATE INDEX IF NOT EXISTS idx_search_history_created ON search_history(created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_ai_feedback_target ON ai_feedback(target_key, created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_ai_rejections_target ON ai_rejections(target_key);
            "#,
        )?;

        // 同一扫描源下的同一个路径只保留一条记录。旧库如果已有重复数据，索引创建失败也不阻塞启动。
        let _ = conn.execute(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_items_source_target
             ON items(source_id, target COLLATE NOCASE) WHERE source_id IS NOT NULL",
            [],
        );

        let version_before: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap_or(0);
        if version_before > 0 && version_before < 7 {
            let file_name = path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| "library.db".to_string());
            let backup = path.with_file_name(format!(
                "{file_name}.backup-v7-{}.db",
                crate::now_millis()
            ));
            let _ = conn.execute(
                "VACUUM INTO ?1",
                params![backup.to_string_lossy().to_string()],
            );
        }
        if version_before == 7 {
            // v8 为项目表增加 latest_version（winget 检测到的可更新版本）。
            let file_name = path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| "library.db".to_string());
            let backup = path.with_file_name(format!(
                "{file_name}.backup-v8-{}.db",
                crate::now_millis()
            ));
            let _ = conn.execute(
                "VACUUM INTO ?1",
                params![backup.to_string_lossy().to_string()],
            );
        }
        if version_before == 8 {
            // v9 合并同一分类内同一程序的多份历史副本（清空分类汇入「未分类」的重复项）。
            let file_name = path
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_else(|| "library.db".to_string());
            let backup = path.with_file_name(format!(
                "{file_name}.backup-v9-{}.db",
                crate::now_millis()
            ));
            let _ = conn.execute(
                "VACUUM INTO ?1",
                params![backup.to_string_lossy().to_string()],
            );
        }
        Self::migrate(&conn)?;
        // 图标补齐失败不应阻塞启动；下次打开会再次尝试。
        let _ = backfill_category_icons(&conn);
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn migrate(conn: &Connection) -> rusqlite::Result<()> {
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap_or(0);

        // 旧版的 sources 没有 category_id，先补列。
        let mut has_category = false;
        {
            let mut stmt = conn.prepare("PRAGMA table_info(sources)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            for row in rows {
                if row? == "category_id" {
                    has_category = true;
                }
            }
        }
        if !has_category {
            conn.execute("ALTER TABLE sources ADD COLUMN category_id INTEGER", [])?;
        }

        // 项目元数据：版本信息命名、搜索别名和去重都需要这些列。旧库按需补列。
        let mut item_columns = HashSet::new();
        {
            let mut stmt = conn.prepare("PRAGMA table_info(items)")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(1))?;
            for row in rows {
                item_columns.insert(row?);
            }
        }
        for (column, ddl) in [
            (
                "keywords",
                "ALTER TABLE items ADD COLUMN keywords TEXT NOT NULL DEFAULT ''",
            ),
            (
                "company",
                "ALTER TABLE items ADD COLUMN company TEXT NOT NULL DEFAULT ''",
            ),
            (
                "product_name",
                "ALTER TABLE items ADD COLUMN product_name TEXT NOT NULL DEFAULT ''",
            ),
            (
                "file_version",
                "ALTER TABLE items ADD COLUMN file_version TEXT NOT NULL DEFAULT ''",
            ),
            (
                "aliases",
                "ALTER TABLE items ADD COLUMN aliases TEXT NOT NULL DEFAULT ''",
            ),
            (
                "origin_item_id",
                "ALTER TABLE items ADD COLUMN origin_item_id INTEGER",
            ),
            (
                "ai_classified_at",
                "ALTER TABLE items ADD COLUMN ai_classified_at INTEGER",
            ),
            (
                "ai_confidence",
                "ALTER TABLE items ADD COLUMN ai_confidence REAL",
            ),
            (
                "ai_category_id",
                "ALTER TABLE items ADD COLUMN ai_category_id INTEGER",
            ),
            (
                "latest_version",
                "ALTER TABLE items ADD COLUMN latest_version TEXT NOT NULL DEFAULT ''",
            ),
        ] {
            if !item_columns.contains(column) {
                conn.execute(ddl, [])?;
            }
        }

        let has_default: Option<i64> = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id IS NULL AND name = '未分类' LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let default_id = if let Some(id) = has_default {
            id
        } else {
            let id = conn.query_row(
                "INSERT INTO categories (parent_id, name, type, data, sort_order, created_at)
                 VALUES (NULL, '未分类', 0, '{}', 0, ?1) RETURNING id",
                params![crate::now_millis()],
                |row| row.get(0),
            )?;
            id
        };

        // 内置「已安装程序」区域：注册表扫描结果自动归入，不依赖用户手动关联文件夹。
        let installed_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM categories WHERE type = ?1 LIMIT 1",
                params![CATEGORY_INSTALLED],
                |row| row.get(0),
            )
            .optional()?;
        let installed_id = match installed_id {
            Some(id) => id,
            None => {
                let data = json!({
                    "icon": "🧰",
                    "fixed": true,
                    "itemLayout": "grid",
                    "itemSort": "name",
                    "itemColumns": 4,
                })
                .to_string();
                conn.query_row(
                    "INSERT INTO categories
                        (parent_id, name, type, data, sort_order, created_at)
                     VALUES (NULL, '已安装程序', ?1, ?2, 1, ?3) RETURNING id",
                    params![CATEGORY_INSTALLED, data, crate::now_millis()],
                    |row| row.get(0),
                )?
            }
        };
        conn.execute(
            "INSERT INTO sources (path, enabled, category_id, created_at)
             VALUES (?1, 1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET
                category_id = excluded.category_id,
                enabled = 1",
            params![INSTALLED_SOURCE_PATH, installed_id, crate::now_millis()],
        )?;

        // 给每个扫描源建立关联文件夹分类。这是原版“关联文件夹分类”的等价实现。
        let source_ids: Vec<(i64, String, Option<i64>)> = {
            let mut stmt =
                conn.prepare("SELECT id, path, category_id FROM sources ORDER BY created_at ASC")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        for (source_id, source_path, category_id) in source_ids {
            if category_id.is_some() || source_path == INSTALLED_SOURCE_PATH {
                continue;
            }
            let name = path_name(&source_path);
            let data = json!({
                "associateFolderPath": source_path,
                "icon": "📁",
            })
            .to_string();
            let category_id: i64 = conn.query_row(
                "INSERT INTO categories
                    (parent_id, name, type, data, sort_order, created_at)
                 VALUES (NULL, ?1, 1, ?2, 1000, ?3) RETURNING id",
                params![name, data, crate::now_millis()],
                |row| row.get(0),
            )?;
            conn.execute(
                "UPDATE sources SET category_id = ?1 WHERE id = ?2",
                params![category_id, source_id],
            )?;
        }

        // 把旧版 tools 表复制到 items；旧表保留只读，避免误删用户数据。
        let has_tools: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tools'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map(|count| count > 0)
            .unwrap_or(false);
        if has_tools {
            let already: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM items WHERE source_id IS NOT NULL",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if already == 0 {
                let mut stmt = conn.prepare(
                    "SELECT t.source_id, COALESCE(s.category_id, ?1), t.name, t.path, t.ext,
                            t.size, t.modified_at, t.favorite, t.launch_count, t.last_launched_at
                     FROM tools t LEFT JOIN sources s ON s.id = t.source_id",
                )?;
                let rows = stmt.query_map(params![default_id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, i64>(6)?,
                        row.get::<_, i64>(7)?,
                        row.get::<_, i64>(8)?,
                        row.get::<_, Option<i64>>(9)?,
                    ))
                })?;
                for row in rows {
                    let (source_id, category_id, name, path, ext, size, modified_at, favorite, count, last_open) = row?;
                    conn.execute(
                        "INSERT OR IGNORE INTO items
                            (category_id, source_id, item_type, name, target, ext, size, modified_at,
                             favorite, open_count, last_open, last_seen_at, created_at)
                         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11)",
                        params![
                            category_id,
                            source_id,
                            name,
                            path,
                            ext,
                            size,
                            modified_at,
                            favorite,
                            count,
                            last_open,
                            crate::now_millis()
                        ],
                    )?;
                }
            }
        }

        if version < 9 {
            // v5：旧库按同分类去重并统一共享备注；v9：清空分类可能把多个分类里
            // 同一程序的历史副本汇到「未分类」，这里统一收敛为一条。
            normalize_duplicate_items(conn)?;
        }
        if version < 6 {
            // 给已有记录补上名称和拼音别名。扫描项下次重扫时也会自然带上。
            let updates = {
                let mut stmt = conn.prepare("SELECT id, name, keywords FROM items")?;
                let rows = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?;
                let mut updates = Vec::new();
                for row in rows {
                    let (id, name, keywords) = row?;
                    let next = crate::pinyin::append_keywords(&keywords, &name);
                    if next != keywords {
                        updates.push((id, next));
                    }
                }
                updates
            };
            for (id, keywords) in updates {
                conn.execute(
                    "UPDATE items SET keywords = ?1 WHERE id = ?2",
                    params![keywords, id],
                )?;
            }
        }
        if version < 7 {
            // 旧记录先以自身作为规范记录，再按「类型 + 目标」把已有的多分类副本归到同一条规范记录，
            // 后续同步元数据和统计时就能覆盖到这些历史副本。
            conn.execute(
                "UPDATE items SET origin_item_id = id WHERE origin_item_id IS NULL",
                [],
            )?;
            conn.execute(
                "UPDATE items
                 SET origin_item_id = (
                    SELECT MIN(i2.id) FROM items i2
                    WHERE i2.item_type = items.item_type
                      AND LOWER(i2.target) = LOWER(items.target)
                 )
                 WHERE origin_item_id = id",
                [],
            )?;
            let _ = conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_items_origin ON items(origin_item_id)",
                [],
            );
        }
        conn.pragma_update(None, "user_version", 9)?;
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "database lock poisoned".to_string())
    }

    fn source_from_row(row: &Row<'_>) -> rusqlite::Result<Source> {
        Ok(Source {
            id: row.get(0)?,
            path: row.get(1)?,
            enabled: row.get::<_, i64>(2)? != 0,
            tool_count: row.get(3)?,
            category_id: row.get(4)?,
        })
    }

    fn get_source_conn(conn: &Connection, id: i64) -> Result<Source, String> {
        conn.query_row(
            "SELECT s.id, s.path, s.enabled,
                    (SELECT COUNT(*) FROM items WHERE source_id = s.id),
                    s.category_id
             FROM sources s WHERE s.id = ?1",
            params![id],
            Self::source_from_row,
        )
        .map_err(map_err)
    }

    fn unique_category_name(
        conn: &Connection,
        parent_id: Option<i64>,
        base: &str,
    ) -> rusqlite::Result<String> {
        let base = if base.trim().is_empty() { "新分类" } else { base.trim() };
        let mut name = base.to_string();
        let mut index = 2;
        loop {
            let exists: i64 = if let Some(parent) = parent_id {
                conn.query_row(
                    "SELECT COUNT(*) FROM categories WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE",
                    params![parent, name],
                    |row| row.get(0),
                )?
            } else {
                conn.query_row(
                    "SELECT COUNT(*) FROM categories WHERE parent_id IS NULL AND name = ?1 COLLATE NOCASE",
                    params![name],
                    |row| row.get(0),
                )?
            };
            if exists == 0 {
                return Ok(name);
            }
            name = format!("{base} {index}");
            index += 1;
        }
    }

    fn insert_category_conn(
        conn: &Connection,
        parent_id: Option<i64>,
        name: &str,
        category_type: i64,
        data: &CategoryData,
        shortcut_key: Option<&str>,
        global_shortcut_key: bool,
        sort_order: i64,
    ) -> Result<i64, String> {
        let data_json = serde_json::to_string(data).map_err(|error| error.to_string())?;
        conn.execute(
            "INSERT INTO categories
                (parent_id, name, type, data, shortcut_key, global_shortcut_key, sort_order, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                parent_id,
                name,
                category_type,
                data_json,
                shortcut_key,
                if global_shortcut_key { 1 } else { 0 },
                sort_order,
                crate::now_millis()
            ],
        )
        .map_err(map_err)?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_sources(&self) -> Result<Vec<Source>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.path, s.enabled,
                        (SELECT COUNT(*) FROM items WHERE source_id = s.id),
                        s.category_id
                 FROM sources s
                 ORDER BY s.created_at ASC",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map([], Self::source_from_row)
            .map_err(map_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_err)
    }

    pub fn get_source(&self, id: i64) -> Result<Source, String> {
        let conn = self.lock()?;
        Self::get_source_conn(&conn, id)
    }

    pub fn add_source(&self, path: &str) -> Result<Source, String> {
        let normalized = normalize_path(path);
        if normalized.is_empty() {
            return Err("文件夹路径不能为空".to_string());
        }
        let conn = self.lock()?;
        if let Some(existing) = conn
            .query_row(
                "SELECT id FROM sources WHERE path = ?1 COLLATE NOCASE",
                params![normalized],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(map_err)?
        {
            return Self::get_source_conn(&conn, existing);
        }

        let base_name = path_name(&normalized);
        let name = Self::unique_category_name(&conn, None, &base_name).map_err(map_err)?;
        let data = CategoryData {
            icon: Some("📁".to_string()),
            associate_folder_path: Some(normalized.clone()),
            ..Default::default()
        };
        let category_id = Self::insert_category_conn(
            &conn,
            None,
            &name,
            CATEGORY_FOLDER,
            &data,
            None,
            false,
            1000,
        )?;
        conn.execute(
            "INSERT INTO sources (path, enabled, category_id, created_at)
             VALUES (?1, 1, ?2, ?3)",
            params![normalized, category_id, crate::now_millis()],
        )
        .map_err(map_err)?;
        let source_id = conn.last_insert_rowid();
        Self::get_source_conn(&conn, source_id)
    }

    fn delete_category_conn(conn: &Connection, id: i64) -> Result<(), String> {
        if category_type(conn, id)? == Some(CATEGORY_INSTALLED) {
            return Err(INSTALLED_CATEGORY_READONLY.to_string());
        }
        let ids: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "WITH RECURSIVE tree(id) AS (
                        SELECT ?1
                        UNION ALL
                        SELECT c.id FROM categories c JOIN tree t ON c.parent_id = t.id
                     )
                     SELECT id FROM tree",
                )
                .map_err(map_err)?;
            let rows = stmt
                .query_map(params![id], |row| row.get(0))
                .map_err(map_err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)?
        };
        for category_id in ids {
            conn.execute("DELETE FROM items WHERE category_id = ?1", params![category_id])
                .map_err(map_err)?;
            conn.execute("DELETE FROM sources WHERE category_id = ?1", params![category_id])
                .map_err(map_err)?;
            conn.execute("DELETE FROM categories WHERE id = ?1", params![category_id])
                .map_err(map_err)?;
        }
        Ok(())
    }

    pub fn remove_source(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        let category_id: Option<i64> = conn
            .query_row(
                "SELECT category_id FROM sources WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .flatten();
        conn.execute("DELETE FROM items WHERE source_id = ?1", params![id])
            .map_err(map_err)?;
        if let Some(category_id) = category_id {
            Self::delete_category_conn(&conn, category_id)?;
        }
        conn.execute("DELETE FROM sources WHERE id = ?1", params![id])
            .map_err(map_err)?;
        Ok(())
    }

    pub fn list_categories(&self) -> Result<Vec<Category>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {CATEGORY_COLUMNS} FROM categories
                 ORDER BY parent_id IS NOT NULL, sort_order ASC, name COLLATE NOCASE ASC"
            ))
            .map_err(map_err)?;
        let rows = stmt.query_map([], map_category).map_err(map_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_err)
    }

    pub fn move_category(&self, id: i64, direction: i64) -> Result<(), String> {
        let conn = self.lock()?;
        let (parent_id, sort_order): (Option<i64>, i64) = conn
            .query_row(
                "SELECT parent_id, sort_order FROM categories WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_err)?;
        let neighbor: Option<(i64, i64)> = if direction < 0 {
            conn.query_row(
                "SELECT id, sort_order FROM categories
                 WHERE parent_id IS ?1 AND sort_order < ?2
                 ORDER BY sort_order DESC LIMIT 1",
                params![parent_id, sort_order],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(map_err)?
        } else {
            conn.query_row(
                "SELECT id, sort_order FROM categories
                 WHERE parent_id IS ?1 AND sort_order > ?2
                 ORDER BY sort_order ASC LIMIT 1",
                params![parent_id, sort_order],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(map_err)?
        };
        if let Some((neighbor_id, neighbor_sort)) = neighbor {
            conn.execute(
                "UPDATE categories SET sort_order = ?1 WHERE id = ?2",
                params![neighbor_sort, id],
            )
            .map_err(map_err)?;
            conn.execute(
                "UPDATE categories SET sort_order = ?1 WHERE id = ?2",
                params![sort_order, neighbor_id],
            )
            .map_err(map_err)?;
        }
        Ok(())
    }

    pub fn get_category(&self, id: i64) -> Result<Category, String> {
        let conn = self.lock()?;
        conn.query_row(
            &format!("SELECT {CATEGORY_COLUMNS} FROM categories WHERE id = ?1"),
            params![id],
            map_category,
        )
        .map_err(map_err)
    }

    pub fn create_category(&self, input: CategoryInput) -> Result<Category, String> {
        let conn = self.lock()?;
        let parent_id = input.parent_id;
        let category_type = input.category_type.unwrap_or(CATEGORY_NORMAL);
        if category_type == CATEGORY_INSTALLED {
            return Err("「已安装程序」是内置分类，不能手动创建".to_string());
        }
        let name = Self::unique_category_name(&conn, parent_id, input.name.trim())
            .map_err(map_err)?;
        let data = input.data.unwrap_or_default();
        let sort_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM categories WHERE parent_id IS ?1",
                params![parent_id],
                |row| row.get(0),
            )
            .unwrap_or(1);
        let id = Self::insert_category_conn(
            &conn,
            parent_id,
            &name,
            category_type,
            &data,
            input.shortcut_key.as_deref(),
            input.global_shortcut_key.unwrap_or(false),
            sort_order,
        )?;

        if category_type == CATEGORY_FOLDER {
            if let Some(folder) = data.associate_folder_path.as_deref().map(normalize_path) {
                if !folder.is_empty() {
                    let existing: Option<i64> = conn
                        .query_row(
                            "SELECT id FROM sources WHERE path = ?1 COLLATE NOCASE",
                            params![folder],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_err)?;
                    if let Some(source_id) = existing {
                        conn.execute(
                            "UPDATE sources SET category_id = ?1 WHERE id = ?2",
                            params![id, source_id],
                        )
                        .map_err(map_err)?;
                    } else {
                        conn.execute(
                            "INSERT INTO sources (path, enabled, category_id, created_at)
                             VALUES (?1, 1, ?2, ?3)",
                            params![folder, id, crate::now_millis()],
                        )
                        .map_err(map_err)?;
                    }
                }
            }
        }

        drop(conn);
        self.get_category(id)
    }

    pub fn update_category(&self, id: i64, input: CategoryInput) -> Result<Category, String> {
        let conn = self.lock()?;
        let current: Category = conn
            .query_row(
                &format!("SELECT {CATEGORY_COLUMNS} FROM categories WHERE id = ?1"),
                params![id],
                map_category,
            )
            .map_err(map_err)?;
        if current.category_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_CATEGORY_READONLY.to_string());
        }
        let name = if input.name.trim().is_empty() {
            current.name.clone()
        } else {
            input.name.trim().to_string()
        };
        let category_type = input.category_type.unwrap_or(current.category_type);
        let data = input.data.unwrap_or(current.data.clone());
        let data_json = serde_json::to_string(&data).map_err(|error| error.to_string())?;
        conn.execute(
            "UPDATE categories SET parent_id = ?1, name = ?2, type = ?3, data = ?4,
                    shortcut_key = ?5, global_shortcut_key = ?6 WHERE id = ?7",
            params![
                input.parent_id.or(current.parent_id),
                name,
                category_type,
                data_json,
                input.shortcut_key.or(current.shortcut_key),
                if input.global_shortcut_key.unwrap_or(current.global_shortcut_key) {
                    1
                } else {
                    0
                },
                id
            ],
        )
        .map_err(map_err)?;

        if category_type == CATEGORY_FOLDER {
            if let Some(folder) = data.associate_folder_path.as_deref().map(normalize_path) {
                if !folder.is_empty() {
                    conn.execute(
                        "DELETE FROM items WHERE source_id IN (
                            SELECT id FROM sources
                            WHERE category_id = ?1 AND path COLLATE NOCASE <> ?2
                         )",
                        params![id, folder],
                    )
                    .map_err(map_err)?;
                    conn.execute(
                        "DELETE FROM sources
                         WHERE category_id = ?1 AND path COLLATE NOCASE <> ?2",
                        params![id, folder],
                    )
                    .map_err(map_err)?;
                    let existing: Option<i64> = conn
                        .query_row(
                            "SELECT id FROM sources WHERE path = ?1 COLLATE NOCASE",
                            params![folder],
                            |row| row.get(0),
                        )
                        .optional()
                        .map_err(map_err)?;
                    if let Some(source_id) = existing {
                        conn.execute(
                            "UPDATE sources SET category_id = ?1, enabled = 1 WHERE id = ?2",
                            params![id, source_id],
                        )
                        .map_err(map_err)?;
                    } else {
                        conn.execute(
                            "INSERT INTO sources (path, enabled, category_id, created_at)
                             VALUES (?1, 1, ?2, ?3)",
                            params![folder, id, crate::now_millis()],
                        )
                        .map_err(map_err)?;
                    }
                }
            }
        } else {
            conn.execute(
                "DELETE FROM sources WHERE category_id = ?1",
                params![id],
            )
            .map_err(map_err)?;
        }

        drop(conn);
        self.get_category(id)
    }

    pub fn update_category_data(&self, id: i64, data: CategoryData) -> Result<Category, String> {
        let conn = self.lock()?;
        let data_json = serde_json::to_string(&data).map_err(|error| error.to_string())?;
        conn.execute(
            "UPDATE categories SET data = ?1 WHERE id = ?2",
            params![data_json, id],
        )
        .map_err(map_err)?;
        drop(conn);
        self.get_category(id)
    }

    pub fn delete_category(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        Self::delete_category_conn(&conn, id)
    }

    /// 清空普通分类，但把项目搬到「未分类」，方便重新跑 AI 分类。
    /// 只处理普通分类；「已安装程序」、文件夹和聚合分类保留。
    pub fn clear_normal_categories(&self) -> Result<crate::models::CategoryClearResult, String> {
        let mut conn = self.lock()?;
        let target_id: i64 = conn
            .query_row(
                "SELECT id FROM categories
                 WHERE parent_id IS NULL AND name = '未分类' AND type = 0 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .ok_or_else(|| "找不到「未分类」分类".to_string())?;
        let ids: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "WITH RECURSIVE tree(id) AS (
                        SELECT id FROM categories
                        WHERE type = 0 AND id != ?1 AND name != '未分类'
                        UNION ALL
                        SELECT child.id FROM categories child JOIN tree parent ON child.parent_id = parent.id
                        WHERE child.type = 0
                     )
                     SELECT DISTINCT id FROM tree",
                )
                .map_err(map_err)?;
            let rows = stmt
                .query_map(params![target_id], |row| row.get(0))
                .map_err(map_err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)?
        };
        if ids.is_empty() {
            return Ok(crate::models::CategoryClearResult::default());
        }

        let transaction = conn.transaction().map_err(map_err)?;
        // 普通分类被删除时会级联删除子分类；先把文件夹/聚合分类挂到根上，避免误删。
        for id in &ids {
            transaction
                .execute(
                    "UPDATE categories SET parent_id = NULL
                     WHERE parent_id = ?1 AND type != 0",
                    params![id],
                )
                .map_err(map_err)?;
        }
        let mut moved_keys = HashSet::<String>::new();
        let mut moved_sources = 0usize;
        for id in &ids {
            {
                let mut stmt = transaction
                    .prepare("SELECT item_type, target FROM items WHERE category_id = ?1")
                    .map_err(map_err)?;
                let rows = stmt
                    .query_map(params![id], |row| {
                        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                    })
                    .map_err(map_err)?;
                for row in rows {
                    let (item_type, target) = row.map_err(map_err)?;
                    moved_keys.insert(item_dedupe_key_parts(item_type, &target));
                }
            }
            transaction
                .execute(
                    "UPDATE items
                     SET category_id = ?1, ai_category_id = NULL,
                         ai_classified_at = NULL, ai_confidence = NULL
                     WHERE category_id = ?2",
                    params![target_id, id],
                )
                .map_err(map_err)?;
            let source_count: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM sources WHERE category_id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .map_err(map_err)?;
            moved_sources += source_count.max(0) as usize;
            transaction
                .execute(
                    "UPDATE sources SET category_id = ?1 WHERE category_id = ?2",
                    params![target_id, id],
                )
                .map_err(map_err)?;
        }
        for id in &ids {
            transaction
                .execute("DELETE FROM categories WHERE id = ?1", params![id])
                .map_err(map_err)?;
        }
        // 同一个程序可能曾分别放进多个普通分类；汇到「未分类」后只保留一条，
        // 并合并收藏/启动次数/最近打开时间等字段，避免未分类列表成倍出现重复项。
        normalize_duplicate_items(&transaction).map_err(map_err)?;
        transaction.commit().map_err(map_err)?;
        Ok(crate::models::CategoryClearResult {
            categories: ids.len(),
            items: moved_keys.len(),
            sources: moved_sources,
        })
    }

    fn resolve_category_ids(
        conn: &Connection,
        category_id: i64,
        include_descendants: bool,
    ) -> Result<(Vec<i64>, Option<i64>, Option<i64>), String> {
        let (category_type, data_json): (i64, String) = conn
            .query_row(
                "SELECT type, data FROM categories WHERE id = ?1",
                params![category_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(map_err)?;
        let data = parse_category_data(&data_json);
        if category_type == CATEGORY_AGGREGATE {
            let mut stmt = conn
                .prepare("SELECT id FROM categories WHERE type != ?1")
                .map_err(map_err)?;
            let rows = stmt
                .query_map(params![CATEGORY_AGGREGATE], |row| row.get(0))
                .map_err(map_err)?;
            let ids = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)?;
            return Ok((ids, Some(category_type), Some(data.aggregate_item_count)));
        }
        if !include_descendants {
            return Ok((vec![category_id], Some(category_type), None));
        }
        let mut stmt = conn
            .prepare(
                "WITH RECURSIVE tree(id) AS (
                    SELECT ?1
                    UNION ALL
                    SELECT c.id FROM categories c JOIN tree t ON c.parent_id = t.id
                 )
                 SELECT id FROM tree",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![category_id], |row| row.get(0))
            .map_err(map_err)?;
        let ids = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)?;
        Ok((ids, Some(category_type), None))
    }

    pub fn list_items(&self, filter: ItemFilter) -> Result<Vec<Item>, String> {
        let conn = self.lock()?;
        let mut sql = format!(
            "SELECT {ITEM_COLUMNS}
             FROM items i JOIN categories c ON c.id = i.category_id
             WHERE 1 = 1"
        );
        let mut values: Vec<Value> = Vec::new();
        let mut aggregate_limit: Option<i64> = None;
        let mut dedupe_scope = filter.category_id.is_none();

        if let Some(category_id) = filter.category_id {
            let (ids, category_type, limit) = Self::resolve_category_ids(
                &conn,
                category_id,
                filter.include_descendants.unwrap_or(true),
            )?;
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            sql.push_str(" AND i.category_id IN (");
            for (index, id) in ids.iter().enumerate() {
                if index > 0 {
                    sql.push(',');
                }
                sql.push('?');
                values.push(Value::Integer(*id));
            }
            sql.push(')');
            if category_type == Some(CATEGORY_AGGREGATE) {
                aggregate_limit = limit;
                dedupe_scope = true;
            }
        }

        if filter.favorites_only.unwrap_or(false) {
            sql.push_str(" AND i.favorite = 1");
        }
        if filter.recent_only.unwrap_or(false) {
            sql.push_str(" AND i.last_open IS NOT NULL");
        }
        if let Some(query) = filter.query.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
            // 空格分词：每个词都必须命中任一字段（AND），词内按包含匹配。
            // 这样 "vscode 项目" 会同时要求两个词，而不是当成一整串去匹配。
            for token in query.split_whitespace().filter(|token| !token.is_empty()) {
                let like = format!("%{token}%");
                sql.push_str(
                    " AND (i.name LIKE ? OR i.target LIKE ? OR i.remark LIKE ?
                           OR i.keywords LIKE ? OR i.aliases LIKE ?)",
                );
                for _ in 0..5 {
                    values.push(Value::Text(like.clone()));
                }
            }

            // 分类设置里勾选了“排除搜索”的分类不参与全局搜索。
            let mut stmt = conn
                .prepare("SELECT id, data FROM categories")
                .map_err(map_err)?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(map_err)?;
            let mut excluded = Vec::new();
            for row in rows {
                let (id, data) = row.map_err(map_err)?;
                if parse_category_data(&data).exclude_search {
                    excluded.push(id);
                }
            }
            if !excluded.is_empty() {
                sql.push_str(" AND i.category_id NOT IN (");
                for (index, id) in excluded.iter().enumerate() {
                    if index > 0 {
                        sql.push(',');
                    }
                    sql.push('?');
                    values.push(Value::Integer(*id));
                }
                sql.push(')');
            }
        }

        let kind = filter.kind.as_deref().unwrap_or("all");
        match kind {
            "file" => sql.push_str(" AND i.item_type = 0"),
            "folder" => sql.push_str(" AND i.item_type = 1"),
            "url" => sql.push_str(" AND i.item_type = 2"),
            "system" => sql.push_str(" AND i.item_type = 3"),
            "appx" => sql.push_str(" AND i.item_type = 4"),
            "multi" => sql.push_str(" AND i.item_type = 5"),
            "exe" => sql.push_str(" AND i.ext = 'exe'"),
            "lnk" => sql.push_str(" AND i.ext = 'lnk'"),
            "script" => sql.push_str(" AND i.ext IN ('bat', 'cmd', 'com', 'ps1')"),
            _ => {}
        }

        let (category_sort, category_show_only) = if let Some(category_id) = filter.category_id {
            conn.query_row(
                "SELECT data FROM categories WHERE id = ?1",
                params![category_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(map_err)?
            .map(|value| {
                let data = parse_category_data(&value);
                (data.item_sort, data.item_show_only)
            })
            .unwrap_or_else(|| ("default".to_string(), "all".to_string()))
        } else {
            ("default".to_string(), "all".to_string())
        };
        if kind == "all" {
            match category_show_only.as_str() {
                "file" => sql.push_str(" AND i.item_type != 1"),
                "folder" => sql.push_str(" AND i.item_type = 1"),
                _ => {}
            }
        }
        let sort = filter
            .sort
            .as_deref()
            .unwrap_or(&category_sort)
            .to_string();
        let use_smart = sort == "smart";
        let rank_query = filter
            .query
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        sql.push_str(match sort.as_str() {
            "name" => " ORDER BY i.name COLLATE NOCASE ASC",
            "recent" => " ORDER BY COALESCE(i.last_open, 0) DESC, i.name COLLATE NOCASE ASC",
            "most" => " ORDER BY i.open_count DESC, i.name COLLATE NOCASE ASC",
            "size" => " ORDER BY i.size DESC, i.name COLLATE NOCASE ASC",
            "smart" => " ORDER BY i.name COLLATE NOCASE ASC",
            _ => " ORDER BY i.favorite DESC, i.sort_order ASC, i.name COLLATE NOCASE ASC",
        });
        if let Some(limit) = aggregate_limit.filter(|value| *value > 0) {
            if !use_smart {
                sql.push_str(&format!(" LIMIT {limit}"));
            }
        }

        let mut stmt = conn.prepare(&sql).map_err(map_err)?;
        let rows = stmt
            .query_map(params_from_iter(values), map_item)
            .map_err(map_err)?;
        let mut items = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_err)?;
        if use_smart {
            let now_ms = crate::now_millis();
            items.sort_by(|a, b| {
                smart_score(b, &rank_query, now_ms)
                    .partial_cmp(&smart_score(a, &rank_query, now_ms))
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
        }
        if dedupe_scope {
            // 同一个程序允许出现在多个分类；全局视图优先展示可编辑、分类更具体的记录，
            // 避免「所有工具」里显示的是内置只读记录。
            let mut category_meta = HashMap::<i64, (i64, String)>::new();
            {
                let mut stmt = conn
                    .prepare("SELECT id, type, name FROM categories")
                    .map_err(map_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                        ))
                    })
                    .map_err(map_err)?;
                for row in rows {
                    let (id, category_type, name) = row.map_err(map_err)?;
                    category_meta.insert(id, (category_type, name));
                }
            }
            let score = |item: &Item| -> i32 {
                match category_meta.get(&item.category_id) {
                    Some((CATEGORY_INSTALLED, _)) => 0,
                    Some((CATEGORY_FOLDER, _)) => 1,
                    Some((CATEGORY_NORMAL, name)) if name.trim() == "未分类" => 2,
                    Some(_) => 3,
                    None => 0,
                }
            };
            let mut index_by_key = HashMap::<String, usize>::new();
            let mut deduped = Vec::<Item>::new();
            for item in items {
                let key = item_dedupe_key(&item);
                if let Some(index) = index_by_key.get(&key).copied() {
                    if score(&item) > score(&deduped[index]) {
                        deduped[index] = item;
                    }
                } else {
                    index_by_key.insert(key, deduped.len());
                    deduped.push(item);
                }
            }
            items = deduped;
        }
        if use_smart {
            if let Some(limit) = aggregate_limit.filter(|value| *value > 0) {
                items.truncate(limit as usize);
            }
        }
        Ok(items)
    }

    /// 「所有工具」的计数：与全局列表使用同一套去重规则。
    pub fn count_unique_items(&self) -> Result<usize, String> {
        Ok(self.list_items(ItemFilter::default())?.len())
    }

    /// AI 一键分类使用：返回全部记录（不去重），包括已安装程序。
    pub fn list_all_items(&self) -> Result<Vec<Item>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {ITEM_COLUMNS}
                 FROM items i JOIN categories c ON c.id = i.category_id
                 ORDER BY c.sort_order ASC, i.sort_order ASC, i.id ASC"
            ))
            .map_err(map_err)?;
        let rows = stmt.query_map([], map_item).map_err(map_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)
    }

    /// AI 一键分类使用：按“项目类型 + 目标”分组，同一程序的不同分类记录放在一组。
    pub fn list_item_groups(&self) -> Result<Vec<Vec<Item>>, String> {
        let items = self.list_all_items()?;
        let mut groups: HashMap<String, Vec<Item>> = HashMap::new();
        for item in items {
            groups
                .entry(item_dedupe_key(&item))
                .or_default()
                .push(item);
        }
        let mut groups = groups.into_values().collect::<Vec<_>>();
        groups.sort_by(|left, right| {
            let a = left.first();
            let b = right.first();
            a.map(|item| item.name.to_lowercase())
                .cmp(&b.map(|item| item.name.to_lowercase()))
        });
        Ok(groups)
    }

    /// 把一条记录复制到另一个分类；已安装程序只读，但允许复制到普通分类。
    pub fn copy_item_to_category(&self, source_id: i64, category_id: i64) -> Result<i64, String> {
        let conn = self.lock()?;
        Self::copy_item_to_category_conn(&conn, source_id, category_id)
    }

    fn copy_item_to_category_conn(
        conn: &Connection,
        source_id: i64,
        category_id: i64,
    ) -> Result<i64, String> {
        let target_type =
            category_type(conn, category_id)?.ok_or_else(|| "目标分类不存在".to_string())?;
        if target_type == CATEGORY_INSTALLED {
            return Err("不能把项目复制到内置「已安装程序」分类".to_string());
        }
        if target_type == CATEGORY_AGGREGATE {
            return Err("聚合分类不能直接放入项目".to_string());
        }
        let source = conn
            .query_row(
                &format!(
                    "SELECT {ITEM_COLUMNS}
                     FROM items i JOIN categories c ON c.id = i.category_id
                     WHERE i.id = ?1"
                ),
                params![source_id],
                map_item,
            )
            .optional()
            .map_err(map_err)?
            .ok_or_else(|| "项目不存在".to_string())?;
        if category_contains_target(
            conn,
            category_id,
            source.item_type,
            &source.target,
            None,
        )? {
            return Err("目标分类已包含同一程序".to_string());
        }
        let sort_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM items",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        let origin_item_id = source.origin_item_id.unwrap_or(source.id);
        conn.execute(
            "INSERT INTO items
                (category_id, source_id, item_type, name, target, args, start_location,
                 run_as_admin, icon, html_icon, remark, relative_path, fixed_icon,
                 open_count, last_open, sort_order, ext, size, modified_at, favorite,
                 last_seen_at, created_at, keywords, company, product_name, file_version,
                 aliases, origin_item_id, ai_classified_at, ai_confidence, ai_category_id)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                     ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                     ?27, ?28, ?29, ?30)",
            params![
                category_id,
                source.item_type,
                source.name,
                source.target,
                source.args,
                source.start_location,
                if source.run_as_admin { 1 } else { 0 },
                source.icon,
                source.html_icon,
                source.remark,
                if source.relative_path { 1 } else { 0 },
                if source.fixed_icon { 1 } else { 0 },
                source.open_count,
                source.last_open,
                sort_order,
                source.ext,
                source.size,
                source.modified_at,
                if source.favorite { 1 } else { 0 },
                crate::now_millis(),
                crate::now_millis(),
                source.keywords,
                source.company,
                source.product_name,
                source.file_version,
                source.aliases,
                origin_item_id,
                source.ai_classified_at,
                source.ai_confidence,
                source.ai_category_id,
            ],
        )
        .map_err(map_err)?;
        Ok(conn.last_insert_rowid())
    }

    /// 找出可能重复的项目，按“同一目标重复收录 > 同产品 > 同名”优先级分组。
    /// 只给建议，不自动删除；`keep_id` 是推荐保留的记录。
    pub fn find_duplicates(&self) -> Result<Vec<DuplicateGroup>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {ITEM_COLUMNS}
                 FROM items i JOIN categories c ON c.id = i.category_id
                 WHERE i.item_type = 0 AND c.type <> ?1
                 ORDER BY i.name COLLATE NOCASE ASC"
            ))
            .map_err(map_err)?;
        let items = stmt
            .query_map(params![CATEGORY_INSTALLED], map_item)
            .map_err(map_err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(map_err)?;

        let mut handled = HashSet::<i64>::new();
        let mut groups = Vec::<DuplicateGroup>::new();

        let mut by_target: HashMap<String, Vec<&Item>> = HashMap::new();
        for item in &items {
            by_target
                .entry(
                    normalize_path(&item.target)
                        .replace('/', "\\")
                        .to_lowercase(),
                )
                .or_default()
                .push(item);
        }
        let mut target_groups: Vec<Vec<&Item>> = by_target
            .into_values()
            .filter(|group| group.len() >= 2)
            .collect();
        target_groups.sort_by(|a, b| b.len().cmp(&a.len()));
        for group in target_groups {
            if let Some(group) = duplicate_group(group, "同一目标被重复收录", &mut handled) {
                groups.push(group);
            }
        }

        let mut by_product: HashMap<String, Vec<&Item>> = HashMap::new();
        for item in &items {
            if handled.contains(&item.id) {
                continue;
            }
            let company = item.company.trim().to_lowercase();
            let product = item.product_name.trim().to_lowercase();
            if company.is_empty() || product.is_empty() {
                continue;
            }
            by_product
                .entry(format!("{company}|{product}"))
                .or_default()
                .push(item);
        }
        for (_, group) in by_product {
            let distinct_targets = group
                .iter()
                .map(|item| item.target.to_lowercase())
                .collect::<HashSet<_>>();
            if distinct_targets.len() < 2 {
                continue;
            }
            if let Some(group) = duplicate_group(group, "同一产品的不同路径或版本", &mut handled) {
                groups.push(group);
            }
        }

        let mut by_name: HashMap<String, Vec<&Item>> = HashMap::new();
        for item in &items {
            if handled.contains(&item.id) {
                continue;
            }
            let canonical = canonical_name(&item.name);
            if canonical.chars().count() < 2 {
                continue;
            }
            by_name.entry(canonical).or_default().push(item);
        }
        for (_, group) in by_name {
            let distinct_targets = group
                .iter()
                .map(|item| item.target.to_lowercase())
                .collect::<HashSet<_>>();
            if distinct_targets.len() < 2 {
                continue;
            }
            if let Some(group) = duplicate_group(group, "名称相同，可能重复", &mut handled) {
                groups.push(group);
            }
        }

        groups.sort_by(|a, b| b.items.len().cmp(&a.items.len()));
        groups.truncate(60);
        Ok(groups)
    }

    pub fn get_item(&self, id: i64) -> Result<Item, String> {
        let conn = self.lock()?;
        conn.query_row(
            &format!(
                "SELECT {ITEM_COLUMNS}
                 FROM items i JOIN categories c ON c.id = i.category_id
                 WHERE i.id = ?1"
            ),
            params![id],
            map_item,
        )
        .map_err(map_err)
    }

    pub fn add_item(&self, input: ItemInput) -> Result<Item, String> {
        let conn = self.lock()?;
        let target_type = category_type(&conn, input.category_id)?;
        match target_type {
            Some(CATEGORY_INSTALLED) => return Err(INSTALLED_ITEM_READONLY.to_string()),
            Some(CATEGORY_AGGREGATE) => {
                return Err("聚合分类不能直接放入项目".to_string())
            }
            Some(_) => {}
            None => return Err("目标分类不存在".to_string()),
        }
        let item_type = input.item_type.unwrap_or(ITEM_FILE);
        let target = input.target.trim().to_string();
        if target.is_empty() {
            return Err("项目目标不能为空".to_string());
        }
        if category_contains_target(&conn, input.category_id, item_type, &target, None)? {
            return Err("该分类已包含同一程序".to_string());
        }
        let remark = input
            .remark
            .as_deref()
            .map(clean_shared_remark)
            .unwrap_or_default();
        let stem = Path::new(&target)
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| target.clone());
        let ext = item_ext(&target, item_type);
        let description = if item_type == ITEM_FILE {
            Some(crate::platform::describe_tool(&target, &stem, &ext))
        } else {
            None
        };
        let name = if input.name.trim().is_empty() {
            description
                .as_ref()
                .map(|value| value.name.clone())
                .unwrap_or_else(|| item_name(&target, item_type))
        } else {
            input.name.trim().to_string()
        };
        let keywords = crate::pinyin::append_keywords(
            &description
                .as_ref()
                .map(|value| value.keywords.clone())
                .unwrap_or_else(|| name.to_lowercase()),
            &name,
        );
        let aliases = normalize_aliases(input.aliases.as_deref().unwrap_or(""));
        let company = description
            .as_ref()
            .map(|value| value.company.clone())
            .unwrap_or_default();
        let product_name = description
            .as_ref()
            .map(|value| value.product_name.clone())
            .unwrap_or_default();
        let file_version = description
            .as_ref()
            .map(|value| value.file_version.clone())
            .unwrap_or_default();
        let (size, modified_at) = if matches!(item_type, ITEM_FILE | ITEM_FOLDER) {
            let metadata = std::fs::metadata(&target).ok();
            (
                metadata.as_ref().map(|value| value.len() as i64).unwrap_or(0),
                metadata
                    .and_then(|value| value.modified().ok())
                    .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|value| value.as_secs() as i64)
                    .unwrap_or(0),
            )
        } else {
            (0, 0)
        };
        let sort_order: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM items",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        conn.execute(
            "INSERT INTO items
                (category_id, source_id, item_type, name, target, args, start_location,
                 run_as_admin, icon, html_icon, remark, relative_path, fixed_icon,
                 sort_order, ext, size, modified_at, keywords, company, product_name,
                 file_version, aliases, last_seen_at, created_at)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, 0, ?22)",
            params![
                input.category_id,
                item_type,
                name,
                target,
                input.args.unwrap_or_default(),
                input.start_location.unwrap_or_default(),
                if input.run_as_admin.unwrap_or(false) { 1 } else { 0 },
                input.icon,
                input.html_icon,
                remark,
                if input.relative_path.unwrap_or(false) { 1 } else { 0 },
                if input.fixed_icon.unwrap_or(false) { 1 } else { 0 },
                sort_order,
                ext,
                size,
                modified_at,
                keywords,
                company,
                product_name,
                file_version,
                aliases,
                crate::now_millis(),
            ],
        )
        .map_err(map_err)?;
        let id = conn.last_insert_rowid();
        let origin_item_id: i64 = conn
            .query_row(
                "SELECT MIN(id) FROM items WHERE item_type = ?1 AND LOWER(target) = LOWER(?2)",
                params![item_type, target],
                |row| row.get(0),
            )
            .unwrap_or(id);
        conn.execute(
            "UPDATE items SET origin_item_id = ?1 WHERE id = ?2",
            params![origin_item_id, id],
        )
        .map_err(map_err)?;
        if remark.is_empty() {
            inherit_shared_remark(&conn, item_type, &target)?;
        } else {
            write_shared_remark(&conn, item_type, &target, &remark)?;
        }
        drop(conn);
        self.get_item(id)
    }

    pub fn update_item(&self, id: i64, input: ItemInput) -> Result<Item, String> {
        let conn = self.lock()?;
        let current_type = item_category_type(&conn, id)?.ok_or_else(|| "项目不存在".to_string())?;
        if current_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        let (old_category_id, old_ai_category_id, old_item_type, old_target): (
            i64,
            Option<i64>,
            i64,
            String,
        ) = conn
            .query_row(
                "SELECT category_id, ai_category_id, item_type, target FROM items WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(map_err)?;
        if let Some(ai_category_id) = old_ai_category_id {
            if old_category_id != input.category_id || ai_category_id != input.category_id {
                Self::record_ai_rejection_conn(
                    &conn,
                    &item_dedupe_key_parts(old_item_type, &old_target),
                    ai_category_id,
                )?;
            }
        }
        let target_type = category_type(&conn, input.category_id)?
            .ok_or_else(|| "目标分类不存在".to_string())?;
        if target_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        if target_type == CATEGORY_AGGREGATE {
            return Err("聚合分类不能直接放入项目".to_string());
        }
        let item_type = input.item_type.unwrap_or(ITEM_FILE);
        let target = input.target.trim().to_string();
        if target.is_empty() {
            return Err("项目目标不能为空".to_string());
        }
        if category_contains_target(
            &conn,
            input.category_id,
            item_type,
            &target,
            Some(id),
        )? {
            return Err("目标分类已包含同一程序".to_string());
        }
        let remark = input
            .remark
            .as_deref()
            .map(clean_shared_remark)
            .unwrap_or_default();
        let stem = Path::new(&target)
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| target.clone());
        let ext = item_ext(&target, item_type);
        let description = if item_type == ITEM_FILE {
            Some(crate::platform::describe_tool(&target, &stem, &ext))
        } else {
            None
        };
        let name = if input.name.trim().is_empty() {
            description
                .as_ref()
                .map(|value| value.name.clone())
                .unwrap_or_else(|| item_name(&target, item_type))
        } else {
            input.name.trim().to_string()
        };
        let keywords = crate::pinyin::append_keywords(
            &description
                .as_ref()
                .map(|value| value.keywords.clone())
                .unwrap_or_else(|| name.to_lowercase()),
            &name,
        );
        let aliases = normalize_aliases(input.aliases.as_deref().unwrap_or(""));
        let company = description
            .as_ref()
            .map(|value| value.company.clone())
            .unwrap_or_default();
        let product_name = description
            .as_ref()
            .map(|value| value.product_name.clone())
            .unwrap_or_default();
        let file_version = description
            .as_ref()
            .map(|value| value.file_version.clone())
            .unwrap_or_default();
        let (size, modified_at) = if matches!(item_type, ITEM_FILE | ITEM_FOLDER) {
            let metadata = std::fs::metadata(&target).ok();
            (
                metadata.as_ref().map(|value| value.len() as i64).unwrap_or(0),
                metadata
                    .and_then(|value| value.modified().ok())
                    .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|value| value.as_secs() as i64)
                    .unwrap_or(0),
            )
        } else {
            (0, 0)
        };
        let same_target = item_type == old_item_type && target.eq_ignore_ascii_case(&old_target);
        conn.execute(
            "UPDATE items SET category_id = ?1, item_type = ?2, name = ?3, target = ?4,
                    args = ?5, start_location = ?6, run_as_admin = ?7, icon = ?8,
                    html_icon = ?9, remark = ?10, relative_path = ?11, fixed_icon = ?12,
                    ext = ?13, size = ?14, modified_at = ?15, keywords = ?16, company = ?17,
                    product_name = ?18, file_version = ?19, aliases = ?20
             WHERE id = ?21",
            params![
                input.category_id,
                item_type,
                name,
                target,
                input.args.unwrap_or_default(),
                input.start_location.unwrap_or_default(),
                if input.run_as_admin.unwrap_or(false) { 1 } else { 0 },
                input.icon,
                input.html_icon,
                remark.clone(),
                if input.relative_path.unwrap_or(false) { 1 } else { 0 },
                if input.fixed_icon.unwrap_or(false) { 1 } else { 0 },
                ext,
                size,
                modified_at,
                keywords,
                company,
                product_name,
                file_version,
                aliases,
                id
            ],
        )
        .map_err(map_err)?;
        if !same_target {
            // 目标或类型变了，旧的“可更新”标记不再可信，等下一次检测重新计算。
            conn.execute(
                "UPDATE items SET latest_version = '' WHERE id = ?1",
                params![id],
            )
            .map_err(map_err)?;
        }
        let origin_item_id: i64 = conn
            .query_row(
                "SELECT MIN(id) FROM items WHERE item_type = ?1 AND LOWER(target) = LOWER(?2)",
                params![item_type, target],
                |row| row.get(0),
            )
            .unwrap_or(id);
        conn.execute(
            "UPDATE items SET origin_item_id = ?1 WHERE id = ?2",
            params![origin_item_id, id],
        )
        .map_err(map_err)?;
        write_shared_remark(&conn, item_type, &target, &remark)?;
        drop(conn);
        self.get_item(id)
    }

    pub fn delete_item(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        let category_type =
            item_category_type(&conn, id)?.ok_or_else(|| "项目不存在".to_string())?;
        if category_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        let feedback: Option<(i64, String, Option<i64>)> = conn
            .query_row(
                "SELECT item_type, target, ai_category_id FROM items WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(map_err)?;
        if let Some((item_type, target, Some(ai_category_id))) = feedback {
            Self::record_ai_rejection_conn(
                &conn,
                &item_dedupe_key_parts(item_type, &target),
                ai_category_id,
            )?;
        }
        conn.execute("DELETE FROM items WHERE id = ?1", params![id])
            .map_err(map_err)?;
        Ok(())
    }

    /// 批量删除。`remove_duplicates` 为 true 时，同一“项目类型 + 目标路径”
    /// 的隐藏重复记录也会一起删除，避免全局视图删除后重复项重新出现。
    pub fn delete_items(&self, ids: &[i64], remove_duplicates: bool) -> Result<usize, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let transaction = conn.transaction().map_err(map_err)?;
        let mut selected: Vec<(i64, String, Option<i64>)> = Vec::new();
        for id in ids {
            let row = transaction
                .query_row(
                    "SELECT i.item_type, i.target, c.type, i.ai_category_id
                     FROM items i JOIN categories c ON c.id = i.category_id
                     WHERE i.id = ?1",
                    params![id],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, Option<i64>>(3)?,
                        ))
                    },
                )
                .optional()
                .map_err(map_err)?;
            if let Some((item_type, target, category_type, ai_category_id)) = row {
                if category_type == CATEGORY_INSTALLED {
                    return Err(INSTALLED_ITEM_READONLY.to_string());
                }
                selected.push((item_type, target, ai_category_id));
            }
        }

        let mut delete_ids: HashSet<i64> = HashSet::new();
        if remove_duplicates {
            let keys: HashSet<String> = selected
                .iter()
                .map(|(item_type, target, _)| item_dedupe_key_parts(*item_type, target))
                .collect();
            {
                let mut stmt = transaction
                    .prepare(
                        "SELECT i.id, i.item_type, i.target, c.type
                         FROM items i JOIN categories c ON c.id = i.category_id",
                    )
                    .map_err(map_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    })
                    .map_err(map_err)?;
                for row in rows {
                    let (id, item_type, target, category_type) = row.map_err(map_err)?;
                    if category_type == CATEGORY_INSTALLED {
                        continue;
                    }
                    if keys.contains(&item_dedupe_key_parts(item_type, &target)) {
                        delete_ids.insert(id);
                    }
                }
            }
        } else {
            delete_ids.extend(ids.iter().copied());
        }

        let mut removed = 0usize;
        for (item_type, target, ai_category_id) in &selected {
            if let Some(ai_category_id) = ai_category_id {
                Self::record_ai_rejection_conn(
                    &transaction,
                    &item_dedupe_key_parts(*item_type, target),
                    *ai_category_id,
                )?;
            }
        }
        for id in delete_ids {
            removed += transaction
                .execute("DELETE FROM items WHERE id = ?1", params![id])
                .map_err(map_err)?;
        }
        transaction.commit().map_err(map_err)?;
        Ok(removed)
    }

    pub fn toggle_favorite(&self, id: i64) -> Result<bool, String> {
        let conn = self.lock()?;
        let current: i64 = conn
            .query_row(
                "SELECT favorite FROM items WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .map_err(map_err)?;
        let next = if current == 0 { 1 } else { 0 };
        // 同一程序的多个分类副本共享收藏状态，避免全局去重后显示不一致。
        conn.execute(
            "UPDATE items SET favorite = ?1
             WHERE COALESCE(origin_item_id, id) = (
                SELECT COALESCE(origin_item_id, id) FROM items WHERE id = ?2
             )",
            params![next, id],
        )
        .map_err(map_err)?;
        Ok(next == 1)
    }

    pub fn record_launch(&self, id: i64) -> Result<(), String> {
        let conn = self.lock()?;
        // 同一程序的所有副本共享启动次数和最近启动时间，取组内最大值再加一。
        conn.execute(
            "UPDATE items
             SET open_count = (
                    SELECT MAX(open_count) + 1 FROM items
                    WHERE COALESCE(origin_item_id, id) = (
                        SELECT COALESCE(origin_item_id, id) FROM items WHERE id = ?1
                    )
                 ),
                 last_open = ?2
             WHERE COALESCE(origin_item_id, id) = (
                SELECT COALESCE(origin_item_id, id) FROM items WHERE id = ?1
             )",
            params![id, crate::now_millis()],
        )
        .map_err(map_err)?;
        Ok(())
    }

    /// 批量写入 AI 生成的备注；同一个程序的所有分类记录共用一条备注。
    pub fn set_item_remarks(&self, updates: &[(i64, String)]) -> Result<usize, String> {
        if updates.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let transaction = conn.transaction().map_err(map_err)?;
        let mut updated = 0usize;
        for (id, remark) in updates {
            let item = transaction
                .query_row(
                    "SELECT item_type, target FROM items WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
                .map_err(map_err)?;
            let Some((item_type, target)) = item else {
                continue;
            };
            write_shared_remark(
                &transaction,
                item_type,
                &target,
                &clean_shared_remark(remark),
            )?;
            updated += 1;
        }
        transaction.commit().map_err(map_err)?;
        Ok(updated)
    }

    // ---------- AI 分类：运行记录、缓存、反馈、应用与撤销 ----------

    pub fn save_ai_run(&self, plan: &AiClassifyPlan) -> Result<(), String> {
        let conn = self.lock()?;
        let plan_json = serde_json::to_string(plan).map_err(|error| error.to_string())?;
        conn.execute(
            "INSERT INTO ai_runs
                (run_id, mode, status, total, categories_version, plan_json, result_json,
                 undo_json, created_at, updated_at)
             VALUES (?1, ?2, 'planned', ?3, ?4, ?5, '{}', '{}', ?6, ?6)
             ON CONFLICT(run_id) DO UPDATE SET
                mode = excluded.mode,
                status = 'planned',
                total = excluded.total,
                categories_version = excluded.categories_version,
                plan_json = excluded.plan_json,
                updated_at = excluded.updated_at",
            params![
                plan.run_id,
                plan.mode,
                plan.total as i64,
                plan.categories_version,
                plan_json,
                plan.created_at
            ],
        )
        .map_err(map_err)?;
        Ok(())
    }

    pub fn load_ai_run(&self, run_id: &str) -> Result<Option<AiClassifyPlan>, String> {
        let conn = self.lock()?;
        let value: Option<String> = conn
            .query_row(
                "SELECT plan_json FROM ai_runs WHERE run_id = ?1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?;
        Ok(value.and_then(|raw| serde_json::from_str(&raw).ok()))
    }

    pub fn set_ai_run_status(&self, run_id: &str, status: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE ai_runs SET status = ?1, updated_at = ?2 WHERE run_id = ?3",
            params![status, crate::now_millis(), run_id],
        )
        .map_err(map_err)?;
        Ok(())
    }

    /// 最近一次成功应用、且还没被撤销的分类计划；应用重启后仍可撤销。
    pub fn latest_applied_ai_run(&self) -> Result<Option<String>, String> {
        let conn = self.lock()?;
        let run_id: Option<String> = conn
            .query_row(
                "SELECT run_id FROM ai_runs WHERE status = 'applied'
                 ORDER BY updated_at DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?;
        Ok(run_id)
    }

    pub fn get_ai_cache(
        &self,
        target_key: &str,
        categories_version: &str,
    ) -> Result<Option<AiCacheEntry>, String> {
        let conn = self.lock()?;
        let row: Option<(Option<i64>, String, f64, String, String)> = conn
            .query_row(
                "SELECT category_id, category_name, confidence, reason, alternatives
                 FROM ai_cache WHERE target_key = ?1 AND categories_version = ?2",
                params![target_key, categories_version],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()
            .map_err(map_err)?;
        Ok(row.and_then(
            |(category_id, category_name, confidence, reason, alternatives)| {
                category_id.map(|category_id| AiCacheEntry {
                    category_id,
                    category_name,
                    confidence,
                    reason,
                    alternatives: serde_json::from_str::<Vec<String>>(&alternatives)
                        .unwrap_or_default(),
                })
            },
        ))
    }

    pub fn put_ai_cache(
        &self,
        target_key: &str,
        categories_version: &str,
        category_id: i64,
        category_name: &str,
        confidence: f64,
        reason: &str,
        alternatives: &[String],
    ) -> Result<(), String> {
        let conn = self.lock()?;
        let alternatives = serde_json::to_string(alternatives).unwrap_or_else(|_| "[]".to_string());
        conn.execute(
            "INSERT INTO ai_cache
                (target_key, categories_version, category_id, category_name, confidence, reason,
                 alternatives, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(target_key, categories_version) DO UPDATE SET
                category_id = excluded.category_id,
                category_name = excluded.category_name,
                confidence = excluded.confidence,
                reason = excluded.reason,
                alternatives = excluded.alternatives,
                updated_at = excluded.updated_at",
            params![
                target_key,
                categories_version,
                category_id,
                category_name,
                confidence,
                reason,
                alternatives,
                crate::now_millis()
            ],
        )
        .map_err(map_err)?;
        Ok(())
    }

    pub fn ai_rejected_categories(&self, target_key: &str) -> Result<Vec<i64>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT category_id FROM ai_rejections WHERE target_key = ?1")
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![target_key], |row| row.get::<_, i64>(0))
            .map_err(map_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)
    }

    pub fn record_ai_rejection(
        &self,
        target_key: &str,
        category_id: i64,
    ) -> Result<(), String> {
        let conn = self.lock()?;
        Self::record_ai_rejection_conn(&conn, target_key, category_id)
    }

    fn record_ai_rejection_conn(
        conn: &Connection,
        target_key: &str,
        category_id: i64,
    ) -> Result<(), String> {
        conn.execute(
            "INSERT INTO ai_rejections (target_key, category_id, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(target_key, category_id) DO UPDATE SET created_at = excluded.created_at",
            params![target_key, category_id, crate::now_millis()],
        )
        .map_err(map_err)?;
        Ok(())
    }

    pub fn apply_ai_plan(
        &self,
        run_id: &str,
        decisions: &[AiDecision],
        allow_new_categories: bool,
        max_new_categories: i64,
    ) -> Result<AiApplyResult, String> {
        let mut conn = self.lock()?;
        let plan_json: String = conn
            .query_row(
                "SELECT plan_json FROM ai_runs WHERE run_id = ?1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .ok_or_else(|| "分类计划不存在或已过期".to_string())?;
        let plan: AiClassifyPlan =
            serde_json::from_str(&plan_json).map_err(|error| format!("分类计划解析失败：{error}"))?;
        let plan_items = plan.items.clone();

        let decisions = if decisions.is_empty() {
            plan_items
                .iter()
                .filter(|item| item.category_id != -1 && item.status != "skipped_unknown")
                .map(|item| AiDecision {
                    item_id: item.item_id,
                    category_id: item.category_id,
                    category_name: item.category_name.clone(),
                    remark: item.remark.clone(),
                    accept: Some(true),
                })
                .collect::<Vec<_>>()
        } else {
            decisions.to_vec()
        };
        if decisions.is_empty() {
            return Err("没有可应用的分项".to_string());
        }

        let transaction = conn.transaction().map_err(map_err)?;
        let mut categories: Vec<(i64, String, i64)> = {
            let mut stmt = transaction
                .prepare("SELECT id, name, type FROM categories")
                .map_err(map_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                })
                .map_err(map_err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)?
        };

        let mut result = AiApplyResult {
            run_id: run_id.to_string(),
            total: decisions.len(),
            ..Default::default()
        };
        let mut created_items = Vec::<i64>::new();
        let mut created_categories = Vec::<i64>::new();
        let mut remark_backups = std::collections::HashMap::<i64, String>::new();
        let max_new = max_new_categories.clamp(0, 256) as usize;

        for decision in &decisions {
            let Some(plan_item) = plan_items
                .iter()
                .find(|item| item.item_id == decision.item_id)
                .cloned()
            else {
                result.failed += 1;
                if result.errors.len() < 10 {
                    result.errors.push(format!("项目 {} 不在本次计划中", decision.item_id));
                }
                continue;
            };
            if !decision.accept.unwrap_or(true) {
                continue;
            }
            if decision.category_id == -1 {
                result.skipped_unknown += 1;
                continue;
            }
            let category_count_before = categories.len();
            let category_id = match resolve_ai_category_conn(
                &transaction,
                &mut categories,
                decision.category_id,
                &decision.category_name,
                allow_new_categories,
                max_new,
                created_categories.len(),
            ) {
                Ok(id) => id,
                Err(error) => {
                    result.failed += 1;
                    if result.errors.len() < 10 {
                        result.errors.push(format!("「{}」：{error}", plan_item.name));
                    }
                    continue;
                }
            };
            if categories.len() > category_count_before {
                created_categories.push(category_id);
            }
            if ai_category_rejected(&transaction, &plan_item.target_key, category_id)? {
                result.skipped_unknown += 1;
                continue;
            }
            if category_contains_target(
                &transaction,
                category_id,
                plan_item.item_type,
                &plan_item.target,
                None,
            )? {
                result.skipped_existing += 1;
                continue;
            }
            match Self::copy_item_to_category_conn(
                &transaction,
                plan_item.source_item_id,
                category_id,
            ) {
                Ok(new_id) => {
                    created_items.push(new_id);
                    let remark = if !decision.remark.trim().is_empty() {
                        decision.remark.clone()
                    } else {
                        plan_item.remark.clone()
                    };
                    if !remark.trim().is_empty() {
                        // 备注是同一程序所有副本共享的：只要任意副本已有备注就不再覆盖，
                        // 避免当前副本为空时把用户在别的分类里写好的备注冲掉。
                        let existing = find_shared_remark(
                            &transaction,
                            plan_item.item_type,
                            &plan_item.target,
                        )?;
                        if existing.trim().is_empty() {
                            for id in matching_item_ids(
                                &transaction,
                                plan_item.item_type,
                                &plan_item.target,
                            )? {
                                let previous: String = transaction
                                    .query_row(
                                        "SELECT remark FROM items WHERE id = ?1",
                                        params![id],
                                        |row| row.get(0),
                                    )
                                    .unwrap_or_default();
                                remark_backups.entry(id).or_insert(previous);
                            }
                            let updated = write_shared_remark(
                                &transaction,
                                plan_item.item_type,
                                &plan_item.target,
                                &clean_shared_remark(&remark),
                            )?;
                            if updated > 0 {
                                result.remarked += 1;
                            }
                        }
                    }
                    // 新建副本如果自身备注为空，补上同程序已有的共享备注，
                    // 保证同一程序在各分类里的备注保持一致。
                    inherit_shared_remark(&transaction, plan_item.item_type, &plan_item.target)?;
                    transaction
                        .execute(
                            "UPDATE items SET ai_classified_at = ?1, ai_confidence = ?2,
                                    ai_category_id = ?3 WHERE id = ?4",
                            params![
                                crate::now_millis(),
                                plan_item.confidence,
                                category_id,
                                new_id
                            ],
                        )
                        .map_err(map_err)?;
                    record_ai_feedback_conn(
                        &transaction,
                        &plan_item.target_key,
                        &plan_item.product_family,
                        category_id,
                        "accepted",
                    )?;
                    result.applied += 1;
                }
                Err(error) => {
                    if error.contains("已包含同一程序") {
                        result.skipped_existing += 1;
                    } else {
                        result.failed += 1;
                        if result.errors.len() < 10 {
                            result.errors
                                .push(format!("「{}」：{error}", plan_item.name));
                        }
                    }
                }
            }
        }

        // 新建了分类却没有任何副本落进去（例如源记录已失效）时，不要留下空分类。
        let mut kept_categories = Vec::<i64>::new();
        for id in created_categories {
            let item_count: i64 = transaction
                .query_row(
                    "SELECT COUNT(*) FROM items WHERE category_id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .map_err(map_err)?;
            if item_count == 0 {
                let removed = transaction
                    .execute(
                        "DELETE FROM categories
                         WHERE id = ?1 AND type = ?2
                           AND NOT EXISTS (SELECT 1 FROM items WHERE category_id = ?1)
                           AND NOT EXISTS (SELECT 1 FROM categories WHERE parent_id = ?1)",
                        params![id, CATEGORY_NORMAL],
                    )
                    .map_err(map_err)?;
                if removed == 0 {
                    kept_categories.push(id);
                }
            } else {
                kept_categories.push(id);
            }
        }
        let created_categories = kept_categories;

        result.created_items = created_items.clone();
        result.created_categories = created_categories.clone();
        let undo = json!({
            "items": created_items,
            "categories": created_categories,
            "remarks": remark_backups
                .iter()
                .map(|(id, remark)| json!({"id": id, "remark": remark}))
                .collect::<Vec<_>>(),
        });
        let result_json = serde_json::to_string(&result).map_err(|error| error.to_string())?;
        transaction
            .execute(
                "UPDATE ai_runs SET status = 'applied', result_json = ?1, undo_json = ?2,
                        updated_at = ?3 WHERE run_id = ?4",
                params![
                    result_json,
                    undo.to_string(),
                    crate::now_millis(),
                    run_id
                ],
            )
            .map_err(map_err)?;
        transaction.commit().map_err(map_err)?;
        Ok(result)
    }

    pub fn undo_ai_run(&self, run_id: &str) -> Result<AiApplyResult, String> {
        let mut conn = self.lock()?;
        let undo_json: Option<String> = conn
            .query_row(
                "SELECT undo_json FROM ai_runs WHERE run_id = ?1",
                params![run_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?;
        let Some(raw) = undo_json else {
            return Err("没有可撤销的 AI 分类记录".to_string());
        };
        let undo: JsonValue =
            serde_json::from_str(&raw).map_err(|error| format!("撤销记录解析失败：{error}"))?;
        let item_ids = undo
            .get("items")
            .and_then(|value| serde_json::from_value::<Vec<i64>>(value.clone()).ok())
            .unwrap_or_default();
        let category_ids = undo
            .get("categories")
            .and_then(|value| serde_json::from_value::<Vec<i64>>(value.clone()).ok())
            .unwrap_or_default();
        let remarks = undo
            .get("remarks")
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| {
                Some((
                    entry.get("id")?.as_i64()?,
                    entry.get("remark")?.as_str()?.to_string(),
                ))
            })
            .collect::<Vec<_>>();

        let transaction = conn.transaction().map_err(map_err)?;
        let mut restored_remarks = 0usize;
        for (id, remark) in remarks {
            restored_remarks += transaction
                .execute(
                    "UPDATE items SET remark = ?1 WHERE id = ?2 AND remark <> ?1",
                    params![remark, id],
                )
                .map_err(map_err)?;
        }
        let mut removed_items = 0usize;
        for id in item_ids {
            let placement: Option<(i64, Option<i64>)> = transaction
                .query_row(
                    "SELECT category_id, ai_category_id FROM items WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(map_err)?;
            if let Some((category_id, Some(ai_category_id))) = placement {
                if category_id != ai_category_id {
                    // 用户已经把这份 AI 副本移到别处，撤销时保留用户的调整。
                    continue;
                }
            }
            removed_items += transaction
                .execute("DELETE FROM items WHERE id = ?1", params![id])
                .map_err(map_err)?;
        }
        let mut removed_categories = Vec::<i64>::new();
        for id in category_ids {
            let removed = transaction
                .execute(
                    "DELETE FROM categories
                     WHERE id = ?1 AND type = ?2
                       AND NOT EXISTS (SELECT 1 FROM items WHERE category_id = ?1)",
                    params![id, CATEGORY_NORMAL],
                )
                .map_err(map_err)?;
            if removed > 0 {
                removed_categories.push(id);
            }
        }
        transaction
            .execute(
                "UPDATE ai_runs SET status = 'undone', updated_at = ?1 WHERE run_id = ?2",
                params![crate::now_millis(), run_id],
            )
            .map_err(map_err)?;
        transaction.commit().map_err(map_err)?;
        Ok(AiApplyResult {
            run_id: run_id.to_string(),
            applied: removed_items,
            remarked: restored_remarks,
            created_categories: removed_categories,
            ..Default::default()
        })
    }

    /// 移动项目到目标分类并落到指定位置。
    ///
    /// 拖拽落点用 `before_id` / `after_id` 描述：插到该项目之前或之后，
    /// 两者都不传则追加到末尾。`sort_order` 按「可见行」维护：同一个程序
    /// 在不同分类里的副本在「所有工具」里只占一行，整组副本共用一个序号，
    /// 落点也必须相对整组计算，否则拖到某个副本记录附近时会落到别的行。
    pub fn move_item(
        &self,
        id: i64,
        category_id: i64,
        before_id: Option<i64>,
        after_id: Option<i64>,
    ) -> Result<(), String> {
        if before_id.is_some() && after_id.is_some() {
            return Err("before_id 与 after_id 不能同时指定".to_string());
        }
        let mut conn = self.lock()?;
        let current: (i64, Option<i64>, i64, i64, String, Option<i64>, i64) = conn
            .query_row(
                "SELECT i.category_id, i.source_id, c.type, i.item_type, i.target, i.ai_category_id,
                        i.favorite
                 FROM items i JOIN categories c ON c.id = i.category_id
                 WHERE i.id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )
            .optional()
            .map_err(map_err)?
            .ok_or_else(|| "项目不存在".to_string())?;
        if current.2 == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        if let Some(ai_category_id) = current.5 {
            if ai_category_id != category_id {
                Self::record_ai_rejection_conn(
                    &conn,
                    &item_dedupe_key_parts(current.3, &current.4),
                    ai_category_id,
                )?;
            }
        }
        let target_type =
            category_type(&conn, category_id)?.ok_or_else(|| "目标分类不存在".to_string())?;
        if target_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        if target_type == CATEGORY_AGGREGATE {
            return Err("聚合分类不能直接放入项目".to_string());
        }
        // 只在真正换分类时才检查目标分类是否已有同一程序；同分类内调整顺序不会
        // 新增副本，库里原本存在的重复记录不应阻止拖拽排序。
        if current.0 != category_id
            && category_contains_target(&conn, category_id, current.3, &current.4, Some(id))?
        {
            return Err("目标分类已包含同一程序".to_string());
        }

        // 拖拽落点按「可见行」计算：同一程序（项目类型 + 目标）在不同分类里的
        // 副本在「所有工具」中被去重成一行，排序只能相对这一行来做。
        let dragged_key = item_dedupe_key_parts(current.3, &current.4);

        let anchor = before_id.or(after_id);
        let mut anchor_key: Option<String> = None;
        if let Some(anchor_id) = anchor {
            let anchor_row: (i64, i64, String) = conn
                .query_row(
                    "SELECT favorite, item_type, target FROM items WHERE id = ?1",
                    params![anchor_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()
                .map_err(map_err)?
                .ok_or_else(|| "目标项目不存在".to_string())?;
            // 收藏项目固定排在最前面，跨收藏分组拖拽会被排序规则立刻推回去。
            if (anchor_row.0 != 0) != (current.6 != 0) {
                return Err("收藏项目固定排在前面，取消收藏后再调整顺序".to_string());
            }
            let key = item_dedupe_key_parts(anchor_row.1, &anchor_row.2);
            // 拖到同一程序的其他副本上，可见位置不变。
            if key == dragged_key {
                return Ok(());
            }
            anchor_key = Some(key);
        }

        // 跨分类移动自动扫描项目时脱离扫描源，否则下一次扫描会把分类改回去。
        let detach_source = current.0 != category_id && current.1.is_some();
        let transaction = conn.transaction().map_err(map_err)?;
        transaction
            .execute(
                "UPDATE items
                 SET category_id = ?1,
                     source_id = CASE WHEN ?2 = 1 THEN NULL ELSE source_id END
                 WHERE id = ?3",
                params![category_id, if detach_source { 1 } else { 0 }, id],
            )
            .map_err(map_err)?;
        // 按视图顺序把其余项目归并成「可见行」：收藏在前，其次手动序号，最后名称；
        // 同一程序的多条副本合并为一行，行的位置取其中最先出现的那条。
        let mut rows: Vec<(String, Vec<i64>)> = Vec::new();
        {
            let mut stmt = transaction
                .prepare(
                    "SELECT id, item_type, target FROM items
                     WHERE id != ?1
                     ORDER BY favorite DESC, sort_order ASC, name COLLATE NOCASE ASC, id ASC",
                )
                .map_err(map_err)?;
            let iter = stmt
                .query_map(params![id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(map_err)?;
            let mut positions = HashMap::<String, usize>::new();
            for entry in iter {
                let (item_id, item_type, target) = entry.map_err(map_err)?;
                let key = item_dedupe_key_parts(item_type, &target);
                match positions.get(&key) {
                    Some(position) => rows[*position].1.push(item_id),
                    None => {
                        positions.insert(key.clone(), rows.len());
                        rows.push((key, vec![item_id]));
                    }
                }
            }
        }
        // 拖拽项自身先并回它所在的「可见行」，整行一起移动；不能只把这一条记录
        // 单独插进去，否则同一个程序会被拆成两组序号，去重后仍停在原位置。
        let mut dragged_ids = vec![id];
        if let Some(index) = rows.iter().position(|(key, _)| key == &dragged_key) {
            let (_, ids) = rows.remove(index);
            dragged_ids.extend(ids);
        }
        let position = match anchor_key.as_deref() {
            Some(key) => {
                let index = rows
                    .iter()
                    .position(|(entry, _)| entry == key)
                    .ok_or_else(|| "目标项目不存在".to_string())?;
                if after_id.is_some() {
                    index + 1
                } else {
                    index
                }
            }
            None => rows.len(),
        };
        rows.insert(position, (dragged_key, dragged_ids));
        // 每一行（含它的所有副本）共用一个序号，保证各视图的顺序一致。
        {
            let mut update = transaction
                .prepare("UPDATE items SET sort_order = ?1 WHERE id = ?2")
                .map_err(map_err)?;
            for (index, (_, ids)) in rows.iter().enumerate() {
                let value = index as i64 + 1;
                for item_id in ids {
                    update
                        .execute(params![value, item_id])
                        .map_err(map_err)?;
                }
            }
        }
        transaction.commit().map_err(map_err)?;
        Ok(())
    }

    /// 批量移动项目到目标分类。跨分类移动的自动扫描项目会转为手动项目，
    /// 避免下一次扫描时被移回原分类。
    pub fn move_items(&self, ids: &[i64], category_id: i64) -> Result<usize, String> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let category_type: i64 = conn
            .query_row(
                "SELECT type FROM categories WHERE id = ?1",
                params![category_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .ok_or_else(|| "目标分类不存在".to_string())?;
        if category_type == CATEGORY_AGGREGATE {
            return Err("聚合分类不能直接放入项目".to_string());
        }
        if category_type == CATEGORY_INSTALLED {
            return Err(INSTALLED_ITEM_READONLY.to_string());
        }
        let mut incoming = HashSet::new();
        for id in ids {
            let row: (i64, String, i64, Option<i64>) = conn
                .query_row(
                    "SELECT i.item_type, i.target, c.type, i.ai_category_id
                     FROM items i JOIN categories c ON c.id = i.category_id
                     WHERE i.id = ?1",
                    params![*id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .optional()
                .map_err(map_err)?
                .ok_or_else(|| "项目不存在".to_string())?;
            if row.2 == CATEGORY_INSTALLED {
                return Err(INSTALLED_ITEM_READONLY.to_string());
            }
            if let Some(ai_category_id) = row.3 {
                if ai_category_id != category_id {
                    Self::record_ai_rejection_conn(
                        &conn,
                        &item_dedupe_key_parts(row.0, &row.1),
                        ai_category_id,
                    )?;
                }
            }
            if category_contains_target(&conn, category_id, row.0, &row.1, Some(*id))? {
                return Err("目标分类已包含同一程序".to_string());
            }
            let key = item_dedupe_key_parts(row.0, &row.1);
            if !incoming.insert(key) {
                return Err("选中的项目包含同一程序的重复记录".to_string());
            }
        }
        let transaction = conn.transaction().map_err(map_err)?;
        let mut next_order: i64 = transaction
            .query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM items",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        let mut moved = 0usize;
        for id in ids {
            let row: (i64, Option<i64>) = transaction
                .query_row(
                    "SELECT category_id, source_id FROM items WHERE id = ?1",
                    params![id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(map_err)?
                .ok_or_else(|| "项目不存在".to_string())?;
            if row.0 == category_id {
                continue;
            }
            let detach_source = row.1.is_some();
            transaction
                .execute(
                    "UPDATE items
                     SET category_id = ?1,
                         source_id = CASE WHEN ?2 = 1 THEN NULL ELSE source_id END,
                         sort_order = ?3
                     WHERE id = ?4",
                    params![
                        category_id,
                        if detach_source { 1 } else { 0 },
                        next_order,
                        id
                    ],
                )
                .map_err(map_err)?;
            next_order += 1;
            moved += 1;
        }
        transaction.commit().map_err(map_err)?;
        Ok(moved)
    }

    /// 统计路径已不存在的手动项目。自动扫描项目由扫描源自行维护，不在此列。
    pub fn count_invalid_manual_items(&self) -> Result<usize, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT target, relative_path FROM items
                 WHERE source_id IS NULL AND item_type IN (0, 1)",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? != 0))
            })
            .map_err(map_err)?;
        let mut count = 0usize;
        for row in rows {
            let (target, relative_path) = row.map_err(map_err)?;
            if !item_target_exists(&target, relative_path) {
                count += 1;
            }
        }
        Ok(count)
    }

    /// 删除手动添加且目标路径已不存在的项目。返回实际清理数量。
    pub fn cleanup_invalid_manual_items(&self) -> Result<usize, String> {
        let mut conn = self.lock()?;
        let transaction = conn.transaction().map_err(map_err)?;
        let invalid_ids: Vec<i64> = {
            let mut stmt = transaction
                .prepare(
                    "SELECT id, target, relative_path FROM items
                     WHERE source_id IS NULL AND item_type IN (0, 1)",
                )
                .map_err(map_err)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)? != 0,
                    ))
                })
                .map_err(map_err)?;
            let mut ids = Vec::new();
            for row in rows {
                let (id, target, relative_path) = row.map_err(map_err)?;
                if !item_target_exists(&target, relative_path) {
                    ids.push(id);
                }
            }
            ids
        };
        let mut removed = 0usize;
        for id in invalid_ids {
            removed += transaction
                .execute("DELETE FROM items WHERE id = ?1", params![id])
                .map_err(map_err)?;
        }
        transaction.commit().map_err(map_err)?;
        Ok(removed)
    }

    /// 扫描结果落库：自动归入扫描源对应的分类，保留收藏和启动次数。
    /// `prune_missing` 为 false 时不删除本次未扫到的旧记录，用于部分目录读取失败
    /// 或扫描根目录暂时不可访问的场景。
    pub fn apply_scan(
        &self,
        source_id: i64,
        scan_started: i64,
        tools: &[ScannedTool],
        prune_missing: bool,
    ) -> Result<usize, String> {
        self.apply_scan_details(source_id, scan_started, tools, prune_missing)
            .map(|result| result.total)
    }

    /// 与 `apply_scan` 相同，同时统计本次扫描相对扫描前新增 / 清理 / 更新的项目数。
    pub fn apply_scan_details(
        &self,
        source_id: i64,
        scan_started: i64,
        tools: &[ScannedTool],
        prune_missing: bool,
    ) -> Result<ScanApplyResult, String> {
        let mut conn = self.lock()?;
        let category_id: i64 = conn
            .query_row(
                "SELECT COALESCE(category_id, 0) FROM sources WHERE id = ?1",
                params![source_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .filter(|value| *value > 0)
            .or_else(|| {
                conn.query_row(
                    "SELECT id FROM categories WHERE parent_id IS NULL AND name = '未分类' LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .ok()
                .flatten()
            })
            .ok_or_else(|| "扫描源没有关联分类".to_string())?;

        // 扫描前快照：用于统计本次新增 / 更新 / 清理了多少项目，供每日维护汇报变动。
        let before: HashMap<String, (String, i64, i64, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT target, name, size, modified_at, file_version
                     FROM items WHERE source_id = ?1",
                )
                .map_err(map_err)?;
            let rows = stmt
                .query_map(params![source_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                })
                .map_err(map_err)?;
            let mut snapshot = HashMap::new();
            for row in rows {
                let (target, name, size, modified_at, file_version) = row.map_err(map_err)?;
                snapshot.insert(
                    target.to_lowercase(),
                    (name, size, modified_at, file_version),
                );
            }
            snapshot
        };

        let transaction = conn.transaction().map_err(map_err)?;
        {
            let mut stmt = transaction
                .prepare(
                    "INSERT INTO items
                        (category_id, source_id, item_type, name, target, ext, size, modified_at,
                         keywords, company, product_name, file_version, args, start_location,
                         last_seen_at, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                     ON CONFLICT(source_id, target) WHERE source_id IS NOT NULL DO UPDATE SET
                        category_id = excluded.category_id,
                        item_type = excluded.item_type,
                        name = excluded.name,
                        ext = excluded.ext,
                        size = excluded.size,
                        modified_at = excluded.modified_at,
                        keywords = excluded.keywords,
                        company = excluded.company,
                        product_name = excluded.product_name,
                        file_version = excluded.file_version,
                        args = CASE WHEN args = '' THEN excluded.args ELSE args END,
                        start_location = CASE WHEN start_location = ''
                            THEN excluded.start_location ELSE start_location END,
                        last_seen_at = excluded.last_seen_at",
                )
                .map_err(map_err)?;
            for tool in tools {
                stmt.execute(params![
                    category_id,
                    source_id,
                    tool.item_type,
                    tool.name,
                    tool.path,
                    tool.ext,
                    tool.size,
                    tool.modified_at,
                    tool.keywords,
                    tool.company,
                    tool.product_name,
                    tool.file_version,
                    tool.args,
                    tool.start_location,
                    scan_started,
                    crate::now_millis()
                ])
                .map_err(map_err)?;
            }
        }
        transaction
            .execute(
                "UPDATE items SET origin_item_id = id
                 WHERE source_id = ?1 AND origin_item_id IS NULL",
                params![source_id],
            )
            .map_err(map_err)?;
        if prune_missing {
            transaction
                .execute(
                    "DELETE FROM items WHERE source_id = ?1 AND last_seen_at < ?2",
                    params![source_id, scan_started],
                )
                .map_err(map_err)?;
        }
        // 自动扫描更新后，同步同一程序在普通分类里的副本，避免副本脱管后继续显示旧名称/旧版本。
        {
            let mut stmt = transaction
                .prepare(
                    "UPDATE items
                     SET name = ?1, ext = ?2, size = ?3, modified_at = ?4, keywords = ?5,
                         company = ?6, product_name = ?7, file_version = ?8,
                         args = CASE WHEN args = '' THEN ?10 ELSE args END,
                         start_location = CASE WHEN start_location = ''
                             THEN ?11 ELSE start_location END
                     WHERE source_id IS NULL AND item_type = 0 AND target = ?9 COLLATE NOCASE
                       AND category_id != ?12",
                )
                .map_err(map_err)?;
            for tool in tools.iter().filter(|tool| tool.item_type == ITEM_FILE) {
                stmt.execute(params![
                    tool.name,
                    tool.ext,
                    tool.size,
                    tool.modified_at,
                    tool.keywords,
                    tool.company,
                    tool.product_name,
                    tool.file_version,
                    tool.path,
                    tool.args,
                    tool.start_location,
                    category_id
                ])
                .map_err(map_err)?;
            }
        }
        transaction.commit().map_err(map_err)?;
        for tool in tools {
            inherit_shared_remark(&conn, tool.item_type, &tool.path)?;
        }

        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM items WHERE source_id = ?1",
                params![source_id],
                |row| row.get(0),
            )
            .map_err(map_err)?;

        let mut added = 0usize;
        let mut updated = 0usize;
        let mut seen: HashSet<String> = HashSet::new();
        for tool in tools {
            let key = tool.path.to_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            match before.get(&key) {
                None => added += 1,
                Some((name, size, modified_at, file_version)) => {
                    if *name != tool.name
                        || *size != tool.size
                        || *modified_at != tool.modified_at
                        || *file_version != tool.file_version
                    {
                        updated += 1;
                    }
                }
            }
        }
        let removed = if prune_missing {
            before
                .keys()
                .filter(|key| !seen.contains(key.as_str()))
                .count()
        } else {
            0
        };
        Ok(ScanApplyResult {
            total: count as usize,
            added,
            removed,
            updated,
        })
    }

    pub fn import_start_menu(&self, groups: &[crate::scanner::StartMenuGroup]) -> Result<usize, String> {
        let conn = self.lock()?;
        let root_id: i64 = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id IS NULL AND name = '开始菜单' LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?
            .unwrap_or_else(|| {
                Self::insert_category_conn(
                    &conn,
                    None,
                    "开始菜单",
                    CATEGORY_NORMAL,
                    &CategoryData {
                        icon: Some("▦".to_string()),
                        ..Default::default()
                    },
                    None,
                    false,
                    2000,
                )
                .unwrap_or(0)
            });

        let mut inserted = 0usize;
        for group in groups {
            let group_name = if group.name.trim().is_empty() {
                "其他".to_string()
            } else {
                group.name.clone()
            };
            let existing_group: Option<i64> = conn
                .query_row(
                    "SELECT id FROM categories WHERE parent_id = ?1 AND name = ?2 COLLATE NOCASE",
                    params![root_id, group_name],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_err)?;
            let group_id = if let Some(id) = existing_group {
                id
            } else {
                Self::insert_category_conn(
                    &conn,
                    Some(root_id),
                    &group_name,
                    CATEGORY_NORMAL,
                    &CategoryData::default(),
                    None,
                    false,
                    1,
                )?
            };
            for entry in &group.entries {
                let exists: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM items WHERE category_id = ?1 AND target = ?2 COLLATE NOCASE",
                        params![group_id, entry.path],
                        |row| row.get(0),
                    )
                    .unwrap_or(0);
                if exists > 0 {
                    continue;
                }
                let sort_order: i64 = conn
                    .query_row(
                        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM items",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap_or(1);
                conn.execute(
                    "INSERT INTO items
                        (category_id, source_id, item_type, name, target, ext, size, modified_at,
                         sort_order, last_seen_at, created_at, keywords)
                     VALUES (?1, NULL, 0, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)",
                    params![
                        group_id,
                        entry.name,
                        entry.path,
                        entry.ext,
                        entry.size,
                        entry.modified_at,
                        sort_order,
                        crate::now_millis(),
                        crate::pinyin::synth_keywords(&entry.name)
                    ],
                )
                .map_err(map_err)?;
                inserted += 1;
                inherit_shared_remark(&conn, ITEM_FILE, &entry.path)?;
            }
        }
        conn.execute(
            "UPDATE items SET origin_item_id = id
             WHERE source_id IS NULL AND origin_item_id IS NULL",
            [],
        )
        .map_err(map_err)?;
        Ok(inserted)
    }

    /// 记录一次成功启动的搜索词，最多保留最近 20 条。
    pub fn record_search(&self, query: &str) -> Result<(), String> {
        let trimmed = query.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 100 {
            return Ok(());
        }
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM search_history WHERE query = ?1 COLLATE NOCASE",
            params![trimmed],
        )
        .map_err(map_err)?;
        conn.execute(
            "INSERT INTO search_history (query, created_at) VALUES (?1, ?2)",
            params![trimmed, crate::now_millis()],
        )
        .map_err(map_err)?;
        conn.execute(
            "DELETE FROM search_history
             WHERE id NOT IN (
                SELECT id FROM search_history ORDER BY created_at DESC, id DESC LIMIT 20
             )",
            [],
        )
        .map_err(map_err)?;
        Ok(())
    }

    pub fn list_searches(&self, limit: i64) -> Result<Vec<String>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT query FROM search_history
                 ORDER BY created_at DESC, id DESC
                 LIMIT ?1",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![limit.clamp(1, 20)], |row| row.get::<_, String>(0))
            .map_err(map_err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(map_err)
    }

    pub fn clear_searches(&self) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM search_history", [])
            .map_err(map_err)?;
        Ok(())
    }

    pub fn load_settings(&self) -> Result<AppSettings, String> {
        let conn = self.lock()?;
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(map_err)?;
        let mut settings: AppSettings = value
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        // v1 的默认快捷键与 PowerToys 等软件冲突，旧默认值一次性迁移到新默认值。
        if settings
            .quick_search_shortcut
            .eq_ignore_ascii_case("Alt+Shift+Space")
        {
            settings.quick_search_shortcut = "Ctrl+Alt+Space".to_string();
            if let Ok(raw) = serde_json::to_string(&settings) {
                let _ = conn.execute(
                    "INSERT INTO settings (key, value) VALUES ('app', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![raw],
                );
            }
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let conn = self.lock()?;
        let value = serde_json::to_string(settings).map_err(|error| error.to_string())?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![value],
        )
        .map_err(map_err)?;
        Ok(())
    }

    /// 读取 settings 表里的附加元数据（与 app 设置 JSON 分开存放）。
    pub fn get_meta(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(map_err)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(map_err)?;
        Ok(())
    }

    /// 应用更新检测的候选：分类内所有指向可执行文件的项目（目标、显示名、本地版本）。
    pub fn list_update_candidates(&self) -> Result<Vec<(String, String, String)>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT target, name, file_version FROM items
                 WHERE item_type = ?1 AND target != ''",
            )
            .map_err(map_err)?;
        let rows = stmt
            .query_map(params![ITEM_FILE], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(map_err)?;
        let mut result = Vec::new();
        for row in rows {
            result.push(row.map_err(map_err)?);
        }
        Ok(result)
    }

    /// 写入本次更新检测结果：先清空旧标记，再按目标路径回填该程序的全部分类副本。
    pub fn apply_update_results(&self, updates: &[(String, String)]) -> Result<(), String> {
        let mut conn = self.lock()?;
        let transaction = conn.transaction().map_err(map_err)?;
        transaction
            .execute("UPDATE items SET latest_version = '' WHERE latest_version != ''", [])
            .map_err(map_err)?;
        {
            let mut stmt = transaction
                .prepare(
                    "UPDATE items SET latest_version = ?1
                     WHERE item_type = ?2 AND target = ?3 COLLATE NOCASE",
                )
                .map_err(map_err)?;
            for (target, version) in updates {
                stmt.execute(params![version, ITEM_FILE, target]).map_err(map_err)?;
            }
        }
        transaction.commit().map_err(map_err)?;
        Ok(())
    }

    pub fn export_bundle(&self) -> Result<JsonValue, String> {
        let categories = self.list_categories()?;
        let items = self.list_items(ItemFilter::default())?;
        let sources = self.list_sources()?;
        let mut settings = self.load_settings()?;
        settings.ai_api_key.clear();
        Ok(json!({
            "version": 2,
            "app": "LaunchDeck",
            "categories": categories,
            "items": items,
            "sources": sources,
            "settings": settings,
        }))
    }

    pub fn import_bundle(&self, bundle: &JsonValue) -> Result<(usize, usize), String> {
        let categories = bundle
            .get("categories")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        let items = bundle
            .get("items")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();

        let mut id_map = std::collections::HashMap::<i64, i64>::new();
        let mut pending = categories.clone();
        let mut imported_categories = 0usize;
        let mut loops = 0;
        while !pending.is_empty() && loops < 10 {
            loops += 1;
            let mut next = Vec::new();
            let mut progressed = false;
            for value in pending {
                let old_id = value.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                let parent_old = value.get("parentId").and_then(|v| v.as_i64());
                let mapped_parent = parent_old.and_then(|id| id_map.get(&id).copied());
                if parent_old.is_some() && mapped_parent.is_none() {
                    next.push(value);
                    continue;
                }
                let name = value
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("导入分类");
                let category_type = value
                    .get("categoryType")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(CATEGORY_NORMAL);
                let data: CategoryData = value
                    .get("data")
                    .cloned()
                    .and_then(|v| serde_json::from_value(v).ok())
                    .unwrap_or_default();
                let input = CategoryInput {
                    parent_id: mapped_parent,
                    name: name.to_string(),
                    category_type: Some(category_type),
                    data: Some(data),
                    shortcut_key: value
                        .get("shortcutKey")
                        .and_then(|v| v.as_str())
                        .map(str::to_string),
                    global_shortcut_key: value
                        .get("globalShortcutKey")
                        .and_then(|v| v.as_bool()),
                };
                match self.create_category(input) {
                    Ok(category) => {
                        id_map.insert(old_id, category.id);
                        imported_categories += 1;
                        progressed = true;
                    }
                    Err(_) => next.push(value),
                }
            }
            if !progressed {
                break;
            }
            pending = next;
        }

        let mut imported_items = 0usize;
        for value in items {
            let category_old = value
                .get("categoryId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let Some(category_id) = id_map.get(&category_old).copied() else {
                continue;
            };
            let item_type = value
                .get("itemType")
                .and_then(|v| v.as_i64())
                .unwrap_or(ITEM_FILE);
            let target = value
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if target.is_empty() {
                continue;
            }
            let input = ItemInput {
                category_id,
                item_type: Some(item_type),
                name: value
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                target,
                args: value
                    .get("args")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                start_location: value
                    .get("startLocation")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                run_as_admin: value.get("runAsAdmin").and_then(|v| v.as_bool()),
                icon: value.get("icon").and_then(|v| v.as_str()).map(str::to_string),
                html_icon: value
                    .get("htmlIcon")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                remark: value
                    .get("remark")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                relative_path: value.get("relativePath").and_then(|v| v.as_bool()),
                fixed_icon: value.get("fixedIcon").and_then(|v| v.as_bool()),
                aliases: value
                    .get("aliases")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            };
            if self.add_item(input).is_ok() {
                imported_items += 1;
            }
        }
        Ok((imported_categories, imported_items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_category_bootstrap() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-db-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let installed = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_INSTALLED)
            .expect("installed category");
        assert_eq!(installed.name, "已安装程序");
        let sources = db.list_sources().expect("sources");
        let source = sources
            .iter()
            .find(|source| source.path == INSTALLED_SOURCE_PATH)
            .expect("installed source");
        assert_eq!(source.category_id, Some(installed.id));
        assert!(source.enabled);
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    #[ignore = "requires LAUNCHDECK_MIGRATION_TEST_DB pointing to a database copy"]
    fn migration_on_existing_database_copy() {
        let path = std::env::var("LAUNCHDECK_MIGRATION_TEST_DB")
            .expect("set LAUNCHDECK_MIGRATION_TEST_DB");
        let db = Db::open(Path::new(&path)).expect("open database copy");
        let all = db.list_all_items().expect("all items");
        let unique = db.count_unique_items().expect("unique count");
        let remarks = all
            .iter()
            .filter(|item| !item.remark.trim().is_empty())
            .count();
        eprintln!(
            "migration result: records={}, unique={}, remarked_records={}",
            all.len(),
            unique,
            remarks
        );
        assert!(all.iter().all(|item| item.origin_item_id.is_some()));
        let conn = db.lock().expect("lock");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("user_version");
        assert_eq!(version, 7);
        for table in ["ai_runs", "ai_cache", "ai_rejections", "ai_feedback"] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    params![table],
                    |row| row.get(0),
                )
                .expect("table lookup");
            assert_eq!(count, 1, "missing table {table}");
        }
        drop(conn);
        drop(db);
    }

    #[test]
    fn shared_remarks_are_synced_and_category_duplicates_collapse() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-shared-remark-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let category_a = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let category_b = db
            .create_category(CategoryInput {
                name: "共享备注测试".to_string(),
                ..Default::default()
            })
            .expect("create category")
            .id;
        let target = std::env::temp_dir()
            .join("launchdeck-shared-target.exe")
            .to_string_lossy()
            .to_string();
        db.add_item(ItemInput {
            category_id: category_a,
            item_type: Some(ITEM_FILE),
            name: "共享测试".to_string(),
            target: target.clone(),
            remark: Some("短备注".to_string()),
            ..Default::default()
        })
        .expect("add first");
        db.add_item(ItemInput {
            category_id: category_b,
            item_type: Some(ITEM_FILE),
            name: "共享测试".to_string(),
            target: target.clone(),
            ..Default::default()
        })
        .expect("add second category");
        {
            let conn = db.conn.lock().expect("db lock");
            conn.execute(
                "INSERT INTO items
                    (category_id, item_type, name, target, remark, open_count, favorite,
                     last_seen_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 5, 1, 1, 2)",
                params![
                    category_a,
                    ITEM_FILE,
                    "共享测试",
                    target,
                    "这是一条更长的重复备注"
                ],
            )
            .expect("insert duplicate in same category");
        }

        let removed = normalize_duplicate_items(&db.conn.lock().expect("db lock"))
            .expect("normalize duplicates");
        assert_eq!(removed, 1);
        let items = db.list_all_items().expect("all items");
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.remark == "短备注"));
        assert_eq!(
            items.iter().map(|item| item.open_count).max().unwrap_or(0),
            5
        );

        db.update_item(
            items[0].id,
            ItemInput {
                category_id: items[0].category_id,
                item_type: Some(items[0].item_type),
                name: items[0].name.clone(),
                target: items[0].target.clone(),
                remark: Some("新共享备注".to_string()),
                ..Default::default()
            },
        )
        .expect("update shared remark");
        assert!(db
            .list_all_items()
            .expect("all items after update")
            .iter()
            .all(|item| item.remark == "新共享备注"));

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn installed_items_are_read_only() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-installed-readonly-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let installed_id = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_INSTALLED)
            .expect("installed category")
            .id;
        let normal_id = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let item = db
            .add_item(ItemInput {
                category_id: normal_id,
                item_type: Some(ITEM_FILE),
                name: "只读测试".to_string(),
                target: "C:\\Windows\\System32\\notepad.exe".to_string(),
                ..Default::default()
            })
            .expect("add item");
        {
            let conn = db.conn.lock().expect("db lock");
            conn.execute(
                "UPDATE items SET category_id = ?1 WHERE id = ?2",
                params![installed_id, item.id],
            )
            .expect("move into installed category");
        }

        assert!(db
            .add_item(ItemInput {
                category_id: installed_id,
                item_type: Some(ITEM_FILE),
                name: "不能添加".to_string(),
                target: "C:\\Windows\\System32\\calc.exe".to_string(),
                ..Default::default()
            })
            .is_err());
        assert!(db
            .update_item(
                item.id,
                ItemInput {
                    category_id: normal_id,
                    name: "改名".to_string(),
                    target: item.target.clone(),
                    ..Default::default()
                }
            )
            .is_err());
        assert!(db.delete_item(item.id).is_err());
        assert!(db.delete_items(&[item.id], false).is_err());
        assert!(db.move_item(item.id, normal_id, None, None).is_err());
        assert!(db.move_items(&[item.id], normal_id).is_err());
        assert_eq!(
            db.set_item_remarks(&[(item.id, "共享备注".to_string())])
                .expect("shared remark for installed item"),
            1
        );
        assert_eq!(
            db.get_item(item.id).expect("read installed item").remark,
            "共享备注"
        );
        let copy_id = db
            .copy_item_to_category(item.id, normal_id)
            .expect("copy installed item to normal category");
        assert_eq!(
            db.get_item(copy_id).expect("read copied item").category_id,
            normal_id
        );

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    /// 「所有工具」里同一程序的多条副本只占一行，拖拽落点必须按这一行计算；
    /// 否则拖到可见副本附近时，会落到比它更早的隐藏副本之后。
    #[test]
    fn drag_order_in_all_tools_follows_deduped_rows() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-drag-order-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let unclassified = categories
            .iter()
            .find(|category| {
                category.category_type == CATEGORY_NORMAL && category.name.trim() == "未分类"
            })
            .expect("unclassified category")
            .id;
        let target_category = db
            .create_category(CategoryInput {
                name: "拖拽测试".to_string(),
                ..Default::default()
            })
            .expect("create category")
            .id;

        let add = |category_id: i64, name: &str, target: &str| {
            db.add_item(ItemInput {
                category_id,
                item_type: Some(ITEM_FILE),
                name: name.to_string(),
                target: target.to_string(),
                ..Default::default()
            })
            .expect("add item")
        };
        // 未分类里的副本排在最前，「拖拽测试」里的副本序号靠后，但它是「所有工具」显示的那条。
        let early = add(unclassified, "拖拽 X", "C:\\LaunchDeckTest\\x.exe");
        let displayed = add(target_category, "拖拽 X", "C:\\LaunchDeckTest\\x.exe");
        let y = add(target_category, "拖拽 Y", "C:\\LaunchDeckTest\\y.exe");
        let z = add(target_category, "拖拽 Z", "C:\\LaunchDeckTest\\z.exe");
        {
            let conn = db.conn.lock().expect("db lock");
            for (sort, item) in [(1, &early), (2, &y), (3, &z), (40, &displayed)] {
                conn.execute(
                    "UPDATE items SET sort_order = ?1 WHERE id = ?2",
                    params![sort, item.id],
                )
                .expect("set sort order");
            }
            // 同分类里残留的重复记录不应该阻止拖拽排序（真实库里存在这种情况）。
            conn.execute(
                "INSERT INTO items
                    (category_id, item_type, name, target, sort_order, favorite,
                     last_seen_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, 0)",
                params![
                    target_category,
                    ITEM_FILE,
                    "拖拽 Z 副本",
                    "C:\\LaunchDeckTest\\z.exe",
                    60
                ],
            )
            .expect("insert same-category duplicate");
        }

        let names = |db: &Db| -> Vec<String> {
            db.list_items(ItemFilter::default())
                .expect("items")
                .into_iter()
                .map(|item| item.name)
                .collect()
        };
        assert_eq!(names(&db), vec!["拖拽 X", "拖拽 Y", "拖拽 Z"]);

        db.move_item(z.id, target_category, Some(displayed.id), None)
            .expect("move z before x");

        assert_eq!(names(&db), vec!["拖拽 Z", "拖拽 X", "拖拽 Y"]);
        let sorts: (i64, i64, i64) = {
            let conn = db.conn.lock().expect("db lock");
            let query = |id: i64| -> i64 {
                conn.query_row(
                    "SELECT sort_order FROM items WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .expect("sort order")
            };
            // Z 与其同分类副本也应该共用拖动后的序号。
            let distinct: i64 = conn
                .query_row(
                    "SELECT COUNT(DISTINCT sort_order) FROM items WHERE target = ?1",
                    params!["C:\\LaunchDeckTest\\z.exe"],
                    |row| row.get(0),
                )
                .expect("z sorts");
            assert_eq!(distinct, 1, "同一程序的副本应共用同一个序号");
            (query(early.id), query(displayed.id), query(z.id))
        };
        assert_eq!(sorts.0, sorts.1, "同一程序的副本应共用同一个序号");
        assert!(sorts.2 < sorts.0, "Z 应排到 X 之前");

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unique_count_uses_global_dedupe() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-unique-count-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let category_a = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let category_b = db
            .create_category(CategoryInput {
                name: "计数测试".to_string(),
                ..Default::default()
            })
            .expect("create category")
            .id;
        let target = std::env::temp_dir()
            .join("launchdeck-count-target.exe")
            .to_string_lossy()
            .to_string();
        db.add_item(ItemInput {
            category_id: category_a,
            item_type: Some(ITEM_FILE),
            name: "计数一".to_string(),
            target: target.clone(),
            ..Default::default()
        })
        .expect("add first");
        db.add_item(ItemInput {
            category_id: category_b,
            item_type: Some(ITEM_FILE),
            name: "计数二".to_string(),
            target,
            ..Default::default()
        })
        .expect("add duplicate");

        assert_eq!(db.count_unique_items().expect("unique count"), 1);
        assert_eq!(
            db.list_items(ItemFilter::default())
                .expect("deduped items")
                .len(),
            1
        );

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn batch_delete_can_remove_hidden_duplicates() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-batch-delete-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let category_a = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let category_b = db
            .create_category(CategoryInput {
                name: "批量测试分类".to_string(),
                ..Default::default()
            })
            .expect("create category")
            .id;
        let target = std::env::temp_dir()
            .join("launchdeck-duplicate-target.exe")
            .to_string_lossy()
            .to_string();
        let first = db
            .add_item(ItemInput {
                category_id: category_a,
                item_type: Some(ITEM_FILE),
                name: "第一个".to_string(),
                target: target.clone(),
                ..Default::default()
            })
            .expect("add first");
        let duplicate = db
            .add_item(ItemInput {
                category_id: category_b,
                item_type: Some(ITEM_FILE),
                name: "重复项".to_string(),
                target: target.clone(),
                ..Default::default()
            })
            .expect("add duplicate");
        assert_eq!(db.delete_items(&[first.id], false).expect("delete one"), 1);
        assert!(db.get_item(duplicate.id).is_ok());
        let third = db
            .add_item(ItemInput {
                category_id: category_a,
                item_type: Some(ITEM_FILE),
                name: "第三个".to_string(),
                target,
                ..Default::default()
            })
            .expect("add third");
        assert_eq!(db.delete_items(&[third.id], true).expect("delete duplicates"), 2);
        assert!(db
            .list_items(ItemFilter::default())
            .expect("list items")
            .is_empty());
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn cleanup_removes_only_missing_manual_items() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-cleanup-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let category = db
            .list_categories()
            .expect("categories")
            .into_iter()
            .find(|entry| entry.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let missing = std::env::temp_dir()
            .join(format!("launchdeck-missing-{}", crate::now_millis()))
            .to_string_lossy()
            .to_string();
        db.add_item(ItemInput {
            category_id: category,
            item_type: Some(ITEM_FILE),
            name: "失效项".to_string(),
            target: missing,
            ..Default::default()
        })
        .expect("add missing item");
        assert_eq!(db.count_invalid_manual_items().expect("count invalid"), 1);
        assert_eq!(db.cleanup_invalid_manual_items().expect("cleanup"), 1);
        assert_eq!(db.count_invalid_manual_items().expect("count after"), 0);
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn update_results_mark_items_case_insensitively_and_clear_stale_marks() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-update-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let category = db
            .list_categories()
            .expect("categories")
            .into_iter()
            .find(|entry| entry.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let target = "D:\\FakeApps\\Demo\\demo.exe".to_string();
        let item = db
            .add_item(ItemInput {
                category_id: category,
                item_type: Some(ITEM_FILE),
                name: "Demo".to_string(),
                target: target.clone(),
                ..Default::default()
            })
            .expect("add item");
        assert_eq!(item.latest_version, "");
        db.apply_update_results(&[(target.to_uppercase(), "2.0.0".to_string())])
            .expect("apply updates");
        let updated = db.get_item(item.id).expect("get item");
        assert_eq!(updated.latest_version, "2.0.0");
        assert_eq!(
            db.list_update_candidates().expect("candidates").len(),
            1
        );
        // 下一轮没有任何可用更新时，旧标记应被清空。
        db.apply_update_results(&[]).expect("clear updates");
        let cleared = db.get_item(item.id).expect("get item");
        assert_eq!(cleared.latest_version, "");
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn batch_move_moves_items_and_rejects_aggregate() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-batch-move-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let source_category = db
            .list_categories()
            .expect("categories")
            .into_iter()
            .find(|entry| entry.category_type == CATEGORY_NORMAL)
            .expect("normal category")
            .id;
        let target_category = db
            .create_category(CategoryInput {
                name: "移动目标分类".to_string(),
                ..Default::default()
            })
            .expect("create target")
            .id;
        let aggregate = db
            .create_category(CategoryInput {
                name: "测试聚合分类".to_string(),
                category_type: Some(CATEGORY_AGGREGATE),
                ..Default::default()
            })
            .expect("create aggregate")
            .id;
        let item = db
            .add_item(ItemInput {
                category_id: source_category,
                item_type: Some(ITEM_FILE),
                name: "待移动项".to_string(),
                target: "C:\\Windows\\notepad.exe".to_string(),
                ..Default::default()
            })
            .expect("add item");
        assert!(db.move_items(&[item.id], aggregate).is_err());
        assert_eq!(db.move_items(&[item.id], target_category).expect("move"), 1);
        assert_eq!(
            db.get_item(item.id).expect("get item").category_id,
            target_category
        );
        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn smart_sort_prefers_exact_name_over_heavy_usage() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-smart-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let db = Db::open(&db_path).expect("open db");
        let category = db
            .create_category(CategoryInput {
                name: "排序".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("category");
        let exact = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_FILE),
                name: "chrome".to_string(),
                target: r"C:\Tools\chrome.exe".to_string(),
                ..Default::default()
            })
            .expect("exact item");
        let popular = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_FILE),
                name: "Google Chrome".to_string(),
                target: r"C:\Tools\GoogleChrome.exe".to_string(),
                ..Default::default()
            })
            .expect("popular item");
        for _ in 0..100 {
            db.record_launch(popular.id).expect("record launch");
        }

        let result = db
            .list_items(ItemFilter {
                query: Some("chrome".to_string()),
                sort: Some("smart".to_string()),
                ..Default::default()
            })
            .expect("smart list");
        assert_eq!(result[0].id, exact.id, "精确名称应优先于使用频率");

        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn duplicate_groups_find_same_target_and_same_name() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-duplicate-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let db = Db::open(&db_path).expect("open db");
        let first = db
            .create_category(CategoryInput {
                name: "去重一".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("first category");
        let second = db
            .create_category(CategoryInput {
                name: "去重二".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("second category");

        let same_target_a = db
            .add_item(ItemInput {
                category_id: first.id,
                item_type: Some(ITEM_FILE),
                name: "Demo Tool".to_string(),
                target: r"C:\Tools\One\demo.exe".to_string(),
                ..Default::default()
            })
            .expect("first item");
        let same_target_b = db
            .add_item(ItemInput {
                category_id: second.id,
                item_type: Some(ITEM_FILE),
                name: "Demo Tool Copy".to_string(),
                target: r"C:\Tools\One\demo.exe".to_string(),
                ..Default::default()
            })
            .expect("second item");
        let same_name_a = db
            .add_item(ItemInput {
                category_id: first.id,
                item_type: Some(ITEM_FILE),
                name: "Other Tool".to_string(),
                target: r"C:\Tools\Two\other.exe".to_string(),
                ..Default::default()
            })
            .expect("third item");
        let same_name_b = db
            .add_item(ItemInput {
                category_id: second.id,
                item_type: Some(ITEM_FILE),
                name: "Other Tool".to_string(),
                target: r"C:\Tools\Three\other.exe".to_string(),
                ..Default::default()
            })
            .expect("fourth item");

        let groups = db.find_duplicates().expect("find duplicates");
        let target_group = groups
            .iter()
            .find(|group| {
                group.items.iter().any(|item| item.id == same_target_a.id)
                    && group.items.iter().any(|item| item.id == same_target_b.id)
            })
            .expect("same target group");
        assert_eq!(target_group.items.len(), 2);
        assert!(target_group
            .items
            .iter()
            .any(|item| item.id == target_group.keep_id));

        let name_group = groups
            .iter()
            .find(|group| {
                group.items.iter().any(|item| item.id == same_name_a.id)
                    && group.items.iter().any(|item| item.id == same_name_b.id)
            })
            .expect("same name group");
        assert_eq!(name_group.items.len(), 2);

        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn incomplete_scan_does_not_prune_existing_items() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-scan-test-{}.db",
            crate::now_millis()
        ));
        let scan_dir = std::env::temp_dir().join(format!(
            "launchdeck-scan-dir-{}",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&scan_dir);
        std::fs::create_dir_all(&scan_dir).expect("create scan dir");
        let db = Db::open(&db_path).expect("open db");
        let category = db
            .create_category(CategoryInput {
                name: "扫描测试分类".to_string(),
                category_type: Some(CATEGORY_FOLDER),
                data: Some(CategoryData {
                    associate_folder_path: Some(scan_dir.to_string_lossy().to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("create folder category");
        let source_id = db
            .list_sources()
            .expect("sources")
            .into_iter()
            .find(|source| source.category_id == Some(category.id))
            .expect("folder source")
            .id;
        let tool = ScannedTool {
            path: scan_dir.join("demo.exe").to_string_lossy().to_string(),
            name: "demo".to_string(),
            ext: "exe".to_string(),
            item_type: ITEM_FILE,
            size: 0,
            modified_at: 0,
            keywords: String::new(),
            company: String::new(),
            product_name: String::new(),
            file_version: String::new(),
            args: String::new(),
            start_location: String::new(),
        };
        db.apply_scan(source_id, 100, &[tool], true)
            .expect("initial scan");
        let filter = || ItemFilter {
            category_id: Some(category.id),
            ..Default::default()
        };
        assert_eq!(db.list_items(filter()).expect("items").len(), 1);
        db.apply_scan(source_id, 200, &[], false)
            .expect("incomplete scan");
        assert_eq!(
            db.list_items(filter()).expect("items after incomplete").len(),
            1,
            "不完整扫描不应删除旧项目"
        );
        db.apply_scan(source_id, 300, &[], true)
            .expect("complete empty scan");
        assert!(db.list_items(filter()).expect("items after complete").is_empty());
        drop(db);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&scan_dir);
    }

    #[test]
    fn scan_details_report_added_updated_and_removed() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-scan-details-test-{}.db",
            crate::now_millis()
        ));
        let scan_dir = std::env::temp_dir().join(format!(
            "launchdeck-scan-details-dir-{}",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&scan_dir);
        std::fs::create_dir_all(&scan_dir).expect("create scan dir");
        let db = Db::open(&db_path).expect("open db");
        let category = db
            .create_category(CategoryInput {
                name: "变动检测分类".to_string(),
                category_type: Some(CATEGORY_FOLDER),
                data: Some(CategoryData {
                    associate_folder_path: Some(scan_dir.to_string_lossy().to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .expect("create folder category");
        let source_id = db
            .list_sources()
            .expect("sources")
            .into_iter()
            .find(|source| source.category_id == Some(category.id))
            .expect("folder source")
            .id;
        let make_tool = |name: &str, size: i64| ScannedTool {
            path: scan_dir.join(format!("{name}.exe")).to_string_lossy().to_string(),
            name: name.to_string(),
            ext: "exe".to_string(),
            item_type: ITEM_FILE,
            size,
            modified_at: 1000,
            keywords: String::new(),
            company: String::new(),
            product_name: String::new(),
            file_version: String::new(),
            args: String::new(),
            start_location: String::new(),
        };
        let first = db
            .apply_scan_details(source_id, 100, &[make_tool("alpha", 10), make_tool("beta", 20)], true)
            .expect("initial scan");
        assert_eq!((first.total, first.added, first.updated, first.removed), (2, 2, 0, 0));
        // 没有变化时各项变动都应为 0。
        let same = db
            .apply_scan_details(source_id, 200, &[make_tool("alpha", 10), make_tool("beta", 20)], true)
            .expect("unchanged scan");
        assert_eq!((same.total, same.added, same.updated, same.removed), (2, 0, 0, 0));
        // alpha 大小变化算更新，beta 消失算移除，gamma 新出现算新增。
        let changed = db
            .apply_scan_details(source_id, 300, &[make_tool("alpha", 99), make_tool("gamma", 5)], true)
            .expect("changed scan");
        assert_eq!(changed.total, 2);
        assert_eq!(changed.added, 1);
        assert_eq!(changed.updated, 1);
        assert_eq!(changed.removed, 1);
        // 非完整扫描不清理旧项，也不统计移除。
        let partial = db
            .apply_scan_details(source_id, 400, &[make_tool("alpha", 99)], false)
            .expect("partial scan");
        assert_eq!(partial.removed, 0);
        assert_eq!(partial.total, 2);
        drop(db);
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_dir_all(&scan_dir);
    }

    #[test]
    fn search_supports_pinyin_aliases_and_multiple_tokens() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-search-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let db = Db::open(&db_path).expect("open db");
        let category = db
            .create_category(CategoryInput {
                name: "搜索测试".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("category");
        let wechat = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_SYSTEM),
                name: "微信".to_string(),
                target: "test://item1".to_string(),
                aliases: Some("w, wx".to_string()),
                ..Default::default()
            })
            .expect("wechat item");
        let music = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_SYSTEM),
                name: "网易云音乐".to_string(),
                target: "test://item2".to_string(),
                ..Default::default()
            })
            .expect("music item");

        assert_eq!(wechat.aliases, "w wx");

        let search = |query: &str| {
            db.list_items(ItemFilter {
                query: Some(query.to_string()),
                sort: Some("smart".to_string()),
                ..Default::default()
            })
            .expect("search")
        };

        let by_pinyin = search("weixin");
        assert!(by_pinyin.iter().any(|item| item.id == wechat.id));
        let by_alias = search("wx");
        assert!(by_alias.iter().any(|item| item.id == wechat.id));
        let by_mixed_tokens = search("w 微信");
        assert!(by_mixed_tokens.iter().any(|item| item.id == wechat.id));
        assert!(
            !by_mixed_tokens.iter().any(|item| item.id == music.id),
            "空格分词应要求每个词都命中"
        );
        let by_polyphonic_pinyin = search("wangyiyunyinyue");
        assert!(by_polyphonic_pinyin.iter().any(|item| item.id == music.id));

        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn ai_plan_apply_and_undo_round_trip() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-ai-plan-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let db = Db::open(&db_path).expect("open db");
        let source_category = db
            .create_category(CategoryInput {
                name: "分类测试".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("category");
        let item = db
            .add_item(ItemInput {
                category_id: source_category.id,
                item_type: Some(ITEM_FILE),
                name: "测试程序".to_string(),
                target: "C:\\Tools\\TestApp.exe".to_string(),
                ..Default::default()
            })
            .expect("item");
        let target_key = item_target_key(item.item_type, &item.target);
        let plan = AiClassifyPlan {
            run_id: "airun_test".to_string(),
            mode: "incremental".to_string(),
            total: 1,
            categories_version: "test".to_string(),
            items: vec![AiPlanItem {
                item_id: item.id,
                source_item_id: item.id,
                target_key: target_key.clone(),
                name: item.name.clone(),
                target: item.target.clone(),
                item_type: item.item_type,
                category_id: 0,
                category_name: "测试新分类".to_string(),
                confidence: 0.9,
                remark: "AI 备注".to_string(),
                status: "suggested".to_string(),
                is_new_category: true,
                needs_remark: true,
                origin: "ai".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        db.save_ai_run(&plan).expect("save plan");
        let result = db
            .apply_ai_plan(
                &plan.run_id,
                &[AiDecision {
                    item_id: item.id,
                    category_id: 0,
                    category_name: "测试新分类".to_string(),
                    remark: "AI 备注".to_string(),
                    accept: Some(true),
                }],
                true,
                8,
            )
            .expect("apply");
        assert_eq!(result.applied, 1);
        assert_eq!(result.created_categories.len(), 1);
        let copied_category = result.created_categories[0];
        let copied = db
            .list_items(ItemFilter {
                category_id: Some(copied_category),
                ..Default::default()
            })
            .expect("copied items");
        assert_eq!(copied.len(), 1);
        assert_eq!(copied[0].remark, "AI 备注");
        assert!(copied[0].ai_classified_at.is_some());

        let undo = db.undo_ai_run(&plan.run_id).expect("undo");
        assert_eq!(undo.applied, 1);
        let remaining = db
            .list_items(ItemFilter::default())
            .expect("remaining items");
        assert!(!remaining.iter().any(|entry| entry.category_id == copied_category));
        let source = db
            .list_items(ItemFilter {
                category_id: Some(source_category.id),
                ..Default::default()
            })
            .expect("source items");
        assert_eq!(source.len(), 1);
        assert_eq!(source[0].remark, "");
        assert!(db
            .list_categories()
            .expect("categories")
            .iter()
            .all(|category| category.id != copied_category));

        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn apply_plan_keeps_shared_remark_from_sibling_copy() {
        let db_path = std::env::temp_dir().join(format!(
            "launchdeck-ai-remark-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&db_path);
        let db = Db::open(&db_path).expect("open db");
        let source_category = db
            .create_category(CategoryInput {
                name: "来源分类".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("source category");
        let sibling_category = db
            .create_category(CategoryInput {
                name: "已整理分类".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("sibling category");
        let item = db
            .add_item(ItemInput {
                category_id: source_category.id,
                item_type: Some(ITEM_FILE),
                name: "备注测试程序".to_string(),
                target: "C:\\Tools\\RemarkApp.exe".to_string(),
                ..Default::default()
            })
            .expect("item");
        let sibling = db
            .add_item(ItemInput {
                category_id: sibling_category.id,
                item_type: Some(ITEM_FILE),
                name: "备注测试程序".to_string(),
                target: "C:\\Tools\\RemarkApp.exe".to_string(),
                remark: Some("手写备注".to_string()),
                ..Default::default()
            })
            .expect("sibling item");
        // 同一程序的备注通常由 write_shared_remark 同步；这里模拟旧数据/外部编辑
        // 造成的副本不一致：只保留另一分类里的手写备注。
        {
            let conn = db.conn.lock().expect("lock");
            conn.execute(
                "UPDATE items SET remark = '' WHERE id = ?1",
                params![item.id],
            )
            .expect("clear source remark");
        }

        let target_key = item_target_key(item.item_type, &item.target);
        let plan = AiClassifyPlan {
            run_id: "airun_remark".to_string(),
            mode: "incremental".to_string(),
            total: 1,
            categories_version: "test".to_string(),
            items: vec![AiPlanItem {
                item_id: item.id,
                source_item_id: item.id,
                target_key,
                name: item.name.clone(),
                target: item.target.clone(),
                item_type: item.item_type,
                category_id: 0,
                category_name: "迁移分类".to_string(),
                confidence: 0.9,
                remark: "AI 备注".to_string(),
                status: "suggested".to_string(),
                is_new_category: true,
                needs_remark: true,
                origin: "ai".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        db.save_ai_run(&plan).expect("save plan");
        let result = db
            .apply_ai_plan(
                &plan.run_id,
                &[AiDecision {
                    item_id: item.id,
                    category_id: 0,
                    category_name: "迁移分类".to_string(),
                    remark: "AI 备注".to_string(),
                    accept: Some(true),
                }],
                true,
                8,
            )
            .expect("apply");
        assert_eq!(result.applied, 1);
        assert_eq!(result.remarked, 0, "不应覆盖其他副本已有的备注");
        assert_eq!(
            db.get_item(sibling.id).expect("sibling").remark,
            "手写备注"
        );
        let copied = db
            .list_items(ItemFilter {
                category_id: Some(result.created_categories[0]),
                ..Default::default()
            })
            .expect("copied items");
        assert_eq!(copied.len(), 1);
        assert_eq!(copied[0].remark, "手写备注", "新副本应继承共享备注");

        drop(db);
        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn clear_normal_categories_moves_items_to_unclassified() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-clear-categories-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let categories = db.list_categories().expect("categories");
        let installed = categories
            .iter()
            .find(|category| category.category_type == CATEGORY_INSTALLED)
            .expect("installed category")
            .id;
        let uncategorized = categories
            .iter()
            .find(|category| category.name == "未分类")
            .expect("uncategorized")
            .id;
        let category = db
            .create_category(CategoryInput {
                name: "待清理分类".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("category");
        let item = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_FILE),
                name: "待清理项目".to_string(),
                target: "C:\\Tools\\clear-test.exe".to_string(),
                ..Default::default()
            })
            .expect("item");
        let folder = db
            .create_category(CategoryInput {
                parent_id: Some(category.id),
                name: "保留子文件夹".to_string(),
                category_type: Some(CATEGORY_FOLDER),
                ..Default::default()
            })
            .expect("folder");
        let folder_item = db
            .add_item(ItemInput {
                category_id: folder.id,
                item_type: Some(ITEM_FILE),
                name: "文件夹内项目".to_string(),
                target: "C:\\Tools\\folder-test.exe".to_string(),
                ..Default::default()
            })
            .expect("folder item");

        let result = db.clear_normal_categories().expect("clear");
        assert!(result.categories >= 1);
        assert!(result.items >= 1);
        assert!(db.get_category(category.id).is_err());
        assert!(db.get_category(folder.id).is_ok());
        assert!(db
            .get_category(folder.id)
            .expect("folder")
            .parent_id
            .is_none());
        assert_eq!(
            db.get_item(folder_item.id).expect("folder item").category_id,
            folder.id
        );
        assert!(db.get_category(installed).is_ok());
        let moved = db.get_item(item.id).expect("moved item");
        assert_eq!(moved.category_id, uncategorized);
        assert_eq!(moved.category_name, "未分类");
        assert!(moved.ai_category_id.is_none());

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn clear_normal_categories_dedupes_same_program_across_categories() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-clear-dedupe-test-{}.db",
            crate::now_millis()
        ));
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let uncategorized = db
            .list_categories()
            .expect("categories")
            .into_iter()
            .find(|category| category.name == "未分类")
            .expect("uncategorized")
            .id;
        let first = db
            .create_category(CategoryInput {
                name: "分类甲".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("first category");
        let second = db
            .create_category(CategoryInput {
                name: "分类乙".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("second category");
        let first_item = db
            .add_item(ItemInput {
                category_id: first.id,
                item_type: Some(ITEM_FILE),
                name: "重复程序".to_string(),
                target: "C:\\Tools\\dup-test.exe".to_string(),
                ..Default::default()
            })
            .expect("first item");
        let second_item = db
            .add_item(ItemInput {
                category_id: second.id,
                item_type: Some(ITEM_FILE),
                name: "重复程序".to_string(),
                target: "C:\\Tools\\dup-test.exe".to_string(),
                ..Default::default()
            })
            .expect("second item");
        db.toggle_favorite(second_item.id).expect("favorite");
        db.record_launch(second_item.id).expect("launch");

        let result = db.clear_normal_categories().expect("clear");
        assert_eq!(result.items, 1, "同一程序只应计入一次");

        let remaining = db
            .list_items(ItemFilter {
                category_id: Some(uncategorized),
                ..Default::default()
            })
            .expect("unclassified items")
            .into_iter()
            .filter(|item| item.target.eq_ignore_ascii_case("C:\\Tools\\dup-test.exe"))
            .collect::<Vec<_>>();
        assert_eq!(remaining.len(), 1, "未分类里同一程序只保留一条");
        assert!(remaining[0].favorite, "收藏状态应合并保留");
        assert_eq!(remaining[0].open_count, 1, "启动次数应合并保留");
        assert!(db.get_item(first_item.id).is_err() || db.get_item(second_item.id).is_err());

        drop(db);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn migration_v9_dedupes_duplicates_in_same_category() {
        let path = std::env::temp_dir().join(format!(
            "launchdeck-migration-v9-test-{}.db",
            crate::now_millis()
        ));
        let file_name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        let db = Db::open(&path).expect("open db");
        let category = db
            .create_category(CategoryInput {
                name: "重复分类".to_string(),
                category_type: Some(CATEGORY_NORMAL),
                ..Default::default()
            })
            .expect("category");
        let item = db
            .add_item(ItemInput {
                category_id: category.id,
                item_type: Some(ITEM_FILE),
                name: "重复程序".to_string(),
                target: "C:\\Tools\\v9-dup.exe".to_string(),
                ..Default::default()
            })
            .expect("item");
        let category_id = category.id;
        drop(db);

        // 模拟 v8 库：同一分类内已有两份同目标记录。
        {
            let conn = rusqlite::Connection::open(&path).expect("raw open");
            conn.execute(
                "INSERT INTO items
                    (category_id, source_id, item_type, name, target, open_count, created_at)
                 VALUES (?1, NULL, ?2, '重复程序', 'C:\\Tools\\v9-dup.exe', 2, 99)",
                params![category_id, ITEM_FILE],
            )
            .expect("insert duplicate");
            conn.pragma_update(None, "user_version", 8)
                .expect("set version");
        }

        let db = Db::open(&path).expect("reopen db");
        let items = db
            .list_items(ItemFilter {
                category_id: Some(category_id),
                ..Default::default()
            })
            .expect("items");
        assert_eq!(items.len(), 1, "v9 迁移应合并同分类重复记录");
        assert_eq!(items[0].open_count, 2, "迁移合并应保留较大启动次数");
        assert!(db.get_item(item.id).is_err(), "多余的旧记录应被合并删除");
        drop(db);

        let _ = std::fs::remove_file(&path);
        if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(&file_name) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }
}
