#![cfg_attr(windows, windows_subsystem = "windows")]

mod ask;
mod cli;
mod console;
mod engine;
mod gui;
mod images;
mod launcher;
mod manage;
mod mcp;
mod locale;
mod native;
mod platform;
mod preferences;
mod models;
mod read;
mod remote;
mod voice;
mod package;
mod plugins;
mod registry;
mod sandbox;
mod secrets;
mod terminals;
mod tray;
mod updates;
mod welcome;

use std::path::PathBuf;

fn main() {
	let arguments: Vec<String> = std::env::args().skip(1).collect();
	let flag = |name: &str| arguments.iter().any(|argument| argument == name);
	let value = |name: &str| arguments.iter().position(|argument| argument == name).and_then(|index| arguments.get(index + 1)).map(PathBuf::from);
	let text = |name: &str| arguments.iter().position(|argument| argument == name).and_then(|index| arguments.get(index + 1)).cloned();
	if let (Some(distro), Some(config)) = (text("--wsl"), text("--config")) {
		cli::set_wsl_origin(&distro, &config);
	}
	let code = match arguments.first().map(String::as_str) {
		Some("hook") => cli::hook(flag("--wait")),
		Some("tap") => cli::tap(),
		Some("pin") => cli::toggle_pin(),
		Some("bar") => cli::toggle_bar(),
		Some("ping") => cli::ping(),
		Some("console-send") => console::run(&arguments[1..]),
		Some("mcp") => {
			let number = |name: &str| value(name).and_then(|number| number.to_str().and_then(|text| text.parse().ok()));
			mcp::serve(number("--task").map(mcp::Bridge::Task).unwrap_or_else(|| mcp::Bridge::Question(number("--question").unwrap_or(0))))
		}
		Some(command @ ("install" | "uninstall")) => {
			platform::attach_parent_console();
			let target = cli::Target { settings: value("--settings"), answers: flag("--answers") || locale::settings().answers, wsl: if value("--settings").is_some() { Vec::new() } else { locale::settings().wsl } };
			cli::install(command == "install", flag("--dry-run"), value("--exe"), &target)
		}
		Some("replay") => {
			platform::attach_parent_console();
			match arguments.get(1) {
				Some(path) => cli::replay(&PathBuf::from(path)),
				None => 2,
			}
		}
		Some("setup") => {
			platform::attach_parent_console();
			cli::setup(flag("--dry-run"), !flag("--no-startup"))
		}
		Some("teardown") => {
			platform::attach_parent_console();
			cli::teardown(flag("--dry-run"), flag("--keep-data"))
		}
		Some("plugin") => {
			platform::attach_parent_console();
			cli::plugin(&arguments[1..])
		}
		Some("restore") => cli::restore(),
		Some("collect") => {
			platform::attach_parent_console();
			cli::collect()
		}
		None => gui::run(false, false),
		Some("welcome") => gui::run(false, true),
		Some("demo") => gui::run(true, false),
		_ => {
			platform::attach_parent_console();
			locale::warn("cli.usage", &[]);
			2
		}
	};
	std::process::exit(code);
}