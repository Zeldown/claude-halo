use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use halo_core::model::Urgency;
use halo_core::plugin::{Contributes, Permissions, SUPPORTED_APIS};
use halo_core::signing::PublicKey;
use halo_core::wire::data_dir;
use serde::{Deserialize, Serialize};

pub const OFFICIAL: &str = "official";
pub const OFFICIAL_URL: &str = "https://zeldown.github.io/claude-halo-plugins/index.json";
pub const OFFICIAL_KEY: &str = "RWSA4kqZZcKLglPQZFHdd3ayENFc+pyL9qo61cUGqXVto+jol5XoWpIX";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_INDEX: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
	pub name: String,
	pub url: String,
	pub key: String,
	pub enabled: bool,
	#[serde(default)]
	pub official: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexVersion {
	pub version: String,
	pub api: u32,
	pub url: String,
	pub sha256: String,
	pub size: u64,
	pub key: String,
	#[serde(default)]
	pub halo_min: Option<String>,
	#[serde(default)]
	pub permissions: Permissions,
	#[serde(default = "default_urgency")]
	pub max_urgency: Urgency,
	#[serde(default)]
	pub contributes: Contributes,
}

fn default_urgency() -> Urgency {
	Urgency::Working
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexPlugin {
	pub id: String,
	pub name: String,
	#[serde(default)]
	pub description: String,
	#[serde(default)]
	pub author: String,
	#[serde(default)]
	pub homepage: Option<String>,
	pub versions: Vec<IndexVersion>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index {
	pub format: u32,
	pub plugins: Vec<IndexPlugin>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cache {
	etag: Option<String>,
	checked: i64,
	index: Index,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
	pub registry: String,
	pub id: String,
	pub name: String,
	pub description: String,
	pub author: String,
	pub version: IndexVersion,
}

fn sources_path() -> PathBuf {
	data_dir().join("registries.json")
}

fn cache_path(name: &str) -> PathBuf {
	data_dir().join("registries").join(format!("{name}.json"))
}

fn official() -> Source {
	Source { name: OFFICIAL.to_owned(), url: OFFICIAL_URL.to_owned(), key: OFFICIAL_KEY.to_owned(), enabled: true, official: true }
}

pub fn fingerprint(key: &str) -> String {
	PublicKey::parse(key).map(|key| key.fingerprint()).unwrap_or_default()
}

pub fn sources() -> Vec<Source> {
	let mut list: Vec<Source> = fs::read_to_string(sources_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
	match list.iter_mut().find(|source| source.official) {
		Some(stored) => {
			stored.url = OFFICIAL_URL.to_owned();
			stored.key = OFFICIAL_KEY.to_owned();
		}
		None => list.insert(0, official()),
	}
	list
}

fn save(list: &[Source]) -> Result<(), String> {
	fs::create_dir_all(data_dir()).map_err(|error| error.to_string())?;
	fs::write(sources_path(), serde_json::to_string_pretty(list).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
}

fn name_for(url: &str, taken: &[Source]) -> String {
	let host: String = url.trim_start_matches("https://").split(['/', ':']).next().unwrap_or("registry").chars().map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '-' }).collect();
	let base = if host.is_empty() { "registry".to_owned() } else { host };
	(1..).map(|number| if number == 1 { base.clone() } else { format!("{base}-{number}") }).find(|name| !taken.iter().any(|source| &source.name == name)).unwrap_or(base)
}

pub fn add(url: &str, key: &str) -> Result<Source, String> {
	let url = url.trim();
	if !url.starts_with("https://") || url.contains(char::is_whitespace) {
		return Err("url".to_owned());
	}
	let parsed = PublicKey::parse(key).ok_or("key")?;
	let mut list = sources();
	if list.iter().any(|source| source.url == url) {
		return Err("exists".to_owned());
	}
	let source = Source { name: name_for(url, &list), url: url.to_owned(), key: parsed.encoded(), enabled: true, official: false };
	fetch(&source, true)?;
	list.push(source.clone());
	save(&list)?;
	Ok(source)
}

pub fn remove(name: &str) -> Result<(), String> {
	let mut list = sources();
	let before = list.len();
	list.retain(|source| source.official || source.name != name);
	if list.len() == before {
		return Err("registry".to_owned());
	}
	let _ = fs::remove_file(cache_path(name));
	save(&list)
}

pub fn set_enabled(name: &str, enabled: bool) -> Result<(), String> {
	let mut list = sources();
	let source = list.iter_mut().find(|source| source.name == name).ok_or("registry")?;
	source.enabled = enabled;
	save(&list)
}

fn read_cache(name: &str) -> Cache {
	fs::read_to_string(cache_path(name)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn get(url: &str, etag: Option<&str>) -> Result<Option<(String, Option<String>)>, String> {
	let mut request = ureq::get(url).timeout(Duration::from_secs(30));
	if let Some(etag) = etag {
		request = request.set("If-None-Match", etag);
	}
	let response = request.call().map_err(|error| error.to_string())?;
	if response.status() == 304 {
		return Ok(None);
	}
	let etag = response.header("ETag").map(str::to_owned);
	let mut text = String::new();
	response.into_reader().take(MAX_INDEX).read_to_string(&mut text).map_err(|error| error.to_string())?;
	Ok(Some((text, etag)))
}

pub fn verify_index(source: &Source, text: &str, signature: &str) -> Result<Index, String> {
	let key = PublicKey::parse(&source.key).ok_or("key")?;
	key.verify(text.as_bytes(), signature).map_err(|_| "signature".to_owned())?;
	let index: Index = serde_json::from_str(text).map_err(|error| error.to_string())?;
	if index.format != 1 {
		return Err("format".to_owned());
	}
	Ok(index)
}

pub fn fetch(source: &Source, force: bool) -> Result<(), String> {
	let mut cache = read_cache(&source.name);
	let now = halo_core::time::now_ms();
	if !force && now - cache.checked < DAY_MS {
		return Ok(());
	}
	let etag = if force { None } else { cache.etag.clone() };
	if let Some((text, etag)) = get(&source.url, etag.as_deref())? {
		let (signature, _) = get(&format!("{}.minisig", source.url), None)?.ok_or("signature")?;
		cache.index = verify_index(source, &text, &signature)?;
		cache.etag = etag;
	}
	cache.checked = now;
	fs::create_dir_all(data_dir().join("registries")).map_err(|error| error.to_string())?;
	fs::write(cache_path(&source.name), serde_json::to_string(&cache).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
}

pub fn refresh(force: bool) -> Vec<(String, String)> {
	sources().into_iter().filter(|source| source.enabled).filter_map(|source| fetch(&source, force).err().map(|error| (source.name, error))).collect()
}

pub fn checked() -> i64 {
	sources().iter().filter(|source| source.enabled).map(|source| read_cache(&source.name).checked).max().unwrap_or(0)
}

pub fn latest(plugin: &IndexPlugin) -> Option<&IndexVersion> {
	let current = env!("CARGO_PKG_VERSION");
	plugin
		.versions
		.iter()
		.filter(|version| SUPPORTED_APIS.contains(&version.api) && version.url.starts_with("https://") && version.halo_min.as_deref().is_none_or(|minimum| !halo_core::update::is_newer(minimum, current)))
		.reduce(|best, candidate| if halo_core::update::is_newer(&candidate.version, &best.version) { candidate } else { best })
}

pub fn catalog() -> Vec<Listing> {
	let mut listings: Vec<Listing> = Vec::new();
	for source in sources().into_iter().filter(|source| source.enabled) {
		for plugin in read_cache(&source.name).index.plugins {
			if listings.iter().any(|listing| listing.id == plugin.id) {
				continue;
			}
			if let Some(version) = latest(&plugin).cloned() {
				listings.push(Listing { registry: source.name.clone(), id: plugin.id, name: plugin.name, description: plugin.description, author: plugin.author, version });
			}
		}
	}
	listings.sort_by_key(|listing| listing.name.to_lowercase());
	listings
}

#[cfg(test)]
mod tests {
	use halo_core::signing::SecretKey;
	use serde_json::json;

	use super::{latest, name_for, official, verify_index, IndexPlugin, Source};

	#[test]
	fn an_index_is_read_only_with_the_pinned_registry_key() {
		let secret = SecretKey::generate();
		let source = Source { name: "team".to_owned(), url: "https://example.com/index.json".to_owned(), key: secret.public().encoded(), enabled: true, official: false };
		let text = json!({ "format": 1, "plugins": [] }).to_string();
		let signature = secret.sign(text.as_bytes(), "index");
		assert!(verify_index(&source, &text, &signature).is_ok());
		assert_eq!(verify_index(&source, &text.replace("[]", "[ ]"), &signature).unwrap_err(), "signature");
		let other = Source { key: SecretKey::generate().public().encoded(), ..source.clone() };
		assert_eq!(verify_index(&other, &text, &signature).unwrap_err(), "signature");
	}

	#[test]
	fn an_index_signed_by_the_registry_tools_is_accepted() {
		let source = Source { name: "official".to_owned(), url: "https://example.com/index.json".to_owned(), key: "RWSzuvukvccoLVolEApXzcy2Ei15HR3+5pV+c30hJ1jpNcbetnz1EWKf".to_owned(), enabled: true, official: true };
		let signature = "untrusted comment: signature from Claude Halo secret key
RWSzuvukvccoLQ0V/m48uncRv4/F7R93OPUFvU68aqmHnfAC8U+rX6FgOWOdDBM60t0kqSVn0FRc75dB16FQQn2AQM0ePRSH7Ac=
trusted comment: claude-halo-plugins index 2026-12-08T20:00:00.000Z
SofpyOietZBy2AIrSFsrhAiZj9VCoAVuWwHW/aNbaXmBbJ8UwPq2qKD8V7nGuYFjLbvUCNHrLnhbOsgNynYUDQ==
";
		assert!(verify_index(&source, r#"{"format":1,"plugins":[]}"#, signature).unwrap().plugins.is_empty());
	}

	#[test]
	fn the_latest_compatible_version_is_chosen() {
		let version = |number: &str, api: u32, minimum: Option<&str>| json!({ "version": number, "api": api, "url": "https://example.com/p.haloplugin", "sha256": "00", "size": 1, "key": "k", "haloMin": minimum });
		let plugin: IndexPlugin = serde_json::from_value(json!({ "id": "dev.example.p", "name": "P", "versions": [version("1.0.0", 2, None), version("1.4.0", 2, None), version("2.0.0", 9, None), version("1.9.0", 2, Some("99.0.0"))] })).unwrap();
		assert_eq!(latest(&plugin).unwrap().version, "1.4.0");
	}

	#[test]
	fn registry_names_come_from_the_host() {
		let taken = vec![official(), Source { name: "plugins-example-com".to_owned(), url: "https://plugins.example.com/a.json".to_owned(), key: String::new(), enabled: true, official: false }];
		assert_eq!(name_for("https://plugins.example.com/b.json", &taken), "plugins-example-com-2");
		assert_eq!(name_for("https://team.dev:8443/index.json", &taken), "team-dev");
	}
}