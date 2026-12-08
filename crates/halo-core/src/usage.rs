use serde::{Deserialize, Serialize};

pub const NOTICE_PERCENT: f64 = 80.0;
pub const THRESHOLDS: [u32; 3] = [80, 90, 95];
pub const STALE_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Window {
	FiveHour,
	SevenDay,
	Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZonedTime {
	pub hour: u32,
	pub minute: u32,
	pub month: Option<u32>,
	pub day: Option<u32>,
	pub zone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitMessage {
	pub window: Window,
	pub resets: Option<ZonedTime>,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

pub fn parse_limit_message(text: &str) -> Option<LimitMessage> {
	let lower = text.to_lowercase();
	if !lower.contains("limit") || !(lower.contains("hit your") || lower.contains("reached") || lower.contains("resets")) {
		return None;
	}
	let window = if lower.contains("weekly") || lower.contains("7-day") || lower.contains("week") {
		Window::SevenDay
	} else if lower.contains("session") || lower.contains("5-hour") || lower.contains("5 hour") {
		Window::FiveHour
	} else {
		Window::Unknown
	};
	let resets = lower.find("resets").and_then(|index| parse_reset(&text[index + "resets".len()..]));
	Some(LimitMessage { window, resets })
}

fn parse_reset(rest: &str) -> Option<ZonedTime> {
	let rest = rest.trim_start_matches([' ', ':']);
	let rest = rest.strip_prefix("at ").unwrap_or(rest);
	let (body, zone) = match (rest.find('('), rest.find(')')) {
		(Some(open), Some(close)) if close > open => (&rest[..open], Some(rest[open + 1..close].trim().to_owned()).filter(|zone| !zone.is_empty())),
		_ => (rest, None),
	};
	let body = body.trim().trim_end_matches(['.', ',']);
	let (date, clock) = match body.rsplit_once(',') {
		Some((date, clock)) => (Some(date.trim()), clock.trim()),
		None => (None, body),
	};
	let (month, day) = match date {
		Some(date) => {
			let mut parts = date.split_whitespace();
			let month = parts.next().and_then(|name| MONTHS.iter().position(|candidate| name.to_lowercase().starts_with(candidate))).map(|index| index as u32 + 1);
			let day = parts.next().and_then(|value| value.trim_end_matches(|character: char| !character.is_ascii_digit()).parse().ok());
			(month, day)
		}
		None => (None, None),
	};
	let clock = clock.split_whitespace().next()?.to_lowercase();
	let (digits, meridiem) = if let Some(value) = clock.strip_suffix("am") {
		(value, Some(false))
	} else if let Some(value) = clock.strip_suffix("pm") {
		(value, Some(true))
	} else {
		(clock.as_str(), None)
	};
	let (hour, minute) = match digits.split_once(':') {
		Some((hour, minute)) => (hour.parse::<u32>().ok()?, minute.parse::<u32>().ok()?),
		None => (digits.parse::<u32>().ok()?, 0),
	};
	let hour = match meridiem {
		Some(true) if hour < 12 => hour + 12,
		Some(false) if hour == 12 => 0,
		_ => hour,
	};
	if hour > 23 || minute > 59 {
		return None;
	}
	Some(ZonedTime { hour, minute, month, day, zone })
}

#[cfg(test)]
mod tests {
	use super::{parse_limit_message, Window, ZonedTime};

	fn zoned(hour: u32, minute: u32, month: Option<u32>, day: Option<u32>, zone: &str) -> Option<ZonedTime> {
		Some(ZonedTime { hour, minute, month, day, zone: Some(zone.to_owned()) })
	}

	#[test]
	fn reads_the_session_limit() {
		let message = parse_limit_message("You've hit your session limit · resets 9:50pm (Europe/Paris)").unwrap();
		assert_eq!(message.window, Window::FiveHour);
		assert_eq!(message.resets, zoned(21, 50, None, None, "Europe/Paris"));
	}

	#[test]
	fn reads_the_five_hour_limit_at_midnight() {
		let message = parse_limit_message("You've hit your 5-hour limit · resets 12am (America/New_York)").unwrap();
		assert_eq!(message.window, Window::FiveHour);
		assert_eq!(message.resets, zoned(0, 0, None, None, "America/New_York"));
	}

	#[test]
	fn reads_the_weekly_limit_with_a_date() {
		let message = parse_limit_message("You've hit your weekly limit · resets Oct 24, 6am (Asia/Tokyo)").unwrap();
		assert_eq!(message.window, Window::SevenDay);
		assert_eq!(message.resets, zoned(6, 0, Some(10), Some(24), "Asia/Tokyo"));
	}

	#[test]
	fn tolerates_unknown_wordings() {
		let message = parse_limit_message("API Error: Rate limit reached").unwrap();
		assert_eq!(message.window, Window::Unknown);
		assert_eq!(message.resets, None);
		assert_eq!(parse_limit_message("All tests passed."), None);
	}
}