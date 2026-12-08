use std::io::{self, BufRead, Write};

use halo_core::decision::prompt_result;
use halo_core::wire::{self, EnvelopeKind};
use serde_json::{json, Value};

pub const SERVER: &str = "halo";
pub const REQUEST_SESSION: &str = "mcp__halo__request_session";
pub const APPROVE: &str = "mcp__halo__approve";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bridge {
	Question(u64),
	Task(u64),
}

fn tools(bridge: Bridge) -> Value {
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

pub fn respond(request: &Value, bridge: Bridge, offer: &mut dyn FnMut(u64, &str) -> bool, approve: &mut dyn FnMut(u64, &Value) -> Value) -> Option<Value> {
	let id = request.get("id")?.clone();
	let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
	let result = match method {
		"initialize" => json!({
			"protocolVersion": request.pointer("/params/protocolVersion").cloned().unwrap_or_else(|| json!("2025-06-18")),
			"capabilities": { "tools": {} },
			"serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") }
		}),
		"tools/list" => json!({ "tools": tools(bridge) }),
		"tools/call" if matches!(bridge, Bridge::Task(_)) && request.pointer("/params/name").and_then(Value::as_str) == Some("approve") => {
			let Bridge::Task(task) = bridge else {
				return None;
			};
			let verdict = approve(task, request.pointer("/params/arguments").unwrap_or(&Value::Null));
			json!({ "content": [{ "type": "text", "text": verdict.to_string() }] })
		}
		"tools/call" if matches!(bridge, Bridge::Question(_)) && request.pointer("/params/name").and_then(Value::as_str) == Some("request_session") => {
			let Bridge::Question(question) = bridge else {
				return None;
			};
			let reason: String = request.pointer("/params/arguments/reason").and_then(Value::as_str).unwrap_or_default().chars().take(300).collect();
			let shown = offer(question, &reason);
			json!({
				"content": [{ "type": "text", "text": if shown { "The proposal is shown to the user in the Halo bar. They decide whether to open a session; continue answering with what you can do read-only." } else { "Halo could not show the proposal. Continue answering read-only." } }],
				"isError": !shown
			})
		}
		"ping" => json!({}),
		_ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "Method not found" } })),
	};
	Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn control(payload: Value, wait: bool) -> wire::Envelope {
	wire::Envelope { v: wire::PROTOCOL_VERSION, kind: EnvelopeKind::Control, at: halo_core::time::now_ms(), config_dir: String::new(), claude_pid: None, wait, payload }
}

pub fn serve(bridge: Bridge) -> i32 {
	let stdin = io::stdin();
	let mut stdout = io::stdout();
	let mut offer = |question: u64, reason: &str| -> bool { wire::deliver(&wire::pipe_name(), &control(json!({ "promote": { "question": question, "reason": reason } }), false)).is_ok() };
	let mut approve = |task: u64, arguments: &Value| -> Value {
		let input = arguments.get("input").cloned().unwrap_or_else(|| json!({}));
		let request = json!({ "approve": { "task": task, "toolName": arguments.get("tool_name"), "input": input } });
		let reply = wire::deliver(&wire::pipe_name(), &control(request, true)).ok().flatten();
		prompt_result(reply.as_ref().and_then(|reply| reply.output.as_ref()), &input, "Claude Halo did not get an answer for this tool call.")
	};
	for line in stdin.lock().lines().map_while(Result::ok) {
		let Ok(request) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		if let Some(response) = respond(&request, bridge, &mut offer, &mut approve) {
			if writeln!(stdout, "{response}").is_err() || stdout.flush().is_err() {
				return 1;
			}
		}
	}
	0
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::{respond, Bridge};

	#[test]
	fn the_bridge_answers_the_mcp_handshake_and_forwards_offers() {
		let mut offers = Vec::new();
		let mut offer = |question: u64, reason: &str| {
			offers.push((question, reason.to_owned()));
			true
		};
		let mut approve = |_task: u64, _arguments: &serde_json::Value| json!({ "behavior": "deny", "message": "no" });
		let init = respond(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }), Bridge::Question(7), &mut offer, &mut approve).unwrap();
		assert_eq!(init["result"]["serverInfo"]["name"], "halo");
		let list = respond(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), Bridge::Question(7), &mut offer, &mut approve).unwrap();
		assert_eq!(list["result"]["tools"][0]["name"], "request_session");
		let call = respond(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "request_session", "arguments": { "reason": "Fix the failing test" } } }), Bridge::Question(7), &mut offer, &mut approve).unwrap();
		assert_eq!(call["result"]["isError"], false);
		assert!(respond(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), Bridge::Question(7), &mut offer, &mut approve).is_none());
		assert_eq!(respond(&json!({ "jsonrpc": "2.0", "id": 4, "method": "unknown" }), Bridge::Question(7), &mut offer, &mut approve).unwrap()["error"]["code"], -32601);
		assert_eq!(offers, [(7, "Fix the failing test".to_owned())]);
	}

	#[test]
	fn a_task_bridge_only_offers_the_approval_tool() {
		let mut offer = |_question: u64, _reason: &str| true;
		let mut asked = Vec::new();
		let mut approve = |task: u64, arguments: &serde_json::Value| {
			asked.push((task, arguments["tool_name"].clone()));
			json!({ "behavior": "allow", "updatedInput": arguments["input"] })
		};
		let list = respond(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), Bridge::Task(4), &mut offer, &mut approve).unwrap();
		assert_eq!(list["result"]["tools"][0]["name"], "approve");
		let call = respond(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "approve", "arguments": { "tool_name": "Bash", "input": { "command": "ls" } } } }), Bridge::Task(4), &mut offer, &mut approve).unwrap();
		let verdict: serde_json::Value = serde_json::from_str(call["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
		assert_eq!(verdict["behavior"], "allow");
		let refused = respond(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "request_session", "arguments": { "reason": "x" } } }), Bridge::Task(4), &mut offer, &mut approve).unwrap();
		assert!(refused.get("error").is_some());
		assert_eq!(asked, [(4, json!("Bash"))]);
	}
}