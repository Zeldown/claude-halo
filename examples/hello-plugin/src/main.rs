use std::io::{self, BufRead, Write};

use serde_json::{json, Value};

fn send(message: Value) {
	let mut stdout = io::stdout().lock();
	let _ = writeln!(stdout, "{message}");
	let _ = stdout.flush();
}

fn item(count: u64) -> Value {
	json!({
		"id": "hello",
		"template": "status",
		"urgency": "working",
		"icon": "dot",
		"tone": "accent",
		"title": { "key": "hello.title" },
		"meta": { "key": "hello.count", "params": { "count": count } },
		"actions": [{ "id": "wave", "label": { "key": "hello.wave" }, "style": "primary" }]
	})
}

fn main() {
	let mut count = 0;
	for line in io::stdin().lock().lines().map_while(Result::ok) {
		let Ok(message) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		let method = message.get("method").and_then(Value::as_str).unwrap_or("");
		let id = message.get("id").cloned();
		match method {
			"initialize" | "ping" => {
				if let Some(id) = id {
					send(json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
				}
				if method == "initialize" {
					send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
				}
			}
			"action.invoke" if message.pointer("/params/actionId").and_then(Value::as_str) == Some("wave") => {
				count += 1;
				send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
				send(json!({ "jsonrpc": "2.0", "method": "notify", "params": { "title": { "key": "hello.waved" }, "icon": "check", "tone": "success" } }));
				send(json!({ "jsonrpc": "2.0", "id": count, "method": "host.store.set", "params": { "key": "count", "value": count } }));
			}
			"shutdown" => break,
			_ => {}
		}
	}
}