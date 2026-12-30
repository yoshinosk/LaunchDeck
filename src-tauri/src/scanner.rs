use crate::registry_apps::{self, RegistryApps};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::{DirEntry, WalkDir};

const MAX_DEPTH: usize = 12;
const EXEC_EXTS: &[&str] = &["exe", "lnk", "bat", "cmd", "com", "ps1"];

#[derive(Debug, Clone)]
pub struct ScannedTool {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: i64,
    pub modified_at: i64,
    pub keywords: String,
    pub company: String,
    pub product_name: String,
    pub file_version: String,
    /// 从开始菜单快捷方式解析出的启动参数；没有匹配快捷方式时为空。
    /// 腾讯系启动器（如 Marvis）缺少这些参数会直接静默退出。
    pub args: String,
    /// 快捷方式里的“起始位置”，为空表示交给系统默认。
    pub start_location: String,
    /// 条目的启动类型：0 = 文件/快捷方式；4 = Appx（path 存 AUMID）。
    pub item_type: i64,
}

#[derive(Debug, Clone)]
pub struct ScanReport {
    pub tools: Vec<ScannedTool>,
    /// 是否完整遍历了扫描根目录。权限错误、读取失败等情况下为 false，
    /// 此时调用方不应清理数据库中本次未见到的旧项目。
    pub complete: bool,
}

#[derive(Debug, Clone)]
pub struct StartMenuGroup {
    pub name: String,
    pub entries: Vec<ScannedTool>,
}

fn shortcut_path_key(path: &str) -> String {
    // 快捷方式可能存的是 8.3 短路径，注册表给的是长路径；
    // 先做一次规范化，保证两者能对上。
    let normalized = std::fs::canonicalize(path)
        .ok()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    normalized
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

#[derive(Debug, Clone, Default)]
struct ShortcutLaunch {
    stem: String,
    args: String,
    start_location: String,
    depth: usize,
}

fn shortcut_is_noise(stem: &str) -> bool {
    const NOISE: &[&str] = &[
        "uninstall",
        "unins",
        "卸载",
        "remove",
        "repair",
        "修复",
        "update",
        "updater",
        "更新",
    ];
    let key = compact(stem);
    NOISE.iter().any(|word| key.contains(&compact(word)))
}

/// 名称相似度：快捷方式名与注册表显示名互相包含时视为同一程序的入口。
fn shortcut_name_matches(app_name: &str, stem: &str) -> bool {
    let app = compact(app_name);
    let stem = compact(stem);
    !app.is_empty()
        && !stem.is_empty()
        && (app == stem || app.contains(&stem) || stem.contains(&app))
}

/// 扫描开始菜单，建立“主进程 exe → 快捷方式参数”的索引。
///
/// 同一目标可能有多个快捷方式，全部保留，启动时再按名称挑最合适的那个；
/// 参数里常见的是腾讯系启动器的 `--from` / `--launch-proc-name` 之类的开关，
/// 丢掉它们会让启动器直接退出，看起来像“点了没反应”。
fn shortcut_launch_index() -> HashMap<String, Vec<ShortcutLaunch>> {
    let mut index: HashMap<String, Vec<ShortcutLaunch>> = HashMap::new();

    for (_scope, root) in start_menu_roots() {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .max_depth(6)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let is_lnk = path
                .extension()
                .and_then(|value| value.to_str())
                .map(|value| value.eq_ignore_ascii_case("lnk"))
                .unwrap_or(false);
            if !is_lnk {
                continue;
            }
            let stem = path
                .file_stem()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            if shortcut_is_noise(&stem) {
                continue;
            }
            let Some(shortcut) = crate::platform::read_shortcut(&path.display().to_string()) else {
                continue;
            };
            let key = shortcut_path_key(&shortcut.target);
            if key.is_empty() {
                continue;
            }

            let mut start_location = shortcut.working_dir.trim().to_string();
            if !start_location.is_empty() && !Path::new(&start_location).is_dir() {
                start_location.clear();
            }
            let depth = path
                .strip_prefix(&root)
                .map(|value| value.components().count())
                .unwrap_or(0);
            index.entry(key).or_default().push(ShortcutLaunch {
                stem,
                args: shortcut.args.trim().to_string(),
                start_location,
                depth,
            });
        }
    }

    index
}

/// 内置“已安装程序”区域：输出注册表能定位到的主进程。
/// Appx 由 `scan_installed_bundle` 追加，两者共用同一个内置分类。
pub fn scan_installed_apps() -> Vec<ScannedTool> {
    // 每次重扫都现读注册表，避免进程级缓存导致新安装程序不出现。
    let registry = RegistryApps::load_fresh();
    let shortcuts = shortcut_launch_index();
    let mut tools: Vec<ScannedTool> = registry
        .installed_apps()
        .iter()
        .filter(|app| crate::platform::exe_has_icon(&app.path.to_string_lossy()))
        .map(|app| {
            let meta = std::fs::metadata(&app.path).ok();
            let modified_at = meta
                .as_ref()
                .and_then(|meta| meta.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(0);
            let path = app.path.to_string_lossy().to_string();
            let shortcut = shortcuts.get(&shortcut_path_key(&path)).and_then(|candidates| {
                candidates
                    .iter()
                    .filter(|candidate| shortcut_name_matches(&app.name, &candidate.stem))
                    .min_by_key(|candidate| (candidate.args.is_empty(), candidate.depth))
                    .cloned()
            });
            let description = crate::platform::describe_tool(&path, &app.name, "exe");
            ScannedTool {
                path,
                name: if app.name.trim().is_empty() {
                    description.name
                } else {
                    app.name.clone()
                },
                ext: "exe".to_string(),
                item_type: crate::models::ITEM_FILE,
                size: meta.map(|meta| meta.len() as i64).unwrap_or(0),
                modified_at,
                keywords: description.keywords,
                company: description.company,
                product_name: description.product_name,
                file_version: description.file_version,
                args: shortcut
                    .as_ref()
                    .map(|value| value.args.clone())
                    .unwrap_or_default(),
                start_location: shortcut
                    .as_ref()
                    .map(|value| value.start_location.clone())
                    .unwrap_or_default(),
            }
        })
        .collect();

    tools.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    tools
}

/// 枚举开始菜单注册的 Appx 应用。
///
/// 计算器、记事本、画图这类应用没有可扫描的 exe / lnk：真实 exe 在
/// WindowsApps 下且带包版本路径，开始菜单也不生成快捷方式。Windows 搜索
/// 能搜到它们，是因为直接读 AppsFolder；这里用 Get-StartApps 对齐同一批应用。
pub fn scan_start_apps() -> ScanReport {
    let apps = match crate::platform::list_start_apps() {
        Ok(apps) if !apps.is_empty() => apps,
        // 枚举失败或结果为空时标记不完整，调用方会保留上一次的记录，
        // 避免 PowerShell 偶发失败把整类应用清空。
        _ => {
            return ScanReport {
                tools: Vec::new(),
                complete: false,
            }
        }
    };

    let mut tools: Vec<ScannedTool> = apps
        .into_iter()
        // Win32 的 AppsFolder 项 target 是 exe 路径或 KNOWNFOLDER 路径，
        // 前者已被文件夹/注册表扫描覆盖，这里只收 Appx，避免重复。
        .filter(|app| app.kind == "appx")
        .map(|app| {
            let keywords = crate::pinyin::append_keywords("", &app.name);
            ScannedTool {
                path: app.app_id,
                name: app.name,
                ext: "appx".to_string(),
                item_type: crate::models::ITEM_APPX,
                size: 0,
                modified_at: 0,
                keywords,
                company: String::new(),
                product_name: String::new(),
                file_version: String::new(),
                args: String::new(),
                start_location: String::new(),
            }
        })
        .collect();

    tools.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    ScanReport {
        tools,
        complete: true,
    }
}

/// 已安装程序 = 注册表里的主进程 + 开始菜单 Appx。
/// 任一枚举失败都标记不完整，让 apply_scan 保留旧记录。
pub fn scan_installed_bundle() -> ScanReport {
    let mut tools = scan_installed_apps();
    let appx = scan_start_apps();
    let complete = appx.complete;
    tools.extend(appx.tools);
    tools.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    ScanReport { tools, complete }
}

#[derive(Debug, Clone)]
struct Candidate {
    tool: ScannedTool,
    rel: Vec<String>,
    trusted: bool,
    helper: bool,
}

fn should_skip_dir(entry: &DirEntry) -> bool {
    let name = entry.file_name().to_string_lossy().to_lowercase();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "$recycle.bin"
                | "system volume information"
                | "node_modules"
                | "windows"
                | "winsxs"
                | "recovery"
                | "$windows.~bt"
                | "$windows.~ws"
                | "jbr"
                | "jre"
                | "runtime"
                | "mingw32"
                | "mingw64"
                | "usr"
                | "lib"
                | "lib64"
                | "share"
                | "include"
                | "plugins"
                | "extensions"
                | "locales"
                | "resources"
                | "crashpad"
                | "crashreports"
                | "swiftshader"
                | "uninstall"
                | "uninstaller"
                | "installer"
                | "setup"
                | "update"
                | "updater"
                | "docs"
                | "help"
                | "cache"
                | "temp"
        )
}

fn is_uninstaller(stem: &str, ext: &str) -> bool {
    ext == "exe" && stem.to_lowercase().starts_with("unins")
}

fn modified_secs(entry: &DirEntry) -> i64 {
    entry
        .metadata()
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn scanned_entry(path: &Path, ext: &str, modified_at: i64, size: i64) -> ScannedTool {
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "未命名".to_string());
    ScannedTool {
        path: path.display().to_string(),
        name: stem,
        ext: ext.to_string(),
        item_type: crate::models::ITEM_FILE,
        size,
        modified_at,
        keywords: String::new(),
        company: String::new(),
        product_name: String::new(),
        file_version: String::new(),
        args: String::new(),
        start_location: String::new(),
    }
}

/// 只对最终会被收录的入口读取 PE 版本资源，避免扫描时给被过滤的辅助程序做无谓 IO。
fn enrich_tool(tool: &mut ScannedTool) {
    let description = crate::platform::describe_tool(&tool.path, &tool.name, &tool.ext);
    tool.name = description.name;
    tool.keywords = description.keywords;
    tool.company = description.company;
    tool.product_name = description.product_name;
    tool.file_version = description.file_version;
}

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn is_direct(candidate: &Candidate, group_key: &str) -> bool {
    let expected = if group_key.is_empty() { 1 } else { 2 };
    candidate.rel.len() == expected
}

fn nested_score(candidate: &Candidate, group_key: &str) -> i32 {
    let stem_key = compact(
        Path::new(&candidate.tool.path)
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default()
            .as_str(),
    );
    let parent_key = candidate
        .rel
        .iter()
        .rev()
        .nth(1)
        .map(|value| compact(value))
        .unwrap_or_default();
    let mut score = 40;

    if stem_key == group_key {
        score += 55;
    } else if group_key.starts_with(&stem_key) || stem_key.starts_with(group_key) {
        if !stem_key.is_empty() && !group_key.is_empty() {
            score += 25;
        }
    }
    if !parent_key.is_empty() && stem_key == parent_key {
        score += 45;
    }
    if candidate.rel.len() <= 3 {
        score += 12;
    } else if candidate.rel.len() >= 5 {
        score -= 15;
    }
    if candidate.tool.size > 4 * 1024 * 1024 {
        score += 6;
    }
    score
}

fn push_candidate(output: &mut Vec<ScannedTool>, seen: &mut HashSet<String>, candidate: &Candidate) {
    if seen.insert(candidate.tool.path.to_lowercase()) {
        let mut tool = candidate.tool.clone();
        enrich_tool(&mut tool);
        output.push(tool);
    }
}

fn select_group(group: Vec<Candidate>, group_key: &str, output: &mut Vec<ScannedTool>, seen: &mut HashSet<String>) {
    let trusted: Vec<&Candidate> = group.iter().filter(|item| item.trusted).collect();
    if !trusted.is_empty() {
        // 注册表已经明确给出了主进程：这个应用目录只保留这些主进程。
        // 不再保留 unins/setup/fcp/ffmpeg 之类的同目录辅助程序。
        for candidate in &trusted {
            push_candidate(output, seen, candidate);
        }
        for candidate in &group {
            if candidate.tool.ext == "lnk" {
                push_candidate(output, seen, candidate);
            }
        }
        return;
    }

    let direct: Vec<&Candidate> = group
        .iter()
        .filter(|item| {
            item.tool.ext == "exe"
                && !item.helper
                && is_direct(item, group_key)
        })
        .collect();
    if !direct.is_empty() {
        // 便携软件、工具套件通常主程序就在应用目录根层。
        // 这里保留所有根层主入口，但剔除安装器、卸载器、辅助进程。
        let mut sorted = direct;
        sorted.sort_by(|a, b| a.tool.name.to_lowercase().cmp(&b.tool.name.to_lowercase()));
        for candidate in sorted.into_iter().take(30) {
            push_candidate(output, seen, candidate);
        }
    } else {
        // 没有根层主程序时，才从版本目录 / bin 目录里选最像主程序的入口，
        // 避免把 Netease 的版本副本、Sogou 的一堆组件全部收进来。
        let mut nested: Vec<&Candidate> = group
            .iter()
            .filter(|item| item.tool.ext == "exe" && !item.helper && !is_direct(item, group_key))
            .collect();
        nested.sort_by(|a, b| {
            nested_score(b, group_key)
                .cmp(&nested_score(a, group_key))
                .then_with(|| a.rel.len().cmp(&b.rel.len()))
                .then_with(|| a.tool.name.to_lowercase().cmp(&b.tool.name.to_lowercase()))
        });
        let best = nested.first().map(|item| nested_score(item, group_key)).unwrap_or(0);
        let mut picked: Vec<&Candidate> = Vec::new();
        let mut picked_stems = HashSet::new();
        for candidate in nested {
            let score = nested_score(candidate, group_key);
            if picked.len() >= 3 || score < best - 20 {
                break;
            }
            let stem = compact(
                Path::new(&candidate.tool.path)
                    .file_stem()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_default()
                    .as_str(),
            );
            if picked_stems.insert(stem) {
                picked.push(candidate);
            }
        }
        for candidate in picked {
            push_candidate(output, seen, candidate);
        }
    }

    // 快捷方式保留；脚本只保留应用目录根层的入口，避免版本目录里的
    // 安装、修复、终端辅助脚本混进启动列表。
    for candidate in &group {
        if candidate.tool.ext != "exe"
            && !candidate.helper
            && (candidate.tool.ext == "lnk" || is_direct(candidate, group_key))
        {
            push_candidate(output, seen, candidate);
        }
    }
}

/// 递归扫描一个文件夹，只收集可以直接双击运行的文件。
/// 对已安装程序，优先使用注册表里的主进程路径；对便携软件，按应用目录
/// 选择主入口，并剔除卸载器、安装器、更新器、崩溃处理器等辅助程序。
/// 根目录不可访问时返回错误；遍历过程中出现权限错误时返回 complete=false，
/// 调用方应保留旧记录，避免外接盘掉线时清空整个扫描源。
pub fn scan<F>(root: &Path, mut on_progress: F) -> Result<ScanReport, String>
where
    F: FnMut(usize),
{
    if !root.is_dir() {
        return Err(format!(
            "扫描文件夹不存在或无法访问：{}",
            root.display()
        ));
    }

    let registry: &RegistryApps = RegistryApps::snapshot();
    let mut groups: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
    let mut complete = true;

    let walker = WalkDir::new(root)
        .max_depth(MAX_DEPTH)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.file_type().is_dir() {
                !should_skip_dir(entry)
            } else {
                true
            }
        });

    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path();
        let ext = match path.extension().and_then(|value| value.to_str()) {
            Some(value) => value.to_lowercase(),
            None => continue,
        };
        if !EXEC_EXTS.contains(&ext.as_str()) {
            continue;
        }

        let stem = path
            .file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名".to_string());
        if is_uninstaller(&stem, &ext) {
            continue;
        }
        // 命令行工具通常没有图标资源，归为不可直接双击启动的辅助程序，不收录。
        if ext == "exe" && !crate::platform::exe_has_icon(&path.display().to_string()) {
            continue;
        }

        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .components()
            .map(|component| component.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>();
        if rel.is_empty() {
            continue;
        }

        let key = rel.first().map(|value| value.to_lowercase()).unwrap_or_default();
        let size = entry
            .metadata()
            .map(|meta| meta.len() as i64)
            .unwrap_or(0);
        let helper = registry_apps::is_helper_name(path);
        let trusted = ext == "exe" && registry.contains(path);

        groups.entry(key).or_default().push(Candidate {
            tool: scanned_entry(path, &ext, modified_secs(&entry), size),
            rel,
            trusted,
            helper,
        });
    }

    let mut result = Vec::new();
    let mut seen = HashSet::new();
    for (key, group) in groups {
        select_group(group, &key, &mut result, &mut seen);
    }

    result.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
    on_progress(result.len());
    Ok(ScanReport {
        tools: result,
        complete,
    })
}

fn start_menu_roots() -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    if let Ok(program_data) = std::env::var("ProgramData") {
        roots.push((
            "公共".to_string(),
            PathBuf::from(program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        ));
    }
    if let Ok(app_data) = std::env::var("APPDATA") {
        roots.push((
            "当前用户".to_string(),
            PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        ));
    }
    roots
}

/// 扫描开始菜单里的 .lnk。按快捷方式所在的一级文件夹分组，方便导入成分类。
pub fn scan_start_menu() -> Vec<StartMenuGroup> {
    let mut groups: std::collections::BTreeMap<String, Vec<ScannedTool>> =
        std::collections::BTreeMap::new();
    let mut seen = HashSet::new();

    for (scope, root) in start_menu_roots() {
        if !root.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&root)
            .max_depth(8)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext != "lnk" {
                continue;
            }
            let display_path = path.display().to_string();
            if !seen.insert(display_path.to_lowercase()) {
                continue;
            }
            let relative = path.strip_prefix(&root).unwrap_or(path);
            let mut components = relative.components();
            let first = components
                .next()
                .map(|value| value.as_os_str().to_string_lossy().to_string())
                .unwrap_or_default();
            let group_name = if components.next().is_some() {
                format!("{scope} · {first}")
            } else {
                format!("{scope} · 其他")
            };
            let size = entry.metadata().map(|meta| meta.len() as i64).unwrap_or(0);
            let mut tool = scanned_entry(path, "lnk", modified_secs(&entry), size);
            enrich_tool(&mut tool);
            groups
                .entry(group_name)
                .or_default()
                .push(tool);
        }
    }

    groups
        .into_iter()
        .map(|(name, mut entries)| {
            entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            StartMenuGroup { name, entries }
        })
        .collect()
}
