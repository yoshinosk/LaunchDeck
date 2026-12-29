use crate::models::*;
use crate::{ai, icons, platform, scanner, watcher, AppState};
use serde::Serialize;
use serde_json::{json, Value as JsonValue};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// 每批交给模型的工具数量。20 条左右既能摊薄分类清单的开销，又不容易漏项。
const AI_CLASSIFY_BATCH_SIZE: usize = 20;
/// 同时进行的模型请求数。串行是之前「速度很慢」的主因，并发 3 基本不会被常规服务商限流。
const AI_CLASSIFY_CONCURRENCY: usize = 3;
/// 单条工具最多额外重试一次（模型漏项或返回了无法归因的分类时）。
const AI_CLASSIFY_ITEM_RETRY: usize = 1;
/// 批量备注每批交给模型的工具数量；备注内容短，20 条一批和分类保持一致的节奏。
const AI_REMARK_BATCH_SIZE: usize = 20;

fn normalize_path(path: &str) -> String {
    let mut value = path.trim().replace('/', "\\");
    while value.len() > 3 && value.ends_with('\\') {
        value.pop();
    }
    value
}

fn resolve_target(item: &Item) -> String {
    if item.relative_path {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                return parent.join(&item.target).display().to_string();
            }
        }
    }
    item.target.clone()
}

fn resolve_start(item: &Item) -> String {
    if item.start_location.trim().is_empty() {
        return String::new();
    }
    if item.relative_path {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                return parent.join(&item.start_location).display().to_string();
            }
        }
    }
    item.start_location.clone()
}

fn launch_single(target: &str, args: &str, start: &str, admin: bool) -> Result<(), String> {
    platform::launch(target, args, start, admin)
}

fn launch_multi(item: &Item, admin: bool) -> Result<(), String> {
    let values: JsonValue = serde_json::from_str(&item.target)
        .map_err(|_| "多项目配置不是有效的 JSON".to_string())?;
    let entries = values
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![values]);
    if entries.is_empty() {
        return Err("多项目里没有可启动的项目".to_string());
    }
    let interval = item
        .args
        .trim()
        .parse::<u64>()
        .unwrap_or(300)
        .clamp(50, 10_000);
    for entry in entries {
        let target = entry
            .as_str()
            .map(str::to_string)
            .or_else(|| entry.get("target").and_then(|value| value.as_str()).map(str::to_string))
            .unwrap_or_default();
        if target.is_empty() {
            continue;
        }
        let args = entry
            .get("args")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let item_type = entry
            .get("type")
            .and_then(|value| value.as_i64())
            .unwrap_or(ITEM_FILE);
        let start = entry
            .get("startLocation")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        match item_type {
            ITEM_URL => platform::launch_url(&target)?,
            ITEM_APPX => platform::launch_app_id(&target)?,
            ITEM_FOLDER => platform::open_folder(&target)?,
            _ => launch_single(&target, args, start, admin)?,
        }
        std::thread::sleep(Duration::from_millis(interval));
    }
    Ok(())
}

pub fn scan_source_internal(app: &AppHandle, state: &AppState, source_id: i64) {
    // 同一源正在扫描时直接跳过，避免 watcher 抖动造成重复任务
    {
        let Ok(mut scans) = state.scans.lock() else {
            return;
        };
        if !scans.insert(source_id) {
            return;
        }
    }

    let source = match state.db.get_source(source_id) {
        Ok(source) => source,
        Err(_) => {
            if let Ok(mut scans) = state.scans.lock() {
                scans.remove(&source_id);
            }
            return;
        }
    };

    let handle = app.clone();
    let scan_state = state.clone();
    let _ = app.emit("scan-started", json!({ "sourceId": source_id }));

    tauri::async_runtime::spawn_blocking(move || {
        let scan_started = crate::now_millis();
        let outcome = scan_source_now(&handle, &scan_state, &source, scan_started);

        if let Ok(mut scans) = scan_state.scans.lock() {
            scans.remove(&source_id);
        }

        match outcome {
            Ok(result) => {
                let _ = handle.emit(
                    "scan-finished",
                    json!({ "sourceId": source_id, "count": result.total }),
                );
                let _ = handle.emit("library-changed", ());
            }
            Err(message) => {
                let _ = handle.emit(
                    "scan-failed",
                    json!({ "sourceId": source_id, "message": message }),
                );
            }
        }
    });
}

/// 实际执行一次来源扫描并写库（调用方必须已经在 state.scans 里占好该来源的扫描槽）。
/// 除普通扫描外，每日维护也复用这里来检测已安装程序 / 文件夹内容的变动。
pub fn scan_source_now(
    app: &AppHandle,
    state: &AppState,
    source: &Source,
    scan_started: i64,
) -> Result<ScanApplyResult, String> {
    let is_installed_source = source.path.eq_ignore_ascii_case(INSTALLED_SOURCE_PATH);
    let report = if is_installed_source {
        // 注册表主进程 + 开始菜单 Appx 都算「已安装程序」。
        let report = scanner::scan_installed_bundle();
        let _ = app.emit(
            "scan-progress",
            json!({ "sourceId": source.id, "found": report.tools.len() }),
        );
        report
    } else {
        scanner::scan(Path::new(&source.path), |found| {
            let _ = app.emit(
                "scan-progress",
                json!({ "sourceId": source.id, "found": found }),
            );
        })?
    };

    // 只有完整扫描才清理本次未出现过的旧项目。根目录不可访问或部分目录
    // 读取失败时保留旧记录，避免外接盘、网络盘临时掉线清空整个分类。
    state
        .db
        .apply_scan_details(source.id, scan_started, &report.tools, report.complete)
}

pub fn scan_all_internal(app: &AppHandle, state: &AppState) {
    if let Ok(sources) = state.db.list_sources() {
        for source in sources.into_iter().filter(|source| source.enabled) {
            scan_source_internal(app, state, source.id);
        }
    }
}

fn sync_folder_category(app: &AppHandle, state: &AppState, category_id: i64) {
    let Ok(category) = state.db.get_category(category_id) else {
        return;
    };
    if category.category_type != CATEGORY_FOLDER {
        return;
    }
    let Some(folder) = category.data.associate_folder_path.as_deref() else {
        return;
    };
    let Ok(sources) = state.db.list_sources() else {
        return;
    };
    let Some(source) = sources.into_iter().find(|source| {
        source.category_id == Some(category_id) && source.path.eq_ignore_ascii_case(folder)
    }) else {
        return;
    };
    if let Err(error) = watcher::watch_source(
        app.clone(),
        state.watchers.clone(),
        source.id,
        source.path.clone(),
    ) {
        eprintln!("watch folder failed: {error}");
    }
    scan_source_internal(app, state, source.id);
}

#[tauri::command]
pub fn list_sources(state: State<'_, AppState>) -> Result<Vec<Source>, String> {
    state.db.list_sources()
}

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> Result<Vec<Category>, String> {
    state.db.list_categories()
}

#[tauri::command]
pub fn create_category(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CategoryInput,
) -> Result<Category, String> {
    let category = state.db.create_category(input)?;
    sync_folder_category(&app, state.inner(), category.id);
    let settings = state.db.load_settings().unwrap_or_default();
    let _ = crate::apply_global_shortcuts(&app, &settings);
    let _ = app.emit("library-changed", ());
    Ok(category)
}

#[tauri::command]
pub fn update_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    input: CategoryInput,
) -> Result<Category, String> {
    let old_sources: Vec<Source> = state
        .db
        .list_sources()?
        .into_iter()
        .filter(|source| source.category_id == Some(id))
        .collect();
    let category = state.db.update_category(id, input)?;
    for source in old_sources {
        watcher::unwatch_source(&state.watchers, source.id);
    }
    sync_folder_category(&app, state.inner(), category.id);
    let settings = state.db.load_settings().unwrap_or_default();
    let _ = crate::apply_global_shortcuts(&app, &settings);
    let _ = app.emit("library-changed", ());
    Ok(category)
}

#[tauri::command]
pub fn update_category_data(
    state: State<'_, AppState>,
    id: i64,
    data: CategoryData,
) -> Result<Category, String> {
    state.db.update_category_data(id, data)
}

#[tauri::command]
pub fn move_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    direction: i64,
) -> Result<(), String> {
    state.db.move_category(id, direction)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn delete_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let category = state.db.get_category(id).ok();
    if let Some(category) = category {
        if category.category_type == CATEGORY_INSTALLED {
            return Err("内置「已安装程序」分类不能删除".to_string());
        }
        if category.category_type == CATEGORY_FOLDER {
            if let Some(source_id) = state
                .db
                .list_sources()?
                .into_iter()
                .find(|source| source.category_id == Some(id))
                .map(|source| source.id)
            {
                watcher::unwatch_source(&state.watchers, source_id);
            }
        }
    }
    state.db.delete_category(id)?;
    let settings = state.db.load_settings().unwrap_or_default();
    let _ = crate::apply_global_shortcuts(&app, &settings);
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn clear_normal_categories(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::models::CategoryClearResult, String> {
    let result = state.db.clear_normal_categories()?;
    let settings = state.db.load_settings().unwrap_or_default();
    let _ = crate::apply_global_shortcuts(&app, &settings);
    let _ = app.emit("library-changed", ());
    Ok(result)
}

#[tauri::command]
pub fn list_items(
    state: State<'_, AppState>,
    filter: Option<ItemFilter>,
) -> Result<Vec<Item>, String> {
    state.db.list_items(filter.unwrap_or_default())
}

#[tauri::command]
pub fn count_unique_items(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.count_unique_items()
}

#[tauri::command]
pub fn get_item(state: State<'_, AppState>, id: i64) -> Result<Item, String> {
    state.db.get_item(id)
}

#[tauri::command]
pub fn add_item(state: State<'_, AppState>, input: ItemInput) -> Result<Item, String> {
    state.db.add_item(input)
}

#[tauri::command]
pub fn update_item(
    state: State<'_, AppState>,
    id: i64,
    input: ItemInput,
) -> Result<Item, String> {
    state.db.update_item(id, input)
}

#[tauri::command]
pub fn delete_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    state.db.delete_item(id)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn move_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    category_id: i64,
    before_id: Option<i64>,
    after_id: Option<i64>,
) -> Result<(), String> {
    state.db.move_item(id, category_id, before_id, after_id)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn delete_items(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    remove_duplicates: Option<bool>,
) -> Result<usize, String> {
    let removed = state
        .db
        .delete_items(&ids, remove_duplicates.unwrap_or(false))?;
    let _ = app.emit("library-changed", ());
    Ok(removed)
}

#[tauri::command]
pub fn move_items(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    category_id: i64,
) -> Result<usize, String> {
    let moved = state.db.move_items(&ids, category_id)?;
    let _ = app.emit("library-changed", ());
    Ok(moved)
}

#[tauri::command]
pub fn find_duplicates(state: State<'_, AppState>) -> Result<Vec<DuplicateGroup>, String> {
    state.db.find_duplicates()
}

#[tauri::command]
pub fn count_invalid_items(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.count_invalid_manual_items()
}

#[tauri::command]
pub fn cleanup_invalid_items(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let removed = state.db.cleanup_invalid_manual_items()?;
    let _ = app.emit("library-changed", ());
    Ok(removed)
}

#[tauri::command]
pub fn pick_folder() -> Option<String> {
    platform::pick_folder("选择要自动收集的文件夹")
}

#[tauri::command]
pub fn pick_file() -> Option<String> {
    platform::pick_file("选择文件")
}

#[tauri::command]
pub fn pick_files() -> Vec<String> {
    platform::pick_files("选择文件")
}

#[tauri::command]
pub fn pick_icon() -> Option<String> {
    platform::pick_icon()
}

#[tauri::command]
pub fn pick_background() -> Option<String> {
    platform::pick_background()
}

#[tauri::command]
pub fn add_source(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<Source, String> {
    let normalized = normalize_path(&path);
    if normalized.is_empty() || !Path::new(&normalized).is_dir() {
        return Err("请选择一个存在的文件夹".to_string());
    }

    let source = state.db.add_source(&normalized)?;

    if let Err(error) = watcher::watch_source(
        app.clone(),
        state.watchers.clone(),
        source.id,
        source.path.clone(),
    ) {
        eprintln!("watch folder failed: {error}");
    }

    scan_source_internal(&app, state.inner(), source.id);
    Ok(source)
}

#[tauri::command]
pub fn remove_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let source = state.db.get_source(id)?;
    if source.path.eq_ignore_ascii_case(INSTALLED_SOURCE_PATH) {
        return Err("内置已安装程序扫描源不能移除".to_string());
    }
    watcher::unwatch_source(&state.watchers, id);
    state.db.remove_source(id)?;
    let _ = app.emit("library-changed", ());
    Ok(())
}

#[tauri::command]
pub fn rescan_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    state.db.get_source(id)?;
    scan_source_internal(&app, state.inner(), id);
    Ok(())
}

#[tauri::command]
pub fn scan_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    scan_all_internal(&app, state.inner());
    Ok(())
}

#[tauri::command]
pub async fn launch_item(
    state: State<'_, AppState>,
    id: i64,
    as_admin: Option<bool>,
) -> Result<(), String> {
    let item = state.db.get_item(id)?;
    // 快速搜索里的 Ctrl+Enter 可以临时以管理员身份启动，不改变项目本身的设置。
    let admin = as_admin.unwrap_or(item.run_as_admin);
    if matches!(item.item_type, ITEM_FILE | ITEM_FOLDER) {
        let target = resolve_target(&item);
        if !Path::new(&target).exists() {
            return Err("文件或文件夹不存在，可能已被移动或删除".to_string());
        }
    }
    let result = match item.item_type {
        ITEM_MULTI => launch_multi(&item, admin),
        ITEM_URL => platform::launch_url(&item.target),
        ITEM_APPX => platform::launch_app_id(&item.target),
        ITEM_FOLDER => platform::open_folder(&resolve_target(&item)),
        ITEM_SYSTEM => {
            let target = resolve_target(&item);
            let start = resolve_start(&item);
            if item.ext == "cmd" {
                platform::launch("cmd.exe", &format!("/c {target}"), &start, admin)
            } else {
                platform::launch(&target, &item.args, &start, admin)
            }
        }
        _ => {
            let target = resolve_target(&item);
            let start = resolve_start(&item);
            if item.ext == "ps1" {
                platform::launch(
                    "powershell.exe",
                    &format!("-NoProfile -ExecutionPolicy Bypass -File \"{target}\""),
                    &start,
                    admin,
                )
            } else {
                platform::launch(&target, &item.args, &start, admin)
            }
        }
    };
    if result.is_ok() {
        let settings = state.db.load_settings().unwrap_or_default();
        if settings.record_open_count {
            state.db.record_launch(id)?;
        }
    }
    result
}

#[tauri::command]
pub fn reveal_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let item = state.db.get_item(id)?;
    let target = resolve_target(&item);
    if matches!(item.item_type, ITEM_FILE | ITEM_FOLDER) {
        if !Path::new(&target).exists() {
            return Err("文件或文件夹不存在".to_string());
        }
        if item.item_type == ITEM_FOLDER {
            platform::open_folder(&target)
        } else {
            platform::reveal(&target)
        }
    } else if item.item_type == ITEM_URL {
        platform::launch_url(&item.target)
    } else {
        Err("这个项目类型没有“所在位置”".to_string())
    }
}

#[tauri::command]
pub fn open_source_folder(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let source = state.db.get_source(id)?;
    platform::open_folder(&source.path)
}

#[tauri::command]
pub fn record_search(state: State<'_, AppState>, query: String) -> Result<(), String> {
    state.db.record_search(&query)
}

#[tauri::command]
pub fn list_recent_searches(
    state: State<'_, AppState>,
    limit: Option<i64>,
) -> Result<Vec<String>, String> {
    state.db.list_searches(limit.unwrap_or(8))
}

#[tauri::command]
pub fn clear_search_history(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_searches()
}

/// 从快速搜索面板打开主界面。
#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    crate::show_main_window(&app);
    Ok(())
}

/// 从主界面手动打开快速搜索面板（不依赖全局快捷键）。
#[tauri::command]
pub fn open_quick_search(app: AppHandle) -> Result<(), String> {
    crate::show_quick_search(&app);
    Ok(())
}

#[tauri::command]
pub fn toggle_favorite(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.db.toggle_favorite(id)
}

#[tauri::command]
pub async fn get_item_icon(
    state: State<'_, AppState>,
    id: i64,
    size: Option<i64>,
) -> Result<Option<String>, String> {
    let state = state.inner().clone();
    let size = size.unwrap_or(128).clamp(32, 256);
    let handle = tauri::async_runtime::spawn_blocking(move || {
        let item = state.db.get_item(id)?;
        if let Some(icon) = item.icon.as_deref() {
            if icon.starts_with("data:") || icon.starts_with("http://") || icon.starts_with("https://") {
                return Ok::<Option<String>, String>(Some(icon.to_string()));
            }
            if Path::new(icon).is_file() {
                if let Some(data) = platform::image_to_data_url(icon, size as u32) {
                    return Ok(Some(data));
                }
            }
            if !icon.trim().is_empty() {
                return Ok::<Option<String>, String>(Some(icon.to_string()));
            }
        }
        if item.item_type == ITEM_URL {
            return Ok::<Option<String>, String>(None);
        }
        if item.item_type == ITEM_MULTI {
            return Ok::<Option<String>, String>(None);
        }
        let target = resolve_target(&item);
        // Appx 的 target 是 AUMID，裸 ID 不能作为 shell 解析名；
        // 必须走 shell:AppsFolder 才能取到应用本身的磁贴图标。
        let icon_target = if item.item_type == ITEM_APPX {
            format!("shell:AppsFolder\\{target}")
        } else {
            target
        };
        Ok(icons::get_or_create(
            &state.icons_dir,
            &icon_target,
            item.modified_at,
        ))
    });
    handle.await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn fetch_url_info(url: String) -> Result<UrlInfo, String> {
    platform::fetch_url_info(&url)
}

#[tauri::command]
pub fn list_start_apps() -> Result<Vec<AppEntry>, String> {
    platform::list_start_apps()
}

#[tauri::command]
pub fn scan_start_menu(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let groups = scanner::scan_start_menu();
    let count = state.db.import_start_menu(&groups)?;
    let _ = app.emit("library-changed", ());
    Ok(count)
}

/// 兼容旧入口：现在同步的是整个「已安装程序」（注册表主进程 + Appx），
/// 不再单独创建「应用」分类。
#[tauri::command]
pub fn scan_appx(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let source_id = state
        .db
        .list_sources()?
        .into_iter()
        .find(|source| source.path.eq_ignore_ascii_case(INSTALLED_SOURCE_PATH))
        .map(|source| source.id)
        .ok_or_else(|| "已安装程序扫描源不存在".to_string())?;
    let report = scanner::scan_installed_bundle();
    let count = state
        .db
        .apply_scan(source_id, crate::now_millis(), &report.tools, report.complete)?;
    let _ = app.emit("library-changed", ());
    Ok(count)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.db.load_settings()
}

/// 读取上次每日维护（失效清理 + 更新检测）的结果快照。
#[tauri::command]
pub fn get_maintenance_state(state: State<'_, AppState>) -> MaintenanceState {
    crate::maintenance::load_state(&state.db)
}

/// 立即执行一次维护。耗时主要在 winget 检测，放到异步线程里避免卡住界面。
#[tauri::command]
pub async fn run_maintenance_now(app: AppHandle) -> Result<MaintenanceState, String> {
    crate::maintenance::run_maintenance(&app)
}

/// 快捷键录制开关：进入录制时清空全局热键，结束录制后按已保存的设置重新注册。
#[tauri::command]
pub fn set_shortcut_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    active: bool,
) -> Result<(), String> {
    if active {
        crate::begin_shortcut_capture(&app);
    } else {
        let settings = state.db.load_settings().unwrap_or_default();
        let _ = crate::end_shortcut_capture(&app, &settings);
    }
    Ok(())
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<SettingsSaveResult, String> {
    state.db.save_settings(&settings)?;
    let _ = platform::set_startup(settings.startup);
    let shortcut_errors = crate::apply_global_shortcuts(&app, &settings);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(settings.always_top);
        let _ = window.set_resizable(!settings.lock_size);
        let _ = window.set_skip_taskbar(settings.skip_taskbar);
    }
    Ok(SettingsSaveResult {
        settings,
        shortcut_errors,
    })
}

#[tauri::command]
pub fn export_data(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(path) = platform::pick_save_file("导出 LaunchDeck 数据", "launchdeck-backup.json") else {
        return Ok(None);
    };
    let bundle = state.db.export_bundle()?;
    let content = serde_json::to_string_pretty(&bundle).map_err(|error| error.to_string())?;
    std::fs::write(&path, content).map_err(|error| error.to_string())?;
    let _ = app.emit("library-changed", ());
    Ok(Some(path))
}

#[tauri::command]
pub fn import_data(
    app: AppHandle,
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<Option<JsonValue>, String> {
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => match platform::pick_open_file("导入 LaunchDeck 数据") {
            Some(path) => PathBuf::from(path),
            None => return Ok(None),
        },
    };
    let content = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
    let bundle: JsonValue = serde_json::from_str(&content).map_err(|error| error.to_string())?;
    let (categories, items) = state.db.import_bundle(&bundle)?;
    let _ = app.emit("library-changed", ());
    Ok(Some(json!({ "categories": categories, "items": items })))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiClassifySummary {
    pub total: usize,
    pub classified: usize,
    pub added: usize,
    pub remarked: usize,
    pub created: usize,
    pub failed: usize,
    pub errors: Vec<String>,
}

fn ai_category_rank(item: &Item, categories: &[Category]) -> i32 {
    let category = categories.iter().find(|category| category.id == item.category_id);
    let base = match category {
        Some(category) if category.category_type == CATEGORY_INSTALLED => 0,
        Some(category) if category.category_type == CATEGORY_FOLDER => 1,
        Some(category)
            if category.category_type == CATEGORY_NORMAL && category.name.trim() == "未分类" =>
        {
            2
        }
        Some(_) => 3,
        None => 0,
    };
    if item.remark.trim().is_empty() {
        base
    } else {
        base + 10
    }
}

fn ai_group_representative<'a>(group: &'a [Item], categories: &[Category]) -> &'a Item {
    group
        .iter()
        .max_by_key(|item| ai_category_rank(item, categories))
        .expect("group should not be empty")
}

fn ai_category_path(category: &Category, categories: &[Category]) -> String {
    let mut names = vec![category.name.clone()];
    let mut parent = category.parent_id;
    for _ in 0..8 {
        let Some(id) = parent else { break };
        let Some(found) = categories.iter().find(|entry| entry.id == id) else {
            break;
        };
        names.push(found.name.clone());
        parent = found.parent_id;
    }
    names.reverse();
    names.join(" / ")
}

fn ai_category_prompts(categories: &[Category], groups: &[Vec<Item>]) -> Vec<ai::AiCategoryPrompt> {
    let mut counts = HashMap::<i64, i64>::new();
    let mut samples = HashMap::<i64, Vec<(i64, String)>>::new();
    for group in groups {
        let mut seen_categories = HashSet::new();
        for item in group {
            if seen_categories.insert(item.category_id) {
                *counts.entry(item.category_id).or_insert(0) += 1;
            }
            let score = item.open_count * 10
                + if item.favorite { 1000 } else { 0 }
                + if item.remark.trim().is_empty() { 0 } else { 5 };
            samples
                .entry(item.category_id)
                .or_default()
                .push((score, item.name.clone()));
        }
    }
    categories
        .iter()
        .filter(|category| {
            category.category_type == CATEGORY_NORMAL && category.name.trim() != "未分类"
        })
        .map(|category| {
            let mut sample_values = samples.remove(&category.id).unwrap_or_default();
            sample_values.sort_by(|left, right| right.0.cmp(&left.0));
            let mut seen_names = HashSet::new();
            let samples = sample_values
                .into_iter()
                .filter_map(|(_, name)| {
                    if seen_names.insert(name.clone()) {
                        Some(name)
                    } else {
                        None
                    }
                })
                .take(5)
                .collect();
            ai::AiCategoryPrompt {
                id: category.id,
                name: category.name.clone(),
                path: ai_category_path(category, categories),
                category_type: category.category_type,
                item_count: counts.get(&category.id).copied().unwrap_or(0),
                samples,
            }
        })
        .collect()
}

fn ai_forbidden_names(categories: &[Category]) -> Vec<String> {
    let mut names = categories
        .iter()
        .map(|category| category.name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    names.push("未分类".to_string());
    names.sort();
    names.dedup();
    names
}

fn ai_categories_version(categories: &[Category]) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    categories.len().hash(&mut hasher);
    for category in categories {
        category.id.hash(&mut hasher);
        category.name.hash(&mut hasher);
        category.category_type.hash(&mut hasher);
    }
    format!("{:x}", hasher.finish())
}

fn ai_group_context(group: &[Item], categories: &[Category]) -> ai::AiItemContext {
    let representative = ai_group_representative(group, categories);
    let mut existing_categories = group
        .iter()
        .filter_map(|item| {
            categories
                .iter()
                .find(|category| category.id == item.category_id)
                .map(|category| category.name.clone())
        })
        .collect::<Vec<_>>();
    existing_categories.sort();
    existing_categories.dedup();
    let remark = group
        .iter()
        .map(|item| item.remark.trim())
        .find(|remark| !remark.is_empty())
        .unwrap_or("")
        .to_string();
    let keywords = group
        .iter()
        .map(|item| item.keywords.trim())
        .find(|keywords| !keywords.is_empty())
        .unwrap_or("")
        .to_string();
    let source_kind = if group.iter().any(|item| item.source_id.is_some()) {
        "自动扫描来源".to_string()
    } else {
        "手动添加".to_string()
    };
    let open_count = group.iter().map(|item| item.open_count).max().unwrap_or(0);
    let favorite = group.iter().any(|item| item.favorite);
    let needs_remark = group.iter().all(|item| item.remark.trim().is_empty());
    let mut context = ai::AiItemContext {
        name: representative.name.clone(),
        target: representative.target.clone(),
        item_type: representative.item_type,
        remark,
        company: representative.company.clone(),
        product_name: representative.product_name.clone(),
        file_version: representative.file_version.clone(),
        category_id: representative.category_id,
        existing_categories,
        keywords,
        parent_dir: String::new(),
        source_kind,
        open_count,
        favorite,
        needs_remark,
        product_family: String::new(),
        family_categories: Vec::new(),
    };
    context.product_family = ai::product_family_key(&context);
    context
}

/// 单项分类时，前端只传了少量上下文；这里用数据库补齐关键词、已有分类和同产品分类，
/// 避免模型只看到名称和路径。
fn ai_enrich_context_from_db(
    context: &mut ai::AiItemContext,
    categories: &[Category],
    groups: &[Vec<Item>],
) {
    let key = crate::db::item_target_key(context.item_type, &context.target);
    let matched = groups.iter().find(|group| {
        group
            .iter()
            .any(|item| crate::db::item_target_key(item.item_type, &item.target) == key)
            || (!context.name.trim().is_empty()
                && group
                    .iter()
                    .any(|item| item.name.trim().eq_ignore_ascii_case(context.name.trim())))
    });
    let Some(group) = matched else {
        return;
    };
    let filled = ai_group_context(group, categories);
    if context.name.trim().is_empty() {
        context.name = filled.name.clone();
    }
    if context.target.trim().is_empty() {
        context.target = filled.target.clone();
    }
    if context.item_type == 0 {
        context.item_type = filled.item_type;
    }
    if context.remark.trim().is_empty() {
        context.remark = filled.remark.clone();
    }
    if context.company.trim().is_empty() {
        context.company = filled.company.clone();
    }
    if context.product_name.trim().is_empty() {
        context.product_name = filled.product_name.clone();
    }
    if context.file_version.trim().is_empty() {
        context.file_version = filled.file_version.clone();
    }
    if context.category_id == 0 {
        context.category_id = filled.category_id;
    }
    if context.keywords.trim().is_empty() {
        context.keywords = filled.keywords.clone();
    }
    if context.source_kind.trim().is_empty() {
        context.source_kind = filled.source_kind.clone();
    }
    context.open_count = context.open_count.max(filled.open_count);
    context.favorite |= filled.favorite;
    context.needs_remark = filled.needs_remark;
    context.existing_categories = filled.existing_categories.clone();
    if context.product_family.trim().is_empty() {
        context.product_family = filled.product_family.clone();
    }
    if context.product_family.trim().is_empty() {
        context.product_family = ai::product_family_key(context);
    }
    let family = context.product_family.clone();
    let mut family_categories = groups
        .iter()
        .filter(|other| {
            let Some(first) = other.first() else { return false };
            ai::product_family_key(&ai_group_context(other, categories))
                .eq_ignore_ascii_case(&family)
                && !other
                    .iter()
                    .any(|item| item.category_id == context.category_id)
                && !first.name.trim().is_empty()
        })
        .filter_map(|other| {
            other
                .iter()
                .find_map(|item| {
                    categories
                        .iter()
                        .find(|category| category.id == item.category_id)
                        .map(|category| category.name.clone())
                })
        })
        .collect::<Vec<_>>();
    family_categories.sort();
    family_categories.dedup();
    family_categories.truncate(8);
    context.family_categories = family_categories;
}

struct AiWorkUnit {
    indices: Vec<usize>,
    context: ai::AiItemContext,
    representative_id: i64,
    target_key: String,
    product_family: String,
    rejected_categories: Vec<i64>,
}

enum UnitResolution {
    Suggestion(ai::AiCategorySuggestion, String),
    Ai,
}

fn ai_generic_family(key: &str) -> bool {
    key.len() < 3
        || matches!(
            key,
            "app" | "apps" | "setup" | "install" | "installer" | "program" | "tool" | "launcher"
        )
}

/// 预设分类模式：AI 只能把新分类落到用户选定的分类集里，越界项转人工复核。
fn ai_apply_preset_category(
    suggestion: &mut ai::AiCategorySuggestion,
    preset_categories: &[String],
) {
    if suggestion.category_id != 0 || preset_categories.is_empty() {
        return;
    }
    if let Some(canonical) = preset_categories
        .iter()
        .find(|name| ai::category_name_key(name) == ai::category_name_key(&suggestion.category_name))
    {
        suggestion.category_name = canonical.clone();
        return;
    }
    suggestion.category_id = -1;
    suggestion.category_name.clear();
    suggestion.reason = "AI 建议的新分类不在本次预设分类集内".to_string();
    suggestion.uncertain = true;
}

fn ai_apply_preset_batch_category(
    suggestion: &mut ai::AiBatchSuggestion,
    preset_categories: &[String],
) {
    if suggestion.category_id != 0 || preset_categories.is_empty() {
        return;
    }
    if let Some(canonical) = preset_categories
        .iter()
        .find(|name| ai::category_name_key(name) == ai::category_name_key(&suggestion.category_name))
    {
        suggestion.category_name = canonical.clone();
        return;
    }
    suggestion.category_id = -1;
    suggestion.category_name.clear();
    suggestion.reason = "AI 建议的新分类不在本次预设分类集内".to_string();
    suggestion.uncertain = true;
}

fn ai_unit_plan_items(
    groups: &[Vec<Item>],
    categories: &[Category],
    unit: &AiWorkUnit,
    suggestion: &ai::AiCategorySuggestion,
    origin: &str,
    threshold: f64,
    allow_new_categories: bool,
    failure: Option<&str>,
) -> Vec<AiPlanItem> {
    let mut items = Vec::new();
    for index in &unit.indices {
        let group = &groups[*index];
        let representative = ai_group_representative(group, categories);
        let mut category_id = suggestion.category_id;
        let mut category_name = suggestion.category_name.clone();
        let mut reason = suggestion.reason.clone();
        if category_id == 0 && !allow_new_categories {
            category_id = -1;
            category_name.clear();
            reason = if reason.is_empty() {
                "已禁用自动新建分类".to_string()
            } else {
                format!("{reason}（已禁用自动新建分类）")
            };
        }
        if category_id > 0 {
            if let Some(category) = categories
                .iter()
                .find(|category| category.id == category_id && category.category_type == CATEGORY_NORMAL)
            {
                category_name = category.name.clone();
            } else {
                category_id = -1;
                category_name.clear();
                reason = "AI 返回的分类不存在".to_string();
            }
        }
        let status = if let Some(failure) = failure {
            let _ = failure;
            "failed"
        } else if category_id == -1 {
            "skipped_unknown"
        } else if category_id > 0
            && group.iter().any(|item| item.category_id == category_id)
        {
            "existing"
        } else if suggestion.confidence < threshold || suggestion.uncertain {
            "review"
        } else {
            "suggested"
        };
        let needs_remark = group.iter().all(|item| item.remark.trim().is_empty());
        items.push(AiPlanItem {
            item_id: representative.id,
            source_item_id: representative.id,
            target_key: crate::db::item_target_key(representative.item_type, &representative.target),
            name: representative.name.clone(),
            target: representative.target.clone(),
            item_type: representative.item_type,
            product_family: unit.product_family.clone(),
            category_id,
            // 这里用校正后的名称：category_id > 0 时已经换成真实分类名，
            // 不要再退回模型的原始写法（可能为空或大小写不一致）。
            category_name: category_name.clone(),
            confidence: suggestion.confidence,
            reason: failure
                .map(|message| message.chars().take(90).collect::<String>())
                .unwrap_or(reason),
            alternatives: suggestion.alternatives.clone(),
            remark: if needs_remark && failure.is_none() {
                suggestion.remark.clone()
            } else {
                String::new()
            },
            status: status.to_string(),
            is_new_category: category_id == 0,
            needs_remark,
            origin: origin.to_string(),
        });
    }
    items
}

async fn ai_build_plan(
    app: &AppHandle,
    state: &AppState,
    options: AiClassifyOptions,
) -> Result<AiClassifyPlan, String> {
    let db = state.db.clone();
    let settings = db.load_settings()?;
    let categories = db.list_categories()?;
    let groups = db.list_item_groups()?;
    if groups.is_empty() {
        return Err("没有可分类的工具".to_string());
    }

    let mode = options
        .mode
        .clone()
        .unwrap_or_else(|| settings.ai_classify_mode.trim().to_string());
    let mode = if matches!(mode.as_str(), "full" | "retry" | "incremental") {
        mode
    } else {
        "incremental".to_string()
    };
    let force = options.force.unwrap_or(false) || mode == "full" || mode == "retry";
    let include_installed = options
        .include_installed
        .unwrap_or(settings.ai_include_installed);
    let allow_new_categories = options
        .allow_new_categories
        .unwrap_or(settings.ai_allow_new_categories);
    let preset_categories = options
        .preset_category_names
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .fold(Vec::<String>::new(), |mut names, name| {
            if !names
                .iter()
                .any(|existing| ai::category_name_key(existing) == ai::category_name_key(&name))
            {
                names.push(name);
            }
            names
        });
    let preset_mode = !preset_categories.is_empty();
    let allow_new_categories = if preset_mode {
        true
    } else {
        allow_new_categories
    };
    let max_new_categories = if preset_mode {
        preset_categories.len().min(64)
    } else {
        options
            .max_new_categories
            .unwrap_or(settings.ai_max_new_categories)
            .clamp(0, 64) as usize
    };
    let threshold = options
        .confidence_threshold
        .unwrap_or(settings.ai_confidence_threshold)
        .clamp(0.0, 1.0);
    let privacy_mode = match options
        .privacy_mode
        .as_deref()
        .unwrap_or(settings.ai_privacy_mode.trim())
    {
        "redacted" => "redacted",
        "name" => "name",
        _ => "full",
    };

    let mut explicit_ids = options.item_ids.clone();
    let mut retry_error = None;
    if options.retry_run_id.is_some() {
        let Some(plan) = db.load_ai_run(options.retry_run_id.as_deref().unwrap_or(""))? else {
            return Err("找不到要重试的分类计划".to_string());
        };
        let ids = plan
            .items
            .iter()
            .filter(|item| item.status == "failed")
            .map(|item| item.item_id)
            .collect::<Vec<_>>();
        if ids.is_empty() {
            retry_error = Some("该计划里没有失败项".to_string());
        } else {
            explicit_ids = Some(ids);
        }
    }
    if let Some(message) = retry_error {
        return Err(message);
    }
    let explicit = explicit_ids.is_some();
    let category_by_id = categories
        .iter()
        .map(|category| (category.id, category.clone()))
        .collect::<HashMap<_, _>>();

    let mut selected = Vec::<usize>::new();
    for (index, group) in groups.iter().enumerate() {
        if let Some(ids) = &explicit_ids {
            if !group.iter().any(|item| ids.contains(&item.id)) {
                continue;
            }
        }
        let types = group
            .iter()
            .filter_map(|item| category_by_id.get(&item.category_id).map(|category| category.category_type))
            .collect::<Vec<_>>();
        // types 为空说明记录引用了不存在的分类（旧库残留）。这时不能靠 all() 的
        // 空迭代真值把它当成「已安装 / 文件夹」静默跳过，交给后续流程处理。
        if !explicit && !types.is_empty() {
            if !include_installed && types.iter().all(|kind| *kind == CATEGORY_INSTALLED) {
                continue;
            }
            if types.iter().all(|kind| *kind == CATEGORY_FOLDER) {
                continue;
            }
        }
        if !explicit && !force {
            let already_classified = group.iter().any(|item| {
                item.ai_classified_at.is_some()
                    && item.ai_category_id == Some(item.category_id)
                    && item.ai_confidence.unwrap_or(0.0) >= threshold
            });
            if already_classified {
                continue;
            }
            // 只跳过「已经放进具名普通分类并写过备注」的手动整理项。「未分类」里的工具
            // 虽然备注可能非空，但正是最需要被归类的对象，不能一起跳过。
            let curated = group.iter().any(|item| {
                category_by_id
                    .get(&item.category_id)
                    .map(|category| {
                        category.category_type == CATEGORY_NORMAL
                            && category.name.trim() != "未分类"
                    })
                    .unwrap_or(false)
            });
            if curated
                && types.iter().all(|kind| *kind == CATEGORY_NORMAL)
                && group.iter().any(|item| !item.remark.trim().is_empty())
                && !group.iter().any(|item| item.ai_classified_at.is_some())
            {
                continue;
            }
        }
        selected.push(index);
    }

    let plan_items_total = selected.len();
    if selected.is_empty() {
        return Ok(AiClassifyPlan {
            run_id: format!("airun_{}", crate::now_millis()),
            mode,
            total: 0,
            categories_version: ai_categories_version(&categories),
            items: Vec::new(),
            new_categories: Vec::new(),
            errors: vec!["没有需要分类的工具；已分类的记录不会被重复处理".to_string()],
            stats: AiPlanStats::default(),
            created_at: crate::now_millis(),
            cancelled: false,
        });
    }

    let mut family_map = HashMap::<String, Vec<usize>>::new();
    if explicit {
        for index in &selected {
            family_map.insert(format!("item#{index}"), vec![*index]);
        }
    } else {
        for index in &selected {
            let context = ai_group_context(&groups[*index], &categories);
            let family = context.product_family;
            let key = if ai_generic_family(&family) {
                format!("{family}#{index}")
            } else {
                family
            };
            family_map.entry(key).or_default().push(*index);
        }
    }

    let prompt_categories: Vec<Category> = if preset_mode {
        categories
            .iter()
            .filter(|category| {
                category.category_type == CATEGORY_NORMAL
                    && preset_categories.iter().any(|name| {
                        ai::category_name_key(name) == ai::category_name_key(&category.name)
                    })
            })
            .cloned()
            .collect()
    } else {
        categories.clone()
    };
    let mut prompts = ai_category_prompts(&prompt_categories, &groups);
    if preset_mode {
        // 预设分类可能还没有在库里创建。把它们作为 id=0 的「待创建」分类一起给模型，
        // 否则模型看不到任何可选分类，只能乱编 id，导致整批结果对不上。
        for preset in &preset_categories {
            if !prompts
                .iter()
                .any(|prompt| ai::category_name_key(&prompt.name) == ai::category_name_key(preset))
            {
                prompts.push(ai::AiCategoryPrompt {
                    id: 0,
                    name: preset.clone(),
                    path: preset.clone(),
                    category_type: CATEGORY_NORMAL,
                    item_count: 0,
                    samples: Vec::new(),
                });
            }
        }
    }
    let forbidden = ai_forbidden_names(&categories);
    let categories_version = ai_categories_version(&categories);
    let mut units = Vec::<AiWorkUnit>::new();
    for (_, indices) in family_map {
        let representative = indices
            .iter()
            .map(|index| ai_group_representative(&groups[*index], &categories))
            .max_by_key(|item| ai_category_rank(item, &categories))
            .expect("unit should not be empty")
            .clone();
        let mut context = indices
            .iter()
            .map(|index| ai_group_context(&groups[*index], &categories))
            .max_by_key(|context| {
                if context.remark.trim().is_empty() { 0 } else { 1 }
            })
            .expect("unit should not be empty");
        context.existing_categories = indices
            .iter()
            .flat_map(|index| ai_group_context(&groups[*index], &categories).existing_categories)
            .collect::<Vec<_>>();
        context.existing_categories.sort();
        context.existing_categories.dedup();
        if preset_mode {
            context.existing_categories.retain(|name| {
                preset_categories
                    .iter()
                    .any(|preset| ai::category_name_key(preset) == ai::category_name_key(name))
            });
        }
        context.needs_remark = indices
            .iter()
            .all(|index| groups[*index].iter().all(|item| item.remark.trim().is_empty()));
        context.open_count = indices
            .iter()
            .flat_map(|index| groups[*index].iter().map(|item| item.open_count))
            .max()
            .unwrap_or(0);
        context.favorite = indices
            .iter()
            .flat_map(|index| groups[*index].iter())
            .any(|item| item.favorite);
        let family = context.product_family.clone();
        let mut family_categories = indices
            .iter()
            .flat_map(|index| groups[*index].iter())
            .filter_map(|item| {
                categories
                    .iter()
                    .find(|category| category.id == item.category_id)
                    .map(|category| category.name.clone())
            })
            .collect::<Vec<_>>();
        family_categories.sort();
        family_categories.dedup();
        if preset_mode {
            family_categories.retain(|name| {
                preset_categories
                    .iter()
                    .any(|preset| ai::category_name_key(preset) == ai::category_name_key(name))
            });
        }
        family_categories.truncate(8);
        context.family_categories = family_categories;
        let target_key =
            crate::db::item_target_key(representative.item_type, &representative.target);
        let rejected_categories = db
            .ai_rejected_categories(&target_key)
            .unwrap_or_default();
        units.push(AiWorkUnit {
            indices,
            context,
            representative_id: representative.id,
            target_key,
            product_family: family,
            rejected_categories,
        });
    }
    units.sort_by(|left, right| left.context.name.to_lowercase().cmp(&right.context.name.to_lowercase()));

    let mut stats = AiPlanStats {
        total: plan_items_total,
        candidates: units.len(),
        ..Default::default()
    };
    let mut resolutions = Vec::<UnitResolution>::new();
    for unit in &units {
        if !force {
            if let Some(rule) = ai::rule_suggest(&unit.context, &prompts) {
                let mut rule = rule;
                ai_apply_preset_category(&mut rule, &preset_categories);
                // 预设模式下规则可能落到预设集外；这时不能算命中，要继续交给缓存/模型判断。
                if rule.category_id != -1
                    && !rule.uncertain
                    && !unit.rejected_categories.contains(&rule.category_id)
                {
                    stats.rule += 1;
                    resolutions.push(UnitResolution::Suggestion(rule, "rule".to_string()));
                    continue;
                }
            }
            if settings.ai_cache_enabled {
                if let Some(cache) = db.get_ai_cache(&unit.target_key, &categories_version)? {
                    if categories
                        .iter()
                        .any(|category| category.id == cache.category_id && category.category_type == CATEGORY_NORMAL)
                        && (!preset_mode
                            || preset_categories.iter().any(|preset| {
                                ai::category_name_key(preset)
                                    == ai::category_name_key(&cache.category_name)
                            }))
                        && !unit.rejected_categories.contains(&cache.category_id)
                    {
                        stats.cache += 1;
                        resolutions.push(UnitResolution::Suggestion(
                            ai::AiCategorySuggestion {
                                category_id: cache.category_id,
                                category_name: cache.category_name,
                                reason: cache.reason,
                                confidence: cache.confidence,
                                alternatives: cache.alternatives,
                                uncertain: false,
                                remark: String::new(),
                            },
                            "cache".to_string(),
                        ));
                        continue;
                    }
                }
            }
        }
        resolutions.push(UnitResolution::Ai);
    }

    let ai_indices = resolutions
        .iter()
        .enumerate()
        .filter_map(|(index, resolution)| matches!(resolution, UnitResolution::Ai).then_some(index))
        .collect::<Vec<_>>();
    let config = if ai_indices.is_empty() {
        None
    } else {
        Some(ai::AiConfig::from_settings_for(&settings, "classify")?)
    };
    let mut calls = 0usize;
    let mut failures = HashMap::<usize, String>::new();
    let mut resolved = HashMap::<i64, (ai::AiBatchSuggestion, String)>::new();

    if let Some(config) = config.as_ref() {
        let mut pending = ai_indices
            .chunks(AI_CLASSIFY_BATCH_SIZE)
            .map(|chunk| chunk.to_vec())
            .collect::<Vec<_>>();
        pending.reverse();
        // 每条工具最多补问 AI_CLASSIFY_ITEM_RETRY 次，避免模型漏项/写错分类时直接判失败。
        let mut retried = HashMap::<usize, usize>::new();
        let cancel_flag = state.ai_cancelled.clone();
        let cancel_signal = state.ai_cancel.clone();

        let mut active = Vec::new();
        // 队列空了也要把还在跑的请求收完，否则结果会被直接丢掉。
        while !pending.is_empty() || !active.is_empty() {
            if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            // 先凑满并发窗口，再逐个取结果；未取到的请求在后台继续跑，不会阻塞后面的批次。
            while active.len() < AI_CLASSIFY_CONCURRENCY && !pending.is_empty() {
                if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let batch = pending.pop().expect("pending should not be empty");
                let payload = batch
                    .iter()
                    .map(|index| {
                        (
                            units[*index].representative_id,
                            units[*index].context.clone(),
                        )
                    })
                    .collect::<Vec<_>>();
                let prompts_task = prompts.clone();
                let forbidden_task = forbidden.clone();
                let presets_task = preset_categories.clone();
                let config_task = config.clone();
                let cancel_task = cancel_signal.clone();
                calls += 1;
                let call_no = calls;
                active.push((
                    batch,
                    call_no,
                    tauri::async_runtime::spawn(async move {
                        ai::classify_chunk(
                            &config_task,
                            &payload,
                            &prompts_task,
                            &forbidden_task,
                            &presets_task,
                            privacy_mode,
                            Some(cancel_task.as_ref()),
                        )
                        .await
                    }),
                ));
            }
            if active.is_empty() {
                break;
            }

            let (batch, call_no, handle) = active.remove(0);
            let outcome = match handle.await {
                Ok(result) => result,
                Err(error) => Err(format!("AI 请求任务异常：{error}")),
            };
            match outcome {
                Ok(parsed) => {
                    for suggestion in parsed.suggestions {
                        if batch
                            .iter()
                            .any(|index| units[*index].representative_id == suggestion.id)
                            && !resolved.contains_key(&suggestion.id)
                        {
                            resolved.insert(suggestion.id, (suggestion, "ai".to_string()));
                        }
                    }
                    // 这一批里出错和漏掉的项合并成一次补问，避免一个 20 条的批次
                    // 漏掉 10 条时发出 10 次单条请求。
                    let mut retry_indices = Vec::<usize>::new();
                    for error in parsed.errors {
                        let target = error
                            .strip_prefix("id=")
                            .and_then(|rest| rest.split(['：', ':']).next())
                            .and_then(|value| value.trim().parse::<i64>().ok())
                            .and_then(|id| {
                                batch
                                    .iter()
                                    .find(|index| units[**index].representative_id == id)
                                    .copied()
                            });
                        let Some(index) = target else {
                            if stats.errors.len() < 20 {
                                stats.errors.push(format!("第 {call_no} 批：{error}"));
                            }
                            continue;
                        };
                        // 同一 id 已经拿到结果、已失败或已排队补问时，重复的错误行
                        // 不再重复计数，否则第二次错误会把正在补问的项提前判失败。
                        if resolved.contains_key(&units[index].representative_id)
                            || failures.contains_key(&index)
                            || retry_indices.contains(&index)
                        {
                            continue;
                        }
                        let message = error
                            .split_once('：')
                            .map(|(_, rest)| rest.to_string())
                            .unwrap_or_else(|| error.clone());
                        let attempts = retried.entry(index).or_insert(0);
                        *attempts += 1;
                        if *attempts <= AI_CLASSIFY_ITEM_RETRY {
                            retry_indices.push(index);
                        } else {
                            failures.insert(index, message);
                        }
                    }
                    for index in batch.iter().copied() {
                        if resolved.contains_key(&units[index].representative_id)
                            || failures.contains_key(&index)
                            || retry_indices.contains(&index)
                        {
                            continue;
                        }
                        // 模型漏掉的项补问一次；合批发送比逐条发送省得多。
                        let attempts = retried.entry(index).or_insert(0);
                        *attempts += 1;
                        if *attempts <= AI_CLASSIFY_ITEM_RETRY {
                            retry_indices.push(index);
                        } else {
                            failures
                                .insert(index, "模型未返回该工具的分类结果".to_string());
                        }
                    }
                    if !retry_indices.is_empty() {
                        retry_indices.sort_unstable();
                        pending.push(retry_indices);
                    }
                }
                Err(error) => {
                    if error == "已取消" {
                        break;
                    }
                    // is_retryable_classification_error 已排除 429：chat_inner 按
                    // Retry-After 退避重试过，继续拆批只会让请求数翻倍、限流更久。
                    if ai::is_retryable_classification_error(&error) {
                        if batch.len() > 1 {
                            let half = batch.len() / 2;
                            pending.push(batch[..half].to_vec());
                            pending.push(batch[half..].to_vec());
                        } else {
                            let index = batch[0];
                            let attempts = retried.entry(index).or_insert(0);
                            *attempts += 1;
                            if *attempts <= AI_CLASSIFY_ITEM_RETRY {
                                pending.push(batch);
                            } else {
                                failures.insert(index, error.clone());
                                if stats.errors.len() < 20 {
                                    stats.errors.push(format!("第 {call_no} 批：{error}"));
                                }
                            }
                        }
                    } else {
                        for index in batch {
                            failures.insert(index, error.clone());
                        }
                        if stats.errors.len() < 20 {
                            stats.errors.push(format!("第 {call_no} 批：{error}"));
                        }
                    }
                }
            }
            let done = stats.rule
                + stats.cache
                + resolved.len()
                + failures.len();
            let _ = app.emit(
                "ai-classify-progress",
                json!({
                    "phase": "plan",
                    "done": done,
                    "total": units.len(),
                    "rule": stats.rule,
                    "cache": stats.cache,
                    "ai": resolved.len(),
                    "failed": failures.len(),
                    "calls": calls,
                    "newCategories": 0,
                }),
            );
        }
    }
    let cancel_requested = state.ai_cancelled.load(std::sync::atomic::Ordering::SeqCst);
    let processed = stats.rule + stats.cache + resolved.len() + failures.len();
    let cancelled = cancel_requested && processed < units.len();
    if cancelled {
        if stats.errors.len() < 20 {
            stats.errors.push("已取消：未完成的工具没有加入本次计划".to_string());
        }
    }

    let mut items = Vec::<AiPlanItem>::new();
    for (index, unit) in units.iter().enumerate() {
        match &resolutions[index] {
            UnitResolution::Suggestion(suggestion, origin) => {
                items.extend(ai_unit_plan_items(
                    &groups,
                    &categories,
                    unit,
                    suggestion,
                    origin,
                    threshold,
                    allow_new_categories,
                    None,
                ));
            }
            UnitResolution::Ai => {
                if let Some((suggestion, origin)) = resolved.get(&unit.representative_id) {
                    stats.ai += 1;
                    let mut suggestion = suggestion.clone();
                    ai_apply_preset_batch_category(&mut suggestion, &preset_categories);
                    if suggestion.category_id > 0
                        && unit.rejected_categories.contains(&suggestion.category_id)
                    {
                        suggestion.category_id = -1;
                        suggestion.category_name.clear();
                        suggestion.reason = "你之前手动把这个工具移出了该分类，已跳过".to_string();
                        suggestion.uncertain = true;
                    }
                    items.extend(ai_unit_plan_items(
                        &groups,
                        &categories,
                        unit,
                        &ai::AiCategorySuggestion {
                            category_id: suggestion.category_id,
                            category_name: suggestion.category_name.clone(),
                            reason: suggestion.reason.clone(),
                            confidence: suggestion.confidence,
                            alternatives: suggestion.alternatives.clone(),
                            uncertain: suggestion.uncertain,
                            remark: suggestion.remark.clone(),
                        },
                        origin,
                        threshold,
                        allow_new_categories,
                        None,
                    ));
                    if suggestion.category_id > 0 && !suggestion.uncertain {
                        let _ = db.put_ai_cache(
                            &unit.target_key,
                            &categories_version,
                            suggestion.category_id,
                            &suggestion.category_name,
                            suggestion.confidence,
                            &suggestion.reason,
                            &suggestion.alternatives,
                        );
                    }
                } else if !cancelled || failures.contains_key(&index) {
                    let error = failures
                        .get(&index)
                        .cloned()
                        .unwrap_or_else(|| "AI 未返回结果".to_string());
                    items.extend(ai_unit_plan_items(
                        &groups,
                        &categories,
                        unit,
                        &ai::AiCategorySuggestion {
                            category_id: -1,
                            category_name: String::new(),
                            reason: error.clone(),
                            confidence: 0.0,
                            alternatives: Vec::new(),
                            uncertain: true,
                            remark: String::new(),
                        },
                        "ai",
                        threshold,
                        allow_new_categories,
                        Some(error.as_str()),
                    ));
                }
            }
        }
    }

    let mut new_counts = HashMap::<String, (String, i64)>::new();
    for item in &items {
        if item.category_id == 0 {
            let key = ai::category_name_key(&item.category_name);
            let entry = new_counts
                .entry(key)
                .or_insert((item.category_name.clone(), 0));
            entry.1 += 1;
        }
    }
    let mut allowed_names = new_counts
        .values()
        .cloned()
        .collect::<Vec<_>>();
    allowed_names.sort_by(|left, right| right.1.cmp(&left.1));
    if allowed_names.len() > max_new_categories as usize {
        let allowed = allowed_names
            .iter()
            .take(max_new_categories as usize)
            .map(|(name, _)| ai::category_name_key(name))
            .collect::<HashSet<_>>();
        for item in &mut items {
            if item.category_id == 0 && !allowed.contains(&ai::category_name_key(&item.category_name)) {
                item.category_id = -1;
                item.status = "review".to_string();
                item.reason = format!("{}（超出本次新分类上限）", item.reason);
                item.is_new_category = false;
            }
        }
    }
    let mut new_categories = allowed_names
        .into_iter()
        .take(max_new_categories as usize)
        .map(|(name, count)| AiNewCategory {
            icon: crate::db::default_category_icon(&name),
            name,
            count,
        })
        .collect::<Vec<_>>();
    new_categories.sort_by(|left, right| right.count.cmp(&left.count));

    stats.review = items.iter().filter(|item| item.status == "review").count();
    stats.skipped = items
        .iter()
        .filter(|item| item.status == "skipped_unknown")
        .count();
    stats.new_categories = new_categories.len();
    stats.calls = calls;
    stats.cached_categories = stats.cache;

    let run_id = format!("airun_{}", crate::now_millis());
    let plan = AiClassifyPlan {
        run_id,
        mode,
        total: items.len(),
        categories_version,
        items,
        new_categories,
        errors: stats.errors.clone(),
        stats,
        created_at: crate::now_millis(),
        cancelled,
    };
    db.save_ai_run(&plan)?;
    let _ = app.emit(
        "ai-classify-progress",
        json!({
            "phase": "plan",
            "done": plan.stats.candidates,
            "total": plan.stats.candidates,
            "rule": plan.stats.rule,
            "cache": plan.stats.cache,
            "ai": plan.stats.ai,
            "failed": plan.stats.skipped,
            "calls": plan.stats.calls,
            "newCategories": plan.stats.new_categories,
        }),
    );
    Ok(plan)
}

async fn ai_run_plan(
    app: AppHandle,
    state: &AppState,
    options: AiClassifyOptions,
) -> Result<AiClassifyPlan, String> {
    if state
        .ai_running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return Err("已有 AI 任务在运行，请先等待或取消".to_string());
    }
    state
        .ai_cancelled
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let result = ai_build_plan(&app, state, options).await;
    state
        .ai_running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    result
}

async fn ai_run_apply(
    app: AppHandle,
    state: &AppState,
    run_id: String,
    decisions: Vec<AiDecision>,
) -> Result<AiApplyResult, String> {
    if state
        .ai_running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return Err("已有 AI 任务在运行，请先等待或取消".to_string());
    }
    let result = (|| {
        let settings = state.db.load_settings()?;
        let plan = state
            .db
            .load_ai_run(&run_id)?
            .ok_or_else(|| "找不到要应用的分类计划".to_string())?;
        let allow_new = settings.ai_allow_new_categories
            || !plan.new_categories.is_empty()
            || decisions
                .iter()
                .any(|decision| decision.category_id == 0 && !decision.category_name.trim().is_empty());
        let max_new = settings
            .ai_max_new_categories
            .max(plan.new_categories.len() as i64)
            .max(decisions.len() as i64);
        state
            .db
            .apply_ai_plan(&run_id, &decisions, allow_new, max_new)
    })();
    state
        .ai_running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let result = result?;
    let _ = app.emit("library-changed", ());
    let _ = app.emit(
        "ai-classify-progress",
        json!({
            "phase": "apply",
            "done": result.applied,
            "total": result.total,
            "failed": result.failed,
            "newCategories": result.created_categories.len(),
        }),
    );
    Ok(result)
}

#[tauri::command]
pub async fn ai_test_connection(
    app: AppHandle,
    config: Option<ai::AiConfigInput>,
) -> Result<String, String> {
    let resolved = match config {
        Some(input) => ai::AiConfig::from_input(input)?,
        None => {
            let settings = {
                let state = app.state::<AppState>();
                state.db.load_settings()?
            };
            ai::AiConfig::from_settings(&settings)?
        }
    };
    ai::test_connection(&resolved).await
}

#[tauri::command]
pub async fn ai_generate_remark(
    app: AppHandle,
    context: ai::AiItemContext,
) -> Result<String, String> {
    let settings = {
        let state = app.state::<AppState>();
        state.db.load_settings()?
    };
    let config = ai::AiConfig::from_settings_for(&settings, "remark")?;
    let privacy_mode = match settings.ai_privacy_mode.trim() {
        "redacted" => "redacted",
        "name" => "name",
        _ => "full",
    };
    ai::generate_remark(&config, &context, privacy_mode, None).await
}

#[tauri::command]
pub async fn ai_list_models(config: ai::AiConfigInput) -> Result<Vec<String>, String> {
    let resolved = ai::AiConfig::from_connection_input(config)?;
    ai::list_models(&resolved).await
}

#[tauri::command]
pub async fn ai_suggest_category(
    app: AppHandle,
    context: ai::AiItemContext,
) -> Result<ai::AiCategorySuggestion, String> {
    let (settings, categories, groups) = {
        let state = app.state::<AppState>();
        (
            state.db.load_settings()?,
            state.db.list_categories()?,
            state.db.list_item_groups()?,
        )
    };
    let mut context = context;
    ai_enrich_context_from_db(&mut context, &categories, &groups);
    let prompts = ai_category_prompts(&categories, &groups);
    let forbidden = ai_forbidden_names(&categories);
    if settings.ai_rule_first {
        if let Some(suggestion) = ai::rule_suggest(&context, &prompts) {
            return Ok(suggestion);
        }
    }
    let config = ai::AiConfig::from_settings_for(&settings, "classify")?;
    let privacy_mode = match settings.ai_privacy_mode.trim() {
        "redacted" => "redacted",
        "name" => "name",
        _ => "full",
    };
    ai::suggest_category(
        &config,
        &context,
        &prompts,
        &forbidden,
        &[],
        privacy_mode,
        None,
    )
    .await
}

#[tauri::command]
pub async fn ai_classify_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    options: Option<AiClassifyOptions>,
) -> Result<AiClassifyPlan, String> {
    ai_run_plan(app, state.inner(), options.unwrap_or_default()).await
}

#[tauri::command]
pub async fn ai_classify_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
    decisions: Vec<AiDecision>,
) -> Result<AiApplyResult, String> {
    ai_run_apply(app, state.inner(), run_id, decisions).await
}

#[tauri::command]
pub async fn ai_classify_undo(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: String,
) -> Result<AiApplyResult, String> {
    if state
        .ai_running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return Err("已有 AI 任务在运行，请先等待或取消".to_string());
    }
    let result = state.db.undo_ai_run(&run_id);
    state
        .ai_running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let result = result?;
    let _ = app.emit("library-changed", ());
    Ok(result)
}

#[tauri::command]
pub fn ai_latest_applied_run(state: State<'_, AppState>) -> Result<Option<String>, String> {
    state.db.latest_applied_ai_run()
}

#[tauri::command]
pub async fn ai_classify_cancel(state: State<'_, AppState>) -> Result<bool, String> {
    state
        .ai_cancelled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    state.ai_cancel.notify_waiters();
    Ok(true)
}

#[tauri::command]
pub async fn copy_item_to_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    category_id: i64,
) -> Result<i64, String> {
    let new_id = state.db.copy_item_to_category(id, category_id)?;
    let _ = app.emit("library-changed", ());
    Ok(new_id)
}

/// 兼容旧前端：内部走「计划 → 应用」，但只自动应用非复核项。
#[tauri::command]
pub async fn ai_classify_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AiClassifySummary, String> {
    let settings = state.db.load_settings()?;
    let plan = ai_run_plan(app.clone(), state.inner(), AiClassifyOptions::default()).await?;
    if plan.items.is_empty() {
        return Err(plan
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "没有需要分类的工具".to_string()));
    }
    let decisions = plan
        .items
        .iter()
        .filter(|item| {
            item.category_id != -1
                && item.status != "existing"
                && item.status != "skipped_unknown"
                && (item.status == "suggested"
                    || (item.status == "review" && !settings.ai_review_before_apply))
        })
        .map(|item| AiDecision {
            item_id: item.item_id,
            category_id: item.category_id,
            category_name: item.category_name.clone(),
            remark: item.remark.clone(),
            accept: Some(true),
        })
        .collect::<Vec<_>>();
    if decisions.is_empty() {
        return Err(if plan.stats.review > 0 {
            "所有结果都需要人工复核，请打开 AI 分类计划确认".to_string()
        } else {
            "没有可应用的分类结果".to_string()
        });
    }
    let result = ai_run_apply(app, state.inner(), plan.run_id.clone(), decisions.clone()).await?;
    let mut errors = plan.errors;
    errors.extend(result.errors);
    errors.truncate(5);
    Ok(AiClassifySummary {
        total: plan.total,
        classified: decisions.len(),
        added: result.applied,
        remarked: result.remarked,
        created: result.created_categories.len(),
        failed: result.failed + result.skipped_unknown,
        errors,
    })
}

// ---------- AI 一键备注 ----------

struct AiRemarkCandidate {
    representative_id: i64,
    name: String,
    context: ai::AiItemContext,
}

/// 批量生成备注：按「项目类型 + 目标」归并，同一程序的所有分类副本共用一条备注。
/// 增量只补空备注；全量会重新生成并覆盖已有备注。内置「已安装程序」记录不能单独编辑，
/// 但共享备注允许写入：有普通分类副本时优先用副本作写入源，只有内置记录时直接写它。
async fn ai_build_remark_run(
    app: &AppHandle,
    state: &AppState,
    options: AiRemarkOptions,
) -> Result<AiRemarkSummary, String> {
    let db = state.db.clone();
    let settings = db.load_settings()?;
    let categories = db.list_categories()?;
    let category_types = categories
        .iter()
        .map(|category| (category.id, category.category_type))
        .collect::<HashMap<_, _>>();

    let filter = ItemFilter {
        category_id: options.category_id,
        include_descendants: Some(options.include_descendants.unwrap_or(true)),
        favorites_only: Some(options.favorites_only.unwrap_or(false)),
        recent_only: Some(options.recent_only.unwrap_or(false)),
        query: None,
        // 让分类自己的排序生效：聚合分类会按当前排序取前 N 项，和界面看到的一致。
        sort: None,
        kind: None,
    };
    let items = db.list_items(filter)?;
    if items.is_empty() {
        return Err("当前范围内没有可生成备注的工具".to_string());
    }

    // 备注是跨分类共享的：增量模式判断「有没有备注」时必须看全库，
    // 否则分类视图只加载本分类记录时，会把已在别的分类写过备注的程序当成空的覆盖掉。
    let shared_remarks = db
        .list_all_items()?
        .into_iter()
        .filter(|item| !item.remark.trim().is_empty())
        .map(|item| {
            (
                crate::db::item_target_key(item.item_type, &item.target),
                item.remark.trim().to_string(),
            )
        })
        .collect::<HashMap<_, _>>();

    let mode = match options.mode.as_deref().map(str::trim) {
        Some("full") => "full",
        _ => "incremental",
    };

    let mut groups = HashMap::<String, Vec<Item>>::new();
    for item in items {
        groups
            .entry(crate::db::item_target_key(item.item_type, &item.target))
            .or_default()
            .push(item);
    }

    let mut candidates = Vec::<AiRemarkCandidate>::new();
    let mut skipped = 0usize;
    for (target_key, group) in groups {
        if mode != "full" && shared_remarks.contains_key(&target_key) {
            skipped += 1;
            continue;
        }
        let editable = group
            .iter()
            .filter(|item| {
                category_types
                    .get(&item.category_id)
                    .copied()
                    .unwrap_or(CATEGORY_NORMAL)
                    != CATEGORY_INSTALLED
            })
            .collect::<Vec<_>>();
        // 内置「已安装程序」记录不能单独编辑，但共享备注是允许写的；有普通分类副本时
        // 优先用副本作为写入源，只有内置记录时直接写它（会同步到同一程序的所有副本）。
        let representative = match editable
            .iter()
            .copied()
            .max_by_key(|item| ai_category_rank(item, &categories))
        {
            Some(item) => item.clone(),
            None => group
                .iter()
                .max_by_key(|item| ai_category_rank(item, &categories))
                .expect("group should not be empty")
                .clone(),
        };
        let mut context = ai_group_context(&group, &categories);
        context.needs_remark = true;
        candidates.push(AiRemarkCandidate {
            representative_id: representative.id,
            name: representative.name.clone(),
            context,
        });
    }

    candidates.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
    });

    let total = candidates.len();
    if total == 0 {
        return Ok(AiRemarkSummary {
            total: 0,
            generated: 0,
            updated: 0,
            skipped,
            failed: 0,
            calls: 0,
            cancelled: false,
            errors: vec![if mode == "full" {
                "当前范围内没有可生成备注的工具".to_string()
            } else {
                "当前范围内的项目都已有备注；选择全量可以重新生成".to_string()
            }],
        });
    }

    let config = ai::AiConfig::from_settings_for(&settings, "remark")?;
    let privacy_mode = match settings.ai_privacy_mode.trim() {
        "redacted" => "redacted",
        "name" => "name",
        _ => "full",
    };
    let _ = app.emit(
        "ai-remark-progress",
        json!({
            "phase": "run",
            "done": 0,
            "total": total,
            "generated": 0,
            "failed": 0,
            "calls": 0,
            "skipped": skipped,
        }),
    );

    let cancel_flag = state.ai_cancelled.clone();
    let cancel_signal = state.ai_cancel.clone();
    let mut pending = (0..total)
        .collect::<Vec<_>>()
        .chunks(AI_REMARK_BATCH_SIZE)
        .map(|chunk| chunk.to_vec())
        .collect::<Vec<_>>();
    pending.reverse();
    let mut active = Vec::new();
    let mut resolved = HashMap::<i64, String>::new();
    let mut failures = HashMap::<usize, String>::new();
    let mut retried = HashMap::<usize, usize>::new();
    let mut calls = 0usize;
    let mut errors = Vec::<String>::new();

    while !pending.is_empty() || !active.is_empty() {
        if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        while active.len() < AI_CLASSIFY_CONCURRENCY && !pending.is_empty() {
            if cancel_flag.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let batch = pending.pop().expect("pending should not be empty");
            let payload = batch
                .iter()
                .map(|index| {
                    (
                        candidates[*index].representative_id,
                        candidates[*index].context.clone(),
                    )
                })
                .collect::<Vec<_>>();
            let config_task = config.clone();
            let cancel_task = cancel_signal.clone();
            calls += 1;
            let call_no = calls;
            active.push((
                batch,
                call_no,
                tauri::async_runtime::spawn(async move {
                    ai::remark_chunk(
                        &config_task,
                        &payload,
                        privacy_mode,
                        Some(cancel_task.as_ref()),
                    )
                    .await
                }),
            ));
        }
        if active.is_empty() {
            break;
        }

        let (batch, call_no, handle) = active.remove(0);
        let outcome = match handle.await {
            Ok(result) => result,
            Err(error) => Err(format!("AI 请求任务异常：{error}")),
        };
        match outcome {
            Ok(parsed) => {
                for suggestion in parsed.remarks {
                    if batch
                        .iter()
                        .any(|index| candidates[*index].representative_id == suggestion.id)
                        && !resolved.contains_key(&suggestion.id)
                    {
                        resolved.insert(suggestion.id, suggestion.remark);
                    }
                }
                for error in parsed.errors {
                    let target = error
                        .strip_prefix("id=")
                        .and_then(|rest| rest.split(['：', ':']).next())
                        .and_then(|value| value.trim().parse::<i64>().ok())
                        .and_then(|id| {
                            batch
                                .iter()
                                .find(|index| candidates[**index].representative_id == id)
                                .copied()
                        });
                    let Some(index) = target else {
                        if errors.len() < 12 {
                            errors.push(format!("第 {call_no} 批：{error}"));
                        }
                        continue;
                    };
                    if resolved.contains_key(&candidates[index].representative_id) {
                        continue;
                    }
                    let message = error
                        .split_once('：')
                        .map(|(_, rest)| rest.to_string())
                        .unwrap_or_else(|| error.clone());
                    let attempts = retried.entry(index).or_insert(0);
                    *attempts += 1;
                    if *attempts <= AI_CLASSIFY_ITEM_RETRY {
                        pending.push(vec![index]);
                    } else {
                        failures.insert(index, message);
                    }
                }
                let missing = batch
                    .iter()
                    .copied()
                    .filter(|index| {
                        !resolved.contains_key(&candidates[*index].representative_id)
                            && !failures.contains_key(index)
                    })
                    .collect::<Vec<_>>();
                for index in missing {
                    let attempts = retried.entry(index).or_insert(0);
                    *attempts += 1;
                    if *attempts <= AI_CLASSIFY_ITEM_RETRY {
                        pending.push(vec![index]);
                    } else {
                        failures.insert(index, "模型未返回该工具的备注".to_string());
                    }
                }
            }
            Err(error) => {
                if error == "已取消" {
                    break;
                }
                if batch.len() > 1 && ai::is_retryable_classification_error(&error) {
                    let half = batch.len() / 2;
                    pending.push(batch[..half].to_vec());
                    pending.push(batch[half..].to_vec());
                } else {
                    for index in batch {
                        failures.insert(index, error.clone());
                    }
                    if errors.len() < 12 {
                        errors.push(format!("第 {call_no} 批：{error}"));
                    }
                }
            }
        }
        let done = resolved.len() + failures.len();
        let _ = app.emit(
            "ai-remark-progress",
            json!({
                "phase": "run",
                "done": done,
                "total": total,
                "generated": resolved.len(),
                "failed": failures.len(),
                "calls": calls,
                "skipped": skipped,
            }),
        );
    }

    let cancelled = cancel_flag.load(std::sync::atomic::Ordering::SeqCst)
        && resolved.len() + failures.len() < total;
    if cancelled {
        errors.push("已取消：已经生成的备注仍会写入".to_string());
    }
    for (index, message) in failures.iter() {
        if errors.len() >= 12 {
            break;
        }
        let name = candidates[*index]
            .name
            .chars()
            .take(20)
            .collect::<String>();
        errors.push(format!("「{name}」：{message}"));
    }

    let updates = resolved
        .iter()
        .map(|(id, remark)| (*id, remark.clone()))
        .collect::<Vec<_>>();
    let updated = db.set_item_remarks(&updates)?;
    let _ = app.emit("library-changed", ());
    let _ = app.emit(
        "ai-remark-progress",
        json!({
            "phase": "run",
            "done": total,
            "total": total,
            "generated": resolved.len(),
            "failed": failures.len(),
            "calls": calls,
            "skipped": skipped,
        }),
    );

    Ok(AiRemarkSummary {
        total,
        generated: resolved.len(),
        updated,
        skipped,
        failed: failures.len(),
        calls,
        cancelled,
        errors,
    })
}

#[tauri::command]
pub async fn ai_remark_run(
    app: AppHandle,
    state: State<'_, AppState>,
    options: Option<AiRemarkOptions>,
) -> Result<AiRemarkSummary, String> {
    if state
        .ai_running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return Err("已有 AI 任务在运行，请先等待或取消".to_string());
    }
    state
        .ai_cancelled
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let result = ai_build_remark_run(&app, state.inner(), options.unwrap_or_default()).await;
    state
        .ai_running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    result
}
