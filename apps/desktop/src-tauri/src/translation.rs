//! Translation runs in the native process so API credentials never enter the webview.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use std::path::PathBuf;
use tauri::Manager;

const GEMINI_TIMEOUT: Duration = Duration::from_secs(20);
const LOCAL_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_TEXT_BYTES: usize = 12_000;
const MAX_BATCH_BLOCKS: usize = 8;

#[derive(Clone, Serialize)]
pub struct TranslationResult {
    translation: String,
    provider_used: &'static str,
    fallback_reason: Option<String>,
}

#[derive(Deserialize)]
pub struct TranslationBlockInput {
    id: String,
    text: String,
}

#[derive(Serialize)]
pub struct TranslationBlockOutput {
    id: String,
    result: Option<TranslationResult>,
    error: Option<String>,
    cached: bool,
}

#[derive(Hash, Eq, PartialEq)]
struct CacheKey {
    settings_revision: u64,
    document_id: String,
    page: u32,
    block_id: String,
    text: String,
    source_language: String,
    target_language: String,
    provider: String,
}

static CACHE: OnceLock<Mutex<HashMap<CacheKey, TranslationResult>>> = OnceLock::new();
static SETTINGS_REVISION: AtomicU64 = AtomicU64::new(0);
struct JobState {
    cancelled: AtomicBool,
    prefer_local: AtomicBool,
}

static JOBS: OnceLock<Mutex<HashMap<String, Arc<JobState>>>> = OnceLock::new();

const DEFAULT_LOCAL_URL: &str = "http://127.0.0.1:8888/v1";
const DEFAULT_LOCAL_MODEL: &str = "Hy-MT3-1.8B-Q4_K_M";

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct SavedTranslationSettings {
    gemini_api_key: String,
    local_base_url: String,
    local_api_key: String,
    local_model: String,
}

#[derive(Deserialize)]
pub struct TranslationSettingsUpdate {
    gemini_api_key: Option<String>,
    local_base_url: Option<String>,
    local_api_key: Option<String>,
    local_model: Option<String>,
}

#[derive(Serialize)]
pub struct TranslationSettingsView {
    local_base_url: String,
    local_model: String,
    gemini_key_source: &'static str,
    local_key_source: &'static str,
}

fn config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map(|dir| dir.join("translation-settings.json"))
        .map_err(|_| "Could not locate the app configuration directory.".into())
}

fn read_settings(app: &tauri::AppHandle) -> Result<SavedTranslationSettings, String> {
    let path = config_path(app)?;
    match std::fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data).map_err(|_| "Translation settings file is invalid.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SavedTranslationSettings::default()),
        Err(_) => Err("Could not read translation settings.".into()),
    }
}

fn effective(saved: &str, env: &str, default: &str) -> String {
    if !saved.trim().is_empty() { saved.trim().to_owned() }
    else { std::env::var(env).ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| default.into()) }
}

fn key_source(saved: &str, env: &str) -> &'static str {
    if !saved.trim().is_empty() { "settings" }
    else if std::env::var(env).is_ok_and(|s| !s.trim().is_empty()) { "environment" }
    else { "none" }
}

fn settings_view(saved: &SavedTranslationSettings) -> TranslationSettingsView {
    TranslationSettingsView {
        local_base_url: effective(&saved.local_base_url, "PAPERBAT_LOCAL_TRANSLATION_URL", DEFAULT_LOCAL_URL),
        local_model: effective(&saved.local_model, "PAPERBAT_LOCAL_TRANSLATION_MODEL", DEFAULT_LOCAL_MODEL),
        gemini_key_source: key_source(&saved.gemini_api_key, "PAPERBAT_GEMINI_API_KEY"),
        local_key_source: key_source(&saved.local_api_key, "PAPERBAT_LOCAL_TRANSLATION_API_KEY"),
    }
}

#[tauri::command]
pub fn cmd_get_translation_settings(app: tauri::AppHandle) -> Result<TranslationSettingsView, String> {
    read_settings(&app).map(|saved| settings_view(&saved))
}

#[tauri::command]
pub fn cmd_save_translation_settings(app: tauri::AppHandle, update: TranslationSettingsUpdate) -> Result<TranslationSettingsView, String> {
    let mut saved = read_settings(&app)?;
    if let Some(key) = update.gemini_api_key { saved.gemini_api_key = key.trim().to_owned(); }
    if let Some(key) = update.local_api_key { saved.local_api_key = key.trim().to_owned(); }
    if update.local_base_url.as_ref().is_some_and(|v| v.len() > 2048) || update.local_model.as_ref().is_some_and(|v| v.len() > 256)
        || saved.gemini_api_key.len() > 2048 || saved.local_api_key.len() > 2048 {
        return Err("Translation setting is too long.".into());
    }
    if let Some(base_url) = update.local_base_url {
        if !base_url.trim().is_empty() { local_url(base_url.trim())?; }
        saved.local_base_url = base_url.trim().to_owned();
    }
    if let Some(model) = update.local_model { saved.local_model = model.trim().to_owned(); }
    let path = config_path(&app)?;
    let dir = path.parent().ok_or("Invalid app configuration directory.")?;
    std::fs::create_dir_all(dir).map_err(|_| "Could not create app configuration directory.")?;
    let data = serde_json::to_vec(&saved).map_err(|_| "Could not serialize translation settings.")?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, data).map_err(|_| "Could not write translation settings.")?;
    if path.exists() { std::fs::remove_file(&path).map_err(|_| "Could not replace translation settings.")?; }
    std::fs::rename(&temp, &path).map_err(|_| "Could not save translation settings.")?;
    SETTINGS_REVISION.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut guard) = cache().lock() { guard.clear(); }
    Ok(settings_view(&saved))
}

fn local_url(base: &str) -> Result<reqwest::Url, String> {
    let parsed = reqwest::Url::parse(base).map_err(|_| "Invalid local translation URL.")?;
    if parsed.scheme() != "http" || !matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1"))
        || parsed.username() != "" || parsed.password().is_some() || parsed.query().is_some() || parsed.fragment().is_some()
    { return Err("Local translation URL must be an HTTP loopback address.".into()); }
    Ok(parsed)
}

#[tauri::command]
pub async fn list_local_translation_models(base_url: String, api_key: Option<String>, app: tauri::AppHandle) -> Result<Vec<String>, String> {
    let saved = read_settings(&app)?;
    let base = if base_url.trim().is_empty() {
        effective(&saved.local_base_url, "PAPERBAT_LOCAL_TRANSLATION_URL", DEFAULT_LOCAL_URL)
    } else { base_url.trim().to_owned() };
    let mut url = local_url(&base)?;
    if url.path().trim_end_matches('/').ends_with("/v1") || url.path().ends_with("/v1/chat/completions") { url.set_path("/v1/models"); }
    else { url.set_path("/models"); }
    let key = api_key.unwrap_or_else(|| effective(&saved.local_api_key, "PAPERBAT_LOCAL_TRANSLATION_API_KEY", ""));
    let mut request = client(Duration::from_secs(10), true).map_err(|e| e.message)?.get(url);
    if !key.is_empty() { request = request.bearer_auth(key); }
    let response = request.send().await.map_err(|e| if e.is_timeout() { "Model detection timed out.".to_owned() } else { "Cannot reach the local model server.".to_owned() })?;
    if !response.status().is_success() {
        return Err(if response.status().as_u16() == 404 { "This server does not expose /models.".into() }
            else { format!("Model detection returned HTTP {}.", response.status().as_u16()) });
    }
    let value: Value = response.json().await.map_err(|_| "The server returned an invalid model list.")?;
    let models = value.get("data").and_then(Value::as_array).ok_or("The server does not expose an OpenAI-compatible model list.")?;
    Ok(models.iter().filter_map(|model| model.get("id").and_then(Value::as_str).map(str::to_owned)).collect())
}

fn cache() -> &'static Mutex<HashMap<CacheKey, TranslationResult>> {
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn jobs() -> &'static Mutex<HashMap<String, Arc<JobState>>> {
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn job_flag(job_id: &str) -> Result<Arc<JobState>, String> {
    let mut guard = jobs().lock().map_err(|_| "Translation job state is unavailable.")?;
    Ok(Arc::clone(guard.entry(job_id.to_owned()).or_insert_with(|| Arc::new(JobState {
        cancelled: AtomicBool::new(false),
        prefer_local: AtomicBool::new(false),
    }))))
}

struct TranslationError {
    message: String,
    retry_local: bool,
}

impl TranslationError {
    fn new(message: impl Into<String>, retry_local: bool) -> Self {
        Self { message: message.into(), retry_local }
    }
}

fn client(timeout: Duration, local: bool) -> Result<reqwest::Client, TranslationError> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none());
    if local {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|_| TranslationError::new("Could not initialize the translation client.", false))
}

fn response_text(value: &Value, path: &[&str]) -> Option<String> {
    let mut node = value;
    for key in path {
        node = node.get(*key)?;
    }
    node.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

async fn gemini(text: &str, source_language: &str, language: &str, settings: &SavedTranslationSettings) -> Result<String, TranslationError> {
    let key = effective(&settings.gemini_api_key, "PAPERBAT_GEMINI_API_KEY", "");
    if key.is_empty() { return Err(TranslationError::new("Set a Gemini API key in Translation Settings or PAPERBAT_GEMINI_API_KEY.", true)); }
    let model = std::env::var("PAPERBAT_GEMINI_MODEL")
        .unwrap_or_else(|_| "gemini-3.5-flash-lite".into());
    if !model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.') {
        return Err(TranslationError::new("Invalid Gemini model name.", false));
    }
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let from = if source_language == "Auto detect" { "the detected source language" } else { source_language };
    let body = json!({
        "systemInstruction": {"parts": [{"text": "You are a translator. Output only the translation, with no explanation, introduction, quotation marks, or commentary. Preserve paragraph breaks."}]},
        "contents": [{"role": "user", "parts": [{"text": format!("Translate the following text from {from} to {language}:\n\n{text}")}]}]
    });
    let response = client(GEMINI_TIMEOUT, false)?
        .post(url).header("x-goog-api-key", key).json(&body).send().await
        .map_err(|e| TranslationError::new(
            if e.is_timeout() { "Gemini timed out." } else { "Could not connect to Gemini." }, true
        ))?;
    let status = response.status();
    if !status.is_success() {
        let retry = status.as_u16() == 429 || status.is_server_error();
        let message = match status.as_u16() {
            429 => "Gemini rate limit reached (429).",
            401 | 403 => "Gemini rejected the API key or access is unavailable.",
            _ if status.is_server_error() => "Gemini is temporarily unavailable.",
            _ => "Gemini rejected the translation request.",
        };
        return Err(TranslationError::new(message, retry));
    }
    let value: Value = response.json().await
        .map_err(|_| TranslationError::new("Gemini returned an invalid response.", false))?;
    value.pointer("/candidates/0/content/parts/0/text")
        .and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| TranslationError::new("Gemini returned no translation.", false))
}

async fn local(text: &str, source_language: &str, language: &str, settings: &SavedTranslationSettings) -> Result<String, TranslationError> {
    let base = effective(&settings.local_base_url, "PAPERBAT_LOCAL_TRANSLATION_URL", DEFAULT_LOCAL_URL);
    let mut parsed = local_url(&base).map_err(|e| TranslationError::new(e, false))?;
    let model = effective(&settings.local_model, "PAPERBAT_LOCAL_TRANSLATION_MODEL", DEFAULT_LOCAL_MODEL);
    let api_key = effective(&settings.local_api_key, "PAPERBAT_LOCAL_TRANSLATION_API_KEY", "");
    let from = if source_language == "Auto detect" { "the detected source language" } else { source_language };
    let prompt = format!("Translate the following text from {from} to {language}. Output only the translation, without explanations or introductions.\n\n{text}");
    let path = parsed.path().trim_end_matches('/');
    let chat = path.ends_with("/v1") || path.ends_with("/v1/chat/completions");
    parsed.set_path(if chat { "/v1/chat/completions" } else { "/api/generate" });
    let body = if chat {
        json!({"model": model, "stream": false, "messages": [
            {"role": "system", "content": "Translate accurately. Output only the translation."},
            {"role": "user", "content": prompt}
        ]})
    } else {
        json!({"model": model, "stream": false, "system": "Translate accurately. Output only the translation.", "prompt": prompt})
    };
    let mut request = client(LOCAL_TIMEOUT, true)?.post(parsed).json(&body);
    if !api_key.is_empty() { request = request.bearer_auth(api_key); }
    let response = request.send().await
        .map_err(|e| TranslationError::new(
            if e.is_timeout() { "Local translation timed out." } else { "Cannot reach the local translation server." }, false
        ))?;
    if !response.status().is_success() {
        return Err(TranslationError::new(
            format!("Local translation server returned HTTP {}. Check that the model is loaded.", response.status().as_u16()), false
        ));
    }
    let value: Value = response.json().await
        .map_err(|_| TranslationError::new("Local server returned an invalid response.", false))?;
    let output = if chat {
        value.pointer("/choices/0/message/content").and_then(Value::as_str).map(str::trim).map(str::to_owned)
    } else {
        response_text(&value, &["response"])
    };
    output.filter(|s| !s.is_empty())
        .ok_or_else(|| TranslationError::new("Local server returned no translation.", false))
}

#[tauri::command]
pub async fn cmd_translate_selection(text: String, source_language: String, target_language: String, provider: String, app: tauri::AppHandle) -> Result<TranslationResult, String> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return Err("Enter between 1 and 12,000 bytes of text.".into());
    }
    let language = target_language.trim();
    if language.is_empty() || language.len() > 40 || !language.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '-') {
        return Err("Choose a valid target language.".into());
    }
    let source_language = source_language.trim();
    if source_language.is_empty() || source_language.len() > 40 || !source_language.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '-') {
        return Err("Choose a valid source language.".into());
    }
    let settings = read_settings(&app)?;
    match provider.as_str() {
        "local" => local(text, source_language, language, &settings).await
            .map(|translation| TranslationResult { translation, provider_used: "local", fallback_reason: None })
            .map_err(|e| e.message),
        "gemini" => match gemini(text, source_language, language, &settings).await {
            Ok(translation) => Ok(TranslationResult { translation, provider_used: "gemini", fallback_reason: None }),
            Err(error) if error.retry_local => match local(text, source_language, language, &settings).await {
                Ok(translation) => Ok(TranslationResult {
                    translation, provider_used: "local", fallback_reason: Some(error.message)
                }),
                Err(local_error) => Err(format!("{} Local fallback failed: {}", error.message, local_error.message)),
            },
            Err(error) => Err(error.message),
        },
        _ => Err("Choose Gemini or Local as the translation provider.".into()),
    }
}

/// A batch is deliberately small: cancellation is checked between native requests.
#[tauri::command]
pub async fn cmd_translate_blocks(
    document_id: String,
    page: u32,
    job_id: String,
    source_language: String,
    target_language: String,
    provider: String,
    blocks: Vec<TranslationBlockInput>,
    app: tauri::AppHandle,
) -> Result<Vec<TranslationBlockOutput>, String> {
    if document_id.is_empty() || document_id.len() > 4096 || page == 0 || job_id.is_empty() || job_id.len() > 128 {
        return Err("Invalid document translation job.".into());
    }
    if blocks.is_empty() || blocks.len() > MAX_BATCH_BLOCKS
        || blocks.iter().map(|b| b.text.len()).sum::<usize>() > MAX_TEXT_BYTES
    {
        return Err("A translation batch must contain 1 to 8 blocks and at most 12,000 text bytes.".into());
    }
    let job = job_flag(&job_id)?;
    let mut output = Vec::with_capacity(blocks.len());
    for block in blocks {
        if job.cancelled.load(Ordering::Relaxed) {
            break;
        }
        let key = CacheKey {
            settings_revision: SETTINGS_REVISION.load(Ordering::SeqCst),
            document_id: document_id.clone(),
            page,
            block_id: block.id.clone(),
            text: block.text.clone(),
            source_language: source_language.clone(),
            target_language: target_language.clone(),
            provider: provider.clone(),
        };
        if let Some(result) = cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
            if result.provider_used == "local" && result.fallback_reason.is_some() {
                job.prefer_local.store(true, Ordering::Relaxed);
            }
            output.push(TranslationBlockOutput { id: block.id, result: Some(result), error: None, cached: true });
            continue;
        }
        let request_provider = if job.prefer_local.load(Ordering::Relaxed) { "local" } else { provider.as_str() };
        match cmd_translate_selection(block.text, source_language.clone(), target_language.clone(), request_provider.to_owned(), app.clone()).await {
            Ok(result) => {
                if result.provider_used == "local" && result.fallback_reason.is_some() {
                    job.prefer_local.store(true, Ordering::Relaxed);
                }
                if let Ok(mut guard) = cache().lock() {
                    if guard.len() >= 10_000 {
                        guard.clear();
                    }
                    guard.insert(key, result.clone());
                }
                output.push(TranslationBlockOutput { id: block.id, result: Some(result), error: None, cached: false });
            }
            Err(error) => output.push(TranslationBlockOutput { id: block.id, result: None, error: Some(error), cached: false }),
        }
    }
    Ok(output)
}

#[tauri::command]
pub fn cmd_cancel_translation_job(job_id: String) {
    if let Ok(guard) = jobs().lock() {
        if let Some(flag) = guard.get(&job_id) {
            flag.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
pub fn cmd_finish_translation_job(job_id: String) {
    if let Ok(mut guard) = jobs().lock() {
        guard.remove(&job_id);
    }
}
