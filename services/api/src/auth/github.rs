//! GitHub OAuth web flow: build the authorize URL, then exchange the returned
//! code for an access token and fetch the user's profile + primary email.

use anyhow::{anyhow, Context};
use serde::Deserialize;

use crate::config::GithubOauth;

/// A GitHub identity, normalized into what we store on `users`.
pub struct GithubProfile {
    pub github_id: i64,
    pub name: String,
    pub email: String,
    pub avatar_url: Option<String>,
}

/// Build the URL we redirect the browser to in order to start sign-in. `state`
/// is an opaque anti-CSRF value the caller must verify on the callback.
pub fn authorize_url(cfg: &GithubOauth, state: &str) -> String {
    let mut url = reqwest::Url::parse("https://github.com/login/oauth/authorize")
        .expect("static authorize URL is valid");
    url.query_pairs_mut()
        .append_pair("client_id", &cfg.client_id)
        .append_pair("redirect_uri", &cfg.redirect_url)
        .append_pair("scope", "read:user user:email")
        .append_pair("state", state);
    url.into()
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct GithubUser {
    id: i64,
    login: String,
    name: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
}

#[derive(Deserialize)]
struct GithubEmail {
    email: String,
    primary: bool,
    verified: bool,
}

/// Complete the flow: trade `code` for an access token, then resolve the user's
/// profile and a usable verified email.
pub async fn exchange_code(cfg: &GithubOauth, code: &str) -> anyhow::Result<GithubProfile> {
    let http = reqwest::Client::builder().user_agent("forge-api").build()?;

    let token: TokenResponse = http
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("code", code),
            ("redirect_uri", cfg.redirect_url.as_str()),
        ])
        .send()
        .await?
        .json()
        .await
        .context("failed to parse GitHub token response")?;

    let access_token = token.access_token.ok_or_else(|| {
        anyhow!(
            "GitHub did not return an access token: {}",
            token
                .error_description
                .unwrap_or_else(|| "unknown error".into())
        )
    })?;

    let user: GithubUser = http
        .get("https://api.github.com/user")
        .bearer_auth(&access_token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
        .context("failed to parse GitHub user")?;

    // `email` on the profile is null unless the user made it public, so fall
    // back to the dedicated emails endpoint and pick the verified primary.
    let email = match user.email.clone() {
        Some(e) => e,
        None => {
            let emails: Vec<GithubEmail> = http
                .get("https://api.github.com/user/emails")
                .bearer_auth(&access_token)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
                .context("failed to parse GitHub emails")?;
            emails
                .into_iter()
                .find(|e| e.primary && e.verified)
                .map(|e| e.email)
                .ok_or_else(|| anyhow!("no verified primary email on GitHub account"))?
        }
    };

    Ok(GithubProfile {
        github_id: user.id,
        name: user.name.unwrap_or(user.login),
        email: email.to_lowercase(),
        avatar_url: user.avatar_url,
    })
}
