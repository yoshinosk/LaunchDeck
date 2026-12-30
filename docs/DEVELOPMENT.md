# LaunchDeck 开发文档

面向开发者的内部说明：模块职责、数据库结构、前后端接口、AI 流水线和历史验证记录。产品功能和使用方式见根目录 [README](../README.md)。

## 架构概览

LaunchDeck 由两层组成：

- **前端**：Vue 3 + TypeScript + Vite，运行在 Tauri 的 WebView2 里，负责所有界面、交互和状态。
- **后端**：Rust + Tauri 2，负责扫描、数据库、图标提取、启动、快捷键、托盘、窗口和 AI 请求。

前端通过 `invoke` 调用 Rust command，后端通过事件推送扫描进度、AI 进度和库变化。数据落在本机 SQLite，不使用远程服务（AI 请求除外）。

### Rust 模块职责

| 文件 | 职责 |
| --- | --- |
| `db.rs` | SQLite schema、迁移、分类 / 项目 / 扫描源 / 设置 / 搜索历史 / AI 计划与缓存读写、导入导出 |
| `ai.rs` | OpenAI 兼容 Chat Completions 客户端、分类和备注提示词、计划生成、应用、撤销、缓存与重试 |
| `registry_apps.rs` | 注册表 `App Paths` / `Uninstall` 主进程白名单，内置「已安装程序」推断 |
| `scanner.rs` | 文件夹递归扫描、主进程筛选、开始菜单扫描、Appx 扫描、PE 版本资源命名 |
| `platform.rs` | ShellExecute 启动、Shell 图标提取、文件 / 文件夹 / 图标 / 背景选择、网址标题与 favicon、开机启动（启动项带 `--autostart`，开机自启只驻留托盘、不弹主界面） |
| `icons.rs` | 图标提取缓存（PNG 文件 + 数据库字段） |
| `watcher.rs` | `notify` 文件夹监听，变化后发出 `library-dirty` |
| `pinyin.rs` | 中文全拼、首字母和多音字变体别名生成 |
| `commands.rs` | Tauri command 实现、扫描调度、启动与批量操作 |
| `models.rs` | 数据模型、默认设置 |
| `state.rs` | `AppState`：数据库连接、扫描状态、AI 任务状态 |
| `window_menu.rs` | 无边框窗口的 `Alt+Space` 系统菜单拦截与快捷键录制补发 |
| `lib.rs` | 应用初始化、托盘、全局快捷键、窗口事件、command 注册 |

### 前端模块

| 目录 | 职责 |
| --- | --- |
| `src/api/` | `invoke` 封装、事件订阅、TypeScript 类型 |
| `src/components/` | 标题栏、侧栏、卡片、列表、虚拟集合、右键菜单、各类对话框、快速搜索 |
| `src/composables/` | 图标懒加载队列、项目拖拽排序 |
| `src/data/` | Emoji 分类图标库、内置 SVG 线性图标 |
| `src/store/` | 响应式全局状态、分类 / 项目操作、Toast |
| `src/styles/` | 设计令牌与全局样式 |
| `src/utils/` | 路径、大小、相对时间格式化 |

## 数据库

- 位置：`%APPDATA%\com.launchdeck.desktop\library.db`
- 图标缓存：同目录 `icons\*.png`
- 当前版本：`PRAGMA user_version = 7`

### 表结构

| 表 | 内容 |
| --- | --- |
| `categories` | 分类树、类型、显示设置 JSON、快捷键、排序 |
| `items` | 项目、所属分类、扫描源、类型、目标、参数、图标、收藏、启动统计、排序、搜索别名；`origin_item_id` 记录同一程序多分类副本的规范记录，`ai_classified_at` / `ai_confidence` / `ai_category_id` 记录 AI 分类结果 |
| `sources` | 扫描源目录、启用状态、关联分类 |
| `settings` | `key='app'` 的应用设置 JSON；AI API Key 以明文保存在本机，导出时清空 |
| `search_history` | 快速搜索成功启动后的关键词，最多保留最近 20 条 |
| `ai_runs` | AI 分类计划、应用结果和撤销数据；计划先落库，应用和撤销都以事务执行 |
| `ai_cache` | 按「项目类型 + 目标 + 分类版本」缓存分类结果，分类体系变化后失效 |
| `ai_rejections` | 用户把 AI 副本移出某分类后记录拒绝，后续计划和规则会跳过该分类 |
| `ai_feedback` | 记录 AI 分类的接受行为，用于后续统计和学习 |
| `tools` | 第一版遗留表，只读保留，不参与界面查询 |

### 迁移

- **v5**：首次以新版本打开旧库时，在数据库目录生成 `library.db.backup-v5-<时间戳>.db`，清理「同一分类内的同一程序重复记录」，并把同一程序在所有分类中的备注统一为同一条（优先使用出现次数多、较短的备注）。跨分类记录保留。
- **v7**：生成 `library.db.backup-v7-<时间戳>.db`，为 `items` 增加 AI 分类字段，按「项目类型 + 小写目标」回填 `origin_item_id`，并创建 `ai_runs` / `ai_cache` / `ai_rejections` / `ai_feedback` 四张表。
- 迁移只补字段和归并来源，不删除已有分类或项目。

旧版 DawnLauncher 数据不会迁移。本项目与 DawnLauncher 完全独立，不读取旧版数据，也不修改旧项目文件；分类 Emoji 图标库与其同源。

## 前后端事件与命令

### Rust → 前端事件

- `scan-started` / `scan-progress` / `scan-finished` / `scan-failed`
- `library-changed`：分类、项目或扫描结果变化后通知刷新
- `library-dirty`：文件监听触发，前端防抖后调用 `rescan_source`
- `ai-classify-progress`：AI 分类计划 / 应用进度，`phase` 区分 `plan` 和 `apply`，带规则、缓存、AI 调用和失败计数
- `ai-remark-progress`：AI 批量备注进度，带已完成 / 总数、成功、失败、调用次数和跳过数
- `activate-category`：全局分类快捷键触发，主窗口切换到对应分类
- `shortcut-captured`：快捷键录制期间补发被 WebView2 吞掉的组合键
- `quick-search-shown`：快速搜索窗口显示后通知页面重置状态

### 前端 → Rust 命令

`list_sources`、`list_categories`、`create_category`、`update_category`、`update_category_data`、`move_category`、`delete_category`、`clear_normal_categories`、`list_items`、`count_unique_items`、`get_item`、`add_item`、`update_item`、`delete_item`、`move_item`、`delete_items`、`move_items`、`find_duplicates`、`count_invalid_items`、`cleanup_invalid_items`、`pick_folder`、`pick_file`、`pick_files`、`pick_icon`、`pick_background`、`add_source`、`remove_source`、`rescan_source`、`scan_all`、`launch_item`、`reveal_item`、`open_source_folder`、`record_search`、`list_recent_searches`、`clear_search_history`、`open_quick_search`、`open_main_window`、`toggle_favorite`、`get_item_icon`、`fetch_url_info`、`list_start_apps`、`scan_start_menu`、`scan_appx`、`get_settings`、`save_settings`、`set_shortcut_capture`、`export_data`、`import_data`、`copy_item_to_category`、`ai_test_connection`、`ai_list_models`、`ai_generate_remark`、`ai_remark_run`、`ai_suggest_category`、`ai_classify_all`、`ai_classify_plan`、`ai_classify_apply`、`ai_classify_undo`、`ai_classify_cancel`、`ai_latest_applied_run`。

## AI 流水线

### 配置与服务商

- 请求格式：`POST {API 地址}/chat/completions`，模型列表走 `GET {API 地址}/models`。
- 内置服务商预设：CommandCode、OpenCode Go（订阅）、OpenCode Zen（按量）、OpenRouter、DeepSeek、Kimi、MiniMax、小米 MiMo、自定义。
- OpenCode Go 与 Zen 使用不同 Base URL；客户端会自动补齐 `x-opencode-client`、`x-opencode-session`、`x-opencode-project`、`x-opencode-request` 请求头。
- 分类和备注可以分别指定模型，留空沿用默认模型。分类请求使用 0 温度，备注使用低温度。
- 默认超时 90 秒，可在设置里调整。

### 分类计划

1. 按「项目类型 + 目标」把同一程序的多份分类副本归并成产品族，只判断一次。
2. 先跑本地关键词规则，再查 `ai_cache`；只有需要模型判断的项才进入 AI 批次。
3. 英文关键词按词边界匹配，避免子串误判；多个关键词命中时按更长的关键词决定归属。
4. 每批 20 条；整批失败自动拆半重试；模型漏项或单条报错合并成一次补问；429 只做退避重试，不拆批放大请求。
5. 计划落库为 `ai_runs`，带置信度、理由、备选分类、目标分类、备注和来源（rule / cache / ai）。
6. 预览阶段可以逐项修改，也可「只选高置信度」或全量应用。低置信度、模型不确定、被拒绝过的分类默认转为待复核。
7. 新分类名 2–12 个字，重名并入已有普通分类；受「单次最多新建分类」上限约束，超出部分转为待复核。
8. 应用在事务中执行：在普通分类里复制项目、补共享备注、创建新分类，并记录撤销数据。
9. 撤销会删除本次创建的 AI 副本和空的新分类，把共享备注恢复到应用前的值；已经被用户移到其他分类的副本会保留。
10. 取消计划时，已经返回的结果保留，未完成项不会记为失败；成功结果进入缓存，供下次增量运行复用。

### 增量与全量

- 增量模式跳过「已由 AI 分类且置信度足够」的程序，以及已放进具名普通分类并写过备注的手动整理项；只停在「未分类」且有备注的工具仍会参与。
- 全量模式忽略上述跳过条件，也不继承上一次「重试失败项」的筛选参数。
- 清空普通分类会删除普通分类并把项目移到「未分类」，保留磁盘文件、关联文件夹、聚合分类和内置分类；清理后自动切到全量模式。

### 批量备注

- 按「项目类型 + 目标」归并副本，每批 20 条并发请求，失败拆批重试。
- 备注写入共享备注，同一程序的所有分类副本同步更新。
- 内置「已安装程序」记录不能单独编辑，但允许写入共享备注：优先通过普通分类副本写入，只有内置记录时直接写它。
- 增量模式只补没有备注的项目；全量模式覆盖已有备注且不提供撤销，开始前会提示。

### 路径隐私

发请求前按设置裁剪路径：`full` 完整路径、`redacted` 仅末两级、`name` 仅文件名。API Key 明文保存在本机数据库，导出时清空。

## 扫描与数据安全

- 递归收集 `.exe`、`.lnk`、`.bat`、`.cmd`、`.com`、`.ps1`。
- 优先使用注册表主进程信息；`unins*`、`Uninstall`、`setup`、`Update`、`CrashPad`、`fcp`、`FcHash`、JRE / JBR 工具等会被过滤。
- 文件夹扫描和已安装程序扫描都会排除没有内嵌图标资源（`RT_GROUP_ICON`）的 `.exe`，视为命令行工具，不进入启动列表。
- 内置「已安装程序」同时收录注册表主进程和 `Get-StartApps` 里 `kind=appx` 的应用；Appx 以 AUMID 为目标，图标按 `shell:AppsFolder\AUMID` 解析。
- 便携软件按应用目录根层主入口或名称最匹配的深层入口选取，避免收录整个运行时目录。
- 扫描跳过 `.` 开头目录、`$RECYCLE.BIN`、`System Volume Information`、`Windows`、`WinSxS`、`node_modules`、`Recovery`、JRE / JBR / runtime / mingw / lib / share 等目录。
- 自动扫描源只有在完整扫描成功时才清理本次未见到的旧记录；根目录暂时不可访问时保留原记录。
- 全局视图（所有工具 / 收藏 / 最近使用 / 快速搜索）按「项目类型 + 目标」去重，优先保留可编辑、分类更具体的普通分类记录。

## 搜索实现

- 中文名称生成全拼、首字母和多音字变体；英文生成紧凑写法、词首缩写、公司名和目录名。
- 用户自定义别名用空格或逗号分隔，精确命中时优先展示。
- 搜索按空格分词，每个词都必须命中名称、路径、备注、拼音或别名。
- 快速搜索空状态展示最近使用 / 最常用和搜索历史；启动成功后写入 `search_history`。
- 智能排序综合匹配质量、收藏、启动次数和最近使用时间；快速搜索默认使用智能排序，分类视图可单独设置。

## 图标

- 分类图标支持内置 SVG 线性图标（28 个语义 + 通用兜底）、DawnLauncher 同源 Emoji 库（1,628 个去重图标）和自定义图片。
- AI / 预设自动图标使用内置 SVG（以 data URL 存入分类 `data.icon`），不依赖系统 Emoji 字体。
- 启动时会补齐缺失或旧版 `📦` 兜底图标，但不会覆盖用户自定义 Emoji / 图片。
- 项目图标通过 Windows Shell 提取，缓存为 PNG，并按需加载（4 个并发）。

## 窗口与快捷键

- 主窗口无边框自绘标题栏，默认 1360 × 860，最小 1080 × 700。
- 快速搜索是独立的无边框置顶窗口，默认 `Ctrl+Alt+Space`，失焦隐藏。
- 录制快捷键时先注销所有全局热键，避免按下当前组合直接触发功能；同时临时注册 `Alt+Space` 作为探针，配合 `window_menu` 的 WndProc 拦截，让 WebView2 吞掉的 `Alt+Space` 也能被录入。
- 全局快捷键注册失败会返回给设置页展示，不再只写日志。
- 托盘菜单包含「打开主界面」「快速搜索」「退出」，左键单击托盘图标显示主窗口。

## 测试与验证记录

最近一次记录（2026-11-20，开发机）：

- `cargo check --all-targets` 通过，无警告。
- `cargo build` 与 `cargo build --release` 通过，release 产物为 `src-tauri/target/release/launchdeck.exe`。
- `npm run tauri build -- --no-bundle` 通过，前端资源已内嵌到 release。
- `npm run build`（`vue-tsc --noEmit` + Vite）通过。
- `cargo test --lib` 通过（30 passed，0 failed，1 ignored）。
- 已实际启动 release 检查：窗口正常加载，启动扫描无报错，`Ctrl+Alt+Space` 已注册。
- 真实数据库副本迁移到 v7 验证通过（201 条记录 / 105 个程序归并）。
- 网格和列表均已接入窗口化渲染；分类图标选择器已接入 Emoji 库与 SVG 线性图标；AI 分类选项、预设分类组、清空普通分类均已接入。
- NSIS 安装包尚未实际打包；首次打包会额外下载 NSIS / WiX 工具。

## 开发约定

- 前端不引入 UI 组件库，样式使用设计令牌 + scoped CSS。
- 分类图标以文本或 data URL 保存，不产生额外图片缓存。
- AI 批量操作必须先生成计划、确认后应用，并保留撤销数据。
- 自动扫描清理必须以完整扫描成功为前提。
- 数据库迁移必须先备份，再修改结构。
