//! "What's at risk" — an on-demand, grounded project summary.
//!
//! Claude reasons over the project's open issues (status, priority, assignee,
//! recent activity) and returns what's slipping and why. Every claim must point
//! back to specific issues via short refs (`i1`, `i2`, …) that we map to real
//! issue ids server-side. The handler enforces grounding: any ref the model
//! invents is dropped, and a claim with no surviving refs is discarded — so a
//! summary can never reference an issue that doesn't exist.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::prompts;
use super::provider::AiFeature;

/// One issue, as fed to the model and grounded against on the way out.
pub struct RiskIssue {
    /// Short, stable handle the model references (e.g. `i1`).
    pub ref_id: String,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub assignee: Option<String>,
    /// How many days since it last changed.
    pub stale_days: i64,
}

/// The model's output shape. `issue_refs` are the short handles.
#[derive(Debug, Clone, Deserialize)]
pub struct ModelRisk {
    pub claim: String,
    #[serde(default)]
    pub issue_refs: Vec<String>,
    pub severity: RiskSeverity,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModelRiskReport {
    pub summary: String,
    #[serde(default)]
    pub risks: Vec<ModelRisk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskSeverity {
    Low,
    Medium,
    High,
}

/// A risk after grounding: every id is guaranteed to be a real, currently-open
/// issue. This is the wire shape returned to the client.
#[derive(Debug, Clone, Serialize)]
pub struct GroundedRisk {
    pub claim: String,
    pub issue_ids: Vec<Uuid>,
    pub severity: RiskSeverity,
}

/// The grounding gate. For each model risk, keep only refs that map to a real
/// issue (via `by_ref`), dedupe them, and drop any claim left without support.
/// This is what guarantees a summary can never cite a nonexistent issue — even
/// if the model hallucinates a ref.
pub fn ground(report: ModelRiskReport, by_ref: &HashMap<String, Uuid>) -> Vec<GroundedRisk> {
    report
        .risks
        .into_iter()
        .filter_map(|r| {
            let mut seen = HashSet::new();
            let issue_ids: Vec<Uuid> = r
                .issue_refs
                .iter()
                .filter_map(|rf| by_ref.get(rf).copied())
                .filter(|id| seen.insert(*id))
                .collect();
            if issue_ids.is_empty() {
                None
            } else {
                Some(GroundedRisk {
                    claim: r.claim,
                    issue_ids,
                    severity: r.severity,
                })
            }
        })
        .collect()
}

pub fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["summary", "risks"],
        "properties": {
            "summary": { "type": "string" },
            "risks": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["claim", "issue_refs", "severity"],
                    "properties": {
                        "claim": { "type": "string" },
                        "issue_refs": { "type": "array", "items": { "type": "string" } },
                        "severity": { "type": "string", "enum": ["low", "medium", "high"] }
                    }
                }
            }
        }
    })
}

pub fn build_prompt(issues: &[RiskIssue]) -> super::provider::AiPrompt {
    let lines = issues
        .iter()
        .map(|i| {
            format!(
                "- {ref_id}: \"{title}\" [status: {status}, priority: {priority}, \
                 assignee: {assignee}, last updated {stale} days ago]",
                ref_id = i.ref_id,
                title = i.title,
                status = i.status,
                priority = i.priority,
                assignee = i.assignee.as_deref().unwrap_or("unassigned"),
                stale = i.stale_days,
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let user = format!(
        "Here are the project's open issues. Identify what is slipping and why. \
         Ground every claim in specific issues by listing their refs (e.g. \
         [\"i1\", \"i3\"]). Only reference refs that appear below — never invent \
         one.\n\n{lines}"
    );

    // Mock provider needs the structured issues to stay grounded.
    let context = json!({
        "issues": issues.iter().map(|i| json!({
            "ref": i.ref_id,
            "title": i.title,
            "status": i.status,
            "priority": i.priority,
            "assignee": i.assignee,
            "stale_days": i.stale_days,
        })).collect::<Vec<_>>(),
    });

    // Key on a digest of the exact issue snapshot: project state changes
    // constantly, so two different snapshots must not share a cached report.
    let cache_key = Some(format!("risk:{}", super::digest(&user)));

    super::provider::AiPrompt {
        feature: AiFeature::Risk,
        system: prompts::RISK_SYSTEM.to_string(),
        user,
        max_tokens: 2048,
        schema: Some(output_schema()),
        cache_key,
        context,
    }
}

// --- Mock fixture ----------------------------------------------------------

pub fn mock_response(context: &Value) -> Value {
    let issues = context
        .get("issues")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut risks: Vec<Value> = Vec::new();
    for issue in &issues {
        let ref_id = issue.get("ref").and_then(Value::as_str).unwrap_or("");
        let title = issue.get("title").and_then(Value::as_str).unwrap_or("");
        let status = issue.get("status").and_then(Value::as_str).unwrap_or("");
        let priority = issue.get("priority").and_then(Value::as_str).unwrap_or("");
        let assignee = issue.get("assignee").and_then(Value::as_str);
        let stale = issue.get("stale_days").and_then(Value::as_i64).unwrap_or(0);

        let high = priority == "urgent" || priority == "high";
        let active = status == "in_progress" || status == "todo";

        if high && active && assignee.is_none() {
            risks.push(json!({
                "claim": format!("\"{title}\" is {priority} priority and active but has no owner — likely to stall.", priority = priority),
                "issue_refs": [ref_id],
                "severity": "high",
            }));
        } else if active && stale >= 5 {
            risks.push(json!({
                "claim": format!("\"{title}\" hasn't moved in {stale} days while still open.", stale = stale),
                "issue_refs": [ref_id],
                "severity": if stale >= 10 { "high" } else { "medium" },
            }));
        } else if high && active {
            risks.push(json!({
                "claim": format!("\"{title}\" is {priority} priority and still in flight — watch it.", priority = priority),
                "issue_refs": [ref_id],
                "severity": "medium",
            }));
        }
    }

    let summary = if risks.is_empty() {
        "Nothing is clearly slipping: open issues are owned and recently active.".to_string()
    } else {
        format!(
            "{} issue{} need attention: unowned high-priority work and stale in-flight items are the main risks.",
            risks.len(),
            if risks.len() == 1 { "" } else { "s" }
        )
    };

    json!({ "summary": summary, "risks": risks })
}
