export interface Source {
  id: number;
  path: string;
  enabled: boolean;
  toolCount: number;
  categoryId: number | null;
}

export interface CategoryData {
  icon?: string | null;
  itemLayout: "grid" | "list";
  itemSort: "default" | "name" | "recent" | "most" | "size" | "smart";
  itemColumns?: number | null;
  itemIconSize?: number | null;
  itemShowOnly: "all" | "file" | "folder";
  fixed: boolean;
  aggregateItemCount: number;
  excludeSearch: boolean;
  associateFolderPath?: string | null;
  associateFolderHidden?: string | null;
}

export interface Category {
  id: number;
  parentId: number | null;
  name: string;
  categoryType: number;
  data: CategoryData;
  shortcutKey: string | null;
  globalShortcutKey: boolean;
  sortOrder: number;
  itemCount: number;
}

export interface CategoryInput {
  parentId?: number | null;
  name: string;
  categoryType?: number;
  data?: CategoryData;
  shortcutKey?: string | null;
  globalShortcutKey?: boolean;
}

export interface CategoryClearResult {
  categories: number;
  items: number;
  sources: number;
}

export interface Item {
  id: number;
  categoryId: number;
  categoryName: string;
  sourceId: number | null;
  itemType: number;
  name: string;
  target: string;
  args: string;
  startLocation: string;
  runAsAdmin: boolean;
  icon: string | null;
  htmlIcon: string | null;
  remark: string;
  relativePath: boolean;
  fixedIcon: boolean;
  openCount: number;
  lastOpen: number | null;
  sortOrder: number;
  ext: string;
  size: number;
  modifiedAt: number;
  favorite: boolean;
  exists: boolean;
  keywords: string;
  aliases: string;
  company: string;
  productName: string;
  fileVersion: string;
  /** winget 检测到的可用新版本；为空表示没有可用更新 */
  latestVersion: string;
  originItemId: number | null;
  aiClassifiedAt: number | null;
  aiConfidence: number | null;
  aiCategoryId: number | null;
}

export interface DuplicateItem {
  id: number;
  name: string;
  target: string;
  categoryName: string;
  openCount: number;
  lastOpen: number | null;
  size: number;
  favorite: boolean;
  exists: boolean;
}

export interface DuplicateGroup {
  label: string;
  reason: string;
  keepId: number;
  items: DuplicateItem[];
}

export interface ItemInput {
  categoryId: number;
  itemType?: number;
  name: string;
  target: string;
  args?: string;
  startLocation?: string;
  runAsAdmin?: boolean;
  icon?: string | null;
  htmlIcon?: string | null;
  remark?: string;
  relativePath?: boolean;
  fixedIcon?: boolean;
  /** 用户自定义搜索别名，用空格或逗号分隔。 */
  aliases?: string;
}

export interface ItemFilter {
  categoryId?: number | null;
  includeDescendants?: boolean;
  favoritesOnly?: boolean;
  recentOnly?: boolean;
  query?: string;
  sort?: string;
  kind?: string;
}

export interface AppSettings {
  theme: "dark" | "midnight" | "light";
  accent: string;
  backgroundImage: string | null;
  backgroundOpacity: number;
  rounded: boolean;
  fontShadow: boolean;
  language: string;
  startup: boolean;
  closeToTray: boolean;
  alwaysTop: boolean;
  hideOnBlur: boolean;
  lockSize: boolean;
  skipTaskbar: boolean;
  doubleClickOpen: boolean;
  openAfterLaunch: boolean;
  hideItemName: boolean;
  showItemPath: boolean;
  gridColumns: number;
  iconSize: number;
  quickSearchEnabled: boolean;
  quickSearchShortcut: string;
  mainShortcut: string;
  checkInvalid: boolean;
  recordOpenCount: boolean;
  /** 每天自动清理失效项并检测分类内应用更新 */
  autoMaintenance: boolean;
  updateUrl: string | null;
  aiEnabled: boolean;
  aiBaseUrl: string;
  aiApiKey: string;
  aiModel: string;
  aiTimeoutSecs: number;
  aiClassifyMode: "incremental" | "full" | "retry";
  aiAllowNewCategories: boolean;
  aiMaxNewCategories: number;
  aiConfidenceThreshold: number;
  aiRuleFirst: boolean;
  aiCacheEnabled: boolean;
  aiIncludeInstalled: boolean;
  aiPrivacyMode: "full" | "redacted" | "name";
  aiReviewBeforeApply: boolean;
  aiClassifyModel: string;
  aiRemarkModel: string;
}

export interface SettingsSaveResult {
  settings: AppSettings;
  /** 注册失败的全局快捷键提示，保存设置后展示给用户 */
  shortcutErrors: string[];
}

export interface AppUpdateInfo {
  name: string;
  target: string;
  wingetId: string;
  currentVersion: string;
  latestVersion: string;
}

export interface SourceSyncInfo {
  sourceId: number;
  name: string;
  path: string;
  added: number;
  removed: number;
  updated: number;
  total: number;
  error: string;
  skipped: boolean;
}

export interface MaintenanceState {
  lastRunAt: number;
  cleanedInvalid: number;
  updatesAvailable: number;
  updateCheckOk: boolean;
  lastError: string;
  updates: AppUpdateInfo[];
  syncedSources: SourceSyncInfo[];
  itemsAdded: number;
  itemsRemoved: number;
  itemsUpdated: number;
  running: boolean;
}

export interface AiConfigInput {
  baseUrl: string;
  apiKey: string;
  model: string;
  timeoutSecs: number;
}

export interface AiItemContext {
  name: string;
  target: string;
  itemType: number;
  remark: string;
  company: string;
  productName: string;
  fileVersion: string;
  categoryId: number;
  existingCategories?: string[];
  keywords?: string;
  parentDir?: string;
  sourceKind?: string;
  openCount?: number;
  favorite?: boolean;
  needsRemark?: boolean;
  productFamily?: string;
  familyCategories?: string[];
}

export interface AiCategorySuggestion {
  categoryId: number;
  categoryName: string;
  reason: string;
  confidence?: number;
  alternatives?: string[];
  uncertain?: boolean;
  remark?: string;
}

export interface AiPlanItem {
  itemId: number;
  sourceItemId: number;
  targetKey: string;
  name: string;
  target: string;
  itemType: number;
  productFamily: string;
  categoryId: number;
  categoryName: string;
  confidence: number;
  reason: string;
  alternatives: string[];
  remark: string;
  status: "suggested" | "review" | "skipped_unknown" | "existing" | "applied" | "failed";
  isNewCategory: boolean;
  needsRemark: boolean;
  origin: "rule" | "cache" | "ai";
}

export interface AiNewCategory {
  name: string;
  count: number;
  icon: string;
}

export interface AiPlanStats {
  total: number;
  candidates: number;
  rule: number;
  cache: number;
  ai: number;
  review: number;
  skipped: number;
  newCategories: number;
  calls: number;
  cachedCategories: number;
  errors: string[];
}

export interface AiClassifyPlan {
  runId: string;
  mode: "incremental" | "full" | "retry";
  total: number;
  categoriesVersion: string;
  items: AiPlanItem[];
  newCategories: AiNewCategory[];
  errors: string[];
  stats: AiPlanStats;
  createdAt: number;
  cancelled: boolean;
}

export interface AiClassifyOptions {
  mode?: "incremental" | "full" | "retry";
  itemIds?: number[];
  retryRunId?: string;
  includeInstalled?: boolean;
  allowNewCategories?: boolean;
  maxNewCategories?: number;
  confidenceThreshold?: number;
  presetCategoryNames?: string[];
  presetGroup?: string;
  privacyMode?: "full" | "redacted" | "name";
  force?: boolean;
}

export interface AiDecision {
  itemId: number;
  categoryId: number;
  categoryName: string;
  remark: string;
  accept?: boolean;
}

export interface AiApplyResult {
  runId: string;
  total: number;
  applied: number;
  skippedExisting: number;
  skippedUnknown: number;
  failed: number;
  remarked: number;
  createdCategories: number[];
  createdItems: number[];
  errors: string[];
}

export interface AiClassifySummary {
  total: number;
  classified: number;
  added: number;
  remarked: number;
  created: number;
  failed: number;
  errors: string[];
}

export interface AiClassifyProgress {
  phase?: "plan" | "apply";
  done: number;
  total: number;
  classified?: number;
  failed?: number;
  rule?: number;
  cache?: number;
  ai?: number;
  calls?: number;
  newCategories?: number;
}

export interface AiRemarkOptions {
  mode?: "incremental" | "full";
  /** 只处理这个分类（含子分类）；为空时处理全部工具。 */
  categoryId?: number | null;
  includeDescendants?: boolean;
  favoritesOnly?: boolean;
  recentOnly?: boolean;
}

export interface AiRemarkSummary {
  total: number;
  generated: number;
  updated: number;
  skipped: number;
  failed: number;
  calls: number;
  cancelled: boolean;
  errors: string[];
}

export interface AiRemarkProgress {
  phase?: "run";
  done: number;
  total: number;
  generated?: number;
  failed?: number;
  calls?: number;
  skipped?: number;
}

export interface UrlInfo {
  title: string;
  icon: string | null;
  url: string;
}

export interface AppEntry {
  name: string;
  appId: string;
  kind: string;
}

export interface ScanStarted {
  sourceId: number;
}

export interface ScanProgress {
  sourceId: number;
  found: number;
}

export interface ScanFinished {
  sourceId: number;
  count: number;
}

export interface ScanFailed {
  sourceId: number;
  message: string;
}
