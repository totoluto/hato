use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

pub const ALERT_FORMATS: [&str; 3] = ["discord", "ntfy", "json"];

/// The few settings changed in the web interface. Keys and secrets stay in the environment.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
	pub alert_webhook_url: Option<String>,
	pub alert_format: String,
	pub delivery_retention_days: i64,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			alert_webhook_url: None,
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
				"alert_webhook_url" => settings.alert_webhook_url = Some(value),
				"alert_format" => settings.alert_format = value,
				"delivery_retention_days" => settings.delivery_retention_days = value.parse().unwrap_or(settings.delivery_retention_days),
				_ => {}
			}
		}
		Ok(settings)
	}

	pub async fn save(&self, db: &SqlitePool) -> sqlx::Result<()> {
		let mut tx = db.begin().await?;
		sqlx::query("DELETE FROM setting").execute(&mut *tx).await?;
		let values = [
			("alert_webhook_url", self.alert_webhook_url.clone()),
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
