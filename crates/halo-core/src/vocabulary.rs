use std::collections::BTreeSet;

pub const LIMIT: usize = 200;

fn technical(word: &str) -> bool {
	let letters = word.chars().filter(|character| character.is_alphabetic()).count();
	if letters < 2 || word.len() > 48 {
		return false;
	}
	let inner_upper = word.chars().skip(1).any(char::is_uppercase) && word.chars().any(char::is_lowercase);
	inner_upper || word.contains(['_', '.', '-', '/']) || word.chars().any(|character| character.is_ascii_digit())
}

pub fn from_text(text: &str) -> Vec<String> {
	let mut found = BTreeSet::new();
	for part in text.split('`').skip(1).step_by(2) {
		let term = part.trim();
		if !term.is_empty() && term.len() <= 48 && !term.contains('\n') {
			found.insert(term.to_owned());
		}
	}
	for word in text.split(|character: char| character.is_whitespace() || "()[]{}<>,;:!?\"'*|=".contains(character)) {
		let word = word.trim_matches(|character: char| character == '.' || character == '-');
		if technical(word) {
			found.insert(word.to_owned());
		}
	}
	found.into_iter().collect()
}

pub fn from_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
	let mut found = BTreeSet::new();
	for path in paths {
		for part in path.split(['/', '\\']) {
			let stem = part.rsplit_once('.').map(|(stem, _)| stem).filter(|stem| !stem.is_empty()).unwrap_or(part);
			if stem.chars().filter(|character| character.is_alphabetic()).count() >= 3 && stem.len() <= 40 && !stem.starts_with('.') {
				found.insert(stem.to_owned());
			}
		}
	}
	found.into_iter().collect()
}

pub fn merge(personal: &[String], groups: &[Vec<String>]) -> Vec<String> {
	let mut seen = BTreeSet::new();
	let mut merged = Vec::new();
	for term in personal.iter().chain(groups.iter().flatten()) {
		let term = term.trim();
		if !term.is_empty() && seen.insert(term.to_lowercase()) {
			merged.push(term.to_owned());
			if merged.len() == LIMIT {
				break;
			}
		}
	}
	merged
}

#[cfg(test)]
mod tests {
	use super::{from_paths, from_text, merge};

	#[test]
	fn technical_terms_come_from_code_spans_and_identifiers() {
		let terms = from_text("Run `cargo clippy` before pushing. The HaloMotion module and set_webview_active live in ui/motion.js, see v2.1 notes.");
		assert!(terms.contains(&"cargo clippy".to_owned()));
		assert!(terms.contains(&"HaloMotion".to_owned()));
		assert!(terms.contains(&"set_webview_active".to_owned()));
		assert!(terms.contains(&"ui/motion.js".to_owned()));
		assert!(!terms.contains(&"before".to_owned()));
		assert!(!terms.contains(&"The".to_owned()));
	}

	#[test]
	fn file_names_become_stems_and_folders() {
		let terms = from_paths(["app/src/launcher.rs", "ui/locales/fr.json", ".github/workflows/ci.yml", "README.md"]);
		assert!(terms.contains(&"launcher".to_owned()));
		assert!(terms.contains(&"locales".to_owned()));
		assert!(terms.contains(&"README".to_owned()));
		assert!(!terms.contains(&"fr".to_owned()));
		assert!(!terms.iter().any(|term| term.starts_with('.')));
	}

	#[test]
	fn the_personal_dictionary_comes_first_without_duplicates() {
		let merged = merge(&["Kubernetes".to_owned()], &[vec!["kubernetes".to_owned(), "launcher".to_owned()]]);
		assert_eq!(merged, ["Kubernetes", "launcher"]);
	}
}