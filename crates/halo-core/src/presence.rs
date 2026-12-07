use serde::Serialize;

pub const HIDE_DELAY_MS: i64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Surface {
	Hidden,
	GameAlert,
	Island,
}

#[derive(Debug, Default, Clone)]
pub struct Presence {
	visible: bool,
	empty_since: Option<i64>,
}

impl Presence {
	pub fn new() -> Presence {
		Presence::default()
	}

	pub fn is_visible(&self) -> bool {
		self.visible
	}

	pub fn update(&mut self, live_sessions: usize, now: i64) -> bool {
		if live_sessions > 0 {
			self.empty_since = None;
			if !self.visible {
				self.visible = true;
				return true;
			}
			return false;
		}
		if !self.visible {
			return false;
		}
		let since = *self.empty_since.get_or_insert(now);
		if now - since >= HIDE_DELAY_MS {
			self.visible = false;
			self.empty_since = None;
			return true;
		}
		false
	}

	pub fn deadline(&self) -> Option<i64> {
		self.empty_since.map(|since| since + HIDE_DELAY_MS)
	}

	pub fn surface(&self, fullscreen: bool, blocking: bool) -> Surface {
		match (self.visible, fullscreen, blocking) {
			(false, _, _) => Surface::Hidden,
			(true, false, _) => Surface::Island,
			(true, true, true) => Surface::GameAlert,
			(true, true, false) => Surface::Hidden,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{Presence, Surface, HIDE_DELAY_MS};

	#[test]
	fn hidden_without_any_session() {
		let mut presence = Presence::new();
		assert!(!presence.update(0, 0));
		assert_eq!(presence.surface(false, false), Surface::Hidden);
		assert_eq!(presence.deadline(), None);
	}

	#[test]
	fn appears_with_the_first_session() {
		let mut presence = Presence::new();
		assert!(presence.update(1, 10));
		assert_eq!(presence.surface(false, false), Surface::Island);
		assert!(!presence.update(2, 20));
	}

	#[test]
	fn lingers_before_hiding_after_the_last_session() {
		let mut presence = Presence::new();
		presence.update(1, 0);
		assert!(!presence.update(0, 1_000));
		assert!(presence.is_visible());
		assert_eq!(presence.deadline(), Some(1_000 + HIDE_DELAY_MS));
		assert!(!presence.update(0, 1_000 + HIDE_DELAY_MS - 1));
		assert!(presence.update(0, 1_000 + HIDE_DELAY_MS));
		assert!(!presence.is_visible());
		assert_eq!(presence.deadline(), None);
	}

	#[test]
	fn a_new_session_during_the_delay_cancels_the_hide() {
		let mut presence = Presence::new();
		presence.update(1, 0);
		presence.update(0, 1_000);
		assert!(!presence.update(1, 2_000));
		assert_eq!(presence.deadline(), None);
		assert!(!presence.update(0, 2_500));
		assert!(!presence.update(0, 2_500 + HIDE_DELAY_MS - 1));
		assert!(presence.is_visible());
	}

	#[test]
	fn game_mode_shows_only_blocking_alerts() {
		let mut presence = Presence::new();
		presence.update(1, 0);
		assert_eq!(presence.surface(true, false), Surface::Hidden);
		assert_eq!(presence.surface(true, true), Surface::GameAlert);
		let empty = Presence::new();
		assert_eq!(empty.surface(true, true), Surface::Hidden);
	}
}