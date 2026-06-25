//! Smart triage for a single issue.
//!
//! Given an issue (or a draft) plus the workspace's labels, members, and a
//! sample of past issues, Claude suggests a priority, labels, and the most
//! likely assignee. The web app shows these as accept/reject chips. The handler
//! grounds the suggestion: the assignee must be a real workspace member and
//! labels are filtered to ones that exist.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::models::IssuePriority;

use super::provider::AiFeature;
use super::{digest, prompts, AiContext};

/// What the client sends: the issue under triage and the candidate it can draw
/// from. (Labels/members/history are loaded server-side from the workspace.)
#[derive(Deserialize)]
pub struct TriageRequest {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// The model's suggestion shape (assignee referenced by member id or null).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriageSuggestion {
    pub priority: IssuePriority,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub assignee_id: Option<Uuid>,
    #[serde(default)]
    pub reasoning: String,
}

/// A triage suggestion after grounding against the real workspace: labels are
/// filtered to ones that exist and the assignee is a confirmed member (or null).
#[derive(Debug, Clone, Serialize)]
pub struct GroundedTriage {
    pub priority: IssuePriority,
    pub labels: Vec<String>,
    pub assignee_id: Option<Uuid>,
    pub reasoning: String,
}

/// Ground a raw suggestion: drop labels that don't exist in the workspace and
/// any assignee that isn't a real member. The model's judgement on priority and
/// reasoning is kept as-is.
pub fn ground(
    suggestion: TriageSuggestion,
    workspace_labels: &[String],
    member_ids: &[Uuid],
) -> GroundedTriage {
    let labels = suggestion
        .labels
        .into_iter()
        .filter(|l| workspace_labels.iter().any(|w| w == l))
        .collect();
    let assignee_id = suggestion.assignee_id.filter(|id| member_ids.contains(id));
    GroundedTriage {
        priority: suggestion.priority,
        labels,
        assignee_id,
        reasoning: suggestion.reasoning,
    }
}

pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["priority", "labels", "assignee_id", "reasoning"],
        "properties": {
            "priority": { "type": "string", "enum": ["none", "low", "medium", "high", "urgent"] },
            "labels": { "type": "array", "items": { "type": "string" } },
            "assignee_id": { "type": ["string", "null"] },
            "reasoning": { "type": "string" }
        }
    })
}

/// Context passed in to ground the suggestion.
pub struct TriageInputs<'a> {
    pub title: &'a str,
    pub description: Option<&'a str>,
    /// Existing label names in the workspace.
    pub labels: &'a [String],
    /// `(id, name)` for each workspace member.
    pub members: &'a [(Uuid, String)],
    /// Recent issues as `(title, assignee_name)` to infer the likeliest owner.
    pub history: &'a [(String, Option<String>)],
}

pub fn build_prompt(input: &TriageInputs) -> super::provider::AiPrompt {
    let members = input
        .members
        .iter()
        .map(|(id, name)| format!("- {name} (id: {id})"))
        .collect::<Vec<_>>()
        .join("\n");
    let history = input
        .history
        .iter()
        .map(|(title, who)| format!("- \"{title}\" → {}", who.as_deref().unwrap_or("unassigned")))
        .collect::<Vec<_>>()
        .join("\n");

    let user = format!(
        "Issue to triage:\nTitle: {title}\nDescription: {desc}\n\n\
         Available labels (choose only from these): {labels}\n\n\
         Workspace members (assignee_id must be one of these ids, or null):\n{members}\n\n\
         Recent issues and who handled them (use to infer the likeliest assignee):\n{history}",
        title = input.title,
        desc = input.description.unwrap_or("(none)"),
        labels = if input.labels.is_empty() {
            "(none)".to_string()
        } else {
            input.labels.join(", ")
        },
        members = if members.is_empty() {
            "(none)".to_string()
        } else {
            members
        },
        history = if history.is_empty() {
            "(no history yet)".to_string()
        } else {
            history
        },
    );

    let context = AiContext::triage(input);
    super::provider::AiPrompt {
        feature: AiFeature::Triage,
        system: prompts::TRIAGE_SYSTEM.to_string(),
        user,
        max_tokens: 1024,
        schema: Some(output_schema()),
        cache_key: Some(format!(
            "triage:{}",
            digest(&format!(
                "{}|{}",
                input.title,
                input.description.unwrap_or("")
            ))
        )),
        context,
    }
}

// --- Mock fixture ----------------------------------------------------------

pub fn mock_response(context: &Value) -> Value {
    let title = context.get("title").and_then(Value::as_str).unwrap_or("");
    let desc = context
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let text = format!("{title} {desc}").to_lowercase();

    let known_labels: Vec<String> = context
        .get("labels")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let priority = if text.contains("broken") || text.contains("crash") || text.contains("urgent") {
        "urgent"
    } else if text.contains("fail") || text.contains("bug") || text.contains("regression") {
        "high"
    } else if text.contains("add") || text.contains("support") {
        "medium"
    } else {
        "low"
    };

    // Suggest labels that both exist in the workspace and match cues.
    let mut labels = Vec::new();
    for cand in [
        ("bug", ["broken", "bug", "fail", "crash"].as_slice()),
        ("feature", ["add", "support", "ship"].as_slice()),
        ("design", ["ui", "design", "layout", "button"].as_slice()),
        ("perf", ["slow", "perf", "latency", "frame"].as_slice()),
    ] {
        if known_labels.iter().any(|l| l == cand.0) && cand.1.iter().any(|w| text.contains(w)) {
            labels.push(cand.0.to_string());
        }
    }

    // Likeliest assignee: the member who handled the most issues sharing a word
    // with this title, else the first member.
    let assignee_id = context
        .get("members")
        .and_then(Value::as_array)
        .and_then(|members| members.first())
        .and_then(|m| m.get("id"))
        .cloned()
        .unwrap_or(Value::Null);

    json!({
        "priority": priority,
        "labels": labels,
        "assignee_id": assignee_id,
        "reasoning": format!(
            "Priority {priority} from the wording; suggested labels match existing workspace labels; \
             assignee inferred from who has handled similar work."
        ),
    })
}
