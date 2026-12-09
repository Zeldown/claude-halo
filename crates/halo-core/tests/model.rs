use halo_core::hook::HookInput;
use halo_core::model::{BlockingKind, Model, ProblemKind, Urgency, DONE_DURATION_MS, ORPHAN_GRACE_MS, SILENT_AGENT_MS};
use halo_core::presence::{Presence, Surface};
use halo_core::registry::RegistryEntry;
use halo_core::usage::Window;
use halo_core::view::snapshot;
use serde_json::{json, Value};

const CONFIG: &str = "C:\\Users\\dev\\.claude";

fn hook(model: &mut Model, at: i64, payload: Value) -> bool {
	model.apply_hook(at, CONFIG, &HookInput::from_value(&payload).unwrap())
}

fn started(model: &mut Model, session: &str) {
	hook(model, 0, json!({ "hook_event_name": "SessionStart", "session_id": session, "source": "startup", "cwd": "C:\\git\\demo" }));
	hook(model, 10, json!({ "hook_event_name": "UserPromptSubmit", "session_id": session, "prompt": "go" }));
}

#[test]
fn a_turn_goes_from_working_to_done_then_idle() {
	let mut model = Model::new();
	started(&mut model, "s");
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Edit", "tool_use_id": "t1", "tool_input": { "file_path": "C:\\git\\demo\\schema.sql" } }));
	let view = snapshot(&model, 25);
	assert_eq!(view.sessions[0].tool.as_deref(), Some("Edit"));
	assert_eq!(view.sessions[0].detail.as_deref(), Some("schema.sql"));
	assert_eq!(view.sessions[0].project.as_deref(), Some("demo"));
	hook(&mut model, 30, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Edit", "tool_use_id": "t1" }));
	hook(&mut model, 40, json!({ "hook_event_name": "Stop", "session_id": "s", "last_assistant_message": "Terminé, tout est vert." }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Done);
	assert_eq!(model.next_deadline(), Some(40 + DONE_DURATION_MS));
	assert!(!model.tick(40 + DONE_DURATION_MS - 1));
	assert!(model.tick(40 + DONE_DURATION_MS));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Idle);
	assert_eq!(model.next_deadline(), None);
}

#[test]
fn a_finished_turn_is_never_a_question_even_with_a_question_mark_or_an_idle_prompt() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 40, json!({ "hook_event_name": "Stop", "session_id": "s", "last_assistant_message": "Voici la liste.

Envoie-les et je les ajoute ?" }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Done);
	hook(&mut model, 60_040, json!({ "hook_event_name": "Notification", "session_id": "s", "notification_type": "idle_prompt", "message": "Claude is waiting for your input" }));
	model.tick(60_040 + DONE_DURATION_MS);
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Idle);
	hook(&mut model, 70_000, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s" }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
}

#[test]
fn permission_blocks_until_the_tool_runs() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "t1", "tool_input": { "command": "npm publish" } }));
	hook(&mut model, 21, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "npm publish" }, "permission_suggestions": [{ "type": "addRules" }] }));
	hook(&mut model, 27, json!({ "hook_event_name": "Notification", "session_id": "s", "notification_type": "permission_prompt", "message": "Claude needs your permission" }));
	let session = model.session("s").unwrap();
	assert_eq!(session.urgency(), Urgency::Blocking);
	assert_eq!(session.blocking.len(), 1);
	let blocking = &session.blocking[0];
	assert_eq!(blocking.kind, BlockingKind::Permission);
	assert_eq!(blocking.tool_use_id.as_deref(), Some("t1"));
	assert_eq!(blocking.detail.as_deref(), Some("npm publish"));
	assert!(blocking.suggestions.is_some());
	assert_eq!(snapshot(&model, 30).blocking, 1);
	hook(&mut model, 40, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "t1" }));
	assert!(model.session("s").unwrap().blocking.is_empty());
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
}

#[test]
fn a_refused_permission_ends_with_the_turn() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 21, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Write", "tool_input": { "file_path": "a.txt" } }));
	hook(&mut model, 30, json!({ "hook_event_name": "Stop", "session_id": "s", "last_assistant_message": "D'accord, je n'écris pas le fichier." }));
	assert!(model.session("s").unwrap().blocking.is_empty());
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Done);
}

#[test]
fn ask_user_question_blocks_with_its_options() {
	let mut model = Model::new();
	started(&mut model, "s");
	let questions = json!({ "questions": [{ "question": "Quelle position ?", "header": "Position", "multiSelect": false, "options": [{ "label": "En haut", "description": "" }, { "label": "À droite", "description": "" }] }] });
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "AskUserQuestion", "tool_use_id": "q1", "tool_input": questions }));
	let session = model.session("s").unwrap();
	assert_eq!(session.blocking[0].kind, BlockingKind::Question);
	assert_eq!(session.blocking[0].tool_input.as_ref().unwrap()["questions"][0]["options"][1]["label"], "À droite");
	hook(&mut model, 30, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "AskUserQuestion", "tool_use_id": "q1" }));
	assert!(model.session("s").unwrap().blocking.is_empty());
}

#[test]
fn subagents_form_a_tree_and_a_blocked_subagent_bubbles_up() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Agent", "tool_use_id": "a", "tool_input": { "subagent_type": "Explore", "description": "Usages du schéma", "run_in_background": true } }));
	hook(&mut model, 21, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "e1", "agent_type": "Explore" }));
	hook(&mut model, 22, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "e1", "agent_type": "Explore", "tool_name": "Agent", "tool_use_id": "b", "tool_input": { "subagent_type": "general-purpose", "description": "Compilation" } }));
	hook(&mut model, 23, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "g1", "agent_type": "general-purpose" }));
	hook(&mut model, 24, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "agent_id": "g1", "agent_type": "general-purpose", "tool_name": "Bash", "tool_input": { "command": "npm run build" } }));
	let view = snapshot(&model, 30);
	let session = &view.sessions[0];
	assert_eq!(session.urgency, Urgency::Blocking);
	assert_eq!(session.active_agents, 2);
	assert_eq!(session.agents.iter().map(|agent| (agent.id.as_str(), agent.depth)).collect::<Vec<_>>(), [("e1", 0), ("g1", 1)]);
	assert_eq!(session.agents[0].description.as_deref(), Some("Usages du schéma"));
	assert!(session.agents[1].blocked);
	hook(&mut model, 40, json!({ "hook_event_name": "Stop", "session_id": "s", "last_assistant_message": "Agents lancés." }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Blocking);
	hook(&mut model, 50, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "g1", "agent_type": "general-purpose" }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
	hook(&mut model, 60, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "e1", "agent_type": "Explore" }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Done);
}

#[test]
fn repeated_tool_failures_raise_a_problem_that_clears() {
	let mut model = Model::new();
	started(&mut model, "s");
	for index in 0..3 {
		hook(&mut model, 20 + index, json!({ "hook_event_name": "PostToolUseFailure", "session_id": "s", "tool_name": "Bash", "error": "exit 1" }));
	}
	assert_eq!(model.session("s").unwrap().problem.as_ref().unwrap().kind, ProblemKind::ToolFailures);
	hook(&mut model, 30, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash" }));
	assert!(model.session("s").unwrap().problem.is_none());
}

#[test]
fn interrupted_tools_do_not_count_as_failures() {
	let mut model = Model::new();
	started(&mut model, "s");
	for index in 0..5 {
		hook(&mut model, 20 + index, json!({ "hook_event_name": "PostToolUseFailure", "session_id": "s", "tool_name": "Bash", "is_interrupt": true }));
	}
	assert!(model.session("s").unwrap().problem.is_none());
}

#[test]
fn a_shared_outage_gives_a_single_alert() {
	let mut model = Model::new();
	for session in ["a", "b", "c"] {
		started(&mut model, session);
		hook(&mut model, 30, json!({ "hook_event_name": "StopFailure", "session_id": session, "error": "server_error", "last_assistant_message": "API Error: Can't reach the API server (ENOTFOUND)" }));
	}
	started(&mut model, "d");
	hook(&mut model, 31, json!({ "hook_event_name": "StopFailure", "session_id": "d", "error": "rate_limit", "last_assistant_message": "API Error: Rate limit reached" }));
	let view = snapshot(&model, 40);
	assert_eq!(view.alerts.len(), 2);
	let offline = view.alerts.iter().find(|alert| alert.kind == ProblemKind::Offline).unwrap();
	assert_eq!(offline.sessions.len(), 3);
	hook(&mut model, 50, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "a" }));
	assert!(model.session("a").unwrap().problem.is_none());
}

#[test]
fn a_dead_process_without_session_end_ends_the_session_at_the_next_tick() {
	let mut model = Model::new();
	started(&mut model, "s");
	assert!(model.mark_process_dead("s", 100));
	let session = model.session("s").unwrap();
	assert!(session.problem.is_none());
	assert_eq!(session.ended.as_ref().unwrap().reason, "exit");
	assert_eq!(model.live_sessions(), 0);
	assert!(!model.mark_process_dead("s", 200));
	assert_eq!(model.next_deadline(), Some(100));
	assert!(model.tick(100));
	assert!(model.session("s").is_none());
}

#[test]
fn session_end_removes_the_session() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 30, json!({ "hook_event_name": "SessionEnd", "session_id": "s", "reason": "prompt_input_exit" }));
	assert_eq!(model.live_sessions(), 0);
	model.tick(31);
	assert!(model.session("s").is_none());
	assert!(!hook(&mut model, 40, json!({ "hook_event_name": "SessionEnd", "session_id": "unknown" })));
}

#[test]
fn registry_adopts_running_sessions_and_sees_exits() {
	let mut model = Model::new();
	let entry = RegistryEntry::parse(r#"{"pid":42,"sessionId":"r1","cwd":"C:\\git\\web-app","startedAt":5,"entrypoint":"claude-desktop","name":"Refacto","status":"busy","statusUpdatedAt":7}"#).unwrap();
	assert!(model.apply_registry(10, CONFIG, &[entry]));
	let view = snapshot(&model, 11);
	assert_eq!(view.sessions[0].title.as_deref(), Some("Refacto"));
	assert_eq!(view.sessions[0].origin, "desktop");
	assert_eq!(view.sessions[0].urgency, Urgency::Working);
	assert_eq!(view.sessions[0].pid, Some(42));
	assert!(model.apply_registry(20, CONFIG, &[]));
	assert_eq!(model.live_sessions(), 0);
}

#[test]
fn a_session_known_only_by_hooks_ends_when_absent_from_the_registry() {
	let mut model = Model::new();
	started(&mut model, "s");
	assert_eq!(model.orphan_deadline(), Some(10 + ORPHAN_GRACE_MS));
	assert!(!model.apply_registry(10 + ORPHAN_GRACE_MS - 1, CONFIG, &[]));
	assert_eq!(model.live_sessions(), 1);
	assert!(model.apply_registry(10 + ORPHAN_GRACE_MS, CONFIG, &[]));
	assert_eq!(model.live_sessions(), 0);
	assert_eq!(model.orphan_deadline(), None);
}

#[test]
fn statusline_feeds_quotas_and_warns_at_ninety_percent() {
	let mut model = Model::new();
	started(&mut model, "s");
	model.apply_statusline(30, CONFIG, &json!({
		"session_id": "s",
		"model": { "display_name": "Opus" },
		"context_window": { "used_percentage": 42 },
		"rate_limits": { "five_hour": { "used_percentage": 91.5, "resets_at": 1_800_000_000 }, "seven_day": { "used_percentage": 18 } }
	}));
	let view = snapshot(&model, 40);
	let account = &view.accounts[0];
	assert_eq!(account.five_hour.unwrap().percent, 91.5);
	assert_eq!(account.five_hour.unwrap().resets_at, Some(1_800_000_000_000));
	assert_eq!(view.alerts[0].kind, ProblemKind::QuotaHigh);
	assert_eq!(model.session("s").unwrap().model.as_deref(), Some("Opus"));
}

#[test]
fn several_accounts_label_their_sessions() {
	let mut model = Model::new();
	started(&mut model, "s");
	model.apply_hook(0, "C:\\Users\\dev\\.claude-perso", &HookInput::from_value(&json!({ "hook_event_name": "UserPromptSubmit", "session_id": "p" })).unwrap());
	model.account_mut("C:\\Users\\dev\\.claude-perso").email = Some("perso@example.com".to_owned());
	let view = snapshot(&model, 10);
	assert_eq!(view.accounts.len(), 2);
	let personal = view.sessions.iter().find(|session| session.id == "p").unwrap();
	assert_eq!(personal.account.as_deref(), Some("perso"));
}

#[test]
fn urgency_orders_the_sessions() {
	let mut model = Model::new();
	for session in ["idle", "working", "blocked", "done"] {
		started(&mut model, session);
	}
	hook(&mut model, 20, json!({ "hook_event_name": "Stop", "session_id": "idle" }));
	model.tick(20 + DONE_DURATION_MS);
	hook(&mut model, 21, json!({ "hook_event_name": "PermissionRequest", "session_id": "blocked", "tool_name": "Bash" }));
	hook(&mut model, 22, json!({ "hook_event_name": "Stop", "session_id": "done", "last_assistant_message": "On continue ?" }));
	let order: Vec<String> = snapshot(&model, 30).sessions.into_iter().map(|session| session.id).collect();
	assert_eq!(order, ["blocked", "working", "done", "idle"]);
}

#[test]
fn the_island_appears_and_disappears_with_sessions() {
	let mut model = Model::new();
	let mut presence = Presence::new();
	presence.update(model.live_sessions(), 0);
	assert_eq!(presence.surface(false, false), Surface::Hidden);
	started(&mut model, "s");
	assert!(presence.update(model.live_sessions(), 10));
	assert_eq!(presence.surface(false, false), Surface::Island);
	hook(&mut model, 20, json!({ "hook_event_name": "SessionEnd", "session_id": "s", "reason": "other" }));
	model.tick(20);
	assert!(!presence.update(model.live_sessions(), 20));
	assert_eq!(presence.surface(false, false), Surface::Island);
	started(&mut model, "t");
	assert!(!presence.update(model.live_sessions(), 1_000));
	hook(&mut model, 2_000, json!({ "hook_event_name": "SessionEnd", "session_id": "t" }));
	model.tick(2_000);
	presence.update(model.live_sessions(), 2_000);
	assert!(presence.update(model.live_sessions(), 5_000));
	assert_eq!(presence.surface(false, false), Surface::Hidden);
}

#[test]
fn a_crash_also_counts_as_the_end_of_the_session_for_presence() {
	let mut model = Model::new();
	let mut presence = Presence::new();
	started(&mut model, "s");
	presence.update(model.live_sessions(), 0);
	model.mark_process_dead("s", 100);
	presence.update(model.live_sessions(), 100);
	assert!(presence.update(model.live_sessions(), 3_100));
	assert_eq!(presence.surface(false, true), Surface::Hidden);
}

#[test]
fn unknown_events_change_nothing() {
	let mut model = Model::new();
	assert!(!hook(&mut model, 0, json!({ "hook_event_name": "FutureEvent", "session_id": "s" })));
	assert!(!hook(&mut model, 0, json!({ "hook_event_name": "Stop", "session_id": "" })));
	assert_eq!(model.sessions().count(), 0);
}

fn limits(model: &mut Model, at: i64, five_hour: f64, seven_day: f64) {
	model.apply_statusline(at, CONFIG, &json!({ "rate_limits": { "five_hour": { "used_percentage": five_hour, "resets_at": 1_800_000_000 }, "seven_day": { "used_percentage": seven_day, "resets_at": 1_800_500_000 } } }));
}

#[test]
fn usage_alerts_come_back_only_at_eighty_ninety_and_ninety_five_percent() {
	let mut model = Model::new();
	started(&mut model, "s");
	limits(&mut model, 20, 79.0, 10.0);
	assert!(snapshot(&model, 30).alerts.is_empty());
	limits(&mut model, 40, 82.0, 10.0);
	let alert = snapshot(&model, 50).alerts.remove(0);
	assert_eq!((alert.kind, alert.threshold, alert.window), (ProblemKind::QuotaHigh, Some(80), Some(Window::FiveHour)));
	assert_eq!(alert.at, 1_800_000_000_000);
	limits(&mut model, 50, 89.9, 10.0);
	assert_eq!(snapshot(&model, 55).alerts[0].threshold, Some(80));
	limits(&mut model, 56, 92.0, 10.0);
	assert_eq!(snapshot(&model, 57).alerts[0].threshold, Some(90));
	limits(&mut model, 60, 82.0, 96.5);
	let alert = snapshot(&model, 70).alerts.remove(0);
	assert_eq!((alert.threshold, alert.window), (Some(95), Some(Window::SevenDay)));
	assert_eq!(alert.percent, Some(96.5));
	limits(&mut model, 80, 100.0, 96.5);
	let view = snapshot(&model, 90);
	assert_eq!(view.alerts[0].kind, ProblemKind::RateLimit);
	assert!(view.limit_reached);
}

#[test]
fn a_reached_limit_carries_its_window_and_reset_time() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 30, json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": "rate_limit", "last_assistant_message": "You've hit your weekly limit · resets Oct 24, 6am (Europe/Paris)" }));
	let view = snapshot(&model, 40);
	assert_eq!(view.alerts.len(), 1);
	let alert = &view.alerts[0];
	assert_eq!(alert.kind, ProblemKind::RateLimit);
	assert_eq!(alert.window, Some(Window::SevenDay));
	assert_eq!(alert.resets.as_ref().map(|time| (time.hour, time.month, time.day, time.zone.clone())), Some((6, Some(10), Some(24), Some("Europe/Paris".to_owned()))));
	assert_eq!(alert.sessions, ["s"]);
	assert!(view.limit_reached);
}

#[test]
fn a_reached_limit_takes_the_exact_reset_from_the_status_line() {
	let mut model = Model::new();
	started(&mut model, "s");
	limits(&mut model, 20, 100.0, 40.0);
	hook(&mut model, 30, json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": "rate_limit", "last_assistant_message": "You've hit your session limit · resets 9:50pm (Europe/Paris)" }));
	assert_eq!(snapshot(&model, 40).alerts[0].resets_at, Some(1_800_000_000_000));
	assert_eq!(model.next_deadline(), Some(1_800_000_000_000));
	model.tick(1_800_000_000_000);
	limits(&mut model, 1_800_000_000_001, 0.0, 40.0);
	assert!(model.accounts().all(|account| account.reached.is_none()));
}

#[test]
fn a_reached_limit_is_lifted_by_new_work_or_a_lower_status_line() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 30, json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": "rate_limit", "last_assistant_message": "API Error: Rate limit reached" }));
	assert!(snapshot(&model, 31).limit_reached);
	hook(&mut model, 40, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s" }));
	hook(&mut model, 41, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Read" }));
	assert!(!snapshot(&model, 42).limit_reached);
	hook(&mut model, 50, json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": "rate_limit", "last_assistant_message": "You've hit your 5-hour limit · resets 7:10pm (Europe/Paris)" }));
	limits(&mut model, 60, 3.0, 40.0);
	assert!(!snapshot(&model, 61).limit_reached);
}

#[test]
fn unknown_limits_show_nothing() {
	let mut model = Model::new();
	started(&mut model, "s");
	model.apply_statusline(20, CONFIG, &json!({ "session_id": "s", "model": { "display_name": "Opus" } }));
	let view = snapshot(&model, 30);
	assert!(view.alerts.is_empty());
	assert_eq!(view.accounts[0].five_hour, None);
	assert_eq!(view.accounts[0].seven_day, None);
}

#[test]
fn accounts_take_their_profile_and_flag_missing_hooks() {
	let mut model = Model::new();
	started(&mut model, "s");
	assert!(model.set_profile(CONFIG, &json!({ "accountUuid": "u1", "emailAddress": "alex@example.com", "displayName": "Alex", "planDisplayName": "Max" })));
	assert!(!model.set_profile(CONFIG, &json!({ "accountUuid": "u1", "emailAddress": "alex@example.com", "displayName": "Alex", "planDisplayName": "Max" })));
	let view = snapshot(&model, 10);
	assert_eq!(view.accounts[0].label, "Alex");
	assert_eq!(view.accounts[0].plan.as_deref(), Some("Max"));
	assert!(model.set_hooks_missing(CONFIG, true));
	assert_eq!(snapshot(&model, 10).alerts[0].kind, ProblemKind::HooksMissing);
	hook(&mut model, 20, json!({ "hook_event_name": "SessionEnd", "session_id": "s" }));
	model.tick(21);
	assert!(snapshot(&model, 22).alerts.is_empty());
}

#[test]
fn a_session_title_follows_what_it_does_now() {
	let mut model = Model::new();
	hook(&mut model, 0, json!({ "hook_event_name": "SessionStart", "session_id": "s", "source": "startup", "cwd": "C:/work/api" }));
	model.set_ai_title("s", "Old migration task");
	hook(&mut model, 60_000, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": "Fix the login page" }));
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("Old migration task"));
	hook(&mut model, 5 * 3_600_000, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": "**Add** dark mode to the settings panel and keep the user's choice between restarts please" }));
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("Add dark mode to the settings panel and keep the user's…"));
	hook(&mut model, 5 * 3_600_000 + 1, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": "<agent-message from=\"x\">done</agent-message>" }));
	assert!(model.session("s").unwrap().title().unwrap().starts_with("Add dark mode"));
	model.set_custom_title("s", "Dark mode");
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("Dark mode"));
}

#[test]
fn an_automatic_registry_name_is_not_a_custom_title() {
	let mut model = Model::new();
	let auto = RegistryEntry::parse(r#"{"pid":7,"sessionId":"a","startedAt":0,"name":"Generated","nameSource":"auto"}"#).unwrap();
	let renamed = RegistryEntry::parse(r#"{"pid":8,"sessionId":"b","startedAt":0,"name":"Renamed","nameSource":"user"}"#).unwrap();
	model.apply_registry(0, CONFIG, &[auto, renamed]);
	assert_eq!(model.session("a").unwrap().name, None);
	assert_eq!(model.session("a").unwrap().ai_title.as_deref(), Some("Generated"));
	assert_eq!(model.session("b").unwrap().name.as_deref(), Some("Renamed"));
}

#[test]
fn commands_show_their_description_or_short_paths() {
	use halo_core::model::tool_detail;
	assert_eq!(tool_detail("Bash", Some(&json!({ "command": "cargo test --workspace", "description": "Run all tests" }))).as_deref(), Some("Run all tests"));
	assert_eq!(tool_detail("Bash", Some(&json!({ "command": "cd \"/c/Users/dev/AppData/Local/Temp/claude/abc/scratchpad/run\" && ls" }))).as_deref(), Some("cd …/scratchpad/run && ls"));
}

#[test]
fn an_interruption_stops_the_session_and_its_subagents() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Agent", "tool_use_id": "a", "tool_input": { "subagent_type": "Explore", "description": "Scan" } }));
	hook(&mut model, 21, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "e1", "agent_type": "Explore" }));
	assert!(model.interrupt("s", 30));
	let session = model.session("s").unwrap();
	assert_eq!(session.urgency(), Urgency::Idle);
	assert!(session.agents[0].interrupted);
	assert_eq!(session.live_agents(), 0);
	let view = snapshot(&model, 31);
	assert!(view.sessions[0].interrupted);
	assert!(!model.interrupt("s", 40));
	model.tick(30 + DONE_DURATION_MS);
	assert!(!snapshot(&model, 30 + DONE_DURATION_MS).sessions[0].interrupted);
}

#[test]
fn a_silent_working_session_is_reported_for_a_check() {
	let mut model = Model::new();
	started(&mut model, "s");
	assert!(model.silent_working(10 + 60_000).is_empty());
	assert_eq!(model.silent_working(10 + halo_core::model::SILENT_WORK_MS), ["s"]);
	assert!(model.finish_turn("s", 20));
	assert!(model.silent_working(10 + halo_core::model::SILENT_WORK_MS).is_empty());
}

#[test]
fn the_title_age_counts_from_the_first_known_start() {
	let mut model = Model::new();
	model.apply_hook(10 * 3_600_000, "c", &HookInput::from_value(&json!({ "hook_event_name": "SessionStart", "session_id": "s", "source": "resume" })).unwrap());
	model.set_ai_title("s", "Server type migration");
	model.set_last_prompt("s", "when can I answer from the island?", 10 * 3_600_000 + 60_000);
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("Server type migration"));
	assert!(model.note_started("s", 3_600_000));
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("when can I answer from the island?"));
	assert!(!model.note_started("s", 5 * 3_600_000));
	assert!(!model.set_last_prompt("s", "[SYSTEM NOTIFICATION - NOT USER INPUT] task done", 10 * 3_600_000 + 90_000));
	assert!(!model.set_last_prompt("s", "This session is being continued from a previous conversation that ran out of context.", 10 * 3_600_000 + 95_000));
	model.set_custom_title("s", "Mine");
	assert_eq!(model.session("s").unwrap().title().as_deref(), Some("Mine"));
}

#[test]
fn a_question_answered_in_the_terminal_is_lifted_at_once() {
	let mut model = Model::new();
	started(&mut model, "s");
	let questions = json!({ "questions": [{ "question": "Ship it?", "header": "Ship", "multiSelect": false, "options": [{ "label": "Yes", "description": "" }, { "label": "No", "description": "" }] }] });
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "AskUserQuestion", "tool_use_id": "q1", "tool_input": questions }));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Blocking);
	hook(&mut model, 30, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "AskUserQuestion", "tool_use_id": "q1", "tool_response": { "answers": { "Ship it?": "Yes" } } }));
	assert!(model.session("s").unwrap().blocking.is_empty());
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
	hook(&mut model, 40, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "b1", "tool_input": { "command": "cargo build" } }));
	assert!(model.session("s").unwrap().blocking.is_empty());
}

fn live(model: &Model) -> Vec<String> {
	model.session("s").unwrap().agents.iter().filter(|agent| agent.is_live()).map(|agent| agent.id.clone()).collect()
}

#[test]
fn a_subagent_resumed_after_its_stop_works_again() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	hook(&mut model, 30, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	assert!(live(&model).is_empty());
	hook(&mut model, 40, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	assert_eq!(live(&model), ["e1"]);
	hook(&mut model, 50, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	hook(&mut model, 60, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "e1", "tool_name": "Bash", "tool_input": { "command": "gh run watch", "description": "Wait for CI" } }));
	assert_eq!(live(&model), ["e1"]);
	assert_eq!(snapshot(&model, 61).sessions[0].agents[0].tool.as_deref(), Some("Bash · Wait for CI"));
	hook(&mut model, 70, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	hook(&mut model, 65, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "agent_id": "e1", "tool_name": "Bash" }));
	assert!(live(&model).is_empty());
}

#[test]
fn the_task_list_of_a_finished_turn_ends_the_subagents_it_no_longer_runs() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Agent", "tool_input": { "subagent_type": "general-purpose", "description": "Voice bug" } }));
	hook(&mut model, 21, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "lost", "agent_type": "general-purpose" }));
	hook(&mut model, 22, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "Agent", "tool_input": { "subagent_type": "general-purpose", "description": "Deploy" } }));
	hook(&mut model, 23, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "deploy", "agent_type": "general-purpose" }));
	hook(&mut model, 24, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "deploy", "tool_name": "Agent", "tool_input": { "subagent_type": "Explore", "description": "Nested" } }));
	hook(&mut model, 25, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "nested", "agent_type": "Explore" }));
	let tasks = json!([
		{ "id": "b1", "type": "shell", "status": "running", "description": "Build" },
		{ "id": "deploy", "type": "subagent", "status": "running", "description": "Deploy", "agent_type": "general-purpose" },
		{ "id": "missed", "type": "subagent", "status": "running", "description": "Started while Halo was away", "agent_type": "Explore" },
		{ "id": "lost", "type": "subagent", "status": "completed" },
		42
	]);
	hook(&mut model, 30, json!({ "hook_event_name": "Stop", "session_id": "s", "background_tasks": tasks }));
	assert_eq!(live(&model), ["deploy", "nested", "missed"]);
	let missed = model.session("s").unwrap().agents.iter().find(|agent| agent.id == "missed").unwrap();
	assert_eq!((missed.kind.as_str(), missed.description.as_deref()), ("Explore", Some("Started while Halo was away")));
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Working);
	hook(&mut model, 40, json!({ "hook_event_name": "Stop", "session_id": "s" }));
	assert_eq!(live(&model).len(), 3);
	hook(&mut model, 50, json!({ "hook_event_name": "Stop", "session_id": "s", "background_tasks": [] }));
	assert_eq!(live(&model), ["nested"]);
}

#[test]
fn a_subagent_without_news_is_flagged_and_kept_until_its_end_is_known() {
	let mut model = Model::new();
	started(&mut model, "s");
	hook(&mut model, 20, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "e1", "agent_type": "general-purpose" }));
	hook(&mut model, 30, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "e1", "tool_name": "Bash", "tool_input": { "command": "sleep 1" } }));
	hook(&mut model, 40, json!({ "hook_event_name": "Stop", "session_id": "s" }));
	assert!(model.next_deadline().is_some_and(|deadline| deadline <= 30 + SILENT_AGENT_MS));
	assert!(!model.tick(30 + SILENT_AGENT_MS - 1));
	assert!(model.tick(30 + SILENT_AGENT_MS));
	let view = snapshot(&model, 30 + SILENT_AGENT_MS);
	assert!(view.sessions[0].agents[0].silent);
	assert_eq!(view.sessions[0].active_agents, 0);
	assert_eq!(model.session("s").unwrap().urgency(), Urgency::Idle);
	model.tick(10 * 3_600_000);
	assert_eq!(model.session("s").unwrap().agents.len(), 1);
	hook(&mut model, 10 * 3_600_000, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "agent_id": "e1", "tool_name": "Bash" }));
	assert_eq!(live(&model), ["e1"]);
	hook(&mut model, 10 * 3_600_000 + 1, json!({ "hook_event_name": "SubagentStop", "session_id": "s", "agent_id": "e1" }));
	model.tick(10 * 3_600_000 + 1 + halo_core::model::FINISHED_AGENT_RETENTION_MS);
	assert!(model.session("s").unwrap().agents.is_empty());
}