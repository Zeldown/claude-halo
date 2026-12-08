use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use halo_core::plugin::Manifest;
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use crate::cli::describe_permissions;
use crate::engine::Input;
use crate::gui::{self, Shared};
use crate::locale;
use crate::plugins::{self, Checked, Record};
use crate::preferences::{self, SettingsInfo};
use crate::registry;

const LOG_LINES: usize = 200;
const FIRST_CHECK: Duration = Duration::from_secs(90);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingInfo {
	version: String,
	added: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
	id: String,
	name: String,
	version: String,
	enabled: bool,
	crashed: bool,
	description: String,
	registry: Option<String>,
	key: Option<String>,
	permissions: Vec<String>,
	pending: Option<PendingInfo>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryInfo {
	name: String,
	url: String,
	key: String,
	enabled: bool,
	official: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableInfo {
	registry: String,
	id: String,
	name: String,
	description: String,
	author: String,
	version: String,
	size: u64,
	key: String,
	permissions: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginsInfo {
	plugins_supported: bool,
	plugins: Vec<PluginInfo>,
	plugin_registries: Vec<RegistryInfo>,
	plugin_catalog: Vec<AvailableInfo>,
	plugins_checked: i64,
}

fn pending_info(record: &Record, manifest: &Manifest, current: &[String]) -> Option<PendingInfo> {
	let pending = record.pending.as_ref()?;
	let mut next = manifest.clone();
	next.permissions = pending.permissions.clone();
	next.max_urgency = pending.max_urgency;
	next.contributes = pending.contributes.clone();
	let added = describe_permissions(&next).into_iter().filter(|line| !current.contains(line)).collect();
	Some(PendingInfo { version: pending.version.clone(), added })
}

pub fn info() -> PluginsInfo {
	let records = plugins::Registry::load().plugins;
	let installed: Vec<PluginInfo> = records
		.iter()
		.map(|record| {
			let manifest = plugins::load_manifest(&plugins::plugin_dir(&record.id)).ok();
			let permissions = manifest.as_ref().map(|manifest| describe_permissions(&plugins::granted_manifest(manifest, record))).unwrap_or_default();
			PluginInfo {
				id: record.id.clone(),
				name: manifest.as_ref().map_or_else(|| record.id.clone(), |manifest| manifest.name.clone()),
				version: record.version.clone(),
				enabled: record.enabled,
				crashed: record.crashed,
				description: manifest.as_ref().and_then(|manifest| manifest.description.clone()).unwrap_or_default(),
				registry: record.registry.clone(),
				key: record.key.as_deref().map(registry::fingerprint),
				pending: manifest.as_ref().and_then(|manifest| pending_info(record, manifest, &permissions)),
				permissions,
			}
		})
		.collect();
	let available = registry::catalog()
		.into_iter()
		.filter(|listing| !records.iter().any(|record| record.id == listing.id))
		.map(|listing| {
			let manifest = Manifest {
				api: listing.version.api,
				id: listing.id.clone(),
				name: listing.name.clone(),
				version: listing.version.version.clone(),
				entry: halo_core::plugin::Entry { command: String::new(), args: Vec::new() },
				description: None,
				permissions: listing.version.permissions.clone(),
				max_urgency: listing.version.max_urgency,
				priority: 0,
				locales: Default::default(),
				activation: None,
				contributes: listing.version.contributes.clone(),
			};
			AvailableInfo {
				registry: listing.registry,
				id: listing.id,
				name: listing.name,
				description: listing.description,
				author: listing.author,
				version: listing.version.version.clone(),
				size: listing.version.size,
				key: registry::fingerprint(&listing.version.key),
				permissions: describe_permissions(&manifest),
			}
		})
		.collect();
	let registries = registry::sources().into_iter().map(|source| RegistryInfo { key: registry::fingerprint(&source.key), name: source.name, url: source.url, enabled: source.enabled, official: source.official }).collect();
	PluginsInfo { plugins_supported: cfg!(windows), plugins: installed, plugin_registries: registries, plugin_catalog: available, plugins_checked: registry::checked() }
}

fn changed(app: &AppHandle, shared: &Shared) {
	if let Some(sender) = gui::engine(shared) {
		shared.plugins.reload(sender, locale::language());
	}
	let _ = app.emit("halo://plugins", ());
	preferences::broadcast(app);
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
	tauri::async_runtime::spawn_blocking(work).await.map_err(|error| error.to_string())?
}

async fn act(app: AppHandle, shared: State<'_, Arc<Shared>>, work: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<SettingsInfo, String> {
	let outcome = blocking(work).await;
	changed(&app, &shared);
	outcome.map(|_| preferences::report(&app))
}

#[tauri::command]
pub async fn plugin_uninstall(app: AppHandle, shared: State<'_, Arc<Shared>>, id: String) -> Result<SettingsInfo, String> {
	let running = shared.plugins.clone();
	act(app, shared, move || {
		running.stop_plugin(&id);
		plugins::remove(&id).map_err(|error| error.to_string()).and_then(|removed| if removed { Ok(()) } else { Err("plugin".to_owned()) })
	})
	.await
}

#[tauri::command]
pub async fn plugin_install(app: AppHandle, shared: State<'_, Arc<Shared>>, registry: String, id: String) -> Result<SettingsInfo, String> {
	act(app, shared, move || plugins::install_listing(&registry, &id).map(|_| ())).await
}

#[tauri::command]
pub async fn plugin_update(app: AppHandle, shared: State<'_, Arc<Shared>>, id: String) -> Result<SettingsInfo, String> {
	let running = shared.plugins.clone();
	act(app, shared, move || {
		running.stop_plugin(&id);
		plugins::apply_pending(&id).map(|_| ())
	})
	.await
}

#[tauri::command]
pub async fn plugin_check(app: AppHandle, shared: State<'_, Arc<Shared>>) -> Result<SettingsInfo, String> {
	let running = shared.plugins.clone();
	act(app, shared, move || {
		let failed = registry::refresh(true);
		let outcomes = plugins::check_updates(&|id| running.stop_plugin(id));
		if failed.is_empty() && !outcomes.iter().any(|outcome| matches!(outcome, Checked::Failed(..))) {
			Ok(())
		} else {
			Err("check".to_owned())
		}
	})
	.await
}

#[tauri::command]
pub async fn plugin_developer_load(app: AppHandle, shared: State<'_, Arc<Shared>>, path: String) -> Result<SettingsInfo, String> {
	let running = shared.plugins.clone();
	act(app, shared, move || {
		if !locale::settings().plugin_developer {
			return Err("developer".to_owned());
		}
		let prepared = plugins::prepare(path.trim(), None)?;
		if prepared.signer.is_some() || !Path::new(path.trim()).is_dir() {
			return Err("folder".to_owned());
		}
		running.stop_plugin(&prepared.manifest.id);
		plugins::commit(&prepared, path.trim(), None)
	})
	.await
}

#[tauri::command]
pub async fn plugin_log(id: String) -> Result<Vec<String>, String> {
	blocking(move || Ok(plugins::log_tail(&id, LOG_LINES))).await
}

#[tauri::command]
pub async fn registry_add(app: AppHandle, shared: State<'_, Arc<Shared>>, url: String, key: String) -> Result<SettingsInfo, String> {
	act(app, shared, move || registry::add(&url, &key).map(|_| ())).await
}

#[tauri::command]
pub async fn registry_remove(app: AppHandle, shared: State<'_, Arc<Shared>>, name: String) -> Result<SettingsInfo, String> {
	act(app, shared, move || registry::remove(&name)).await
}

#[tauri::command]
pub async fn registry_enable(app: AppHandle, shared: State<'_, Arc<Shared>>, name: String, enabled: bool) -> Result<SettingsInfo, String> {
	act(app, shared, move || {
		registry::set_enabled(&name, enabled)?;
		if enabled {
			let _ = registry::refresh(false);
		}
		Ok(())
	})
	.await
}

pub fn schedule(app: AppHandle, shared: Arc<Shared>) {
	if !cfg!(windows) {
		return;
	}
	let _ = thread::Builder::new().name("halo-plugin-updates".to_owned()).spawn(move || {
		thread::sleep(FIRST_CHECK);
		loop {
			let _ = registry::refresh(false);
			let outcomes = plugins::check_updates(&|id| shared.plugins.stop_plugin(id));
			if !outcomes.is_empty() {
				for outcome in &outcomes {
					if let (Checked::Updated(id, version), Some(sender)) = (outcome, gui::engine(&shared)) {
						let _ = sender.send(Input::PluginNotice { plugin: id.clone(), name: id.clone(), notice: json!({ "title": locale::t("extensions.updated", &[("id", id), ("version", version)]), "icon": "download", "tone": "success" }) });
					}
				}
				changed(&app, &shared);
			}
			thread::sleep(CHECK_EVERY);
		}
	});
}