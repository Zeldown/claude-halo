use std::fs;
use std::path::{Path, PathBuf};

fn service(plugin: &str) -> String {
	format!("Claude Halo plugin {plugin}")
}

fn names_path(store: &Path) -> PathBuf {
	store.with_file_name("secrets.json")
}

fn names(store: &Path) -> Vec<String> {
	fs::read_to_string(names_path(store)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_names(store: &Path, list: &[String]) -> Result<(), String> {
	if let Some(parent) = store.parent() {
		fs::create_dir_all(parent).map_err(|error| error.to_string())?;
	}
	fs::write(names_path(store), serde_json::to_string(list).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
}

fn entry(plugin: &str, key: &str) -> Result<keyring::Entry, String> {
	keyring::Entry::new(&service(plugin), key).map_err(|error| error.to_string())
}

pub fn get(plugin: &str, key: &str) -> Option<String> {
	entry(plugin, key).ok()?.get_password().ok()
}

pub fn set(plugin: &str, key: &str, value: &str, store: &Path) -> Result<(), String> {
	entry(plugin, key)?.set_password(value).map_err(|error| error.to_string())?;
	let mut list = names(store);
	if !list.iter().any(|name| name == key) {
		list.push(key.to_owned());
		write_names(store, &list)?;
	}
	Ok(())
}

pub fn delete(plugin: &str, key: &str, store: &Path) -> Result<(), String> {
	match entry(plugin, key)?.delete_credential() {
		Ok(()) | Err(keyring::Error::NoEntry) => {}
		Err(error) => return Err(error.to_string()),
	}
	let mut list = names(store);
	list.retain(|name| name != key);
	write_names(store, &list)
}

pub fn clear(plugin: &str, store: &Path) {
	for key in names(store) {
		let _ = delete(plugin, &key, store);
	}
}