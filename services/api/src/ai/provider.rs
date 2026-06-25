//! The model boundary, behind a trait.
//!
//! Everything above this file (the three features in [`super`]) speaks only to
//! the [`AiProvider`] trait: build a prompt, get back the model's text. That
//! makes the features testable without a network or an API key — the test suite
//! swaps in a stub provider, and the app always has the deterministic
//! [`MockProvider`] as a final safety net.
//!
//! ## A key-less, self-healing provider chain
//!
//! forge runs against **free, key-less** AI endpoints by default. None of them
//! is reliable on its own, so the production setup is a [`FallbackProvider`]: a
//! prioritized list of providers tried in order. If the first is down, rate
//! limited, or returns garbage, the next is tried, and so on. The list ends with
//! [`MockProvider`], which never fails — so an AI request *always* returns
//! something usable, even fully offline (e.g. in CI or this sandbox).
//!
//! The concrete providers:
//! * [`OpenAiCompatProvider`] — a generic client for any OpenAI-compatible
//!   `chat/completions` endpoint. The default chain wires up five key-less
//!   models across three independent backends (Pollinations, g4f.dev, a local
//!   Ollama), so the failure of any one backend doesn't take the others with it.
//! * [`AnthropicProvider`] — kept for anyone who *does* set `ANTHROPIC_API_KEY`;
//!   when present it's prepended to the chain. The key never leaves the server.
//! * [`MockProvider`] — deterministic, grounded fixtures derived from the
//!   request context, so the whole UI works offline and CI needs no key.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::time::Duration;

use axum::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::config::{AnthropicConfig, Config};
use crate::error::AppError;

/// Which feature a prompt belongs to. The HTTP providers ignore this; the mock
/// uses it to pick which kind of fixture to synthesize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiFeature {
    BrainDump,
    Triage,
    Risk,
    /// Summarize what a merged GitHub PR changed (Phase 5 integration).
    Summary,
}

/// One request to the model. `system` + `user` are the prompt; `schema`, when
/// set, describes the exact JSON the response must be (enforced natively by
/// Anthropic, and appended to the prompt as an instruction for the OpenAI-compat
/// providers, which don't support structured outputs). `context` carries the
/// structured inputs the mock provider needs to produce grounded fixtures (the
/// HTTP providers never read it). `cache_key`, when set, makes [`AiEngine`]
/// memoize the response.
pub struct AiPrompt {
    pub feature: AiFeature,
    pub system: String,
    pub user: String,
    pub max_tokens: u32,
    pub schema: Option<Value>,
    pub context: Value,
    pub cache_key: Option<String>,
}

/// A model response plus the name of the provider that actually produced it.
/// With a [`FallbackProvider`] the answering provider isn't known until the
/// call returns, so it's reported here (and surfaced to the UI as the `provider`
/// field) rather than read statically off the engine.
#[derive(Clone)]
pub struct Completion {
    pub text: String,
    pub provider: &'static str,
}

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// The provider could not be reached or returned a transport-level error.
    #[error("the AI service is unavailable right now")]
    Unavailable,
    /// The model declined the request (e.g. a safety refusal).
    #[error("the AI model declined to answer this request")]
    Refused,
    /// The model returned a non-2xx status.
    #[error("the AI service returned an error")]
    BadStatus,
}

impl From<AiError> for AppError {
    fn from(err: AiError) -> Self {
        // The detail is safe to surface — none of these carry secrets or raw
        // upstream payloads.
        AppError::Upstream(err.to_string())
    }
}

pub type AiResult<T> = Result<T, AiError>;

/// The mockable seam over whatever language model is in use.
#[async_trait]
pub trait AiProvider: Send + Sync {
    /// Run one completion and return the model's text output (expected to be
    /// the JSON described by `prompt.schema`).
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion>;
    /// A short label for logs and the `provider` field on responses.
    fn name(&self) -> &'static str;
}

/// Wraps a provider with a small in-memory response cache. Features call
/// `engine.complete(..)`; identical inputs (same `cache_key`) return the cached
/// completion without hitting the model again.
pub struct AiEngine {
    provider: Box<dyn AiProvider>,
    cache: Mutex<HashMap<u64, Completion>>,
}

impl AiEngine {
    pub fn new(provider: Box<dyn AiProvider>) -> Self {
        Self {
            provider,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Build the provider chain from configuration.
    ///
    /// * `ai_offline` → just the deterministic mock (fast, no network — this is
    ///   what the integration suite and CI use).
    /// * otherwise → a [`FallbackProvider`]: an optional Anthropic link (only if
    ///   a key is set), then the five free key-less models, then the mock as a
    ///   guaranteed final fallback.
    pub fn from_config(config: &Config) -> Self {
        if config.ai_offline {
            return Self::new(Box::new(MockProvider));
        }

        let mut providers: Vec<Box<dyn AiProvider>> = Vec::new();
        if let Some(cfg) = &config.anthropic {
            providers.push(Box::new(AnthropicProvider::new(cfg.clone())));
        }
        providers.extend(default_free_providers());
        // Final safety net: the mock never fails, so a request always resolves.
        providers.push(Box::new(MockProvider));
        Self::new(Box::new(FallbackProvider::new(providers)))
    }

    /// The nominal provider name (the head of the chain). Per-request, prefer
    /// the `provider` on the returned [`Completion`], which names whichever
    /// provider actually answered.
    pub fn provider_name(&self) -> &'static str {
        self.provider.name()
    }

    pub async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion> {
        let key = prompt.cache_key.as_ref().map(|k| {
            let mut h = DefaultHasher::new();
            k.hash(&mut h);
            h.finish()
        });

        if let Some(k) = key {
            if let Some(hit) = self.cache.lock().unwrap().get(&k).cloned() {
                return Ok(hit);
            }
        }

        let completion = self.provider.complete(prompt).await?;

        if let Some(k) = key {
            self.cache.lock().unwrap().insert(k, completion.clone());
        }
        Ok(completion)
    }
}

/// A shared HTTP client. The short `connect_timeout` makes a dead host (refused
/// or unresolvable) fail fast so the chain moves on, while the longer overall
/// `timeout` gives a *reachable* free model room to finish — these run slow,
/// reasoning models, and a 30s cap was clipping legitimate completions on the
/// larger prompts (brain-dump) and dropping them to the mock.
fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(6))
        .build()
        .unwrap_or_default()
}

// --- Fallback chain --------------------------------------------------------

/// Tries each provider in order, returning the first success. A provider that
/// errors (unreachable, rate limited, bad status) is logged and skipped. This is
/// the safeguard the whole AI layer leans on: with [`MockProvider`] last, the
/// chain can never fail outright.
pub struct FallbackProvider {
    providers: Vec<Box<dyn AiProvider>>,
}

impl FallbackProvider {
    pub fn new(providers: Vec<Box<dyn AiProvider>>) -> Self {
        Self { providers }
    }
}

#[async_trait]
impl AiProvider for FallbackProvider {
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion> {
        let mut last = AiError::Unavailable;
        for provider in &self.providers {
            match provider.complete(prompt).await {
                Ok(completion) => return Ok(completion),
                Err(err) => {
                    tracing::warn!(
                        provider = provider.name(),
                        error = %err,
                        "AI provider failed; falling through to the next"
                    );
                    last = err;
                }
            }
        }
        Err(last)
    }

    fn name(&self) -> &'static str {
        self.providers.first().map(|p| p.name()).unwrap_or("none")
    }
}

/// The default key-less chain: five models across three independent free
/// backends. Ordered cheapest/fastest first; each is tried only if the previous
/// failed. `OLLAMA_BASE_URL` overrides the local Ollama address.
fn default_free_providers() -> Vec<Box<dyn AiProvider>> {
    const POLLINATIONS: &str = "https://text.pollinations.ai/openai";
    const G4F: &str = "https://api.g4f.dev/v1/chat/completions";

    let ollama_base = std::env::var("OLLAMA_BASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "http://localhost:11434".to_string());
    let ollama = format!("{}/v1/chat/completions", ollama_base.trim_end_matches('/'));

    vec![
        Box::new(OpenAiCompatProvider::new(
            "pollinations",
            POLLINATIONS,
            "openai",
        )),
        Box::new(OpenAiCompatProvider::new(
            "pollinations",
            POLLINATIONS,
            "mistral",
        )),
        Box::new(OpenAiCompatProvider::new("g4f", G4F, "gpt-4o-mini")),
        Box::new(OpenAiCompatProvider::new("g4f", G4F, "deepseek-v3")),
        Box::new(OpenAiCompatProvider::new("ollama", &ollama, "llama3.2")),
    ]
}

// --- Generic OpenAI-compatible provider ------------------------------------

/// A client for any endpoint that speaks the OpenAI `chat/completions` shape
/// (`{model, messages:[{role,content}]}` → `choices[0].message.content`). The
/// free backends in [`default_free_providers`] are all OpenAI-compatible, so one
/// implementation covers them; `api_key` is optional (none of the free ones need
/// it, but a bearer token is sent when present).
pub struct OpenAiCompatProvider {
    name: &'static str,
    endpoint: String,
    model: String,
    api_key: Option<String>,
    http: reqwest::Client,
}

impl OpenAiCompatProvider {
    pub fn new(name: &'static str, endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            name,
            endpoint: endpoint.into(),
            model: model.into(),
            api_key: None,
            http: http_client(),
        }
    }
}

/// The slice of an OpenAI chat-completions response we read.
#[derive(Deserialize)]
struct ChatCompletion {
    #[serde(default)]
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    #[serde(default)]
    message: ChatMessage,
}

#[derive(Deserialize, Default)]
struct ChatMessage {
    #[serde(default)]
    content: String,
}

#[async_trait]
impl AiProvider for OpenAiCompatProvider {
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion> {
        // These endpoints don't support structured outputs, so we fold the JSON
        // schema into the system instruction and lean on `parse_with_retry` +
        // `extract_json` upstream to recover if the model adds prose or fences.
        let mut system = prompt.system.clone();
        if let Some(schema) = &prompt.schema {
            system.push_str(
                "\n\nRespond with ONLY a single JSON object that conforms to this JSON Schema. \
                 No prose, no markdown code fences:\n",
            );
            system.push_str(&schema.to_string());
        }

        let body = serde_json::json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": prompt.user },
            ],
            "max_tokens": prompt.max_tokens,
            "temperature": 0.2,
            "stream": false,
        });

        let mut req = self.http.post(&self.endpoint).json(&body);
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }

        let resp = req.send().await.map_err(|err| {
            tracing::warn!(provider = self.name, error = ?err, "request failed");
            AiError::Unavailable
        })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            tracing::warn!(provider = self.name, %status, detail, "non-2xx response");
            return Err(AiError::BadStatus);
        }

        let parsed: ChatCompletion = resp.json().await.map_err(|err| {
            tracing::warn!(provider = self.name, error = ?err, "could not decode response");
            AiError::Unavailable
        })?;

        let text = parsed
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .unwrap_or_default();

        // Treat an empty body as a failure so the chain falls through rather
        // than handing back nothing.
        if text.trim().is_empty() {
            return Err(AiError::BadStatus);
        }

        Ok(Completion {
            text,
            provider: self.name,
        })
    }

    fn name(&self) -> &'static str {
        self.name
    }
}

// --- Anthropic provider (optional, key-gated) ------------------------------

const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";

pub struct AnthropicProvider {
    cfg: AnthropicConfig,
    http: reqwest::Client,
}

impl AnthropicProvider {
    const NAME: &'static str = "anthropic";

    pub fn new(cfg: AnthropicConfig) -> Self {
        Self {
            cfg,
            http: http_client(),
        }
    }
}

/// The slice of the Messages API response we read.
#[derive(Deserialize)]
struct MessagesResponse {
    #[serde(default)]
    content: Vec<ContentBlock>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: String,
}

#[async_trait]
impl AiProvider for AnthropicProvider {
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion> {
        // Structured outputs (`output_config.format`) guarantee the response
        // validates against our schema. We omit `thinking`: these are bounded,
        // schema-constrained extraction/summarization calls.
        let mut body = serde_json::json!({
            "model": self.cfg.model,
            "max_tokens": prompt.max_tokens,
            "system": prompt.system,
            "messages": [{ "role": "user", "content": prompt.user }],
        });
        if let Some(schema) = &prompt.schema {
            body["output_config"] = serde_json::json!({
                "format": { "type": "json_schema", "schema": schema }
            });
        }

        let resp = self
            .http
            .post(ANTHROPIC_URL)
            .header("x-api-key", &self.cfg.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|err| {
                tracing::warn!(error = ?err, "anthropic request failed");
                AiError::Unavailable
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            tracing::warn!(%status, detail, "anthropic returned non-2xx");
            return Err(AiError::BadStatus);
        }

        let parsed: MessagesResponse = resp.json().await.map_err(|err| {
            tracing::warn!(error = ?err, "could not decode anthropic response");
            AiError::Unavailable
        })?;

        if parsed.stop_reason.as_deref() == Some("refusal") {
            return Err(AiError::Refused);
        }

        // Concatenate the text blocks — for a structured response there is
        // normally exactly one.
        let text: String = parsed
            .content
            .iter()
            .filter(|b| b.kind == "text")
            .map(|b| b.text.as_str())
            .collect();
        Ok(Completion {
            text,
            provider: Self::NAME,
        })
    }

    fn name(&self) -> &'static str {
        Self::NAME
    }
}

// --- Mock provider ---------------------------------------------------------

/// Deterministic, grounded stand-in used as the final fallback and in tests. It
/// reads `prompt.context` and synthesizes JSON in the same shape the real model
/// is asked to produce — good enough to drive the full UI offline.
pub struct MockProvider;

#[async_trait]
impl AiProvider for MockProvider {
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<Completion> {
        let json = match prompt.feature {
            AiFeature::BrainDump => super::brain_dump::mock_response(&prompt.context),
            AiFeature::Triage => super::triage::mock_response(&prompt.context),
            AiFeature::Risk => super::risk::mock_response(&prompt.context),
            AiFeature::Summary => crate::github::ai_summary::mock_response(&prompt.context),
        };
        Ok(Completion {
            text: json.to_string(),
            provider: "mock",
        })
    }

    fn name(&self) -> &'static str {
        "mock"
    }
}
