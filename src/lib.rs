pub mod admin;
pub mod alerts;
pub mod apns;
pub mod config;
pub mod crypto;
pub mod error;
pub mod jobs;
pub mod limiter;
pub mod relay;
pub mod settings;
pub mod state;
pub mod system;
pub mod ticket;
pub mod time;
pub mod web;

use std::{str::FromStr, sync::Arc, time::Duration};

use axum::{
	Router,
	extract::DefaultBodyLimit,
	http::{HeaderName, HeaderValue, header},
};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::{alerts::Alerts, apns::Apns, config::Config, state::AppState};

pub async fn connect(config: &Config) -> anyhow::Result<SqlitePool> {
	let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", config.database.display()))?
		.create_if_missing(true)
		.journal_mode(SqliteJournalMode::Wal)
		.foreign_keys(true)
		.busy_timeout(Duration::from_secs(5));
	// One in-memory database must be one connection, or every connection gets its own.
	let max = if config.database.as_os_str() == ":memory:" { 1 } else { 4 };
	let pool = SqlitePoolOptions::new().max_connections(max).connect_with(options).await?;
	sqlx::migrate!().run(&pool).await?;
	Ok(pool)
}

pub async fn build_state(config: Config) -> anyhow::Result<Arc<AppState>> {
	let db = connect(&config).await?;
	let apns = config.apns.as_ref().map(Apns::new).transpose()?;
	if apns.is_none() {
		tracing::warn!("HATO_APNS_KEY_FILE is not set: pushes are refused until an Apple key is configured");
	}
	let alerts = Arc::new(Alerts::new(config.data_key));
	let state = Arc::new(AppState {
		config,
		db,
		apns,
		alerts,
		limits: Default::default(),
		apns_status: Default::default(),
		setup: Default::default(),
	});
	admin::auth::prepare_setup(&state).await?;
	Ok(state)
}

pub fn router(state: Arc<AppState>) -> Router {
	let public = relay::routes().layer(DefaultBodyLimit::max(16 * 1024));
	let admin = admin::routes(state.clone()).layer(DefaultBodyLimit::max(64 * 1024));
	let hsts = state.config.is_https().then(|| {
		SetResponseHeaderLayer::overriding(
			header::STRICT_TRANSPORT_SECURITY,
			HeaderValue::from_static("max-age=63072000; includeSubDomains"),
		)
	});

	let mut router = Router::new()
		.merge(public)
		.merge(admin)
		.fallback(web::static_files)
		.with_state(state)
		.layer(SetResponseHeaderLayer::overriding(
			header::CONTENT_SECURITY_POLICY,
			// Radix and Recharts set inline styles; scripts only from Hato itself.
			HeaderValue::from_static("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
		))
		.layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
		.layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
		.layer(SetResponseHeaderLayer::overriding(HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin")));
	if let Some(hsts) = hsts {
		router = router.layer(hsts);
	}
	router
}
