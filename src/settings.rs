use sqlx::SqlitePool;

use crate::crypto;

pub const ALERT_FORMATS: [&str; 3] = ["discord", "ntfy", "json"];
/// A webhook URL is a credential (Discord and ntfy put the secret into it), so it is sealed at rest.
const WEBHOOK_AAD: &[u8] = b"hato/webhook/v1";

/// The few settings changed in the web interface. Keys and secrets stay in the environment.
#[derive(Debug, Clone)]
pub struct Settings {
	/// Sealed with `HATO_DATA_KEY`; read it with [`Settings::webhook_url`].
	pub alert_webhook: Option<String>,
	pub alert_format: String,
	pub delivery_retention_days: i64,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			alert_webhook: None,
			alert_format: "discord".into(),
			delivery_retention_days: 30,
		}
	}
}

impl Settings {
	pub async fn load(db: &SqlitePool) -> sqlx::Result<Self> {
		let mut settings = Self::default();
		for (key, value) in sqlx::query_as::<_, (String, String)>("SELECT key, value FROM setting")
			.fetch_all(db)
			.await?
		{
			match key.as_str() {
				"alert_webhook_url" => settings.alert_webhook = Some(value),
				"alert_format" => settings.alert_format = value,
				"delivery_retention_days" => settings.delivery_retention_days = value.parse().unwrap_or(settings.delivery_retention_days),
				_ => {}
			}
		}
		Ok(settings)
	}

	pub fn webhook_url(&self, key: &[u8; 32]) -> Option<String> {
		let stored = self.alert_webhook.as_deref()?;
		match crypto::open(key, WEBHOOK_AAD, stored) {
			Some(url) => String::from_utf8(url).ok(),
			// v0.1.0 stored the URL in plain text; the next save seals it.
			None => stored.contains("://").then(|| stored.to_string()),
		}
	}

	pub fn set_webhook_url(&mut self, key: &[u8; 32], url: Option<&str>) {
		self.alert_webhook = url.map(|url| crypto::seal(key, WEBHOOK_AAD, url.as_bytes()));
	}

	pub async fn save(&self, db: &SqlitePool) -> sqlx::Result<()> {
		let mut tx = db.begin().await?;
		sqlx::query("DELETE FROM setting").execute(&mut *tx).await?;
		let values = [
			("alert_webhook_url", self.alert_webhook.clone()),
			("alert_format", Some(self.alert_format.clone())),
			("delivery_retention_days", Some(self.delivery_retention_days.to_string())),
		];
		for (key, value) in values {
			if let Some(value) = value {
				sqlx::query("INSERT INTO setting (key, value) VALUES (?, ?)")
					.bind(key)
					.bind(value)
					.execute(&mut *tx)
					.await?;
			}
		}
		tx.commit().await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn seals_the_webhook_url_and_still_reads_a_plain_one() {
		let key = [5u8; 32];
		let mut settings = Settings::default();
		settings.set_webhook_url(&key, Some("https://ntfy.sh/secret-topic"));
		assert!(!settings.alert_webhook.as_ref().unwrap().contains("secret-topic"));
		assert_eq!(settings.webhook_url(&key).as_deref(), Some("https://ntfy.sh/secret-topic"));
		assert_eq!(settings.webhook_url(&[6u8; 32]), None, "another key");

		settings.alert_webhook = Some("https://ntfy.sh/old".into());
		assert_eq!(settings.webhook_url(&key).as_deref(), Some("https://ntfy.sh/old"));
	}
}
