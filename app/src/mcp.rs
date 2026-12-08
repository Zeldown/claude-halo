use std::io::{self, BufRead, Write};

use halo_core::decision::prompt_result;
use halo_core::plugin::Risk;
use halo_core::wire::{self, EnvelopeKind};
use serde_json::{json, Value};

use crate::plugins::{self, ClaudeTool};

pub const SERVER: &str = "halo";
pub const REQUEST_SESSION: &str = "mcp__halo__request_session";
pub const APPROVE: &str = "mcp__halo__approve";
pub const MCP_PREFIX: &str = "mcp__halo__";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bridge {
	Question(u64),
	Task(u64),
}

pub trait Host {
	fn offer(&mut self, question: u64, reason: &str) -> bool;
	fn approve(&mut self, task: u64, arguments: &Value) -> Value;
	fn call(&mut self, tool: &ClaudeTool, input: &Value, origin: Value) -> Value;
}

pub struct Session {
	bridge: Bridge,
	plugin_tools: Vec<ClaudeTool>,
	tickets: Vec<(String, Value)>,
}

fn own_tools(bridge: Bridge) -> Value {
	if let Bridge::Task(_) = bridge {
		return json!([{
			"name": "approve",
			"description": "Asks the user, in Claude Halo, whether a tool call may run.",
			"inputSchema": {
				"type": "object",
				"properties": { "tool_name": { "type": "string" }, "input": { "type": "object" }, "tool_use_id": { "type": "string" } },
				"required": ["tool_name", "input"]
			}
		}]);
	}
	json!([{
		"name": "request_session",
		"description": "Propose to the user to continue this question as a full Claude Code session with every tool, in a folder they choose. Use it when answering needs to change files or run commands. The user decides; nothing happens without their click.",
		"inputSchema": {
			"type": "object",
			"properties": { "reason": { "type": "string", "description": "One short sentence: what you would do in the session." } },
			"required": ["reason"]
		}
	}])
}

fn text_result(text: &str, error: bool) -> Value {
	json!({ "content": [{ "type": "text", "text": text }], "isError": error })
}

impl Session {
	pub fn new(bridge: Bridge, plugin_tools: Vec<ClaudeTool>) -> Session {
		let plugin_tools = plugin_tools.into_iter().filter(|tool| tool.risk == Risk::Read || matches!(bridge, Bridge::Task(_))).collect();
		Session { bridge, plugin_tools, tickets: Vec::new() }
	}

	fn tools(&self) -> Value {
		let mut list = own_tools(self.bridge).as_array().cloned().unwrap_or_default();
		list.extend(self.plugin_tools.iter().map(|tool| json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.input_schema })));
		Value::Array(list)
	}

	fn call_plugin(&mut self, tool: ClaudeTool, input: Value, host: &mut dyn Host) -> Value {
		let origin = match self.bridge {
			Bridge::Question(id) => json!({ "kind": "question", "id": id }),
			Bridge::Task(id) => json!({ "kind": "task", "id": id }),
		};
		if let (Risk::Medium, Bridge::Task(task)) = (tool.risk, self.bridge) {
			let full = format!("{}{}", MCP_PREFIX, tool.name);
			let ticket = self.tickets.iter().position(|(name, given)| *name == full && *given == input);
			match ticket {
				Some(index) => {
					self.tickets.remove(index);
				}
				None => {
					let verdict = host.approve(task, &json!({ "tool_name": full, "input": input }));
					if verdict.get("behavior").and_then(Value::as_str) != Some("allow") {
						return text_result("The user declined this action in Claude Halo.", true);
					}
				}
			}
		}
		host.call(&tool, &input, origin)
	}

	pub fn respond(&mut self, request: &Value, host: &mut dyn Host) -> Option<Value> {
		let id = request.get("id")?.clone();
		let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
		let name = request.pointer("/params/name").and_then(Value::as_str).unwrap_or_default();
		let arguments = request.pointer("/params/arguments").cloned().unwrap_or(Value::Null);
		let plugin_tool = self.plugin_tools.iter().find(|tool| tool.name == name).cloned();
		let result = match (method, self.bridge) {
			("initialize", _) => json!({
				"protocolVersion": request.pointer("/params/protocolVersion").cloned().unwrap_or_else(|| json!("2025-06-18")),
				"capabilities": { "tools": {} },
				"serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") }
			}),
			("tools/list", _) => json!({ "tools": self.tools() }),
			("tools/call", Bridge::Task(task)) if name == "approve" => {
				let verdict = host.approve(task, &arguments);
				if verdict.get("behavior").and_then(Value::as_str) == Some("allow") {
					if let Some(tool) = arguments.get("tool_name").and_then(Value::as_str).filter(|tool| tool.starts_with(MCP_PREFIX)) {
						self.tickets.push((tool.to_owned(), verdict.get("updatedInput").or(arguments.get("input")).cloned().unwrap_or(Value::Null)));
					}
				}
				json!({ "content": [{ "type": "text", "text": verdict.to_string() }] })
			}
			("tools/call", Bridge::Question(question)) if name == "request_session" => {
				let reason: String = arguments.get("reason").and_then(Value::as_str).unwrap_or_default().chars().take(300).collect();
				let shown = host.offer(question, &reason);
				text_result(if shown { "The proposal is shown to the user in the Halo bar. They decide whether to open a session; continue answering with what you can do read-only." } else { "Halo could not show the proposal. Continue answering read-only." }, !shown)
			}
			("tools/call", _) if plugin_tool.is_some() => {
				let input = if arguments.is_object() { arguments } else { json!({}) };
				self.call_plugin(plugin_tool?, input, host)
			}
			("ping", _) => json!({}),
			_ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } })),
		};
		Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
	}
}

struct PipeHost;

impl Host for PipeHost {
	fn offer(&mut self, question: u64, reason: &str) -> bool {
		wire::deliver(&wire::pipe_name(), &control(json!({ "promote": { "question": question, "reason": reason } }), false)).is_ok()
	}

	fn approve(&mut self, task: u64, arguments: &Value) -> Value {
		let input = arguments.get("input").cloned().unwrap_or_else(|| json!({}));
		let request = json!({ "approve": { "task": task, "toolName": arguments.get("tool_name"), "input": input } });
		let reply = wire::deliver(&wire::pipe_name(), &control(request, true)).ok().flatten();
		prompt_result(reply.as_ref().and_then(|reply| reply.output.as_ref()), &input, "Claude Halo did not get an answer for this tool call.")
	}

	fn call(&mut self, tool: &ClaudeTool, input: &Value, origin: Value) -> Value {
		let request = json!({ "tool": { "plugin": tool.plugin, "tool": tool.tool, "input": input, "origin": origin } });
		let reply = wire::deliver(&wire::pipe_name(), &control(request, true)).ok().flatten();
		reply.and_then(|reply| reply.output).unwrap_or_else(|| text_result("Claude Halo is not running.", true))
	}
}

fn control(payload: Value, wait: bool) -> wire::Envelope {
	wire::Envelope { v: wire::PROTOCOL_VERSION, kind: EnvelopeKind::Control, at: halo_core::time::now_ms(), config_dir: String::new(), claude_pid: None, wait, payload }
}

pub fn serve(bridge: Bridge) -> i32 {
	let stdin = io::stdin();
	let mut stdout = io::stdout();
	let mut session = Session::new(bridge, if cfg!(windows) { plugins::claude_tools(false) } else { Vec::new() });
	let mut host = PipeHost;
	for line in stdin.lock().lines().map_while(Result::ok) {
		let Ok(request) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		if let Some(response) = session.respond(&request, &mut host) {
			if writeln!(stdout, "{response}").is_err() || stdout.flush().is_err() {
				return 1;
			}
		}
	}
	0
}

#[cfg(test)]
mod tests {
	use halo_core::plugin::Risk;
	use serde_json::{json, Value};

	use super::{Bridge, Host, Session};
	use crate::plugins::ClaudeTool;

	#[derive(Default)]
	struct Recorder {
		offers: Vec<(u64, String)>,
		asked: Vec<(u64, Value)>,
		allow: bool,
		calls: Vec<(String, Value, Value)>,
	}

	impl Host for Recorder {
		fn offer(&mut self, question: u64, reason: &str) -> bool {
			self.offers.push((question, reason.to_owned()));
			true
		}

		fn approve(&mut self, task: u64, arguments: &Value) -> Value {
			self.asked.push((task, arguments["tool_name"].clone()));
			if self.allow {
				json!({ "behavior": "allow", "updatedInput": arguments["input"] })
			} else {
				json!({ "behavior": "deny", "message": "no" })
			}
		}

		fn call(&mut self, tool: &ClaudeTool, input: &Value, origin: Value) -> Value {
			self.calls.push((tool.tool.clone(), input.clone(), origin));
			json!({ "content": [{ "type": "text", "text": "done" }], "isError": false })
		}
	}

	fn tools() -> Vec<ClaudeTool> {
		let tool = |tool: &str, risk: Risk| ClaudeTool { name: format!("deploy_{tool}"), plugin: "dev.example.deploy".to_owned(), tool: tool.to_owned(), description: tool.to_owned(), input_schema: json!({ "type": "object" }), risk };
		vec![tool("status", Risk::Read), tool("restart", Risk::Medium)]
	}

	fn call(session: &mut Session, host: &mut Recorder, id: u64, name: &str, arguments: Value) -> Value {
		session.respond(&json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }), host).unwrap()
	}

	#[test]
	fn the_bridge_answers_the_mcp_handshake_and_forwards_offers() {
		let mut host = Recorder::default();
		let mut session = Session::new(Bridge::Question(7), tools());
		let init = session.respond(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }), &mut host).unwrap();
		assert_eq!(init["result"]["serverInfo"]["name"], "halo");
		let list = session.respond(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), &mut host).unwrap();
		let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
		assert_eq!(names, ["request_session", "deploy_status"]);
		assert_eq!(call(&mut session, &mut host, 3, "request_session", json!({ "reason": "Fix the failing test" }))["result"]["isError"], false);
		assert!(session.respond(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &mut host).is_none());
		assert_eq!(session.respond(&json!({ "jsonrpc": "2.0", "id": 4, "method": "unknown" }), &mut host).unwrap()["error"]["code"], -32601);
		assert!(call(&mut session, &mut host, 5, "deploy_restart", json!({})).get("error").is_some());
		assert_eq!(call(&mut session, &mut host, 6, "deploy_status", json!({}))["result"]["content"][0]["text"], "done");
		assert_eq!(host.offers, [(7, "Fix the failing test".to_owned())]);
		assert_eq!(host.calls[0].2, json!({ "kind": "question", "id": 7 }));
		assert!(host.asked.is_empty());
	}

	#[test]
	fn a_task_bridge_confirms_medium_tools_once_in_halo() {
		let mut host = Recorder { allow: true, ..Recorder::default() };
		let mut session = Session::new(Bridge::Task(4), tools());
		let list = session.respond(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), &mut host).unwrap();
		assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 3);
		let verdict = call(&mut session, &mut host, 2, "approve", json!({ "tool_name": "Bash", "input": { "command": "ls" } }));
		let verdict: Value = serde_json::from_str(verdict["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
		assert_eq!(verdict["behavior"], "allow");
		assert!(call(&mut session, &mut host, 3, "request_session", json!({ "reason": "x" })).get("error").is_some());
		call(&mut session, &mut host, 4, "approve", json!({ "tool_name": "mcp__halo__deploy_restart", "input": { "service": "api" } }));
		call(&mut session, &mut host, 5, "deploy_restart", json!({ "service": "api" }));
		assert_eq!(host.asked.len(), 2);
		call(&mut session, &mut host, 6, "deploy_restart", json!({ "service": "api" }));
		assert_eq!(host.asked.len(), 3);
		host.allow = false;
		let declined = call(&mut session, &mut host, 7, "deploy_restart", json!({ "service": "web" }));
		assert_eq!(declined["result"]["isError"], true);
		assert_eq!(host.calls.len(), 2);
		call(&mut session, &mut host, 8, "deploy_status", json!({}));
		assert_eq!(host.asked.len(), 4);
		assert_eq!(host.calls[2].2, json!({ "kind": "task", "id": 4 }));
	}
}