use std::net::SocketAddr;

use anyhow::Context;
use hato::{config::Config, connect};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
	tracing_subscriber::fmt()
		.with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
		.init();
	let config = Config::from_env()?;

	match std::env::args().nth(1).as_deref() {
		None | Some("serve") => serve(config).await,
		Some("reset-admin") => reset_admin(config).await,
		Some(other) => anyhow::bail!("unknown command {other}; use `hato serve` or `hato reset-admin`"),
	}
}

async fn serve(config: Config) -> anyhow::Result<()> {
	let listen = config.listen;
	let state = hato::build_state(config).await?;
	hato::jobs::spawn(state.clone());

	let listener = tokio::net::TcpListener::bind(listen)
		.await
		.with_context(|| format!("binding {listen}"))?;
	tracing::info!("Hato listening on {listen}");
	axum::serve(listener, hato::router(state).into_make_service_with_connect_info::<SocketAddr>())
		.with_graceful_shutdown(shutdown())
		.await?;
	Ok(())
}

/// Lost password or authenticator: removes the admin and every session; the next start prints a new setup token.
async fn reset_admin(config: Config) -> anyhow::Result<()> {
	let db = connect(&config).await?;
	sqlx::query("DELETE FROM session").execute(&db).await?;
	sqlx::query("DELETE FROM admin").execute(&db).await?;
	println!("The admin was removed. Restart Hato and open /setup with the setup token from its log.");
	Ok(())
}

async fn shutdown() {
	let ctrl_c = tokio::signal::ctrl_c();
	#[cfg(unix)]
	let terminate = async {
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
			.expect("SIGTERM handler")
			.recv()
			.await;
	};
	#[cfg(not(unix))]
	let terminate = std::future::pending::<()>();
	tokio::select! {
		_ = ctrl_c => {},
		_ = terminate => {},
	}
	tracing::info!("shutting down");
}
