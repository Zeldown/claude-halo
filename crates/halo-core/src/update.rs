use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

pub const FAILED_STARTS: u32 = 2;
pub const CHANNEL_ROOT: &str = "https://zeldown.github.io/claude-halo/updates/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Channel {
	#[default]
	Stable,
	Beta,
}

impl Channel {
	pub fn parse(text: &str) -> Channel {
		if text == "beta" {
			Channel::Beta
		} else {
			Channel::Stable
		}
	}

	pub fn endpoint(self) -> String {
		format!("{CHANNEL_ROOT}{}.json", self.name())
	}

	pub fn name(self) -> &'static str {
		match self {
			Channel::Stable => "stable",
			Channel::Beta => "beta",
		}
	}
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
	core: [u64; 3],
	pre: Option<(String, u64)>,
}

impl Version {
	pub fn parse(text: &str) -> Option<Version> {
		let text = text.trim().trim_start_matches('v');
		let (core, pre) = match text.split_once('-') {
			Some((core, pre)) => (core, Some(pre)),
			None => (text, None),
		};
		let mut numbers = core.split('.').map(|part| part.parse::<u64>().ok());
		let core = [numbers.next()??, numbers.next()??, numbers.next()??];
		if numbers.next().is_some() {
			return None;
		}
		let pre = match pre {
			Some(pre) => {
				let (label, number) = pre.split_once('.').unwrap_or((pre, "0"));
				Some((label.to_owned(), number.parse().ok()?))
			}
			None => None,
		};
		Some(Version { core, pre })
	}

	pub fn is_prerelease(&self) -> bool {
		self.pre.is_some()
	}
}

impl PartialOrd for Version {
	fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for Version {
	fn cmp(&self, other: &Version) -> Ordering {
		self.core.cmp(&other.core).then_with(|| match (&self.pre, &other.pre) {
			(None, None) => Ordering::Equal,
			(None, Some(_)) => Ordering::Greater,
			(Some(_), None) => Ordering::Less,
			(Some(left), Some(right)) => left.cmp(right),
		})
	}
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
	match (Version::parse(candidate), Version::parse(current)) {
		(Some(candidate), Some(current)) => candidate > current,
		_ => false,
	}
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Health {
	pub version: String,
	pub attempts: u32,
	pub healthy: Option<String>,
	pub blocked: Option<String>,
	pub restored: Option<Restored>,
	pub seen: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
	pub from: String,
	pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
	Run(Health),
	RollBack { to: String, health: Health },
}

pub fn start(previous: &Health, current: &str, backup_of: impl Fn(&str) -> bool) -> Start {
	let mut health = previous.clone();
	if health.healthy.as_deref() == Some(current) {
		health.version = current.to_owned();
		health.attempts = 0;
		return Start::Run(health);
	}
	if health.version != current {
		health.version = current.to_owned();
		health.attempts = 0;
	}
	if health.attempts >= FAILED_STARTS {
		if let Some(to) = health.healthy.clone().filter(|healthy| backup_of(healthy)) {
			health.blocked = Some(current.to_owned());
			health.restored = Some(Restored { from: current.to_owned(), to: to.clone() });
			health.version = to.clone();
			health.attempts = 0;
			return Start::RollBack { to, health };
		}
	}
	health.attempts += 1;
	Start::Run(health)
}

pub fn proven(previous: &Health, current: &str) -> Health {
	let mut health = previous.clone();
	health.version = current.to_owned();
	health.attempts = 0;
	health.healthy = Some(current.to_owned());
	health
}

pub fn accepts(offered: &str, current: &str, health: &Health) -> bool {
	is_newer(offered, current) && health.blocked.as_deref() != Some(offered)
}

pub fn news(previous: &Health, current: &str) -> (Health, bool) {
	let mut health = previous.clone();
	let show = health.seen.as_deref().is_some_and(|seen| is_newer(current, seen));
	if health.seen.is_none() {
		health.seen = Some(current.to_owned());
	}
	(health, show)
}

pub fn notes(markdown: &str, version: &str) -> Vec<String> {
	let mut lines = markdown.lines();
	let heading = |line: &str| {
		let title = line.trim_start_matches("## ").trim_start_matches('[').trim_start_matches('v');
		line.starts_with("## ") && title.strip_prefix(version).is_some_and(|rest| rest.is_empty() || rest.starts_with(']') || rest.starts_with(' '))
	};
	if !lines.by_ref().any(heading) {
		return Vec::new();
	}
	lines.take_while(|line| !line.starts_with("## ")).filter_map(|line| line.strip_prefix("- ")).map(plain).collect()
}

fn plain(text: &str) -> String {
	let mut result = String::new();
	let mut rest = text.trim();
	while let Some(start) = rest.find('[') {
		let Some((label, after)) = rest[start + 1..].split_once("](") else {
			break;
		};
		let Some(close) = after.find(')') else {
			break;
		};
		result.push_str(&rest[..start]);
		result.push_str(label);
		rest = &after[close + 1..];
	}
	result.push_str(rest);
	result.replace("**", "").replace('`', "")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn versions_follow_semver_order() {
		assert!(is_newer("0.2.0", "0.1.9"));
		assert!(is_newer("v1.0.0", "1.0.0-beta.3"));
		assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.9"));
		assert!(!is_newer("0.1.0", "0.1.0"));
		assert!(!is_newer("0.1.0-beta.1", "0.1.0"));
		assert!(!is_newer("garbage", "0.1.0"));
		assert!(Version::parse("1.2.3-beta.1").is_some_and(|version| version.is_prerelease()));
	}

	#[test]
	fn channels_point_to_their_own_feed() {
		assert_eq!(Channel::parse("beta").endpoint(), "https://zeldown.github.io/claude-halo/updates/beta.json");
		assert_eq!(Channel::parse("anything"), Channel::Stable);
	}

	#[test]
	fn two_failed_starts_of_a_new_version_restore_the_healthy_one() {
		let healthy = proven(&Health::default(), "0.2.0");
		let Start::Run(first) = start(&healthy, "0.3.0", |_| true) else {
			panic!("first start must run");
		};
		assert_eq!(first.attempts, 1);
		let Start::Run(second) = start(&first, "0.3.0", |_| true) else {
			panic!("second start must run");
		};
		assert_eq!(second.attempts, 2);
		match start(&second, "0.3.0", |version| version == "0.2.0") {
			Start::RollBack { to, health } => {
				assert_eq!(to, "0.2.0");
				assert_eq!(health.blocked.as_deref(), Some("0.3.0"));
				assert!(!accepts("0.3.0", "0.2.0", &health));
				assert!(accepts("0.3.1", "0.2.0", &health));
			}
			Start::Run(_) => panic!("third start must roll back"),
		}
	}

	#[test]
	fn a_proven_version_never_rolls_back() {
		let mut health = proven(&Health::default(), "0.3.0");
		for _ in 0..5 {
			match start(&health, "0.3.0", |_| true) {
				Start::Run(next) => health = next,
				Start::RollBack { .. } => panic!("a proven version must run"),
			}
		}
		assert_eq!(health.attempts, 0);
	}

	#[test]
	fn news_show_once_after_an_update_and_never_after_a_fresh_install() {
		let (fresh, show) = news(&Health::default(), "0.1.0");
		assert!(!show);
		assert_eq!(fresh.seen.as_deref(), Some("0.1.0"));
		let (updated, show) = news(&fresh, "0.2.0");
		assert!(show);
		let seen = Health { seen: Some("0.2.0".to_owned()), ..updated };
		assert!(!news(&seen, "0.2.0").1);
		assert!(!news(&seen, "0.1.0").1);
	}

	#[test]
	fn notes_are_the_plain_bullets_of_the_version_section() {
		let markdown = "# Changelog

## 0.2.0 - 2026-12-20

### Added

- Answer **from** the `island`, see [the guide](https://example.com).
- Two.

## 0.1.0 - 2026-12-08

- Old.
";
		assert_eq!(notes(markdown, "0.2.0"), ["Answer from the island, see the guide.", "Two."]);
		assert_eq!(notes(markdown, "0.1.0"), ["Old."]);
		assert!(notes(markdown, "0.2").is_empty());
		assert!(notes(markdown, "0.3.0").is_empty());
	}

	#[test]
	fn without_a_backup_the_new_version_keeps_running() {
		let mut health = proven(&Health::default(), "0.2.0");
		for _ in 0..4 {
			match start(&health, "0.3.0", |_| false) {
				Start::Run(next) => health = next,
				Start::RollBack { .. } => panic!("nothing to restore"),
			}
		}
		assert_eq!(health.attempts, 4);
	}
}