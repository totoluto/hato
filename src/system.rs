//! `hato install` and `hato update`: run Hato on a plain Debian/Ubuntu server with systemd and Caddy.

use std::{
	fs,
	io::Write,
	os::unix::fs::{OpenOptionsExt, PermissionsExt, chown},
	path::Path,
	process::Command,
	time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, prelude::BASE64_STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};

use crate::{config::ENV_FILE, crypto};

const REPO: &str = "https://github.com/totoluto/hato";
/// The public half of the key CI signs releases with (secret `HATO_RELEASE_KEY`).
const RELEASE_KEY: &str = include_str!("../deploy/release-key.pem");
/// An Ed25519 public key in PEM is this fixed DER header followed by the 32 key bytes.
const ED25519_SPKI_HEADER: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
const BIN: &str = "/usr/local/bin/hato";
const CONFIG_DIR: &str = "/etc/hato";
const APNS_KEY: &str = "/etc/hato/apns.p8";
const UNIT: &str = "/etc/systemd/system/hato.service";
const CADDYFILE: &str = "/etc/caddy/Caddyfile";
const LISTEN: &str = "127.0.0.1:8080";

const UNIT_FILE: &str = "[Unit]
Description=Hato push relay
After=network-online.target
Wants=network-online.target

[Service]
User=hato
Group=hato
ExecStart=/usr/local/bin/hato serve
Restart=on-failure
RestartSec=2
StateDirectory=hato
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX
RestrictNamespaces=yes
RestrictRealtime=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
CapabilityBoundingSet=
UMask=0077

[Install]
WantedBy=multi-user.target
";

pub struct InstallOptions {
	pub domain: String,
	pub apns_key: Option<String>,
	pub apns_key_id: Option<String>,
	pub apns_team_id: Option<String>,
}

/// Idempotent: keeps an existing env file (and with it the keys), rewrites the unit and the Caddy site.
pub async fn install(options: InstallOptions) -> Result<()> {
	require_root()?;
	let domain = options.domain.trim().trim_start_matches("https://").trim_end_matches('/');
	ensure!(
		!domain.is_empty() && domain.contains('.') && domain.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
		"--domain must be a host name like push.example.com"
	);
	ensure!(which("caddy"), "Caddy is missing: `apt install caddy` first");

	if !succeeds("id", &["-u", "hato"]) {
		run(
			"useradd",
			&[
				"--system",
				"--home-dir",
				"/var/lib/hato",
				"--no-create-home",
				"--shell",
				"/usr/sbin/nologin",
				"hato",
			],
		)?;
	}
	let gid = group_id("hato")?;

	let exe = std::env::current_exe().context("finding this binary")?;
	if exe != Path::new(BIN) {
		replace_binary(&fs::read(&exe)?)?;
	}

	fs::create_dir_all(CONFIG_DIR)?;
	restrict(CONFIG_DIR, 0o750, gid)?;
	if let Some(key) = &options.apns_key {
		fs::copy(key, APNS_KEY).with_context(|| format!("copying the APNs key {key}"))?;
		restrict(APNS_KEY, 0o640, gid)?;
	}
	write_env(ENV_FILE, domain, &options, gid)?;

	fs::write(UNIT, UNIT_FILE)?;
	write_caddy_site(domain)?;

	run("systemctl", &["daemon-reload"])?;
	run("systemctl", &["enable", "hato"])?;
	// restart, not start: a second run must load a changed env file.
	run("systemctl", &["restart", "hato"])?;
	run("systemctl", &["reload-or-restart", "caddy"])?;
	wait_for_health().await?;

	println!("\nHato runs on https://{domain}.");
	println!("Get the one-time setup token with `sudo -u hato hato setup-token` and open https://{domain}/setup");
	if !fs::read_to_string(ENV_FILE)?.contains("\nHATO_APNS_KEY_FILE=") {
		println!("No Apple key yet: run `hato install` again with --apns-key, --apns-key-id and --apns-team-id.");
	}
	Ok(())
}

/// Keeps an existing env file (adding the Apple key when given); fresh keys only when there is no file at all.
fn write_env(path: &str, domain: &str, options: &InstallOptions, gid: u32) -> Result<()> {
	match fs::read_to_string(path) {
		Ok(existing) => {
			println!("Keeping the keys in {path}: they open the existing tickets and admin.");
			if let Some(apns) = apns_lines(options) {
				write_restricted(path, &with_apns(&existing, &apns), gid)?;
				println!("Set the Apple key in {path}.");
			}
		}
		Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
			write_restricted(path, &env_file(domain, options), gid)?;
			println!("Wrote {path} with new keys.");
		}
		// New keys over an unreadable file would lock out every ticket and the admin.
		Err(err) => return Err(err).with_context(|| format!("reading {path}; fix or restore it, then run install again")),
	}
	Ok(())
}

/// Written next to it with tight permissions, then renamed: never a half-written or world-readable file with the keys.
fn write_restricted(path: &str, contents: &str, gid: u32) -> Result<()> {
	let new = format!("{path}.new");
	let mut file = fs::OpenOptions::new()
		.write(true)
		.create(true)
		.truncate(true)
		.mode(0o600)
		.open(&new)
		.with_context(|| format!("writing {new}"))?;
	file.write_all(contents.as_bytes())?;
	file.sync_all()?;
	restrict(&new, 0o640, gid)?;
	fs::rename(&new, path).with_context(|| format!("replacing {path}"))
}

/// The Apple key lines, when all three flags are given.
fn apns_lines(options: &InstallOptions) -> Option<String> {
	match (&options.apns_key, &options.apns_key_id, &options.apns_team_id) {
		(Some(_), Some(key_id), Some(team_id)) => Some(format!(
			"HATO_APNS_KEY_FILE={APNS_KEY}\nHATO_APNS_KEY_ID={key_id}\nHATO_APNS_TEAM_ID={team_id}\n"
		)),
		_ => None,
	}
}

/// Replaces the Apple key lines (set or commented out) of an existing env file.
fn with_apns(env: &str, apns: &str) -> String {
	let kept: String = env
		.lines()
		.filter(|line| !line.trim_start_matches(['#', ' ']).starts_with("HATO_APNS_"))
		.map(|line| format!("{line}\n"))
		.collect();
	kept + apns
}

fn env_file(domain: &str, options: &InstallOptions) -> String {
	let apns =
		apns_lines(options).unwrap_or_else(|| format!("# HATO_APNS_KEY_FILE={APNS_KEY}\n# HATO_APNS_KEY_ID=\n# HATO_APNS_TEAM_ID=\n"));
	format!(
		"# Written by `hato install`. Back this file up: without its keys, every ticket and the admin login are lost.\n\
		 HATO_PUBLIC_URL=https://{domain}\n\
		 HATO_LISTEN={LISTEN}\n\
		 HATO_DATABASE=/var/lib/hato/hato.db\n\
		 HATO_TRUST_PROXY=true\n\
		 HATO_TICKET_KEYS=k1:{}\n\
		 HATO_DATA_KEY={}\n\
		 {apns}",
		crypto::random_token(32),
		crypto::random_token(32),
	)
}

/// The Caddyfile Debian ships only serves a placeholder page, so a file without our marker is kept once as `.orig` and replaced.
fn write_caddy_site(domain: &str) -> Result<()> {
	const MARKER: &str = "# managed by hato install";
	let existing = fs::read_to_string(CADDYFILE).unwrap_or_default();
	if !existing.is_empty() && !existing.contains(MARKER) {
		fs::rename(CADDYFILE, format!("{CADDYFILE}.orig"))?;
		println!("Moved the old Caddyfile to {CADDYFILE}.orig.");
	}
	fs::create_dir_all("/etc/caddy")?;
	fs::write(
		CADDYFILE,
		format!("{MARKER}\n{domain} {{\n\tencode gzip\n\treverse_proxy {LISTEN}\n}}\n"),
	)?;
	Ok(())
}

/// Replaces the binary with a release (the latest, or `version` like `v0.2.0`), restarts and rolls back if Hato doesn't come up.
pub async fn update(version: Option<String>) -> Result<()> {
	require_root()?;
	// A fork (or a test) points this at its own GitHub repository.
	let repo = std::env::var("HATO_RELEASES").unwrap_or_else(|_| REPO.to_string());
	let http = reqwest::Client::builder()
		.timeout(Duration::from_secs(120))
		.user_agent("hato-update")
		.build()?;
	let tag = match version {
		Some(tag) => tag,
		// GitHub redirects /releases/latest to /releases/tag/<tag>.
		None => {
			let response = http.get(format!("{repo}/releases/latest")).send().await?.error_for_status()?;
			response.url().path().rsplit('/').next().context("no release found")?.to_string()
		}
	};
	let current = format!("v{}", env!("CARGO_PKG_VERSION"));
	if tag == current {
		println!("Hato {current} is up to date.");
		return Ok(());
	}

	let asset = format!("{repo}/releases/download/{tag}/hato-{}-linux", std::env::consts::ARCH);
	println!("Downloading Hato {tag} (running {current})...");
	let binary = http
		.get(&asset)
		.send()
		.await?
		.error_for_status()
		.with_context(|| format!("downloading {asset}"))?
		.bytes()
		.await?;
	let signature = http
		.get(format!("{asset}.sig"))
		.send()
		.await?
		.error_for_status()
		.with_context(|| format!("downloading {asset}.sig"))?
		.bytes()
		.await?;
	verify_release(RELEASE_KEY, &binary, &signature)?;

	let old = format!("{BIN}.old");
	fs::copy(BIN, &old).context("backing up the current binary")?;
	replace_binary(&binary)?;

	if let Err(err) = restart().await {
		eprintln!("Hato {tag} didn't start ({err:#}); going back to {current}.");
		fs::rename(&old, BIN)?;
		restart().await.context("the previous version doesn't start either")?;
		bail!("update to {tag} failed; see journalctl -u hato");
	}
	fs::remove_file(&old)?;
	println!("Updated to Hato {tag}.");
	Ok(())
}

/// Restarts the service and waits until it answers. `reset-failed` clears the start limit a crashing release may have hit.
async fn restart() -> Result<()> {
	run("systemctl", &["reset-failed", "hato"])?;
	run("systemctl", &["restart", "hato"])?;
	wait_for_health().await
}

/// Write next to it, then rename: the running binary can't be overwritten ("text file busy"), but it can be replaced.
fn replace_binary(binary: &[u8]) -> Result<()> {
	let new = format!("{BIN}.new");
	fs::write(&new, binary).with_context(|| format!("writing {new}"))?;
	fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
	fs::rename(&new, BIN).with_context(|| format!("replacing {BIN}"))
}

async fn wait_for_health() -> Result<()> {
	let url = format!("http://{LISTEN}/v1/health");
	for _ in 0..20 {
		tokio::time::sleep(Duration::from_millis(500)).await;
		if reqwest::get(&url).await.is_ok_and(|response| response.status().is_success()) {
			return Ok(());
		}
	}
	bail!("no answer from http://{LISTEN}/v1/health within 10 seconds")
}

pub fn is_root() -> bool {
	let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
	status
		.lines()
		.find_map(|line| line.strip_prefix("Uid:"))
		.and_then(|ids| ids.split_whitespace().next())
		== Some("0")
}

fn require_root() -> Result<()> {
	ensure!(is_root(), "run this with sudo");
	Ok(())
}

fn restrict(path: &str, mode: u32, gid: u32) -> Result<()> {
	chown(path, Some(0), Some(gid)).with_context(|| format!("chown {path}"))?;
	fs::set_permissions(path, fs::Permissions::from_mode(mode)).with_context(|| format!("chmod {path}"))
}

fn group_id(name: &str) -> Result<u32> {
	let output = Command::new("getent").args(["group", name]).output()?;
	let line = String::from_utf8(output.stdout)?;
	line.split(':')
		.nth(2)
		.and_then(|gid| gid.trim().parse().ok())
		.with_context(|| format!("group {name} not found"))
}

fn run(program: &str, args: &[&str]) -> Result<()> {
	let status = Command::new(program)
		.args(args)
		.status()
		.with_context(|| format!("starting {program}"))?;
	ensure!(status.success(), "`{program} {}` failed", args.join(" "));
	Ok(())
}

fn succeeds(program: &str, args: &[&str]) -> bool {
	Command::new(program)
		.args(args)
		.stdout(std::process::Stdio::null())
		.stderr(std::process::Stdio::null())
		.status()
		.is_ok_and(|s| s.success())
}

fn which(program: &str) -> bool {
	succeeds("sh", &["-c", &format!("command -v {program}")])
}

/// Checks that CI signed `binary` with the release key: a raw Ed25519 signature, as `openssl pkeyutl -sign -rawin` writes it.
fn verify_release(key_pem: &str, binary: &[u8], signature: &[u8]) -> Result<()> {
	let der = BASE64_STANDARD.decode(key_pem.lines().filter(|line| !line.starts_with("-----")).collect::<String>())?;
	let key: &[u8; 32] = der
		.strip_prefix(&ED25519_SPKI_HEADER[..])
		.and_then(|key| key.try_into().ok())
		.context("the release key is not an Ed25519 public key")?;
	let signature = Signature::from_slice(signature).context("the release signature is not 64 bytes")?;
	VerifyingKey::from_bytes(key)?
		.verify_strict(binary, &signature)
		.context("signature mismatch: the download is broken or wasn't signed with Hato's release key")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn writes_a_complete_env_file() {
		let options = InstallOptions {
			domain: "push.example.com".into(),
			apns_key: Some("/tmp/AuthKey.p8".into()),
			apns_key_id: Some("KEY1".into()),
			apns_team_id: Some("TEAM1".into()),
		};
		let env = env_file("push.example.com", &options);
		for line in [
			"HATO_PUBLIC_URL=https://push.example.com",
			"HATO_TRUST_PROXY=true",
			"HATO_APNS_KEY_FILE=/etc/hato/apns.p8",
			"HATO_APNS_TEAM_ID=TEAM1",
		] {
			assert!(env.lines().any(|l| l == line), "{line}");
		}
		let ticket_keys = env.lines().find_map(|l| l.strip_prefix("HATO_TICKET_KEYS=k1:")).unwrap();
		assert_eq!(ticket_keys.len(), 43, "32 bytes base64url");
		assert_ne!(env, env_file("push.example.com", &options), "fresh keys every time");
	}

	#[test]
	fn sets_the_apple_key_in_an_existing_env_file() {
		let existing = "HATO_DATA_KEY=x\n# HATO_APNS_KEY_FILE=/etc/hato/apns.p8\n# HATO_APNS_KEY_ID=\nHATO_APNS_TEAM_ID=OLD\n";
		let updated = with_apns(existing, "HATO_APNS_KEY_ID=NEW\n");
		assert_eq!(updated, "HATO_DATA_KEY=x\nHATO_APNS_KEY_ID=NEW\n");
	}

	#[test]
	fn keeps_an_env_file_it_cannot_read() {
		let path = std::env::temp_dir().join(format!("hato-env-{}", std::process::id()));
		let path = path.to_str().unwrap();
		fs::write(path, b"HATO_DATA_KEY=\xff").unwrap();
		let options = InstallOptions {
			domain: "push.example.com".into(),
			apns_key: None,
			apns_key_id: None,
			apns_team_id: None,
		};

		let err = write_env(path, "push.example.com", &options, 0).unwrap_err();
		assert!(format!("{err:#}").starts_with(&format!("reading {path}")), "{err:#}");
		assert_eq!(fs::read(path).unwrap(), b"HATO_DATA_KEY=\xff", "no new keys over it");
		fs::remove_file(path).unwrap();
	}

	#[test]
	fn accepts_only_binaries_signed_with_the_release_key() {
		use ed25519_dalek::{Signer, SigningKey};
		let signing = SigningKey::from_bytes(&[7; 32]);
		let der = [&ED25519_SPKI_HEADER[..], signing.verifying_key().as_bytes()].concat();
		let pem = format!(
			"-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----\n",
			BASE64_STANDARD.encode(der)
		);
		let signature = signing.sign(b"hato binary").to_bytes();

		assert!(verify_release(&pem, b"hato binary", &signature).is_ok());
		assert!(verify_release(&pem, b"hato binarx", &signature).is_err(), "changed binary");
		assert!(verify_release(&pem, b"hato binary", &signature[..63]).is_err(), "short signature");
		let other_key = verify_release(RELEASE_KEY, b"hato binary", &signature).unwrap_err();
		assert!(
			format!("{other_key:#}").starts_with("signature mismatch"),
			"the shipped key parses: {other_key:#}"
		);
	}
}
