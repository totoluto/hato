use std::{collections::HashMap, net::SocketAddr, path::PathBuf};

/// Written by `hato install`; read by every command, so `sudo -u hato hato reset-admin` needs no extra setup.
pub const ENV_FILE: &str = "/etc/hato/hato.env";

use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};

/// Settings from the environment. Secrets never come from the database or the web interface.
#[derive(Clone)]
pub struct Config {
	pub listen: SocketAddr,
	pub database: PathBuf,
	/// The public origin, e.g. `https://push.example.com`: checked against `Origin` on admin writes.
	pub public_url: String,
	/// Read the client IP from the last `X-Forwarded-For` entry (behind Traefik or Caddy).
	pub trust_proxy: bool,
	/// Ticket keys by ID; `ticket_key_id` seals new tickets, the others still open old ones.
	pub ticket_keys: HashMap<String, [u8; 32]>,
	pub ticket_key_id: String,
	/// Seals the admin's TOTP secret at rest.
	pub data_key: [u8; 32],
	pub apns: Option<ApnsConfig>,
}

#[derive(Clone)]
pub struct ApnsConfig {
	pub key_pem: String,
	pub key_id: String,
	pub team_id: String,
	/// Overrides both Apple endpoints, for tests against a fake APNs server.
	pub url_override: Option<String>,
}

impl Config {
	pub fn from_env() -> Result<Self> {
		let var = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());

		let (ticket_key_id, ticket_keys) =
			parse_ticket_keys(&var("HATO_TICKET_KEYS").context("HATO_TICKET_KEYS is required (id:base64key,...)")?)?;
		let data_key =
			parse_key(&var("HATO_DATA_KEY").context("HATO_DATA_KEY is required (32 bytes, base64url)")?).context("HATO_DATA_KEY")?;

		let apns = match var("HATO_APNS_KEY_FILE") {
			None => None,
			Some(path) => Some(ApnsConfig {
				key_pem: std::fs::read_to_string(&path).with_context(|| format!("reading HATO_APNS_KEY_FILE {path}"))?,
				key_id: var("HATO_APNS_KEY_ID").context("HATO_APNS_KEY_ID is required with HATO_APNS_KEY_FILE")?,
				team_id: var("HATO_APNS_TEAM_ID").context("HATO_APNS_TEAM_ID is required with HATO_APNS_KEY_FILE")?,
				url_override: var("HATO_APNS_URL"),
			}),
		};

		let public_url = var("HATO_PUBLIC_URL").context("HATO_PUBLIC_URL is required, e.g. https://push.example.com")?;
		Ok(Self {
			listen: var("HATO_LISTEN")
				.unwrap_or_else(|| "0.0.0.0:8080".into())
				.parse()
				.context("HATO_LISTEN")?,
			database: var("HATO_DATABASE").unwrap_or_else(|| "/data/hato.db".into()).into(),
			public_url: public_url.trim_end_matches('/').to_string(),
			trust_proxy: var("HATO_TRUST_PROXY").is_some_and(|value| value == "true" || value == "1"),
			ticket_keys,
			ticket_key_id,
			data_key,
			apns,
		})
	}

	/// Cookies get `Secure` and HSTS is sent only when the public URL is https (plain http for local development).
	pub fn is_https(&self) -> bool {
		self.public_url.starts_with("https://")
	}
}

/// Sets `KEY=VALUE` lines from `path` that the environment doesn't set already. A missing file is fine (Docker, development).
///
/// Must run before any thread starts: it changes the process environment.
pub fn load_env_file(path: &str) -> Result<()> {
	let text = match std::fs::read_to_string(path) {
		Ok(text) => text,
		Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
		Err(err) => return Err(err).with_context(|| format!("reading {path}; run Hato as its user, e.g. `sudo -u hato hato ...`")),
	};
	for line in text
		.lines()
		.map(str::trim)
		.filter(|line| !line.is_empty() && !line.starts_with('#'))
	{
		let Some((key, value)) = line.split_once('=') else {
			bail!("{path}: expected KEY=VALUE, got {line:?}")
		};
		if std::env::var_os(key.trim()).is_none() {
			// SAFETY: called from `main` before the Tokio runtime or any other thread exists.
			unsafe { std::env::set_var(key.trim(), value.trim()) };
		}
	}
	Ok(())
}

/// `"k2:<base64>,k1:<base64>"`: the first key seals new tickets.
fn parse_ticket_keys(raw: &str) -> Result<(String, HashMap<String, [u8; 32]>)> {
	let mut keys = HashMap::new();
	let mut first = None;
	for entry in raw.split(',').map(str::trim).filter(|entry| !entry.is_empty()) {
		let Some((id, key)) = entry.split_once(':') else {
			bail!(
				"HATO_TICKET_KEYS entry without id: {id_hint}",
				id_hint = &entry[..entry.len().min(4)]
			)
		};
		if id.is_empty() || id.len() > 16 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
			bail!("HATO_TICKET_KEYS: key ids are 1-16 letters or digits");
		}
		keys.insert(
			id.to_string(),
			parse_key(key).with_context(|| format!("HATO_TICKET_KEYS key {id}"))?,
		);
		first.get_or_insert_with(|| id.to_string());
	}
	let first = first.context("HATO_TICKET_KEYS has no keys")?;
	Ok((first, keys))
}

fn parse_key(raw: &str) -> Result<[u8; 32]> {
	let bytes = BASE64_URL_SAFE_NO_PAD
		.decode(raw.trim().trim_end_matches('='))
		.context("not base64url")?;
	bytes.try_into().map_err(|_| anyhow::anyhow!("must be 32 bytes"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn first_ticket_key_seals_new_tickets() {
		let key = BASE64_URL_SAFE_NO_PAD.encode([7u8; 32]);
		let (current, keys) = parse_ticket_keys(&format!("k2:{key}, k1:{key}")).unwrap();
		assert_eq!(current, "k2");
		assert_eq!(keys.len(), 2);
		assert!(parse_ticket_keys("k1:short").is_err());
		assert!(parse_ticket_keys("bad id:x").is_err());
	}
}
