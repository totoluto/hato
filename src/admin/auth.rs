//! The single admin: setup, sign-in, sessions and password change (`/api/setup`, `/api/login`, ...).

use std::{net::SocketAddr, time::Duration};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
	Json, Router,
	extract::{ConnectInfo, FromRequestParts, Path, State, rejection::JsonRejection},
	http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
	response::{IntoResponse, Response},
	routing::{delete, get, post},
};
use axum_extra::extract::cookie::CookieJar;
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, SqlitePool};
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use totp_rs::{Builder, Totp};

use crate::{
	crypto,
	error::{ApiError, ApiResult},
	relay::body,
	state::SharedState,
	time::now,
};

const SESSION_ABSOLUTE_SECS: i64 = 12 * 60 * 60;
const SESSION_IDLE_SECS: i64 = 60 * 60;
const MIN_PASSWORD: usize = 12;
/// From this many failures from all IPs in the window on, every sign-in waits longer.
const SLOWDOWN_AFTER: u32 = 20;
const MAX_FAILURES_PER_IP: u32 = 5;
const SETUP_TOKEN_SECS: i64 = 60 * 60;
const TOTP_AAD: &[u8] = b"hato/totp/v1";
/// Argon2 takes about 19 MiB and a CPU core per run: more parallel sign-ins wait instead of exhausting a small server.
/// The permit moves into the blocking task, so a cancelled request keeps it until the hash is done.
static PASSWORD_CHECKS: Semaphore = Semaphore::const_new(2);

pub fn routes() -> Router<SharedState> {
	Router::new()
		.route("/api/state", get(session_state))
		.route("/api/setup/totp", post(setup_totp))
		.route("/api/setup", post(setup))
		.route("/api/login", post(login))
		.route("/api/logout", post(logout))
		.route("/api/sessions", get(sessions))
		.route("/api/sessions/{id}", delete(end_session))
		.route("/api/password", post(change_password))
}

/// A signed-in admin request. Rejects with 401 without a valid, unexpired session.
pub struct AdminSession {
	pub id_hash: String,
}

impl FromRequestParts<SharedState> for AdminSession {
	type Rejection = ApiError;

	async fn from_request_parts(parts: &mut Parts, state: &SharedState) -> Result<Self, Self::Rejection> {
		let jar = CookieJar::from_headers(&parts.headers);
		let value = jar.get(cookie_name(state)).ok_or_else(ApiError::unauthorized)?.value();
		let id_hash = hash_token(value);

		let row = sqlx::query_as::<_, (i64, i64)>("SELECT created_at, last_seen_at FROM session WHERE id_hash = ?")
			.bind(&id_hash)
			.fetch_optional(&state.db)
			.await?;
		let Some((created_at, last_seen_at)) = row else {
			return Err(ApiError::unauthorized());
		};
		let now = now();
		if now - created_at > SESSION_ABSOLUTE_SECS || now - last_seen_at > SESSION_IDLE_SECS {
			sqlx::query("DELETE FROM session WHERE id_hash = ?")
				.bind(&id_hash)
				.execute(&state.db)
				.await?;
			return Err(ApiError::unauthorized());
		}
		// Written at most once a minute, not on every request.
		if now - last_seen_at > 60 {
			sqlx::query("UPDATE session SET last_seen_at = ? WHERE id_hash = ?")
				.bind(now)
				.bind(&id_hash)
				.execute(&state.db)
				.await?;
		}
		Ok(Self { id_hash })
	}
}

/// `__Host-` keeps the cookie to this exact origin; browsers allow the prefix only with `Secure`, so plain-http development drops it.
fn cookie_name(state: &SharedState) -> &'static str {
	if state.config.is_https() { "__Host-hato" } else { "hato" }
}

fn hash_token(value: &str) -> String {
	hex(&Sha256::digest(value.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
	bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// 6 digits, 30 seconds, SHA-1: what every authenticator app understands.
fn totp(secret: Vec<u8>) -> Totp {
	Builder::new()
		.with_secret(secret)
		.with_issuer(Some("Hato"))
		.with_account_name("admin")
		.build()
		.expect("a 20-byte secret is valid")
}

/// The time step a code belongs to (current, or one step before or after for clock drift). totp-rs compares in constant time.
fn code_step(totp: &Totp, code: &str) -> Option<i64> {
	totp.check(code, now() as u64).map(|step| step as i64)
}

async fn hash_password(password: String) -> anyhow::Result<String> {
	let permit = PASSWORD_CHECKS.acquire().await?;
	tokio::task::spawn_blocking(move || {
		let _permit = permit;
		Argon2::default()
			.hash_password(password.as_bytes())
			.map(|hash| hash.to_string())
			.map_err(|err| anyhow::anyhow!("{err}"))
	})
	.await?
}

async fn verify_password(password: String, hash: String) -> bool {
	let Ok(permit) = PASSWORD_CHECKS.acquire().await else {
		return false;
	};
	tokio::task::spawn_blocking(move || {
		let _permit = permit;
		PasswordHash::new(&hash).is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
	})
	.await
	.unwrap_or(false)
}

async fn session_state(State(state): State<SharedState>, admin: Option<AdminSession>) -> Json<Value> {
	let setup = state.setup.lock().unwrap().is_some();
	Json(json!({"setup": setup, "authenticated": admin.is_some()}))
}

impl axum::extract::OptionalFromRequestParts<SharedState> for AdminSession {
	type Rejection = ApiError;

	async fn from_request_parts(parts: &mut Parts, state: &SharedState) -> Result<Option<Self>, Self::Rejection> {
		match <Self as FromRequestParts<SharedState>>::from_request_parts(parts, state).await {
			Ok(session) => Ok(Some(session)),
			Err(err) if err.status == StatusCode::UNAUTHORIZED => Ok(None),
			Err(err) => Err(err),
		}
	}
}

/// An IP with 5 failed attempts in the window gets 429, even with the right password.
fn ensure_not_blocked(state: &SharedState, ip: &str) -> ApiResult<()> {
	if state.limits.login_ip.count(ip) >= MAX_FAILURES_PER_IP {
		return Err(ApiError::rate_limited(15 * 60));
	}
	Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupTokenBody {
	token: String,
}

/// Checks the setup token (failures count like failed sign-ins) and returns the pending setup's TOTP.
async fn pending_totp(state: &SharedState, ip: &str, token: &str) -> ApiResult<Totp> {
	ensure_not_blocked(state, ip)?;
	let Some(secret) = state.setup.lock().unwrap().clone() else {
		return Err(ApiError::new(StatusCode::CONFLICT, "already_set_up", "Hato is already set up."));
	};
	let stored = sqlx::query_scalar::<_, String>("SELECT token_hash FROM setup_token WHERE id = 1 AND expires_at > ?")
		.bind(now())
		.fetch_optional(&state.db)
		.await?;
	let valid = stored.is_some_and(|stored| bool::from(stored.as_bytes().ct_eq(hash_token(token.trim()).as_bytes())));
	if !valid {
		let _ = state.limits.login_ip.hit(ip);
		return Err(ApiError::new(
			StatusCode::UNAUTHORIZED,
			"invalid_setup_token",
			"The setup token is wrong or expired. Run `hato setup-token` for a new one.",
		));
	}
	Ok(totp(secret))
}

async fn setup_totp(
	State(state): State<SharedState>,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<SetupTokenBody>, JsonRejection>,
) -> ApiResult<Json<Value>> {
	let request = body(request)?;
	let totp = pending_totp(&state, &state.client_ip(peer, &headers), &request.token).await?;
	let url = totp.to_url().expect("account name is set");
	// Rows of 0/1 modules: the page draws them as SVG rects, so no markup string reaches the browser.
	let qr = QrCode::new(url.as_bytes()).expect("an otpauth URL fits into a QR code");
	let rows: Vec<String> = qr
		.to_colors()
		.chunks(qr.width())
		.map(|row| row.iter().map(|color| if *color == Color::Dark { '1' } else { '0' }).collect())
		.collect();
	Ok(Json(json!({"secret": totp.secret().to_base32(), "otpauthUrl": url, "qr": rows})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupBody {
	token: String,
	password: String,
	code: String,
}

async fn setup(
	State(state): State<SharedState>,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<SetupBody>, JsonRejection>,
) -> ApiResult<Response> {
	let request = body(request)?;
	let ip = state.client_ip(peer, &headers);
	let totp = pending_totp(&state, &ip, &request.token).await?;
	check_new_password(&request.password)?;
	let Some(step) = code_step(&totp, request.code.trim()) else {
		return Err(ApiError::new(
			StatusCode::UNAUTHORIZED,
			"invalid_code",
			"The code doesn't match. Check the time on your phone and try again.",
		));
	};

	let hash = hash_password(request.password).await.map_err(|err| internal(&err))?;
	let sealed_secret = crypto::seal(&state.config.data_key, TOTP_AAD, totp.secret());
	let now = now();
	// The row's CHECK (id = 1) makes a second admin impossible, also when two setups race.
	let inserted = sqlx::query("INSERT INTO admin (id, password_hash, totp_secret, totp_last_step, created_at, updated_at) VALUES (1, ?, ?, ?, ?, ?) ON CONFLICT (id) DO NOTHING")
		.bind(hash)
		.bind(sealed_secret)
		.bind(step)
		.bind(now)
		.bind(now)
		.execute(&state.db)
		.await?;
	*state.setup.lock().unwrap() = None;
	if inserted.rows_affected() == 0 {
		return Err(ApiError::new(StatusCode::CONFLICT, "already_set_up", "Hato is already set up."));
	}
	sqlx::query("DELETE FROM setup_token").execute(&state.db).await?;
	tracing::info!("admin set up");
	start_session(&state, &headers).await
}

fn check_new_password(password: &str) -> ApiResult<()> {
	let length = password.chars().count();
	if !(MIN_PASSWORD..=256).contains(&length) {
		return Err(ApiError::bad_request(format!(
			"The password needs {MIN_PASSWORD} to 256 characters."
		)));
	}
	Ok(())
}

fn internal(err: &anyhow::Error) -> ApiError {
	tracing::error!(error = %err, "internal error");
	ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong.")
}

async fn start_session(state: &SharedState, headers: &HeaderMap) -> ApiResult<Response> {
	let value = crypto::random_token(32);
	let now = now();
	let user_agent = headers
		.get(header::USER_AGENT)
		.and_then(|agent| agent.to_str().ok())
		.map(|agent| agent.chars().take(300).collect::<String>());
	sqlx::query("INSERT INTO session (id_hash, created_at, last_seen_at, user_agent) VALUES (?, ?, ?, ?)")
		.bind(hash_token(&value))
		.bind(now)
		.bind(now)
		.bind(user_agent)
		.execute(&state.db)
		.await?;

	let mut response = Json(json!({"authenticated": true})).into_response();
	response
		.headers_mut()
		.insert(header::SET_COOKIE, session_cookie(state, &value, SESSION_ABSOLUTE_SECS));
	Ok(response)
}

/// The session value is base64url, so it needs no escaping.
fn session_cookie(state: &SharedState, value: &str, max_age: i64) -> HeaderValue {
	let secure = if state.config.is_https() { "; Secure" } else { "" };
	let cookie = format!(
		"{}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}",
		cookie_name(state)
	);
	HeaderValue::from_str(&cookie).expect("cookie is ASCII")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginBody {
	password: String,
	code: String,
}

/// Checks password and code together. Failures count per IP and overall; the answer never says which part was wrong.
async fn verify_credentials(state: &SharedState, ip: &str, password: String, code: &str) -> ApiResult<()> {
	ensure_not_blocked(state, ip)?;
	let failures = state.limits.login_all.count("all");
	if failures >= SLOWDOWN_AFTER {
		// 1, 2, 4, ... seconds, at most a minute: guessing from many IPs gets slow, the owner can still sign in.
		let delay = 1u64 << (failures - SLOWDOWN_AFTER).min(6);
		tokio::time::sleep(Duration::from_secs(delay.min(60))).await;
	}

	let admin = sqlx::query_as::<_, AdminRow>("SELECT password_hash, totp_secret FROM admin WHERE id = 1")
		.fetch_optional(&state.db)
		.await?;
	let valid_step = match admin {
		Some(admin) if verify_password(password, admin.password_hash.clone()).await => {
			crypto::open(&state.config.data_key, TOTP_AAD, &admin.totp_secret)
				.map(totp)
				.and_then(|totp| code_step(&totp, code.trim()))
		}
		_ => None,
	};
	// Claiming the step in the database rejects a used code, also when two sign-ins with it race.
	let accepted = match valid_step {
		Some(step) => {
			sqlx::query("UPDATE admin SET totp_last_step = ? WHERE id = 1 AND totp_last_step < ?")
				.bind(step)
				.bind(step)
				.execute(&state.db)
				.await?
				.rows_affected()
				== 1
		}
		None => false,
	};

	if !accepted {
		let _ = state.limits.login_ip.hit(ip);
		let _ = state.limits.login_all.hit("all");
		if state.limits.login_all.count("all") == SLOWDOWN_AFTER {
			state.alerts.raise(
				&state.db,
				"login.blocked",
				"Many failed sign-ins".into(),
				format!("{SLOWDOWN_AFTER} failed sign-ins to Hato within 15 minutes. Sign-ins are slowed down now."),
			);
		}
		return Err(ApiError::new(
			StatusCode::UNAUTHORIZED,
			"invalid_credentials",
			"The password or the code is wrong.",
		));
	}
	state.limits.login_ip.reset(ip);
	Ok(())
}

#[derive(FromRow)]
struct AdminRow {
	password_hash: String,
	totp_secret: String,
}

async fn login(
	State(state): State<SharedState>,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<LoginBody>, JsonRejection>,
) -> ApiResult<Response> {
	let request = body(request)?;
	verify_credentials(&state, &state.client_ip(peer, &headers), request.password, &request.code).await?;
	start_session(&state, &headers).await
}

async fn logout(State(state): State<SharedState>, session: AdminSession) -> ApiResult<Response> {
	sqlx::query("DELETE FROM session WHERE id_hash = ?")
		.bind(&session.id_hash)
		.execute(&state.db)
		.await?;
	Ok(signed_out(&state))
}

/// 204 that also removes the cookie from the browser.
fn signed_out(state: &SharedState) -> Response {
	let mut response = StatusCode::NO_CONTENT.into_response();
	response.headers_mut().insert(header::SET_COOKIE, session_cookie(state, "", 0));
	response
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct SessionView {
	/// The first 12 characters of the stored hash: enough to tell sessions apart, useless as a cookie.
	id: String,
	created_at: i64,
	last_seen_at: i64,
	user_agent: Option<String>,
	#[sqlx(skip)]
	current: bool,
}

async fn sessions(State(state): State<SharedState>, session: AdminSession) -> ApiResult<Json<Vec<SessionView>>> {
	let mut rows = sqlx::query_as::<_, SessionView>(
		"SELECT substr(id_hash, 1, 12) AS id, created_at, last_seen_at, user_agent FROM session ORDER BY last_seen_at DESC",
	)
	.fetch_all(&state.db)
	.await?;
	for row in &mut rows {
		row.current = session.id_hash.starts_with(&row.id);
	}
	Ok(Json(rows))
}

async fn end_session(State(state): State<SharedState>, session: AdminSession, Path(id): Path<String>) -> ApiResult<StatusCode> {
	if id.len() != 12 || !id.chars().all(|c| c.is_ascii_hexdigit()) {
		return Err(ApiError::not_found("No such session."));
	}
	if session.id_hash.starts_with(&id) {
		return Err(ApiError::bad_request("Sign out to end the current session."));
	}
	sqlx::query("DELETE FROM session WHERE substr(id_hash, 1, 12) = ?")
		.bind(&id)
		.execute(&state.db)
		.await?;
	Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PasswordBody {
	current_password: String,
	code: String,
	new_password: String,
}

/// Needs the current password and a code; ends every session, this one too, so the next sign-in uses the new password.
async fn change_password(
	State(state): State<SharedState>,
	_session: AdminSession,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<PasswordBody>, JsonRejection>,
) -> ApiResult<Response> {
	let request = body(request)?;
	check_new_password(&request.new_password)?;
	verify_credentials(&state, &state.client_ip(peer, &headers), request.current_password, &request.code).await?;

	let hash = hash_password(request.new_password).await.map_err(|err| internal(&err))?;
	let mut tx = state.db.begin().await?;
	sqlx::query("UPDATE admin SET password_hash = ?, updated_at = ? WHERE id = 1")
		.bind(hash)
		.bind(now())
		.execute(&mut *tx)
		.await?;
	sqlx::query("DELETE FROM session").execute(&mut *tx).await?;
	tx.commit().await?;
	Ok(signed_out(&state))
}

/// At startup: without an admin, enrolment waits for a token from `hato setup-token`. The token never goes to the log.
pub async fn prepare_setup(state: &SharedState) -> sqlx::Result<()> {
	if admin_exists(&state.db).await? {
		return Ok(());
	}
	let mut secret = vec![0u8; 20];
	rand::fill(&mut secret[..]);
	tracing::warn!(
		"No admin yet. Run `hato setup-token` for a one-time setup token, then open {}/setup",
		state.config.public_url
	);
	*state.setup.lock().unwrap() = Some(secret);
	Ok(())
}

/// `hato setup-token`: a fresh token, valid for an hour. It replaces an earlier one; only its hash is stored.
pub async fn issue_setup_token(db: &SqlitePool) -> anyhow::Result<String> {
	anyhow::ensure!(
		!admin_exists(db).await?,
		"Hato is already set up; `hato reset-admin` removes the admin"
	);
	let token = crypto::random_token(18);
	sqlx::query("INSERT INTO setup_token (id, token_hash, expires_at) VALUES (1, ?, ?) ON CONFLICT (id) DO UPDATE SET token_hash = excluded.token_hash, expires_at = excluded.expires_at")
		.bind(hash_token(&token))
		.bind(now() + SETUP_TOKEN_SECS)
		.execute(db)
		.await?;
	Ok(token)
}

async fn admin_exists(db: &SqlitePool) -> sqlx::Result<bool> {
	Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM admin").fetch_one(db).await? > 0)
}
