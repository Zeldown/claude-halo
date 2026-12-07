use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use halo_core::model::{Model, Urgency};
use halo_core::transcript::replay_file;
use halo_core::view::snapshot;
use halo_core::wire::home_dir;

const WINDOW_BYTES: u64 = 16 * 1024 * 1024;

fn transcripts() -> Vec<PathBuf> {
	let root = home_dir().join(".claude").join("projects");
	let Ok(projects) = fs::read_dir(root) else {
		return Vec::new();
	};
	let mut files = Vec::new();
	for project in projects.flatten() {
		let Ok(items) = fs::read_dir(project.path()) else {
			continue;
		};
		for item in items.flatten() {
			let path = item.path();
			if path.extension().and_then(|extension| extension.to_str()) == Some("jsonl") {
				files.push(path);
			}
		}
	}
	files.sort();
	files
}

#[test]
fn replays_every_transcript_on_disk_read_only() {
	let files = transcripts();
	if files.is_empty() {
		return;
	}
	let started = Instant::now();
	let mut total_signals = 0;
	let mut titled = 0;
	let mut with_agents = 0;
	let mut problems = 0;
	let mut questions = 0;
	for path in &files {
		let mut model = Model::new();
		let length = fs::metadata(path).map(|metadata| metadata.len()).unwrap_or(0);
		let window = if length > WINDOW_BYTES { Some(WINDOW_BYTES) } else { None };
		let signals = replay_file(&mut model, "replay", path, window).unwrap();
		total_signals += signals;
		let view = snapshot(&model, i64::MAX / 2);
		for session in &view.sessions {
			assert!(!session.title.is_empty());
			assert!(session.agents.iter().all(|agent| agent.depth <= 8));
			if session.urgency == Urgency::Blocking {
				assert!(session.blocking.is_some());
			}
		}
		let session = model.sessions().next();
		titled += usize::from(session.is_some_and(|session| session.ai_title.is_some()));
		with_agents += usize::from(session.is_some_and(|session| !session.agents.is_empty()));
		problems += view.alerts.len();
		questions += view.sessions.iter().filter(|session| session.urgency == Urgency::Question).count();
	}
	eprintln!(
		"[Claude Halo] replay: {} transcripts, {} signals, {} titled, {} with subagents, {} alerts, {} final questions, {:?}",
		files.len(),
		total_signals,
		titled,
		with_agents,
		problems,
		questions,
		started.elapsed()
	);
	assert!(total_signals > 0);
}