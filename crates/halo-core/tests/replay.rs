use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use halo_core::model::{Model, ProblemKind, Urgency};
use halo_core::transcript::replay_file;
use halo_core::view::snapshot;

fn fixture(name: &str) -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures").join(name)
}

#[test]
fn a_turn_ending_in_a_question_then_a_rate_limit() {
	let mut model = Model::new();
	let signals = replay_file(&mut model, "fixture", &fixture("a3c1e8f0-0000-4000-8000-000000000001.jsonl"), None).unwrap();
	assert!(signals >= 8);
	let session = model.session("a3c1e8f0-0000-4000-8000-000000000001").unwrap();
	assert_eq!(session.ai_title.as_deref(), Some("Endpoint de santé"));
	assert_eq!(session.branch.as_deref(), Some("main"));
	assert_eq!(session.account_uuid.as_deref(), Some("00000000-0000-4000-8000-0000000000aa"));
	assert_eq!(session.project().as_deref(), Some("api-server"));
	assert_eq!(session.urgency(), Urgency::Problem);
	let view = snapshot(&model, 0);
	assert_eq!(view.alerts.len(), 1);
	assert_eq!(view.alerts[0].kind, ProblemKind::RateLimit);
}

#[test]
fn a_turn_ending_with_a_question_mark_is_done_not_a_question() {
	let mut model = Model::new();
	let path = fixture("a3c1e8f0-0000-4000-8000-000000000001.jsonl");
	let text = fs::read_to_string(&path).unwrap();
	let directory = tempfile::tempdir().unwrap();
	let first_turn = directory.path().join("a3c1e8f0-0000-4000-8000-000000000001.jsonl");
	fs::write(&first_turn, text.lines().take(10).collect::<Vec<_>>().join("\n") + "\n").unwrap();
	replay_file(&mut model, "fixture", &first_turn, None).unwrap();
	let view = snapshot(&model, 0);
	assert_eq!(view.sessions[0].urgency, Urgency::Done);
}

#[test]
fn a_background_subagent_keeps_the_session_working_until_it_stops() {
	let mut model = Model::new();
	replay_file(&mut model, "fixture", &fixture("b7d2e9f0-0000-4000-8000-000000000002.jsonl"), None).unwrap();
	let session = model.session("b7d2e9f0-0000-4000-8000-000000000002").unwrap();
	assert_eq!(session.ai_title.as_deref(), Some("Recherche plein texte"));
	assert_eq!(session.branch.as_deref(), Some("feat/search"));
	assert_eq!(session.agents.len(), 1);
	assert_eq!(session.agents[0].kind, "Explore");
	assert_eq!(session.agents[0].description.as_deref(), Some("Code de recherche"));
	assert!(session.agents[0].ended_at.is_some());
	assert_eq!(session.urgency(), Urgency::Done);
}

#[test]
fn a_tail_window_starts_cleanly_in_the_middle_of_a_file() {
	let mut model = Model::new();
	replay_file(&mut model, "fixture", &fixture("a3c1e8f0-0000-4000-8000-000000000001.jsonl"), Some(700)).unwrap();
	assert_eq!(model.session("a3c1e8f0-0000-4000-8000-000000000001").unwrap().urgency(), Urgency::Problem);
}

#[test]
#[ignore = "reads the transcripts of a local Claude installation, set HALO_REPLAY_DIR"]
fn replays_local_transcripts_read_only() {
	let Ok(root) = std::env::var("HALO_REPLAY_DIR") else {
		return;
	};
	let mut count = 0;
	for project in fs::read_dir(root).unwrap().flatten() {
		for item in fs::read_dir(project.path()).into_iter().flatten().flatten() {
			let path = item.path();
			if path.extension().and_then(|extension| extension.to_str()) != Some("jsonl") {
				continue;
			}
			let length = fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0);
			let mut model = Model::new();
			replay_file(&mut model, "replay", &path, (length > 16 * 1024 * 1024).then_some(16 * 1024 * 1024)).unwrap();
			for session in snapshot(&model, i64::MAX / 2).sessions {
				assert!(session.title.as_deref().is_none_or(|title| !title.is_empty()));
				assert!(session.urgency != Urgency::Blocking || session.blocking.is_some());
			}
			count += 1;
		}
	}
	eprintln!("[Claude Halo] replayed {count} local transcripts");
}

#[test]
fn an_interrupted_turn_is_read_from_the_transcript() {
	let directory = tempfile::tempdir().unwrap();
	let path = directory.path().join("c0000000-0000-4000-8000-000000000003.jsonl");
	fs::write(&path, concat!(
		"{\"type\":\"user\",\"timestamp\":\"2026-01-10T11:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"Refactor the parser\"}}\n",
		"{\"type\":\"assistant\",\"timestamp\":\"2026-01-10T11:00:02.000Z\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"Bash\",\"input\":{\"command\":\"cargo build\"}}]}}\n",
		"{\"type\":\"user\",\"timestamp\":\"2026-01-10T11:00:05.000Z\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"[Request interrupted by user for tool use]\"}]}}\n"
	)).unwrap();
	assert_eq!(halo_core::transcript::last_turn_interrupted(&path), Some(true));
	let mut model = Model::new();
	replay_file(&mut model, "fixture", &path, None).unwrap();
	let session = model.session("c0000000-0000-4000-8000-000000000003").unwrap();
	assert_eq!(session.urgency(), Urgency::Idle);
	assert!(session.tool.is_none());
	let finished = directory.path().join("d.jsonl");
	fs::write(&finished, "{\"type\":\"system\",\"subtype\":\"turn_duration\",\"timestamp\":\"2026-01-10T11:00:05.000Z\"}\n").unwrap();
	assert_eq!(halo_core::transcript::last_turn_interrupted(&finished), Some(false));
}

#[test]
fn agents_are_found_followed_by_id_and_nested() {
	let directory = tempfile::tempdir().unwrap();
	let write = |id: &str, meta: &str, records: &str| {
		fs::write(directory.path().join(format!("agent-{id}.meta.json")), meta).unwrap();
		fs::write(directory.path().join(format!("agent-{id}.jsonl")), records).unwrap();
	};
	write("a1", r#"{"agentType":"general-purpose","description":"Release build","requestShape":"background"}"#, "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"t\",\"name\":\"Bash\",\"input\":{\"command\":\"cargo build --release\",\"description\":\"Build the release\"}}]}}\n");
	write("a2", r#"{"agentType":"general-purpose","description":"Pack the plugin","parentAgentId":"a1"}"#, "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"t\",\"name\":\"Agent\",\"input\":{\"description\":\"Nested check\",\"run_in_background\":true}}]}}\n");
	write("a3", r#"{"agentType":"Explore","description":"Old search","finished":true}"#, "{}\n");
	let now = halo_core::time::now_ms();
	let agents = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &[]);
	assert_eq!(agents.len(), 3);
	let mut model = Model::new();
	model.apply_hook(0, "fixture", &halo_core::hook::HookInput::from_value(&serde_json::json!({ "hook_event_name": "Stop", "session_id": "s" })).unwrap());
	model.tick(10_000);
	assert!(model.reconcile_agents("s", &agents, now));
	assert!(!model.reconcile_agents("s", &agents, now));
	let session = model.session("s").unwrap();
	assert_eq!(session.live_agents(), 2);
	assert_eq!(session.urgency(), Urgency::Working);
	let view = snapshot(&model, now);
	let release = view.sessions[0].agents.iter().find(|agent| agent.id == "a1").unwrap();
	assert_eq!(release.tool.as_deref(), Some("Bash · Build the release"));
	assert!(!release.waiting);
	let nested = view.sessions[0].agents.iter().find(|agent| agent.id == "a2").unwrap();
	assert_eq!(nested.depth, 1);
	assert!(nested.waiting);
	assert_eq!(view.active_agents, 2);
	let done: Vec<_> = agents.iter().cloned().map(|mut agent| { agent.finished = agent.id == "a1" || agent.finished; agent }).collect();
	model.reconcile_agents("s", &done, now + 1);
	assert_eq!(model.session("s").unwrap().live_agents(), 1);
}

#[test]
fn a_background_agent_hangs_under_its_real_parent_even_when_that_parent_is_silent() {
	let directory = tempfile::tempdir().unwrap();
	let write = |id: &str, meta: &str| {
		fs::write(directory.path().join(format!("agent-{id}.meta.json")), meta).unwrap();
		fs::write(directory.path().join(format!("agent-{id}.jsonl")), "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"t\",\"name\":\"Bash\",\"input\":{\"command\":\"ls\"}}]}}\n").unwrap();
	};
	write("build", r#"{"agentType":"general-purpose","description":"Build the island"}"#);
	write("npc", r#"{"agentType":"general-purpose","description":"NPC pack"}"#);
	write("arrange", r#"{"agentType":"general-purpose","description":"Arrange command","parentAgentId":"npc"}"#);
	let now = halo_core::time::now_ms();
	let silent = halo_core::transcript::found_agents(directory.path(), now + 20 * 60_000, 15 * 60_000, &[]);
	assert!(silent.is_empty());
	let found = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &[]);
	let mut model = Model::new();
	model.apply_hook(0, "fixture", &halo_core::hook::HookInput::from_value(&serde_json::json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Agent", "tool_input": { "subagent_type": "general-purpose", "description": "Build the island" } })).unwrap());
	model.apply_hook(1, "fixture", &halo_core::hook::HookInput::from_value(&serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "build", "agent_type": "general-purpose" })).unwrap());
	model.apply_hook(2, "fixture", &halo_core::hook::HookInput::from_value(&serde_json::json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "build", "tool_name": "Agent", "tool_input": { "subagent_type": "general-purpose", "description": "Something else" } })).unwrap());
	model.apply_hook(3, "fixture", &halo_core::hook::HookInput::from_value(&serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "arrange", "agent_type": "general-purpose" })).unwrap());
	model.reconcile_agents("s", &found, now);
	let view = snapshot(&model, now);
	let order: Vec<(&str, usize)> = view.sessions[0].agents.iter().map(|agent| (agent.id.as_str(), agent.depth)).collect();
	let arrange = order.iter().position(|entry| entry.0 == "arrange").unwrap();
	assert_eq!(order[arrange - 1], ("npc", 0));
	assert_eq!(order[arrange].1, 1);
}

#[test]
fn a_silent_parent_of_an_active_agent_is_kept_and_waiting() {
	let directory = tempfile::tempdir().unwrap();
	fs::write(directory.path().join("agent-npc.meta.json"), r#"{"agentType":"general-purpose","description":"NPC pack"}"#).unwrap();
	fs::write(directory.path().join("agent-arrange.meta.json"), r#"{"agentType":"general-purpose","description":"Arrange command","parentAgentId":"npc"}"#).unwrap();
	fs::write(directory.path().join("agent-arrange.jsonl"), "{}\n").unwrap();
	let agents = halo_core::transcript::found_agents(directory.path(), halo_core::time::now_ms(), 15 * 60_000, &[]);
	let parent = agents.iter().find(|agent| agent.id == "npc").unwrap();
	assert!(parent.waiting);
	assert!(!parent.finished);
}

fn agent_files(directory: &Path, id: &str, meta: &str, at: i64) {
	for (path, text) in [(directory.join(format!("agent-{id}.jsonl")), "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"Done.\"}]}}\n"), (directory.join(format!("agent-{id}.meta.json")), meta)] {
		fs::write(&path, text).unwrap();
		File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(at as u64)).unwrap();
	}
}

fn hook(model: &mut Model, at: i64, payload: serde_json::Value) {
	model.apply_hook(at, "fixture", &halo_core::hook::HookInput::from_value(&payload).unwrap());
}

#[test]
fn a_finished_agent_whose_stop_was_missed_is_ended_from_its_files_even_hours_later() {
	let directory = tempfile::tempdir().unwrap();
	let now = halo_core::time::now_ms();
	let finished = now - 2 * 3_600_000;
	agent_files(directory.path(), "voice", r#"{"agentType":"general-purpose","description":"Voice bug","finished":true}"#, finished);
	let mut model = Model::new();
	hook(&mut model, finished - 60_000, serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "voice", "agent_type": "general-purpose" }));
	assert!(halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &[]).is_empty());
	let found = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &["voice"]);
	assert!(model.reconcile_agents("s", &found, now));
	let agent = &model.session("s").unwrap().agents[0];
	assert_eq!(agent.ended_at, Some(finished));
	assert_eq!(model.session("s").unwrap().live_agents(), 0);
}

#[test]
fn an_agent_resumed_after_its_last_finish_stays_live() {
	let directory = tempfile::tempdir().unwrap();
	let now = halo_core::time::now_ms();
	agent_files(directory.path(), "resumed", r#"{"agentType":"general-purpose","finished":true}"#, now - 60_000);
	let mut model = Model::new();
	hook(&mut model, now - 30_000, serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "resumed", "agent_type": "general-purpose" }));
	let found = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &["resumed"]);
	model.reconcile_agents("s", &found, now);
	assert_eq!(model.session("s").unwrap().live_agents(), 1);
}

#[test]
fn an_ended_agent_comes_back_only_when_its_files_move_after_the_end() {
	let directory = tempfile::tempdir().unwrap();
	let now = halo_core::time::now_ms();
	agent_files(directory.path(), "back", r#"{"agentType":"general-purpose"}"#, now - 10_000);
	agent_files(directory.path(), "gone", r#"{"agentType":"general-purpose"}"#, now - 40_000);
	let mut model = Model::new();
	for id in ["back", "gone"] {
		hook(&mut model, now - 60_000, serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": id, "agent_type": "general-purpose" }));
		hook(&mut model, now - 30_000, serde_json::json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": id }));
	}
	let found = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &["back", "gone"]);
	model.reconcile_agents("s", &found, now);
	let live: Vec<&str> = model.session("s").unwrap().agents.iter().filter(|agent| agent.is_live()).map(|agent| agent.id.as_str()).collect();
	assert_eq!(live, ["back"]);
}

#[test]
fn an_agent_silent_on_disk_is_shown_without_news() {
	let directory = tempfile::tempdir().unwrap();
	let now = halo_core::time::now_ms();
	agent_files(directory.path(), "quiet", r#"{"agentType":"general-purpose","description":"Wait for CI"}"#, now - 20 * 60_000);
	let mut model = Model::new();
	hook(&mut model, now - 30 * 60_000, serde_json::json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "quiet", "agent_type": "general-purpose" }));
	let found = halo_core::transcript::found_agents(directory.path(), now, 15 * 60_000, &["quiet"]);
	model.reconcile_agents("s", &found, now);
	let view = snapshot(&model, now);
	assert!(view.sessions[0].agents[0].silent);
	assert!(view.sessions[0].agents[0].ended_at.is_none());
	assert_eq!(view.sessions[0].active_agents, 0);
}