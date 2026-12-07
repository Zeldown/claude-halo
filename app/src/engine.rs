use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use halo_core::hook::HookInput;
use halo_core::model::Model;
use halo_core::presence::Presence;
use halo_core::registry;
use halo_core::transcript::{apply, Synthesizer, TranscriptCursor};
use halo_core::view::{snapshot, Snapshot};
use halo_core::wire::{Envelope, EnvelopeKind, Reply, Responder};

use crate::platform;

const BACKFILL_WINDOW: u64 = 2 * 1024 * 1024;

pub enum Input {
	Envelope(Envelope, Option<Responder>),
	ProcessExit { config_dir: String, session_id: String },
	Refresh,
}

pub struct Engine {
	model: Model,
	presence: Presence,
	token: String,
	config_dirs: Vec<PathBuf>,
	waiting: HashMap<u64, Responder>,
	watched: HashSet<(u32, String)>,
	sender: Sender<Input>,
	answers: bool,
}

impl Engine {
	pub fn new(token: String, config_dirs: Vec<PathBuf>, sender: Sender<Input>, answers: bool) -> Engine {
		Engine { model: Model::new(), presence: Presence::new(), token, config_dirs, waiting: HashMap::new(), watched: HashSet::new(), sender, answers }
	}

	pub fn presence(&self) -> &Presence {
		&self.presence
	}

	pub fn start(&mut self, now: i64) {
		for directory in self.config_dirs.clone() {
			self.backfill(&directory, now);
			self.rescan(&directory, now);
		}
		self.presence.update(self.model.live_sessions(), now);
	}

	pub fn ingest(&mut self, input: Input, now: i64) -> bool {
		let changed = match input {
			Input::Envelope(envelope, responder) => self.ingest_envelope(envelope, responder, now),
			Input::ProcessExit { config_dir, session_id } => {
				self.rescan(Path::new(&config_dir), now);
				self.model.mark_process_dead(&session_id, now);
				true
			}
			Input::Refresh => true,
		};
		self.release_resolved();
		changed | self.presence.update(self.model.live_sessions(), now)
	}

	pub fn tick(&mut self, now: i64) -> bool {
		if self.model.orphan_deadline().is_some_and(|deadline| deadline <= now) {
			for directory in self.config_dirs.clone() {
				self.rescan(&directory, now);
			}
		}
		let changed = self.model.tick(now);
		self.release_resolved();
		changed | self.presence.update(self.model.live_sessions(), now)
	}

	pub fn deadline(&self) -> Option<i64> {
		[self.model.next_deadline(), self.model.orphan_deadline(), self.presence.deadline()].into_iter().flatten().min()
	}

	pub fn snapshot(&self, now: i64) -> Snapshot {
		snapshot(&self.model, now)
	}

	fn ingest_envelope(&mut self, envelope: Envelope, responder: Option<Responder>, now: i64) -> bool {
		let config_dir = envelope.config_dir.clone();
		match envelope.kind {
			EnvelopeKind::Statusline => self.model.apply_statusline(envelope.at, &config_dir, &envelope.payload),
			EnvelopeKind::Hook => {
				let Some(input) = HookInput::from_value(&envelope.payload) else {
					return false;
				};
				let before = self.model.last_blocking_id();
				let changed = self.model.apply_hook(envelope.at, &config_dir, &input);
				let event = input.event();
				if matches!(event, halo_core::hook::HookEvent::SessionStart | halo_core::hook::HookEvent::SessionEnd) {
					self.rescan(Path::new(&config_dir), now);
				}
				if let Some(responder) = responder {
					let created = self.model.last_blocking_id();
					let blocking = self
						.model
						.session(&input.session_id)
						.and_then(|session| session.blocking.iter().find(|blocking| blocking.id > before && blocking.id <= created).map(|blocking| blocking.id));
					match blocking.filter(|_| self.answers) {
						Some(id) => {
							self.model.mark_answerable(&input.session_id, id, true);
							self.waiting.insert(id, responder);
						}
						None => {
							let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
						}
					}
				}
				changed
			}
		}
	}

	fn release_resolved(&mut self) {
		let open: HashSet<u64> = self.model.sessions().flat_map(|session| session.blocking.iter().map(|blocking| blocking.id)).collect();
		let resolved: Vec<u64> = self.waiting.keys().filter(|id| !open.contains(id)).copied().collect();
		for id in resolved {
			if let Some(responder) = self.waiting.remove(&id) {
				let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
			}
		}
	}

	fn rescan(&mut self, config_dir: &Path, now: i64) {
		let key = config_dir.display().to_string();
		let scan = registry::scan(config_dir);
		if !scan.available {
			return;
		}
		self.model.apply_registry(now, &key, &scan.entries);
		for entry in scan.entries {
			if self.watched.contains(&(entry.pid, entry.session_id.clone())) {
				continue;
			}
			let sender = self.sender.clone();
			let session_id = entry.session_id.clone();
			let directory = key.clone();
			if platform::watch_exit(entry.pid, entry.process_start_filetime(), move || {
				let _ = sender.send(Input::ProcessExit { config_dir: directory, session_id });
			}) {
				self.watched.insert((entry.pid, entry.session_id.clone()));
			} else if !platform::is_alive(entry.pid, entry.process_start_filetime()) {
				self.model.mark_process_dead(&entry.session_id, now);
			}
		}
	}

	fn backfill(&mut self, config_dir: &Path, now: i64) {
		let key = config_dir.display().to_string();
		for entry in registry::scan(config_dir).entries {
			let Some(path) = find_transcript(config_dir, &entry.session_id) else {
				continue;
			};
			let mut cursor = TranscriptCursor::from_tail(&path, BACKFILL_WINDOW);
			let mut synthesizer = Synthesizer::new(&entry.session_id);
			let Ok(records) = cursor.read_new() else {
				continue;
			};
			for record in &records {
				for signal in synthesizer.feed(record) {
					apply(&mut self.model, &key, &signal);
				}
			}
		}
		self.model.tick(now);
	}
}

pub fn find_transcript(config_dir: &Path, session_id: &str) -> Option<PathBuf> {
	let file = format!("{session_id}.jsonl");
	fs::read_dir(config_dir.join("projects")).ok()?.flatten().map(|project| project.path().join(&file)).find(|path| path.is_file())
}