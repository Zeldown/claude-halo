use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hook::{HookEvent, HookInput, RunningAgent};
use crate::question::ellipsis;
use crate::registry::RegistryEntry;
use crate::usage::{parse_limit_message, Window, ZonedTime};

pub const DONE_DURATION_MS: i64 = 4_000;
pub const FINISHED_AGENT_RETENTION_MS: i64 = 2 * 60_000;
pub const TOOL_FAILURE_THRESHOLD: u32 = 3;
pub const ORPHAN_GRACE_MS: i64 = 60_000;
pub const STALE_TITLE_MS: i64 = 3 * 3_600_000;
pub const SILENT_WORK_MS: i64 = 10 * 60_000;
pub const SILENT_AGENT_MS: i64 = 15 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Urgency {
	Blocking,
	Problem,
	Question,
	Working,
	Done,
	Idle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Activity {
	Idle,
	Working { since: i64 },
	Done { at: i64 },
	Interrupted { at: i64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockingKind {
	Permission,
	Question,
	Plan,
	Elicitation,
	AgentInput,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocking {
	pub id: u64,
	pub kind: BlockingKind,
	pub agent_id: Option<String>,
	pub tool_use_id: Option<String>,
	pub tool_name: Option<String>,
	pub detail: Option<String>,
	pub message: Option<String>,
	pub tool_input: Option<Value>,
	pub suggestions: Option<Value>,
	pub at: i64,
	pub answerable: bool,
	pub always: Option<String>,
	pub handback: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProblemKind {
	RateLimit,
	Offline,
	Server,
	Authentication,
	Billing,
	AuthStorage,
	ToolFailures,
	QuotaHigh,
	HooksMissing,
	Unknown,
}

impl ProblemKind {
	pub fn from_error(error: &str, message: Option<&str>) -> ProblemKind {
		let offline = message.map(|text| {
			let lower = text.to_lowercase();
			lower.contains("can't reach") || lower.contains("enotfound") || lower.contains("econnrefused") || lower.contains("connection")
		});
		match error {
			"rate_limit" => ProblemKind::RateLimit,
			"authentication_failed" => ProblemKind::Authentication,
			"billing_error" => ProblemKind::Billing,
			"server_error" if offline == Some(true) => ProblemKind::Offline,
			"server_error" | "overloaded" | "api_error" => ProblemKind::Server,
			_ if offline == Some(true) => ProblemKind::Offline,
			_ => ProblemKind::Unknown,
		}
	}

	pub fn groups_sessions(self) -> bool {
		matches!(self, ProblemKind::RateLimit | ProblemKind::Offline | ProblemKind::Server | ProblemKind::Authentication | ProblemKind::Billing)
	}
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
	pub kind: ProblemKind,
	pub message: Option<String>,
	pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
	pub name: String,
	pub detail: Option<String>,
	pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
	pub id: String,
	pub kind: String,
	pub description: Option<String>,
	pub parent_id: Option<String>,
	pub started_at: i64,
	pub ended_at: Option<i64>,
	pub seen_at: i64,
	pub silent: bool,
	pub interrupted: bool,
	pub waiting: bool,
	pub tool: Option<Tool>,
}

impl Agent {
	fn new(id: &str, kind: &str, at: i64) -> Agent {
		Agent { id: id.to_owned(), kind: kind.to_owned(), description: None, parent_id: None, started_at: at, ended_at: None, seen_at: at, silent: false, interrupted: false, waiting: false, tool: None }
	}

	pub fn is_live(&self) -> bool {
		self.ended_at.is_none() && !self.silent
	}

	fn seen(&mut self, at: i64) {
		if self.ended_at.is_some_and(|ended| at <= ended) {
			return;
		}
		if self.ended_at.is_some() {
			self.ended_at = None;
			self.interrupted = false;
			self.waiting = false;
			self.tool = None;
		}
		self.seen_at = self.seen_at.max(at);
		self.silent = false;
	}

	fn end(&mut self, at: i64) {
		self.ended_at = Some(at);
		self.silent = false;
		self.waiting = false;
		self.tool = None;
	}
}

#[derive(Debug, Clone, PartialEq)]
struct Launch {
	kind: String,
	description: Option<String>,
	parent_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ended {
	pub at: i64,
	pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
	pub id: String,
	pub config_dir: String,
	pub cwd: Option<String>,
	pub branch: Option<String>,
	pub name: Option<String>,
	pub ai_title: Option<String>,
	pub last_prompt: Option<(String, i64)>,
	pub transcript_path: Option<String>,
	pub pid: Option<u32>,
	pub entrypoint: Option<String>,
	pub permission_mode: Option<String>,
	pub remote: bool,
	pub account_uuid: Option<String>,
	pub model: Option<String>,
	pub context_percent: Option<f64>,
	pub started_at: i64,
	pub last_event_at: i64,
	pub finished_at: Option<i64>,
	pub activity: Activity,
	pub tool: Option<Tool>,
	pub blocking: Vec<Blocking>,
	pub problem: Option<Problem>,
	pub failures: u32,
	pub agents: Vec<Agent>,
	pub ended: Option<Ended>,
	#[serde(skip)]
	launches: VecDeque<Launch>,
	#[serde(skip)]
	pending_tool_use: BTreeMap<String, (String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
	pub percent: f64,
	pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
	pub config_dir: String,
	pub account_uuid: Option<String>,
	pub email: Option<String>,
	pub display_name: Option<String>,
	pub plan: Option<String>,
	pub five_hour: Option<Limit>,
	pub seven_day: Option<Limit>,
	pub limits_at: Option<i64>,
	pub hooks_missing: bool,
	pub reached: Option<Reached>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reached {
	pub window: Window,
	pub resets_at: Option<i64>,
	pub resets: Option<ZonedTime>,
	pub at: i64,
}

#[derive(Debug, Default)]
pub struct Model {
	sessions: BTreeMap<String, Session>,
	accounts: BTreeMap<String, Account>,
	next_blocking_id: u64,
}

impl Session {
	fn new(id: &str, config_dir: &str, at: i64) -> Session {
		Session {
			id: id.to_owned(),
			config_dir: config_dir.to_owned(),
			cwd: None,
			branch: None,
			name: None,
			ai_title: None,
			last_prompt: None,
			transcript_path: None,
			pid: None,
			entrypoint: None,
			permission_mode: None,
			remote: false,
			account_uuid: None,
			model: None,
			context_percent: None,
			started_at: at,
			last_event_at: at,
			finished_at: None,
			activity: Activity::Idle,
			tool: None,
			blocking: Vec::new(),
			problem: None,
			failures: 0,
			agents: Vec::new(),
			ended: None,
			launches: VecDeque::new(),
			pending_tool_use: BTreeMap::new(),
		}
	}

	pub fn is_live(&self) -> bool {
		self.ended.is_none()
	}

	pub fn live_agents(&self) -> usize {
		self.agents.iter().filter(|agent| agent.is_live()).count()
	}

	pub fn title(&self) -> Option<String> {
		if self.name.is_some() {
			return self.name.clone();
		}
		let prompt = self.last_prompt.as_ref().map(|(text, _)| prompt_label(text));
		match (&self.ai_title, &self.last_prompt) {
			(Some(_), Some((_, at))) if at - self.started_at > STALE_TITLE_MS => prompt,
			(Some(title), _) => Some(title.clone()),
			(None, _) => prompt.or_else(|| self.project()),
		}
	}

	pub fn project(&self) -> Option<String> {
		let cwd = self.cwd.as_deref()?;
		cwd.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().filter(|name| !name.is_empty()).map(str::to_owned)
	}

	pub fn urgency(&self) -> Urgency {
		if !self.blocking.is_empty() {
			return Urgency::Blocking;
		}
		if self.problem.is_some() {
			return Urgency::Problem;
		}
		match self.activity {
			Activity::Working { .. } => Urgency::Working,
			Activity::Done { .. } => Urgency::Done,
			Activity::Interrupted { .. } => Urgency::Idle,
			Activity::Idle if self.live_agents() > 0 => Urgency::Working,
			Activity::Idle => Urgency::Idle,
		}
	}

	fn agent_mut(&mut self, id: &str) -> Option<&mut Agent> {
		self.agents.iter_mut().find(|agent| agent.id == id)
	}

	fn seen_agent(&mut self, id: Option<&str>, at: i64) -> Option<&mut Agent> {
		let agent = self.agent_mut(id?)?;
		agent.seen(at);
		Some(agent)
	}

	fn match_running_agents(&mut self, running: &[RunningAgent], at: i64) {
		for agent in self.agents.iter_mut().filter(|agent| agent.ended_at.is_none() && agent.parent_id.is_none() && !running.iter().any(|task| task.id == agent.id)) {
			agent.end(at);
		}
		for task in running {
			if self.agent_mut(&task.id).is_none() {
				self.agents.push(Agent { description: task.description.clone(), ..Agent::new(&task.id, task.kind.as_deref().unwrap_or("agent"), at) });
			}
		}
	}

	fn clear_blocking_where(&mut self, predicate: impl Fn(&Blocking) -> bool) -> bool {
		let before = self.blocking.len();
		self.blocking.retain(|blocking| !predicate(blocking));
		before != self.blocking.len()
	}

	fn settle_after_turn(&mut self, at: i64) {
		self.tool = None;
		self.clear_blocking_where(|blocking| blocking.agent_id.is_none());
		if self.live_agents() > 0 {
			self.activity = Activity::Idle;
		} else {
			self.activity = Activity::Done { at };
			self.finished_at = Some(at);
		}
	}
}

impl Model {
	pub fn new() -> Model {
		Model::default()
	}

	pub fn sessions(&self) -> impl Iterator<Item = &Session> {
		self.sessions.values()
	}

	pub fn session(&self, id: &str) -> Option<&Session> {
		self.sessions.get(id)
	}

	pub fn accounts(&self) -> impl Iterator<Item = &Account> {
		self.accounts.values()
	}

	pub fn live_sessions(&self) -> usize {
		self.sessions.values().filter(|session| session.is_live()).count()
	}

	pub fn set_profile(&mut self, config_dir: &str, profile: &serde_json::Value) -> bool {
		let account = self.account_mut(config_dir);
		let text = |key: &str| profile.get(key).and_then(Value::as_str).filter(|value| !value.is_empty()).map(str::to_owned);
		let before = (account.account_uuid.clone(), account.email.clone(), account.display_name.clone(), account.plan.clone());
		account.account_uuid = text("accountUuid");
		account.email = text("emailAddress");
		account.display_name = text("displayName");
		account.plan = text("planDisplayName");
		before != (account.account_uuid.clone(), account.email.clone(), account.display_name.clone(), account.plan.clone())
	}

	pub fn set_hooks_missing(&mut self, config_dir: &str, missing: bool) -> bool {
		let account = self.account_mut(config_dir);
		let changed = account.hooks_missing != missing;
		account.hooks_missing = missing;
		changed
	}

	pub fn account_mut(&mut self, config_dir: &str) -> &mut Account {
		self.accounts.entry(config_dir.to_owned()).or_insert_with(|| Account { config_dir: config_dir.to_owned(), ..Account::default() })
	}

	fn session_mut(&mut self, id: &str, config_dir: &str, at: i64) -> &mut Session {
		let session = self.sessions.entry(id.to_owned()).or_insert_with(|| Session::new(id, config_dir, at));
		session.last_event_at = session.last_event_at.max(at);
		session
	}

	fn next_id(&mut self) -> u64 {
		self.next_blocking_id += 1;
		self.next_blocking_id
	}

	pub fn apply_hook(&mut self, at: i64, config_dir: &str, input: &HookInput) -> bool {
		if input.session_id.is_empty() {
			return false;
		}
		let event = input.event();
		if event == HookEvent::Unknown {
			return false;
		}
		if event == HookEvent::SessionEnd && !self.sessions.contains_key(&input.session_id) {
			return false;
		}
		let blocking_id = self.next_id();
		self.account_mut(config_dir);
		let session = self.session_mut(&input.session_id, config_dir, at);
		if let Some(cwd) = &input.cwd {
			session.cwd = Some(cwd.clone());
		}
		if let Some(path) = &input.transcript_path {
			session.transcript_path = Some(path.clone());
		}
		if let Some(mode) = &input.permission_mode {
			session.permission_mode = Some(mode.clone());
		}
		if let Some(remote) = input.remote {
			session.remote = remote;
		}
		if let Some(title) = &input.session_title {
			session.name = Some(title.clone());
		}
		let agent_id = input.agent_id.clone();
		let tool_name = input.tool_name.clone().unwrap_or_default();
		let mut limit_hit: Option<(Window, Option<ZonedTime>)> = None;
		match event {
			HookEvent::SessionStart => {
				session.ended = None;
				if input.source.as_deref() == Some("clear") {
					session.activity = Activity::Idle;
					session.blocking.clear();
					session.problem = None;
					session.agents.clear();
					session.tool = None;
				}
				if input.source.as_deref() == Some("startup") {
					session.started_at = session.started_at.min(at);
				}
			}
			HookEvent::SessionEnd => {
				session.blocking.clear();
				session.tool = None;
				session.ended = Some(Ended { at, reason: input.reason.clone().unwrap_or_else(|| "other".to_owned()) });
			}
			HookEvent::UserPromptSubmit => {
				if let Some(prompt) = input.prompt.as_deref().filter(|prompt| is_user_prompt(prompt)) {
					session.last_prompt = Some((prompt.to_owned(), at));
				}
				session.activity = Activity::Working { since: at };
				session.blocking.clear();
				session.problem = None;
				session.failures = 0;
				session.tool = None;
				session.agents.retain(|agent| agent.ended_at.is_none_or(|ended| at - ended < FINISHED_AGENT_RETENTION_MS));
			}
			HookEvent::PreToolUse => {
				let tool = Tool { name: tool_name.clone(), detail: tool_detail(&tool_name, input.tool_input.as_ref()), at };
				if let Some(id) = &input.tool_use_id {
					session.pending_tool_use.insert(agent_id.clone().unwrap_or_default(), (id.clone(), tool_name.clone()));
				}
				if matches!(tool_name.as_str(), "Agent" | "Task") {
					let input_value = input.tool_input.as_ref();
					if session.launches.len() >= 32 {
						session.launches.pop_front();
					}
					session.launches.push_back(Launch {
						kind: string_at(input_value, "subagent_type").unwrap_or_else(|| "general-purpose".to_owned()),
						description: string_at(input_value, "description"),
						parent_id: agent_id.clone(),
					});
				}
				match &agent_id {
					Some(_) => {
						if let Some(agent) = session.seen_agent(agent_id.as_deref(), at) {
							agent.tool = Some(tool);
						}
					}
					None => {
						if !matches!(session.activity, Activity::Working { .. }) {
							session.activity = Activity::Working { since: at };
						}
						session.tool = Some(tool);
						if session.problem.as_ref().is_some_and(|problem| problem.kind.groups_sessions()) {
							session.problem = None;
						}
					}
				}
				let kind = match tool_name.as_str() {
					"AskUserQuestion" => Some(BlockingKind::Question),
					"ExitPlanMode" => Some(BlockingKind::Plan),
					_ => None,
				};
				let known = input.tool_use_id.is_some() && session.blocking.iter().any(|blocking| blocking.tool_use_id == input.tool_use_id);
				if let (Some(kind), false) = (kind, known) {
					session.blocking.push(Blocking {
						id: blocking_id,
						kind,
						agent_id: agent_id.clone(),
						tool_use_id: input.tool_use_id.clone(),
						tool_name: Some(tool_name.clone()),
						detail: None,
						message: None,
						tool_input: input.tool_input.clone(),
						suggestions: None,
						at,
						answerable: false,
						always: None,
						handback: None,
					});
				}
			}
			HookEvent::PermissionRequest => {
				session.seen_agent(agent_id.as_deref(), at);
				let tool_use_id =
					session.pending_tool_use.get(&agent_id.clone().unwrap_or_default()).filter(|(_, name)| *name == tool_name).map(|(id, _)| id.clone());
				session.clear_blocking_where(|blocking| blocking.kind == BlockingKind::Permission && blocking.agent_id == agent_id);
				session.blocking.push(Blocking {
					id: blocking_id,
					kind: BlockingKind::Permission,
					agent_id: agent_id.clone(),
					tool_use_id,
					tool_name: Some(tool_name.clone()),
					detail: tool_detail(&tool_name, input.tool_input.as_ref()),
					message: None,
					tool_input: input.tool_input.clone(),
					suggestions: input.permission_suggestions.clone(),
					at,
					answerable: false,
					always: crate::decision::always_rule(&tool_name, input.tool_input.as_ref(), session.cwd.as_deref()).map(|rule| rule.label()),
					handback: None,
				});
			}
			HookEvent::PostToolUse | HookEvent::PostToolUseFailure | HookEvent::PermissionDenied => {
				let tool_use_id = input.tool_use_id.clone();
				session.clear_blocking_where(|blocking| {
					blocking.agent_id == agent_id
						&& match (&blocking.tool_use_id, &tool_use_id) {
							(Some(left), Some(right)) => left == right,
							_ => blocking.tool_name.as_deref() == Some(tool_name.as_str()) || blocking.kind == BlockingKind::Permission,
						}
				});
				session.pending_tool_use.remove(&agent_id.clone().unwrap_or_default());
				match &agent_id {
					Some(_) => {
						if let Some(agent) = session.seen_agent(agent_id.as_deref(), at) {
							agent.tool = None;
						}
					}
					None => session.tool = None,
				}
				if event == HookEvent::PostToolUseFailure && input.is_interrupt != Some(true) {
					session.failures += 1;
					if session.failures >= TOOL_FAILURE_THRESHOLD && session.problem.is_none() {
						session.problem = Some(Problem {
							kind: ProblemKind::ToolFailures,
							message: input.error_kind().map(|text| ellipsis(&text, 160)),
							at,
						});
					}
				} else if event == HookEvent::PostToolUse {
					session.failures = 0;
					if session.problem.as_ref().is_some_and(|problem| problem.kind == ProblemKind::ToolFailures) {
						session.problem = None;
					}
				}
			}
			HookEvent::Notification => {
				let kind = input.notification_type.clone().unwrap_or_default();
				let message = input.message.clone();
				match kind.as_str() {
					"permission_prompt" => {
						if !session.blocking.iter().any(|blocking| blocking.kind == BlockingKind::Permission && blocking.agent_id == agent_id) {
							session.blocking.push(Blocking {
								id: blocking_id,
								kind: BlockingKind::Permission,
								agent_id: agent_id.clone(),
								tool_use_id: None,
								tool_name: None,
								detail: None,
								message,
								tool_input: None,
								suggestions: None,
								at,
								answerable: false,
								always: None,
								handback: None,
							});
						}
					}
					"elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => {
						let kind = if kind == "agent_needs_input" { BlockingKind::AgentInput } else { BlockingKind::Elicitation };
						session.clear_blocking_where(|blocking| blocking.kind == kind && blocking.agent_id == agent_id);
						session.blocking.push(Blocking {
							id: blocking_id,
							kind,
							agent_id: agent_id.clone(),
							tool_use_id: None,
							tool_name: None,
							detail: None,
							message,
							tool_input: None,
							suggestions: None,
							at,
							answerable: false,
							always: None,
							handback: None,
						});
					}
					"elicitation_complete" | "elicitation_response" => {
						session.clear_blocking_where(|blocking| blocking.kind == BlockingKind::Elicitation);
					}
					"auth_storage_failure" => {
						session.problem = Some(Problem { kind: ProblemKind::AuthStorage, message, at });
					}
					other if other.starts_with("quota_auto_resume") => {
						session.problem = Some(Problem { kind: ProblemKind::RateLimit, message, at });
					}
					_ => return false,
				}
			}
			HookEvent::Stop => {
				if let (None, Some(running)) = (&agent_id, input.running_agents()) {
					session.match_running_agents(&running, at);
				}
				session.settle_after_turn(at);
			}
			HookEvent::StopFailure => {
				let error = input.error_kind().unwrap_or_default();
				let message = input.last_assistant_message.clone();
				session.tool = None;
				session.blocking.clear();
				session.activity = Activity::Idle;
				let kind = ProblemKind::from_error(&error, message.as_deref());
				if kind == ProblemKind::RateLimit {
					limit_hit = Some(message.as_deref().and_then(parse_limit_message).map(|parsed| (parsed.window, parsed.resets)).unwrap_or((Window::Unknown, None)));
				}
				session.problem = Some(Problem { kind, message, at });
			}
			HookEvent::SubagentStart => {
				let Some(id) = agent_id.clone() else {
					return false;
				};
				let kind = input.agent_type.clone().unwrap_or_else(|| "agent".to_owned());
				let position = session.launches.iter().position(|launch| launch.kind == kind).or(if session.launches.is_empty() { None } else { Some(0) });
				let launch = position.and_then(|index| session.launches.remove(index));
				match session.agent_mut(&id) {
					Some(agent) => agent.seen(at),
					None => session.agents.push(Agent {
						description: launch.as_ref().and_then(|launch| launch.description.clone()),
						parent_id: launch.and_then(|launch| launch.parent_id),
						..Agent::new(&id, &kind, at)
					}),
				}
			}
			HookEvent::SubagentStop => {
				let Some(id) = agent_id.clone() else {
					return false;
				};
				if let Some(agent) = session.agent_mut(&id).filter(|agent| agent.ended_at.is_none()) {
					agent.end(at);
				}
				session.clear_blocking_where(|blocking| blocking.agent_id.as_deref() == Some(id.as_str()));
				if session.activity == Activity::Idle && session.live_agents() == 0 && session.blocking.is_empty() && session.problem.is_none() {
					session.activity = Activity::Done { at };
					session.finished_at = Some(at);
				}
			}
			HookEvent::PreCompact => {
				session.tool = Some(Tool { name: "Compact".to_owned(), detail: input.trigger.clone(), at });
			}
			HookEvent::Unknown => return false,
		}
		let account = self.account_mut(config_dir);
		match limit_hit {
			Some((window, resets)) => {
				let limit = match window {
					Window::FiveHour => account.five_hour,
					Window::SevenDay => account.seven_day,
					Window::Unknown => None,
				};
				let resets_at = limit.and_then(|limit| limit.resets_at).filter(|reset| *reset > at);
				account.reached = Some(Reached { window, resets_at, resets, at });
			}
			None if matches!(event, HookEvent::PostToolUse | HookEvent::Stop) && agent_id.is_none() => {
				account.reached = None;
			}
			None => {}
		}
		true
	}

	pub fn mark_answerable(&mut self, session_id: &str, blocking_id: u64, answerable: bool) -> bool {
		let Some(blocking) = self.sessions.get_mut(session_id).and_then(|session| session.blocking.iter_mut().find(|blocking| blocking.id == blocking_id)) else {
			return false;
		};
		blocking.answerable = answerable;
		if answerable {
			blocking.handback = None;
		}
		true
	}

	pub fn mark_handback(&mut self, session_id: &str, blocking_id: u64, reason: &str) -> bool {
		let Some(blocking) = self.sessions.get_mut(session_id).and_then(|session| session.blocking.iter_mut().find(|blocking| blocking.id == blocking_id)) else {
			return false;
		};
		blocking.answerable = false;
		blocking.handback = Some(reason.to_owned());
		true
	}

	pub fn resolve_blocking(&mut self, session_id: &str, blocking_id: u64) -> bool {
		self.sessions.get_mut(session_id).is_some_and(|session| session.clear_blocking_where(|blocking| blocking.id == blocking_id))
	}

	pub fn blocking(&self, blocking_id: u64) -> Option<(&Session, &Blocking)> {
		self.sessions.values().find_map(|session| session.blocking.iter().find(|blocking| blocking.id == blocking_id).map(|blocking| (session, blocking)))
	}

	pub fn last_blocking_id(&self) -> u64 {
		self.next_blocking_id
	}

	pub fn apply_statusline(&mut self, at: i64, config_dir: &str, payload: &Value) -> bool {
		let account = self.account_mut(config_dir);
		if let Some(limits) = payload.get("rate_limits") {
			account.five_hour = parse_limit(limits.get("five_hour")).or(account.five_hour);
			account.seven_day = parse_limit(limits.get("seven_day")).or(account.seven_day);
			account.limits_at = Some(at);
			let below = |limit: Option<Limit>| limit.is_some_and(|limit| limit.percent < 100.0);
			let lifted = account.reached.as_ref().is_some_and(|reached| {
				at > reached.at
					&& match reached.window {
						Window::FiveHour => below(account.five_hour),
						Window::SevenDay => below(account.seven_day),
						Window::Unknown => below(account.five_hour) && below(account.seven_day),
					}
			});
			if lifted {
				account.reached = None;
				for session in self.sessions.values_mut().filter(|session| session.config_dir == config_dir) {
					if session.problem.as_ref().is_some_and(|problem| problem.kind == ProblemKind::RateLimit) {
						session.problem = None;
					}
				}
			}
		}
		let Some(session_id) = payload.get("session_id").and_then(Value::as_str) else {
			return true;
		};
		let Some(session) = self.sessions.get_mut(session_id) else {
			return true;
		};
		if let Some(model) = payload.pointer("/model/display_name").and_then(Value::as_str) {
			session.model = Some(model.to_owned());
		}
		if let Some(percent) = payload.pointer("/context_window/used_percentage").and_then(Value::as_f64) {
			session.context_percent = Some(percent);
		}
		if let Some(name) = payload.get("session_name").and_then(Value::as_str) {
			session.name = Some(name.to_owned());
		}
		true
	}

	pub fn set_custom_title(&mut self, session_id: &str, title: &str) -> bool {
		self.update(session_id, |session| {
			let changed = session.name.as_deref() != Some(title);
			session.name = Some(title.to_owned());
			changed
		})
	}

	pub fn set_last_prompt(&mut self, session_id: &str, prompt: &str, at: i64) -> bool {
		if !is_user_prompt(prompt) {
			return false;
		}
		self.update(session_id, |session| {
			let changed = session.last_prompt.as_ref().map(|(text, _)| text.as_str()) != Some(prompt);
			if changed {
				session.last_prompt = Some((prompt.to_owned(), at));
			}
			changed
		})
	}

	pub fn set_ai_title(&mut self, session_id: &str, title: &str) -> bool {
		self.update(session_id, |session| {
			let changed = session.ai_title.as_deref() != Some(title);
			session.ai_title = Some(title.to_owned());
			changed
		})
	}

	pub fn set_owner(&mut self, session_id: &str, account_uuid: &str) -> bool {
		self.update(session_id, |session| {
			let changed = session.account_uuid.as_deref() != Some(account_uuid);
			session.account_uuid = Some(account_uuid.to_owned());
			changed
		})
	}

	pub fn set_branch(&mut self, session_id: &str, branch: &str) -> bool {
		self.update(session_id, |session| {
			let changed = session.branch.as_deref() != Some(branch);
			session.branch = Some(branch.to_owned());
			changed
		})
	}

	pub fn set_agent_details(&mut self, session_id: &str, agent_id: &str, description: Option<&str>, parent_id: Option<&str>) -> bool {
		self.update(session_id, |session| {
			let Some(agent) = session.agent_mut(agent_id) else {
				return false;
			};
			let mut changed = false;
			if agent.description.is_none() && description.is_some() {
				agent.description = description.map(str::to_owned);
				changed = true;
			}
			if agent.parent_id.is_none() && parent_id.is_some() {
				agent.parent_id = parent_id.map(str::to_owned);
				changed = true;
			}
			changed
		})
	}

	fn update(&mut self, session_id: &str, change: impl FnOnce(&mut Session) -> bool) -> bool {
		self.sessions.get_mut(session_id).is_some_and(change)
	}

	pub fn set_transcript_path(&mut self, session_id: &str, path: &str) -> bool {
		self.update(session_id, |session| {
			let changed = session.transcript_path.as_deref() != Some(path);
			session.transcript_path = Some(path.to_owned());
			changed
		})
	}

	pub fn note_started(&mut self, session_id: &str, at: i64) -> bool {
		self.update(session_id, |session| {
			if at <= 0 || at >= session.started_at {
				return false;
			}
			session.started_at = at;
			true
		})
	}

	pub fn apply_registry(&mut self, at: i64, config_dir: &str, entries: &[RegistryEntry]) -> bool {
		let mut changed = false;
		for entry in entries {
			let fresh = !self.sessions.contains_key(&entry.session_id);
			let session = self.session_mut(&entry.session_id, config_dir, entry.started_at.unwrap_or(at));
			if let Some(started) = entry.started_at.filter(|started| *started > 0 && *started < session.started_at) {
				session.started_at = started;
				changed = true;
			}
			if fresh {
				session.activity = match entry.status.as_deref() {
					Some("busy") => Activity::Working { since: entry.status_updated_at.unwrap_or(at) },
					_ => Activity::Idle,
				};
				changed = true;
			}
			let before = (session.pid, session.entrypoint.clone(), session.name.clone(), session.cwd.clone());
			session.pid = Some(entry.pid);
			if entry.entrypoint.is_some() {
				session.entrypoint = entry.entrypoint.clone();
			}
			match (&entry.name, entry.name_source.as_deref()) {
				(Some(_), Some("auto")) => {
					if session.ai_title.is_none() {
						session.ai_title = entry.name.clone();
					}
				}
				(Some(_), _) => session.name = entry.name.clone(),
				_ => {}
			}
			if session.cwd.is_none() {
				session.cwd = entry.cwd.clone();
			}
			changed |= before != (session.pid, session.entrypoint.clone(), session.name.clone(), session.cwd.clone());
		}
		let known: Vec<&str> = entries.iter().map(|entry| entry.session_id.as_str()).collect();
		for session in self.sessions.values_mut() {
			let orphan = session.pid.is_some() || at - session.last_event_at >= ORPHAN_GRACE_MS;
			if session.config_dir == config_dir && orphan && session.ended.is_none() && !known.contains(&session.id.as_str()) {
				session.ended = Some(Ended { at, reason: "exit".to_owned() });
				session.blocking.clear();
				changed = true;
			}
		}
		changed
	}

	pub fn orphan_deadline(&self) -> Option<i64> {
		self.sessions.values().filter(|session| session.ended.is_none() && session.pid.is_none()).map(|session| session.last_event_at + ORPHAN_GRACE_MS).min()
	}

	pub fn reconcile_agents(&mut self, session_id: &str, agents: &[crate::transcript::FoundAgent], now: i64) -> bool {
		self.update(session_id, |session| {
			let before = session.agents.clone();
			for found in agents {
				let tool = found.tool.as_ref().map(|(name, detail)| Tool { name: name.clone(), detail: detail.clone(), at: found.last_at });
				match session.agent_mut(&found.id) {
					Some(agent) => {
						if found.description.is_some() {
							agent.description = found.description.clone();
						}
						agent.parent_id = found.parent_id.clone();
						if found.finished {
							if agent.ended_at.is_none() && found.last_at >= agent.seen_at {
								agent.end(found.last_at.min(now));
							}
						} else if agent.ended_at.is_none_or(|ended| found.last_at > ended) {
							agent.seen(found.last_at);
							agent.silent = now - agent.seen_at >= SILENT_AGENT_MS;
							agent.tool = tool;
							agent.waiting = found.waiting;
						}
					}
					None if !found.finished => session.agents.push(Agent {
						description: found.description.clone(),
						parent_id: found.parent_id.clone(),
						started_at: found.started_at,
						seen_at: found.last_at,
						waiting: found.waiting,
						tool,
						..Agent::new(&found.id, &found.kind, found.started_at)
					}),
					None => {}
				}
			}
			before != session.agents
		})
	}

	pub fn silent_agents(&self, now: i64) -> bool {
		self.sessions.values().flat_map(|session| &session.agents).any(|agent| agent.is_live() && now - agent.seen_at >= SILENT_AGENT_MS)
	}

	pub fn interrupt(&mut self, session_id: &str, at: i64) -> bool {
		self.update(session_id, |session| {
			let working = matches!(session.activity, Activity::Working { .. }) || session.live_agents() > 0 || !session.blocking.is_empty();
			if !working {
				return false;
			}
			session.activity = Activity::Interrupted { at };
			session.tool = None;
			session.blocking.clear();
			for agent in session.agents.iter_mut().filter(|agent| agent.ended_at.is_none()) {
				agent.end(at);
				agent.interrupted = true;
			}
			true
		})
	}

	pub fn finish_turn(&mut self, session_id: &str, at: i64) -> bool {
		self.update(session_id, |session| {
			if !matches!(session.activity, Activity::Working { .. }) {
				return false;
			}
			session.settle_after_turn(at);
			true
		})
	}

	pub fn silent_working(&self, now: i64) -> Vec<String> {
		self.sessions.values().filter(|session| session.ended.is_none() && matches!(session.activity, Activity::Working { .. }) && now - session.last_event_at >= SILENT_WORK_MS).map(|session| session.id.clone()).collect()
	}

	pub fn mark_process_dead(&mut self, session_id: &str, at: i64) -> bool {
		let Some(session) = self.sessions.get_mut(session_id) else {
			return false;
		};
		if session.ended.is_some() {
			return false;
		}
		session.blocking.clear();
		session.tool = None;
		session.agents.iter_mut().filter(|agent| agent.ended_at.is_none()).for_each(|agent| agent.end(at));
		session.ended = Some(Ended { at, reason: "exit".to_owned() });
		true
	}

	pub fn tick(&mut self, now: i64) -> bool {
		let mut changed = false;
		for account in self.accounts.values_mut() {
			if account.reached.as_ref().is_some_and(|reached| reached.resets_at.is_some_and(|reset| now >= reset)) {
				account.reached = None;
				changed = true;
			}
		}
		for session in self.sessions.values_mut() {
			if let Activity::Done { at } | Activity::Interrupted { at } = session.activity {
				if now - at >= DONE_DURATION_MS {
					session.activity = Activity::Idle;
					changed = true;
				}
			}
			for agent in session.agents.iter_mut().filter(|agent| agent.is_live() && now - agent.seen_at >= SILENT_AGENT_MS) {
				agent.silent = true;
				changed = true;
			}
			let before = session.agents.len();
			session.agents.retain(|agent| agent.ended_at.is_none_or(|ended| now - ended < FINISHED_AGENT_RETENTION_MS));
			changed |= before != session.agents.len();
		}
		let before = self.sessions.len();
		self.sessions.retain(|_, session| session.ended.is_none());
		changed || before != self.sessions.len()
	}

	pub fn next_deadline(&self) -> Option<i64> {
		let mut deadline: Option<i64> = None;
		let mut consider = |value: i64| deadline = Some(deadline.map_or(value, |current| current.min(value)));
		for account in self.accounts.values() {
			if let Some(reset) = account.reached.as_ref().and_then(|reached| reached.resets_at) {
				consider(reset);
			}
		}
		for session in self.sessions.values() {
			if let Activity::Done { at } | Activity::Interrupted { at } = session.activity {
				consider(at + DONE_DURATION_MS);
			}
			if matches!(session.activity, Activity::Working { .. }) && session.ended.is_none() {
				consider(session.last_event_at + SILENT_WORK_MS);
			}
			for agent in &session.agents {
				if let Some(ended) = agent.ended_at {
					consider(ended + FINISHED_AGENT_RETENTION_MS);
				} else if agent.is_live() {
					consider(agent.seen_at + SILENT_AGENT_MS);
				}
			}
			if let Some(ended) = &session.ended {
				consider(ended.at);
			}
		}
		deadline
	}
}

pub fn is_user_prompt(prompt: &str) -> bool {
	let trimmed = prompt.trim_start();
	!trimmed.is_empty() && !trimmed.starts_with('<') && !["[Request interrupted", "[SYSTEM NOTIFICATION", "This session is being continued from a previous conversation", "Caveat: The messages below"].iter().any(|prefix| trimmed.starts_with(prefix))
}

pub fn prompt_label(prompt: &str) -> String {
	let line = prompt.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
	let cleaned: String = line.chars().filter(|character| !matches!(character, '*' | '`' | '#' | '>')).collect();
	let words: Vec<&str> = cleaned.split_whitespace().collect();
	let mut label = String::new();
	for word in &words {
		if label.chars().count() + word.chars().count() + 1 > 60 {
			label.push('…');
			return label;
		}
		if !label.is_empty() {
			label.push(' ');
		}
		label.push_str(word);
	}
	label
}

pub fn shorten_paths(command: &str) -> String {
	command
		.split(' ')
		.map(|token| {
			let bare = token.trim_matches(|character| character == '"' || character == '\'');
			if bare.chars().count() <= 24 || !(bare.contains('/') || bare.contains('\\')) {
				return token.to_owned();
			}
			let parts: Vec<&str> = bare.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
			if parts.len() <= 2 {
				return token.to_owned();
			}
			format!("…/{}", parts[parts.len() - 2..].join("/"))
		})
		.collect::<Vec<_>>()
		.join(" ")
}

fn parse_limit(value: Option<&Value>) -> Option<Limit> {
	let value = value?;
	let percent = value.get("used_percentage").and_then(Value::as_f64)?;
	let resets_at = value.get("resets_at").and_then(Value::as_i64).map(|seconds| seconds * 1000);
	Some(Limit { percent, resets_at })
}

fn string_at(value: Option<&Value>, key: &str) -> Option<String> {
	value?.get(key)?.as_str().map(str::to_owned)
}

pub fn tool_detail(tool: &str, input: Option<&Value>) -> Option<String> {
	let input = input?;
	let text = |key: &str| input.get(key).and_then(Value::as_str);
	let file_name = |key: &str| text(key).map(|path| path.rsplit(['\\', '/']).next().unwrap_or(path).to_owned());
	let detail = match tool {
		"Bash" | "PowerShell" => text("description").filter(|value| !value.trim().is_empty()).map(str::to_owned).or_else(|| text("command").map(|command| shorten_paths(command.lines().next().unwrap_or("")))),
		"Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => file_name("file_path").or_else(|| file_name("notebook_path")),
		"Grep" | "Glob" => text("pattern").map(str::to_owned),
		"WebFetch" => text("url").map(|url| url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or(url).to_owned()),
		"WebSearch" => text("query").map(str::to_owned),
		"Agent" | "Task" => text("description").map(str::to_owned),
		"Skill" => text("skill").map(str::to_owned),
		_ => None,
	};
	detail.filter(|value| !value.trim().is_empty()).map(|value| ellipsis(&value, 120))
}