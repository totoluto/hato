use std::net::SocketAddr;

use anyhow::Context;
use hato::{
	config::{self, Config},
	connect,
	system::{self, InstallOptions},
};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "usage:
  hato serve                      run the relay (default)
  hato setup-token                print a one-time setup token for /setup, valid for an hour
  hato reset-admin                remove the admin, then restart and run setup-token
  sudo hato install --domain push.example.com [--apns-key AuthKey.p8 --apns-key-id ID --apns-team-id ID]
  sudo hato update [vX.Y.Z]       install the latest (or this) release and restart";

fn main() -> anyhow::Result<()> {
	let args: Vec<String> = std::env::args().skip(1).collect();
	// install and update set the machine up; they don't read Hato's configuration.
	if !matches!(
		args.first().map(String::as_str),
		Some("install" | "update" | "help" | "--help" | "-h")
	) {
		config::load_env_file(config::ENV_FILE)?;
	}
	run(args)
}

#[tokio::main]
async fn run(args: Vec<String>) -> anyhow::Result<()> {
	tracing_subscriber::fmt()
		.with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
		.init();

	match args.first().map(String::as_str) {
		None | Some("serve") => serve(Config::from_env()?).await,
		Some("setup-token") => setup_token(Config::from_env()?).await,
		Some("reset-admin") => reset_admin(Config::from_env()?).await,
		Some("install") => system::install(install_options(&args[1..])?).await,
		Some("update") => system::update(args.get(1).cloned()).await,
		Some("help" | "--help" | "-h") => {
			println!("{USAGE}");
			Ok(())
		}
		Some(other) => anyhow::bail!("unknown command {other}\n{USAGE}"),
	}
}

fn install_options(args: &[String]) -> anyhow::Result<InstallOptions> {
	let flag = |name: &str| args.iter().position(|arg| arg == name).and_then(|i| args.get(i + 1)).cloned();
	Ok(InstallOptions {
		domain: flag("--domain").with_context(|| format!("--domain is required\n{USAGE}"))?,
		apns_key: flag("--apns-key"),
		apns_key_id: flag("--apns-key-id"),
		apns_team_id: flag("--apns-team-id"),
	})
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

/// Prints the token to the terminal only, so it never ends up in the journal or a log shipper.
async fn setup_token(config: Config) -> anyhow::Result<()> {
	// As root, SQLite would leave journal files the service user can't write.
	anyhow::ensure!(!system::is_root(), "run it as Hato's user: sudo -u hato hato setup-token");
	let db = connect(&config).await?;
	let token = hato::admin::auth::issue_setup_token(&db).await?;
	println!(
		"Open {}/setup within an hour and enter this one-time setup token:\n\n  {token}\n",
		config.public_url
	);
	Ok(())
}

/// Lost password or authenticator: removes the admin and every session; after a restart, `hato setup-token` allows a new setup.
async fn reset_admin(config: Config) -> anyhow::Result<()> {
	// As root, SQLite would leave journal files the service user can't write.
	anyhow::ensure!(!system::is_root(), "run it as Hato's user: sudo -u hato hato reset-admin");
	let db = connect(&config).await?;
	sqlx::query("DELETE FROM session").execute(&db).await?;
	sqlx::query("DELETE FROM admin").execute(&db).await?;
	println!("The admin was removed. Restart Hato (sudo systemctl restart hato), then run `sudo -u hato hato setup-token`.");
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
