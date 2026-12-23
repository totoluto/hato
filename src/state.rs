use std::{
	net::SocketAddr,
	sync::{Arc, Mutex},
};

use axum::http::HeaderMap;
use sqlx::SqlitePool;

use crate::{alerts::Alerts, apns::Apns, config::Config, limiter::Limiter};

pub type SharedState = Arc<AppState>;

pub struct AppState {
	pub config: Config,
	pub db: SqlitePool,
	pub apns: Option<Apns>,
	pub alerts: Arc<Alerts>,
	pub limits: Limits,
	pub apns_status: Mutex<ApnsStatus>,
	/// While no admin exists: the one-time setup token and the TOTP secret being enrolled.
	pub setup: Mutex<Option<PendingSetup>>,
}

pub struct PendingSetup {
	pub token: String,
	pub totp_secret: Vec<u8>,
}

/// The last outcome with Apple, for the overview. Kept in memory: it describes the running process.
#[derive(Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApnsStatus {
	pub last_ok_at: Option<i64>,
	pub last_error: Option<String>,
	pub last_error_at: Option<i64>,
}

pub struct Limits {
	/// Device registrations per IP: 10 per hour.
	pub register_ip: Limiter,
	/// Push requests per IP, a ceiling above the per-ticket limits: 1200 per minute.
	pub push_ip: Limiter,
	/// Per ticket, limit from the app's settings, per hour.
	pub push_ticket: Limiter,
	/// Per app, limit from the app's settings, per minute.
	pub push_app: Limiter,
	/// Failed sign-ins per IP in 15 minutes (the limit is checked in `admin::auth`).
	pub login_ip: Limiter,
	/// Failed sign-ins from all IPs together (there is one account), per 15 minutes.
	pub login_all: Limiter,
}

impl Default for Limits {
	fn default() -> Self {
		Self {
			register_ip: Limiter::new(10, 3600),
			push_ip: Limiter::new(1200, 60),
			push_ticket: Limiter::new(60, 3600),
			push_app: Limiter::new(600, 60),
			login_ip: Limiter::new(u32::MAX, 15 * 60),
			login_all: Limiter::new(u32::MAX, 15 * 60),
		}
	}
}

impl Limits {
	pub fn prune(&self) {
		for limiter in [
			&self.register_ip,
			&self.push_ip,
			&self.push_ticket,
			&self.push_app,
			&self.login_ip,
			&self.login_all,
		] {
			limiter.prune();
		}
	}
}

impl AppState {
	/// The client's IP: the TCP peer, or behind a trusted proxy the last `X-Forwarded-For` entry (the one the proxy added).
	pub fn client_ip(&self, peer: SocketAddr, headers: &HeaderMap) -> String {
		if self.config.trust_proxy
			&& let Some(forwarded) = headers.get("x-forwarded-for").and_then(|value| value.to_str().ok())
			&& let Some(last) = forwarded.rsplit(',').next().map(str::trim).filter(|ip| !ip.is_empty())
		{
			return last.to_string();
		}
		peer.ip().to_string()
	}

	pub fn record_apns(&self, error: Option<String>) {
		let mut status = self.apns_status.lock().unwrap();
		let now = crate::time::now();
		match error {
			None => status.last_ok_at = Some(now),
			Some(error) => {
				status.last_error = Some(error);
				status.last_error_at = Some(now);
			}
		}
	}
}
