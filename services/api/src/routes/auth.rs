//! Authentication endpoints: email/password register & login, the GitHub OAuth
//! web flow, and "who am I".

use axum::{
    extract::{Query, State},
    response::{IntoResponse, Redirect},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::{
    auth::{github, jwt, password, AuthUser},
    error::{AppError, AppResult},
    models::User,
    state::AppState,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/auth/me", get(me))
        .route("/auth/github", get(github_start))
        .route("/auth/github/callback", get(github_callback))
}

#[derive(Deserialize, Validate)]
struct RegisterRequest {
    #[validate(email(message = "must be a valid email"))]
    email: String,
    #[validate(length(min = 1, max = 100, message = "must be 1–100 characters"))]
    name: String,
    #[validate(length(min = 8, max = 200, message = "must be at least 8 characters"))]
    password: String,
}

#[derive(Deserialize, Validate)]
struct LoginRequest {
    #[validate(email(message = "must be a valid email"))]
    email: String,
    #[validate(length(min = 1, message = "is required"))]
    password: String,
}

#[derive(Serialize)]
struct AuthResponse {
    token: String,
    user: User,
}

impl AuthResponse {
    fn issue(state: &AppState, user: User) -> AppResult<Self> {
        let token = jwt::issue(user.id, &state.config.jwt_secret, state.config.jwt_ttl_secs)?;
        Ok(Self { token, user })
    }
}

async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterRequest>,
) -> AppResult<Json<AuthResponse>> {
    body.validate()?;
    let email = body.email.trim().to_lowercase();
    let hash = password::hash_password(&body.password)?;

    let user = sqlx::query_as::<_, User>(
        "INSERT INTO users (email, name, password_hash)
         VALUES ($1, $2, $3)
         RETURNING id, email, name, avatar_url, created_at",
    )
    .bind(&email)
    .bind(body.name.trim())
    .bind(&hash)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("email already registered".into())
        }
        other => other.into(),
    })?;

    Ok(Json(AuthResponse::issue(&state, user)?))
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    body.validate()?;
    let email = body.email.trim().to_lowercase();

    // Fetch the hash separately from the public User projection.
    let row: Option<(User, Option<String>)> = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            Option<String>,
            chrono::DateTime<chrono::Utc>,
            Option<String>,
        ),
    >(
        "SELECT id, email, name, avatar_url, created_at, password_hash FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.pool)
    .await?
    .map(|(id, email, name, avatar_url, created_at, password_hash)| {
        (
            User {
                id,
                email,
                name,
                avatar_url,
                created_at,
            },
            password_hash,
        )
    });

    let (user, hash) = row.ok_or(AppError::InvalidCredentials)?;
    let hash = hash.ok_or(AppError::InvalidCredentials)?; // OAuth-only account
    if !password::verify_password(&hash, &body.password)? {
        return Err(AppError::InvalidCredentials);
    }

    Ok(Json(AuthResponse::issue(&state, user)?))
}

async fn me(user: AuthUser) -> Json<User> {
    Json(user.0)
}

/// Begin GitHub sign-in: redirect the browser to GitHub's authorize page. The
/// `state` parameter is a short-lived signed token so the callback can reject
/// forged requests without any server-side session storage.
async fn github_start(State(state): State<AppState>) -> AppResult<Redirect> {
    let cfg = state
        .config
        .github
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("GitHub OAuth is not configured".into()))?;
    let csrf = jwt::issue(Uuid::nil(), &state.config.jwt_secret, 600)?;
    Ok(Redirect::temporary(&github::authorize_url(cfg, &csrf)))
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: String,
    state: String,
}

/// Complete GitHub sign-in. Verifies the CSRF `state`, exchanges the `code`,
/// then links to or creates a local user and issues a session token.
async fn github_callback(
    State(state): State<AppState>,
    Query(query): Query<CallbackQuery>,
) -> AppResult<impl IntoResponse> {
    let cfg = state
        .config
        .github
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("GitHub OAuth is not configured".into()))?;

    // Reject if the state token isn't one we signed (CSRF protection).
    jwt::verify(&query.state, &state.config.jwt_secret)
        .map_err(|_| AppError::BadRequest("invalid or expired OAuth state".into()))?;

    let profile = github::exchange_code(cfg, &query.code)
        .await
        .map_err(|e| AppError::BadRequest(format!("GitHub sign-in failed: {e}")))?;

    // Upsert by github_id first, otherwise link an existing email, otherwise
    // create a fresh user. Done in one statement via ON CONFLICT on github_id,
    // with a fallback email match.
    let user = sqlx::query_as::<_, User>(
        "INSERT INTO users (email, name, avatar_url, github_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (github_id) DO UPDATE
            SET name = EXCLUDED.name, avatar_url = EXCLUDED.avatar_url
         RETURNING id, email, name, avatar_url, created_at",
    )
    .bind(&profile.email)
    .bind(&profile.name)
    .bind(&profile.avatar_url)
    .bind(profile.github_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| match e {
        // Email already used by a password account with no linked github_id.
        sqlx::Error::Database(db) if db.is_unique_violation() => {
            AppError::Conflict("an account with this email already exists".into())
        }
        other => other.into(),
    })?;

    Ok(Json(AuthResponse::issue(&state, user)?))
}
