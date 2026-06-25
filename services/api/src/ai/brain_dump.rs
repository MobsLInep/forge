//! Brain-dump → structured issues.
//!
//! Takes a messy paragraph and returns a set of proposed issues (title,
//! description, suggested priority/labels, and detected dependencies between
//! them) as strict, schema-validated JSON. The web app shows these in an
//! editable review panel — nothing is created until the user commits.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::IssuePriority;

use super::provider::AiFeature;
use super::{digest, prompts, AiContext};

/// What the client sends.
#[derive(Deserialize)]
pub struct BrainDumpRequest {
    pub text: String,
}

/// One proposed issue. `depends_on` holds indices into the same `issues` array
/// (an issue that must land before this one).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedIssue {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub priority: IssuePriority,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<usize>,
}

/// The model's (and our) response shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainDumpResult {
    pub issues: Vec<ProposedIssue>,
}

/// The JSON schema enforced on the model's output.
pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["issues"],
        "properties": {
            "issues": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["title", "description", "priority", "labels", "depends_on"],
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "priority": { "type": "string", "enum": ["none", "low", "medium", "high", "urgent"] },
                        "labels": { "type": "array", "items": { "type": "string" } },
                        "depends_on": { "type": "array", "items": { "type": "integer" } }
                    }
                }
            }
        }
    })
}

/// Build the prompt for a brain-dump. `known_labels` lets the model prefer
/// labels that already exist in the workspace.
pub fn build_prompt(text: &str, known_labels: &[String]) -> super::provider::AiPrompt {
    let system = prompts::BRAIN_DUMP_SYSTEM.to_string();
    let user = format!(
        "Existing labels in this workspace (prefer these when they fit): {labels}.\n\n\
         Turn the following note into discrete issues. Detect dependencies \
         (an issue that must be done before another) and express them as \
         indices into the issues array.\n\nNote:\n\"\"\"\n{text}\n\"\"\"",
        labels = if known_labels.is_empty() {
            "(none yet)".to_string()
        } else {
            known_labels.join(", ")
        },
    );
    let context = AiContext::brain_dump(text);
    super::provider::AiPrompt {
        feature: AiFeature::BrainDump,
        system,
        user,
        max_tokens: 2048,
        schema: Some(output_schema()),
        context,
        cache_key: Some(format!(
            "brain-dump:{}:{}",
            digest(text),
            known_labels.join(",")
        )),
    }
}

/// Validate a parsed result: at least one issue, non-empty titles, and every
/// dependency index in range. Returns a human message on failure (which drives
/// the one retry in [`super::parse_with_retry`]).
pub fn validate(result: &BrainDumpResult) -> Result<(), String> {
    if result.issues.is_empty() {
        return Err("no issues were produced".into());
    }
    let n = result.issues.len();
    for (i, issue) in result.issues.iter().enumerate() {
        if issue.title.trim().is_empty() {
            return Err(format!("issue {i} has an empty title"));
        }
        for &dep in &issue.depends_on {
            if dep >= n {
                return Err(format!("issue {i} depends on out-of-range index {dep}"));
            }
            if dep == i {
                return Err(format!("issue {i} depends on itself"));
            }
        }
    }
    Ok(())
}

// --- Mock fixture ----------------------------------------------------------

/// Deterministic brain-dump used by the offline mock provider. Splits the note
/// into clauses and infers a priority, labels, and domain-based dependencies —
/// enough to drive the review panel without an API key.
pub fn mock_response(context: &Value) -> Value {
    let text = context.get("text").and_then(Value::as_str).unwrap_or("");
    let clauses = split_clauses(text);

    // Track the first issue index seen for each domain so later issues in the
    // same domain can depend on it (e.g. "password reset" depends on "auth").
    let mut domain_anchor: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();

    let mut issues: Vec<ProposedIssue> = Vec::new();
    for clause in clauses {
        let lower = clause.to_lowercase();
        let priority = infer_priority(&lower);
        let labels = infer_labels(&lower);
        let domain = infer_domain(&lower);

        let idx = issues.len();
        let mut depends_on = Vec::new();
        if let Some(d) = domain {
            match domain_anchor.get(d) {
                Some(&anchor) => depends_on.push(anchor),
                None => {
                    domain_anchor.insert(d, idx);
                }
            }
        }

        issues.push(ProposedIssue {
            title: title_case(&clause),
            description: format!("Captured from a brain-dump: \"{}\".", clause.trim()),
            priority,
            labels,
            depends_on,
        });
    }

    if issues.is_empty() {
        // Never return an empty set — fall back to a single catch-all issue.
        issues.push(ProposedIssue {
            title: title_case(text.trim()),
            description: text.trim().to_string(),
            priority: IssuePriority::Medium,
            labels: vec![],
            depends_on: vec![],
        });
    }

    serde_json::to_value(BrainDumpResult { issues }).unwrap()
}

fn split_clauses(text: &str) -> Vec<String> {
    // Split on sentence/clause boundaries and common connectives.
    let mut parts: Vec<String> = Vec::new();
    let normalized = text
        .replace(", and ", "\n")
        .replace(" and also ", "\n")
        .replace(", also ", "\n")
        .replace(" also ", "\n")
        .replace(" and ", "\n")
        .replace(';', "\n")
        .replace(". ", "\n")
        .replace(',', "\n");
    for raw in normalized.split('\n') {
        let cleaned = raw.trim().trim_end_matches('.').trim();
        let cleaned = cleaned
            .trim_start_matches("we should ")
            .trim_start_matches("we need to ")
            .trim_start_matches("need to ")
            .trim_start_matches("the ")
            .trim();
        if cleaned.len() >= 3 {
            parts.push(cleaned.to_string());
        }
    }
    parts
}

fn infer_priority(lower: &str) -> IssuePriority {
    if lower.contains("asap") || lower.contains("urgent") || lower.contains("immediately") {
        IssuePriority::Urgent
    } else if lower.contains("broken")
        || lower.contains("failing")
        || lower.contains("fails")
        || lower.contains("crash")
        || lower.contains("this week")
    {
        IssuePriority::High
    } else if lower.contains("should") || lower.contains("add") || lower.contains("ship") {
        IssuePriority::Medium
    } else {
        IssuePriority::Low
    }
}

fn infer_labels(lower: &str) -> Vec<String> {
    let mut labels = Vec::new();
    if lower.contains("broken")
        || lower.contains("bug")
        || lower.contains("fail")
        || lower.contains("crash")
    {
        labels.push("bug".to_string());
    }
    if lower.contains("add")
        || lower.contains("ship")
        || lower.contains("support")
        || lower.contains("reset")
    {
        labels.push("feature".to_string());
    }
    if lower.contains("deploy") || lower.contains("script") || lower.contains("ci") {
        labels.push("chore".to_string());
    }
    labels
}

fn infer_domain(lower: &str) -> Option<&'static str> {
    const AUTH: &[&str] = &["auth", "login", "password", "sign", "oauth", "credential"];
    const DEPLOY: &[&str] = &["deploy", "release", "build", "ci", "pipeline"];
    if AUTH.iter().any(|w| lower.contains(w)) {
        Some("auth")
    } else if DEPLOY.iter().any(|w| lower.contains(w)) {
        Some("deploy")
    } else {
        None
    }
}

fn title_case(s: &str) -> String {
    let s = s.trim();
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}
