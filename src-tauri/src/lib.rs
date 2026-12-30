mod commands;
mod ai;
mod db;
mod icons;
mod maintenance;
mod models;
mod pinyin;
mod platform;
mod registry_apps;
mod scanner;
mod state;
mod watcher;
#[cfg(windows)]
mod window_chrome;
#[cfg(windows)]
mod window_menu;

pub use state::AppState;

use std::collections::HashSet;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// 快捷键录制期间为 true：全局热键全部撤掉，只保留一个临时的 Alt+Space 探针。
static SHORTCUT_CAPTURE_ACTIVE: AtomicBool = AtomicBool::new(false);

/// 开机自启启动项里追加的命令行参数，用来区分「用户手动启动」和「开机自启」。
pub(crate) const AUTOSTART_ARG: &str = "--autostart";

/// 本次进程是否由开机自启拉起：开机自启只驻留托盘，不弹主界面。
fn launched_from_autostart() -> bool {
    std::env::args().any(|arg| arg.eq_ignore_ascii_case(AUTOSTART_ARG))
}

fn shortcut_matches(actual: &Shortcut, configured: &str) -> bool {
    let Ok(expected) = Shortcut::from_str(configured) else {
        return false;
    };
    expected.mods == actual.mods && expected.key == actual.key
}

pub(crate) fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 把快速搜索窗口顶到前台，并把键盘焦点真正交给 WebView2 页面。
///
/// 只调用 `show()` + `set_focus()` 时，窗口会被画出来，但键盘焦点可能还留在
/// 原来的程序里（Windows 前台锁），面板就收不到 Esc 和任何按键。这里分三步：
/// 1. 先在调用线程（全局快捷键线程持有前台激活权）直接抢一次前台；
/// 2. 主线程上做完整的前台切换（topmost + SetForegroundWindow + Alt 解锁 + 挂接输入队列）；
/// 3. 窗口真正处于前台后，把 Win32 焦点设到 WebView2 子窗口，再执行 MoveFocus，
///    让页面重新拿到 keydown（Tauri 以子窗口方式内嵌 WebView，顶层窗口拿到焦点
///    并不会自动转交给 WebView，必须显式处理）。
fn focus_quick_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("quick") else {
        return;
    };
    focus_quick_window_impl(&window, app);
}

/// 显示之后的补聚焦。窗口已经被关掉（用户按 Esc、点到别处）时直接放弃，
/// 否则残留的补聚焦调用会把面板重新抢回前台，表现为闪烁甚至「关了又开」。
fn refocus_quick_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("quick") else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    focus_quick_window_impl(&window, app);
}

fn focus_quick_window_impl(window: &tauri::WebviewWindow, app: &AppHandle) {
    // 快捷键线程刚收到 WM_HOTKEY，此时它最有资格把窗口切到前台。
    #[cfg(windows)]
    if let Ok(raw) = window.hwnd() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
        // SAFETY: hwnd 来自当前进程的窗口；SetForegroundWindow 允许任意线程调用。
        unsafe {
            let _ = SetForegroundWindow(HWND(raw.0 as isize));
        }
    }
    let _ = window.set_focus();
    let handle = app.clone();
    let _ = window.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window("quick") {
            #[cfg(windows)]
            force_windows_foreground(&window);
            let _ = window.set_focus();
            #[cfg(windows)]
            focus_webview_child(&window);
            // 把键盘焦点真正交给 WebView2 内容（wry 的 MoveFocus）；
            // 只聚焦顶层窗口时，hide/show 之后页面可能收不到 keydown。
            let webview: &tauri::Webview<tauri::Wry> = window.as_ref();
            let _ = webview.set_focus();
        }
    });
}

#[cfg(windows)]
fn force_windows_foreground(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_KEYBOARD, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VK_LMENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
        SetForegroundWindow, SetWindowPos, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
    };

    let Ok(raw) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw.0 as isize);
    // SAFETY: hwnd 来自当前进程的窗口，调用都在窗口所属的主线程上执行。
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return;
        }
        // 提到 topmost 组最前面；这一步也会尝试激活窗口。
        // 不带 SWP_SHOWWINDOW：只是抬高已显示的窗口，不能把刚隐藏的面板重新弹出来。
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE,
        );
        if SetForegroundWindow(hwnd).as_bool() {
            return;
        }
        // 前台锁生效时，先模拟一次 Alt 按下/抬起解除锁定（tao 内部同款做法），
        // 让本进程重新获得 SetForegroundWindow 的资格。
        let alt_sc = MapVirtualKeyW(u32::from(VK_LMENU.0), MAPVK_VK_TO_VSC);
        let mut inputs: [INPUT; 2] = std::mem::zeroed();
        inputs[0].r#type = INPUT_KEYBOARD;
        inputs[0].Anonymous.ki.wVk = VK_LMENU;
        inputs[0].Anonymous.ki.wScan = alt_sc as u16;
        inputs[0].Anonymous.ki.dwFlags = KEYEVENTF_EXTENDEDKEY;
        inputs[1].r#type = INPUT_KEYBOARD;
        inputs[1].Anonymous.ki.wVk = VK_LMENU;
        inputs[1].Anonymous.ki.wScan = alt_sc as u16;
        inputs[1].Anonymous.ki.dwFlags = KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP;
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        if SetForegroundWindow(hwnd).as_bool() {
            return;
        }
        // 仍然失败时，把本线程临时挂到当前前台线程的输入队列上，再抢一次。
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let current_thread = GetCurrentThreadId();
        if foreground_thread == 0 || foreground_thread == current_thread {
            return;
        }
        if AttachThreadInput(current_thread, foreground_thread, true).as_bool() {
            let _ = SetForegroundWindow(hwnd);
            let _ = BringWindowToTop(hwnd);
            let _ = AttachThreadInput(current_thread, foreground_thread, false);
        }
    }
}

/// 窗口已在前台时，把 Win32 键盘焦点显式交给 WebView2 容器子窗口。
/// Tauri 以子窗口方式内嵌 WebView，wry 不会在父窗口 WM_SETFOCUS 时自动转发焦点，
/// 不做这一步的话按键会落在顶层窗口上，页面收不到任何 keydown。
#[cfg(windows)]
fn focus_webview_child(window: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindow, GW_CHILD};

    let Ok(raw) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw.0 as isize);
    // SAFETY: hwnd 来自当前进程的窗口，调用都在窗口所属的主线程上执行。
    unsafe {
        // 只有窗口真正处于前台时才移交焦点，避免把焦点从用户正在用的程序里抢走。
        if GetForegroundWindow() != hwnd {
            return;
        }
        let child = GetWindow(hwnd, GW_CHILD);
        if child.0 != 0 {
            let _ = SetFocus(child);
        }
    }
}

pub(crate) fn show_quick_search(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("quick") {
        let _ = window.unminimize();
        let _ = window.center();
        let _ = window.show();
    }
    focus_quick_window(app);
    let _ = app.emit_to("quick", "quick-search-shown", ());
    // Windows 的前台切换和 WebView2 的可见性/焦点恢复都会慢一拍，
    // 分几个时间点补聚焦，覆盖首次显示和 hide/show 之后的各种时序。
    // 补聚焦只在窗口仍然可见时执行，面板已被关掉就不再抢前台。
    let handle = app.clone();
    std::thread::spawn(move || {
        for delay in [80u64, 220, 450] {
            std::thread::sleep(Duration::from_millis(delay));
            refocus_quick_window(&handle);
        }
    });
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        if visible {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

/// 重新注册所有全局快捷键，返回注册失败的项目（可直接展示给用户）。
///
/// 失败大多是「组合键已被别的程序占用」（例如 PowerToys、Everything），
/// 以前只打日志，用户看到设置保存成功却按了没反应；现在把失败项带回去，
/// 设置面板保存时可以明确提示。
/// 录制快捷键期间先撤掉所有全局热键：否则按到当前已生效的组合会直接触发对应功能
/// （快速搜索弹出、主窗口显隐），录制界面拿不到这次按键。
///
/// 另外临时注册 Alt+Space 作为探针：WebView2 会把 Alt+Space 当成系统组合键吞掉，
/// 页面可能收不到 keydown；探针命中后由快捷键处理函数把这次按键交给录制界面。
pub fn begin_shortcut_capture(app: &AppHandle) {
    SHORTCUT_CAPTURE_ACTIVE.store(true, Ordering::SeqCst);
    let _ = app.global_shortcut().unregister_all();
    let _ = app.global_shortcut().register("Alt+Space");
}

pub fn end_shortcut_capture(
    app: &AppHandle,
    settings: &models::AppSettings,
) -> Vec<String> {
    SHORTCUT_CAPTURE_ACTIVE.store(false, Ordering::SeqCst);
    apply_global_shortcuts(app, settings)
}

pub fn apply_global_shortcuts(app: &AppHandle, settings: &models::AppSettings) -> Vec<String> {
    let mut errors: Vec<String> = Vec::new();
    let _ = app.global_shortcut().unregister_all();
    let mut registered: HashSet<String> = HashSet::new();

    if settings.quick_search_enabled && !settings.quick_search_shortcut.trim().is_empty() {
        let shortcut = settings.quick_search_shortcut.trim();
        match app.global_shortcut().register(shortcut) {
            Ok(()) => {
                registered.insert(shortcut.to_lowercase());
            }
            Err(error) => {
                eprintln!("register quick search shortcut failed: {error}");
                errors.push(format!(
                    "快速搜索快捷键「{shortcut}」注册失败，可能已被其他程序占用"
                ));
            }
        }
    }
    if !settings.main_shortcut.trim().is_empty()
        && !registered.contains(&settings.main_shortcut.to_lowercase())
    {
        let shortcut = settings.main_shortcut.trim();
        match app.global_shortcut().register(shortcut) {
            Ok(()) => {
                registered.insert(shortcut.to_lowercase());
            }
            Err(error) => {
                eprintln!("register main shortcut failed: {error}");
                errors.push(format!(
                    "主窗口快捷键「{shortcut}」注册失败，可能已被其他程序占用"
                ));
            }
        }
    }

    let categories = app
        .state::<AppState>()
        .db
        .list_categories()
        .unwrap_or_default();
    for category in categories {
        let key = category
            .shortcut_key
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string();
        if !category.global_shortcut_key || key.is_empty() {
            continue;
        }
        if registered.contains(&key.to_lowercase()) {
            continue;
        }
        match app.global_shortcut().register(key.as_str()) {
            Ok(()) => {
                registered.insert(key.to_lowercase());
            }
            Err(error) => {
                eprintln!("register category shortcut '{}' failed: {error}", category.name);
                errors.push(format!(
                    "分类「{}」的快捷键「{key}」注册失败，可能已被其他程序占用",
                    category.name
                ));
            }
        }
    }

    errors
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "打开主界面", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick", "快速搜索", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quick, &quit])?;
    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "quick" => show_quick_search(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(window) = tray.app_handle().get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        // 单实例限制：必须在其它插件之前注册，第二次启动时新进程直接退出，
        // 由已运行的实例把主窗口唤到前台，避免重复启动多个进程。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        // 录制期间只注册了 Alt+Space 探针，直接交给录制界面。
                        if SHORTCUT_CAPTURE_ACTIVE.load(Ordering::SeqCst) {
                            let _ = app.emit("shortcut-captured", "Alt+Space");
                            return;
                        }
                        let settings = app
                            .state::<AppState>()
                            .db
                            .load_settings()
                            .unwrap_or_default();
                        let categories = app
                            .state::<AppState>()
                            .db
                            .list_categories()
                            .unwrap_or_default();
                        for category in categories {
                            if category.global_shortcut_key
                                && category
                                    .shortcut_key
                                    .as_deref()
                                    .map(|key| shortcut_matches(shortcut, key))
                                    .unwrap_or(false)
                            {
                                show_main_window(app);
                                let _ = app.emit("activate-category", category.id);
                                return;
                            }
                        }
                        if !settings.main_shortcut.is_empty()
                            && shortcut_matches(shortcut, &settings.main_shortcut)
                        {
                            toggle_main_window(app);
                        } else if settings.quick_search_enabled
                            && !settings.quick_search_shortcut.is_empty()
                            && shortcut_matches(shortcut, &settings.quick_search_shortcut)
                        {
                            show_quick_search(app);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data)?;

            let icons_dir = app_data.join("icons");
            std::fs::create_dir_all(&icons_dir)?;

            let database = db::Db::open(&app_data.join("library.db"))?;
            let settings = database.load_settings().unwrap_or_default();

            app.manage(AppState {
                db: Arc::new(database),
                icons_dir,
                scans: Arc::new(Mutex::new(HashSet::new())),
                watchers: watcher::new_registry(),
                ai_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                ai_cancel: Arc::new(tokio::sync::Notify::new()),
                ai_cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            });

            let _ = platform::set_startup(settings.startup);
            let _ = apply_global_shortcuts(app.handle(), &settings);

            // Windows 上 Alt+Space 会弹出窗口系统菜单并抢走焦点，
            // 会把「录制快捷键」直接打断，先把这个菜单入口关掉。
            #[cfg(windows)]
            window_menu::install_alt_space_guard(app.handle());

            // 透明 + acrylic 的窗口由 DWM 裁圆角和描边，和 CSS 圆角对齐，避免圆角外多出一层。
            #[cfg(windows)]
            for label in ["main", "quick"] {
                if let Some(window) = app.get_webview_window(label) {
                    window_chrome::apply_window_chrome(&window);
                }
            }

            let autostart_launch = launched_from_autostart();

            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_always_on_top(settings.always_top);
                let _ = window.set_resizable(!settings.lock_size);
                let _ = window.set_skip_taskbar(settings.skip_taskbar);
                // 开机自启：保持隐藏，只留托盘图标。
                if autostart_launch {
                    let _ = window.hide();
                }
            }

            if let Err(error) = build_tray(app) {
                eprintln!("create tray failed: {error}");
            }

            // 重启后恢复已有扫描源的文件夹监听
            let state = app.state::<AppState>().inner().clone();
            if let Ok(sources) = state.db.list_sources() {
                for source in sources.into_iter().filter(|source| source.enabled) {
                    // 内置注册表扫描源没有真实文件夹，不能交给文件监听。
                    if source.path.starts_with("registry://") {
                        continue;
                    }
                    if let Err(error) = watcher::watch_source(
                        app.handle().clone(),
                        state.watchers.clone(),
                        source.id,
                        source.path.clone(),
                    ) {
                        eprintln!("watch folder failed: {error}");
                    }
                }
            }

            // 启动后自动刷新所有扫描源
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(700));
                let state = handle.state::<AppState>().inner().clone();
                commands::scan_all_internal(&handle, &state);
            });

            // 每日自动维护：清理失效项 + 通过 winget 检测应用更新（每天最多执行一次）
            maintenance::start_scheduler(app.handle().clone());

            // 手动启动才弹主界面；开机自启留在托盘，等用户点托盘或按快捷键再打开。
            if !autostart_launch {
                show_main_window(app.handle());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let state = window.state::<AppState>();
            let settings = state.db.load_settings().unwrap_or_default();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if settings.close_to_tray {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                WindowEvent::Focused(false) => {
                    if settings.hide_on_blur {
                        let _ = window.hide();
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_sources,
            commands::list_categories,
            commands::create_category,
            commands::update_category,
            commands::update_category_data,
            commands::move_category,
            commands::delete_category,
            commands::list_items,
            commands::count_unique_items,
            commands::get_item,
            commands::add_item,
            commands::update_item,
            commands::delete_item,
            commands::move_item,
            commands::delete_items,
            commands::move_items,
            commands::find_duplicates,
            commands::count_invalid_items,
            commands::cleanup_invalid_items,
            commands::pick_folder,
            commands::pick_file,
            commands::pick_files,
            commands::pick_icon,
            commands::pick_background,
            commands::add_source,
            commands::remove_source,
            commands::rescan_source,
            commands::scan_all,
            commands::launch_item,
            commands::reveal_item,
            commands::open_source_folder,
            commands::record_search,
            commands::list_recent_searches,
            commands::clear_search_history,
            commands::open_quick_search,
            commands::open_main_window,
            commands::toggle_favorite,
            commands::get_item_icon,
            commands::fetch_url_info,
            commands::list_start_apps,
            commands::scan_start_menu,
            commands::scan_appx,
            commands::get_settings,
            commands::save_settings,
            commands::get_maintenance_state,
            commands::run_maintenance_now,
            commands::set_shortcut_capture,
            commands::export_data,
            commands::import_data,
            commands::ai_test_connection,
            commands::ai_list_models,
            commands::ai_generate_remark,
            commands::ai_remark_run,
            commands::ai_suggest_category,
            commands::ai_classify_all,
            commands::ai_classify_plan,
            commands::ai_classify_apply,
            commands::ai_classify_undo,
            commands::ai_classify_cancel,
            commands::ai_latest_applied_run,
            commands::copy_item_to_category,
            commands::clear_normal_categories,
        ])
        .run(tauri::generate_context!())
        .expect("error while running LaunchDeck");
}
