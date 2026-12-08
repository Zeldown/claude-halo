use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shell {
	PowerShell,
	Cmd,
	Bash,
	Wsl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
	Windows(String),
	Wsl { distro: String, path: String },
}

pub fn quote(shell: Shell, argument: &str) -> Option<String> {
	match shell {
		Shell::PowerShell => Some(format!("'{}'", argument.replace('\'', "''"))),
		Shell::Bash | Shell::Wsl => Some(format!("'{}'", argument.replace('\'', "'\\''"))),
		Shell::Cmd => {
			if argument.contains(['"', '%', '^', '!', '\n', '\r']) {
				return None;
			}
			let plain = !argument.is_empty() && argument.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '/' | ':' | '\\'));
			Some(if plain { argument.to_owned() } else { format!("\"{argument}\"") })
		}
	}
}

pub fn place_of(folder: &str) -> Place {
	let normalized = folder.replace('/', "\\");
	for prefix in ["\\\\wsl.localhost\\", "\\\\wsl$\\"] {
		if normalized.len() > prefix.len() && normalized[..prefix.len()].eq_ignore_ascii_case(prefix) {
			let rest = &normalized[prefix.len()..];
			let (distro, path) = rest.split_once('\\').unwrap_or((rest, ""));
			let linux = format!("/{}", path.replace('\\', "/").trim_matches('/'));
			return Place::Wsl { distro: distro.to_owned(), path: linux };
		}
	}
	Place::Windows(folder.to_owned())
}

pub fn mount_path(windows: &str) -> Option<String> {
	drive_path(windows, "/mnt/")
}

pub fn git_bash_path(windows: &str) -> Option<String> {
	drive_path(windows, "/")
}

fn drive_path(windows: &str, root: &str) -> Option<String> {
	let bytes = windows.as_bytes();
	if bytes.len() < 2 || bytes[1] != b':' || !bytes[0].is_ascii_alphabetic() {
		return None;
	}
	let rest = windows[2..].replace('\\', "/");
	Some(format!("{root}{}{}", (bytes[0] as char).to_ascii_lowercase(), if rest.starts_with('/') { rest } else { format!("/{rest}") }).trim_end_matches('/').to_owned())
}

pub fn wsl_invocation(distro: &str, linux_folder: &str, claude_arguments: &[String]) -> Vec<String> {
	let mut arguments = vec!["wsl.exe".to_owned(), "-d".to_owned(), distro.to_owned(), "--cd".to_owned(), linux_folder.to_owned(), "--".to_owned(), "claude".to_owned()];
	arguments.extend(claude_arguments.iter().cloned());
	arguments
}

fn invocation(shell: Shell, program: &[String]) -> Option<String> {
	let joined = program.iter().map(|argument| quote(shell, argument)).collect::<Option<Vec<String>>>()?.join(" ");
	Some(if shell == Shell::PowerShell { format!("& {joined}") } else { joined })
}

pub fn command_line(shell: Shell, folder: &str, program: &[String]) -> Option<String> {
	let joined = invocation(shell, program)?;
	Some(match shell {
		Shell::PowerShell => format!("Set-Location -LiteralPath {}; {joined}", quote(shell, folder)?),
		Shell::Cmd => format!("cd /d {} && {joined}", quote(shell, folder)?),
		Shell::Bash => format!("cd {} && {joined}", quote(shell, &git_bash_path(folder).unwrap_or_else(|| folder.replace('\\', "/")))?),
		Shell::Wsl => format!("cd {} && {joined}", quote(shell, &mount_path(folder).unwrap_or_else(|| folder.replace('\\', "/")))?),
	})
}

pub fn resume_command(shell: Shell, folder: &str, claude_arguments: &[String]) -> Option<String> {
	match place_of(folder) {
		Place::Wsl { path, .. } if shell == Shell::Wsl => {
			let mut program = vec!["claude".to_owned()];
			program.extend(claude_arguments.iter().cloned());
			Some(format!("cd {} && {}", quote(shell, &path)?, invocation(shell, &program)?))
		}
		Place::Wsl { distro, path } => invocation(shell, &wsl_invocation(&distro, &path, claude_arguments)),
		Place::Windows(folder) => {
			let mut program = vec!["claude".to_owned()];
			program.extend(claude_arguments.iter().cloned());
			command_line(shell, &folder, &program)
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{command_line, mount_path, place_of, quote, resume_command, Place, Shell};

	fn args(list: &[&str]) -> Vec<String> {
		list.iter().map(|argument| (*argument).to_owned()).collect()
	}

	#[test]
	fn each_shell_quotes_its_own_way() {
		assert_eq!(quote(Shell::PowerShell, "C:\\it's mine").unwrap(), "'C:\\it''s mine'");
		assert_eq!(quote(Shell::Bash, "it's").unwrap(), "'it'\\''s'");
		assert_eq!(quote(Shell::Cmd, "--resume").unwrap(), "--resume");
		assert_eq!(quote(Shell::Cmd, "C:\\Mes projets\\été").unwrap(), "\"C:\\Mes projets\\été\"");
		assert!(quote(Shell::Cmd, "100%\"x").is_none());
	}

	#[test]
	fn resume_commands_are_ready_to_paste() {
		let claude = args(&["--resume", "9986c9e1-918a", "--fork-session", "--model", "opus"]);
		assert_eq!(resume_command(Shell::PowerShell, "C:\\Users\\dev\\Mes projets", &claude).unwrap(), "Set-Location -LiteralPath 'C:\\Users\\dev\\Mes projets'; & 'claude' '--resume' '9986c9e1-918a' '--fork-session' '--model' 'opus'");
		assert_eq!(resume_command(Shell::Cmd, "C:\\Users\\dev\\Mes projets", &claude).unwrap(), "cd /d \"C:\\Users\\dev\\Mes projets\" && claude --resume 9986c9e1-918a --fork-session --model opus");
		assert_eq!(resume_command(Shell::Bash, "C:\\Users\\dev\\Mes projets", &claude).unwrap(), "cd '/c/Users/dev/Mes projets' && 'claude' '--resume' '9986c9e1-918a' '--fork-session' '--model' 'opus'");
		assert_eq!(resume_command(Shell::Cmd, "\\\\wsl.localhost\\Ubuntu\\home\\dev\\app", &claude).unwrap(), "wsl.exe -d Ubuntu --cd /home/dev/app -- claude --resume 9986c9e1-918a --fork-session --model opus");
	}

	#[test]
	fn wsl_and_drive_paths_convert() {
		assert_eq!(place_of("\\\\wsl$\\Debian\\home\\dev"), Place::Wsl { distro: "Debian".to_owned(), path: "/home/dev".to_owned() });
		assert_eq!(place_of("//wsl.localhost/Ubuntu/"), Place::Wsl { distro: "Ubuntu".to_owned(), path: "/".to_owned() });
		assert_eq!(place_of("C:\\repo"), Place::Windows("C:\\repo".to_owned()));
		assert_eq!(mount_path("D:\\Work\\été").unwrap(), "/mnt/d/Work/été");
		assert_eq!(mount_path("\\\\server\\share"), None);
		assert_eq!(command_line(Shell::PowerShell, "C:\\a", &args(&["C:\\Program Files\\x.exe", "-v"])).unwrap(), "Set-Location -LiteralPath 'C:\\a'; & 'C:\\Program Files\\x.exe' '-v'");
	}
}