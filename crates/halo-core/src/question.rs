const MAX_LENGTH: usize = 240;

pub fn trailing_question(message: &str) -> Option<String> {
	let lines: Vec<&str> = message.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("```")).collect();
	for line in lines.iter().rev().take(3) {
		let cleaned = clean(line);
		if cleaned.ends_with('?') {
			return Some(last_sentence(&cleaned));
		}
	}
	None
}

pub fn ellipsis(text: &str, max: usize) -> String {
	let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if single.chars().count() <= max {
		return single;
	}
	let mut cut: String = single.chars().take(max.saturating_sub(1)).collect();
	while cut.ends_with(' ') {
		cut.pop();
	}
	cut.push('…');
	cut
}

fn clean(line: &str) -> String {
	let stripped = line.trim_start_matches(['#', '>', '-', '*', ' ']);
	let text: String = stripped.chars().filter(|character| !matches!(character, '*' | '`')).collect();
	text.trim_end_matches(['»', '"', '\u{a0}', ' ', ')']).to_string()
}

fn last_sentence(line: &str) -> String {
	let body = &line[..line.len() - 1];
	let start = body.rfind(['.', '!', ':', '?']).map(|index| index + 1).unwrap_or(0);
	let sentence = line[start..].trim();
	let chosen = if sentence.chars().count() < 12 { line.trim() } else { sentence };
	ellipsis(chosen, MAX_LENGTH)
}

#[cfg(test)]
mod tests {
	use super::{ellipsis, trailing_question};

	#[test]
	fn finds_question_at_the_end() {
		let message = "J'ai fini le refacto.\n\nOn garde le mode jeu caché ou une simple pastille ?";
		assert_eq!(trailing_question(message).as_deref(), Some("On garde le mode jeu caché ou une simple pastille ?"));
	}

	#[test]
	fn keeps_only_the_last_sentence() {
		let message = "Compilation verte. Tests verts. Je commite ?";
		assert_eq!(trailing_question(message).as_deref(), Some("Je commite ?"));
		assert_eq!(trailing_question("Tout passe. On y va ?").as_deref(), Some("Tout passe. On y va ?"));
		let longer = "Compilation verte et tests verts sur les trois modules. Est-ce que je pousse la branche maintenant ?";
		assert_eq!(trailing_question(longer).as_deref(), Some("Est-ce que je pousse la branche maintenant ?"));
	}

	#[test]
	fn ignores_markdown_and_trailing_options() {
		let message = "Deux options :\n\n**Laquelle préfères-tu ?**\n- A\n- B";
		assert_eq!(trailing_question(message).as_deref(), Some("Laquelle préfères-tu ?"));
	}

	#[test]
	fn no_question_when_statement() {
		assert_eq!(trailing_question("Terminé, tout est vert."), None);
		assert_eq!(trailing_question("Pourquoi ? Parce que le cache était froid.\nC'est corrigé."), None);
		assert_eq!(trailing_question(""), None);
	}

	#[test]
	fn ellipsis_cuts_on_characters() {
		assert_eq!(ellipsis("é".repeat(10).as_str(), 5), "éééé…");
		assert_eq!(ellipsis("a  b\n c", 10), "a b c");
	}
}