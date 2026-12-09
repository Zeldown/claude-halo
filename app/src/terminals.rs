use std::path::{Path, PathBuf};

use halo_core::terminal::{command_line, mount_path, place_of, resume_command, wsl_invocation, Place, Shell};
use serde::Serialize;
#[cfg(windows)]
use serde_json::Value;

use crate::launcher;
use crate::locale;
use crate::platform;

#[cfg(windows)]
const TITLE: &str = "Claude Code";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
	pub id: String,
	pub name: String,
	pub shell: Shell,
	#[serde(skip)]
	program: PathBuf,
	#[serde(skip)]
	profile: Option<String>,
}

#[cfg(windows)]
fn env_path(name: &str) -> Option<PathBuf> {
	std::env::var(name).ok().filter(|value| !value.is_empty()).map(PathBuf::from)
}

#[cfg(windows)]
fn existing(candidates: &[Option<PathBuf>]) -> Option<PathBuf> {
	candidates.iter().flatten().find(|path| path.is_file()).cloned()
}

#[cfg(windows)]
fn strip_comments(text: &str) -> String {
	let mut output = String::with_capacity(text.len());
	let mut in_string = false;
	let mut escaped = false;
	let mut characters = text.chars().peekable();
	while let Some(character) = characters.next() {
		if in_string {
			output.push(character);
			if escaped {
				escaped = false;
			} else if character == '\\' {
				escaped = true;
			} else if character == '"' {
				in_string = false;
			}
			continue;
		}
		match (character, characters.peek()) {
			('"', _) => {
				in_string = true;
				output.push(character);
			}
			('/', Some('/')) => {
				for next in characters.by_ref() {
					if next == '\n' {
						output.push('\n');
						break;
					}
				}
			}
			('/', Some('*')) => {
				characters.next();
				let mut previous = ' ';
				for next in characters.by_ref() {
					if previous == '*' && next == '/' {
						break;
					}
					previous = next;
				}
			}
			_ => output.push(character),
		}
	}
	output
}

#[cfg(windows)]
pub fn profile_shell(profile: &Value) -> Option<Shell> {
	let source = profile.get("source").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase();
	let command = profile.get("commandline").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase();
	let name = profile.get("name").and_then(Value::as_str).unwrap_or_default().to_ascii_lowercase();
	if source.contains("wsl") || command.contains("wsl") {
		Some(Shell::Wsl)
	} else if command.contains("bash") || name.contains("bash") {
		Some(Shell::Bash)
	} else if source.contains("powershell") || command.contains("pwsh") || command.contains("powershell") {
		Some(Shell::PowerShell)
	} else if command.contains("cmd.exe") || name == "command prompt" || name == "invite de commandes" {
		Some(Shell::Cmd)
	} else {
		None
	}
}

#[cfg(windows)]
pub fn terminal_profiles(settings: &str) -> Vec<(String, Shell)> {
	let Ok(parsed) = serde_json::from_str::<Value>(&strip_comments(settings)) else {
		return Vec::new();
	};
	let list = parsed.pointer("/profiles/list").or_else(|| parsed.get("profiles")).and_then(Value::as_array).cloned().unwrap_or_default();
	list.iter()
		.filter(|profile| profile.get("hidden").and_then(Value::as_bool) != Some(true))
		.filter_map(|profile| Some((profile.get("name")?.as_str()?.to_owned(), profile_shell(profile)?)))
		.collect()
}

#[cfg(windows)]
pub fn detect() -> Vec<TerminalInfo> {
	let mut terminals = Vec::new();
	let local = env_path("LOCALAPPDATA");
	let system = env_path("SystemRoot").unwrap_or_else(|| PathBuf::from("C:\\Windows")).join("System32");
	let programs = env_path("ProgramFiles").unwrap_or_else(|| PathBuf::from("C:\\Program Files"));
	if let Some(windows_terminal) = existing(&[local.as_ref().map(|local| local.join("Microsoft").join("WindowsApps").join("wt.exe"))]) {
		terminals.push(TerminalInfo { id: "wt".to_owned(), name: "Windows Terminal".to_owned(), shell: Shell::PowerShell, program: windows_terminal.clone(), profile: None });
		let settings = local.as_ref().map(|local| local.join("Packages").join("Microsoft.WindowsTerminal_8wekyb3d8bbwe").join("LocalState").join("settings.json"));
		if let Some(text) = settings.and_then(|path| std::fs::read_to_string(path).ok()) {
			for (name, shell) in terminal_profiles(&text) {
				terminals.push(TerminalInfo { id: format!("wt:{name}"), name: format!("Windows Terminal · {name}"), shell, program: windows_terminal.clone(), profile: Some(name) });
			}
		}
	}
	let candidates: [(&str, &str, Shell, Option<PathBuf>); 6] = [
		("pwsh", "PowerShell 7", Shell::PowerShell, Some(programs.join("PowerShell").join("7").join("pwsh.exe"))),
		("powershell", "Windows PowerShell", Shell::PowerShell, Some(system.join("WindowsPowerShell").join("v1.0").join("powershell.exe"))),
		("cmd", "cmd", Shell::Cmd, Some(system.join("cmd.exe"))),
		("gitbash", "Git Bash", Shell::Bash, Some(programs.join("Git").join("bin").join("bash.exe"))),
		("alacritty", "Alacritty", Shell::PowerShell, Some(programs.join("Alacritty").join("alacritty.exe"))),
		("wezterm", "WezTerm", Shell::PowerShell, Some(programs.join("WezTerm").join("wezterm-gui.exe"))),
	];
	for (id, name, shell, path) in candidates {
		if let Some(program) = existing(&[path]) {
			terminals.push(TerminalInfo { id: id.to_owned(), name: name.to_owned(), shell, program, profile: None });
		}
	}
	terminals
}

#[cfg(target_os = "macos")]
pub fn detect() -> Vec<TerminalInfo> {
	let home = halo_core::wire::home_dir();
	let candidates = [
		("terminal", "Terminal", PathBuf::from("/System/Applications/Utilities/Terminal.app")),
		("iterm", "iTerm", PathBuf::from("/Applications/iTerm.app")),
		("wezterm", "WezTerm", PathBuf::from("/Applications/WezTerm.app/Contents/MacOS/wezterm")),
		("alacritty", "Alacritty", PathBuf::from("/Applications/Alacritty.app/Contents/MacOS/alacritty")),
	];
	candidates
		.into_iter()
		.filter_map(|(id, name, path)| {
			let user = home.join(path.strip_prefix("/").unwrap_or(&path));
			let program = [path, user].into_iter().find(|candidate| candidate.exists())?;
			Some(TerminalInfo { id: id.to_owned(), name: name.to_owned(), shell: Shell::Bash, program, profile: None })
		})
		.collect()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn detect() -> Vec<TerminalInfo> {
	Vec::new()
}

pub fn chosen(terminals: &[TerminalInfo], wanted: &str) -> Option<TerminalInfo> {
	terminals.iter().find(|terminal| terminal.id == wanted).or_else(|| terminals.first()).cloned()
}

fn claude_program(folder: &str, claude_arguments: &[String]) -> Option<(Vec<String>, String)> {
	match place_of(folder) {
		Place::Wsl { distro, path } => Some((wsl_invocation(&distro, &path, claude_arguments), halo_core::wire::home_dir().display().to_string())),
		Place::Windows(folder) => match launcher::claude_path() {
			Some(claude) => {
				let mut program = vec![claude.display().to_string()];
				program.extend(claude_arguments.iter().cloned());
				Some((program, folder))
			}
			None => {
				let distro = locale::settings().wsl.first().map(|install| install.distro.clone())?;
				Some((wsl_invocation(&distro, &mount_path(&folder)?, claude_arguments), folder))
			}
		},
	}
}

pub fn copy_command(terminal: Option<&TerminalInfo>, folder: &str, claude_arguments: &[String]) -> Option<String> {
	resume_command(terminal.map_or(if cfg!(windows) { Shell::PowerShell } else { Shell::Bash }, |terminal| terminal.shell), folder, claude_arguments)
}

#[cfg(not(windows))]
fn launch(terminal: &TerminalInfo, folder: &str, claude_arguments: &[String]) -> bool {
	let Some((program, directory)) = claude_program(folder, claude_arguments) else {
		return false;
	};
	if !Path::new(&directory).is_dir() || !terminal.program.exists() {
		return false;
	}
	let mut command = platform::window_command(&terminal.program);
	match terminal.id.as_str() {
		"terminal" | "iterm" => {
			let Some(line) = command_line(Shell::Bash, &directory, &program) else {
				return false;
			};
			let script = halo_core::wire::data_dir().join("terminal").join(format!("claude-{}.command", halo_core::time::now_ms()));
			let written = script.parent().is_some_and(|parent| std::fs::create_dir_all(parent).is_ok()) && std::fs::write(&script, format!("#!/bin/zsh -l\nrm -f \"$0\"\n{line}\n")).is_ok();
			if !written || std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).is_err() {
				return false;
			}
			command = platform::window_command("/usr/bin/open");
			command.arg("-a").arg(&terminal.program).arg(&script);
		}
		"alacritty" => {
			command.arg("--working-directory").arg(&directory).arg("-e").args(&program);
		}
		"wezterm" => {
			command.args(["start", "--cwd"]).arg(&directory).arg("--").args(&program);
		}
		_ => return false,
	}
	command.current_dir(&directory).spawn().is_ok()
}

#[cfg(windows)]
fn launch(terminal: &TerminalInfo, folder: &str, claude_arguments: &[String]) -> bool {
	use std::os::windows::process::CommandExt;
	const NEW_CONSOLE: u32 = 0x0000_0010;
	let Some((program, directory)) = claude_program(folder, claude_arguments) else {
		return false;
	};
	if !Path::new(&directory).is_dir() || !terminal.program.is_file() {
		return false;
	}
	let mut command = platform::window_command(&terminal.program);
	match terminal.id.as_str() {
		id if id == "wt" || id.starts_with("wt:") => {
			command.args(["-w", "0", "nt", "--title", TITLE, "-d"]).arg(&directory);
			if let Some(profile) = &terminal.profile {
				command.arg("-p").arg(profile);
			}
			command.args(&program);
		}
		"pwsh" | "powershell" => {
			let Some(line) = command_line(Shell::PowerShell, &directory, &program) else {
				return false;
			};
			command.args(["-NoExit", "-Command", &line]).creation_flags(NEW_CONSOLE);
		}
		"cmd" => {
			let Some(line) = command_line(Shell::Cmd, &directory, &program) else {
				return false;
			};
			command.arg("/k").raw_arg(line).creation_flags(NEW_CONSOLE);
		}
		"gitbash" => {
			let Some(line) = command_line(Shell::Bash, &directory, &program) else {
				return false;
			};
			command.args(["--login", "-i", "-c", &format!("{line}; exec bash")]).creation_flags(NEW_CONSOLE);
		}
		"alacritty" => {
			command.arg("--working-directory").arg(&directory).arg("-e").args(&program);
		}
		"wezterm" => {
			command.args(["start", "--cwd"]).arg(&directory).arg("--").args(&program);
		}
		_ => return false,
	}
	command.current_dir(&directory).spawn().is_ok()
}

pub fn open(wanted: &str, folder: &str, claude_arguments: &[String]) -> bool {
	let terminals = detect();
	let first = chosen(&terminals, wanted);
	first.iter().chain(terminals.iter().filter(|terminal| Some(terminal.id.as_str()) != first.as_ref().map(|first| first.id.as_str()) && ["wt", "cmd", "terminal"].contains(&terminal.id.as_str()))).any(|terminal| launch(terminal, folder, claude_arguments))
}

#[cfg(all(test, windows))]
mod tests {
	use halo_core::terminal::Shell;

	use super::{strip_comments, terminal_profiles};

	#[test]
	fn windows_terminal_profiles_are_read_with_their_shell() {
		let settings = r#"{
			// user settings
			"profiles": { "list": [
				{ "name": "PowerShell", "source": "Windows.Terminal.PowershellCore" },
				{ "name": "Command Prompt", "commandline": "%SystemRoot%\\System32\\cmd.exe" },
				{ "name": "Ubuntu", "source": "Windows.Terminal.Wsl" },
				{ "name": "Git Bash", "commandline": "C:/Program Files/Git/bin/bash.exe -li" },
				{ "name": "Azure Cloud Shell", "source": "Windows.Terminal.Azure", "hidden": true },
				{ "name": "Unknown thing", "commandline": "something.exe" }
			] } /* trailing */
		}"#;
		assert_eq!(terminal_profiles(settings), [("PowerShell".to_owned(), Shell::PowerShell), ("Command Prompt".to_owned(), Shell::Cmd), ("Ubuntu".to_owned(), Shell::Wsl), ("Git Bash".to_owned(), Shell::Bash)]);
		assert_eq!(strip_comments("{\"a\": \"// not a comment\"} // yes"), "{\"a\": \"// not a comment\"} ");
	}
}