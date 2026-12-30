//! Stage 6.2 — Production AI Provider Adapters.
//!
//! Implements the shared `ai_runtime::AiProvider` contract using the existing
//! `reqwest` + `rustls` stack for:
//! - OpenAI Responses API (`POST /v1/responses`)
//! - Anthropic Messages API (`POST /v1/messages`)
//! - Google Gemini GenerateContent API (`POST /v1beta/models/{model}:generateContent`)
//! - Ollama local inference API (`POST /api/chat`, no API key required)
//! - Custom OpenAI-compatible endpoints (configurable `base_url`)
//!
//! Security & reliability guarantees:
//! - Credentials are resolved exclusively from `KeychainStore` via `keychain_ref`.
//! - Raw API keys and Authorization headers are redacted from every error string.
//! - Zero automatic retries on non-idempotent completion requests.
//! - Streaming parses SSE / NDJSON chunks incrementally with cooperative cancellation.
//! - Explicit per-request timeouts via `tokio::time::timeout`.

use crate::ai_runtime::{
    is_cancelled, AiProvider, AiProviderConfig, AiRuntimeError, CancellationFlag, ChatMessage,
    ChatRole, CompletionRequest, CompletionResponse, FinishReason, ProviderKind, TokenUsage,
    ToolCall,
};
use crate::keychain::{KeychainStore, SecretNamespace};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

const DEFAULT_OPENAI_BASE: &str = "https://api.openai.com";
const DEFAULT_ANTHROPIC_BASE: &str = "https://api.anthropic.com";
const DEFAULT_GEMINI_BASE: &str = "https://generativelanguage.googleapis.com";
const DEFAULT_OLLAMA_BASE: &str = "http://127.0.0.1:11434";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const MAX_ERROR_BODY_CHARS: usize = 300;
const MAX_STREAM_BUFFER_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub provider: ProviderKind,
    pub model_count: usize,
    pub sample_models: Vec<String>,
    pub detail: String,
}

/// Validates and normalizes a provider base URL (rejects non-HTTP(S), userinfo, or empty strings).
pub fn validate_base_url(raw: &str) -> Result<String, AiRuntimeError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AiRuntimeError::NotConfigured(
            "provider base_url cannot be empty".to_string(),
        ));
    }
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(AiRuntimeError::NotConfigured(format!(
            "invalid base_url \"{trimmed}\": must start with http:// or https://"
        )));
    }
    let after_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or("");
    let authority = after_scheme.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(AiRuntimeError::NotConfigured(
            "invalid base_url authority (empty host or embedded credentials)".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Resolves the effective normalized base URL for a provider configuration.
pub fn resolve_base_url(cfg: &AiProviderConfig) -> Result<String, AiRuntimeError> {
    if let Some(ref custom) = cfg.base_url {
        if !custom.trim().is_empty() {
            return validate_base_url(custom);
        }
    }
    match cfg.kind {
        ProviderKind::OpenAi => Ok(DEFAULT_OPENAI_BASE.to_string()),
        ProviderKind::Anthropic => Ok(DEFAULT_ANTHROPIC_BASE.to_string()),
        ProviderKind::Gemini => Ok(DEFAULT_GEMINI_BASE.to_string()),
        ProviderKind::Ollama => Ok(DEFAULT_OLLAMA_BASE.to_string()),
        ProviderKind::CustomCompatible => Err(AiRuntimeError::NotConfigured(
            "custom_compatible provider requires an explicit base_url".to_string(),
        )),
    }
}

/// Redacts raw secrets and auth header values from error messages before returning or logging.
pub fn redact_secret(text: &str, secret: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(s) = secret.filter(|v| !v.is_empty()) {
        out = out.replace(s, "[REDACTED]");
    }
    // Also scrub common bearer token patterns if echoed by upstream proxies.
    if let Some(idx) = out.to_ascii_lowercase().find("bearer ") {
        let start = idx + 7;
        let end = out[start..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map(|rel| start + rel)
            .unwrap_or(out.len());
        if end > start {
            out.replace_range(start..end, "[REDACTED]");
        }
    }
    if out.chars().count() > MAX_ERROR_BODY_CHARS {
        let truncated: String = out.chars().take(MAX_ERROR_BODY_CHARS).collect();
        format!("{truncated}...")
    } else {
        out
    }
}

/// Resolves a provider's API key exclusively from `KeychainStore` (never from SQLite).
/// Ollama does not require an API key.
pub fn resolve_api_key(
    store: &dyn KeychainStore,
    cfg: &AiProviderConfig,
) -> Result<Option<String>, AiRuntimeError> {
    match cfg.keychain_ref.as_deref().map(str::trim) {
        Some(kref) if !kref.is_empty() => {
            let val = store
                .get(SecretNamespace::Keychain, kref)
                .map_err(|e| AiRuntimeError::NotConfigured(redact_secret(&e, None)))?;
            match val.filter(|v| !v.trim().is_empty()) {
                Some(secret) => Ok(Some(secret)),
                None if cfg.kind == ProviderKind::Ollama => Ok(None),
                None => Err(AiRuntimeError::NotConfigured(format!(
                    "missing credential in OS keychain for ref \"{kref}\""
                ))),
            }
        }
        _ if cfg.kind == ProviderKind::Ollama => Ok(None),
        _ => Err(AiRuntimeError::NotConfigured(format!(
            "provider \"{}\" requires a keychain_ref credential",
            cfg.label
        ))),
    }
}

#[allow(deprecated)]
fn ensure_rustls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, AiRuntimeError> {
    ensure_rustls_provider();
    let timeout = Duration::from_secs(timeout_secs.clamp(5, 300));
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| AiRuntimeError::ProviderError(format!("failed to build HTTP client: {e}")))
}

fn map_http_status(
    status: reqwest::StatusCode,
    body: &str,
    secret: Option<&str>,
) -> AiRuntimeError {
    let msg = format!("HTTP {}: {}", status.as_u16(), redact_secret(body, secret));
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        AiRuntimeError::Unauthorized(msg)
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        AiRuntimeError::RateLimited(msg)
    } else if status == reqwest::StatusCode::REQUEST_TIMEOUT
        || status == reqwest::StatusCode::GATEWAY_TIMEOUT
    {
        AiRuntimeError::Timeout(msg)
    } else {
        AiRuntimeError::ProviderError(msg)
    }
}

fn run_async<F, T>(timeout_secs: u64, fut: F) -> Result<T, AiRuntimeError>
where
    F: std::future::Future<Output = Result<T, AiRuntimeError>>,
{
    let dur = Duration::from_secs(timeout_secs.clamp(5, 300));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AiRuntimeError::ProviderError(format!("failed to initialize runtime: {e}")))?;
    rt.block_on(async {
        tokio::time::timeout(dur, fut)
            .await
            .map_err(|_| AiRuntimeError::Timeout(format!("exceeded {timeout_secs}s timeout")))?
    })
}

/// Builds the appropriate `AiProvider` adapter for `cfg`, resolving credentials from `store`.
pub fn build_provider(
    cfg: AiProviderConfig,
    store: &dyn KeychainStore,
) -> Result<Box<dyn AiProvider>, AiRuntimeError> {
    let base_url = resolve_base_url(&cfg)?;
    let api_key = resolve_api_key(store, &cfg)?;
    let timeout = cfg.timeout_secs.clamp(5, 300);
    match cfg.kind {
        ProviderKind::OpenAi | ProviderKind::CustomCompatible => {
            Ok(Box::new(HttpProviderAdapter {
                kind: cfg.kind,
                base_url,
                api_key,
                timeout_secs: timeout,
            }))
        }
        ProviderKind::Anthropic => Ok(Box::new(HttpProviderAdapter {
            kind: ProviderKind::Anthropic,
            base_url,
            api_key,
            timeout_secs: timeout,
        })),
        ProviderKind::Gemini => Ok(Box::new(HttpProviderAdapter {
            kind: ProviderKind::Gemini,
            base_url,
            api_key,
            timeout_secs: timeout,
        })),
        ProviderKind::Ollama => Ok(Box::new(HttpProviderAdapter {
            kind: ProviderKind::Ollama,
            base_url,
            api_key,
            timeout_secs: timeout,
        })),
    }
}

struct HttpProviderAdapter {
    kind: ProviderKind,
    base_url: String,
    api_key: Option<String>,
    timeout_secs: u64,
}

impl HttpProviderAdapter {
    fn endpoint(&self, model: &str, stream: bool) -> String {
        match self.kind {
            ProviderKind::OpenAi | ProviderKind::CustomCompatible => {
                format!("{}/v1/responses", self.base_url)
            }
            ProviderKind::Anthropic => format!("{}/v1/messages", self.base_url),
            ProviderKind::Gemini => {
                if stream {
                    format!(
                        "{}/v1beta/models/{model}:streamGenerateContent?alt=sse",
                        self.base_url
                    )
                } else {
                    format!("{}/v1beta/models/{model}:generateContent", self.base_url)
                }
            }
            ProviderKind::Ollama => format!("{}/api/chat", self.base_url),
        }
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match (self.kind, self.api_key.as_deref()) {
            (ProviderKind::OpenAi | ProviderKind::CustomCompatible, Some(k)) => req.bearer_auth(k),
            (ProviderKind::Anthropic, Some(k)) => req
                .header("x-api-key", k)
                .header("anthropic-version", ANTHROPIC_VERSION),
            (ProviderKind::Gemini, Some(k)) => req.header("x-goog-api-key", k),
            _ => req,
        }
    }

    fn build_body(&self, req: &CompletionRequest, stream: bool) -> Result<Vec<u8>, AiRuntimeError> {
        let payload = match self.kind {
            ProviderKind::OpenAi | ProviderKind::CustomCompatible => {
                let mut instructions = Vec::new();
                let mut input = Vec::new();
                for m in &req.messages {
                    if m.role == ChatRole::System {
                        instructions.push(m.content.clone());
                    } else {
                        let role = match m.role {
                            ChatRole::User => "user",
                            ChatRole::Assistant => "assistant",
                            ChatRole::Tool => "user",
                            ChatRole::System => "system",
                        };
                        input.push(json!({ "role": role, "content": m.content }));
                    }
                }
                let mut obj = json!({
                    "model": req.model,
                    "input": input,
                    "max_output_tokens": req.max_output_tokens,
                    "stream": stream,
                });
                if !instructions.is_empty() {
                    obj["instructions"] = json!(instructions.join("\n\n"));
                }
                if let Some(t) = req.temperature {
                    obj["temperature"] = json!(t);
                }
                if !req.tools.is_empty() {
                    obj["tools"] = json!(req
                        .tools
                        .iter()
                        .map(|t| json!({
                            "type": "function",
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.input_schema
                        }))
                        .collect::<Vec<_>>());
                }
                obj
            }
            ProviderKind::Anthropic => {
                let mut system = Vec::new();
                let mut messages = Vec::new();
                for m in &req.messages {
                    if m.role == ChatRole::System {
                        system.push(m.content.clone());
                    } else {
                        let role = match m.role {
                            ChatRole::Assistant => "assistant",
                            _ => "user",
                        };
                        messages.push(json!({ "role": role, "content": m.content }));
                    }
                }
                let mut obj = json!({
                    "model": req.model,
                    "messages": messages,
                    "max_tokens": req.max_output_tokens,
                    "stream": stream,
                });
                if !system.is_empty() {
                    obj["system"] = json!(system.join("\n\n"));
                }
                if let Some(t) = req.temperature {
                    obj["temperature"] = json!(t);
                }
                if !req.tools.is_empty() {
                    obj["tools"] = json!(req
                        .tools
                        .iter()
                        .map(|t| json!({
                            "name": t.name,
                            "description": t.description,
                            "input_schema": t.input_schema
                        }))
                        .collect::<Vec<_>>());
                }
                obj
            }
            ProviderKind::Gemini => {
                let mut system_parts = Vec::new();
                let mut contents = Vec::new();
                for m in &req.messages {
                    if m.role == ChatRole::System {
                        system_parts.push(json!({ "text": m.content }));
                    } else {
                        let role = match m.role {
                            ChatRole::Assistant => "model",
                            _ => "user",
                        };
                        contents.push(json!({
                            "role": role,
                            "parts": [{ "text": m.content }]
                        }));
                    }
                }
                let mut gen_cfg = json!({ "maxOutputTokens": req.max_output_tokens });
                if let Some(t) = req.temperature {
                    gen_cfg["temperature"] = json!(t);
                }
                let mut obj = json!({
                    "contents": contents,
                    "generationConfig": gen_cfg,
                });
                if !system_parts.is_empty() {
                    obj["systemInstruction"] = json!({ "parts": system_parts });
                }
                if !req.tools.is_empty() {
                    obj["tools"] = json!([{
                        "functionDeclarations": req.tools.iter().map(|t| json!({
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.input_schema
                        })).collect::<Vec<_>>()
                    }]);
                }
                obj
            }
            ProviderKind::Ollama => {
                let messages: Vec<Value> = req
                    .messages
                    .iter()
                    .map(|m| {
                        let role = match m.role {
                            ChatRole::System => "system",
                            ChatRole::User => "user",
                            ChatRole::Assistant => "assistant",
                            ChatRole::Tool => "tool",
                        };
                        json!({ "role": role, "content": m.content })
                    })
                    .collect();
                let mut obj = json!({
                    "model": req.model,
                    "messages": messages,
                    "stream": stream,
                    "options": {
                        "num_predict": req.max_output_tokens
                    }
                });
                if !req.tools.is_empty() {
                    obj["tools"] = json!(req
                        .tools
                        .iter()
                        .map(|t| json!({
                            "type": "function",
                            "function": {
                                "name": t.name,
                                "description": t.description,
                                "parameters": t.input_schema
                            }
                        }))
                        .collect::<Vec<_>>());
                }
                obj
            }
        };
        serde_json::to_vec(&payload)
            .map_err(|e| AiRuntimeError::ProviderError(format!("failed to serialize request: {e}")))
    }

    fn parse_completion_json(
        &self,
        model: &str,
        bytes: &[u8],
    ) -> Result<CompletionResponse, AiRuntimeError> {
        let v: Value = serde_json::from_slice(bytes).map_err(|e| {
            AiRuntimeError::InvalidResponse(format!(
                "malformed JSON from {}: {e}",
                self.kind.as_str()
            ))
        })?;
        match self.kind {
            ProviderKind::OpenAi | ProviderKind::CustomCompatible => {
                parse_openai_response(&v, model)
            }
            ProviderKind::Anthropic => parse_anthropic_response(&v, model),
            ProviderKind::Gemini => parse_gemini_response(&v, model),
            ProviderKind::Ollama => parse_ollama_response(&v, model),
        }
    }
}

impl AiProvider for HttpProviderAdapter {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn complete(
        &self,
        req: &CompletionRequest,
        cancel: &CancellationFlag,
    ) -> Result<CompletionResponse, AiRuntimeError> {
        if is_cancelled(cancel) {
            return Err(AiRuntimeError::Cancelled("cancelled before request".into()));
        }
        let body_bytes = self.build_body(req, false)?;
        let url = self.endpoint(&req.model, false);
        let secret = self.api_key.as_deref();
        run_async(self.timeout_secs, async {
            let client = build_http_client(self.timeout_secs)?;
            let builder = self
                .apply_auth(client.post(&url))
                .header("content-type", "application/json")
                .body(body_bytes);
            let resp = builder.send().await.map_err(|e| {
                if e.is_timeout() {
                    AiRuntimeError::Timeout(redact_secret(&e.to_string(), secret))
                } else {
                    AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret))
                }
            })?;
            if is_cancelled(cancel) {
                return Err(AiRuntimeError::Cancelled("cancelled after response".into()));
            }
            let status = resp.status();
            let bytes = resp.bytes().await.map_err(|e| {
                AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret))
            })?;
            if !status.is_success() {
                return Err(map_http_status(
                    status,
                    &String::from_utf8_lossy(&bytes),
                    secret,
                ));
            }
            self.parse_completion_json(&req.model, &bytes)
        })
    }

    fn complete_streaming(
        &self,
        req: &CompletionRequest,
        cancel: &CancellationFlag,
        on_delta: &mut (dyn FnMut(&str) + Send),
    ) -> Result<CompletionResponse, AiRuntimeError> {
        if is_cancelled(cancel) {
            return Err(AiRuntimeError::Cancelled("cancelled before stream".into()));
        }
        let body_bytes = self.build_body(req, true)?;
        let url = self.endpoint(&req.model, true);
        let secret = self.api_key.as_deref();
        run_async(self.timeout_secs, async {
            let client = build_http_client(self.timeout_secs)?;
            let builder = self
                .apply_auth(client.post(&url))
                .header("content-type", "application/json")
                .body(body_bytes);
            let resp = builder.send().await.map_err(|e| {
                if e.is_timeout() {
                    AiRuntimeError::Timeout(redact_secret(&e.to_string(), secret))
                } else {
                    AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret))
                }
            })?;
            let status = resp.status();
            if !status.is_success() {
                let err_bytes = resp.bytes().await.unwrap_or_default();
                return Err(map_http_status(
                    status,
                    &String::from_utf8_lossy(&err_bytes),
                    secret,
                ));
            }

            let mut stream = resp.bytes_stream();
            let mut buffer = String::new();
            let mut acc_text = String::new();
            let mut tool_calls = Vec::new();
            let mut usage = TokenUsage::default();
            let mut finish_reason = FinishReason::Stop;
            let mut provider_model = req.model.clone();
            let mut saw_terminal = false;

            while let Some(chunk_res) = stream.next().await {
                if is_cancelled(cancel) {
                    return Err(AiRuntimeError::Cancelled("stream cancelled".into()));
                }
                let chunk = chunk_res.map_err(|e| {
                    AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret))
                })?;
                if buffer.len() + chunk.len() > MAX_STREAM_BUFFER_BYTES {
                    return Err(AiRuntimeError::InvalidResponse(
                        "stream event buffer exceeded safety limit".to_string(),
                    ));
                }
                buffer.push_str(&String::from_utf8_lossy(&chunk));

                while let Some(nl_pos) = buffer.find('\n') {
                    let line = buffer[..nl_pos].trim_end_matches('\r').trim().to_string();
                    buffer.drain(..=nl_pos);
                    if line.is_empty() || line.starts_with(':') {
                        continue;
                    }
                    let payload = if self.kind == ProviderKind::Ollama {
                        line.as_str()
                    } else if let Some(d) = line.strip_prefix("data:") {
                        d.trim()
                    } else {
                        continue;
                    };
                    if payload == "[DONE]" {
                        saw_terminal = true;
                        continue;
                    }
                    let Ok(ev) = serde_json::from_str::<Value>(payload) else {
                        continue;
                    };
                    process_stream_event(
                        self.kind,
                        &ev,
                        &mut acc_text,
                        &mut tool_calls,
                        &mut usage,
                        &mut finish_reason,
                        &mut provider_model,
                        &mut saw_terminal,
                        on_delta,
                    );
                }
            }

            if !saw_terminal && acc_text.is_empty() && tool_calls.is_empty() {
                return Err(AiRuntimeError::InvalidResponse(format!(
                    "stream from {} ended unexpectedly before producing output",
                    self.kind.as_str()
                )));
            }
            if !tool_calls.is_empty() {
                finish_reason = FinishReason::ToolCalls;
            }
            if usage.total_tokens == 0 {
                usage.total_tokens = usage.input_tokens.saturating_add(usage.output_tokens);
            }
            Ok(CompletionResponse {
                message: ChatMessage {
                    role: ChatRole::Assistant,
                    content: acc_text,
                    tool_calls,
                    tool_call_id: None,
                },
                finish_reason,
                usage,
                provider_model,
            })
        })
    }
}

#[allow(clippy::too_many_arguments)]
fn process_stream_event(
    kind: ProviderKind,
    ev: &Value,
    acc_text: &mut String,
    tool_calls: &mut Vec<ToolCall>,
    usage: &mut TokenUsage,
    finish_reason: &mut FinishReason,
    provider_model: &mut String,
    saw_terminal: &mut bool,
    on_delta: &mut (dyn FnMut(&str) + Send),
) {
    match kind {
        ProviderKind::OpenAi | ProviderKind::CustomCompatible => {
            let etype = ev.get("type").and_then(Value::as_str).unwrap_or("");
            if etype == "response.output_text.delta" {
                if let Some(d) = ev.get("delta").and_then(Value::as_str) {
                    acc_text.push_str(d);
                    on_delta(d);
                }
            } else if etype == "response.completed" {
                *saw_terminal = true;
                if let Some(r) = ev.get("response") {
                    if let Some(m) = r.get("model").and_then(Value::as_str) {
                        *provider_model = m.to_string();
                    }
                    if let Some(u) = r.get("usage") {
                        usage.input_tokens =
                            u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0) as u32;
                        usage.output_tokens =
                            u.get("output_tokens").and_then(Value::as_u64).unwrap_or(0) as u32;
                        usage.total_tokens = u
                            .get("total_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or((usage.input_tokens + usage.output_tokens) as u64)
                            as u32;
                    }
                }
            } else if etype == "response.output_item.done" {
                if let Some(item) = ev.get("item") {
                    if item.get("type").and_then(Value::as_str) == Some("function_call") {
                        let args_raw = item
                            .get("arguments")
                            .and_then(Value::as_str)
                            .unwrap_or("{}");
                        tool_calls.push(ToolCall {
                            id: item
                                .get("call_id")
                                .or_else(|| item.get("id"))
                                .and_then(Value::as_str)
                                .unwrap_or("call")
                                .to_string(),
                            name: item
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            arguments: serde_json::from_str(args_raw).unwrap_or_else(|_| json!({})),
                        });
                    }
                }
            }
        }
        ProviderKind::Anthropic => {
            let etype = ev.get("type").and_then(Value::as_str).unwrap_or("");
            if etype == "content_block_delta" {
                if let Some(d) = ev
                    .get("delta")
                    .and_then(|d| d.get("text"))
                    .and_then(Value::as_str)
                {
                    acc_text.push_str(d);
                    on_delta(d);
                }
            } else if etype == "message_start" {
                if let Some(msg) = ev.get("message") {
                    if let Some(m) = msg.get("model").and_then(Value::as_str) {
                        *provider_model = m.to_string();
                    }
                    if let Some(in_tok) = msg
                        .get("usage")
                        .and_then(|u| u.get("input_tokens"))
                        .and_then(Value::as_u64)
                    {
                        usage.input_tokens = in_tok as u32;
                    }
                }
            } else if etype == "message_delta" {
                if let Some(out_tok) = ev
                    .get("usage")
                    .and_then(|u| u.get("output_tokens"))
                    .and_then(Value::as_u64)
                {
                    usage.output_tokens = out_tok as u32;
                }
                if ev
                    .get("delta")
                    .and_then(|d| d.get("stop_reason"))
                    .and_then(Value::as_str)
                    == Some("max_tokens")
                {
                    *finish_reason = FinishReason::MaxTokens;
                }
            } else if etype == "message_stop" {
                *saw_terminal = true;
            }
        }
        ProviderKind::Gemini => {
            if let Some(cands) = ev.get("candidates").and_then(Value::as_array) {
                for cand in cands {
                    if cand.get("finishReason").is_some() {
                        *saw_terminal = true;
                    }
                    if let Some(parts) = cand
                        .get("content")
                        .and_then(|c| c.get("parts"))
                        .and_then(Value::as_array)
                    {
                        for p in parts {
                            if let Some(t) = p.get("text").and_then(Value::as_str) {
                                acc_text.push_str(t);
                                on_delta(t);
                            }
                            if let Some(fc) = p.get("functionCall") {
                                tool_calls.push(ToolCall {
                                    id: fc
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("call")
                                        .to_string(),
                                    name: fc
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    arguments: fc.get("args").cloned().unwrap_or_else(|| json!({})),
                                });
                            }
                        }
                    }
                }
            }
            if let Some(u) = ev.get("usageMetadata") {
                usage.input_tokens =
                    u.get("promptTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input_tokens as u64) as u32;
                usage.output_tokens =
                    u.get("candidatesTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.output_tokens as u64) as u32;
                usage.total_tokens = u
                    .get("totalTokenCount")
                    .and_then(Value::as_u64)
                    .unwrap_or((usage.input_tokens + usage.output_tokens) as u64)
                    as u32;
            }
        }
        ProviderKind::Ollama => {
            if let Some(m) = ev.get("model").and_then(Value::as_str) {
                *provider_model = m.to_string();
            }
            if let Some(t) = ev
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
            {
                if !t.is_empty() {
                    acc_text.push_str(t);
                    on_delta(t);
                }
            }
            if ev.get("done").and_then(Value::as_bool) == Some(true) {
                *saw_terminal = true;
                usage.input_tokens = ev
                    .get("prompt_eval_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32;
                usage.output_tokens =
                    ev.get("eval_count").and_then(Value::as_u64).unwrap_or(0) as u32;
                usage.total_tokens = usage.input_tokens.saturating_add(usage.output_tokens);
            }
        }
    }
}

fn parse_openai_response(
    v: &Value,
    fallback_model: &str,
) -> Result<CompletionResponse, AiRuntimeError> {
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    let output = v.get("output").and_then(Value::as_array).ok_or_else(|| {
        AiRuntimeError::InvalidResponse("OpenAI Responses payload missing \"output\" array".into())
    })?;
    for item in output {
        match item.get("type").and_then(Value::as_str) {
            Some("message") => {
                if let Some(contents) = item.get("content").and_then(Value::as_array) {
                    for c in contents {
                        if let Some(t) = c.get("text").and_then(Value::as_str) {
                            text.push_str(t);
                        }
                    }
                }
            }
            Some("function_call") => {
                let args_raw = item
                    .get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or("{}");
                tool_calls.push(ToolCall {
                    id: item
                        .get("call_id")
                        .or_else(|| item.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("call")
                        .to_string(),
                    name: item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    arguments: serde_json::from_str(args_raw).unwrap_or_else(|_| json!({})),
                });
            }
            _ => {}
        }
    }
    let u = v.get("usage");
    let input_tokens = u
        .and_then(|x| x.get("input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let output_tokens = u
        .and_then(|x| x.get("output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let total_tokens = u
        .and_then(|x| x.get("total_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or((input_tokens + output_tokens) as u64) as u32;
    let finish_reason = if !tool_calls.is_empty() {
        FinishReason::ToolCalls
    } else if v.get("status").and_then(Value::as_str) == Some("incomplete") {
        FinishReason::MaxTokens
    } else {
        FinishReason::Stop
    };
    Ok(CompletionResponse {
        message: ChatMessage {
            role: ChatRole::Assistant,
            content: text,
            tool_calls,
            tool_call_id: None,
        },
        finish_reason,
        usage: TokenUsage {
            input_tokens,
            output_tokens,
            total_tokens,
            estimated_cost_usd: 0.0,
        },
        provider_model: v
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(fallback_model)
            .to_string(),
    })
}

fn parse_anthropic_response(
    v: &Value,
    fallback_model: &str,
) -> Result<CompletionResponse, AiRuntimeError> {
    let content = v.get("content").and_then(Value::as_array).ok_or_else(|| {
        AiRuntimeError::InvalidResponse("Anthropic payload missing \"content\" array".into())
    })?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    for block in content {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
            }
            Some("tool_use") => {
                tool_calls.push(ToolCall {
                    id: block
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("tool_use")
                        .to_string(),
                    name: block
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    arguments: block.get("input").cloned().unwrap_or_else(|| json!({})),
                });
            }
            _ => {}
        }
    }
    let u = v.get("usage");
    let input_tokens = u
        .and_then(|x| x.get("input_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let output_tokens = u
        .and_then(|x| x.get("output_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let finish_reason = match v.get("stop_reason").and_then(Value::as_str) {
        Some("tool_use") => FinishReason::ToolCalls,
        Some("max_tokens") => FinishReason::MaxTokens,
        _ => FinishReason::Stop,
    };
    Ok(CompletionResponse {
        message: ChatMessage {
            role: ChatRole::Assistant,
            content: text,
            tool_calls,
            tool_call_id: None,
        },
        finish_reason,
        usage: TokenUsage {
            input_tokens,
            output_tokens,
            total_tokens: input_tokens.saturating_add(output_tokens),
            estimated_cost_usd: 0.0,
        },
        provider_model: v
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(fallback_model)
            .to_string(),
    })
}

fn parse_gemini_response(
    v: &Value,
    fallback_model: &str,
) -> Result<CompletionResponse, AiRuntimeError> {
    let candidates = v
        .get("candidates")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiRuntimeError::InvalidResponse("Gemini payload missing \"candidates\" array".into())
        })?;
    let mut text = String::new();
    let mut tool_calls = Vec::new();
    if let Some(first) = candidates.first() {
        if let Some(parts) = first
            .get("content")
            .and_then(|c| c.get("parts"))
            .and_then(Value::as_array)
        {
            for p in parts {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    text.push_str(t);
                }
                if let Some(fc) = p.get("functionCall") {
                    tool_calls.push(ToolCall {
                        id: fc
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("call")
                            .to_string(),
                        name: fc
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        arguments: fc.get("args").cloned().unwrap_or_else(|| json!({})),
                    });
                }
            }
        }
    }
    let u = v.get("usageMetadata");
    let input_tokens = u
        .and_then(|x| x.get("promptTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let output_tokens = u
        .and_then(|x| x.get("candidatesTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let total_tokens = u
        .and_then(|x| x.get("totalTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or((input_tokens + output_tokens) as u64) as u32;
    let finish_reason = if !tool_calls.is_empty() {
        FinishReason::ToolCalls
    } else {
        FinishReason::Stop
    };
    Ok(CompletionResponse {
        message: ChatMessage {
            role: ChatRole::Assistant,
            content: text,
            tool_calls,
            tool_call_id: None,
        },
        finish_reason,
        usage: TokenUsage {
            input_tokens,
            output_tokens,
            total_tokens,
            estimated_cost_usd: 0.0,
        },
        provider_model: fallback_model.to_string(),
    })
}

fn parse_ollama_response(
    v: &Value,
    fallback_model: &str,
) -> Result<CompletionResponse, AiRuntimeError> {
    let msg = v.get("message").ok_or_else(|| {
        AiRuntimeError::InvalidResponse("Ollama payload missing \"message\" object".into())
    })?;
    let text = msg
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut tool_calls = Vec::new();
    if let Some(tcs) = msg.get("tool_calls").and_then(Value::as_array) {
        for (idx, tc) in tcs.iter().enumerate() {
            if let Some(f) = tc.get("function") {
                tool_calls.push(ToolCall {
                    id: format!("ollama-call-{idx}"),
                    name: f
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    arguments: f.get("arguments").cloned().unwrap_or_else(|| json!({})),
                });
            }
        }
    }
    let input_tokens = v
        .get("prompt_eval_count")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let output_tokens = v.get("eval_count").and_then(Value::as_u64).unwrap_or(0) as u32;
    Ok(CompletionResponse {
        message: ChatMessage {
            role: ChatRole::Assistant,
            content: text,
            tool_calls: tool_calls.clone(),
            tool_call_id: None,
        },
        finish_reason: if tool_calls.is_empty() {
            FinishReason::Stop
        } else {
            FinishReason::ToolCalls
        },
        usage: TokenUsage {
            input_tokens,
            output_tokens,
            total_tokens: input_tokens.saturating_add(output_tokens),
            estimated_cost_usd: 0.0,
        },
        provider_model: v
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(fallback_model)
            .to_string(),
    })
}

/// Discovers available models from the provider's native read-only listing endpoint.
pub fn list_models(
    cfg: &AiProviderConfig,
    store: &dyn KeychainStore,
) -> Result<Vec<String>, AiRuntimeError> {
    let base_url = resolve_base_url(cfg)?;
    let api_key = resolve_api_key(store, cfg)?;
    let adapter = HttpProviderAdapter {
        kind: cfg.kind,
        base_url: base_url.clone(),
        api_key: api_key.clone(),
        timeout_secs: cfg.timeout_secs.clamp(5, 60),
    };
    let url = match cfg.kind {
        ProviderKind::OpenAi | ProviderKind::CustomCompatible | ProviderKind::Anthropic => {
            format!("{base_url}/v1/models")
        }
        ProviderKind::Gemini => format!("{base_url}/v1beta/models"),
        ProviderKind::Ollama => format!("{base_url}/api/tags"),
    };
    let secret = api_key.as_deref();
    run_async(adapter.timeout_secs, async {
        let client = build_http_client(adapter.timeout_secs)?;
        let resp = adapter
            .apply_auth(client.get(&url))
            .send()
            .await
            .map_err(|e| AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret)))?;
        let status = resp.status();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AiRuntimeError::ProviderError(redact_secret(&e.to_string(), secret)))?;
        if !status.is_success() {
            return Err(map_http_status(
                status,
                &String::from_utf8_lossy(&bytes),
                secret,
            ));
        }
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| {
            AiRuntimeError::InvalidResponse(format!("malformed model list JSON: {e}"))
        })?;
        let mut models = Vec::new();
        match cfg.kind {
            ProviderKind::OpenAi | ProviderKind::CustomCompatible | ProviderKind::Anthropic => {
                if let Some(arr) = v.get("data").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(id) = item.get("id").and_then(Value::as_str) {
                            models.push(id.to_string());
                        }
                    }
                }
            }
            ProviderKind::Gemini => {
                if let Some(arr) = v.get("models").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(name) = item.get("name").and_then(Value::as_str) {
                            models.push(name.trim_start_matches("models/").to_string());
                        }
                    }
                }
            }
            ProviderKind::Ollama => {
                if let Some(arr) = v.get("models").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(name) = item.get("name").and_then(Value::as_str) {
                            models.push(name.to_string());
                        }
                    }
                }
            }
        }
        models.sort();
        Ok(models)
    })
}

/// Tests provider connectivity and credentials using the read-only model listing endpoint
/// (zero token cost, idempotent).
pub fn test_connection(
    cfg: &AiProviderConfig,
    store: &dyn KeychainStore,
) -> Result<ConnectionTestResult, AiRuntimeError> {
    let models = list_models(cfg, store)?;
    let count = models.len();
    let sample = models.into_iter().take(5).collect();
    Ok(ConnectionTestResult {
        ok: true,
        provider: cfg.kind,
        model_count: count,
        sample_models: sample,
        detail: format!("Connected to {} ({count} models discovered)", cfg.label),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_runtime::{enforce_budget, new_cancellation_flag, ExecutionBudget};
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::Ordering;
    use std::sync::Mutex;
    use std::thread;

    #[derive(Default)]
    struct MockKeychainStore {
        entries: Mutex<HashMap<String, String>>,
    }

    impl KeychainStore for MockKeychainStore {
        fn get(&self, _ns: SecretNamespace, key: &str) -> Result<Option<String>, String> {
            Ok(self.entries.lock().unwrap().get(key).cloned())
        }
        fn set(&self, _ns: SecretNamespace, key: &str, value: &str) -> Result<(), String> {
            self.entries
                .lock()
                .unwrap()
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn delete(&self, _ns: SecretNamespace, key: &str) -> Result<(), String> {
            self.entries.lock().unwrap().remove(key);
            Ok(())
        }
    }

    fn spawn_mock_server(status: &str, content_type: &str, body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let status = status.to_string();
        let content_type = content_type.to_string();
        let body = body.to_string();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        format!("http://127.0.0.1:{port}")
    }

    fn base_cfg(kind: ProviderKind, base_url: String, kref: Option<&str>) -> AiProviderConfig {
        AiProviderConfig {
            id: format!("test-{}", kind.as_str()),
            kind,
            label: kind.as_str().to_string(),
            base_url: Some(base_url),
            model: "test-model".into(),
            enabled: true,
            timeout_secs: 10,
            max_output_tokens: 256,
            keychain_ref: kref.map(str::to_string),
            created_ms: 0,
            updated_ms: 0,
        }
    }

    fn sample_req() -> CompletionRequest {
        CompletionRequest {
            model: "test-model".into(),
            messages: vec![
                ChatMessage {
                    role: ChatRole::System,
                    content: "You are concise.".into(),
                    tool_calls: vec![],
                    tool_call_id: None,
                },
                ChatMessage {
                    role: ChatRole::User,
                    content: "Ping".into(),
                    tool_calls: vec![],
                    tool_call_id: None,
                },
            ],
            tools: vec![],
            max_output_tokens: 128,
            temperature: Some(0.1),
        }
    }

    #[test]
    fn secret_redaction_and_base_url_validation() {
        let scrubbed = redact_secret(
            "upstream rejected sk-supersecret123 with Bearer tok_abc999",
            Some("sk-supersecret123"),
        );
        assert!(!scrubbed.contains("sk-supersecret123"));
        assert!(!scrubbed.contains("tok_abc999"));
        assert!(scrubbed.contains("[REDACTED]"));

        assert!(validate_base_url("https://api.openai.com/").is_ok());
        assert!(validate_base_url("http://127.0.0.1:11434").is_ok());
        assert!(validate_base_url("ftp://bad.host").is_err());
        assert!(validate_base_url("https://user:pass@api.openai.com").is_err());
    }

    #[test]
    fn all_four_adapters_satisfy_shared_runtime_contract_and_normalize_usage() {
        let store = MockKeychainStore::default();
        store
            .set(SecretNamespace::Keychain, "k-test", "sk-secret-value")
            .unwrap();
        let cancel = new_cancellation_flag();
        let budget = ExecutionBudget::default();

        let cases = vec![
            (
                ProviderKind::OpenAi,
                Some("k-test"),
                r#"{"model":"gpt-4o-mini","status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"openai-ok"}]},{"type":"function_call","call_id":"c1","name":"search_notes","arguments":"{\"q\":\"rust\"}"}],"usage":{"input_tokens":12,"output_tokens":8,"total_tokens":20}}"#,
                "openai-ok",
            ),
            (
                ProviderKind::Anthropic,
                Some("k-test"),
                r#"{"model":"claude-3-5-sonnet","stop_reason":"tool_use","content":[{"type":"text","text":"anthropic-ok"},{"type":"tool_use","id":"t1","name":"search_notes","input":{"q":"rust"}}],"usage":{"input_tokens":15,"output_tokens":9}}"#,
                "anthropic-ok",
            ),
            (
                ProviderKind::Gemini,
                Some("k-test"),
                r#"{"candidates":[{"content":{"parts":[{"text":"gemini-ok"},{"functionCall":{"name":"search_notes","args":{"q":"rust"}}}]}}],"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":6,"totalTokenCount":16}}"#,
                "gemini-ok",
            ),
            (
                ProviderKind::Ollama,
                None, // Ollama requires no API key
                r#"{"model":"llama3.2","message":{"role":"assistant","content":"ollama-ok","tool_calls":[{"function":{"name":"search_notes","arguments":{"q":"rust"}}}]},"prompt_eval_count":11,"eval_count":7,"done":true}"#,
                "ollama-ok",
            ),
        ];

        for (kind, kref, body, expected_text) in cases {
            let url = spawn_mock_server("200 OK", "application/json", body);
            let cfg = base_cfg(kind, url, kref);
            let provider = build_provider(cfg, &store).unwrap();
            let resp = provider.complete(&sample_req(), &cancel).unwrap();
            assert_eq!(resp.message.content, expected_text);
            assert_eq!(resp.finish_reason, FinishReason::ToolCalls);
            assert_eq!(resp.message.tool_calls.len(), 1);
            assert_eq!(resp.message.tool_calls[0].name, "search_notes");
            assert!(resp.usage.total_tokens > 0);
            assert!(enforce_budget(&budget, 1, &resp.usage).is_ok());
        }
    }

    #[test]
    fn streaming_delivers_incremental_deltas_and_rejects_empty_interrupted_streams() {
        let store = MockKeychainStore::default();
        store
            .set(SecretNamespace::Keychain, "k-stream", "sk-stream-key")
            .unwrap();
        let cancel = new_cancellation_flag();

        // OpenAI SSE stream
        let sse_body = concat!(
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"Hel\"}\n\n",
            "data: {\"type\":\"response.output_text.delta\",\"delta\":\"lo\"}\n\n",
            "data: {\"type\":\"response.completed\",\"response\":{\"model\":\"gpt-4o-mini\",\"usage\":{\"input_tokens\":5,\"output_tokens\":2,\"total_tokens\":7}}}\n\n"
        );
        let url = spawn_mock_server("200 OK", "text/event-stream", sse_body);
        let provider = build_provider(
            base_cfg(ProviderKind::OpenAi, url, Some("k-stream")),
            &store,
        )
        .unwrap();
        let mut chunks = Vec::new();
        let resp = provider
            .complete_streaming(&sample_req(), &cancel, &mut |d| chunks.push(d.to_string()))
            .unwrap();
        assert_eq!(chunks, vec!["Hel", "lo"]);
        assert_eq!(resp.message.content, "Hello");
        assert_eq!(resp.usage.total_tokens, 7);

        // Ollama NDJSON stream (no API key)
        let ndjson = concat!(
            "{\"model\":\"llama3.2\",\"message\":{\"content\":\"Local \"},\"done\":false}\n",
            "{\"model\":\"llama3.2\",\"message\":{\"content\":\"AI\"},\"done\":true,\"prompt_eval_count\":4,\"eval_count\":2}\n"
        );
        let ollama_url = spawn_mock_server("200 OK", "application/x-ndjson", ndjson);
        let ollama =
            build_provider(base_cfg(ProviderKind::Ollama, ollama_url, None), &store).unwrap();
        let mut o_chunks = Vec::new();
        let o_resp = ollama
            .complete_streaming(&sample_req(), &cancel, &mut |d| {
                o_chunks.push(d.to_string())
            })
            .unwrap();
        assert_eq!(o_chunks, vec!["Local ", "AI"]);
        assert_eq!(o_resp.message.content, "Local AI");
        assert_eq!(o_resp.usage.total_tokens, 6);

        // Interrupted empty stream must fail with InvalidResponse.
        let empty_url = spawn_mock_server("200 OK", "text/event-stream", "");
        let empty_provider = build_provider(
            base_cfg(ProviderKind::Anthropic, empty_url, Some("k-stream")),
            &store,
        )
        .unwrap();
        assert!(matches!(
            empty_provider.complete_streaming(&sample_req(), &cancel, &mut |_| {}),
            Err(AiRuntimeError::InvalidResponse(_))
        ));
    }

    #[test]
    fn maps_auth_rate_limit_malformed_json_and_cancellation() {
        let store = MockKeychainStore::default();
        let raw_secret = "sk-do-not-leak-999";
        store
            .set(SecretNamespace::Keychain, "k-err", raw_secret)
            .unwrap();
        let cancel = new_cancellation_flag();

        // 401 Unauthorized (with secret echoed back — must be redacted!)
        let url_401 = spawn_mock_server(
            "401 Unauthorized",
            "application/json",
            &format!("{{\"error\":\"bad key {raw_secret}\"}}"),
        );
        let p401 = build_provider(
            base_cfg(ProviderKind::OpenAi, url_401, Some("k-err")),
            &store,
        )
        .unwrap();
        let err_401 = p401.complete(&sample_req(), &cancel).unwrap_err();
        assert!(matches!(err_401, AiRuntimeError::Unauthorized(_)));
        assert!(!err_401.to_string().contains(raw_secret));

        // 429 Rate limited
        let url_429 = spawn_mock_server(
            "429 Too Many Requests",
            "application/json",
            "{\"error\":\"slow down\"}",
        );
        let p429 = build_provider(
            base_cfg(ProviderKind::Anthropic, url_429, Some("k-err")),
            &store,
        )
        .unwrap();
        assert!(matches!(
            p429.complete(&sample_req(), &cancel),
            Err(AiRuntimeError::RateLimited(_))
        ));

        // Malformed JSON
        let url_bad = spawn_mock_server("200 OK", "application/json", "{not-json");
        let pbad = build_provider(
            base_cfg(ProviderKind::Gemini, url_bad, Some("k-err")),
            &store,
        )
        .unwrap();
        assert!(matches!(
            pbad.complete(&sample_req(), &cancel),
            Err(AiRuntimeError::InvalidResponse(_))
        ));

        // Pre-cancelled execution
        let url_ok = spawn_mock_server("200 OK", "application/json", "{}");
        let pc = build_provider(base_cfg(ProviderKind::Ollama, url_ok, None), &store).unwrap();
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            pc.complete(&sample_req(), &cancel),
            Err(AiRuntimeError::Cancelled(_))
        ));
    }

    #[test]
    fn model_discovery_and_connection_test_work_for_all_providers() {
        let store = MockKeychainStore::default();
        store
            .set(SecretNamespace::Keychain, "k-list", "sk-list")
            .unwrap();

        let oai_url = spawn_mock_server(
            "200 OK",
            "application/json",
            r#"{"data":[{"id":"gpt-4o"},{"id":"gpt-4o-mini"}]}"#,
        );
        let res = test_connection(
            &base_cfg(ProviderKind::OpenAi, oai_url, Some("k-list")),
            &store,
        )
        .unwrap();
        assert!(res.ok);
        assert_eq!(res.model_count, 2);

        let gem_url = spawn_mock_server(
            "200 OK",
            "application/json",
            r#"{"models":[{"name":"models/gemini-2.0-flash"}]}"#,
        );
        let gem_models = list_models(
            &base_cfg(ProviderKind::Gemini, gem_url, Some("k-list")),
            &store,
        )
        .unwrap();
        assert_eq!(gem_models, vec!["gemini-2.0-flash"]);

        let ol_url = spawn_mock_server(
            "200 OK",
            "application/json",
            r#"{"models":[{"name":"llama3.2:latest"}]}"#,
        );
        let ol_models = list_models(&base_cfg(ProviderKind::Ollama, ol_url, None), &store).unwrap();
        assert_eq!(ol_models, vec!["llama3.2:latest"]);
    }
}
