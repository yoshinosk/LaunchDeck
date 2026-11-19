use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

pub type WatcherRegistry = Arc<Mutex<HashMap<i64, RecommendedWatcher>>>;

pub fn new_registry() -> WatcherRegistry {
    Arc::new(Mutex::new(HashMap::new()))
}

/// 监听一个扫描源。文件变化只发一个轻量事件，具体重扫交给前端防抖后触发。
pub fn watch_source(
    app: AppHandle,
    registry: WatcherRegistry,
    source_id: i64,
    path: String,
) -> Result<(), String> {
    let handle = app.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok() {
            let _ = handle.emit("library-dirty", source_id);
        }
    })
    .map_err(|error| error.to_string())?;

    watcher
        .watch(Path::new(&path), RecursiveMode::Recursive)
        .map_err(|error| error.to_string())?;

    registry
        .lock()
        .map_err(|_| "watcher registry lock poisoned".to_string())?
        .insert(source_id, watcher);

    Ok(())
}

pub fn unwatch_source(registry: &WatcherRegistry, source_id: i64) {
    if let Ok(mut map) = registry.lock() {
        map.remove(&source_id);
    }
}
