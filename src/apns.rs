use std::{
	sync::Mutex,
	time::{Duration, Instant},
};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;
use serde_json::Value;

use crate::{config::ApnsConfig, ticket::Environment, time::now};

const PRODUCTION: &str = "https://api.push.apple.com";
const SANDBOX: &str = "https://api.sandbox.push.apple.com";
/// Apple wants a new provider token at most every 60 minutes and at least every 20.
const TOKEN_LIFETIME_SECS: i64 = 50 * 60;

/// What Apple said about one push.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
	Sent,
	/// The token is gone (app removed, token for another environment or topic): the ticket is dead.
	Unregistered(String),
	/// Apple rejected the provider token: the `.p8` key, key ID or team ID is wrong or revoked.
	AuthFailed(String),
	/// Apple refused this push for another reason (payload, topic, ...).
	Rejected(String),
	/// Network, timeout, Apple overloaded or down: retrying later is fine.
	Failed(String),
}

pub struct Push<'a> {
	pub environment: Environment,
	pub topic: &'a str,
	pub device_token: &'a str,
	pub body: &'a Value,
	pub high_priority: bool,
	pub collapse_id: Option<&'a str>,
}

/// One HTTP/2 client to Apple, shared by all apps (one team key signs pushes for every bundle ID of the team).
pub struct Apns {
	http: reqwest::Client,
	key: EncodingKey,
	key_id: String,
	team_id: String,
	url_override: Option<String>,
	token: Mutex<Option<(String, i64)>>,
}

#[derive(Serialize)]
struct Claims<'a> {
	iss: &'a str,
	iat: i64,
}

impl Apns {
	pub fn new(config: &ApnsConfig) -> anyhow::Result<Self> {
		let key = EncodingKey::from_ec_pem(config.key_pem.as_bytes())
			.map_err(|err| anyhow::anyhow!("APNs key isn't an EC private key in PEM: {err}"))?;
		let mut http = reqwest::Client::builder()
			.timeout(Duration::from_secs(10))
			.pool_idle_timeout(Duration::from_secs(600));
		// A test server speaks HTTP/2 without TLS; Apple negotiates HTTP/2 through TLS ALPN.
		if config.url_override.as_deref().is_some_and(|url| url.starts_with("http://")) {
			http = http.http2_prior_knowledge();
		}
		Ok(Self {
			http: http.build()?,
			key,
			key_id: config.key_id.clone(),
			team_id: config.team_id.clone(),
			url_override: config.url_override.clone(),
			token: Mutex::new(None),
		})
	}

	pub fn key_id(&self) -> &str {
		&self.key_id
	}

	pub fn team_id(&self) -> &str {
		&self.team_id
	}

	fn provider_token(&self) -> Result<String, String> {
		let mut cached = self.token.lock().unwrap();
		if let Some((token, issued)) = cached.as_ref()
			&& now() - issued < TOKEN_LIFETIME_SECS
		{
			return Ok(token.clone());
		}

		let mut header = Header::new(Algorithm::ES256);
		header.kid = Some(self.key_id.clone());
		let issued = now();
		let token = jsonwebtoken::encode(
			&header,
			&Claims {
				iss: &self.team_id,
				iat: issued,
			},
			&self.key,
		)
		.map_err(|err| err.to_string())?;
		*cached = Some((token.clone(), issued));
		Ok(token)
	}

	/// After Apple rejects the provider token, the next push signs a new one.
	fn forget_token(&self) {
		*self.token.lock().unwrap() = None;
	}

	pub async fn send(&self, push: &Push<'_>) -> (Outcome, Duration) {
		let started = Instant::now();
		let outcome = self.try_send(push).await;
		if matches!(outcome, Outcome::AuthFailed(_)) {
			self.forget_token();
		}
		(outcome, started.elapsed())
	}

	async fn try_send(&self, push: &Push<'_>) -> Outcome {
		let token = match self.provider_token() {
			Ok(token) => token,
			Err(err) => return Outcome::AuthFailed(format!("signing the provider token failed: {err}")),
		};
		let base = self.url_override.as_deref().unwrap_or(match push.environment {
			Environment::Production => PRODUCTION,
			Environment::Sandbox => SANDBOX,
		});

		let mut request = self
			.http
			.post(format!("{base}/3/device/{}", push.device_token))
			.bearer_auth(token)
			.header("apns-topic", push.topic)
			.header("apns-push-type", "alert")
			.header("apns-priority", if push.high_priority { "10" } else { "5" })
			// Kept by Apple for a day while the phone is offline.
			.header("apns-expiration", (now() + 86_400).to_string())
			.json(push.body);
		if let Some(collapse_id) = push.collapse_id {
			request = request.header("apns-collapse-id", collapse_id);
		}

		let response = match request.send().await {
			Ok(response) => response,
			Err(err) => return Outcome::Failed(format!("request to Apple failed: {}", without_url(err))),
		};
		let status = response.status().as_u16();
		if status == 200 {
			return Outcome::Sent;
		}
		let reason = response
			.json::<Value>()
			.await
			.ok()
			.and_then(|body| body["reason"].as_str().map(str::to_string))
			.unwrap_or_else(|| format!("HTTP {status}"));
		classify(status, reason)
	}
}

/// Maps Apple's status and `reason` (https://developer.apple.com/documentation/usernotifications/handling-notification-responses-from-apns).
fn classify(status: u16, reason: String) -> Outcome {
	match (status, reason.as_str()) {
		(410, _) | (400, "BadDeviceToken" | "DeviceTokenNotForTopic") => Outcome::Unregistered(reason),
		(403, "InvalidProviderToken" | "ExpiredProviderToken" | "MissingProviderToken") => Outcome::AuthFailed(reason),
		(429, _) | (500.., _) => Outcome::Failed(reason),
		_ => Outcome::Rejected(reason),
	}
}

/// reqwest errors include the URL, which contains the device token.
fn without_url(err: reqwest::Error) -> String {
	let mut err_text = err.without_url().to_string();
	err_text.truncate(200);
	err_text
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn classifies_apple_answers() {
		assert_eq!(classify(410, "Unregistered".into()), Outcome::Unregistered("Unregistered".into()));
		assert_eq!(
			classify(400, "BadDeviceToken".into()),
			Outcome::Unregistered("BadDeviceToken".into())
		);
		assert_eq!(
			classify(403, "InvalidProviderToken".into()),
			Outcome::AuthFailed("InvalidProviderToken".into())
		);
		assert_eq!(classify(403, "BadCertificate".into()), Outcome::Rejected("BadCertificate".into()));
		assert_eq!(classify(429, "TooManyRequests".into()), Outcome::Failed("TooManyRequests".into()));
		assert_eq!(
			classify(503, "ServiceUnavailable".into()),
			Outcome::Failed("ServiceUnavailable".into())
		);
		assert_eq!(classify(400, "PayloadTooLarge".into()), Outcome::Rejected("PayloadTooLarge".into()));
	}
}
