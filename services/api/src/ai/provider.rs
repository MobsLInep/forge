//! The Anthropic boundary, behind a trait.
//!
//! Everything above this file (the three features in [`super`]) speaks only to
//! the [`AiProvider`] trait: build a prompt, get back the model's text. That
//! makes the features testable without a network or an API key — the test suite
//! swaps in a stub provider, and the app falls back to [`MockProvider`] when no
//! key is configured.
//!
//! Two concrete providers ship here:
//! * [`AnthropicProvider`] — a thin client over the real Messages API
//!   (`POST /v1/messages`), using structured outputs (`output_config.format`)
//!   to constrain the response to our JSON schema.
//! * [`MockProvider`] — deterministic, grounded fixtures derived from the
//!   request context, so the whole UI works offline and CI needs no key.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

use axum::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::config::{AnthropicConfig, Config};
use crate::error::AppError;

/// Which feature a prompt belongs to. The real provider ignores this; the mock
/// uses it to pick which kind of fixture to synthesize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiFeature {
    BrainDump,
    Triage,
    Risk,
}

/// One request to the model. `system` + `user` are the prompt; `schema`, when
/// set, is enforced as a strict JSON output format. `context` carries the
/// structured inputs the mock provider needs to produce grounded fixtures (the
/// real provider never reads it). `cache_key`, when set, makes [`AiEngine`]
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

/// The mockable seam over the Anthropic Messages API.
#[async_trait]
pub trait AiProvider: Send + Sync {
    /// Run one completion and return the model's text output (expected to be
    /// the JSON described by `prompt.schema`).
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<String>;
    /// A short label for logs and the `provider` field on responses.
    fn name(&self) -> &'static str;
}

/// Wraps a provider with a small in-memory response cache. Features call
/// `engine.complete(..)`; identical inputs (same `cache_key`) return the cached
/// text without hitting the model again.
pub struct AiEngine {
    provider: Box<dyn AiProvider>,
    cache: Mutex<HashMap<u64, String>>,
}

impl AiEngine {
    pub fn new(provider: Box<dyn AiProvider>) -> Self {
        Self {
            provider,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Select a provider from configuration: the real Anthropic client when a
    /// key is present, otherwise the deterministic mock.
    pub fn from_config(config: &Config) -> Self {
        match &config.anthropic {
            Some(cfg) => Self::new(Box::new(AnthropicProvider::new(cfg.clone()))),
            None => Self::new(Box::new(MockProvider)),
        }
    }

    /// Whether AI calls hit the real Anthropic API (vs the offline mock).
    pub fn is_live(&self) -> bool {
        self.provider.name() == AnthropicProvider::NAME
    }

    pub fn provider_name(&self) -> &'static str {
        self.provider.name()
    }

    pub async fn complete(&self, prompt: &AiPrompt) -> AiResult<String> {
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

        let text = self.provider.complete(prompt).await?;

        if let Some(k) = key {
            self.cache.lock().unwrap().insert(k, text.clone());
        }
        Ok(text)
    }
}

// --- Real provider ---------------------------------------------------------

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
            http: reqwest::Client::new(),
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
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<String> {
        // Build the request body. We deliberately omit `thinking` here: these
        // are bounded extraction/summarization calls constrained by a schema,
        // where adaptive thinking adds latency without improving the structured
        // result. Structured outputs (`output_config.format`) guarantee the
        // response validates against our schema.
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
                tracing::error!(error = ?err, "anthropic request failed");
                AiError::Unavailable
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let detail = resp.text().await.unwrap_or_default();
            tracing::error!(%status, detail, "anthropic returned non-2xx");
            return Err(AiError::BadStatus);
        }

        let parsed: MessagesResponse = resp.json().await.map_err(|err| {
            tracing::error!(error = ?err, "could not decode anthropic response");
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
        Ok(text)
    }

    fn name(&self) -> &'static str {
        Self::NAME
    }
}

// --- Mock provider ---------------------------------------------------------

/// Deterministic, grounded stand-in used when no API key is configured and in
/// tests. It reads `prompt.context` and synthesizes JSON in the same shape the
/// real model is asked to produce — good enough to drive the full UI offline.
pub struct MockProvider;

#[async_trait]
impl AiProvider for MockProvider {
    async fn complete(&self, prompt: &AiPrompt) -> AiResult<String> {
        let json = match prompt.feature {
            AiFeature::BrainDump => super::brain_dump::mock_response(&prompt.context),
            AiFeature::Triage => super::triage::mock_response(&prompt.context),
            AiFeature::Risk => super::risk::mock_response(&prompt.context),
        };
        Ok(json.to_string())
    }

    fn name(&self) -> &'static str {
        "mock"
    }
}
