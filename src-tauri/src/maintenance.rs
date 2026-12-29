//! 每日自动维护：清理失效的手动项目，并通过 winget 检测分类内应用是否有可用更新。
//!
//! 维护任务在后台线程里运行：启动后延迟一段时间执行一次，之后每 10 分钟检查一次
//! 是否距上次维护已满 24 小时。运行结果写入 settings 表的 `maintenance` 键，
//! 同时向前端广播 `maintenance-finished` 事件。

use crate::db::Db;
use crate::models::{AppUpdateInfo, MaintenanceState, SourceSyncInfo};
use crate::platform::CREATE_NO_WINDOW;
use crate::{now_millis, AppState};
use regex::Regex;
use serde_json::json;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const META_KEY: &str = "maintenance";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// 后台线程检查“是否到点”的间隔。
const CHECK_INTERVAL: Duration = Duration::from_secs(10 * 60);
/// 启动后先等启动扫描跑完，避免和扫描抢数据库锁。
const STARTUP_DELAY: Duration = Duration::from_secs(15);
/// 单次 winget 检测的最长等待时间。
const WINGET_TIMEOUT: Duration = Duration::from_secs(120);

static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn is_running() -> bool {
    RUNNING.load(AtomicOrdering::SeqCst)
}

/// 从数据库读取上次维护结果；没有记录时返回默认状态。
pub fn load_state(db: &Db) -> MaintenanceState {
    let mut state = db
        .get_meta(META_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<MaintenanceState>(&raw).ok())
        .unwrap_or_default();
    state.running = is_running();
    state
}

fn save_state(db: &Db, state: &MaintenanceState) {
    if let Ok(raw) = serde_json::to_string(state) {
        let _ = db.set_meta(META_KEY, &raw);
    }
}

/// 启动每日维护后台线程。
pub fn start_scheduler(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(STARTUP_DELAY);
        loop {
            let due = {
                let state = app.state::<AppState>().inner().clone();
                let settings = state.db.load_settings().unwrap_or_default();
                if !settings.auto_maintenance {
                    false
                } else {
                    let last = load_state(&state.db).last_run_at;
                    last <= 0 || now_millis().saturating_sub(last) >= DAY_MS
                }
            };
            if due {
                if let Err(error) = run_maintenance(&app) {
                    // 并发保护或极端错误只记录，不打断后台线程。
                    eprintln!("daily maintenance skipped: {error}");
                }
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
}

/// 执行一次维护（清理失效项 + 检测更新），广播 `maintenance-finished` 并返回结果。
pub fn run_maintenance(app: &AppHandle) -> Result<MaintenanceState, String> {
    if RUNNING.swap(true, AtomicOrdering::SeqCst) {
        return Err("维护任务正在运行，请稍候".to_string());
    }
    let result = run_inner(app);
    RUNNING.store(false, AtomicOrdering::SeqCst);
    result
}

#[allow(clippy::type_complexity)]
fn run_inner(app: &AppHandle) -> Result<MaintenanceState, String> {
    let state = app.state::<AppState>().inner().clone();
    let mut errors: Vec<String> = Vec::new();

    // 1. 清理失效的手动项目（来源扫描的项目由扫描流程自动维护）。
    let cleaned_invalid: i64 = match state.db.cleanup_invalid_manual_items() {
        Ok(count) => count as i64,
        Err(error) => {
            errors.push(format!("清理失效项目失败：{error}"));
            0
        }
    };
    if cleaned_invalid > 0 {
        let _ = app.emit("library-changed", ());
    }

    // 2. 同步扫描源：重新检查「已安装程序」是否有新装/卸载，以及关联文件夹里内容是否有变动，
    //    把新增的项目补进对应分类、移除已经消失的项目。
    let (synced_sources, sync_errors) = sync_sources(app);
    errors.extend(sync_errors);
    let items_added: i64 = synced_sources.iter().map(|source| source.added).sum();
    let items_removed: i64 = synced_sources.iter().map(|source| source.removed).sum();
    let items_updated: i64 = synced_sources.iter().map(|source| source.updated).sum();

    // 3. 通过 winget 检测分类内应用的可用更新。
    let (updates, update_check_ok) = match check_updates(&state.db) {
        Ok(updates) => (updates, true),
        Err(error) => {
            errors.push(error);
            // 检测失败时保留上一次的更新标记，避免网络/源临时异常把徽标全部清空。
            let previous = load_state(&state.db).updates;
            (previous, false)
        }
    };

    let summary = MaintenanceState {
        last_run_at: now_millis(),
        cleaned_invalid,
        updates_available: updates.len() as i64,
        update_check_ok,
        last_error: errors.join("；"),
        updates,
        synced_sources,
        items_added,
        items_removed,
        items_updated,
        running: false,
    };
    save_state(&state.db, &summary);
    let _ = app.emit("maintenance-finished", &summary);
    Ok(summary)
}

/// 逐个重扫启用的扫描源（已安装程序 + 关联文件夹），返回每个来源的新增 / 移除 / 更新数量。
/// 扫描槽（state.scans）被启动扫描或文件监听占用时先等待，超时才标记跳过。
fn sync_sources(app: &AppHandle) -> (Vec<SourceSyncInfo>, Vec<String>) {
    let mut results: Vec<SourceSyncInfo> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let state = app.state::<AppState>().inner().clone();
    let sources = match state.db.list_sources() {
        Ok(sources) => sources,
        Err(error) => {
            errors.push(format!("读取扫描源失败：{error}"));
            return (results, errors);
        }
    };
    let categories = state.db.list_categories().unwrap_or_default();

    for source in sources.into_iter().filter(|source| source.enabled) {
        let name = source
            .category_id
            .and_then(|id| categories.iter().find(|category| category.id == id))
            .map(|category| category.name.clone())
            .unwrap_or_else(|| {
                if source.path.starts_with("registry://") {
                    "已安装程序".to_string()
                } else {
                    Path::new(&source.path)
                        .file_name()
                        .map(|value| value.to_string_lossy().to_string())
                        .unwrap_or_else(|| source.path.clone())
                }
            });
        let mut info = SourceSyncInfo {
            source_id: source.id,
            name,
            path: source.path.clone(),
            ..Default::default()
        };

        // 等待该来源的扫描槽空闲（最多 20 秒），避免和启动扫描 / 文件监听重扫撞车。
        let deadline = Instant::now() + Duration::from_secs(20);
        let acquired = loop {
            if let Ok(mut scans) = state.scans.lock() {
                if scans.insert(source.id) {
                    break true;
                }
            } else {
                break false;
            }
            if Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        if !acquired {
            info.skipped = true;
            results.push(info);
            continue;
        }

        let scan_started = now_millis();
        let _ = app.emit("scan-started", json!({ "sourceId": source.id }));
        let outcome = crate::commands::scan_source_now(app, &state, &source, scan_started);
        if let Ok(mut scans) = state.scans.lock() {
            scans.remove(&source.id);
        }
        match outcome {
            Ok(result) => {
                info.added = result.added as i64;
                info.removed = result.removed as i64;
                info.updated = result.updated as i64;
                info.total = result.total as i64;
                let _ = app.emit(
                    "scan-finished",
                    json!({ "sourceId": source.id, "count": result.total }),
                );
                if result.added > 0 || result.removed > 0 || result.updated > 0 {
                    let _ = app.emit("library-changed", ());
                }
            }
            Err(message) => {
                info.error = message.clone();
                errors.push(format!("同步「{}」失败：{message}", info.name));
                let _ = app.emit(
                    "scan-failed",
                    json!({ "sourceId": source.id, "message": message }),
                );
            }
        }
        results.push(info);
    }
    (results, errors)
}

/// 检测分类内应用更新。成功时会把 `latest_version` 写回所有分类副本并返回更新列表。
fn check_updates(db: &Db) -> Result<Vec<AppUpdateInfo>, String> {
    let candidates = db.list_update_candidates()?;
    if candidates.is_empty() {
        let _ = db.apply_update_results(&[]);
        return Ok(Vec::new());
    }
    let rows = run_winget_upgrade()?;
    let matched = match_updates(&rows, &candidates);
    let pairs: Vec<(String, String)> = matched
        .iter()
        .map(|update| (update.target.clone(), update.latest_version.clone()))
        .collect();
    db.apply_update_results(&pairs)?;
    Ok(matched)
}

// ---------------------------------------------------------------------------
// winget 调用
// ---------------------------------------------------------------------------

fn locate_winget() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let path = PathBuf::from(local).join("Microsoft\\WindowsApps\\winget.exe");
        if path.exists() {
            return path;
        }
    }
    PathBuf::from("winget")
}

fn run_winget_upgrade() -> Result<Vec<WingetUpgrade>, String> {
    let mut command = Command::new(locate_winget());
    command
        .args([
            "upgrade",
            "--include-unknown",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动 winget：{error}"))?;

    // 单独线程读空 stdout/stderr，避免输出超过管道缓冲区时 winget 卡住。
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stdout_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        if let Some(pipe) = stderr_pipe.as_mut() {
            let _ = pipe.read_to_end(&mut buffer);
        }
        buffer
    });

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= WINGET_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("winget 检测超时（120 秒）".to_string());
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(error) => {
                let _ = child.kill();
                return Err(format!("winget 运行失败：{error}"));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let stdout = String::from_utf8_lossy(&stdout);
    let stderr = String::from_utf8_lossy(&stderr);
    let rows = parse_winget_upgrade_output(&stdout);

    if !rows.is_empty() {
        return Ok(rows);
    }
    if status.success() || looks_like_no_updates(&stdout) || looks_like_no_updates(&stderr) {
        return Ok(Vec::new());
    }
    let detail = first_non_empty(&[stderr.trim(), stdout.trim()]);
    let detail: String = detail.chars().take(160).collect();
    Err(if detail.is_empty() {
        format!("winget 退出码：{status}")
    } else {
        format!("更新检测失败：{detail}")
    })
}

fn first_non_empty<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .copied()
        .find(|value| !value.is_empty())
        .unwrap_or("")
}

fn looks_like_no_updates(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "no installed package",
        "no applicable update",
        "no available upgrade",
        "no upgrades available",
        "无可用升级",
        "没有可用升级",
        "找不到与输入条件匹配的已安装程序",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

// ---------------------------------------------------------------------------
// winget 输出解析
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WingetUpgrade {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
}

pub fn parse_winget_upgrade_output(raw: &str) -> Vec<WingetUpgrade> {
    let ansi = Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap();
    let cleaned = ansi.replace_all(raw, "");
    // 进度条用 \r 覆盖同一行，统一拆成独立行后无关行会在解析阶段被忽略。
    let lines: Vec<&str> = cleaned
        .split(['\n', '\r'])
        .map(|line| line.trim_end())
        .filter(|line| !line.trim().is_empty())
        .collect();

    // 表头下一行是全由 '-' 组成的分隔线；列起点由表头每个词组的显示列位置决定。
    let Some(header_index) = lines.iter().enumerate().position(|(index, line)| {
        lines
            .get(index + 1)
            .map(|next| is_separator_line(next))
            .unwrap_or(false)
            && !is_separator_line(line)
    }) else {
        return Vec::new();
    };
    let header = lines[header_index];
    let starts = column_starts(header);
    if starts.len() < 4 {
        return Vec::new();
    }

    let mut rows = Vec::new();
    for line in lines.iter().skip(header_index + 2) {
        if is_separator_line(line) {
            continue;
        }
        let cells = split_cells(line, &starts);
        if cells.len() < 4 {
            continue;
        }
        let name = cells[0].trim();
        let id = cells[1].trim();
        let current = cells[2].trim();
        let available = cells[3].trim();
        if name.is_empty() || id.is_empty() || current.is_empty() || available.is_empty() {
            continue;
        }
        // 末尾的汇总行（“有 N 个可用更新”等）只占第一列，上面已因缺少后几列被跳过。
        rows.push(WingetUpgrade {
            name: name.to_string(),
            id: id.to_string(),
            current: current.to_string(),
            available: available.to_string(),
        });
    }
    rows
}

fn is_separator_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.len() >= 10 && trimmed.chars().all(|ch| ch == '-' || ch == ' ')
}

/// 字符在终端里的显示宽度（CJK / 全角字符占两列）。
fn char_width(ch: char) -> usize {
    match ch as u32 {
        0x1100..=0x115F
        | 0x2329..=0x232A
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

fn column_starts(header: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut column = 0usize;
    let mut in_token = false;
    for ch in header.chars() {
        if ch == ' ' || ch == '\t' {
            in_token = false;
        } else if !in_token {
            starts.push(column);
            in_token = true;
        }
        column += char_width(ch);
    }
    starts
}

fn split_cells(line: &str, starts: &[usize]) -> Vec<String> {
    let mut cells = vec![String::new(); starts.len()];
    let mut column = 0usize;
    let mut index = 0usize;
    for ch in line.chars() {
        while index + 1 < starts.len() && column >= starts[index + 1] {
            index += 1;
        }
        cells[index].push(ch);
        column += char_width(ch);
    }
    cells
        .into_iter()
        .map(|cell| cell.trim().to_string())
        .collect()
}

// ---------------------------------------------------------------------------
// 与库内项目匹配
// ---------------------------------------------------------------------------

/// 归一化应用名：忽略大小写、括号说明、"version" 字样、末尾版本号和空白标点。
/// 例如 "DuMate 1.0.101" → "dumate"，"pgAdmin 4 version 9.19" → "pgadmin4"。
pub fn normalize_name(input: &str) -> String {
    let mut without_brackets = String::new();
    let mut depth = 0i32;
    for ch in input.chars() {
        match ch {
            '(' | '（' => depth += 1,
            ')' | '）' => {
                if depth > 0 {
                    depth -= 1;
                }
            }
            _ if depth == 0 => without_brackets.push(ch),
            _ => {}
        }
    }
    let mut text = without_brackets.to_lowercase();
    text = text.replace("version", " ");

    // 逐 token 去掉结尾的纯版本号（数字和点），如 " 2.1.19"、"v1.2"。
    loop {
        let trimmed = text.trim_end();
        let Some(space) = trimmed.rfind(char::is_whitespace) else {
            break;
        };
        let last = trimmed[space..].trim();
        let core = last.trim_start_matches(['v', 'V']);
        let is_version_token = !core.is_empty()
            && core.chars().any(|ch| ch.is_ascii_digit())
            && core
                .chars()
                .all(|ch| ch.is_ascii_digit() || ch == '.');
        if !is_version_token {
            break;
        }
        text.truncate(space);
    }
    // 没有空格分隔的末尾版本号，如 "PDFgear2.1.19"（少见）不处理，避免误伤 "x64" 之类名称。
    text.chars().filter(|ch| ch.is_alphanumeric()).collect()
}

fn number_parts(value: &str) -> Vec<u64> {
    value
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

/// 比较两个版本号的数字段（按段补齐 0）；无法解析出数字时返回 None。
fn compare_versions(left: &str, right: &str) -> Option<Ordering> {
    let a = number_parts(left);
    let b = number_parts(right);
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let length = a.len().max(b.len());
    for index in 0..length {
        let x = *a.get(index).unwrap_or(&0);
        let y = *b.get(index).unwrap_or(&0);
        if x != y {
            return Some(x.cmp(&y));
        }
    }
    Some(Ordering::Equal)
}

/// winget 报告的已安装版本与本地 exe 的版本是否吻合（一方是另一方的前缀段）。
fn version_matches_current(local: &str, winget_current: &str) -> bool {
    let a = number_parts(local);
    let b = number_parts(winget_current);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a.starts_with(&b) || b.starts_with(&a)
}

fn available_is_usable(available: &str) -> bool {
    let trimmed = available.trim();
    !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("unknown")
        && !trimmed.eq_ignore_ascii_case("n/a")
        && trimmed != "-"
}

/// 本地版本已经不小于可用版本时不再提示更新（例如 winget 记录滞后于实际安装的版本）。
fn should_flag(local_version: &str, available: &str) -> bool {
    if !available_is_usable(available) {
        return false;
    }
    let local = local_version.trim();
    if local.is_empty() {
        return true;
    }
    match compare_versions(available, local) {
        Some(Ordering::Greater) => true,
        Some(_) => false,
        // 本地版本号解析不出来（如 1.0.0-beta 之外的奇怪格式）时信任 winget。
        None => true,
    }
}

/// 把 winget 的可用更新列表与库内候选项目匹配，返回每个命中目标的一条更新信息。
fn match_updates(
    rows: &[WingetUpgrade],
    candidates: &[(String, String, String)],
) -> Vec<AppUpdateInfo> {
    // (归一化项目名, 目标, 原始名, 本地版本)
    let prepared: Vec<(String, &str, &str, &str)> = candidates
        .iter()
        .map(|(target, name, version)| {
            (
                normalize_name(name),
                target.as_str(),
                name.as_str(),
                version.as_str(),
            )
        })
        .filter(|(normalized, _, _, _)| !normalized.is_empty())
        .collect();

    let mut matched: BTreeMap<String, AppUpdateInfo> = BTreeMap::new();
    for row in rows {
        let winget_name = normalize_name(&row.name);
        if winget_name.is_empty() || !available_is_usable(&row.available) {
            continue;
        }

        let mut hits: Vec<&(String, &str, &str, &str)> = prepared
            .iter()
            .filter(|(item_name, _, _, _)| *item_name == winget_name)
            .collect();
        // 名称不完全一致时，仅在包含关系且版本互相吻合时接受，避免同名不同软件误报。
        // 例如 winget 的 "Git" 还能覆盖到 "Git for Windows"、"git-cmd" 这类同版本组件。
        for entry in &prepared {
            let (item_name, target, name, version) = entry;
            if hits.iter().any(|existing| existing.1 == *target && existing.2 == *name) {
                continue;
            }
            let min_len = item_name.chars().count().min(winget_name.chars().count());
            if min_len >= 3
                && (item_name.contains(&winget_name) || winget_name.contains(item_name.as_str()))
                && version_matches_current(version, &row.current)
            {
                hits.push(entry);
            }
        }

        for (_, target, display_name, local_version) in hits {
            if !should_flag(local_version, &row.available) {
                continue;
            }
            let key = target.to_lowercase();
            let current_version = if local_version.trim().is_empty() {
                row.current.clone()
            } else {
                local_version.to_string()
            };
            let candidate = AppUpdateInfo {
                // 优先用库内名称（带版本号，方便用户和本地对应），避免 winget 名称与条目名差异过大。
                name: display_name.to_string(),
                target: target.to_string(),
                winget_id: row.id.clone(),
                current_version,
                latest_version: row.available.clone(),
            };
            match matched.get(&key) {
                Some(existing) => {
                    let newer = compare_versions(&candidate.latest_version, &existing.latest_version)
                        == Some(Ordering::Greater);
                    if newer {
                        matched.insert(key, candidate);
                    }
                }
                None => {
                    matched.insert(key, candidate);
                }
            }
        }
    }
    let mut updates: Vec<AppUpdateInfo> = matched.into_values().collect();
    updates.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    updates
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"名称                                                               ID                                      版本           可用                 源
-----------------------------------------------------------------------------------------------------------------------------------------------------
Cline                                                              Cline.ClineDesktop                      0.0.37         0.0.52               winget
Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211 Microsoft.VCRedist.2015+.x64            14.44.35211.0  14.52.37029.0        winget
微信                                                               Tencent.WeChat                          4.0.5.27       4.2.2.13             winget
有道云笔记 8.2.32                                                  Youdao.Note                             8.2.32         8.3.2                winget
Mystery App                                                        Vendor.Mystery                          1.0.0          Unknown              winget
37 个升级可用。
"#;

    #[test]
    fn parses_chinese_and_long_names() {
        let rows = parse_winget_upgrade_output(SAMPLE);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].name, "Cline");
        assert_eq!(rows[0].available, "0.0.52");
        assert_eq!(
            rows[1].name,
            "Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211"
        );
        assert_eq!(rows[1].id, "Microsoft.VCRedist.2015+.x64");
        assert_eq!(rows[2].name, "微信");
        assert_eq!(rows[3].available, "8.3.2");
        assert_eq!(rows[4].available, "Unknown");
    }

    #[test]
    fn parses_english_header_and_ansi() {
        let sample = "\u{1b}[?25lName      Id          Version   Available  Source\n-------------------------------------------------------\nGit       Git.Git     2.55.0    2.56.1.2   winget\n";
        let rows = parse_winget_upgrade_output(sample);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Git");
        assert_eq!(rows[0].current, "2.55.0");
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize_name("DuMate 1.0.101"), "dumate");
        assert_eq!(normalize_name("TRAE CN (User)"), "traecn");
        assert_eq!(normalize_name("pgAdmin 4 version 9.19"), "pgadmin");
        assert_eq!(normalize_name("Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211"), "microsoftvisualc20152022redistributable");
        assert_eq!(normalize_name("微信开发者工具 2.02.2611301"), "微信开发者工具");
        assert_eq!(normalize_name("QQ"), "qq");
    }

    #[test]
    fn compares_versions() {
        assert_eq!(compare_versions("4.103.0", "4.86.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("4.49.0.6162", "4.52.0.7792"), Some(Ordering::Less));
        assert_eq!(compare_versions("1.2", "1.2.0.0"), Some(Ordering::Equal));
        assert!(version_matches_current("2.55.0.windows.1", "2.55.0"));
        assert!(!version_matches_current("4.52.0.7792", "4.39.2.1561"));
    }

    #[test]
    fn matches_only_newer_versions() {
        let rows = vec![
            WingetUpgrade {
                name: "Cline".into(),
                id: "Cline.ClineDesktop".into(),
                current: "0.0.37".into(),
                available: "0.0.52".into(),
            },
            WingetUpgrade {
                name: "UU远程".into(),
                id: "NetEase.UU".into(),
                current: "4.39.2.1561".into(),
                available: "4.49.0.6162".into(),
            },
            WingetUpgrade {
                name: "Git".into(),
                id: "Git.Git".into(),
                current: "2.55.0".into(),
                available: "2.56.1.2".into(),
            },
            WingetUpgrade {
                name: "UnknownApp".into(),
                id: "X.Y".into(),
                current: "1.0".into(),
                available: "Unknown".into(),
            },
        ];
        let candidates = vec![
            ("D:\\Cline\\cline-app.exe".to_string(), "Cline".to_string(), "0.0.37".to_string()),
            ("D:\\UU\\GameViewer.exe".to_string(), "UU远程".to_string(), "4.52.0.7792".to_string()),
            ("D:\\apps\\Git\\git-bash.exe".to_string(), "Git".to_string(), "2.55.0.windows.1".to_string()),
            ("D:\\apps\\Git\\git-cmd.exe".to_string(), "git-cmd".to_string(), "2.55.0.windows.1".to_string()),
            ("D:\\Unknown\\app.exe".to_string(), "UnknownApp".to_string(), "0.9".to_string()),
        ];
        let matched = match_updates(&rows, &candidates);
        let names: Vec<&str> = matched.iter().map(|u| u.name.as_str()).collect();
        assert!(names.contains(&"Cline"));
        assert!(names.contains(&"Git"));
        assert!(names.contains(&"git-cmd"));
        // 本地版本 4.52 已高于 winget 报告的可用版本 4.49，不应提示更新。
        assert!(!names.contains(&"UU远程"));
        // Available 为 Unknown 时不标记。
        assert!(!names.contains(&"UnknownApp"));
        let cline = matched.iter().find(|u| u.name == "Cline").unwrap();
        assert_eq!(cline.latest_version, "0.0.52");
    }

    #[test]
    fn flags_missing_local_version() {
        assert!(should_flag("", "3.0.2"));
        assert!(should_flag("2.1.19", "3.0.2"));
        assert!(!should_flag("4.52.0.7792", "4.49.0.6162"));
    }
}