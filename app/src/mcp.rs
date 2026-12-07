use std::io::{self, BufRead, Write};

use halo_core::wire::{self, EnvelopeKind};
use serde_json::{json, Value};

pub const SERVER: &str = "halo";
pub const REQUEST_SESSION: &str = "mcp__halo__request_session";

fn tools() -> Value {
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

pub fn respond(request: &Value, question: u64, offer: &mut dyn FnMut(u64, &str) -> bool) -> Option<Value> {
	let id = request.get("id")?.clone();
	let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
	let result = match method {
		"initialize" => json!({
			"protocolVersion": request.pointer("/params/protocolVersion").cloned().unwrap_or_else(|| json!("2025-06-18")),
			"capabilities": { "tools": {} },
			"serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") }
		}),
		"tools/list" => json!({ "tools": tools() }),
		"tools/call" if request.pointer("/params/name").and_then(Value::as_str) == Some("request_session") => {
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

pub fn serve(question: u64) -> i32 {
	let stdin = io::stdin();
	let mut stdout = io::stdout();
	let mut offer = |question: u64, reason: &str| -> bool {
		let envelope = wire::Envelope {
			v: wire::PROTOCOL_VERSION,
			kind: EnvelopeKind::Control,
			at: halo_core::time::now_ms(),
			config_dir: String::new(),
			claude_pid: None,
			wait: false,
			payload: json!({ "promote": { "question": question, "reason": reason } }),
		};
		wire::deliver(&wire::pipe_name(), &envelope).is_ok()
	};
	for line in stdin.lock().lines().map_while(Result::ok) {
		let Ok(request) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		if let Some(response) = respond(&request, question, &mut offer) {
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

	use super::respond;

	#[test]
	fn the_bridge_answers_the_mcp_handshake_and_forwards_offers() {
		let mut offers = Vec::new();
		let mut offer = |question: u64, reason: &str| {
			offers.push((question, reason.to_owned()));
			true
		};
		let init = respond(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }), 7, &mut offer).unwrap();
		assert_eq!(init["result"]["serverInfo"]["name"], "halo");
		let list = respond(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), 7, &mut offer).unwrap();
		assert_eq!(list["result"]["tools"][0]["name"], "request_session");
		let call = respond(&json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "request_session", "arguments": { "reason": "Fix the failing test" } } }), 7, &mut offer).unwrap();
		assert_eq!(call["result"]["isError"], false);
		assert!(respond(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), 7, &mut offer).is_none());
		assert_eq!(respond(&json!({ "jsonrpc": "2.0", "id": 4, "method": "unknown" }), 7, &mut offer).unwrap()["error"]["code"], -32601);
		assert_eq!(offers, [(7, "Fix the failing test".to_owned())]);
	}
}