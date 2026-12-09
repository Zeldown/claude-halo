#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
	Alone,
	HandedOver,
	Busy,
}

pub fn claim(mut take: impl FnMut() -> bool, answers: impl FnOnce() -> bool, mut wait: impl FnMut() -> bool) -> Claim {
	if take() {
		return Claim::Alone;
	}
	if answers() {
		return Claim::HandedOver;
	}
	while wait() {
		if take() {
			return Claim::Alone;
		}
	}
	Claim::Busy
}

#[cfg(test)]
mod tests {
	use std::cell::Cell;

	use super::*;

	#[test]
	fn the_first_instance_runs_alone() {
		assert_eq!(claim(|| true, || panic!("nobody to ask"), || panic!("nothing to wait for")), Claim::Alone);
	}

	#[test]
	fn a_second_instance_hands_over_to_the_running_one_and_quits() {
		let waited = Cell::new(0);
		let outcome = claim(
			|| false,
			|| true,
			|| {
				waited.set(waited.get() + 1);
				true
			},
		);
		assert_eq!(outcome, Claim::HandedOver);
		assert_eq!(waited.get(), 0);
	}

	#[test]
	fn an_instance_relaunched_by_an_update_waits_for_the_old_one_to_quit() {
		let tries = Cell::new(0);
		let outcome = claim(
			|| {
				tries.set(tries.get() + 1);
				tries.get() > 5
			},
			|| false,
			|| true,
		);
		assert_eq!(outcome, Claim::Alone);
		assert_eq!(tries.get(), 6);
	}

	#[test]
	fn an_instance_that_never_frees_its_place_is_not_doubled() {
		let left = Cell::new(50);
		let outcome = claim(
			|| false,
			|| false,
			|| {
				left.set(left.get() - 1);
				left.get() > 0
			},
		);
		assert_eq!(outcome, Claim::Busy);
	}
}