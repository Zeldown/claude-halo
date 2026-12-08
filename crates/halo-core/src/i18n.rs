use std::collections::HashMap;
use std::fmt::Display;

use serde_json::Value;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub const FALLBACK: &str = "en";
const CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

#[derive(Debug, Clone, PartialEq)]
pub struct Language {
	pub code: String,
	pub name: String,
}

#[derive(Debug, Clone)]
pub struct Catalog {
	language: String,
	messages: HashMap<String, Value>,
	fallback: HashMap<String, Value>,
}

pub fn is_plural(value: &Value) -> bool {
	value.as_object().is_some_and(|map| map.contains_key("other") && map.keys().all(|key| CATEGORIES.contains(&key.as_str())))
}

pub fn flatten(value: &Value) -> HashMap<String, Value> {
	fn walk(prefix: &str, value: &Value, target: &mut HashMap<String, Value>) {
		match value.as_object() {
			Some(map) if !is_plural(value) => {
				for (key, child) in map {
					let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
					walk(&path, child, target);
				}
			}
			_ => {
				target.insert(prefix.to_owned(), value.clone());
			}
		}
	}
	let mut target = HashMap::new();
	walk("", value, &mut target);
	target
}

fn source(code: &str) -> Option<HashMap<String, Value>> {
	LOCALES.iter().find(|(candidate, _)| *candidate == code).and_then(|(_, text)| serde_json::from_str::<Value>(text).ok()).map(|value| flatten(&value))
}

pub fn languages() -> Vec<Language> {
	LOCALES
		.iter()
		.map(|(code, _)| Language {
			code: (*code).to_owned(),
			name: source(code).and_then(|messages| messages.get("locale.name").and_then(Value::as_str).map(str::to_owned)).unwrap_or_else(|| (*code).to_owned()),
		})
		.collect()
}

pub fn resolve(requested: &[&str]) -> String {
	let available: Vec<&str> = LOCALES.iter().map(|(code, _)| *code).collect();
	for value in requested {
		let lower = value.to_lowercase();
		let base = lower.split(['-', '_']).next().unwrap_or("").to_owned();
		for candidate in [lower, base] {
			if available.contains(&candidate.as_str()) {
				return candidate;
			}
		}
	}
	FALLBACK.to_owned()
}

pub fn plural_category(language: &str, count: f64) -> &'static str {
	let base = language.split(['-', '_']).next().unwrap_or(language);
	match base {
		"ja" | "zh" | "ko" | "vi" | "th" | "id" => "other",
		"fr" if (0.0..2.0).contains(&count) => "one",
		"fr" => "other",
		_ if count == 1.0 => "one",
		_ => "other",
	}
}

impl Catalog {
	pub fn new(language: &str) -> Catalog {
		let code = resolve(&[language]);
		Catalog { messages: source(&code).unwrap_or_default(), fallback: source(FALLBACK).unwrap_or_default(), language: code }
	}

	pub fn language(&self) -> &str {
		&self.language
	}

	pub fn has(&self, key: &str) -> bool {
		self.messages.contains_key(key) || self.fallback.contains_key(key)
	}

	pub fn t(&self, key: &str, params: &[(&str, &dyn Display)]) -> String {
		let variant = format!("{key}@{}", std::env::consts::OS);
		let found = [(&self.messages, self.language.as_str()), (&self.fallback, FALLBACK)].into_iter().find_map(|(messages, language)| messages.get(&variant).or_else(|| messages.get(key)).map(|value| (value, language)));
		let Some((value, language)) = found else {
			return key.to_owned();
		};
		let template = if is_plural(value) {
			let count = params.iter().find(|(name, _)| *name == "count").and_then(|(_, value)| value.to_string().parse::<f64>().ok()).unwrap_or(0.0);
			value.get(plural_category(language, count)).or_else(|| value.get("other")).and_then(Value::as_str).unwrap_or(key)
		} else {
			value.as_str().unwrap_or(key)
		};
		let mut text = template.to_owned();
		for (name, value) in params {
			text = text.replace(&format!("{{{name}}}"), &value.to_string());
		}
		text
	}
}

#[cfg(test)]
mod tests {
	use super::{flatten, languages, plural_category, resolve, Catalog};
	use serde_json::json;

	#[test]
	fn english_and_french_are_shipped() {
		let codes: Vec<String> = languages().into_iter().map(|language| language.code).collect();
		assert!(codes.contains(&"en".to_owned()));
		assert!(codes.contains(&"fr".to_owned()));
		assert!(languages().iter().any(|language| language.name == "Français"));
	}

	#[test]
	fn resolves_regions_and_falls_back_to_english() {
		assert_eq!(resolve(&["fr-FR"]), "fr");
		assert_eq!(resolve(&["de-DE", "fr-CA"]), "fr");
		assert_eq!(resolve(&["xx"]), "en");
		assert_eq!(resolve(&[]), "en");
	}

	#[test]
	fn interpolates_and_pluralizes() {
		let french = Catalog::new("fr");
		assert_eq!(french.t("cli.replayed", &[("count", &0)]), "0 signal rejoué");
		assert_eq!(french.t("cli.replayed", &[("count", &3)]), "3 signaux rejoués");
		let english = Catalog::new("en-US");
		assert_eq!(english.t("cli.replayed", &[("count", &1)]), "1 signal replayed");
		assert_eq!(english.t("cli.unchanged", &[("path", &"a.json")]), "a.json: no change");
	}

	#[test]
	fn missing_keys_fall_back_then_echo_the_key() {
		let french = Catalog::new("fr");
		assert_eq!(french.t("does.not.exist", &[]), "does.not.exist");
		assert!(french.has("hook.denied"));
	}

	#[test]
	fn the_text_written_for_this_system_wins() {
		let french = Catalog::new("fr");
		assert_eq!(french.t("keys.alt", &[]), if cfg!(target_os = "macos") { "⌥" } else { "Alt" });
		assert_eq!(french.t("keys.escape", &[]), "Échap");
	}

	#[test]
	fn plural_rules_follow_cldr_for_shipped_languages() {
		assert_eq!(plural_category("fr", 1.5), "one");
		assert_eq!(plural_category("en", 0.0), "other");
		assert_eq!(plural_category("ja", 1.0), "other");
	}

	#[test]
	fn flatten_keeps_plural_objects_whole() {
		let flat = flatten(&json!({ "a": { "b": "x", "c": { "one": "1", "other": "n" } } }));
		assert_eq!(flat["a.b"], json!("x"));
		assert_eq!(flat["a.c"], json!({ "one": "1", "other": "n" }));
	}
}