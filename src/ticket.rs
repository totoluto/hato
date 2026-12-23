use serde::{Deserialize, Serialize};

use crate::{config::Config, crypto};

/// Tickets are valid this long; apps renew them when fewer than 30 days are left.
pub const TICKET_LIFETIME_SECS: i64 = 90 * 24 * 60 * 60;

/// What a ticket carries. Only Hato can open it; the device token exists nowhere else on the relay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ticket {
	pub id: String,
	pub app: String,
	pub env: Environment,
	pub token: String,
	pub iat: i64,
	pub exp: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Environment {
	Production,
	Sandbox,
}

impl Environment {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Production => "production",
			Self::Sandbox => "sandbox",
		}
	}
}

fn aad(key_id: &str) -> Vec<u8> {
	format!("hato/ticket/v1/{key_id}").into_bytes()
}

impl Ticket {
	/// `t1.<key id>.<sealed JSON>`, sealed with the current ticket key.
	pub fn seal(&self, config: &Config) -> String {
		let key_id = &config.ticket_key_id;
		let json = serde_json::to_vec(self).expect("ticket serializes");
		format!("t1.{key_id}.{}", crypto::seal(&config.ticket_keys[key_id], &aad(key_id), &json))
	}

	/// `None` for anything that isn't a ticket sealed with one of the configured keys.
	pub fn open(sealed: &str, config: &Config) -> Option<Self> {
		let mut parts = sealed.splitn(3, '.');
		if parts.next()? != "t1" {
			return None;
		}
		let key_id = parts.next()?;
		let key = config.ticket_keys.get(key_id)?;
		let json = crypto::open(key, &aad(key_id), parts.next()?)?;
		serde_json::from_slice(&json).ok()
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashMap;

	use super::*;

	fn config(keys: &[(&str, u8)]) -> Config {
		Config {
			listen: "127.0.0.1:0".parse().unwrap(),
			database: ":memory:".into(),
			public_url: "http://localhost".into(),
			trust_proxy: false,
			ticket_keys: keys
				.iter()
				.map(|(id, byte)| (id.to_string(), [*byte; 32]))
				.collect::<HashMap<_, _>>(),
			ticket_key_id: keys[0].0.to_string(),
			data_key: [0; 32],
			apns: None,
		}
	}

	fn ticket() -> Ticket {
		Ticket {
			id: "abc".into(),
			app: "ch.example.app".into(),
			env: Environment::Sandbox,
			token: "ab".repeat(32),
			iat: 1,
			exp: 2,
		}
	}

	#[test]
	fn opens_tickets_of_older_keys_after_rotation() {
		let sealed = ticket().seal(&config(&[("k1", 1)]));
		assert!(sealed.starts_with("t1.k1."));

		let rotated = config(&[("k2", 2), ("k1", 1)]);
		assert_eq!(Ticket::open(&sealed, &rotated), Some(ticket()));
		assert!(ticket().seal(&rotated).starts_with("t1.k2."));
		assert_eq!(Ticket::open(&sealed, &config(&[("k2", 2)])), None, "retired key");
	}

	#[test]
	fn rejects_a_ticket_relabelled_with_another_key_id() {
		let both = config(&[("k1", 1), ("k2", 1)]);
		let sealed = ticket().seal(&both);
		let relabelled = sealed.replacen("t1.k1.", "t1.k2.", 1);
		assert_eq!(
			Ticket::open(&relabelled, &both),
			None,
			"the key id is bound through the associated data"
		);
		assert_eq!(Ticket::open("t2.k1.x", &both), None);
	}
}
