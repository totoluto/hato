use aes_gcm::{
	Aes256Gcm, KeyInit, Nonce,
	aead::{Aead, Payload},
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use rand::RngExt;

/// AES-256-GCM with a random nonce: `base64url(nonce ‖ ciphertext ‖ tag)`.
/// `aad` binds the value to its purpose, so a ticket can't be passed off as a TOTP secret.
pub fn seal(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> String {
	let nonce: [u8; 12] = rand::rng().random();
	let cipher = Aes256Gcm::new(key.into());
	let ciphertext = cipher
		.encrypt(&Nonce::from(nonce), Payload { msg: plaintext, aad })
		.expect("AES-GCM encryption of a bounded message");

	let mut out = nonce.to_vec();
	out.extend_from_slice(&ciphertext);
	BASE64_URL_SAFE_NO_PAD.encode(out)
}

/// `None` for anything that isn't a value sealed with this key and `aad`.
pub fn open(key: &[u8; 32], aad: &[u8], sealed: &str) -> Option<Vec<u8>> {
	let bytes = BASE64_URL_SAFE_NO_PAD.decode(sealed).ok()?;
	if bytes.len() < 12 + 16 {
		return None;
	}
	let (nonce, ciphertext) = bytes.split_at(12);
	let nonce = Nonce::try_from(nonce).ok()?;
	Aes256Gcm::new(key.into()).decrypt(&nonce, Payload { msg: ciphertext, aad }).ok()
}

pub fn random_token(bytes: usize) -> String {
	let mut buffer = vec![0u8; bytes];
	rand::rng().fill(&mut buffer[..]);
	BASE64_URL_SAFE_NO_PAD.encode(buffer)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn round_trips_and_rejects_tampering() {
		let key = [1u8; 32];
		let sealed = seal(&key, b"a", b"secret");
		assert_eq!(open(&key, b"a", &sealed).unwrap(), b"secret");
		assert!(open(&key, b"b", &sealed).is_none(), "other purpose");
		assert!(open(&[2u8; 32], b"a", &sealed).is_none(), "other key");

		let mut bytes = BASE64_URL_SAFE_NO_PAD.decode(&sealed).unwrap();
		bytes[13] ^= 1;
		assert!(open(&key, b"a", &BASE64_URL_SAFE_NO_PAD.encode(bytes)).is_none(), "flipped bit");
	}

	/// The content test vector from docs/CONTRACT.md, so servers and the iOS extension can check their side against it.
	#[test]
	fn opens_the_contract_test_vector() {
		let key: [u8; 32] = core::array::from_fn(|i| i as u8);
		let payload = "AAECAwQFBgcICQoLPCCicrGJpzm3Y8f-04URDqOh4laDEisZGA6WpXkGd9wjPIyewKVruk6GHILm6U1bmnklzhWY7Yh60X9KXafV3MAP6Er94BdSMmWaVNu7PcoUqKwUEw0nSsff67wMmdTo5Zw2kcpj5DjseViQcldMENQOFsSR6h24MFYWv26itRaqRIrIktieNjQ";
		let plaintext = open(&key, b"hato/content/v1", payload).unwrap();
		assert!(
			String::from_utf8(plaintext)
				.unwrap()
				.starts_with(r#"{"title":"Public website is down""#)
		);
	}
}
