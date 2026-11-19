use crate::models::{AppSettings, CATEGORY_NORMAL, ITEM_FILE};
use crate::platform::describe_tool;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Notify;

/// 批量分类的输出预算：每条工具约 90 token，够写 id/分类/置信度/简短理由。
/// 上限过高会让模型更啰嗦（输出越长越慢），过低会截断，所以按条数动态计算。
const CLASSIFY_MAX_TOKENS_BASE: u32 = 800;
const CLASSIFY_MAX_TOKENS_PER_ITEM: u32 = 90;
const CLASSIFY_MAX_TOKENS_CAP: u32 = 6000;

/// 批量备注的输出预算：每条只写 id 和一句备注，约 40 token 足够。
const REMARK_MAX_TOKENS_BASE: u32 = 600;
const REMARK_MAX_TOKENS_PER_ITEM: u32 = 40;
const REMARK_MAX_TOKENS_CAP: u32 = 4000;
pub const AI_TRUNCATED: &str = "AI_OUTPUT_TRUNCATED";

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
/// 记录不支持 response_format 的服务商（base_url#model），避免每次请求都先撞一次 400。
static JSON_MODE_UNSUPPORTED: OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    OnceLock::new();

fn http_client() -> Result<&'static reqwest::Client, String> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client);
    }
    let client = reqwest::Client::builder()
        .user_agent(concat!("LaunchDeck/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| format!("初始化 AI 客户端失败：{error}"))?;
    Ok(HTTP_CLIENT.get_or_init(|| client))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiConfigInput {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout_secs: i64,
}

impl Default for AiConfigInput {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            api_key: String::new(),
            model: String::new(),
            timeout_secs: 90,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    pub timeout_secs: i64,
    pub session_id: String,
}

fn normalize_api_key(raw: &str) -> String {
    let mut key = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if let Some(stripped) = key
        .strip_prefix("Bearer ")
        .or_else(|| key.strip_prefix("bearer "))
    {
        key = stripped.trim();
    }
    key.to_string()
}

fn normalize_model_for_base(base_url: &str, model: &str) -> String {
    let model = model.trim();
    if base_url.contains("opencode.ai") {
        if let Some(stripped) = model
            .strip_prefix("opencode-go/")
            .or_else(|| model.strip_prefix("opencode/"))
        {
            return stripped.trim().to_string();
        }
    }
    model.to_string()
}

impl AiConfig {
    pub fn from_settings(settings: &AppSettings) -> Result<Self, String> {
        if !settings.ai_enabled {
            return Err("AI 功能未启用，请先在设置中开启".to_string());
        }
        let base_url = settings.ai_base_url.trim().trim_end_matches('/').to_string();
        let raw_model = settings.ai_model.trim().to_string();
        if base_url.is_empty() {
            return Err("请先在设置中填写 AI 接口地址".to_string());
        }
        if raw_model.is_empty() {
            return Err("请先在设置中填写 AI 模型".to_string());
        }
        Ok(Self {
            api_key: normalize_api_key(&settings.ai_api_key),
            model: normalize_model_for_base(&base_url, &raw_model),
            base_url,
            timeout_secs: settings.ai_timeout_secs.clamp(10, 180),
            session_id: opencode_timestamp_id("ses_"),
        })
    }

    /// 分类和备注可以使用不同模型；为空时回退到全局 AI 模型。
    pub fn from_settings_for(settings: &AppSettings, task: &str) -> Result<Self, String> {
        if !settings.ai_enabled {
            return Err("AI 功能未启用，请先在设置中开启".to_string());
        }
        let base_url = settings.ai_base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Err("请先在设置中填写 AI 接口地址".to_string());
        }
        let preferred = match task {
            "classify" => settings.ai_classify_model.trim(),
            "remark" => settings.ai_remark_model.trim(),
            _ => "",
        };
        let raw_model = if preferred.is_empty() {
            settings.ai_model.trim()
        } else {
            preferred
        };
        if raw_model.is_empty() {
            return Err("请先在设置中填写 AI 模型".to_string());
        }
        Ok(Self {
            api_key: normalize_api_key(&settings.ai_api_key),
            model: normalize_model_for_base(&base_url, raw_model),
            base_url,
            timeout_secs: settings.ai_timeout_secs.clamp(10, 180),
            session_id: opencode_timestamp_id("ses_"),
        })
    }

    pub fn from_input(input: AiConfigInput) -> Result<Self, String> {
        let base_url = input.base_url.trim().trim_end_matches('/').to_string();
        let raw_model = input.model.trim().to_string();
        if base_url.is_empty() {
            return Err("请填写 AI 接口地址".to_string());
        }
        if raw_model.is_empty() {
            return Err("请填写 AI 模型".to_string());
        }
        Ok(Self {
            api_key: normalize_api_key(&input.api_key),
            model: normalize_model_for_base(&base_url, &raw_model),
            base_url,
            timeout_secs: input.timeout_secs.clamp(10, 180),
            session_id: opencode_timestamp_id("ses_"),
        })
    }

    pub fn from_connection_input(input: AiConfigInput) -> Result<Self, String> {
        let base_url = input.base_url.trim().trim_end_matches('/').to_string();
        if base_url.is_empty() {
            return Err("请填写 AI 接口地址".to_string());
        }
        Ok(Self {
            api_key: normalize_api_key(&input.api_key),
            model: normalize_model_for_base(&base_url, &input.model),
            base_url,
            timeout_secs: input.timeout_secs.clamp(10, 180),
            session_id: opencode_timestamp_id("ses_"),
        })
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AiItemContext {
    pub name: String,
    pub target: String,
    pub item_type: i64,
    pub remark: String,
    pub company: String,
    pub product_name: String,
    pub file_version: String,
    pub category_id: i64,
    pub existing_categories: Vec<String>,
    pub keywords: String,
    pub parent_dir: String,
    pub source_kind: String,
    pub open_count: i64,
    pub favorite: bool,
    pub needs_remark: bool,
    pub product_family: String,
    pub family_categories: Vec<String>,
}

/// 交给模型的分类信息。除了 id/名称，还带代表项目和数量，帮助区分近义分类。
#[derive(Debug, Clone, Default)]
pub struct AiCategoryPrompt {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub category_type: i64,
    pub item_count: i64,
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiCategorySuggestion {
    /// 0 表示需要按 `category_name` 新建分类；-1 表示不确定。
    pub category_id: i64,
    pub category_name: String,
    pub reason: String,
    pub confidence: f64,
    pub alternatives: Vec<String>,
    pub uncertain: bool,
    /// 批量计划里可携带备注；单项建议通常为空。
    pub remark: String,
}

#[derive(Debug, Clone, Default)]
pub struct AiBatchSuggestion {
    pub id: i64,
    /// 0 表示新建；-1 表示不确定。
    pub category_id: i64,
    pub category_name: String,
    pub remark: String,
    pub reason: String,
    pub confidence: f64,
    pub alternatives: Vec<String>,
    pub uncertain: bool,
}

#[derive(Debug, Clone, Default)]
pub struct BatchClassification {
    pub suggestions: Vec<AiBatchSuggestion>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
struct ChatReply {
    content: String,
    finish_reason: String,
    /// 保留原始 usage，便于以后做调用成本统计。
    #[allow(dead_code)]
    usage: Value,
}

const OPENCODE_BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn opencode_base_root(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if !base.contains("opencode.ai") {
        return base.to_string();
    }
    if base.ends_with("/inference/go") {
        return format!("{base}/openai/v1");
    }
    if base.ends_with("/inference") {
        return format!("{base}/openai/v1");
    }
    if base.ends_with("/inference/go/openai") || base.ends_with("/inference/openai") {
        return format!("{base}/v1");
    }
    base.to_string()
}

fn chat_endpoint(base_url: &str) -> String {
    let base = opencode_base_root(base_url);
    if base.ends_with("/chat/completions") {
        base
    } else {
        format!("{base}/chat/completions")
    }
}

fn models_endpoint(base_url: &str) -> String {
    let base = opencode_base_root(base_url);
    if let Some(prefix) = base.strip_suffix("/chat/completions") {
        format!("{prefix}/models")
    } else {
        format!("{base}/models")
    }
}

fn opencode_timestamp_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let millis = nanos / 1_000_000;
    let hex = format!("{:012x}", millis & 0xFFFF_FFFF_FFFF);
    let mut state = nanos ^ 0x9E37_79B9_7F4A_7C15;
    let mut suffix = String::with_capacity(14);
    for _ in 0..14 {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        suffix.push(OPENCODE_BASE62[(state % 62) as usize] as char);
    }
    format!("{prefix}{hex}{suffix}")
}

fn opencode_session_id(config: &AiConfig) -> &str {
    &config.session_id
}

fn opencode_request_id() -> String {
    opencode_timestamp_id("msg_")
}

fn apply_common_headers(
    request: reqwest::RequestBuilder,
    config: &AiConfig,
) -> reqwest::RequestBuilder {
    let mut request = request;
    if !config.api_key.is_empty() {
        request = request.bearer_auth(&config.api_key);
    }
    if config.base_url.contains("opencode.ai") {
        let session = opencode_session_id(config);
        request = request
            .header("x-opencode-client", "launchdeck")
            .header("x-opencode-project", "global")
            .header("x-opencode-session", session)
            .header("x-opencode-session-id", session)
            .header("x-session-affinity", session)
            .header("x-session-id", session)
            .header("x-opencode-request", opencode_request_id());
    }
    request
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn snippet(text: &str, limit: usize) -> String {
    let cleaned = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&cleaned, limit)
}

/// 去掉 `<think>` / `<thinking>` / `<analysis>` / `<reasoning>` 等思考块。
/// 旧实现只匹配 `</think>`，遇到 `</thinking>` 会整段保留，导致 JSON 解析失败。
fn strip_thinking(text: &str) -> String {
    let mut value = text.to_string();
    for tag in ["thinking", "think", "analysis", "reasoning"] {
        loop {
            let Some(start) = value.find(&format!("<{tag}")) else {
                break;
            };
            let Some(tag_end) = value[start..].find('>').map(|index| start + index + 1) else {
                break;
            };
            let close = format!("</{tag}>");
            let Some(close_start) = value[tag_end..].find(&close).map(|index| tag_end + index) else {
                // 没有闭合标签时，去掉开标签，保留后面可能存在的正文。
                value.replace_range(start..tag_end, "");
                continue;
            };
            value.replace_range(start..close_start + close.len(), "");
        }
    }
    value.trim().to_string()
}

fn extract_content(response: &Value) -> (String, bool, String) {
    let choice = response
        .get("choices")
        .and_then(|value| value.as_array())
        .and_then(|choices| choices.first());
    let Some(choice) = choice else {
        return (String::new(), false, String::new());
    };
    let finish_reason = choice
        .get("finish_reason")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let message = choice.get("message");
    let Some(message) = message else {
        return (String::new(), false, finish_reason);
    };
    let content = match message.get("content") {
        Some(Value::String(text)) => strip_thinking(text),
        Some(Value::Array(parts)) => strip_thinking(
            &parts
                .iter()
                .filter_map(|part| part.get("text").and_then(|text| text.as_str()))
                .collect::<Vec<_>>()
                .join(""),
        ),
        _ => String::new(),
    };
    let content = content.trim().to_string();
    let reasoning = message
        .get("reasoning_content")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    (content, !reasoning.is_empty(), finish_reason)
}

async fn sleep_or_cancel(seconds: u64, cancel: Option<&Notify>) {
    let sleep = tokio::time::sleep(Duration::from_secs(seconds.max(1)));
    tokio::pin!(sleep);
    if let Some(cancel) = cancel {
        tokio::select! {
            _ = sleep => {}
            _ = cancel.notified() => {}
        }
    } else {
        sleep.await;
    }
}

fn retry_after_seconds(response: &reqwest::Response) -> Option<u64> {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|value| value.min(30))
}

async fn chat_inner(
    config: &AiConfig,
    messages: Vec<Value>,
    max_tokens: u32,
    temperature: f32,
    json_mode: bool,
    cancel: Option<&Notify>,
) -> Result<ChatReply, String> {
    let client = http_client()?;
    let mut last_error = String::new();

    for attempt in 0..3u32 {
        let mut body = json!({
            "model": config.model,
            "messages": messages,
            "max_tokens": max_tokens.max(64),
            "temperature": temperature,
            "stream": false,
        });
        if json_mode {
            body["response_format"] = json!({"type": "json_object"});
        }

        let request = apply_common_headers(
            client
                .post(chat_endpoint(&config.base_url))
                .timeout(Duration::from_secs(config.timeout_secs.clamp(10, 180) as u64))
                .json(&body),
            config,
        );

        let response = if let Some(cancel) = cancel {
            tokio::select! {
                result = request.send() => result,
                _ = cancel.notified() => return Err("已取消".to_string()),
            }
        } else {
            request.send().await
        };

        let response = match response {
            Ok(response) => response,
            Err(error) => {
                last_error = format!("请求 AI 接口失败：{error}");
                if attempt < 2 {
                    sleep_or_cancel(1u64 << attempt, cancel).await;
                    continue;
                }
                break;
            }
        };

        let status = response.status();
        let retry_after = retry_after_seconds(&response);
        let body_text = response
            .text()
            .await
            .map_err(|error| format!("读取 AI 响应失败：{error}"))?;

        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(format!(
                "AI 接口鉴权失败（401）。请确认服务商、接口地址和 API Key 属于同一家，Key 没有多余空格。响应：{}",
                snippet(&body_text, 300)
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            last_error = format!(
                "AI 接口限流（429）。OpenCode 用户请确认 Key 与套餐、Base URL 匹配；其它服务商请降低频率或检查余额。响应：{}",
                snippet(&body_text, 300)
            );
            if attempt < 2 {
                sleep_or_cancel(retry_after.unwrap_or(2u64.pow(attempt)), cancel).await;
                continue;
            }
            break;
        }
        if status.is_server_error() {
            last_error = format!("AI 接口返回 {status}：{}", snippet(&body_text, 300));
            if attempt < 2 {
                sleep_or_cancel(retry_after.unwrap_or(2u64.pow(attempt)), cancel).await;
                continue;
            }
            break;
        }
        if !status.is_success() {
            return Err(format!(
                "AI 接口返回 {status}：{}",
                snippet(&body_text, 300)
            ));
        }

        let value: Value = match serde_json::from_str(&body_text) {
            Ok(value) => value,
            Err(error) => {
                last_error = format!("AI 响应不是合法 JSON：{error}");
                break;
            }
        };
        let (content, has_reasoning, finish_reason) = extract_content(&value);
        if content.is_empty() {
            if has_reasoning {
                return Err(
                    "模型只返回了思考过程，没有最终文本。请换用非推理模型（例如 deepseek-chat）后重试。"
                        .to_string(),
                );
            }
            return Err("AI 接口没有返回文本内容".to_string());
        }
        return Ok(ChatReply {
            content,
            finish_reason,
            usage: value.get("usage").cloned().unwrap_or(Value::Null),
        });
    }

    Err(if last_error.is_empty() {
        "AI 请求失败".to_string()
    } else {
        last_error
    })
}

async fn chat(
    config: &AiConfig,
    messages: Vec<Value>,
    max_tokens: u32,
    temperature: f32,
    cancel: Option<&Notify>,
) -> Result<ChatReply, String> {
    chat_inner(config, messages, max_tokens, temperature, false, cancel).await
}

async fn chat_json(
    config: &AiConfig,
    messages: Vec<Value>,
    max_tokens: u32,
    temperature: f32,
    cancel: Option<&Notify>,
) -> Result<ChatReply, String> {
    if json_mode_known_unsupported(config) {
        return chat_inner(config, messages, max_tokens, temperature, false, cancel).await;
    }
    match chat_inner(config, messages.clone(), max_tokens, temperature, true, cancel).await {
        Ok(reply) => Ok(reply),
        // 有些 OpenAI 兼容服务不支持 response_format，去掉该字段再试一次。
        // 400（参数不支持）和 422（字段不可用）都覆盖；记住该服务商不支持，
        // 后续请求直接跳过第一次尝试，避免每次翻倍耗时。
        Err(error)
            if error.starts_with("AI 接口返回 400")
                || error.starts_with("AI 接口返回 422") =>
        {
            mark_json_mode_unsupported(config);
            chat_inner(config, messages, max_tokens, temperature, false, cancel).await
        }
        Err(error) => Err(error),
    }
}

fn json_mode_key(config: &AiConfig) -> String {
    format!("{}#{}", config.base_url, config.model)
}

fn json_mode_known_unsupported(config: &AiConfig) -> bool {
    JSON_MODE_UNSUPPORTED
        .get()
        .and_then(|set| set.lock().ok().map(|set| set.contains(&json_mode_key(config))))
        .unwrap_or(false)
}

fn mark_json_mode_unsupported(config: &AiConfig) {
    let set = JSON_MODE_UNSUPPORTED
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    if let Ok(mut set) = set.lock() {
        set.insert(json_mode_key(config));
    }
}

pub async fn test_connection(config: &AiConfig) -> Result<String, String> {
    let messages = vec![
        json!({"role": "system", "content": "你是连接测试助手，只回复 OK。"}),
        json!({"role": "user", "content": "请回复 OK"}),
    ];
    chat(config, messages, 800, 0.2, None)
        .await
        .map(|reply| reply.content)
}

pub async fn list_models(config: &AiConfig) -> Result<Vec<String>, String> {
    let client = http_client()?;
    let request = apply_common_headers(client.get(models_endpoint(&config.base_url)), config);
    let response = request
        .send()
        .await
        .map_err(|error| format!("请求模型列表失败：{error}"))?;
    let status = response.status();
    let body_text = response
        .text()
        .await
        .map_err(|error| format!("读取模型列表失败：{error}"))?;

    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(format!(
            "API Key 被拒绝（401）。请确认服务商、接口地址和 Key 属于同一家，Key 没有多余空格；OpenCode 等服务商的模型列表需要有效 Key。响应：{}",
            snippet(&body_text, 300)
        ));
    }
    if status == reqwest::StatusCode::FORBIDDEN {
        return Err(format!(
            "当前 Key 没有获取模型列表的权限（403），请检查套餐、权限或模型访问设置。响应：{}",
            snippet(&body_text, 300)
        ));
    }
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(format!(
            "获取模型列表被限流（429）。请稍后重试或检查账号额度。响应：{}",
            snippet(&body_text, 300)
        ));
    }
    if !status.is_success() {
        return Err(format!(
            "获取模型列表失败（{status}）：{}",
            snippet(&body_text, 300)
        ));
    }

    let value: Value =
        serde_json::from_str(&body_text).map_err(|error| format!("模型列表不是合法 JSON：{error}"))?;
    let array = value
        .get("data")
        .and_then(|value| value.as_array())
        .or_else(|| value.get("models").and_then(|value| value.as_array()))
        .or_else(|| value.as_array());
    let Some(array) = array else {
        return Err("接口没有返回模型列表".to_string());
    };

    let mut models = Vec::new();
    for item in array.iter().take(500) {
        let id = item
            .as_str()
            .map(str::to_string)
            .or_else(|| item.get("id").and_then(|value| value.as_str()).map(str::to_string))
            .or_else(|| {
                item.get("name")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            });
        if let Some(id) = id {
            let id = id.trim();
            if !id.is_empty() {
                models.push(id.to_string());
            }
        }
    }
    models.sort_by_key(|id| id.to_lowercase());
    models.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if models.is_empty() {
        return Err("接口没有返回可用模型".to_string());
    }
    Ok(models)
}

/// 按隐私设置裁剪路径：full 保留完整路径（只替换用户目录），redacted 只留末两级，
/// name 只留文件名。默认 full，保持既有分类质量。
pub fn redact_path(path: &str, mode: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if mode == "name" {
        return trimmed
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(trimmed)
            .to_string();
    }
    if mode == "redacted" {
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            let without_scheme = trimmed
                .trim_start_matches("https://")
                .trim_start_matches("http://");
            let parts = without_scheme
                .split('/')
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>();
            return parts
                .iter()
                .rev()
                .take(2)
                .rev()
                .copied()
                .collect::<Vec<_>>()
                .join("/");
        }
        let parts = trimmed
            .split(['\\', '/'])
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        if parts.len() <= 2 {
            return parts.join("\\");
        }
        return format!("…\\{}", parts[parts.len() - 2..].join("\\"));
    }
    let mut value = trimmed.to_string();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.is_empty() {
            value = value.replace(&profile, "%USERPROFILE%");
            value = value.replace(&profile.replace('\\', "/"), "%USERPROFILE%");
        }
    }
    value
}

fn item_type_label(item_type: i64) -> &'static str {
    match item_type {
        0 => "程序/文件",
        1 => "文件夹",
        2 => "网址",
        3 => "系统命令",
        4 => "开始菜单应用",
        5 => "组合启动",
        6 => "应用商店应用",
        _ => "其他",
    }
}

fn describe_context(context: &AiItemContext) -> AiItemContext {
    let mut enriched = context.clone();
    if enriched.item_type == ITEM_FILE {
        let path = Path::new(&enriched.target);
        if path.is_file()
            && (enriched.company.trim().is_empty()
                || enriched.product_name.trim().is_empty()
                || enriched.file_version.trim().is_empty())
        {
            let stem = path
                .file_stem()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = path
                .extension()
                .map(|value| value.to_string_lossy().to_string())
                .unwrap_or_default();
            let description = describe_tool(&enriched.target, &stem, &ext);
            if enriched.company.trim().is_empty() {
                enriched.company = description.company;
            }
            if enriched.product_name.trim().is_empty() {
                enriched.product_name = description.product_name;
            }
            if enriched.file_version.trim().is_empty() {
                enriched.file_version = description.file_version;
            }
            if enriched.name.trim().is_empty() {
                enriched.name = description.name;
            }
        }
    }
    if enriched.parent_dir.trim().is_empty() && enriched.item_type == ITEM_FILE {
        enriched.parent_dir = Path::new(&enriched.target)
            .parent()
            .and_then(|path| path.file_name())
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
    }
    enriched
}

fn clean_remark(text: &str) -> String {
    let first = text.lines().next().unwrap_or("").trim();
    let mut value = first
        .trim_matches(|ch| matches!(ch, '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」'))
        .trim()
        .to_string();
    for prefix in ["备注：", "备注:", "工具备注：", "工具备注:"] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.trim().to_string();
        }
    }
    truncate_chars(&value, 40)
}

fn clean_brief_remark(text: &str) -> String {
    let mut value = clean_remark(text);
    for prefix in ["备注：", "备注:", "工具备注：", "工具备注:"] {
        if let Some(stripped) = value.strip_prefix(prefix) {
            value = stripped.trim().to_string();
        }
    }
    // 句末标点不带入备注，避免出现「代码编辑器。」这样的小尾巴。
    value = value
        .trim_end_matches(|ch| matches!(ch, '。' | '，' | '、' | '；' | ';' | ',' | '.' | '！' | '!' | '？' | '?'))
        .trim_end()
        .to_string();
    truncate_chars(&value, 20)
}

pub async fn generate_remark(
    config: &AiConfig,
    context: &AiItemContext,
    privacy_mode: &str,
    cancel: Option<&Notify>,
) -> Result<String, String> {
    let enriched = describe_context(context);
    let messages = vec![
        json!({
            "role": "system",
            "content": "你是 Windows 工具启动器的备注助手。根据工具信息写一句中文备注，说明它的用途或特点。要求：不超过 20 个汉字，只输出备注本身，不要引号、句号、前缀或解释。信息不足时写“常用工具”。"
        }),
        json!({
            "role": "user",
            "content": format!(
                "请为下面这个工具生成备注：\n{}",
                item_context_text(&enriched, privacy_mode)
            )
        }),
    ];
    let reply = chat(config, messages, 1200, 0.35, cancel).await?;
    let remark = clean_brief_remark(&reply.content);
    if remark.is_empty() {
        return Err("AI 没有生成有效备注".to_string());
    }
    Ok(remark)
}

#[derive(Debug, Clone, Default)]
pub struct AiRemarkSuggestion {
    pub id: i64,
    pub remark: String,
}

#[derive(Debug, Clone, Default)]
pub struct BatchRemarks {
    pub remarks: Vec<AiRemarkSuggestion>,
    pub errors: Vec<String>,
}

fn remark_rules() -> &'static str {
    r#"你是 Windows 工具启动器的批量备注助手。为每个工具写一句中文备注，说明它的用途或特点。

规则：
1. 每个输入 id 必须返回一项，不能遗漏、不能合并。
2. remark 不超过 18 个汉字，只写备注本身：不要引号、句号、前缀「备注：」、分类名或解释。
3. 不要简单重复工具名称；信息不足时写「常用工具」，不确定用途时不要编造。
4. 同一产品的不同版本可以写相同备注。
5. 只输出 JSON，不要解释、不要 markdown 代码块。输出格式：{"items":[{"id":1,"remark":"代码编辑器"}]}"#
}

fn build_remark_prompt(items: &[(i64, AiItemContext)], privacy_mode: &str) -> String {
    let item_values = items
        .iter()
        .map(|(id, context)| {
            let mut value = item_json(&describe_context(context), privacy_mode);
            value["id"] = json!(id);
            value
        })
        .collect::<Vec<_>>();
    format!(
        "待生成备注的工具（{count} 项，每条都要返回结果）：\n{items}\n\n只输出 JSON，格式：{{\"items\":[{{\"id\":1,\"remark\":\"代码编辑器\"}}]}}",
        count = item_values.len(),
        items = serde_json::to_string(&item_values).unwrap_or_else(|_| "[]".to_string())
    )
}

fn parse_batch_remarks(text: &str) -> Result<BatchRemarks, String> {
    let value = parse_json_value(text)?;
    let entries = collect_batch_entries(&value);
    if entries.is_empty() {
        return Err("AI 返回的 JSON 里没有分项备注".to_string());
    }
    let mut remarks = Vec::new();
    let mut errors = Vec::new();
    for (id, entry) in entries {
        let Some(id) = id else {
            errors.push("AI 返回了缺少 id 的分项".to_string());
            continue;
        };
        let remark = entry
            .as_str()
            .map(clean_brief_remark)
            .or_else(|| {
                ["remark", "note", "description", "text"]
                    .iter()
                    .find_map(|key| entry.get(*key).and_then(|value| value.as_str()))
                    .map(clean_brief_remark)
            })
            .unwrap_or_default();
        if remark.is_empty() {
            errors.push(format!("id={id}：AI 没有生成有效备注"));
            continue;
        }
        remarks.push(AiRemarkSuggestion { id, remark });
    }
    Ok(BatchRemarks { remarks, errors })
}

fn remark_max_tokens(items: usize) -> u32 {
    (REMARK_MAX_TOKENS_BASE + REMARK_MAX_TOKENS_PER_ITEM * items as u32).min(REMARK_MAX_TOKENS_CAP)
}

/// 批量生成备注：每批一次请求，返回按输入 id 对齐的备注。
pub async fn remark_chunk(
    config: &AiConfig,
    items: &[(i64, AiItemContext)],
    privacy_mode: &str,
    cancel: Option<&Notify>,
) -> Result<BatchRemarks, String> {
    let messages = vec![
        json!({"role": "system", "content": remark_rules()}),
        json!({"role": "user", "content": build_remark_prompt(items, privacy_mode)}),
    ];
    let reply = chat_json(config, messages, remark_max_tokens(items.len()), 0.25, cancel).await?;
    if reply.finish_reason == "length" {
        return Err(AI_TRUNCATED.to_string());
    }
    parse_batch_remarks(&reply.content)
}

fn item_context_text(context: &AiItemContext, privacy_mode: &str) -> String {
    let mut lines = vec![
        format!("名称：{}", context.name.trim()),
        format!("类型：{}", item_type_label(context.item_type)),
        format!("目标：{}", redact_path(context.target.trim(), privacy_mode)),
    ];
    if !context.keywords.trim().is_empty() {
        lines.push(format!(
            "关键词：{}",
            truncate_chars(context.keywords.trim(), 120)
        ));
    }
    if !context.company.trim().is_empty() {
        lines.push(format!("公司：{}", context.company.trim()));
    }
    if !context.product_name.trim().is_empty() {
        lines.push(format!("产品：{}", context.product_name.trim()));
    }
    if !context.file_version.trim().is_empty() {
        lines.push(format!("版本：{}", context.file_version.trim()));
    }
    if !context.parent_dir.trim().is_empty() {
        lines.push(format!(
            "所在目录：{}",
            redact_path(context.parent_dir.trim(), privacy_mode)
        ));
    }
    if !context.remark.trim().is_empty() {
        lines.push(format!("当前备注：{}", context.remark.trim()));
    }
    if !context.existing_categories.is_empty() {
        lines.push(format!(
            "已存在于分类：{}",
            context.existing_categories.join("、")
        ));
    }
    if !context.family_categories.is_empty() {
        lines.push(format!(
            "同产品其他记录分类：{}",
            context.family_categories.join("、")
        ));
    }
    if context.open_count > 0 || context.favorite {
        lines.push(format!(
            "启动次数：{}；收藏：{}",
            context.open_count,
            if context.favorite { "是" } else { "否" }
        ));
    }
    lines.join("\n")
}

pub fn category_name_key(name: &str) -> String {
    name.chars()
        .map(half_width_char)
        .filter(|ch| !ch.is_whitespace())
        .collect::<String>()
        .to_lowercase()
}

fn half_width_char(ch: char) -> char {
    let code = ch as u32;
    if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else if code == 0x3000 {
        ' '
    } else {
        ch
    }
}

/// 模型返回的分类引用：去掉引号、「分类：」前缀和首尾空白。
fn clean_category_ref(raw: &str) -> String {
    let mut name = raw
        .trim()
        .trim_matches(|ch| matches!(ch, '"' | '\'' | '“' | '”' | '‘' | '’' | '「' | '」'))
        .trim();
    for prefix in ["分类：", "分类:", "category：", "category:"] {
        if let Some(stripped) = name.strip_prefix(prefix) {
            name = stripped.trim();
        }
    }
    name.to_string()
}

/// 新分类名清洗：去掉引号/前缀/尾部标点，限制 2-12 个字符，拒绝内置分类名。
/// 前端预设分类输入框同样限制 12 个字，避免 12 字名被悄悄截成 8 字后互相撞名。
pub fn clean_category_name(raw: &str, forbidden: &[String]) -> Option<String> {
    let mut name = raw
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_matches('“')
        .trim_matches('”')
        .trim_matches('「')
        .trim_matches('」')
        .trim();
    for prefix in ["分类：", "分类:", "分类名：", "分类名:", "category:"] {
        if let Some(stripped) = name.strip_prefix(prefix) {
            name = stripped.trim();
        }
    }
    let name = name
        .trim_end_matches(['。', '，', '；', '：', '.', ',', ';', ':'])
        .trim();
    let name: String = name.chars().take(12).collect();
    if name.chars().count() < 2
        || matches!(
            name.as_str(),
            "所有工具" | "收藏" | "最近使用" | "已安装程序" | "未分类"
        )
    {
        return None;
    }
    let key = category_name_key(&name);
    if forbidden
        .iter()
        .any(|existing| category_name_key(existing) == key)
    {
        return None;
    }
    Some(name)
}

fn category_matches_name(category: &AiCategoryPrompt, key: &str) -> bool {
    if category_name_key(&category.name) == key {
        return true;
    }
    if category_name_key(&category.path) == key {
        return true;
    }
    // 模型可能只写末级名字，例如「编程」对应「开发 / 编程」。
    category
        .path
        .rsplit(['/', '\\'])
        .next()
        .map(|leaf| category_name_key(leaf) == key)
        .unwrap_or(false)
}

/// 宽松匹配分类：优先真实 id，其次分类名/路径/末级名。
fn match_category<'a>(
    categories: &'a [AiCategoryPrompt],
    id: Option<i64>,
    name: &str,
) -> Option<&'a AiCategoryPrompt> {
    if let Some(id) = id.filter(|value| *value > 0) {
        if let Some(category) = categories
            .iter()
            .find(|category| category.id == id && category.category_type == CATEGORY_NORMAL)
        {
            return Some(category);
        }
    }
    let key = category_name_key(&clean_category_ref(name));
    if key.is_empty() {
        return None;
    }
    categories.iter().find(|category| {
        category.category_type == CATEGORY_NORMAL && category_matches_name(category, &key)
    })
}

fn category_path(category: &AiCategoryPrompt) -> String {
    if category.path.trim().is_empty() {
        category.name.clone()
    } else {
        category.path.clone()
    }
}

/// 分类清单用纯文本行列出：比整段 JSON 少很多 token，模型也更容易原样复制分类名。
fn category_catalog_text(categories: &[AiCategoryPrompt]) -> String {
    if categories.is_empty() {
        return "（当前没有可用的分类）".to_string();
    }
    categories
        .iter()
        .map(|category| {
            let mut line = format!("- {}", category.name.trim());
            let path = category_path(category);
            let path = path.trim();
            if !path.is_empty() && category_name_key(path) != category_name_key(&category.name) {
                line.push_str(&format!("（{}）", truncate_chars(path, 36)));
            }
            if category.item_count > 0 {
                line.push_str(&format!("｜{} 个工具", category.item_count));
            }
            if !category.samples.is_empty() {
                let samples = category
                    .samples
                    .iter()
                    .take(3)
                    .map(|sample| truncate_chars(sample, 16))
                    .collect::<Vec<_>>()
                    .join("、");
                line.push_str(&format!("｜例：{samples}"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn item_json(context: &AiItemContext, privacy_mode: &str) -> Value {
    let mut value = json!({
        "name": truncate_chars(context.name.trim(), 60),
        "type": item_type_label(context.item_type),
        "target": truncate_chars(&redact_path(context.target.trim(), privacy_mode), 240),
    });
    if !context.keywords.trim().is_empty() {
        value["keywords"] = json!(truncate_chars(context.keywords.trim(), 120));
    }
    if !context.company.trim().is_empty() {
        value["company"] = json!(truncate_chars(context.company.trim(), 40));
    }
    if !context.product_name.trim().is_empty() {
        value["product"] = json!(truncate_chars(context.product_name.trim(), 40));
    }
    if !context.file_version.trim().is_empty() {
        value["version"] = json!(truncate_chars(context.file_version.trim(), 24));
    }
    if !context.parent_dir.trim().is_empty() {
        value["dir"] = json!(truncate_chars(
            &redact_path(context.parent_dir.trim(), privacy_mode),
            40
        ));
    }
    if !context.existing_categories.is_empty() {
        value["existing"] = json!(context
            .existing_categories
            .iter()
            .take(8)
            .map(|name| truncate_chars(name, 20))
            .collect::<Vec<_>>());
    }
    if !context.product_family.trim().is_empty() {
        value["family"] = json!(truncate_chars(context.product_family.trim(), 40));
    }
    if !context.family_categories.is_empty() {
        value["familyCategories"] = json!(context
            .family_categories
            .iter()
            .take(8)
            .map(|name| truncate_chars(name, 20))
            .collect::<Vec<_>>());
    }
    if context.open_count > 0 || context.favorite {
        value["open"] = json!(context.open_count);
        value["favorite"] = json!(context.favorite);
    }
    // 只有需要备注时才输出这个字段：false 时不写可以省掉每条工具的固定开销。
    if context.needs_remark {
        value["needsRemark"] = json!(true);
    }
    value
}

fn parse_i64(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|value| value.round() as i64)),
        Some(Value::String(text)) => text
            .trim()
            .parse::<i64>()
            .ok()
            .or_else(|| text.trim().parse::<f64>().ok().map(|value| value.round() as i64)),
        _ => None,
    }
}

/// 批量结果里的条目 id：兼容 id / itemId 两种写法。
fn entry_id(entry: &Value) -> Option<i64> {
    parse_i64(entry.get("id"))
        .or_else(|| parse_i64(entry.get("itemId")))
        .or_else(|| parse_i64(entry.get("item_id")))
}

fn parse_confidence(value: Option<&Value>) -> f64 {
    let raw = match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    };
    let normalized = if raw > 1.5 { raw / 100.0 } else { raw };
    normalized.clamp(0.0, 1.0)
}

fn parse_alternatives(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .take(4)
            .collect(),
        Some(Value::String(text)) => text
            .split(['、', ',', '，', '/'])
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .take(4)
            .collect(),
        _ => Vec::new(),
    }
}

/// 解析单条分类结果。
///
/// 关键点：分类归因失败不应该整条失败。模型可能返回自己的序号、写错 id、
/// 或者只写名字；这里按「真实 id → 分类名/路径 → 清单位置 → 新分类名」逐级降级，
/// 实在对不上才转人工复核（uncertain），而不是抛出错误让整批记录变成「失败」。
fn parse_suggestion_value(
    value: &Value,
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
) -> Result<AiCategorySuggestion, String> {
    let id_raw = value
        .get("categoryId")
        .or_else(|| value.get("category_id"))
        .cloned()
        .unwrap_or(Value::Null);
    let id_number = parse_i64(Some(&id_raw));
    let id_text = id_raw
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.parse::<i64>().is_err())
        .map(str::to_string)
        .unwrap_or_default();
    let text_of = |keys: &[&str]| {
        keys.iter()
            .find_map(|key| value.get(*key).and_then(|entry| entry.as_str()))
            .map(str::trim)
            .unwrap_or("")
            .to_string()
    };
    // 兼容两种写法：category（新协议）/ categoryName（旧协议）/ newCategory（新建）。
    let raw_name = [
        text_of(&["category"]),
        text_of(&["categoryName", "category_name"]),
        text_of(&["newCategory", "new_category"]),
        id_text,
    ]
    .into_iter()
    .find(|name| !name.is_empty())
    .map(|name| clean_category_ref(&name))
    .unwrap_or_default();
    let confidence = {
        let parsed = parse_confidence(value.get("confidence"));
        if parsed > 0.0 {
            parsed
        } else {
            // 模型没给置信度说明它对自己的判断没有把握；默认压到复核阈值以下，
            // 不要用 0.72 这种「看起来挺高」的兜底值绕过人工复核。
            0.55
        }
    };
    let reason = value
        .get("reason")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let alternatives = parse_alternatives(value.get("alternatives"));
    let remark = value
        .get("remark")
        .and_then(|value| value.as_str())
        .map(clean_brief_remark)
        .unwrap_or_default();
    let uncertain = value
        .get("uncertain")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);

    let uncertain_suggestion = |reason: String, confidence: f64| AiCategorySuggestion {
        category_id: -1,
        category_name: String::new(),
        reason,
        confidence,
        alternatives: alternatives.clone(),
        uncertain: true,
        remark: remark.clone(),
    };

    if uncertain || id_number == Some(-1) {
        return Ok(uncertain_suggestion(
            if reason.is_empty() {
                "AI 无法确定合适的分类".to_string()
            } else {
                reason
            },
            confidence,
        ));
    }

    if let Some(id) = id_number.filter(|value| *value > 0) {
        if let Some(category) = match_category(categories, Some(id), &raw_name) {
            return Ok(AiCategorySuggestion {
                category_id: category.id,
                category_name: category.name.clone(),
                reason,
                confidence,
                alternatives,
                uncertain: false,
                remark,
            });
        }
        // 有些模型会把「分类清单」当成数组，返回 1 起算的序号。名字对不上时才这样兜底，
        // 并强制降低置信度，让它进入人工复核而不是直接应用。
        if raw_name.is_empty() {
            if let Some(category) = categories.get((id - 1) as usize) {
                return Ok(AiCategorySuggestion {
                    category_id: category.id,
                    category_name: category.name.clone(),
                    reason: if reason.is_empty() {
                        "AI 用编号引用分类，已按清单顺序匹配，请复核".to_string()
                    } else {
                        format!("{reason}（按清单顺序匹配，请复核）")
                    },
                    confidence: confidence.min(0.55),
                    alternatives: alternatives.clone(),
                    uncertain: true,
                    remark: remark.clone(),
                });
            }
        }
    }

    if !raw_name.is_empty() {
        if let Some(category) = match_category(categories, None, &raw_name) {
            return Ok(AiCategorySuggestion {
                category_id: category.id,
                category_name: category.name.clone(),
                reason,
                confidence,
                alternatives,
                uncertain: false,
                remark,
            });
        }
        if let Some(name) = clean_category_name(&raw_name, forbidden) {
            return Ok(AiCategorySuggestion {
                category_id: 0,
                category_name: name,
                reason,
                confidence,
                alternatives,
                uncertain: false,
                remark,
            });
        }
        return Ok(uncertain_suggestion(
            format!(
                "AI 给出的分类「{}」不可用，请人工选择",
                truncate_chars(&raw_name, 20)
            ),
            confidence.min(0.4),
        ));
    }

    Ok(uncertain_suggestion(
        if reason.is_empty() {
            "AI 没有返回有效的分类".to_string()
        } else {
            reason
        },
        confidence.min(0.4),
    ))
}

fn json_candidates(text: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    let mut start: Option<usize> = None;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => {
                if depth == 0 {
                    start = Some(index);
                }
                depth += 1;
            }
            '}' | ']' => {
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 {
                        if let Some(start) = start.take() {
                            candidates.push(text[start..=index].to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    candidates
}

fn parse_json_value(text: &str) -> Result<Value, String> {
    if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
        return Ok(value);
    }
    for candidate in json_candidates(text) {
        if let Ok(value) = serde_json::from_str::<Value>(&candidate) {
            let looks_like_result = value.is_array()
                || value.get("items").is_some()
                || value.get("results").is_some()
                || value.get("data").is_some()
                || value.get("categoryId").is_some()
                || value.get("categoryName").is_some()
                // 单条建议可能用新协议字段包在说明文字里，也要能识别出来。
                || value.get("category").is_some()
                || value.get("newCategory").is_some()
                || value.get("new_category").is_some()
                || value.get("uncertain").is_some();
            if looks_like_result {
                return Ok(value);
            }
        }
    }
    Err("AI 没有返回可解析的 JSON".to_string())
}

fn parse_suggestion(
    text: &str,
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
) -> Result<AiCategorySuggestion, String> {
    let value = parse_json_value(text)?;
    parse_suggestion_value(&value, categories, forbidden)
}

fn collect_batch_entries(value: &Value) -> Vec<(Option<i64>, Value)> {
    if let Some(array) = value.as_array() {
        return array
            .iter()
            .cloned()
            .map(|entry| (entry_id(&entry), entry))
            .collect();
    }
    for key in ["items", "results", "data", "suggestions"] {
        if let Some(array) = value.get(key).and_then(|value| value.as_array()) {
            return array
                .iter()
                .cloned()
                .map(|entry| (entry_id(&entry), entry))
                .collect();
        }
    }
    if let Some(object) = value.as_object() {
        return object
            .iter()
            .filter_map(|(key, entry)| {
                let id = key.trim().parse::<i64>().ok();
                id.map(|id| (Some(id), entry.clone()))
            })
            .collect();
    }
    Vec::new()
}

fn parse_batch_suggestions(
    text: &str,
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
) -> Result<BatchClassification, String> {
    let value = parse_json_value(text)?;
    let entries = collect_batch_entries(&value);
    if entries.is_empty() {
        return Err("AI 返回的 JSON 里没有分项结果".to_string());
    }
    let mut suggestions = Vec::new();
    let mut errors = Vec::new();
    for (id, entry) in entries {
        let Some(id) = id else {
            errors.push("AI 返回了缺少 id 的分项".to_string());
            continue;
        };
        match parse_suggestion_value(&entry, categories, forbidden) {
            Ok(suggestion) => suggestions.push(AiBatchSuggestion {
                id,
                category_id: suggestion.category_id,
                category_name: suggestion.category_name,
                // 复用已经清洗过的备注，避免同一个字段被两套清洗逻辑处理出不同结果。
                remark: suggestion.remark,
                reason: suggestion.reason,
                confidence: suggestion.confidence,
                alternatives: suggestion.alternatives,
                uncertain: suggestion.uncertain,
            }),
            Err(error) => errors.push(format!("id={id}：{error}")),
        }
    }
    Ok(BatchClassification { suggestions, errors })
}

fn classification_rules() -> &'static str {
    r#"你是 Windows 工具启动器的批量分类助手。目标：为每个工具选择最合适的普通分类，而不是硬猜。

规则：
1. 每条工具都必须从「分类清单」里选一个分类，用 category 字段原样复制清单里的分类名；不要输出 id、编号或路径。
2. 只有清单里所有分类都不合适、且新分类能覆盖多个同类工具时，才新建：category 留空，newCategory 填 2-12 个汉字，不能与清单或保留名称重名。
3. 无法判断时返回 uncertain=true、category 留空，交给人工处理；不要为单个未知程序造分类。
4. 一个工具可能已存在于多个分类，这不代表必须继续新增；现有分类合适就复用，并在 reason 说明。
5. confidence 为 0-1；低于 0.6 会被人工复核，请如实给出，不要虚高。
6. 只有标注 needsRemark=true 的项才填写 remark（不超过 18 个汉字）；没有标注的项不要输出 remark。
7. 每个输入 id 必须返回一项，不能遗漏、不能合并；reason 不超过 30 个汉字。
8. 只输出 JSON，不要解释、不要 markdown 代码块。"#
}

fn classification_system_prompt(categories: &[AiCategoryPrompt]) -> String {
    format!(
        "{}\n\n分类清单（category 只能填这里的名称）：\n{}",
        classification_rules(),
        category_catalog_text(categories)
    )
}

fn build_batch_prompt(
    items: &[(i64, AiItemContext)],
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
    preset_categories: &[String],
    privacy_mode: &str,
) -> String {
    let item_values = items
        .iter()
        .map(|(id, context)| {
            let mut value = item_json(context, privacy_mode);
            value["id"] = json!(id);
            value
        })
        .collect::<Vec<_>>();
    // 普通分类已经在系统提示的清单里，这里只补「文件夹/内置分类」等不能重名的保留名称。
    let mut reserved = forbidden
        .iter()
        .filter(|name| {
            !categories
                .iter()
                .any(|category| category_name_key(&category.name) == category_name_key(name))
        })
        .map(|name| truncate_chars(name.trim(), 16))
        .collect::<Vec<_>>();
    reserved.sort();
    reserved.dedup();
    let reserved_text = if reserved.is_empty() {
        "（无）".to_string()
    } else {
        reserved.join("、")
    };
    let preset_text = if preset_categories.is_empty() {
        "（未限定；所有已有分类都不合适时才允许新建）".to_string()
    } else {
        preset_categories.join("、")
    };
    format!(
        "待分类工具（{count} 项，每条都要返回结果）：\n{items}\n\n预设分类（新建只能使用这些名称，已有同名分类优先复用）：{preset}\n保留名称（新分类不能与它们重名）：{reserved}\n\n只输出 JSON，格式：{{\"items\":[{{\"id\":1,\"category\":\"开发工具\",\"newCategory\":\"\",\"confidence\":0.8,\"reason\":\"\",\"remark\":\"\",\"uncertain\":false}}]}}",
        count = item_values.len(),
        items = serde_json::to_string(&item_values).unwrap_or_else(|_| "[]".to_string()),
        preset = preset_text,
        reserved = reserved_text
    )
}

pub async fn suggest_category(
    config: &AiConfig,
    context: &AiItemContext,
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
    preset_categories: &[String],
    privacy_mode: &str,
    cancel: Option<&Notify>,
) -> Result<AiCategorySuggestion, String> {
    let enriched = describe_context(context);
    let preset_text = if preset_categories.is_empty() {
        "（未限定）".to_string()
    } else {
        preset_categories.join("、")
    };
    let messages = vec![
        json!({"role": "system", "content": classification_system_prompt(categories)}),
        json!({
            "role": "user",
            "content": format!(
                "待分类工具：\n{}\n\n预设分类（新建只能使用这些名称）：{}\n\n只输出 JSON：{{\"category\":\"开发工具\",\"newCategory\":\"\",\"confidence\":0.8,\"reason\":\"\",\"alternatives\":[]}}",
                item_context_text(&enriched, privacy_mode),
                preset_text
            )
        }),
    ];
    let reply = chat_json(config, messages, 1600, 0.0, cancel).await?;
    if reply.finish_reason == "length" {
        return Err(AI_TRUNCATED.to_string());
    }
    parse_suggestion(&reply.content, categories, forbidden)
}

pub async fn classify_chunk(
    config: &AiConfig,
    items: &[(i64, AiItemContext)],
    categories: &[AiCategoryPrompt],
    forbidden: &[String],
    preset_categories: &[String],
    privacy_mode: &str,
    cancel: Option<&Notify>,
) -> Result<BatchClassification, String> {
    let messages = vec![
        json!({"role": "system", "content": classification_system_prompt(categories)}),
        json!({"role": "user", "content": build_batch_prompt(items, categories, forbidden, preset_categories, privacy_mode)}),
    ];
    // 分类清单放在 system，同一次计划里所有批次前缀完全一致，服务商的 prompt 缓存能直接命中。
    let max_tokens = classify_max_tokens(items.len());
    let reply = chat_json(config, messages, max_tokens, 0.0, cancel).await?;
    if reply.finish_reason == "length" {
        return Err(AI_TRUNCATED.to_string());
    }
    parse_batch_suggestions(&reply.content, categories, forbidden)
}

fn classify_max_tokens(items: usize) -> u32 {
    (CLASSIFY_MAX_TOKENS_BASE + CLASSIFY_MAX_TOKENS_PER_ITEM * items as u32)
        .min(CLASSIFY_MAX_TOKENS_CAP)
}

/// 关键词命中判断。中文等非 ASCII 关键词允许子串匹配；ASCII 关键词要求左右
/// 不是字母或数字，避免 "qq" 命中 "qqmusic"、"cad" 命中 "cascade" 这类误判。
fn keyword_hits(haystack: &str, keyword: &str) -> bool {
    if keyword.is_empty() {
        return false;
    }
    if !keyword.is_ascii() {
        return haystack.contains(keyword);
    }
    let key = keyword.to_lowercase();
    let mut from = 0usize;
    while let Some(offset) = haystack[from..].find(&key) {
        let start = from + offset;
        let end = start + key.len();
        let before_ok = haystack[..start]
            .chars()
            .next_back()
            .map(|ch| !ch.is_ascii_alphanumeric())
            .unwrap_or(true);
        let after_ok = haystack[end..]
            .chars()
            .next()
            .map(|ch| !ch.is_ascii_alphanumeric())
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        from = end;
    }
    false
}

/// 常见软件的关键词规则。命中时直接给出高置信度分类，省掉一次模型调用。
pub fn rule_suggest(context: &AiItemContext, categories: &[AiCategoryPrompt]) -> Option<AiCategorySuggestion> {
    let haystack = [
        context.name.as_str(),
        context.keywords.as_str(),
        context.company.as_str(),
        context.product_name.as_str(),
        context.target.as_str(),
        context.remark.as_str(),
    ]
    .join(" ")
    .to_lowercase();

    let rules: &[(&[&str], &[&str])] = &[
        (
            &[
                "vscode", "visual studio code", "cursor", "windsurf", "jetbrains", "webstorm",
                "pycharm", "intellij", "android studio", "hbuilder", "qoder", "trae",
                "codebuddy", "opencode", "zed", "git for windows", "docker", "postman",
                "reqable", "fiddler", "charles", "adb", "fastboot", "python", "node",
                "nvm", "xshell", "windterm", "putty", "navicat", "dbeaver", "redis",
                "mysql", "mongodb", "iterm", "warp",
            ],
            &["开发", "编程", "代码", "dev", "code"],
        ),
        (
            &[
                "chrome", "firefox", "edge", "opera", "brave", "vivaldi", "360浏览器",
                "browser", "浏览器", "安全浏览器", "网页",
            ],
            &["浏览", "browser", "web"],
        ),
        (
            &[
                "idm", "internet download manager", "aria2", "motrix", "thunder", "xunlei",
                "迅雷", "fdm", "bitcomet", "qbittorrent", "transmission", "downie",
            ],
            &["下载", "download"],
        ),
        (
            &[
                "photoshop", "illustrator", "figma", "sketch", "gimp", "krita", "blender",
                "3ds max", "maya", "autocad", "cad", "snipaste", "honeycam", "jpeg", "png",
                "图片", "图像",
            ],
            &["图像", "图片", "设计", "image", "design"],
        ),
        (
            &[
                "potplayer", "vlc", "mpv", "foobar", "netease", "cloudmusic", "qqmusic",
                "qq音乐", "酷狗", "酷我", "spotify", "obs", "audacity", "premiere",
                "after effects", "剪映", "capcut", "音乐", "视频", "播放器", "音频",
            ],
            &["影音", "音乐", "视频", "media", "audio"],
        ),
        (
            &[
                "7-zip", "winrar", "bandizip", "everything", "cpu-z", "gpu-z", "aida64",
                "crystaldisk", "ccleaner", "rufus", "diskgenius", "dism", "process explorer",
                "autoruns", "geek uninstaller", "revo", "defraggler", "分区", "驱动",
                "压缩", "解压", "清理",
            ],
            &["系统", "system", "工具"],
        ),
        (
            &[
                "powertoys", "rainmeter", "wallpaper engine", "startallback", "translucenttb",
                "taskbar", "utools", "quicker", "listary", "wox", "flow launcher",
            ],
            &["桌面", "desktop"],
        ),
        (
            &[
                "notion", "obsidian", "typora", "logseq", "anki", "todoist", "ticktick",
                "onenote", "xmind", "滴答清单", "印象笔记",
            ],
            &["效率", "办公", "office", "productivity"],
        ),
        (
            &[
                "onedrive", "dropbox", "google drive", "百度网盘", "aliyun", "cosbrowser",
                "nextcloud", "syncthing", "nutstore", "坚果云", "oss",
            ],
            &["云", "存储", "cloud", "storage"],
        ),
        (
            &[
                "v2ray", "clash", "wireguard", "openvpn", "frp", "ngrok", "wireshark",
                "proxifier", "tailscale", "zerotier",
            ],
            &["网络", "network", "代理"],
        ),
        (
            &[
                "qq", "wechat", "weixin", "telegram", "discord", "slack", "teams",
                "dingtalk", "feishu", "lark", "zoom", "腾讯会议", "skype", "whatsapp",
                "聊天", "会议",
            ],
            &["通讯", "聊天", "chat", "social"],
        ),
        (
            &[
                "kimi", "deepseek", "chatgpt", "openai", "claude", "gemini", "doubao",
                "ollama", "lm studio", "comfyui", "stable diffusion", "midjourney",
                "catpaw", "marvis",
            ],
            &["智能", "ai", "人工智能"],
        ),
        (&["steam", "epic", "wegame", "game"], &["游戏", "game"]),
        (
            &["火绒", "360安全", "defender", "avast", "bitdefender", "安全", "杀毒"],
            &["安全", "security"],
        ),
    ];

    let mut best: Option<(usize, &AiCategoryPrompt, &str, usize)> = None;
    for (keywords, fragments) in rules {
        let mut matched = Vec::<(usize, &str)>::new();
        for keyword in keywords.iter() {
            if keyword_hits(&haystack, *keyword) {
                matched.push((keyword.chars().count(), *keyword));
            }
        }
        if matched.is_empty() {
            continue;
        }
        let hits = matched.len();
        // 用命中的最长关键词来评分：越长的关键词越具体。「QQ音乐」同时命中
        // 「qq」和「qq音乐」时，影音类会靠更长的关键词胜出。
        let keyword = matched
            .iter()
            .max_by_key(|(length, _)| *length)
            .map(|(_, keyword)| *keyword)
            .unwrap_or("");
        let longest = matched.iter().map(|(length, _)| *length).max().unwrap_or(0);
        let Some(category) = categories.iter().find(|category| {
            let name = category_name_key(&category.name);
            fragments
                .iter()
                .any(|fragment| name.contains(&fragment.to_lowercase()))
                || category_name_key(&category.path).contains(&fragments[0].to_lowercase())
        }) else {
            continue;
        };
        let score = longest * 100 + hits;
        if best
            .as_ref()
            .map(|(best_score, _, _, _)| score > *best_score)
            .unwrap_or(true)
        {
            best = Some((score, category, keyword, hits));
        }
    }

    best.map(|(_, category, keyword, hits)| AiCategorySuggestion {
        category_id: category.id,
        category_name: category.name.clone(),
        reason: format!("规则命中关键词「{keyword}」（{hits} 项）"),
        confidence: 0.92,
        alternatives: Vec::new(),
        uncertain: false,
        remark: String::new(),
    })
}

/// 同产品不同版本的归一化键；用于把 PhotoShop/Photoshop CS6 之类的记录归到一族。
pub fn product_family_key(context: &AiItemContext) -> String {
    let source = if context.product_name.trim().is_empty() {
        context.name.trim()
    } else {
        context.product_name.trim()
    };
    let tokens = source
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect::<Vec<String>>();
    let mut kept = tokens;
    while let Some(last) = kept.last() {
        let token = last.trim_start_matches('v');
        let numeric = !token.is_empty()
            && token.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
            && token.chars().any(|ch| ch.is_ascii_digit());
        let edition = matches!(
            token,
            "x64" | "x86" | "64" | "32" | "bit" | "portable" | "setup" | "beta" | "alpha"
                | "rc" | "release" | "preview" | "cc"
        ) || token
            .strip_prefix("cs")
            .map(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
            .unwrap_or(false);
        let year = token.len() == 4
            && token.chars().all(|ch| ch.is_ascii_digit())
            && (token.starts_with("19") || token.starts_with("20"));
        if numeric || edition || year {
            kept.pop();
        } else {
            break;
        }
    }
    let joined = kept.join("");
    if joined.len() >= 2 {
        joined
    } else {
        source.to_lowercase()
    }
}

/// 是否值得拆小批次重试。鉴权/参数错误不重试，避免浪费调用；
/// 429 也不拆批——chat_inner 已经按 Retry-After 退避重试过，拆批只会让请求数翻倍。
pub fn is_retryable_classification_error(error: &str) -> bool {
    error.contains("500")
        || error.contains("502")
        || error.contains("503")
        || error.contains("504")
        || error.contains("timeout")
        || error.contains("timed out")
        || error.contains("连接")
        || error.contains("AI_OUTPUT_TRUNCATED")
        || error.contains("JSON")
        || error.contains("解析")
        || error.contains("没有返回")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn category(id: i64, name: &str) -> AiCategoryPrompt {
        AiCategoryPrompt {
            id,
            name: name.to_string(),
            path: name.to_string(),
            category_type: CATEGORY_NORMAL,
            item_count: 3,
            samples: vec!["VS Code".to_string(), "Cursor".to_string()],
        }
    }

    #[test]
    fn batch_prompt_lists_preset_categories() {
        let categories = vec![category(1, "开发工具")];
        let forbidden = vec!["开发工具".to_string()];
        let prompt = build_batch_prompt(
            &[],
            &categories,
            &forbidden,
            &["开发工具".to_string(), "办公软件".to_string()],
            "full",
        );
        assert!(prompt.contains("预设分类"));
        assert!(prompt.contains("办公软件"));
    }

    #[test]
    fn strips_modern_thinking_tags() {
        let text = "<thinking>先想一想</thinking>\n{\"categoryId\":1}";
        assert_eq!(strip_thinking(text), "{\"categoryId\":1}");
        let text = "<analysis>abc</analysis>OK";
        assert_eq!(strip_thinking(text), "OK");
    }

    #[test]
    fn extracts_last_balanced_json_block() {
        let text = "说明 {\"a\":1}\n结果：{\"items\":[{\"id\":1,\"categoryId\":2}]}";
        let candidates = json_candidates(text);
        assert_eq!(candidates.len(), 2);
        let value = parse_json_value(text).unwrap();
        assert!(value.get("items").is_some());
    }

    #[test]
    fn parses_unknown_and_new_category() {
        let categories = vec![category(1, "开发工具"), category(2, "浏览器")];
        let forbidden = vec!["开发工具".to_string(), "浏览器".to_string()];
        let value = json!({"categoryId": -1, "confidence": 0.3, "reason": "不认识"});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, -1);
        assert!(suggestion.uncertain);

        let value = json!({"categoryId": 0, "categoryName": "下载工具", "confidence": 90});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 0);
        assert_eq!(suggestion.category_name, "下载工具");
        assert!((suggestion.confidence - 0.9).abs() < 0.01);
    }

    #[test]
    fn forbidden_new_category_falls_back_to_review() {
        let categories = vec![category(1, "开发工具")];
        let forbidden = vec!["开发工具".to_string(), "apps".to_string()];
        let value = json!({"categoryId": 0, "categoryName": "apps"});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, -1);
        assert!(suggestion.uncertain);
    }

    #[test]
    fn matches_category_by_name_when_id_is_hallucinated() {
        // 模型把分类清单当成数组，返回了 1 起算的序号；名字能对上就按名字走。
        let categories = vec![category(45312, "开发工具"), category(45313, "文件工具")];
        let forbidden = vec!["开发工具".to_string()];
        let value = json!({"categoryId": 2, "categoryName": "文件工具", "confidence": 0.85});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 45313);
        assert!(!suggestion.uncertain);
    }

    #[test]
    fn ordinal_only_id_becomes_review_not_error() {
        let categories = vec![category(45312, "开发工具"), category(45313, "文件工具")];
        let forbidden = vec!["开发工具".to_string()];
        let value = json!({"categoryId": 2, "confidence": 0.9});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 45313);
        assert!(suggestion.uncertain);
        assert!(suggestion.confidence <= 0.55);
    }

    #[test]
    fn accepts_category_field_schema() {
        let categories = vec![category(1, "开发工具"), category(2, "影音娱乐")];
        let forbidden = vec!["开发工具".to_string()];
        let value = json!({"category": "影音娱乐", "confidence": 0.8});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 2);

        let value = json!({"category": "", "newCategory": "虚拟机", "confidence": 0.9});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 0);
        assert_eq!(suggestion.category_name, "虚拟机");
    }

    #[test]
    fn batch_accepts_items_wrapper_and_missing_id() {
        let categories = vec![category(1, "开发工具")];
        let forbidden = vec!["开发工具".to_string()];
        let text = r#"{"items":[{"id":1,"categoryId":1,"reason":"开发"},{"categoryId":2}]}"#;
        let parsed = parse_batch_suggestions(text, &categories, &forbidden).unwrap();
        assert_eq!(parsed.suggestions.len(), 1);
        assert_eq!(parsed.errors.len(), 1);
    }

    #[test]
    fn rule_matches_vscode() {
        let categories = vec![category(1, "开发工具"), category(2, "浏览器")];
        let context = AiItemContext {
            name: "Visual Studio Code".to_string(),
            keywords: "vscode visual studio code code editor".to_string(),
            ..Default::default()
        };
        let suggestion = rule_suggest(&context, &categories).unwrap();
        assert_eq!(suggestion.category_id, 1);
        assert!(suggestion.confidence > 0.9);
    }

    #[test]
    fn rule_ignores_ascii_substring_inside_longer_word() {
        // "qq" 不能因为出现在 "qqmusic" 里就命中通讯社交。
        let categories = vec![category(1, "通讯社交"), category(2, "影音娱乐")];
        let context = AiItemContext {
            name: "QQMusic".to_string(),
            ..Default::default()
        };
        let suggestion = rule_suggest(&context, &categories).unwrap();
        assert_eq!(suggestion.category_id, 2);
    }

    #[test]
    fn rule_prefers_more_specific_keyword() {
        // 「QQ音乐」同时命中「qq」和「qq音乐」，按更长的关键词归到影音。
        let categories = vec![category(1, "通讯社交"), category(2, "影音娱乐")];
        let context = AiItemContext {
            name: "QQ音乐".to_string(),
            target: r"D:\Apps\QQMusic\QQMusic.exe".to_string(),
            ..Default::default()
        };
        let suggestion = rule_suggest(&context, &categories).unwrap();
        assert_eq!(suggestion.category_id, 2);
    }

    #[test]
    fn rule_prefers_browser_over_qq_prefix() {
        let categories = vec![category(1, "通讯社交"), category(4, "浏览器")];
        let context = AiItemContext {
            name: "QQ浏览器".to_string(),
            ..Default::default()
        };
        let suggestion = rule_suggest(&context, &categories).unwrap();
        assert_eq!(suggestion.category_id, 4);
    }

    #[test]
    fn rule_prefers_browser_over_security_vendor_keyword() {
        let categories = vec![category(5, "安全"), category(4, "浏览器")];
        let context = AiItemContext {
            name: "360安全浏览器".to_string(),
            ..Default::default()
        };
        let suggestion = rule_suggest(&context, &categories).unwrap();
        assert_eq!(suggestion.category_id, 4);
    }

    #[test]
    fn product_family_ignores_versions() {
        let context = AiItemContext {
            name: "OpenCode 2.3.2".to_string(),
            product_name: String::new(),
            ..Default::default()
        };
        assert_eq!(product_family_key(&context), "opencode");
    }

    #[test]
    fn product_family_strips_cs_edition() {
        let context = AiItemContext {
            name: "Photoshop CS6".to_string(),
            ..Default::default()
        };
        assert_eq!(product_family_key(&context), "photoshop");
    }

    #[test]
    fn missing_confidence_defaults_to_review() {
        let categories = vec![category(1, "开发工具")];
        let forbidden = vec!["开发工具".to_string()];
        let value = json!({"categoryId": 1, "reason": "看着像开发工具"});
        let suggestion = parse_suggestion_value(&value, &categories, &forbidden).unwrap();
        assert!(suggestion.confidence < 0.6);
    }

    #[test]
    fn parses_suggestion_object_inside_prose() {
        let categories = vec![category(1, "开发工具")];
        let forbidden = vec!["开发工具".to_string()];
        let text = "结果如下：{\"category\":\"开发工具\",\"confidence\":0.8}";
        let suggestion = parse_suggestion(text, &categories, &forbidden).unwrap();
        assert_eq!(suggestion.category_id, 1);
    }

    #[test]
    fn new_category_name_allows_twelve_chars() {
        let forbidden = vec!["开发工具".to_string()];
        let name = clean_category_name("一二三四五六七八九十甲乙丙", &forbidden).unwrap();
        assert_eq!(name.chars().count(), 12);
        assert!(clean_category_name("超", &forbidden).is_none());
    }

    #[test]
    fn redacts_paths() {
        let path = r"C:\Users\me\AppData\Local\Programs\App\app.exe";
        assert_eq!(redact_path(path, "name"), "app.exe");
        assert!(redact_path(path, "redacted").ends_with(r"App\app.exe"));
        assert!(redact_path(path, "full").contains("app.exe"));
    }

    #[test]
    fn parses_batch_remarks_and_missing_ids() {
        let text = r#"{"items":[{"id":1,"remark":"代码编辑器"},{"id":2,"note":"视频播放器"},{"remark":"缺少 id"}]}"#;
        let parsed = parse_batch_remarks(text).unwrap();
        assert_eq!(parsed.remarks.len(), 2);
        assert_eq!(parsed.remarks[0].remark, "代码编辑器");
        assert_eq!(parsed.remarks[1].remark, "视频播放器");
        assert_eq!(parsed.errors.len(), 1);
        assert!(parsed.errors[0].contains("缺少 id"));

        let flat = parse_batch_remarks(r#"{"3":"截图与标注工具"}"#).unwrap();
        assert_eq!(flat.remarks[0].id, 3);
        assert_eq!(flat.remarks[0].remark, "截图与标注工具");
    }

    #[test]
    fn remark_prompt_lists_every_item() {
        let context = AiItemContext {
            name: "Visual Studio Code".to_string(),
            target: r"C:\Program Files\Microsoft VS Code\Code.exe".to_string(),
            item_type: ITEM_FILE,
            ..Default::default()
        };
        let prompt = build_remark_prompt(&[(7, context)], "name");
        assert!(prompt.contains("\"id\":7"));
        assert!(prompt.contains("Visual Studio Code"));
        assert!(prompt.contains("每条都要返回结果"));
    }

    #[test]
    fn remark_token_budget_grows_then_caps() {
        assert!(remark_max_tokens(20) > remark_max_tokens(5));
        assert_eq!(remark_max_tokens(200), REMARK_MAX_TOKENS_CAP);
    }

    #[test]
    fn brief_remark_strips_prefix_and_trailing_punctuation() {
        assert_eq!(clean_brief_remark("备注：代码编辑器。"), "代码编辑器");
        assert_eq!(clean_brief_remark("「视频播放器！」"), "视频播放器");
    }
}
