use std::{collections::HashMap, sync::Arc, sync::Mutex, time::Duration};

use serde_json::json;
use sqlx::SqlitePool;

use crate::{settings::Settings, time::now};

/// Each event alerts at most once per hour, so a broken key doesn't flood the channel.
const COOLDOWN_SECS: i64 = 60 * 60;

/// Alerts to the owner's webhook (Discord, ntfy or plain JSON), configured in Settings.
pub struct Alerts {
	http: reqwest::Client,
	last_sent: Mutex<HashMap<&'static str, i64>>,
	/// `HATO_DATA_KEY`, which seals the webhook URL.
	data_key: [u8; 32],
}

impl Alerts {
	pub fn new(data_key: [u8; 32]) -> Self {
		Self {
			data_key,
			http: reqwest::Client::builder()
				.timeout(Duration::from_secs(10))
				.build()
				.expect("HTTP client"),
			last_sent: Mutex::new(HashMap::new()),
		}
	}

	/// Sends in the background; never blocks or fails the caller.
	pub fn raise(self: &Arc<Self>, db: &SqlitePool, event: &'static str, title: String, message: String) {
		{
			let mut last_sent = self.last_sent.lock().unwrap();
			if last_sent.get(event).is_some_and(|sent| now() - sent < COOLDOWN_SECS) {
				return;
			}
			last_sent.insert(event, now());
		}
		tracing::warn!(event, %title, %message, "alert");

		let (alerts, db) = (self.clone(), db.clone());
		tokio::spawn(async move {
			if let Err(err) = alerts.deliver(&db, event, &title, &message).await {
				tracing::warn!(event, error = %err, "alert webhook failed");
			}
		});
	}

	/// Also used by the "Send test alert" button, which waits for the answer.
	pub async fn deliver(&self, db: &SqlitePool, event: &str, title: &str, message: &str) -> anyhow::Result<()> {
		let settings = Settings::load(db).await?;
		let Some(url) = settings.webhook_url(&self.data_key) else {
			return Ok(());
		};

		let request = match settings.alert_format.as_str() {
			"discord" => self.http.post(&url).json(&json!({
				"embeds": [{"title": title, "description": message, "color": 0xF7768E, "footer": {"text": format!("Hato · {event}")}}],
				"allowed_mentions": {"parse": []},
			})),
			"ntfy" => self
				.http
				.post(&url)
				.header("Title", title)
				.header("Tags", "warning")
				.body(message.to_string()),
			_ => self
				.http
				.post(&url)
				.json(&json!({"event": event, "title": title, "message": message, "timestamp": now()})),
		};
		let response = request.send().await.map_err(|err| anyhow::anyhow!("{}", err.without_url()))?;
		anyhow::ensure!(response.status().is_success(), "webhook answered {}", response.status());
		Ok(())
	}
}
