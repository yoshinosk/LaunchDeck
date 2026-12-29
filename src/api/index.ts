import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AiApplyResult,
  AiCategorySuggestion,
  AiClassifyOptions,
  AiClassifyPlan,
  AiClassifyProgress,
  AiClassifySummary,
  AiConfigInput,
  AiDecision,
  AiItemContext,
  AiRemarkOptions,
  AiRemarkProgress,
  AiRemarkSummary,
  AppEntry,
  AppSettings,
  Category,
  CategoryClearResult,
  CategoryData,
  CategoryInput,
  DuplicateGroup,
  Item,
  ItemFilter,
  ItemInput,
  MaintenanceState,
  ScanFailed,
  ScanFinished,
  ScanProgress,
  ScanStarted,
  SettingsSaveResult,
  Source,
  UrlInfo,
} from "./types";

export const api = {
  listSources: () => invoke<Source[]>("list_sources"),
  listCategories: () => invoke<Category[]>("list_categories"),
  createCategory: (input: CategoryInput) =>
    invoke<Category>("create_category", { input }),
  updateCategory: (id: number, input: CategoryInput) =>
    invoke<Category>("update_category", { id, input }),
  updateCategoryData: (id: number, data: CategoryData) =>
    invoke<Category>("update_category_data", { id, data }),
  moveCategory: (id: number, direction: number) =>
    invoke<void>("move_category", { id, direction }),
  deleteCategory: (id: number) => invoke<void>("delete_category", { id }),
  clearNormalCategories: () =>
    invoke<CategoryClearResult>("clear_normal_categories"),
  listItems: (filter: ItemFilter) => invoke<Item[]>("list_items", { filter }),
  countUniqueItems: () => invoke<number>("count_unique_items"),
  addItem: (input: ItemInput) => invoke<Item>("add_item", { input }),
  updateItem: (id: number, input: ItemInput) =>
    invoke<Item>("update_item", { id, input }),
  deleteItem: (id: number) => invoke<void>("delete_item", { id }),
  moveItem: (id: number, categoryId: number, beforeId?: number | null, afterId?: number | null) =>
    invoke<void>("move_item", { id, categoryId, beforeId, afterId }),
  deleteItems: (ids: number[], removeDuplicates = false) =>
    invoke<number>("delete_items", { ids, removeDuplicates }),
  findDuplicates: () => invoke<DuplicateGroup[]>("find_duplicates"),
  moveItems: (ids: number[], categoryId: number) =>
    invoke<number>("move_items", { ids, categoryId }),
  countInvalidItems: () => invoke<number>("count_invalid_items"),
  cleanupInvalidItems: () => invoke<number>("cleanup_invalid_items"),
  pickFolder: () => invoke<string | null>("pick_folder"),
  pickFile: () => invoke<string | null>("pick_file"),
  pickFiles: () => invoke<string[]>("pick_files"),
  pickIcon: () => invoke<string | null>("pick_icon"),
  pickBackground: () => invoke<string | null>("pick_background"),
  addSource: (path: string) => invoke<Source>("add_source", { path }),
  removeSource: (id: number) => invoke<void>("remove_source", { id }),
  rescanSource: (id: number) => invoke<void>("rescan_source", { id }),
  scanAll: () => invoke<void>("scan_all"),
  launchItem: (id: number, asAdmin?: boolean) =>
    invoke<void>(
      "launch_item",
      asAdmin === undefined ? { id } : { id, asAdmin },
    ),
  revealItem: (id: number) => invoke<void>("reveal_item", { id }),
  openSourceFolder: (id: number) => invoke<void>("open_source_folder", { id }),
  recordSearch: (query: string) => invoke<void>("record_search", { query }),
  listRecentSearches: (limit = 8) =>
    invoke<string[]>("list_recent_searches", { limit }),
  clearSearchHistory: () => invoke<void>("clear_search_history"),
  openQuickSearch: () => invoke<void>("open_quick_search"),
  openMainWindow: () => invoke<void>("open_main_window"),
  toggleFavorite: (id: number) => invoke<boolean>("toggle_favorite", { id }),
  getItemIcon: (id: number, size = 128) =>
    invoke<string | null>("get_item_icon", { id, size }),
  fetchUrlInfo: (url: string) => invoke<UrlInfo>("fetch_url_info", { url }),
  listStartApps: () => invoke<AppEntry[]>("list_start_apps"),
  scanStartMenu: () => invoke<number>("scan_start_menu"),
  scanAppx: () => invoke<number>("scan_appx"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) =>
    invoke<SettingsSaveResult>("save_settings", { settings }),
  getMaintenanceState: () => invoke<MaintenanceState>("get_maintenance_state"),
  runMaintenanceNow: () => invoke<MaintenanceState>("run_maintenance_now"),
  setShortcutCapture: (active: boolean) =>
    invoke<void>("set_shortcut_capture", { active }),
  exportData: () => invoke<string | null>("export_data"),
  importData: (path?: string | null) =>
    invoke<{ categories: number; items: number } | null>("import_data", { path }),
  aiTestConnection: (config?: AiConfigInput) =>
    invoke<string>("ai_test_connection", { config }),
  aiListModels: (config: AiConfigInput) =>
    invoke<string[]>("ai_list_models", { config }),
  aiGenerateRemark: (context: AiItemContext) =>
    invoke<string>("ai_generate_remark", { context }),
  aiRemarkRun: (options?: AiRemarkOptions) =>
    invoke<AiRemarkSummary>("ai_remark_run", { options }),
  aiSuggestCategory: (context: AiItemContext) =>
    invoke<AiCategorySuggestion>("ai_suggest_category", { context }),
  aiClassifyAll: () => invoke<AiClassifySummary>("ai_classify_all"),
  aiClassifyPlan: (options?: AiClassifyOptions) =>
    invoke<AiClassifyPlan>("ai_classify_plan", { options }),
  aiClassifyApply: (runId: string, decisions: AiDecision[]) =>
    invoke<AiApplyResult>("ai_classify_apply", { runId, decisions }),
  aiClassifyUndo: (runId: string) =>
    invoke<AiApplyResult>("ai_classify_undo", { runId }),
  aiClassifyCancel: () => invoke<boolean>("ai_classify_cancel"),
  aiLatestAppliedRun: () => invoke<string | null>("ai_latest_applied_run"),
  copyItemToCategory: (id: number, categoryId: number) =>
    invoke<number>("copy_item_to_category", { id, categoryId }),

  onLibraryChanged: (callback: () => void) =>
    listen("library-changed", () => callback()),
  onLibraryDirty: (callback: (sourceId: number) => void) =>
    listen<number>("library-dirty", (event) => callback(event.payload)),
  onScanStarted: (callback: (payload: ScanStarted) => void) =>
    listen<ScanStarted>("scan-started", (event) => callback(event.payload)),
  onScanProgress: (callback: (payload: ScanProgress) => void) =>
    listen<ScanProgress>("scan-progress", (event) => callback(event.payload)),
  onScanFinished: (callback: (payload: ScanFinished) => void) =>
    listen<ScanFinished>("scan-finished", (event) => callback(event.payload)),
  onScanFailed: (callback: (payload: ScanFailed) => void) =>
    listen<ScanFailed>("scan-failed", (event) => callback(event.payload)),
  onCategoryShortcut: (callback: (categoryId: number) => void) =>
    listen<number>("activate-category", (event) => callback(event.payload)),
  /** Windows 下 Alt+Space 被 WebView2 吞掉时，由后端补发的录制事件 */
  onShortcutCaptured: (callback: (shortcut: string) => void) =>
    listen<string>("shortcut-captured", (event) => callback(event.payload)),
  onAiClassifyProgress: (callback: (payload: AiClassifyProgress) => void) =>
    listen<AiClassifyProgress>("ai-classify-progress", (event) => callback(event.payload)),
  onAiRemarkProgress: (callback: (payload: AiRemarkProgress) => void) =>
    listen<AiRemarkProgress>("ai-remark-progress", (event) => callback(event.payload)),
  onMaintenanceFinished: (callback: (payload: MaintenanceState) => void) =>
    listen<MaintenanceState>("maintenance-finished", (event) => callback(event.payload)),
};
