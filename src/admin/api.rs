//! The admin API behind the web interface: overview, apps, tickets, deliveries, settings.

use axum::{
	Json, Router,
	extract::{Path, Query, State, rejection::JsonRejection},
	http::StatusCode,
	routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{FromRow, QueryBuilder, Sqlite};

use super::auth::AdminSession;
use crate::{
	error::{ApiError, ApiResult},
	relay::body,
	settings::{ALERT_FORMATS, Settings},
	state::SharedState,
	time::{now, utc_day},
};

pub fn routes() -> Router<SharedState> {
	Router::new()
		.route("/api/overview", get(overview))
		.route("/api/apps", get(apps).post(create_app))
		.route("/api/apps/{id}", axum::routing::patch(update_app).delete(delete_app))
		.route("/api/tickets", get(tickets))
		.route("/api/tickets/{id}/revoke", post(revoke_ticket))
		.route("/api/deliveries", get(deliveries))
		.route("/api/settings", get(settings).put(save_settings))
		.route("/api/settings/test-alert", post(test_alert))
}

const DAY: i64 = 86_400;

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct DayRow {
	day: String,
	sent: i64,
	failed: i64,
	unregistered: i64,
	rate_limited: i64,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct AppSummary {
	id: i64,
	name: String,
	bundle_id: String,
	enabled: bool,
	sent: i64,
	failed: i64,
	active_tickets: i64,
}

/// The last 30 days: totals, a row per day (days without pushes included), per app, and the Apple connection.
async fn overview(State(state): State<SharedState>, _admin: AdminSession) -> ApiResult<Json<Value>> {
	let now = now();
	let days: Vec<String> = (0..30).rev().map(|ago| utc_day(now - ago * DAY)).collect();
	let first = &days[0];

	let rows = sqlx::query_as::<_, DayRow>(
		"SELECT day, SUM(sent) AS sent, SUM(failed) AS failed, SUM(unregistered) AS unregistered, SUM(rate_limited) AS rate_limited
		 FROM daily_stat WHERE day >= ? GROUP BY day",
	)
	.bind(first)
	.fetch_all(&state.db)
	.await?;
	let series: Vec<DayRow> = days
		.iter()
		.map(|day| match rows.iter().find(|row| &row.day == day) {
			Some(row) => DayRow { day: day.clone(), ..*row },
			None => DayRow {
				day: day.clone(),
				sent: 0,
				failed: 0,
				unregistered: 0,
				rate_limited: 0,
			},
		})
		.collect();

	let apps = sqlx::query_as::<_, AppSummary>(
		"SELECT app.id, app.name, app.bundle_id, app.enabled,
		   COALESCE((SELECT SUM(sent) FROM daily_stat WHERE app_id = app.id AND day >= ?1), 0) AS sent,
		   COALESCE((SELECT SUM(failed + unregistered) FROM daily_stat WHERE app_id = app.id AND day >= ?1), 0) AS failed,
		   (SELECT COUNT(*) FROM ticket WHERE app_id = app.id AND status = 'active' AND expires_at > ?2) AS active_tickets
		 FROM app ORDER BY app.name",
	)
	.bind(first)
	.bind(now)
	.fetch_all(&state.db)
	.await?;

	let total = |pick: fn(&DayRow) -> i64| series.iter().map(pick).sum::<i64>();
	let apns = state
		.apns
		.as_ref()
		.map(|apns| json!({"keyId": apns.key_id(), "teamId": apns.team_id()}));
	Ok(Json(json!({
		"totals": {
			"sent": total(|row| row.sent),
			"failed": total(|row| row.failed),
			"unregistered": total(|row| row.unregistered),
			"rateLimited": total(|row| row.rate_limited),
		},
		"activeTickets": apps.iter().map(|app| app.active_tickets).sum::<i64>(),
		"days": series,
		"apps": apps,
		"apns": {"configured": apns, "status": *state.apns_status.lock().unwrap()},
	})))
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct AppView {
	id: i64,
	bundle_id: String,
	name: String,
	allow_production: bool,
	allow_sandbox: bool,
	banner_title: String,
	banner_body: String,
	ticket_limit_hour: i64,
	app_limit_minute: i64,
	attest_required: bool,
	enabled: bool,
	created_at: i64,
	sent_7d: i64,
	active_tickets: i64,
}

async fn apps(State(state): State<SharedState>, _admin: AdminSession) -> ApiResult<Json<Vec<AppView>>> {
	let apps = sqlx::query_as::<_, AppView>(
		"SELECT app.*,
		   COALESCE((SELECT SUM(sent) FROM daily_stat WHERE app_id = app.id AND day >= ?1), 0) AS sent_7d,
		   (SELECT COUNT(*) FROM ticket WHERE app_id = app.id AND status = 'active' AND expires_at > ?2) AS active_tickets
		 FROM app ORDER BY app.name",
	)
	.bind(utc_day(now() - 6 * DAY))
	.bind(now())
	.fetch_all(&state.db)
	.await?;
	Ok(Json(apps))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AppInput {
	bundle_id: String,
	name: String,
	allow_production: bool,
	allow_sandbox: bool,
	banner_title: String,
	banner_body: String,
	ticket_limit_hour: i64,
	app_limit_minute: i64,
	attest_required: bool,
	enabled: bool,
}

impl AppInput {
	fn validate(&self) -> ApiResult<()> {
		let bundle = &self.bundle_id;
		let valid_bundle = (3..=155).contains(&bundle.len())
			&& bundle.contains('.')
			&& bundle.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
			&& !bundle.starts_with('.')
			&& !bundle.ends_with('.');
		if !valid_bundle {
			return Err(ApiError::bad_request(
				"The bundle ID looks like ch.example.app: letters, digits, dots and hyphens.",
			));
		}
		let text = |value: &str, max: usize, label: &str| {
			let length = value.trim().chars().count();
			if length == 0 || length > max {
				Err(ApiError::bad_request(format!("{label} needs 1 to {max} characters.")))
			} else {
				Ok(())
			}
		};
		text(&self.name, 80, "The name")?;
		text(&self.banner_title, 60, "The banner title")?;
		text(&self.banner_body, 120, "The banner text")?;
		if !(1..=10_000).contains(&self.ticket_limit_hour) || !(1..=100_000).contains(&self.app_limit_minute) {
			return Err(ApiError::bad_request(
				"Limits must be between 1 and 10,000 per hour per device, and 1 and 100,000 per minute per app.",
			));
		}
		if !self.allow_production && !self.allow_sandbox {
			return Err(ApiError::bad_request("Allow at least one environment."));
		}
		Ok(())
	}
}

fn bundle_taken(err: sqlx::Error) -> ApiError {
	match &err {
		sqlx::Error::Database(db) if db.is_unique_violation() => {
			ApiError::new(StatusCode::CONFLICT, "bundle_taken", "An app with this bundle ID exists already.")
		}
		_ => err.into(),
	}
}

async fn create_app(
	State(state): State<SharedState>,
	_admin: AdminSession,
	request: Result<Json<AppInput>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<Value>)> {
	let input = body(request)?;
	input.validate()?;
	let id = sqlx::query_scalar::<_, i64>(
		"INSERT INTO app (bundle_id, name, allow_production, allow_sandbox, banner_title, banner_body, ticket_limit_hour, app_limit_minute, attest_required, enabled, created_at)
		 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
	)
	.bind(input.bundle_id.trim())
	.bind(input.name.trim())
	.bind(input.allow_production)
	.bind(input.allow_sandbox)
	.bind(input.banner_title.trim())
	.bind(input.banner_body.trim())
	.bind(input.ticket_limit_hour)
	.bind(input.app_limit_minute)
	.bind(input.attest_required)
	.bind(input.enabled)
	.bind(now())
	.fetch_one(&state.db)
	.await
	.map_err(bundle_taken)?;
	Ok((StatusCode::CREATED, Json(json!({"id": id}))))
}

async fn update_app(
	State(state): State<SharedState>,
	_admin: AdminSession,
	Path(id): Path<i64>,
	request: Result<Json<AppInput>, JsonRejection>,
) -> ApiResult<StatusCode> {
	let input = body(request)?;
	input.validate()?;
	let updated = sqlx::query(
		"UPDATE app SET bundle_id = ?, name = ?, allow_production = ?, allow_sandbox = ?, banner_title = ?, banner_body = ?,
		   ticket_limit_hour = ?, app_limit_minute = ?, attest_required = ?, enabled = ? WHERE id = ?",
	)
	.bind(input.bundle_id.trim())
	.bind(input.name.trim())
	.bind(input.allow_production)
	.bind(input.allow_sandbox)
	.bind(input.banner_title.trim())
	.bind(input.banner_body.trim())
	.bind(input.ticket_limit_hour)
	.bind(input.app_limit_minute)
	.bind(input.attest_required)
	.bind(input.enabled)
	.bind(id)
	.execute(&state.db)
	.await
	.map_err(bundle_taken)?;
	if updated.rows_affected() == 0 {
		return Err(ApiError::not_found("No such app."));
	}
	Ok(StatusCode::NO_CONTENT)
}

/// Deletes the app with its tickets, deliveries and statistics.
async fn delete_app(State(state): State<SharedState>, _admin: AdminSession, Path(id): Path<i64>) -> ApiResult<StatusCode> {
	let deleted = sqlx::query("DELETE FROM app WHERE id = ?").bind(id).execute(&state.db).await?;
	if deleted.rows_affected() == 0 {
		return Err(ApiError::not_found("No such app."));
	}
	Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ListQuery {
	app: Option<i64>,
	status: Option<String>,
	result: Option<String>,
	ticket: Option<String>,
	/// Pagination: rows older than this cursor (delivery id, ticket row).
	before: Option<i64>,
	limit: Option<i64>,
}

impl ListQuery {
	fn limit(&self) -> i64 {
		self.limit.unwrap_or(50).clamp(1, 200)
	}
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct TicketView {
	/// Row order, used as the "load more" cursor (issue times can repeat).
	cursor: i64,
	id: String,
	app_id: i64,
	app_name: String,
	environment: String,
	issued_at: i64,
	expires_at: i64,
	last_used_at: Option<i64>,
	push_count: i64,
	status: String,
}

/// Newest first. `expired` is derived: an active ticket past its expiry.
async fn tickets(
	State(state): State<SharedState>,
	_admin: AdminSession,
	Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<TicketView>>> {
	let now = now();
	let mut sql = QueryBuilder::<Sqlite>::new(
		"SELECT ticket.rowid AS cursor, ticket.id, ticket.app_id, app.name AS app_name, ticket.environment, ticket.issued_at, ticket.expires_at, ticket.last_used_at, ticket.push_count,
		   CASE WHEN ticket.status = 'active' AND ticket.expires_at <= ",
	);
	sql.push_bind(now)
		.push(" THEN 'expired' ELSE ticket.status END AS status FROM ticket JOIN app ON app.id = ticket.app_id WHERE 1 = 1");
	if let Some(app) = query.app {
		sql.push(" AND ticket.app_id = ").push_bind(app);
	}
	match query.status.as_deref() {
		Some("active") => {
			sql.push(" AND ticket.status = 'active' AND ticket.expires_at > ").push_bind(now);
		}
		Some("expired") => {
			sql.push(" AND ticket.status = 'active' AND ticket.expires_at <= ").push_bind(now);
		}
		Some(status @ ("revoked" | "unregistered")) => {
			sql.push(" AND ticket.status = ").push_bind(status.to_string());
		}
		_ => {}
	}
	if let Some(before) = query.before {
		sql.push(" AND ticket.rowid < ").push_bind(before);
	}
	sql.push(" ORDER BY ticket.rowid DESC LIMIT ").push_bind(query.limit());
	Ok(Json(sql.build_query_as::<TicketView>().fetch_all(&state.db).await?))
}

async fn revoke_ticket(State(state): State<SharedState>, _admin: AdminSession, Path(id): Path<String>) -> ApiResult<StatusCode> {
	let revoked = sqlx::query("UPDATE ticket SET status = 'revoked' WHERE id = ? AND status = 'active'")
		.bind(&id)
		.execute(&state.db)
		.await?;
	if revoked.rows_affected() == 0 {
		return Err(ApiError::not_found("No active ticket with this ID."));
	}
	Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct DeliveryView {
	id: i64,
	created_at: i64,
	app_id: i64,
	app_name: String,
	ticket_id: String,
	payload_size: i64,
	result: String,
	reason: Option<String>,
	latency_ms: Option<i64>,
}

#[derive(Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct ResultCounts {
	sent: i64,
	failed: i64,
	unregistered: i64,
	rate_limited: i64,
}

/// Newest first, with the last 7 days' counts per result (for the same app filter).
async fn deliveries(State(state): State<SharedState>, _admin: AdminSession, Query(query): Query<ListQuery>) -> ApiResult<Json<Value>> {
	let mut sql = QueryBuilder::<Sqlite>::new(
		"SELECT delivery.id, delivery.created_at, delivery.app_id, app.name AS app_name, delivery.ticket_id, delivery.payload_size,
		   delivery.result, delivery.reason, delivery.latency_ms
		 FROM delivery JOIN app ON app.id = delivery.app_id WHERE 1 = 1",
	);
	if let Some(app) = query.app {
		sql.push(" AND delivery.app_id = ").push_bind(app);
	}
	// "failed" covers Apple's refusals too, matching the daily counts.
	match query.result.as_deref() {
		Some("failed") => {
			sql.push(" AND delivery.result IN ('failed', 'rejected')");
		}
		Some(result @ ("sent" | "unregistered" | "rejected")) => {
			sql.push(" AND delivery.result = ").push_bind(result.to_string());
		}
		_ => {}
	}
	if let Some(ticket) = query.ticket.as_deref().filter(|ticket| !ticket.is_empty()) {
		sql.push(" AND delivery.ticket_id LIKE ")
			.push_bind(format!("{}%", ticket.replace(['%', '_'], "")));
	}
	if let Some(before) = query.before {
		sql.push(" AND delivery.id < ").push_bind(before);
	}
	sql.push(" ORDER BY delivery.id DESC LIMIT ").push_bind(query.limit());
	let items = sql.build_query_as::<DeliveryView>().fetch_all(&state.db).await?;

	let counts = sqlx::query_as::<_, ResultCounts>(
		"SELECT COALESCE(SUM(sent), 0) AS sent, COALESCE(SUM(failed), 0) AS failed, COALESCE(SUM(unregistered), 0) AS unregistered, COALESCE(SUM(rate_limited), 0) AS rate_limited
		 FROM daily_stat WHERE day >= ? AND (? IS NULL OR app_id = ?)",
	)
	.bind(utc_day(now() - 6 * DAY))
	.bind(query.app)
	.bind(query.app)
	.fetch_one(&state.db)
	.await?;
	Ok(Json(json!({"items": items, "counts": counts})))
}

async fn settings(State(state): State<SharedState>, _admin: AdminSession) -> ApiResult<Json<Value>> {
	let settings = Settings::load(&state.db).await?;
	let apns = state
		.apns
		.as_ref()
		.map(|apns| json!({"keyId": apns.key_id(), "teamId": apns.team_id()}));
	Ok(Json(json!({
		"settings": {
			"alertWebhookSet": settings.alert_webhook.is_some(),
			"alertFormat": settings.alert_format,
			"deliveryRetentionDays": settings.delivery_retention_days,
		},
		"apns": apns,
		"ticketKeyId": state.config.ticket_key_id,
		"ticketKeys": state.config.ticket_keys.len(),
		"publicUrl": state.config.public_url,
	})))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SettingsBody {
	/// Missing keeps the saved URL (the page never gets it back), empty removes it.
	alert_webhook_url: Option<String>,
	alert_format: String,
	delivery_retention_days: i64,
}

async fn save_settings(
	State(state): State<SharedState>,
	_admin: AdminSession,
	request: Result<Json<SettingsBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
	let request = body(request)?;
	let mut settings = Settings::load(&state.db).await?;
	let key = &state.config.data_key;
	let url = match request.alert_webhook_url.as_deref().map(str::trim) {
		None => settings.webhook_url(key),
		Some("") => None,
		Some(url) => {
			let valid =
				(url.starts_with("https://") || url.starts_with("http://")) && url.len() <= 2048 && reqwest::Url::parse(url).is_ok();
			if !valid {
				return Err(ApiError::bad_request("The alert webhook must be an http(s) URL."));
			}
			Some(url.to_string())
		}
	};
	if !ALERT_FORMATS.contains(&request.alert_format.as_str()) {
		return Err(ApiError::bad_request("The alert format is discord, ntfy or json."));
	}
	if !(1..=365).contains(&request.delivery_retention_days) {
		return Err(ApiError::bad_request("Keep deliveries 1 to 365 days."));
	}
	// Re-sealing a kept URL also seals one v0.1.0 stored in plain text.
	settings.set_webhook_url(key, url.as_deref());
	settings.alert_format = request.alert_format;
	settings.delivery_retention_days = request.delivery_retention_days;
	settings.save(&state.db).await?;
	Ok(StatusCode::NO_CONTENT)
}

async fn test_alert(State(state): State<SharedState>, _admin: AdminSession) -> ApiResult<StatusCode> {
	state
		.alerts
		.deliver(
			&state.db,
			"test",
			"Test alert from Hato",
			"Alerts arrive here: Apple key problems, failing deliveries, blocked sign-ins.",
		)
		.await
		.map_err(|err| {
			ApiError::new(
				StatusCode::BAD_GATEWAY,
				"alert_failed",
				format!("The webhook didn't accept it: {err}"),
			)
		})?;
	Ok(StatusCode::NO_CONTENT)
}
