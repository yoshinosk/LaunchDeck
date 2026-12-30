//! Windows 11 无边框透明窗口的系统圆角与描边修正。
//!
//! 窗口开了透明和 acrylic 后，系统背景（毛玻璃）由 DWM 绘制：DWM 会按系统默认的
//! 8px 半径把整个窗口裁成圆角，还会在窗口外沿画一圈默认的 1px 描边。
//! 界面里 CSS 又画了一层更大的圆角（主窗口 12px、快速搜索 16px）和 1px 边框，
//! 两套圆角对不上，CSS 圆角外侧就会露出一圈毛玻璃 + 系统描边，像在圆角外又包了一层。
//!
//! 这里把两边对齐：显式要求 DWM 使用圆角（8px，毛玻璃背景会同步被裁切），
//! 去掉 DWM 默认描边，窗口的圆角和边框统一由 CSS 绘制（圆角同样用 8px）。

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE,
};

/// `DWMWCP_ROUND`：Windows 11 的标准窗口圆角（8px，随 DPI 缩放）。
const DWMWCP_ROUND: u32 = 2;
/// `DWMWA_COLOR_NONE`：让 DWM 不画默认描边。
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

/// 让无边框窗口的 DWM 圆角与 CSS 圆角对齐，并移除 DWM 额外画的默认描边。
/// Windows 10 等不支持这些属性的系统上调用会失败，直接忽略即可。
pub fn apply_window_chrome(window: &tauri::WebviewWindow) {
    let Ok(raw) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw.0 as isize);
    unsafe {
        let corner_preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_preference as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let border_color = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}