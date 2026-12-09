use std::time::Duration;

pub const TAP: Duration = Duration::from_millis(300);
pub const AWAY: Duration = Duration::from_secs(10);
pub const QUIET: Duration = Duration::from_secs(30);
pub const LIMIT: Duration = Duration::from_secs(300);
pub const VOICE: f32 = 0.015;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
	Released,
	Shortcut,
	Escape,
	Click,
	Away,
	Silence,
	Limit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
	pub key_down: bool,
	pub ctrl_alt: bool,
	pub left_alt: bool,
	pub right_alt: bool,
	pub alt_graph: bool,
}

impl Press {
	pub fn deliberate(self) -> bool {
		self.key_down && !(self.ctrl_alt && self.alt_graph && self.right_alt && !self.left_alt)
	}
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
	pub elapsed: Duration,
	pub key_down: bool,
	pub focused: bool,
	pub level: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Dictation {
	released: bool,
	away: Option<Duration>,
	heard: Duration,
}

impl Dictation {
	pub fn tick(&mut self, tick: Tick) -> Option<Stop> {
		if !self.released && !tick.key_down {
			self.released = true;
			if tick.elapsed >= TAP {
				return Some(Stop::Released);
			}
		}
		if tick.elapsed >= LIMIT {
			return Some(Stop::Limit);
		}
		if tick.level >= VOICE {
			self.heard = tick.elapsed;
		}
		if tick.elapsed.saturating_sub(self.heard) >= QUIET {
			return Some(Stop::Silence);
		}
		if tick.focused {
			self.away = None;
			return None;
		}
		let since = *self.away.get_or_insert(tick.elapsed);
		(tick.elapsed.saturating_sub(since) >= AWAY).then_some(Stop::Away)
	}
}

pub fn loudness(samples: &[f32], rate: u32) -> f32 {
	let window = (rate as usize / 2).max(1);
	let recent = &samples[samples.len().saturating_sub(window)..];
	if recent.is_empty() {
		return 0.0;
	}
	(recent.iter().map(|value| value * value).sum::<f32>() / recent.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tick(milliseconds: u64, key_down: bool, focused: bool, level: f32) -> Tick {
		Tick { elapsed: Duration::from_millis(milliseconds), key_down, focused, level }
	}

	fn run(dictation: &mut Dictation, from: u64, to: u64, key_down: bool, focused: bool, level: f32) -> Option<(u64, Stop)> {
		(from..=to).step_by(33).find_map(|milliseconds| dictation.tick(tick(milliseconds, key_down, focused, level)).map(|stop| (milliseconds, stop)))
	}

	#[test]
	fn a_hotkey_without_the_key_held_is_not_a_gesture() {
		let held = Press { key_down: true, ctrl_alt: true, left_alt: true, right_alt: false, alt_graph: true };
		assert!(held.deliberate());
		assert!(!Press { key_down: false, ..held }.deliberate());
	}

	#[test]
	fn alt_graph_typing_never_starts_a_ctrl_alt_shortcut() {
		let typing = Press { key_down: true, ctrl_alt: true, left_alt: false, right_alt: true, alt_graph: true };
		assert!(!typing.deliberate());
		assert!(Press { alt_graph: false, ..typing }.deliberate());
		assert!(Press { ctrl_alt: false, ..typing }.deliberate());
		assert!(Press { left_alt: true, ..typing }.deliberate());
	}

	#[test]
	fn holding_the_shortcut_dictates_until_it_is_released() {
		let mut dictation = Dictation::default();
		assert_eq!(run(&mut dictation, 0, 2_000, true, true, 0.2), None);
		assert_eq!(dictation.tick(tick(2_033, false, true, 0.2)), Some(Stop::Released));
	}

	#[test]
	fn a_quick_tap_dictates_hands_free_until_another_signal() {
		let mut dictation = Dictation::default();
		assert_eq!(dictation.tick(tick(120, false, true, 0.2)), None);
		assert_eq!(run(&mut dictation, 153, 60_000, false, true, 0.2), None);
	}

	#[test]
	fn the_hold_is_measured_from_the_press_not_from_the_microphone() {
		let mut dictation = Dictation::default();
		assert_eq!(dictation.tick(tick(900, false, true, 0.0)), Some(Stop::Released));
	}

	#[test]
	fn a_stuck_key_or_an_endless_dictation_stops_at_the_limit() {
		let mut dictation = Dictation::default();
		let stop = run(&mut dictation, 0, LIMIT.as_millis() as u64 + 100, true, true, 0.2);
		assert!(matches!(stop, Some((milliseconds, Stop::Limit)) if milliseconds >= LIMIT.as_millis() as u64));
	}

	#[test]
	fn a_long_silence_stops_the_dictation() {
		let mut dictation = Dictation::default();
		dictation.tick(tick(100, false, true, 0.0));
		assert_eq!(dictation.tick(tick(10_000, false, true, 0.3)), None);
		let stop = run(&mut dictation, 10_033, 60_000, false, true, 0.001);
		assert!(matches!(stop, Some((milliseconds, Stop::Silence)) if (40_000..40_100).contains(&milliseconds)));
	}

	#[test]
	fn leaving_the_window_for_long_stops_the_dictation() {
		let mut dictation = Dictation::default();
		dictation.tick(tick(100, false, true, 0.3));
		assert_eq!(run(&mut dictation, 1_000, 5_000, false, false, 0.3), None);
		assert_eq!(dictation.tick(tick(5_033, false, true, 0.3)), None);
		let stop = run(&mut dictation, 6_000, 30_000, false, false, 0.3);
		assert!(matches!(stop, Some((milliseconds, Stop::Away)) if (16_000..16_100).contains(&milliseconds)));
	}

	#[test]
	fn loudness_reads_the_last_half_second() {
		let mut samples = vec![0.5; 16_000];
		samples.extend(vec![0.0; 8_000]);
		assert_eq!(loudness(&samples, 16_000), 0.0);
		assert!((loudness(&[0.5; 8_000], 16_000) - 0.5).abs() < 1e-6);
		assert_eq!(loudness(&[], 16_000), 0.0);
	}
}