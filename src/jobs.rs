use std::time::Duration;

use sqlx::FromRow;

use crate::{settings::Settings, state::SharedState, time::now};

/// Tickets past their expiry are kept this long, so the web interface still shows them as expired.
const EXPIRED_TICKET_KEEP_SECS: i64 = 30 * 86_400;
/// An app alerts when this share of its pushes in the last hour failed (with at least `MIN_PUSHES`).
const FAILURE_RATE: f64 = 0.2;
const MIN_PUSHES: i64 = 20;

/// Hourly: retention, expired tickets and sessions, limiter memory, failure-rate alerts.
pub fn spawn(state: SharedState) {
	tokio::spawn(async move {
		let mut interval = tokio::time::interval(Duration::from_secs(3600));
		loop {
			interval.tick().await;
			if let Err(err) = run(&state).await {
				tracing::warn!(error = %err, "hourly job failed");
			}
		}
	});
}

#[derive(FromRow)]
struct HourStats {
	name: String,
	total: i64,
	failed: i64,
}

pub async fn run(state: &SharedState) -> sqlx::Result<()> {
	let now = now();
	let settings = Settings::load(&state.db).await?;
	sqlx::query("DELETE FROM delivery WHERE created_at < ?")
		.bind(now - settings.delivery_retention_days * 86_400)
		.execute(&state.db)
		.await?;
	sqlx::query("DELETE FROM daily_stat WHERE day < ?")
		.bind(crate::time::utc_day(now - 365 * 86_400))
		.execute(&state.db)
		.await?;
	sqlx::query("DELETE FROM ticket WHERE expires_at < ?")
		.bind(now - EXPIRED_TICKET_KEEP_SECS)
		.execute(&state.db)
		.await?;
	sqlx::query("DELETE FROM session WHERE created_at < ? OR last_seen_at < ?")
		.bind(now - 12 * 3600)
		.bind(now - 3600)
		.execute(&state.db)
		.await?;
	state.limits.prune();

	let stats = sqlx::query_as::<_, HourStats>(
		"SELECT app.name, COUNT(*) AS total, SUM(delivery.result IN ('failed', 'rejected')) AS failed
		 FROM delivery JOIN app ON app.id = delivery.app_id WHERE delivery.created_at >= ? GROUP BY app.id",
	)
	.bind(now - 3600)
	.fetch_all(&state.db)
	.await?;
	for app in stats
		.iter()
		.filter(|app| app.total >= MIN_PUSHES && app.failed as f64 / app.total as f64 >= FAILURE_RATE)
	{
		state.alerts.raise(
			&state.db,
			"delivery.failure-rate-high",
			format!("Pushes for {} are failing", app.name),
			format!(
				"{} of {} pushes in the last hour failed. See Deliveries in Hato for Apple's reasons.",
				app.failed, app.total
			),
		);
	}
	Ok(())
}
