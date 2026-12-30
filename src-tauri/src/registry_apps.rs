//! 从 Windows 注册表读取“已安装程序的主进程”路径。
//!
//! 这里只做两件事：
//! 1. App Paths 的默认值（通常就是可直接启动的主 exe）；
//! 2. Uninstall 项的 DisplayIcon（很多安装器会把主 exe 写在这里）。
//!
//! DisplayIcon 有时是 .ico，有时带 `,0` 图标索引，有时带引号；统一清洗后
//! 只接受真实存在的 .exe。对于只有 InstallLocation、没有主 exe 的安装项，
//! 在安装目录根层做一次保守推断，避免把整个目录里的辅助程序都收进来。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

static REGISTRY_APPS: OnceLock<RegistryApps> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct InstalledApp {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct RegistryApps {
    executables: HashSet<String>,
    /// 不含卸载器/辅助进程的主进程，用于判断安装目录是否已有可信入口。
    trusted_main: HashSet<String>,
    installed: Vec<InstalledApp>,
}

impl RegistryApps {
    pub fn snapshot() -> &'static Self {
        REGISTRY_APPS.get_or_init(Self::load)
    }

    /// 重新读取注册表。内置“已安装程序”重扫时使用，能发现刚安装/刚卸载的程序。
    pub fn load_fresh() -> Self {
        Self::load()
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.executables.contains(&path_key(path))
    }

    /// 注册表里能定位到主进程的已安装程序。按显示名排序，路径已去重。
    pub fn installed_apps(&self) -> &[InstalledApp] {
        &self.installed
    }

    fn load() -> Self {
        let mut apps = Self::default();
        let mut installed: HashMap<String, InstalledApp> = HashMap::new();
        let mut install_dirs: Vec<(PathBuf, String)> = Vec::new();

        for (hive, subkey) in [
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
            ),
            (
                HKEY_CURRENT_USER,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths",
            ),
        ] {
            let root = RegKey::predef(hive);
            let Ok(key) = root.open_subkey_with_flags(subkey, KEY_READ) else {
                continue;
            };
            for name in key.enum_keys().filter_map(Result::ok) {
                let Ok(entry) = key.open_subkey_with_flags(&name, KEY_READ) else {
                    continue;
                };
                let Ok(value) = entry.get_value::<String, _>("") else {
                    continue;
                };
                if let Some(exe) = extract_existing_exe(&value) {
                    // App Paths 是“可信主进程”白名单，但里面有大量系统别名（msedge、wab 等）。
                    // 内置已安装程序区域只使用 Uninstall 项，避免把别名和系统组件塞进去。
                    apps.executables.insert(path_key(&exe));
                    if !is_helper_name(&exe) {
                        apps.trusted_main.insert(path_key(&exe));
                    }
                }
            }
        }

        for (hive, subkey) in [
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
            (
                HKEY_CURRENT_USER,
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            ),
        ] {
            let root = RegKey::predef(hive);
            let Ok(key) = root.open_subkey_with_flags(subkey, KEY_READ) else {
                continue;
            };
            for name in key.enum_keys().filter_map(Result::ok) {
                let Ok(entry) = key.open_subkey_with_flags(&name, KEY_READ) else {
                    continue;
                };
                let display_name = entry
                    .get_value::<String, _>("DisplayName")
                    .unwrap_or_default();
                if display_name.trim().is_empty() {
                    continue;
                }

                if let Ok(display_icon) = entry.get_value::<String, _>("DisplayIcon") {
                    if let Some(exe) = extract_existing_exe(&display_icon) {
                        let is_main = !is_helper_name(&exe) && !is_noise_installed(&exe, &display_name);
                        if is_main {
                            apps.executables.insert(path_key(&exe));
                            apps.trusted_main.insert(path_key(&exe));
                            remember_installed(&mut installed, &exe, &display_name);
                        }
                    }
                }

                let install_dir = entry
                    .get_value::<String, _>("InstallLocation")
                    .ok()
                    .and_then(|value| existing_dir(&value))
                    .or_else(|| {
                        entry
                            .get_value::<String, _>("UninstallString")
                            .ok()
                            .and_then(|value| extract_existing_exe(&value))
                            .and_then(|exe| exe.parent().map(Path::to_path_buf))
                            .filter(|dir| dir.is_dir())
                    });
                if let Some(dir) = install_dir {
                    install_dirs.push((dir, display_name));
                }
            }
        }

        // 只有安装目录没有主 exe 时，才在根层做保守推断。
        for (dir, display_name) in install_dirs {
            if apps.trusted_main.iter().any(|path| {
                Path::new(path)
                    .parent()
                    .map(|parent| is_under(parent, &dir))
                    .unwrap_or(false)
            }) {
                continue;
            }
            let inferred = infer_root_executables(&dir, &display_name);
            for (index, path) in inferred.into_iter().enumerate() {
                apps.executables.insert(path_key(&path));
                apps.trusted_main.insert(path_key(&path));
                if is_noise_installed(&path, &display_name) {
                    continue;
                }
                let name = if index == 0 {
                    display_name.clone()
                } else {
                    path.file_stem()
                        .map(|value| value.to_string_lossy().to_string())
                        .unwrap_or_else(|| display_name.clone())
                };
                remember_installed(&mut installed, &path, &name);
            }
        }

        let mut installed: Vec<InstalledApp> = installed.into_values().collect();
        installed.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.path.cmp(&b.path))
        });
        apps.installed = installed;
        apps
    }
}

fn is_noise_installed(path: &Path, display_name: &str) -> bool {
    let path_lower = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let name_lower = display_name.to_lowercase();
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let stem_key = compact(&stem);

    // 系统目录、Appx 目录、安装缓存里的 exe 不是开始菜单意义上的“已安装程序”。
    if path_lower.contains("\\windows\\system32")
        || path_lower.contains("\\windows\\syswow64")
        || path_lower.contains("\\windowsapps\\")
        || path_lower.contains("\\windows\\systemapps\\")
        || path_lower.contains("\\package cache\\")
        || path_lower.contains("\\common files\\")
        || path_lower.contains("\\windows mail\\")
        || path_lower.contains("\\internet explorer\\")
        || path_lower.contains("\\winget\\packages\\")
        || path_lower.contains("\\uninstaller")
        || path_lower.contains("\\uninstall\\")
    {
        return true;
    }
    if name_lower.contains("installer")
        || name_lower.contains("uninstall")
        || name_lower.contains("runtime")
        || name_lower.contains("redistributable")
        || name_lower.contains("webview")
    {
        return true;
    }

    // 主程序旁边的 adb/aapt、Git 辅助工具、PowerToys 子进程等。
    let noise_fragments = [
        "hdadb", "hdaapt", "aapt", "adb", "deldrv", "gitwcrev", "tortoisegitproc",
        "tortoisegitudiff", "actionrunner", "clippy", "rustc", "rustdoc", "cargofmt",
        "winget", "packagemanager", "sqmapi", "7zr", "courgette", "dockercli",
        "installercli", "crashsender", "settings", "authornvm",
    ];
    noise_fragments.iter().any(|fragment| stem_key.contains(fragment))
}

fn remember_installed(
    installed: &mut HashMap<String, InstalledApp>,
    path: &Path,
    display_name: &str,
) {
    if !is_real_exe(path) {
        return;
    }
    let name = display_name.trim();
    let name = if name.is_empty() {
        path.file_stem()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "未命名程序".to_string())
    } else {
        name.to_string()
    };
    let key = path_key(path);
    match installed.get_mut(&key) {
        Some(existing) => {
            // Uninstall 的 DisplayName 通常比 App Paths 的 exe 文件名更适合展示。
            if name.len() > existing.name.len() {
                existing.name = name;
            }
        }
        None => {
            installed.insert(
                key,
                InstalledApp {
                    name,
                    path: path.to_path_buf(),
                },
            );
        }
    }
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn is_under(path: &Path, dir: &Path) -> bool {
    let path = path_key(path);
    let dir = path_key(dir);
    path == dir || path.starts_with(&(dir + "\\"))
}

fn is_real_exe(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.eq_ignore_ascii_case("exe"))
        .unwrap_or(false)
        && path.is_file()
}

fn existing_dir(value: &str) -> Option<PathBuf> {
    let expanded = expand_env(value.trim().trim_matches('"'));
    let path = PathBuf::from(expanded);
    path.is_dir().then_some(path)
}

fn extract_existing_exe(value: &str) -> Option<PathBuf> {
    let trimmed = value.trim();
    let unquoted = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        trimmed
    };
    let lower = unquoted.to_lowercase();
    let end = lower.find(".exe")? + 4;
    let expanded = expand_env(unquoted[..end].trim());
    let path = PathBuf::from(expanded);
    if is_real_exe(&path) {
        Some(path)
    } else {
        None
    }
}

fn expand_env(value: &str) -> String {
    let mut result = value.to_string();
    for _ in 0..4 {
        let Some(start) = result.find('%') else {
            break;
        };
        let Some(end) = result[start + 1..].find('%').map(|offset| start + 1 + offset) else {
            break;
        };
        let name = &result[start + 1..end];
        let replacement = std::env::var(name).unwrap_or_default();
        result.replace_range(start..=end, &replacement);
        if replacement.is_empty() {
            break;
        }
    }
    result
}

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn infer_root_executables(dir: &Path, display_name: &str) -> Vec<PathBuf> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let candidates: Vec<PathBuf> = read_dir
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            is_real_exe(path)
                && !is_helper_name(path)
                && crate::platform::exe_has_icon(&path.to_string_lossy())
        })
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }

    let folder_name = dir
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut scored: Vec<(i32, PathBuf)> = candidates
        .into_iter()
        .map(|path| {
            (
                score_main_candidate(&path, &folder_name, display_name, 1),
                path,
            )
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    // 只有一个/少数根层 exe 的安装目录（Git、Reqable 等）可以全部保留；
    // 根层很杂的目录（VMware 等）只取最像主程序的两个。
    let keep = if scored.len() <= 4 { scored.len() } else { 2 };
    scored
        .into_iter()
        .take(keep)
        .map(|(_, path)| path)
        .collect()
}

fn score_main_candidate(path: &Path, folder: &str, display_name: &str, depth: i32) -> i32 {
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    let key = compact(&stem);
    let folder_key = compact(folder);
    let display_key = compact(display_name);
    let mut score = 50 - depth * 10;

    if !folder_key.is_empty() && key == folder_key {
        score += 60;
    } else if !folder_key.is_empty()
        && (folder_key.starts_with(&key) || key.starts_with(&folder_key))
    {
        score += 35;
    }
    if !display_key.is_empty() && key == display_key {
        score += 55;
    } else if !display_key.is_empty()
        && (display_key.starts_with(&key) || key.starts_with(&display_key))
    {
        score += 25;
    }
    if path
        .metadata()
        .map(|meta| meta.len() > 4 * 1024 * 1024)
        .unwrap_or(false)
    {
        score += 8;
    }
    if path
        .parent()
        .and_then(|parent| parent.file_name())
        .map(|name| name.to_string_lossy().eq_ignore_ascii_case("bin"))
        .unwrap_or(false)
    {
        score += 5;
    }
    score
}

/// 与 scanner 共用的辅助程序判断。注册表命中的主 exe 不受这里影响。
pub fn is_helper_name(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let compact = compact(&stem);
    let exact = [
        "fcp",
        "fchash",
        "bz",
        "cli",
        "rg",
        "node",
        "reset",
        "uac",
        "launcher",
        "regext",
        "java",
        "javaw",
        "javac",
        "unins",
        "unins000",
        "uninstall",
        "uninstaller",
        "setup",
        "install",
        "installer",
        "update",
        "updater",
        "repair",
        "crash",
        "crashpad",
        "crashpadhandler",
        "crashrpt",
        "helper",
        "service",
        "svc",
        "elevator",
        "restarter",
        "fsnotifier",
        "profiler",
        "jabswitch",
        "jaccess",
        "jaccessinspector",
        "jaccesswalker",
        "jarsigner",
        "keytool",
        "jfr",
        "jdb",
        "jps",
        "jstat",
        "jcmd",
        "jlink",
        "jpackage",
        "jshell",
        "rmiregistry",
        "servertool",
        "tnameserv",
        "orbd",
        "pack200",
        "unpack200",
        "rmid",
        "createdump",
        "accelerator",
        "openconsole",
        "consolegent",
        "winptyagent",
        "conptybridge",
        "aria2c",
        "cleanuputils",
        "regdll",
        "amsiman",
        "arkview",
        "openwithpicker",
        "filewatcher",
        "sgdownload",
        "sgfeedbackhelper",
        "sgiguidehelper",
        "sgkaomoji",
        "sgmedalloader",
        "sgscapture",
        "screencapture",
        "pinyinup",
        "logtransport2",
        "sniffergpu",
        "vc_redist",
        "vcredist",
        "dxsetup",
        "dotnet",
        "fzputtygen",
        "fzsftp",
        "fzstorj",
        "puttygen",
        "sftp",
        "storj",
        "vscesign",
        "cetclient",
        "cefclientsubprocess",
        "chromecrashpadhandler",
        "crashpadhandler",
    ];
    if exact.contains(&compact.as_str()) {
        return true;
    }

    let fragments = [
        "unins",
        "setup",
        "install",
        "updater",
        "update",
        "crash",
        "crashpad",
        "helper",
        "service",
        "daemon",
        "elevator",
        "restarter",
        "fsnotifier",
        "profiler",
        "jabswitch",
        "jaccess",
        "keytool",
        "jarsigner",
        "pack200",
        "createdump",
        "accelerator",
        "winpty",
        "conpty",
        "subprocess",
        "aria2",
        "cleanup",
        "regdll",
        "amsiman",
        "arkview",
        "openwith",
        "filewatcher",
        "feedback",
        "guide",
        "amanhlp",
        "gahlp",
        "kaomoji",
        "medal",
        "screencapture",
        "pinyinup",
        "logtransport",
        "sniffer",
        "puttygen",
        "sftp",
        "storj",
        "redist",
        "tunnel",
        "vscesign",
        "chromecrash",
        "crashrpt",
        "svc",
        "console",
        "terminal",
        "ssh",
    ];
    fragments.iter().any(|fragment| compact.contains(fragment))
}
