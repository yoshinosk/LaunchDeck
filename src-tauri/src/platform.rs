use crate::models::{AppEntry, UrlInfo};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use image::codecs::png::PngEncoder;
use image::imageops::flip_vertical;
use image::imageops::resize;
use image::imageops::FilterType;
use image::{ExtendedColorType, ImageBuffer, ImageEncoder, Rgba};
use regex::Regex;
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// 不给子进程创建控制台窗口：LaunchDeck 是 GUI 程序，直接启动 powershell 等
/// 控制台程序会闪出一个黑框，后台辅助命令都需要带上这个标志。
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;
use windows::core::{ComInterface, PCWSTR, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{GetObjectW, BITMAP};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, ShellExecuteW, ShellLink,
    SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNORMAL};

fn get_icon_image(
    factory: &IShellItemImageFactory,
    size: i32,
) -> Option<ImageBuffer<Rgba<u8>, Vec<u8>>> {
    let bitmap_handle = unsafe { factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY) };
    let bitmap_handle = bitmap_handle.ok()?;

    let mut bitmap = BITMAP::default();
    unsafe {
        GetObjectW(
            bitmap_handle,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bitmap as *mut _ as _),
        );
    }
    if bitmap.bmBits.is_null() {
        return None;
    }

    let width = bitmap.bmWidth as u32;
    let height = bitmap.bmHeight as u32;
    let pixels = unsafe {
        std::slice::from_raw_parts(bitmap.bmBits as *const u8, (width * height * 4) as usize)
    };
    let mut image = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, pixels.to_vec())?;

    // GDI 返回的是 BGRA，转成 RGBA
    for pixel in image.pixels_mut() {
        let b = pixel[0];
        let r = pixel[2];
        pixel[0] = r;
        pixel[2] = b;
    }

    Some(image)
}

fn encode_png(image: &ImageBuffer<Rgba<u8>, Vec<u8>>) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(bytes)
}

/// 从 exe / lnk / folder 里抽取图标，返回 PNG 字节。
pub fn extract_icon_png(path: &str) -> Option<Vec<u8>> {
    let path = HSTRING::from(path);
    let path = PCWSTR(path.as_ptr());

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let factory =
        unsafe { SHCreateItemFromParsingName::<PCWSTR, Option<_>, IShellItemImageFactory>(path, None) };

    let result = factory.ok().and_then(|factory| {
        let mut image = get_icon_image(&factory, 256)?;

        let mut transparent = 0_f64;
        let mut opaque = 0_f64;
        for y in 0..image.height() {
            for x in 0..image.width() {
                if image.get_pixel(x, y)[3] == 0 {
                    transparent += 1.0;
                } else {
                    opaque += 1.0;
                }
            }
        }
        let ratio = (transparent / (transparent + opaque) * 100.0).round();
        if ratio >= 70.0 {
            if let Some(small) = get_icon_image(&factory, 48) {
                image = small;
            }
        }

        let image = flip_vertical(&image);
        encode_png(&image)
    });

    unsafe {
        CoUninitialize();
    }

    result
}

/// 判断 exe 是否自带图标资源（RT_GROUP_ICON）。
///
/// 通过命令行调用的工具通常不嵌入图标，Windows Shell 只会给出通用默认图标。
/// 扫描时用这个特征排除 adb / fastboot / 7z 这类命令行程序。
pub fn exe_has_icon(path: &str) -> bool {
    use windows::Win32::Foundation::{BOOL, HANDLE, HMODULE};
    use windows::Win32::System::LibraryLoader::{
        EnumResourceNamesW, FreeLibrary, LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE,
    };

    unsafe extern "system" fn mark_found(
        _module: HMODULE,
        _resource_type: PCWSTR,
        _resource_name: PCWSTR,
        lparam: isize,
    ) -> BOOL {
        if lparam != 0 {
            unsafe { *(lparam as *mut bool) = true };
        }
        // 找到任意一个图标组就够了，返回 FALSE 提前结束枚举。
        BOOL(0)
    }

    let wide = HSTRING::from(path);
    // 以数据文件方式加载，不执行 DllMain，也不受目标 exe 位数限制。
    let Ok(module) = (unsafe {
        LoadLibraryExW(
            PCWSTR(wide.as_ptr()),
            HANDLE(0),
            LOAD_LIBRARY_AS_DATAFILE,
        )
    }) else {
        return false;
    };

    let mut found = false;
    // RT_GROUP_ICON 的资源类型 ID 为 14，通过 MAKEINTRESOURCE 指针传入。
    let resource_type = PCWSTR(14 as *const u16);
    unsafe {
        let _ = EnumResourceNamesW(
            module,
            resource_type,
            Some(mark_found),
            &mut found as *mut bool as isize,
        );
        let _ = FreeLibrary(module);
    }
    found
}

#[derive(Debug, Clone, Default)]
pub struct ShortcutTarget {
    pub target: String,
    pub args: String,
    pub working_dir: String,
}

fn wide_to_string(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|value| *value == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length]).trim().to_string()
}

/// 读取 .lnk 的目标路径、命令行参数和工作目录。
///
/// 很多程序（尤其腾讯系的启动器）必须带着快捷方式里的参数才会真正拉起主进程，
/// 扫描“已安装程序”时把这些信息一并带出来，启动行为才能和开始菜单一致。
pub fn read_shortcut(path: &str) -> Option<ShortcutTarget> {
    // 只在本次调用真正初始化成功时才配对 CoUninitialize：
    // 扫描线程可能已经处于其它套间模型，此时再 Uninitialize 会破坏调用方的 COM 计数。
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();

    let result = (|| -> Option<ShortcutTarget> {
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None::<&windows::core::IUnknown>, CLSCTX_INPROC_SERVER)
                    .ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            let file = HSTRING::from(path);
            persist.Load(PCWSTR(file.as_ptr()), STGM_READ).ok()?;

            let mut target_buffer = [0u16; 1024];
            link.GetPath(&mut target_buffer, std::ptr::null_mut(), 0)
                .ok()?;
            let target = wide_to_string(&target_buffer);
            if target.is_empty() {
                return None;
            }

            let mut args_buffer = [0u16; 2048];
            let args = if link.GetArguments(&mut args_buffer).is_ok() {
                wide_to_string(&args_buffer)
            } else {
                String::new()
            };

            let mut directory_buffer = [0u16; 1024];
            let working_dir = if link.GetWorkingDirectory(&mut directory_buffer).is_ok() {
                wide_to_string(&directory_buffer)
            } else {
                String::new()
            };

            Some(ShortcutTarget {
                target,
                args,
                working_dir,
            })
        }
    })();

    if initialized {
        unsafe {
            CoUninitialize();
        }
    }

    result
}

fn shell_open(
    target: &str,
    args: &str,
    start_location: &str,
    run_as_admin: bool,
) -> Result<(), String> {
    let file = HSTRING::from(target);
    let verb = HSTRING::from(if run_as_admin { "runas" } else { "open" });
    let parameters = HSTRING::from(args);
    let directory = HSTRING::from(start_location);
    let parameters_ptr = if args.is_empty() {
        PCWSTR(std::ptr::null())
    } else {
        PCWSTR(parameters.as_ptr())
    };
    let directory_ptr = if start_location.is_empty() {
        PCWSTR(std::ptr::null())
    } else {
        PCWSTR(directory.as_ptr())
    };

    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            parameters_ptr,
            directory_ptr,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        Err(format!("Windows 拒绝启动（错误码 {}）", result.0 as isize))
    } else {
        Ok(())
    }
}

pub fn launch(
    target: &str,
    args: &str,
    start_location: &str,
    run_as_admin: bool,
) -> Result<(), String> {
    if target.trim().is_empty() {
        return Err("启动目标为空".to_string());
    }
    shell_open(target, args, start_location, run_as_admin)
}

pub fn launch_app_id(app_id: &str) -> Result<(), String> {
    let target = if app_id.starts_with("shell:") || app_id.starts_with("http") {
        app_id.to_string()
    } else {
        format!("shell:AppsFolder\\{app_id}")
    };
    shell_open(&target, "", "", false)
}

pub fn launch_url(url: &str) -> Result<(), String> {
    let target = if url.starts_with("http://") || url.starts_with("https://") {
        url.to_string()
    } else {
        format!("https://{url}")
    };
    shell_open(&target, "", "", false)
}

pub fn reveal(path: &str) -> Result<(), String> {
    Command::new("explorer")
        .arg("/select,")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn open_folder(path: &str) -> Result<(), String> {
    Command::new("explorer")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[derive(Debug, Clone, Default)]
pub struct FileVersionInfo {
    pub product_name: String,
    pub file_description: String,
    pub company_name: String,
    pub file_version: String,
}

#[derive(Debug, Clone)]
pub struct ToolDescription {
    pub name: String,
    pub keywords: String,
    pub company: String,
    pub product_name: String,
    pub file_version: String,
}

fn version_query_bytes(buffer: &[u8], key: &str) -> Vec<u8> {
    let sub_block = HSTRING::from(key);
    let mut length = 0u32;
    let mut pointer: *mut c_void = std::ptr::null_mut();
    let ok = unsafe {
        VerQueryValueW(
            buffer.as_ptr() as *const c_void,
            PCWSTR(sub_block.as_ptr()),
            &mut pointer,
            &mut length,
        )
    };
    if !ok.as_bool() || pointer.is_null() || length == 0 {
        return Vec::new();
    }
    // 字符串值按 UTF-16 字符数返回，Translation 等二进制值按字节数返回。
    let byte_len = if key.contains("VarFileInfo") {
        length as usize
    } else {
        length as usize * std::mem::size_of::<u16>()
    };
    unsafe { std::slice::from_raw_parts(pointer as *const u8, byte_len) }.to_vec()
}

fn version_query_string(buffer: &[u8], key: &str) -> String {
    let bytes = version_query_bytes(buffer, key);
    if bytes.len() < 2 {
        return String::new();
    }
    let units = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect::<Vec<u16>>();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .trim()
        .to_string()
}

/// 读取 PE 文件的版本信息。非 exe、无版本资源或读取失败时返回空结构。
pub fn read_version_info(path: &str) -> Option<FileVersionInfo> {
    let file = HSTRING::from(path);
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(file.as_ptr()), None) };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let ok = unsafe {
        GetFileVersionInfoW(
            PCWSTR(file.as_ptr()),
            0,
            size,
            buffer.as_mut_ptr() as *mut c_void,
        )
    };
    if !ok.as_bool() {
        return None;
    }

    let translation = version_query_bytes(&buffer, "\\VarFileInfo\\Translation");
    let mut code_pages = Vec::new();
    if translation.len() >= 4 {
        let lang = u16::from_le_bytes([translation[0], translation[1]]);
        let code_page = u16::from_le_bytes([translation[2], translation[3]]);
        code_pages.push(format!("{lang:04x}{code_page:04x}"));
    }
    for fallback in ["040904b0", "040904e4", "080404b0"] {
        if !code_pages.iter().any(|value| value == fallback) {
            code_pages.push(fallback.to_string());
        }
    }

    let mut info = FileVersionInfo::default();
    for code_page in code_pages {
        let prefix = format!("\\StringFileInfo\\{code_page}\\");
        let description = version_query_string(&buffer, &format!("{prefix}FileDescription"));
        let product = version_query_string(&buffer, &format!("{prefix}ProductName"));
        let company = version_query_string(&buffer, &format!("{prefix}CompanyName"));
        let version = version_query_string(&buffer, &format!("{prefix}FileVersion"));
        if info.file_description.is_empty() {
            info.file_description = description;
        }
        if info.product_name.is_empty() {
            info.product_name = product;
        }
        if info.company_name.is_empty() {
            info.company_name = company;
        }
        if info.file_version.is_empty() {
            info.file_version = version;
        }
        if !info.file_description.is_empty() && !info.product_name.is_empty() {
            break;
        }
    }
    Some(info)
}

fn compact_keyword(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn keyword_tokens(value: &str) -> Vec<String> {
    const STOP_WORDS: &[&str] = &[
        "the", "inc", "ltd", "llc", "corp", "corporation", "co", "limited", "gmbh", "sa",
        "software", "technologies", "technology", "systems", "application", "app", "launcher",
        "portable", "setup", "installer", "install", "update", "updater", "uninstall",
        "uninstaller", "release", "version", "x64", "x86", "amd64", "arm64", "bit", "beta",
        "alpha", "preview", "helper", "service", "runtime", "crashpad", "crash", "report",
    ];
    let mut tokens = Vec::new();
    for token in value.split(|ch: char| !ch.is_alphanumeric()) {
        let lower = token.to_lowercase();
        if lower.is_empty() || lower.chars().count() < 2 {
            continue;
        }
        if STOP_WORDS.contains(&lower.as_str()) {
            continue;
        }
        tokens.push(lower);
    }
    tokens
}

fn push_keyword(list: &mut Vec<String>, seen: &mut std::collections::HashSet<String>, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return;
    }
    let lower = trimmed.to_lowercase();
    if lower.chars().count() < 2 {
        return;
    }
    if seen.insert(lower.clone()) {
        list.push(lower);
    }
}

fn build_keywords(path: &str, stem: &str, display: &str, info: &FileVersionInfo) -> String {
    let mut list = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for value in [
        display,
        stem,
        info.product_name.as_str(),
        info.file_description.as_str(),
        info.company_name.as_str(),
    ] {
        push_keyword(&mut list, &mut seen, value);
        push_keyword(&mut list, &mut seen, &compact_keyword(value));
        let tokens = keyword_tokens(value);
        if tokens.len() >= 2 && tokens.len() <= 7 {
            let acronym = tokens
                .iter()
                .filter_map(|token| token.chars().next())
                .collect::<String>();
            push_keyword(&mut list, &mut seen, &acronym);
            push_keyword(&mut list, &mut seen, &tokens.join(" "));
        }
    }

    let company_tokens = keyword_tokens(&info.company_name);
    if let Some(first) = company_tokens.first() {
        push_keyword(&mut list, &mut seen, first);
    }

    // 中文显示名转成全拼和首字母，让「微信」也能用 weixin / wx 搜到。
    // stem 也要覆盖：真实微信的显示名是英文 Weixin，中文只出现在文件名里。
    for value in [
        stem,
        display,
        info.product_name.as_str(),
        info.file_description.as_str(),
        info.company_name.as_str(),
    ] {
        for token in crate::pinyin::tokens(value) {
            push_keyword(&mut list, &mut seen, &token);
        }
    }

    if let Some(parent) = Path::new(path).parent() {
        if let Some(name) = parent.file_name().map(|value| value.to_string_lossy().to_string()) {
            push_keyword(&mut list, &mut seen, &name);
            push_keyword(&mut list, &mut seen, &compact_keyword(&name));
        }
        if let Some(grand_parent) = parent.parent() {
            if let Some(name) = grand_parent
                .file_name()
                .map(|value| value.to_string_lossy().to_string())
            {
                push_keyword(&mut list, &mut seen, &name);
                push_keyword(&mut list, &mut seen, &compact_keyword(&name));
            }
        }
    }

    list.join(" ").chars().take(480).collect()
}

fn is_generic_display(value: &str) -> bool {
    const GENERIC: &[&str] = &[
        "application",
        "app",
        "program",
        "setup",
        "install",
        "installer",
        "update",
        "updater",
        "launcher",
        "uninstall",
        "uninstaller",
        "helper",
        "service",
        "runtime",
        "crashpad",
        "crash report",
        "unknown",
    ];
    let lower = value.trim().to_lowercase();
    GENERIC.contains(&lower.as_str())
        || lower.starts_with("unins")
        || lower.starts_with("java(tm) platform")
}

fn choose_display_name(stem: &str, info: &FileVersionInfo) -> String {
    for candidate in [&info.file_description, &info.product_name] {
        let cleaned = candidate.trim_matches('\0').trim();
        if cleaned.chars().count() < 2 || is_generic_display(cleaned) {
            continue;
        }
        return cleaned.chars().take(64).collect();
    }
    stem.to_string()
}

/// 结合文件名和 PE 版本资源，给出更适合展示的名称、搜索别名和来源信息。
pub fn describe_tool(path: &str, stem: &str, ext: &str) -> ToolDescription {
    let info = if ext.eq_ignore_ascii_case("exe") {
        read_version_info(path).unwrap_or_default()
    } else {
        FileVersionInfo::default()
    };
    let name = choose_display_name(stem, &info);
    let keywords = build_keywords(path, stem, &name, &info);
    ToolDescription {
        name,
        keywords,
        company: info.company_name,
        product_name: info.product_name,
        file_version: info.file_version,
    }
}

pub fn pick_folder(title: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_folder()
        .map(|path| path.display().to_string())
}

pub fn pick_file(title: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_file()
        .map(|path| path.display().to_string())
}

pub fn pick_files(title: &str) -> Vec<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|path| path.display().to_string())
        .collect()
}

pub fn pick_save_file(title: &str, default_name: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .set_file_name(default_name)
        .add_filter("JSON", &["json"])
        .save_file()
        .map(|path| path.display().to_string())
}

pub fn pick_open_file(title: &str) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("JSON", &["json"])
        .pick_file()
        .map(|path| path.display().to_string())
}

pub fn image_to_data_url(path: &str, max_size: u32) -> Option<String> {
    let image = image::open(path).ok()?;
    let mut rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width.max(height) > max_size {
        let scale = max_size as f32 / width.max(height) as f32;
        let target_width = (width as f32 * scale).round().max(1.0) as u32;
        let target_height = (height as f32 * scale).round().max(1.0) as u32;
        rgba = resize(&rgba, target_width, target_height, FilterType::Lanczos3);
    }
    let png = encode_png(&rgba)?;
    Some(format!("data:image/png;base64,{}", BASE64.encode(png)))
}

pub fn pick_icon() -> Option<String> {
    let path = rfd::FileDialog::new()
        .set_title("选择自定义图标")
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "ico", "bmp"])
        .pick_file()?;
    image_to_data_url(&path.display().to_string(), 256)
}

pub fn pick_background() -> Option<String> {
    let path = rfd::FileDialog::new()
        .set_title("选择背景图片")
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
        .pick_file()?;
    image_to_data_url(&path.display().to_string(), 1920)
}

fn decode_html_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn find_icon_link(html: &str) -> Option<String> {
    let link_re = Regex::new(r"(?is)<link[^>]*>").ok()?;
    let href_re = Regex::new(r#"(?is)href\s*=\s*["']([^"']+)["']"#).ok()?;
    for link in link_re.find_iter(html) {
        let text = link.as_str().to_lowercase();
        if !text.contains("icon") {
            continue;
        }
        if let Some(captures) = href_re.captures(link.as_str()) {
            if let Some(href) = captures.get(1) {
                return Some(decode_html_entities(href.as_str()));
            }
        }
    }
    None
}

fn icon_bytes_to_data_url(bytes: &[u8]) -> Option<String> {
    let image = image::load_from_memory(bytes).ok()?;
    let rgba = image.to_rgba8();
    let png = encode_png(&rgba)?;
    Some(format!("data:image/png;base64,{}", BASE64.encode(png)))
}

pub fn fetch_url_info(raw_url: &str) -> Result<UrlInfo, String> {
    let url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
        raw_url.trim().to_string()
    } else {
        format!("https://{}", raw_url.trim())
    };
    let parsed = reqwest::Url::parse(&url).map_err(|error| error.to_string())?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) LaunchDeck/0.2")
        .build()
        .map_err(|error| error.to_string())?;

    let response = client.get(parsed.clone()).send().map_err(|error| error.to_string())?;
    let final_url = response.url().clone();
    let html = response.text().map_err(|error| error.to_string())?;

    let title_re = Regex::new(r"(?is)<title[^>]*>(.*?)</title>").map_err(|error| error.to_string())?;
    let title = title_re
        .captures(&html)
        .and_then(|captures| captures.get(1))
        .map(|value| decode_html_entities(value.as_str()).trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| final_url.host_str().unwrap_or("网址").to_string());

    let icon_url = find_icon_link(&html)
        .and_then(|href| final_url.join(&href).ok())
        .unwrap_or_else(|| final_url.join("/favicon.ico").unwrap_or(final_url.clone()));

    let icon = client
        .get(icon_url)
        .send()
        .ok()
        .and_then(|response| response.bytes().ok())
        .filter(|bytes| bytes.len() <= 512 * 1024)
        .and_then(|bytes| icon_bytes_to_data_url(&bytes));

    Ok(UrlInfo {
        title,
        icon,
        url: final_url.to_string(),
    })
}

pub fn list_start_apps() -> Result<Vec<AppEntry>, String> {
    // 每次扫描开始菜单/已安装应用都会调用这里，必须隐藏控制台，否则每次启动都会闪出 PowerShell 窗口。
    let output = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-StartApps | Select-Object Name,AppID | ConvertTo-Json -Compress",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() || raw == "null" {
        return Ok(Vec::new());
    }
    let value: serde_json::Value = serde_json::from_str(&raw).map_err(|error| error.to_string())?;
    let values = value.as_array().cloned().unwrap_or_else(|| vec![value]);
    let mut apps = Vec::new();
    for entry in values {
        let name = entry
            .get("Name")
            .or_else(|| entry.get("name"))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        let app_id = entry
            .get("AppID")
            .or_else(|| entry.get("AppId"))
            .or_else(|| entry.get("appId"))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() || app_id.is_empty() {
            continue;
        }
        apps.push(AppEntry {
            name,
            kind: if app_id.contains('!') {
                "appx".to_string()
            } else {
                "startapp".to_string()
            },
            app_id,
        });
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

pub fn set_startup(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    // 带上 --autostart：开机自启时只驻留托盘，不弹主界面。
    let value = format!("\"{}\" {}", exe.display(), crate::AUTOSTART_ARG);
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .map_err(|error| error.to_string())?;
    // 名称迁移：清理旧版 ToolsLauncher 的启动项，统一使用 LaunchDeck。
    let _ = key.delete_value("ToolsLauncher");
    if enabled {
        key.set_value("LaunchDeck", &value)
            .map_err(|error| error.to_string())?;
    } else {
        let _ = key.delete_value("LaunchDeck");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_system_exe_version_info() {
        let info = read_version_info(r"C:\Windows\System32\notepad.exe")
            .expect("notepad.exe 应该有版本资源");
        assert!(
            !info.file_description.is_empty() || !info.product_name.is_empty(),
            "至少应读到 FileDescription 或 ProductName"
        );
    }

    #[test]
    fn detects_whether_exe_has_embedded_icon() {
        let system_root = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
        let system32 = Path::new(&system_root).join("System32");
        assert!(
            exe_has_icon(&system32.join("notepad.exe").to_string_lossy()),
            "记事本应带有图标资源"
        );
        assert!(
            !exe_has_icon(&system32.join("ping.exe").to_string_lossy()),
            "ping 这类命令行工具没有图标资源"
        );
        assert!(!exe_has_icon(r"C:\不存在的目录\missing.exe"));
    }

    #[test]
    fn builds_search_aliases() {
        let description = describe_tool(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            "chrome",
            "exe",
        );
        assert!(!description.name.is_empty());
        assert!(description.keywords.contains("chrome"));
    }

    #[test]
    fn builds_pinyin_aliases_for_chinese_display() {
        let description = describe_tool(r"C:\Tools\微信\微信.exe", "微信", "exe");
        assert!(description.keywords.split_whitespace().any(|token| token == "weixin"));
        assert!(description.keywords.split_whitespace().any(|token| token == "wx"));
    }

    #[test]
    fn builds_pinyin_aliases_from_chinese_stem() {
        let info = FileVersionInfo::default();
        let keywords = build_keywords(r"C:\Tools\Weixin\Weixin.exe", "微信", "Weixin", &info);
        assert!(keywords.split_whitespace().any(|token| token == "weixin"));
        assert!(keywords.split_whitespace().any(|token| token == "wx"));
    }
}
