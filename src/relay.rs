//! The public API that apps and self-hosted servers call: `/v1/*` (docs/CONTRACT.md).

use axum::{
	Json, Router,
	extract::{ConnectInfo, State, rejection::JsonRejection},
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Response},
	routing::{delete, get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::FromRow;
use std::net::SocketAddr;

use crate::{
	apns::{Outcome, Push},
	crypto,
	error::{ApiError, ApiResult},
	state::SharedState,
	ticket::{Environment, TICKET_LIFETIME_SECS, Ticket},
	time::{now, utc_day},
};

const MAX_PAYLOAD: usize = 3000;

pub fn routes() -> Router<SharedState> {
	Router::new()
		.route("/v1/health", get(|| async { Json(json!({"status": "ok"})) }))
		.route("/v1/register", post(register))
		.route("/v1/push", post(push))
		.route("/v1/ticket", delete(revoke))
}

/// axum answers malformed JSON with plain text; the contract promises `invalid_request`.
pub fn body<T>(body: Result<Json<T>, JsonRejection>) -> ApiResult<T> {
	body.map(|Json(value)| value)
		.map_err(|rejection| ApiError::bad_request(rejection.body_text()))
}

#[derive(FromRow)]
struct AppRow {
	id: i64,
	bundle_id: String,
	enabled: bool,
	allow_production: bool,
	allow_sandbox: bool,
	attest_required: bool,
	banner_title: String,
	banner_body: String,
	ticket_limit_hour: i64,
	app_limit_minute: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RegisterBody {
	bundle_id: String,
	environment: Environment,
	device_token: String,
	previous_ticket: Option<String>,
}

async fn register(
	State(state): State<SharedState>,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<RegisterBody>, JsonRejection>,
) -> ApiResult<Response> {
	let ip = state.client_ip(peer, &headers);
	state.limits.register_ip.hit(&ip).map_err(ApiError::rate_limited)?;
	let request = body(request)?;

	let token = &request.device_token;
	if !(64..=200).contains(&token.len()) || token.len() % 2 != 0 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
		return Err(ApiError::bad_request("deviceToken must be the APNs token in hex."));
	}
	let app = sqlx::query_as::<_, AppRow>("SELECT * FROM app WHERE bundle_id = ?")
		.bind(&request.bundle_id)
		.fetch_optional(&state.db)
		.await?;
	let Some(app) = app else {
		return Err(ApiError::new(
			StatusCode::NOT_FOUND,
			"unknown_app",
			"No app with this bundle ID is registered.",
		));
	};
	if !app.enabled {
		return Err(ApiError::new(StatusCode::FORBIDDEN, "app_disabled", "This app is disabled."));
	}
	let allowed = match request.environment {
		Environment::Production => app.allow_production,
		Environment::Sandbox => app.allow_sandbox,
	};
	if !allowed {
		return Err(ApiError::new(
			StatusCode::FORBIDDEN,
			"environment_not_allowed",
			"This app doesn't accept that environment.",
		));
	}
	// shortcut: App Attest isn't verified yet, so apps that require it can't register; build it before an App Store release.
	if app.attest_required {
		return Err(ApiError::new(
			StatusCode::FORBIDDEN,
			"attest_required",
			"This app requires App Attest, which this Hato version doesn't support yet.",
		));
	}

	let issued = now();
	let ticket = Ticket {
		id: crypto::random_token(16),
		app: app.bundle_id.clone(),
		env: request.environment,
		token: token.to_ascii_lowercase(),
		iat: issued,
		exp: issued + TICKET_LIFETIME_SECS,
	};
	sqlx::query("INSERT INTO ticket (id, app_id, environment, issued_at, expires_at) VALUES (?, ?, ?, ?, ?)")
		.bind(&ticket.id)
		.bind(app.id)
		.bind(ticket.env.as_str())
		.bind(ticket.iat)
		.bind(ticket.exp)
		.execute(&state.db)
		.await?;

	// Renewing: the old ticket of the same app stops working.
	if let Some(previous) = request
		.previous_ticket
		.as_deref()
		.and_then(|sealed| Ticket::open(sealed, &state.config))
		&& previous.app == app.bundle_id
	{
		sqlx::query("UPDATE ticket SET status = 'revoked' WHERE id = ? AND status = 'active'")
			.bind(&previous.id)
			.execute(&state.db)
			.await?;
	}

	let answer = json!({"ticket": ticket.seal(&state.config), "ticketId": ticket.id, "expiresAt": ticket.exp});
	Ok((StatusCode::CREATED, Json(answer)).into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PushBody {
	ticket: String,
	payload: String,
	collapse_id: Option<String>,
	priority: Option<Priority>,
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Priority {
	High,
	Normal,
}

#[derive(FromRow)]
struct TicketRow {
	status: String,
	#[sqlx(flatten)]
	app: AppRow,
}

async fn push(
	State(state): State<SharedState>,
	ConnectInfo(peer): ConnectInfo<SocketAddr>,
	headers: HeaderMap,
	request: Result<Json<PushBody>, JsonRejection>,
) -> ApiResult<Json<Value>> {
	state
		.limits
		.push_ip
		.hit(&state.client_ip(peer, &headers))
		.map_err(ApiError::rate_limited)?;
	let request = body(request)?;

	let Some(ticket) = Ticket::open(&request.ticket, &state.config) else {
		return Err(ApiError::new(
			StatusCode::UNAUTHORIZED,
			"invalid_ticket",
			"This isn't a valid ticket.",
		));
	};
	let payload = &request.payload;
	if payload.is_empty() || payload.len() > MAX_PAYLOAD || !payload.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
		return Err(ApiError::bad_request(format!(
			"payload must be base64url, 1 to {MAX_PAYLOAD} characters."
		)));
	}
	if request.collapse_id.as_ref().is_some_and(|id| id.is_empty() || id.len() > 64) {
		return Err(ApiError::bad_request("collapseId must be 1 to 64 bytes."));
	}

	let row =
		sqlx::query_as::<_, TicketRow>("SELECT ticket.status, app.* FROM ticket JOIN app ON app.id = ticket.app_id WHERE ticket.id = ?")
			.bind(&ticket.id)
			.fetch_optional(&state.db)
			.await?;
	// Gone from the database (cleaned up after expiry), or sealed for another app than its row says.
	let Some(row) = row.filter(|row| row.app.bundle_id == ticket.app) else {
		return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_ticket", "This ticket is unknown."));
	};
	let app = &row.app;
	match row.status.as_str() {
		"revoked" => return Err(ApiError::new(StatusCode::FORBIDDEN, "ticket_revoked", "This ticket was revoked.")),
		"unregistered" => {
			return Err(ApiError::new(
				StatusCode::GONE,
				"unregistered",
				"The app is no longer registered on this device.",
			));
		}
		_ if ticket.exp <= now() => return Err(ApiError::new(StatusCode::FORBIDDEN, "ticket_expired", "This ticket has expired.")),
		_ if !app.enabled => return Err(ApiError::new(StatusCode::FORBIDDEN, "app_disabled", "This app is disabled.")),
		_ => {}
	}

	let limited = state
		.limits
		.push_ticket
		.hit_with_limit(&ticket.id, app.ticket_limit_hour as u32)
		.and_then(|_| state.limits.push_app.hit_with_limit(&app.bundle_id, app.app_limit_minute as u32));
	if let Err(retry_after) = limited {
		count(&state, app.id, "rate_limited").await?;
		return Err(ApiError::rate_limited(retry_after));
	}

	let Some(apns) = &state.apns else {
		record(
			&state,
			app.id,
			&ticket.id,
			payload.len(),
			"failed",
			Some("Hato has no Apple key configured"),
			None,
		)
		.await?;
		return Err(ApiError::new(
			StatusCode::BAD_GATEWAY,
			"apns_failed",
			"Hato has no Apple key configured.",
		));
	};

	let body = json!({
		"aps": {"alert": {"title": app.banner_title, "body": app.banner_body}, "mutable-content": 1, "sound": "default"},
		"hato": payload,
	});
	let (outcome, latency) = apns
		.send(&Push {
			environment: ticket.env,
			topic: &app.bundle_id,
			device_token: &ticket.token,
			body: &body,
			high_priority: request.priority != Some(Priority::Normal),
			collapse_id: request.collapse_id.as_deref(),
		})
		.await;
	let latency = Some(latency.as_millis() as i64);

	match outcome {
		Outcome::Sent => {
			state.record_apns(None);
			record(&state, app.id, &ticket.id, payload.len(), "sent", None, latency).await?;
			Ok(Json(json!({"status": "sent"})))
		}
		Outcome::Unregistered(reason) => {
			state.record_apns(None);
			sqlx::query("UPDATE ticket SET status = 'unregistered' WHERE id = ?")
				.bind(&ticket.id)
				.execute(&state.db)
				.await?;
			record(&state, app.id, &ticket.id, payload.len(), "unregistered", Some(&reason), latency).await?;
			Err(ApiError::new(
				StatusCode::GONE,
				"unregistered",
				"The app is no longer registered on this device.",
			))
		}
		Outcome::AuthFailed(reason) => {
			state.record_apns(Some(reason.clone()));
			state.alerts.raise(
				&state.db,
				"apns.auth-failed",
				"Apple rejected Hato's key".into(),
				format!("Apple answered {reason}. Check the .p8 key, key ID and team ID; no push gets through until it's fixed."),
			);
			record(&state, app.id, &ticket.id, payload.len(), "failed", Some(&reason), latency).await?;
			Err(ApiError::new(
				StatusCode::BAD_GATEWAY,
				"apns_failed",
				"Apple rejected the relay's credentials.",
			))
		}
		Outcome::Rejected(reason) => {
			state.record_apns(None);
			record(&state, app.id, &ticket.id, payload.len(), "rejected", Some(&reason), latency).await?;
			Err(ApiError::new(
				StatusCode::BAD_GATEWAY,
				"apns_failed",
				format!("Apple refused the push: {reason}"),
			))
		}
		Outcome::Failed(reason) => {
			state.record_apns(Some(reason.clone()));
			record(&state, app.id, &ticket.id, payload.len(), "failed", Some(&reason), latency).await?;
			Err(ApiError::new(
				StatusCode::BAD_GATEWAY,
				"apns_failed",
				format!("Apple didn't accept the push: {reason}"),
			))
		}
	}
}

/// One delivery row, the day's counter and the ticket's usage.
async fn record(
	state: &SharedState,
	app_id: i64,
	ticket_id: &str,
	size: usize,
	result: &str,
	reason: Option<&str>,
	latency_ms: Option<i64>,
) -> sqlx::Result<()> {
	let now = now();
	sqlx::query(
		"INSERT INTO delivery (created_at, app_id, ticket_id, payload_size, result, reason, latency_ms) VALUES (?, ?, ?, ?, ?, ?, ?)",
	)
	.bind(now)
	.bind(app_id)
	.bind(ticket_id)
	.bind(size as i64)
	.bind(result)
	.bind(reason)
	.bind(latency_ms)
	.execute(&state.db)
	.await?;
	sqlx::query("UPDATE ticket SET last_used_at = ?, push_count = push_count + 1 WHERE id = ?")
		.bind(now)
		.bind(ticket_id)
		.execute(&state.db)
		.await?;
	count(state, app_id, result).await
}

/// Adds one to the day's counter for a result. Rate-limited pushes only count here (no row per rejected flood request).
async fn count(state: &SharedState, app_id: i64, result: &str) -> sqlx::Result<()> {
	let column = match result {
		"sent" => "sent",
		"unregistered" => "unregistered",
		"rate_limited" => "rate_limited",
		_ => "failed",
	};
	// `column` is one of four fixed names from the match above.
	let sql = format!(
		"INSERT INTO daily_stat (app_id, day, {column}) VALUES (?, ?, 1) ON CONFLICT (app_id, day) DO UPDATE SET {column} = {column} + 1"
	);
	sqlx::query(sqlx::AssertSqlSafe(sql))
		.bind(app_id)
		.bind(utc_day(now()))
		.execute(&state.db)
		.await?;
	Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeBody {
	ticket: String,
}

async fn revoke(State(state): State<SharedState>, request: Result<Json<RevokeBody>, JsonRejection>) -> ApiResult<StatusCode> {
	let request = body(request)?;
	let Some(ticket) = Ticket::open(&request.ticket, &state.config) else {
		return Err(ApiError::new(
			StatusCode::UNAUTHORIZED,
			"invalid_ticket",
			"This isn't a valid ticket.",
		));
	};
	sqlx::query("UPDATE ticket SET status = 'revoked' WHERE id = ? AND status = 'active'")
		.bind(&ticket.id)
		.execute(&state.db)
		.await?;
	Ok(StatusCode::NO_CONTENT)
}
