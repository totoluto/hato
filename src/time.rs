use std::time::{SystemTime, UNIX_EPOCH};

/// Unix seconds.
pub fn now() -> i64 {
	SystemTime::now().duration_since(UNIX_EPOCH).expect("clock after 1970").as_secs() as i64
}

/// The UTC day of a Unix time as `YYYY-MM-DD` (Howard Hinnant's civil-from-days).
pub fn utc_day(unix: i64) -> String {
	let days = unix.div_euclid(86_400);
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = yoe + era * 400 + i64::from(month <= 2);
	format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn formats_utc_days() {
		assert_eq!(utc_day(0), "1970-01-01");
		assert_eq!(utc_day(951_782_400), "2000-02-29");
		assert_eq!(utc_day(1_798_070_399), "2026-12-23");
		assert_eq!(utc_day(1_798_070_400), "2026-12-24");
	}
}
