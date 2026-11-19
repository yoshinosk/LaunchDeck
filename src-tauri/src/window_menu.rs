//! Windows 的窗口系统菜单（Alt+Space 会弹出「还原 / 移动 / 大小 / 最小化 / 关闭」）。
//!
//! tao 给无边框窗口也保留了 `WS_SYSMENU`，所以 Alt+Space 落在 LaunchDeck 的窗口上时
//! 依然会弹出这个原生菜单：菜单一打开，键盘焦点就从 WebView 跑掉，
//! 「设置 → 快速搜索快捷键」里录制组合键时会直接中断，Alt+Space 也就永远录不进去。
//!
//! 这里给窗口挂一层 WndProc，把系统菜单的入口吃掉：
//! Alt+Space 在 DefWindowProc 里会变成 `WM_SYSCOMMAND` + `SC_KEYMENU`（lParam 是空格），
//! 直接拦下就不会弹菜单；顺带把 lParam 为 0 的「Alt/F10 松开」版本也拦掉。
//!
//! 窗口本身是无边框自绘标题栏，没有任何原生菜单，吞掉这些消息不会影响其它功能，
//! 而挂载 WndProc 也不像改 `WS_SYSMENU` 那样会被 tao 后续的 `set_resizable`
//! 等调用重置掉。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SPACE;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, SetWindowLongPtrW, GWL_WNDPROC, SC_KEYMENU, WM_SYSCOMMAND,
};

type WndProcFn = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Alt+Space 会被 Chromium / WebView2 当成系统组合键直接吃掉，
/// 页面里的 keydown 收不到 Space，所以命中系统菜单消息时额外通知前端一次。
const SHORTCUT_CAPTURED_EVENT: &str = "shortcut-captured";
const ALT_SPACE: &str = "Alt+Space";

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

fn app_handle() -> Option<&'static AppHandle> {
    APP_HANDLE.get()
}

fn original_wndprocs() -> &'static Mutex<HashMap<isize, WndProcFn>> {
    static ORIGINALS: OnceLock<Mutex<HashMap<isize, WndProcFn>>> = OnceLock::new();
    ORIGINALS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 系统菜单的入口：`SC_KEYMENU`（Alt+Space、Alt/F10 松开都会走这里）。
fn is_system_menu_message(msg: u32, wparam: WPARAM) -> bool {
    msg == WM_SYSCOMMAND && (wparam.0 & 0xFFF0) == SC_KEYMENU as usize
}

/// 只有 Alt+Space 的 `SC_KEYMENU` 里 lParam 才是空格；Alt 单独松开时是 0。
fn is_alt_space_menu(msg: u32, wparam: WPARAM, lparam: LPARAM) -> bool {
    is_system_menu_message(msg, wparam) && (lparam.0 & 0xFFFF) == VK_SPACE.0 as isize
}

unsafe extern "system" fn guard_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if is_system_menu_message(msg, wparam) {
        if is_alt_space_menu(msg, wparam, lparam) {
            // WebView2 不会把 Alt+Space 的 keydown 交给页面，这里补一个事件让录制界面接手。
            if let Some(app) = app_handle() {
                let _ = app.emit(SHORTCUT_CAPTURED_EVENT, ALT_SPACE);
            }
        }
        return LRESULT(0);
    }
    let original = original_wndprocs()
        .lock()
        .ok()
        .and_then(|map| map.get(&(hwnd.0 as isize)).copied());
    match original {
        Some(proc) => CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam),
        None => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn install_for_window(window: &tauri::WebviewWindow) {
    let Ok(raw) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw.0 as isize);
    // SAFETY: 调用发生在窗口所属的主线程；原 WndProc 先存进表里，guard_proc 只负责转调。
    unsafe {
        let previous = SetWindowLongPtrW(
            hwnd,
            GWL_WNDPROC,
            guard_proc as WndProcFn as usize as isize,
        );
        if previous == 0 {
            return;
        }
        let previous: WndProcFn = std::mem::transmute(previous);
        if let Ok(mut map) = original_wndprocs().lock() {
            map.insert(hwnd.0 as isize, previous);
        }
    }
}

/// 给主窗口和快速搜索窗口都装上 Alt+Space 拦截。
pub fn install_alt_space_guard(app: &tauri::AppHandle) {
    let _ = APP_HANDLE.set(app.clone());
    for label in ["main", "quick"] {
        if let Some(window) = app.get_webview_window(label) {
            install_for_window(&window);
        }
    }
}
