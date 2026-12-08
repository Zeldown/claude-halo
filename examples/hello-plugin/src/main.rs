use std::io::{self, BufRead, Write};

use serde_json::{json, Value};

const GREETINGS: [(&str, &str); 8] = [("hello", "English"), ("bonjour", "Français"), ("hola", "Español"), ("ciao", "Italiano"), ("hallo", "Deutsch"), ("olá", "Português"), ("konnichiwa", "日本語"), ("namaste", "हिन्दी")];
const NAMES: [&str; 4] = ["Ada", "Grace", "Linus", "Margaret"];

fn send(message: Value) {
	let mut stdout = io::stdout().lock();
	let _ = writeln!(stdout, "{message}");
	let _ = stdout.flush();
}

fn reply(id: Option<Value>, result: Value) {
	if let Some(id) = id {
		send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
	}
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

fn commands() -> Value {
	json!({ "commands": [{ "id": "greet", "params": [{ "name": "name", "title": { "key": "param.name" }, "placeholder": { "key": "param.namePlaceholder" }, "required": true, "complete": true }] }] })
}

fn languages() -> Value {
	let rows: Vec<Value> = GREETINGS.iter().map(|(word, language)| json!({ "id": word, "cells": { "word": word, "language": language } })).collect();
	json!({
		"view": {
			"columns": [{ "id": "word", "title": { "key": "view.word" } }, { "id": "language", "title": { "key": "view.language" }, "width": 2 }],
			"rows": rows,
			"actions": [{ "id": "say", "title": { "key": "view.say" }, "risk": "read", "row": true }]
		}
	})
}

fn text(message: &Value, pointer: &str) -> String {
	message.pointer(pointer).and_then(Value::as_str).unwrap_or("").to_owned()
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
			"initialize" => {
				reply(id, json!({}));
				send(json!({ "jsonrpc": "2.0", "method": "commands.set", "params": commands() }));
				send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
			}
			"ping" => reply(id, json!({})),
			"command.complete" => {
				let typed = text(&message, "/params/value").to_lowercase();
				let suggestions: Vec<Value> = NAMES.iter().filter(|name| name.to_lowercase().starts_with(&typed)).map(|name| json!({ "value": name, "title": name })).collect();
				reply(id, json!({ "suggestions": suggestions }));
			}
			"command.preview" => {
				let preview = match text(&message, "/params/commandId").as_str() {
					"forget" => json!({ "summary": { "key": "preview.forget", "params": { "count": count } }, "confirm": "forget" }),
					_ => json!({ "summary": { "key": "preview.greet", "params": { "name": text(&message, "/params/params/name") } } }),
				};
				reply(id, preview);
			}
			"command.invoke" => {
				let notice = match text(&message, "/params/commandId").as_str() {
					"greet" => {
						count += 1;
						json!({ "title": { "key": "hello.greeted", "params": { "name": text(&message, "/params/params/name") } }, "icon": "check", "tone": "success" })
					}
					"forget" => {
						count = 0;
						json!({ "title": { "key": "hello.forgotten" }, "icon": "check", "tone": "success" })
					}
					_ => json!({ "title": { "key": "hello.count", "params": { "count": count } }, "icon": "dot" }),
				};
				send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
				send(json!({ "jsonrpc": "2.0", "method": "notify", "params": notice }));
			}
			"source.query" => {
				let query = text(&message, "/params/query").to_lowercase();
				let limit = message.pointer("/params/limit").and_then(Value::as_u64).unwrap_or(3) as usize;
				let results: Vec<Value> = GREETINGS.iter().filter(|(word, language)| word.contains(&query) || language.to_lowercase().contains(&query)).take(limit).map(|(word, language)| json!({ "id": word, "title": word, "meta": language, "icon": "chat" })).collect();
				reply(id, json!({ "results": results }));
			}
			"source.open" => send(json!({ "jsonrpc": "2.0", "method": "notify", "params": { "title": text(&message, "/params/resultId"), "icon": "chat" } })),
			"action.invoke" if message.pointer("/params/actionId").and_then(Value::as_str) == Some("wave") => {
				count += 1;
				send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
				send(json!({ "jsonrpc": "2.0", "method": "notify", "params": { "title": { "key": "hello.waved" }, "icon": "check", "tone": "success" } }));
				send(json!({ "jsonrpc": "2.0", "id": count, "method": "host.store.set", "params": { "key": "count", "value": count } }));
			}
			"tools.call" if text(&message, "/params/tool") == "translate" => {
				let wanted = text(&message, "/params/input/language").to_lowercase();
				let found = GREETINGS.iter().find(|(_, language)| language.to_lowercase() == wanted);
				let answer = found.map_or_else(|| format!("No greeting known for {wanted}."), |(word, language)| format!("In {language}: {word}"));
				reply(id, json!({ "content": [{ "type": "text", "text": answer }], "isError": found.is_none() }));
			}
			"tools.call" if text(&message, "/params/tool") == "wave" => {
				count += 1;
				send(json!({ "jsonrpc": "2.0", "method": "items.set", "params": { "items": [item(count)] } }));
				reply(id, json!({ "content": [{ "type": "text", "text": format!("Waved. {count} waves so far.") }] }));
			}
			"view.open" => reply(id, languages()),
			"view.action" => {
				let word = text(&message, "/params/rowId");
				send(json!({ "jsonrpc": "2.0", "method": "view.update", "params": { "viewId": "languages", "patch": { "status": { "text": { "key": "view.said", "params": { "word": word } }, "icon": "check", "tone": "success" } } } }));
			}
			"shutdown" => break,
			_ => {}
		}
	}
}