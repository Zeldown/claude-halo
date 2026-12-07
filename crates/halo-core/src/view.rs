use serde::Serialize;

use crate::model::{Account, Activity, Agent, Blocking, Limit, Model, Problem, ProblemKind, Session, Urgency};
use crate::plugin::PluginItem;
use crate::usage::{Window, ZonedTime, NOTICE_PERCENT, WARNING_PERCENT};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
	pub now: i64,
	pub sessions: Vec<SessionView>,
	pub accounts: Vec<AccountView>,
	pub alerts: Vec<Alert>,
	pub plugins: Vec<PluginItem>,
	pub notices: Vec<Notice>,
	pub live_sessions: usize,
	pub limit_reached: bool,
	pub active_agents: usize,
	pub blocking: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
	pub plugin: String,
	pub plugin_name: String,
	pub at: i64,
	pub notice: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
	pub id: String,
	pub title: Option<String>,
	pub project: Option<String>,
	pub branch: Option<String>,
	pub origin: String,
	pub account: Option<String>,
	pub urgency: Urgency,
	pub since: i64,
	pub tool: Option<String>,
	pub detail: Option<String>,
	pub question: Option<String>,
	pub blocking: Option<Blocking>,
	pub problem: Option<Problem>,
	pub agents: Vec<AgentView>,
	pub active_agents: usize,
	pub pid: Option<u32>,
	pub wsl: Option<String>,
	pub interrupted: bool,
	pub ended: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
	pub id: String,
	pub kind: String,
	pub description: Option<String>,
	pub depth: usize,
	pub started_at: i64,
	pub ended_at: Option<i64>,
	pub interrupted: bool,
	pub waiting: bool,
	pub tool: Option<String>,
	pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
	pub config_dir: String,
	pub label: String,
	pub plan: Option<String>,
	pub five_hour: Option<Limit>,
	pub seven_day: Option<Limit>,
	pub limits_at: Option<i64>,
	pub sessions: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
	pub kind: ProblemKind,
	pub message: Option<String>,
	pub sessions: Vec<String>,
	pub at: i64,
	pub resets_at: Option<i64>,
	pub percent: Option<f64>,
	pub window: Option<Window>,
	pub threshold: Option<u32>,
	pub resets: Option<ZonedTime>,
}

pub fn origin(entrypoint: Option<&str>) -> String {
	match entrypoint {
		Some("cli") | None => "terminal".to_owned(),
		Some(value) if value.contains("desktop") => "desktop".to_owned(),
		Some(value) if value.contains("vscode") => "vscode".to_owned(),
		Some(value) if value.contains("jetbrains") => "jetbrains".to_owned(),
		Some(value) if value.starts_with("sdk") => "sdk".to_owned(),
		Some(value) => value.to_owned(),
	}
}

fn account_label(account: &Account) -> String {
	account
		.display_name
		.clone()
		.or_else(|| account.email.as_deref().map(|email| email.split('@').next().unwrap_or(email).to_owned()))
		.unwrap_or_else(|| {
			account.config_dir.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or_default().to_owned()
		})
}

fn depth(agent: &Agent, agents: &[Agent]) -> usize {
	let mut depth = 0;
	let mut current = agent.parent_id.clone();
	while let Some(parent) = current {
		depth += 1;
		if depth > 8 {
			break;
		}
		current = agents.iter().find(|candidate| candidate.id == parent).and_then(|candidate| candidate.parent_id.clone());
	}
	depth
}

fn ordered_agents(session: &Session) -> Vec<AgentView> {
	let mut ordered = Vec::new();
	fn walk(session: &Session, parent: Option<&str>, ordered: &mut Vec<AgentView>, guard: usize) {
		if guard > 8 {
			return;
		}
		for agent in session.agents.iter().filter(|agent| agent.parent_id.as_deref() == parent || parent.is_none() && is_orphan(agent, &session.agents)) {
			if ordered.iter().any(|view: &AgentView| view.id == agent.id) {
				continue;
			}
			ordered.push(AgentView {
				id: agent.id.clone(),
				kind: agent.kind.clone(),
				description: agent.description.clone(),
				depth: depth(agent, &session.agents),
				started_at: agent.started_at,
				ended_at: agent.ended_at,
				interrupted: agent.interrupted,
				waiting: agent.waiting,
				tool: agent.tool.as_ref().map(|tool| tool.detail.clone().map(|detail| format!("{} · {detail}", tool.name)).unwrap_or_else(|| tool.name.clone())),
				blocked: session.blocking.iter().any(|blocking| blocking.agent_id.as_deref() == Some(agent.id.as_str())),
			});
			walk(session, Some(agent.id.as_str()), ordered, guard + 1);
		}
	}
	walk(session, None, &mut ordered, 0);
	ordered
}

fn is_orphan(agent: &Agent, agents: &[Agent]) -> bool {
	match &agent.parent_id {
		None => true,
		Some(parent) => !agents.iter().any(|candidate| candidate.id == *parent),
	}
}

pub fn snapshot(model: &Model, now: i64) -> Snapshot {
	let accounts: Vec<&Account> = model.accounts().collect();
	let several_accounts = accounts.len() > 1;
	let mut sessions: Vec<SessionView> = model
		.sessions()
		.map(|session| {
			let urgency = session.urgency();
			let since = match &session.activity {
				Activity::Working { since } => *since,
				Activity::Done { at } | Activity::Interrupted { at } | Activity::Question { at, .. } => *at,
				Activity::Idle => session.finished_at.unwrap_or(session.last_event_at),
			};
			let account = if several_accounts {
				accounts.iter().find(|account| account.config_dir == session.config_dir).map(|account| account_label(account))
			} else {
				None
			};
			SessionView {
				id: session.id.clone(),
				title: session.title(),
				project: session.project(),
				branch: session.branch.clone(),
				origin: origin(session.entrypoint.as_deref()),
				account,
				urgency,
				since,
				tool: session.tool.as_ref().map(|tool| tool.name.clone()),
				detail: session.tool.as_ref().and_then(|tool| tool.detail.clone()),
				question: match &session.activity {
					Activity::Question { text, .. } if !text.is_empty() => Some(text.clone()),
					_ => None,
				},
				blocking: session.blocking.iter().min_by_key(|blocking| blocking.at).cloned(),
				problem: session.problem.clone(),
				agents: ordered_agents(session),
				active_agents: session.live_agents(),
				pid: session.pid,
				wsl: crate::install::wsl_distro(&session.config_dir).map(str::to_owned),
				interrupted: matches!(session.activity, Activity::Interrupted { .. }),
				ended: session.ended.is_some(),
			}
		})
		.collect();
	sessions.sort_by(|left, right| left.urgency.cmp(&right.urgency).then(right.since.cmp(&left.since)));
	let mut alerts: Vec<Alert> = Vec::new();
	for session in &sessions {
		let Some(problem) = &session.problem else {
			continue;
		};
		if problem.kind.groups_sessions() {
			if let Some(alert) = alerts.iter_mut().find(|alert| alert.kind == problem.kind) {
				alert.sessions.push(session.id.clone());
				alert.at = alert.at.max(problem.at);
				continue;
			}
		}
		alerts.push(Alert { kind: problem.kind, message: problem.message.clone(), sessions: vec![session.id.clone()], at: problem.at, resets_at: None, percent: None, window: None, threshold: None, resets: None });
	}
	for _ in accounts.iter().filter(|account| account.hooks_missing && model.sessions().any(|session| session.config_dir == account.config_dir && session.is_live())) {
		alerts.push(Alert { kind: ProblemKind::HooksMissing, message: None, sessions: Vec::new(), at: 0, resets_at: None, percent: None, window: None, threshold: None, resets: None });
	}
	for account in &accounts {
		if let Some(reached) = &account.reached {
			let index = match alerts.iter().position(|alert| alert.kind == ProblemKind::RateLimit) {
				Some(index) => index,
				None => {
					alerts.push(Alert { kind: ProblemKind::RateLimit, message: None, sessions: Vec::new(), at: reached.at, resets_at: None, percent: None, window: None, threshold: None, resets: None });
					alerts.len() - 1
				}
			};
			let alert = &mut alerts[index];
			alert.window = Some(reached.window);
			alert.resets_at = reached.resets_at;
			alert.resets = reached.resets.clone();
			alert.percent = None;
			continue;
		}
		let windows = [(Window::FiveHour, account.five_hour), (Window::SevenDay, account.seven_day)];
		let Some((window, limit)) = windows.into_iter().filter_map(|(window, limit)| limit.map(|limit| (window, limit))).filter(|(_, limit)| limit.percent >= NOTICE_PERCENT).max_by(|left, right| left.1.percent.total_cmp(&right.1.percent)) else {
			continue;
		};
		if alerts.iter().any(|alert| alert.kind == ProblemKind::RateLimit) {
			continue;
		}
		let threshold = if limit.percent >= 100.0 {
			100
		} else if limit.percent >= WARNING_PERCENT {
			WARNING_PERCENT as u32
		} else {
			NOTICE_PERCENT as u32
		};
		let kind = if threshold == 100 { ProblemKind::RateLimit } else { ProblemKind::QuotaHigh };
		alerts.push(Alert {
			kind,
			message: None,
			sessions: Vec::new(),
			at: limit.resets_at.unwrap_or_else(|| account.limits_at.unwrap_or(now)),
			resets_at: limit.resets_at,
			percent: Some(limit.percent),
			window: Some(window),
			threshold: Some(threshold),
			resets: None,
		});
	}
	let account_views = accounts
		.iter()
		.map(|account| AccountView {
			config_dir: account.config_dir.clone(),
			label: account_label(account),
			plan: account.plan.clone(),
			five_hour: account.five_hour,
			seven_day: account.seven_day,
			limits_at: account.limits_at,
			sessions: model.sessions().filter(|session| session.config_dir == account.config_dir && session.is_live()).count(),
		})
		.collect();
	Snapshot {
		now,
		plugins: Vec::new(),
		notices: Vec::new(),
		live_sessions: model.live_sessions(),
		limit_reached: alerts.iter().any(|alert| alert.kind == ProblemKind::RateLimit),
		active_agents: model.sessions().map(Session::live_agents).sum(),
		blocking: sessions.iter().filter(|session| session.urgency == Urgency::Blocking).count(),
		sessions,
		accounts: account_views,
		alerts,
	}
}