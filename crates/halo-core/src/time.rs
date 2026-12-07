use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
	SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_millis() as i64).unwrap_or(0)
}

pub fn parse_rfc3339_ms(text: &str) -> Option<i64> {
	let bytes = text.as_bytes();
	if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
		return None;
	}
	let number = |from: usize, to: usize| -> Option<i64> { text.get(from..to)?.parse::<i64>().ok() };
	let year = number(0, 4)?;
	let month = number(5, 7)?;
	let day = number(8, 10)?;
	let hour = number(11, 13)?;
	let minute = number(14, 16)?;
	let second = number(17, 19)?;
	let mut index = 19;
	let mut millis = 0;
	if bytes.get(index) == Some(&b'.') {
		index += 1;
		let start = index;
		while index < bytes.len() && bytes[index].is_ascii_digit() {
			index += 1;
		}
		let digits = &text[start..index];
		let padded = format!("{:0<3}", &digits[..digits.len().min(3)]);
		millis = padded.parse::<i64>().ok()?;
	}
	let offset = match bytes.get(index) {
		Some(b'Z') | Some(b'z') | None => 0,
		Some(sign @ (b'+' | b'-')) => {
			let hours = number(index + 1, index + 3)?;
			let minutes = number(index + 4, index + 6)?;
			let total = (hours * 60 + minutes) * 60_000;
			if *sign == b'+' {
				total
			} else {
				-total
			}
		}
		_ => return None,
	};
	let days = days_from_civil(year, month, day);
	Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis - offset)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
	let year = if month <= 2 { year - 1 } else { year };
	let era = if year >= 0 { year } else { year - 399 } / 400;
	let year_of_era = year - era * 400;
	let month_index = (month + 9) % 12;
	let day_of_year = (153 * month_index + 2) / 5 + day - 1;
	let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
	era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
	use super::parse_rfc3339_ms;

	#[test]
	fn parses_utc_timestamps() {
		assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
		assert_eq!(parse_rfc3339_ms("2026-12-07T17:11:35.961Z"), Some(1_796_663_495_961));
		assert_eq!(parse_rfc3339_ms("2026-12-07T18:11:35.961+01:00"), Some(1_796_663_495_961));
	}

	#[test]
	fn rejects_garbage() {
		assert_eq!(parse_rfc3339_ms("hier"), None);
		assert_eq!(parse_rfc3339_ms(""), None);
	}
}