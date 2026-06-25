//! Unit tests for the AI layer. These run against stub providers — no network,
//! no API key, no database — and cover the two guarantees that matter most:
//! brain-dump produces the expected structured shape (with a retry on malformed
//! output), and risk grounding never references a nonexistent issue.

use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::Mutex;

use axum::async_trait;
use serde_json::json;
use uuid::Uuid;

use super::brain_dump::{self, BrainDumpResult};
use super::provider::{
    AiEngine, AiError, AiFeature, AiPrompt, AiProvider, AiResult, Completion, FallbackProvider,
    MockProvider,
};
use super::risk::{self, ModelRiskReport, RiskSeverity};
use super::triage::{self, TriageSuggestion};

/// A provider that returns scripted responses in order (one per `complete`).
struct ScriptProvider {
    responses: Mutex<VecDeque<String>>,
}

impl ScriptProvider {
    fn new(responses: impl IntoIterator<Item = &'static str>) -> Self {
        Self {
            responses: Mutex::new(responses.into_iter().map(str::to_string).collect()),
        }
    }
}

#[async_trait]
impl AiProvider for ScriptProvider {
    async fn complete(&self, _prompt: &AiPrompt) -> AiResult<Completion> {
        let text = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| "{}".to_string());
        Ok(Completion {
            text,
            provider: "script",
        })
    }
    fn name(&self) -> &'static str {
        "script"
    }
}

/// A provider that always fails — stands in for a free endpoint that's down or
/// rate limited, so the fallback chain has something to skip past.
struct FailProvider {
    name: &'static str,
}

#[async_trait]
impl AiProvider for FailProvider {
    async fn complete(&self, _prompt: &AiPrompt) -> AiResult<Completion> {
        Err(AiError::Unavailable)
    }
    fn name(&self) -> &'static str {
        self.name
    }
}

fn prompt(feature: AiFeature) -> AiPrompt {
    AiPrompt {
        feature,
        system: String::new(),
        user: String::new(),
        max_tokens: 256,
        schema: None,
        context: json!({}),
        // Disable caching so each call hits the script provider.
        cache_key: None,
    }
}

// --- Brain-dump: shape + dependencies (via the mock fixture) ----------------

#[test]
fn brain_dump_mock_produces_expected_shape() {
    let text = "need to ship auth this week, the login page is broken, and we should \
                add password reset, also the deploy script keeps failing";
    let value = brain_dump::mock_response(&json!({ "text": text }));
    let result: BrainDumpResult = serde_json::from_value(value).expect("valid shape");

    // Multiple discrete issues with the required fields.
    assert!(result.issues.len() >= 3, "expected several issues");
    for issue in &result.issues {
        assert!(!issue.title.trim().is_empty());
    }
    // It must pass the same validation the handler applies.
    brain_dump::validate(&result).expect("mock output is valid");

    // A real dependency was detected (the later auth issues depend on the first).
    assert!(
        result.issues.iter().any(|i| !i.depends_on.is_empty()),
        "expected at least one detected dependency"
    );
    // Dependencies are in range (validate already checks, but be explicit).
    let n = result.issues.len();
    for issue in &result.issues {
        for &d in &issue.depends_on {
            assert!(d < n);
        }
    }
}

// --- Brain-dump: retry on malformed output ----------------------------------

#[tokio::test]
async fn brain_dump_retries_then_succeeds_on_malformed() {
    let valid = r#"{"issues":[{"title":"Fix login","description":"x","priority":"high","labels":["bug"],"depends_on":[]}]}"#;
    // First response is garbage, second is valid — parse_with_retry must recover.
    let engine = AiEngine::new(Box::new(ScriptProvider::new(["not json at all", valid])));
    let (result, provider): (BrainDumpResult, _) =
        super::parse_with_retry(&engine, prompt(AiFeature::BrainDump), brain_dump::validate)
            .await
            .expect("recovers on retry");
    assert_eq!(result.issues.len(), 1);
    assert_eq!(result.issues[0].title, "Fix login");
    assert_eq!(provider, "script");
}

#[tokio::test]
async fn brain_dump_fails_after_two_bad_responses() {
    let engine = AiEngine::new(Box::new(ScriptProvider::new(["nope", "still nope"])));
    let result = super::parse_with_retry::<BrainDumpResult, _>(
        &engine,
        prompt(AiFeature::BrainDump),
        brain_dump::validate,
    )
    .await;
    assert!(result.is_err(), "two malformed responses should error");
}

#[tokio::test]
async fn brain_dump_rejects_out_of_range_dependency() {
    // Structurally valid JSON, but the dependency index is impossible. Both the
    // first and retry responses are the same bad payload → must error.
    let bad = r#"{"issues":[{"title":"A","description":"","priority":"low","labels":[],"depends_on":[5]}]}"#;
    let engine = AiEngine::new(Box::new(ScriptProvider::new([bad, bad])));
    let result = super::parse_with_retry::<BrainDumpResult, _>(
        &engine,
        prompt(AiFeature::BrainDump),
        brain_dump::validate,
    )
    .await;
    assert!(result.is_err());
}

// --- Risk: grounding never references a nonexistent issue -------------------

#[test]
fn risk_grounding_drops_invented_refs() {
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    let by_ref: HashMap<String, Uuid> =
        HashMap::from([("i1".to_string(), u1), ("i2".to_string(), u2)]);

    // The model cites a mix of real and hallucinated refs.
    let report: ModelRiskReport = serde_json::from_value(json!({
        "summary": "two risks",
        "risks": [
            { "claim": "real + invented", "issue_refs": ["i1", "i999"], "severity": "high" },
            { "claim": "only invented", "issue_refs": ["i404"], "severity": "low" },
            { "claim": "real", "issue_refs": ["i2", "i2"], "severity": "medium" }
        ]
    }))
    .unwrap();

    let grounded = risk::ground(report, &by_ref);
    let known = [u1, u2];

    // Every surviving id is a real issue.
    for r in &grounded {
        for id in &r.issue_ids {
            assert!(known.contains(id), "grounding leaked a nonexistent issue");
        }
    }
    // The all-invented claim was dropped entirely.
    assert_eq!(grounded.len(), 2);
    // The first claim kept only the real ref; the duplicate ref was deduped.
    assert_eq!(grounded[0].issue_ids, vec![u1]);
    assert_eq!(grounded[0].severity, RiskSeverity::High);
    assert_eq!(grounded[1].issue_ids, vec![u2]);
}

#[test]
fn risk_mock_is_grounded_to_provided_issues() {
    let id = Uuid::new_v4();
    let context = json!({
        "issues": [{
            "ref": "i1",
            "title": "Ship auth",
            "status": "in_progress",
            "priority": "urgent",
            "assignee": null,
            "stale_days": 2
        }]
    });
    let report: ModelRiskReport = serde_json::from_value(risk::mock_response(&context)).unwrap();
    // Every ref the mock emits must be one we gave it.
    let by_ref = HashMap::from([("i1".to_string(), id)]);
    let grounded = risk::ground(report, &by_ref);
    assert!(!grounded.is_empty(), "an unowned urgent issue is a risk");
    for r in &grounded {
        assert_eq!(r.issue_ids, vec![id]);
    }
}

// --- Triage: grounding filters labels + assignee ----------------------------

#[test]
fn triage_grounding_filters_unknown_labels_and_assignee() {
    let member = Uuid::new_v4();
    let stranger = Uuid::new_v4();

    // Suggestion references a label that doesn't exist and a non-member.
    let suggestion: TriageSuggestion = serde_json::from_value(json!({
        "priority": "high",
        "labels": ["bug", "made-up-label"],
        "assignee_id": stranger,
        "reasoning": "because"
    }))
    .unwrap();

    let grounded = triage::ground(
        suggestion,
        &["bug".to_string(), "feature".to_string()],
        &[member],
    );
    assert_eq!(grounded.labels, vec!["bug".to_string()]);
    assert_eq!(grounded.assignee_id, None, "non-member assignee dropped");

    // A valid member is kept.
    let suggestion: TriageSuggestion = serde_json::from_value(json!({
        "priority": "low",
        "labels": [],
        "assignee_id": member,
        "reasoning": ""
    }))
    .unwrap();
    let grounded = triage::ground(suggestion, &[], &[member]);
    assert_eq!(grounded.assignee_id, Some(member));
}

// --- Fallback: the safeguard chain ------------------------------------------
//
// The whole point of the provider chain is resilience: if one free endpoint is
// down, the next is tried, and a deterministic mock backstops the lot so a
// request can never hard-fail. These tests drive that with stub providers (no
// network), since the live endpoints can't be reached from CI/the sandbox.

/// A prompt whose mock context is populated, so [`MockProvider`] can synthesize
/// a real fixture when the chain reaches it.
fn fallback_prompt() -> AiPrompt {
    AiPrompt {
        feature: AiFeature::BrainDump,
        system: String::new(),
        user: String::new(),
        max_tokens: 256,
        schema: None,
        context: json!({ "text": "ship auth this week, the login page is broken" }),
        cache_key: None,
    }
}

#[tokio::test]
async fn fallback_skips_a_failing_provider_and_uses_the_next() {
    // First provider is down; the second answers.
    let chain = FallbackProvider::new(vec![
        Box::new(FailProvider { name: "down" }),
        Box::new(ScriptProvider::new([r#"{"ok":true}"#])),
    ]);
    let out = chain.complete(&fallback_prompt()).await.expect("succeeds");
    assert_eq!(out.provider, "script");
    assert_eq!(out.text, r#"{"ok":true}"#);
}

#[tokio::test]
async fn fallback_short_circuits_on_the_first_success() {
    // The first healthy provider wins; later ones (here, one that would panic if
    // ever consulted via an empty script returning "{}") never decide the result.
    let chain = FallbackProvider::new(vec![
        Box::new(ScriptProvider::new([r#"{"winner":1}"#])),
        Box::new(FailProvider {
            name: "never-reached",
        }),
    ]);
    let out = chain.complete(&fallback_prompt()).await.expect("succeeds");
    assert_eq!(out.provider, "script");
    assert_eq!(out.text, r#"{"winner":1}"#);
}

#[tokio::test]
async fn fallback_falls_all_the_way_to_the_mock_when_every_live_provider_fails() {
    // Five dead "free" providers, then the mock net — mirrors the real chain
    // when the whole network is unavailable (exactly this sandbox).
    let chain = FallbackProvider::new(vec![
        Box::new(FailProvider { name: "p1" }),
        Box::new(FailProvider { name: "p2" }),
        Box::new(FailProvider { name: "p3" }),
        Box::new(FailProvider { name: "p4" }),
        Box::new(FailProvider { name: "p5" }),
        Box::new(MockProvider),
    ]);
    let out = chain
        .complete(&fallback_prompt())
        .await
        .expect("mock never fails");
    assert_eq!(out.provider, "mock");
    // The mock produced a usable brain-dump payload, not an empty string.
    let parsed: BrainDumpResult = serde_json::from_str(&out.text).expect("valid mock JSON");
    assert!(!parsed.issues.is_empty());
}

#[tokio::test]
async fn fallback_errors_only_when_no_provider_succeeds() {
    // No mock net here: an all-failing chain surfaces the error rather than
    // hanging or returning nonsense.
    let chain = FallbackProvider::new(vec![
        Box::new(FailProvider { name: "a" }),
        Box::new(FailProvider { name: "b" }),
    ]);
    assert!(chain.complete(&fallback_prompt()).await.is_err());
}

#[tokio::test]
async fn fallback_provider_order_is_respected() {
    // Two healthy providers; the earlier one in the list must win.
    let chain = FallbackProvider::new(vec![
        Box::new(ScriptProvider::new([r#"{"first":true}"#])),
        Box::new(ScriptProvider::new([r#"{"second":true}"#])),
    ]);
    let out = chain.complete(&fallback_prompt()).await.expect("succeeds");
    assert_eq!(out.text, r#"{"first":true}"#);
}
