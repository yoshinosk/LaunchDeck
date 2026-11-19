use crate::db::Db;
use crate::watcher::WatcherRegistry;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub icons_dir: PathBuf,
    /// 正在扫描的 source id，避免同一个文件夹被重复扫描
    pub scans: Arc<Mutex<HashSet<i64>>>,
    /// 文件夹变更监听器，必须一直持有，drop 掉监听就失效了
    pub watchers: WatcherRegistry,
    /// AI 分类任务是否正在运行，防止前端重复触发
    pub ai_running: Arc<AtomicBool>,
    /// AI 分类取消信号
    pub ai_cancel: Arc<Notify>,
    /// AI 分类是否已请求取消；Notify 只能唤醒等待者，不能同步读取状态
    pub ai_cancelled: Arc<AtomicBool>,
}
