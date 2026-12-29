use serde::{Deserialize, Serialize};

pub const CATEGORY_NORMAL: i64 = 0;
pub const CATEGORY_FOLDER: i64 = 1;
pub const CATEGORY_AGGREGATE: i64 = 2;
/// 内置分类：由注册表主进程和开始菜单 Appx 自动填充，不接受用户直接编辑类型。
pub const CATEGORY_INSTALLED: i64 = 3;

/// 内置已安装程序扫描源的虚拟路径。它不会交给文件夹扫描器，也不会被文件监听。
pub const INSTALLED_SOURCE_PATH: &str = "registry://installed-apps";

pub const ITEM_FILE: i64 = 0;
pub const ITEM_FOLDER: i64 = 1;
pub const ITEM_URL: i64 = 2;
pub const ITEM_SYSTEM: i64 = 3;
pub const ITEM_APPX: i64 = 4;
pub const ITEM_MULTI: i64 = 5;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: i64,
    pub path: String,
    pub enabled: bool,
    pub tool_count: i64,
    pub category_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryData {
    pub icon: Option<String>,
    pub item_layout: String,
    pub item_sort: String,
    pub item_columns: Option<i64>,
    pub item_icon_size: Option<i64>,
    pub item_show_only: String,
    pub fixed: bool,
    pub aggregate_item_count: i64,
    pub exclude_search: bool,
    pub associate_folder_path: Option<String>,
    pub associate_folder_hidden: Option<String>,
}

impl Default for CategoryData {
    fn default() -> Self {
        Self {
            icon: None,
            item_layout: "grid".to_string(),
            item_sort: "default".to_string(),
            item_columns: None,
            item_icon_size: None,
            item_show_only: "all".to_string(),
            fixed: false,
            aggregate_item_count: 24,
            exclude_search: false,
            associate_folder_path: None,
            associate_folder_hidden: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub category_type: i64,
    pub data: CategoryData,
    pub shortcut_key: Option<String>,
    pub global_shortcut_key: bool,
    pub sort_order: i64,
    pub item_count: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryInput {
    pub parent_id: Option<i64>,
    pub name: String,
    pub category_type: Option<i64>,
    pub data: Option<CategoryData>,
    pub shortcut_key: Option<String>,
    pub global_shortcut_key: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: i64,
    pub category_id: i64,
    pub category_name: String,
    pub source_id: Option<i64>,
    pub item_type: i64,
    pub name: String,
    pub target: String,
    pub args: String,
    pub start_location: String,
    pub run_as_admin: bool,
    pub icon: Option<String>,
    pub html_icon: Option<String>,
    pub remark: String,
    pub relative_path: bool,
    pub fixed_icon: bool,
    pub open_count: i64,
    pub last_open: Option<i64>,
    pub sort_order: i64,
    pub ext: String,
    pub size: i64,
    pub modified_at: i64,
    pub favorite: bool,
    pub exists: bool,
    pub keywords: String,
    pub aliases: String,
    pub company: String,
    pub product_name: String,
    pub file_version: String,
    /// winget 检测到的新版本号；为空表示当前没有可用更新。
    pub latest_version: String,
    /// 同一程序所有分类副本共享的规范记录 id；旧数据迁移后等于自身 id。
    pub origin_item_id: Option<i64>,
    /// 最近一次由 AI 归类的时间（毫秒），用于增量分类。
    pub ai_classified_at: Option<i64>,
    /// 最近一次 AI 建议的置信度（0-1）。
    pub ai_confidence: Option<f64>,
    /// 最近一次 AI 归类写入的分类 id，用于识别用户手动纠正。
    pub ai_category_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemInput {
    pub category_id: i64,
    pub item_type: Option<i64>,
    pub name: String,
    pub target: String,
    pub args: Option<String>,
    pub start_location: Option<String>,
    pub run_as_admin: Option<bool>,
    pub icon: Option<String>,
    pub html_icon: Option<String>,
    pub remark: Option<String>,
    pub relative_path: Option<bool>,
    pub fixed_icon: Option<bool>,
    /// 用户自定义的搜索别名，用空格或逗号分隔。
    pub aliases: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateItem {
    pub id: i64,
    pub name: String,
    pub target: String,
    pub category_name: String,
    pub open_count: i64,
    pub last_open: Option<i64>,
    pub size: i64,
    pub favorite: bool,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub label: String,
    pub reason: String,
    pub keep_id: i64,
    pub items: Vec<DuplicateItem>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemFilter {
    pub category_id: Option<i64>,
    pub include_descendants: Option<bool>,
    pub favorites_only: Option<bool>,
    pub recent_only: Option<bool>,
    pub query: Option<String>,
    pub sort: Option<String>,
    /// all | file | folder | url | system | appx | multi | exe | lnk | script
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub theme: String,
    pub accent: String,
    pub background_image: Option<String>,
    pub background_opacity: f64,
    pub rounded: bool,
    pub font_shadow: bool,
    pub language: String,
    pub startup: bool,
    pub close_to_tray: bool,
    pub always_top: bool,
    pub hide_on_blur: bool,
    pub lock_size: bool,
    pub skip_taskbar: bool,
    pub double_click_open: bool,
    pub open_after_launch: bool,
    pub hide_item_name: bool,
    pub show_item_path: bool,
    pub grid_columns: i64,
    pub icon_size: i64,
    pub quick_search_enabled: bool,
    pub quick_search_shortcut: String,
    pub main_shortcut: String,
    pub check_invalid: bool,
    pub record_open_count: bool,
    /// 每天自动清理失效项目并检测分类内应用的可用更新。
    pub auto_maintenance: bool,
    pub update_url: Option<String>,
    pub ai_enabled: bool,
    pub ai_base_url: String,
    pub ai_api_key: String,
    pub ai_model: String,
    pub ai_timeout_secs: i64,
    /// incremental | full | retry
    pub ai_classify_mode: String,
    pub ai_allow_new_categories: bool,
    pub ai_max_new_categories: i64,
    pub ai_confidence_threshold: f64,
    pub ai_rule_first: bool,
    pub ai_cache_enabled: bool,
    pub ai_include_installed: bool,
    /// full | redacted | name
    pub ai_privacy_mode: String,
    pub ai_review_before_apply: bool,
    pub ai_classify_model: String,
    pub ai_remark_model: String,
}

/// 保存设置的结果：除保存后的设置本身，还带上注册失败的快捷键提示。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSaveResult {
    pub settings: AppSettings,
    pub shortcut_errors: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            accent: "#5eead4".to_string(),
            background_image: None,
            background_opacity: 0.22,
            rounded: true,
            font_shadow: false,
            language: "zh".to_string(),
            startup: false,
            close_to_tray: true,
            always_top: false,
            hide_on_blur: false,
            lock_size: false,
            skip_taskbar: false,
            double_click_open: false,
            open_after_launch: false,
            hide_item_name: false,
            show_item_path: true,
            grid_columns: 0,
            icon_size: 54,
            quick_search_enabled: true,
            quick_search_shortcut: "Ctrl+Alt+Space".to_string(),
            main_shortcut: String::new(),
            check_invalid: true,
            record_open_count: true,
            auto_maintenance: true,
            update_url: None,
            ai_enabled: false,
            ai_base_url: String::new(),
            ai_api_key: String::new(),
            ai_model: String::new(),
            ai_timeout_secs: 90,
            ai_classify_mode: "incremental".to_string(),
            ai_allow_new_categories: true,
            ai_max_new_categories: 8,
            ai_confidence_threshold: 0.6,
            ai_rule_first: true,
            ai_cache_enabled: true,
            ai_include_installed: true,
            ai_privacy_mode: "full".to_string(),
            ai_review_before_apply: true,
            ai_classify_model: String::new(),
            ai_remark_model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlInfo {
    pub title: String,
    pub icon: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub name: String,
    pub app_id: String,
    pub kind: String,
}

// ---------- AI 一键分类：计划 / 决策 / 结果 ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiPlanItem {
    /// 分组代表记录 id，也是前端预览里的稳定标识。
    pub item_id: i64,
    /// 真正用来复制到目标分类的源记录 id。
    pub source_item_id: i64,
    pub target_key: String,
    pub name: String,
    pub target: String,
    pub item_type: i64,
    /// 同产品不同版本共享的规范名，用于让模型保持一致。
    pub product_family: String,
    /// 0 = 需要按 categoryName 新建；-1 = 不确定，保持原分类。
    pub category_id: i64,
    pub category_name: String,
    pub confidence: f64,
    pub reason: String,
    pub alternatives: Vec<String>,
    pub remark: String,
    /// suggested | review | skipped_unknown | existing | applied | failed
    pub status: String,
    pub is_new_category: bool,
    pub needs_remark: bool,
    /// rule | cache | ai
    pub origin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiNewCategory {
    pub name: String,
    pub count: i64,
    pub icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiPlanStats {
    pub total: usize,
    pub candidates: usize,
    pub rule: usize,
    pub cache: usize,
    pub ai: usize,
    pub review: usize,
    pub skipped: usize,
    pub new_categories: usize,
    pub calls: usize,
    pub cached_categories: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiClassifyPlan {
    pub run_id: String,
    pub mode: String,
    pub total: usize,
    pub categories_version: String,
    pub items: Vec<AiPlanItem>,
    pub new_categories: Vec<AiNewCategory>,
    pub errors: Vec<String>,
    pub stats: AiPlanStats,
    pub created_at: i64,
    /// 用户取消了本次计划；未完成的工具不会出现在 items 中。
    pub cancelled: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiClassifyOptions {
    /// incremental | full | retry
    pub mode: Option<String>,
    /// 只处理指定记录（单项分类、重试失败项）。
    pub item_ids: Option<Vec<i64>>,
    pub retry_run_id: Option<String>,
    pub include_installed: Option<bool>,
    pub allow_new_categories: Option<bool>,
    pub max_new_categories: Option<i64>,
    pub confidence_threshold: Option<f64>,
    /// 预设分类集：非空时只允许把新分类落到这些名称里。
    pub preset_category_names: Option<Vec<String>>,
    /// full | redacted | name；为空时沿用设置。
    pub privacy_mode: Option<String>,
    /// 跳过规则和缓存，强制调用模型。
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiDecision {
    pub item_id: i64,
    pub category_id: i64,
    pub category_name: String,
    pub remark: String,
    /// 默认 true；false 表示跳过该条。
    pub accept: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiApplyResult {
    pub run_id: String,
    pub total: usize,
    pub applied: usize,
    pub skipped_existing: usize,
    pub skipped_unknown: usize,
    pub failed: usize,
    pub remarked: usize,
    pub created_categories: Vec<i64>,
    pub created_items: Vec<i64>,
    pub errors: Vec<String>,
}

// ---------- AI 一键备注：选项 / 结果 ----------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiRemarkOptions {
    /// incremental | full
    pub mode: Option<String>,
    /// 只处理这个分类（含其子分类）；为空时处理全部工具。
    pub category_id: Option<i64>,
    pub include_descendants: Option<bool>,
    pub favorites_only: Option<bool>,
    pub recent_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiRemarkSummary {
    /// 本次送去生成备注的程序数（同一程序的多份分类记录只算一项）。
    pub total: usize,
    pub generated: usize,
    /// 实际写入的记录数（共享备注会同步到同一程序的所有分类副本）。
    pub updated: usize,
    /// 增量模式下因已有备注而跳过的程序数，以及只读的内置记录。
    pub skipped: usize,
    pub failed: usize,
    pub calls: usize,
    pub cancelled: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CategoryClearResult {
    pub categories: usize,
    pub items: usize,
    pub sources: usize,
}

/// 单个应用的可用更新信息（来自 winget upgrade）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppUpdateInfo {
    pub name: String,
    pub target: String,
    pub winget_id: String,
    pub current_version: String,
    pub latest_version: String,
}

/// 一次扫描应用后相对扫描前快照的变化统计。
#[derive(Debug, Clone, Default)]
pub struct ScanApplyResult {
    /// 扫描后该来源在库中的项目总数
    pub total: usize,
    /// 新增的项目数
    pub added: usize,
    /// 被清理的项目数（仅在完整扫描时统计）
    pub removed: usize,
    /// 元数据（名称、大小、修改时间、版本）发生变化的项目数
    pub updated: usize,
}

/// 单个扫描源（已安装程序 / 关联文件夹）在每日维护中的变动同步结果。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceSyncInfo {
    pub source_id: i64,
    pub name: String,
    pub path: String,
    pub added: i64,
    pub removed: i64,
    pub updated: i64,
    pub total: i64,
    pub error: String,
    pub skipped: bool,
}

/// 每日维护（清理失效项 + 同步已安装程序/文件夹变动 + winget 检测应用更新）的结果快照，
/// 持久化在 settings 表的 maintenance 键中。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MaintenanceState {
    pub last_run_at: i64,
    pub cleaned_invalid: i64,
    pub updates_available: i64,
    pub update_check_ok: bool,
    pub last_error: String,
    pub updates: Vec<AppUpdateInfo>,
    pub synced_sources: Vec<SourceSyncInfo>,
    pub items_added: i64,
    pub items_removed: i64,
    pub items_updated: i64,
    pub running: bool,
}
