//! Claude-written summary of what a merged PR changed.
//!
//! When a PR that references an issue merges, we optionally ask the AI layer to
//! turn the PR's title/body/diff-stats into a one-paragraph "what changed" note
//! and append it to the issue's activity feed. Like the rest of the AI layer
//! this runs entirely server-side and degrades gracefully: behind the key-less
//! fallback chain it ends at the deterministic [`mock_response`], so the feature
//! works offline and in CI without a network.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::ai::provider::AiFeature;
use crate::ai::AiPrompt;

/// The PR facts we summarize. Everything here comes straight out of the webhook
/// payload — we never call the GitHub API, so no access token is needed.
pub struct PrFacts<'a> {
    pub repo: &'a str,
    pub number: i64,
    pub title: &'a str,
    pub body: &'a str,
    pub branch: &'a str,
    pub author: &'a str,
    pub additions: i64,
    pub deletions: i64,
    pub changed_files: i64,
}

/// The model's output shape: a single short paragraph.
#[derive(Debug, Clone, Deserialize)]
pub struct PrSummary {
    pub summary: String,
}

const SYSTEM: &str = "You summarize merged GitHub pull requests for a project \
    tracker. Given the PR's title, description and change statistics, write one \
    short, plain paragraph (max ~50 words) describing what the change actually \
    does, for a teammate skimming the issue. No preamble, no bullet points.";

pub fn build_prompt(facts: &PrFacts) -> AiPrompt {
    let schema = json!({
        "type": "object",
        "properties": { "summary": { "type": "string" } },
        "required": ["summary"]
    });

    let user = format!(
        "Pull request #{number} in {repo} (merged).\n\
         Title: {title}\n\
         Branch: {branch}\n\
         Author: {author}\n\
         Changes: +{add} -{del} across {files} file(s).\n\
         Description:\n{body}\n\n\
         Respond with ONLY JSON: {{\"summary\": \"...\"}}",
        number = facts.number,
        repo = facts.repo,
        title = facts.title,
        branch = facts.branch,
        author = facts.author,
        add = facts.additions,
        del = facts.deletions,
        files = facts.changed_files,
        body = if facts.body.trim().is_empty() {
            "(no description)"
        } else {
            facts.body
        },
    );

    AiPrompt {
        feature: AiFeature::Summary,
        system: SYSTEM.to_string(),
        user,
        max_tokens: 300,
        schema: Some(schema),
        context: json!({
            "title": facts.title,
            "author": facts.author,
            "additions": facts.additions,
            "deletions": facts.deletions,
            "changed_files": facts.changed_files,
        }),
        // Cache by PR identity so a retried delivery reuses the same summary.
        cache_key: Some(format!("pr-summary:{}:{}", facts.repo, facts.number)),
    }
}

/// Deterministic, grounded fallback used by the mock provider (offline / CI).
/// It restates the PR facts rather than inventing anything.
pub fn mock_response(context: &Value) -> Value {
    let title = context["title"].as_str().unwrap_or("changes");
    let author = context["author"].as_str().unwrap_or("a contributor");
    let add = context["additions"].as_i64().unwrap_or(0);
    let del = context["deletions"].as_i64().unwrap_or(0);
    let files = context["changed_files"].as_i64().unwrap_or(0);
    json!({
        "summary": format!(
            "{author} merged \"{title}\", touching {files} file(s) (+{add}/-{del}).",
        )
    })
}
