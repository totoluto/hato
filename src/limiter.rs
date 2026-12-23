use std::{collections::HashMap, sync::Mutex};

use crate::time::now;

/// Fixed-window counters in memory, keyed by IP, ticket or app.
/// shortcut: counters reset on restart and aren't shared between instances; Hato runs as one process.
pub struct Limiter {
	limit: u32,
	window_secs: i64,
	windows: Mutex<HashMap<String, (i64, u32)>>,
}

impl Limiter {
	pub fn new(limit: u32, window_secs: i64) -> Self {
		Self {
			limit,
			window_secs,
			windows: Mutex::new(HashMap::new()),
		}
	}

	/// Counts one hit. `Err(retry after seconds)` once the window's limit is used up.
	pub fn hit(&self, key: &str) -> Result<(), i64> {
		self.hit_with_limit(key, self.limit)
	}

	/// Like `hit`, with a limit that differs per key (per-app settings).
	pub fn hit_with_limit(&self, key: &str, limit: u32) -> Result<(), i64> {
		let now = now();
		let mut windows = self.windows.lock().unwrap();
		let (start, count) = windows.entry(key.to_string()).or_insert((now, 0));
		if now - *start >= self.window_secs {
			*start = now;
			*count = 0;
		}
		if *count >= limit {
			return Err(*start + self.window_secs - now);
		}
		*count += 1;
		Ok(())
	}

	/// Hits counted in the current window, without counting one.
	pub fn count(&self, key: &str) -> u32 {
		let now = now();
		let windows = self.windows.lock().unwrap();
		match windows.get(key) {
			Some((start, count)) if now - start < self.window_secs => *count,
			_ => 0,
		}
	}

	pub fn reset(&self, key: &str) {
		self.windows.lock().unwrap().remove(key);
	}

	/// Drops finished windows so the map doesn't grow with every IP ever seen.
	pub fn prune(&self) {
		let now = now();
		self.windows.lock().unwrap().retain(|_, (start, _)| now - *start < self.window_secs);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn blocks_after_the_limit_per_key() {
		let limiter = Limiter::new(2, 60);
		assert!(limiter.hit("a").is_ok());
		assert!(limiter.hit("a").is_ok());
		let retry = limiter.hit("a").unwrap_err();
		assert!((1..=60).contains(&retry));
		assert!(limiter.hit("b").is_ok(), "other keys are independent");
		assert_eq!(limiter.count("a"), 2);

		limiter.reset("a");
		assert!(limiter.hit("a").is_ok());
		assert!(limiter.hit_with_limit("c", 0).is_err());
	}
}
