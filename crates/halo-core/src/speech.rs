#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
	French,
	English,
}

const FRENCH: [&str; 24] = ["le", "la", "les", "des", "une", "est", "et", "pour", "dans", "que", "qui", "pas", "sur", "avec", "ce", "cette", "il", "elle", "nous", "vous", "du", "au", "sont", "mais"];
const ENGLISH: [&str; 24] = ["the", "and", "is", "are", "to", "of", "in", "for", "with", "that", "this", "it", "on", "be", "you", "we", "not", "can", "will", "from", "as", "an", "by", "or"];

pub fn language(text: &str) -> Lang {
	let words: Vec<String> = text.split(|character: char| !character.is_alphabetic()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect();
	let french = words.iter().filter(|word| FRENCH.contains(&word.as_str())).count() + text.chars().filter(|character| "éèêàçùôî".contains(*character)).count();
	let english = words.iter().filter(|word| ENGLISH.contains(&word.as_str())).count();
	if english > french {
		Lang::English
	} else {
		Lang::French
	}
}

fn inline(line: &str) -> String {
	let mut text = String::new();
	let mut rest = line;
	while let Some(open) = rest.find('[') {
		let Some(close) = rest[open..].find("](").map(|index| open + index) else {
			break;
		};
		let Some(end) = rest[close..].find(')').map(|index| close + index) else {
			break;
		};
		text.push_str(&rest[..open]);
		text.push_str(&rest[open + 1..close]);
		rest = &rest[end + 1..];
	}
	text.push_str(rest);
	text.replace(['`', '*', '_'], "").replace("  ", " ")
}

pub fn segments(markdown: &str) -> Vec<(Lang, String)> {
	let mut paragraphs: Vec<String> = Vec::new();
	let mut current = String::new();
	let mut in_code = false;
	for line in markdown.lines() {
		let trimmed = line.trim();
		if trimmed.starts_with("```") {
			if !in_code {
				if !current.trim().is_empty() {
					paragraphs.push(std::mem::take(&mut current));
				}
				paragraphs.push("\u{0}code".to_owned());
			}
			in_code = !in_code;
			continue;
		}
		if in_code {
			continue;
		}
		if trimmed.is_empty() || trimmed.starts_with('|') {
			if !current.trim().is_empty() {
				paragraphs.push(std::mem::take(&mut current));
			}
			continue;
		}
		let cleaned = trimmed.trim_start_matches(['#', '>', '-', '*', '+']).trim_start();
		let cleaned = cleaned.split_once(". ").filter(|(number, _)| number.chars().all(|character| character.is_ascii_digit()) && !number.is_empty()).map(|(_, rest)| rest).unwrap_or(cleaned);
		if !current.is_empty() {
			current.push(if current.ends_with(['.', ':', '!', '?']) { ' ' } else { '.' });
			if !current.ends_with(' ') {
				current.push(' ');
			}
		}
		current.push_str(&inline(cleaned));
	}
	if !current.trim().is_empty() {
		paragraphs.push(current);
	}
	let mut result = Vec::new();
	let mut last = Lang::French;
	for paragraph in paragraphs {
		if paragraph == "\u{0}code" {
			result.push((last, if last == Lang::French { "Bloc de code.".to_owned() } else { "Code block.".to_owned() }));
			continue;
		}
		last = language(&paragraph);
		let mut sentence = String::new();
		for character in paragraph.chars() {
			sentence.push(character);
			if matches!(character, '.' | '!' | '?' | ':') && sentence.trim().len() > 1 {
				result.push((last, sentence.trim().to_owned()));
				sentence.clear();
			}
		}
		if !sentence.trim().is_empty() {
			result.push((last, format!("{}.", sentence.trim())));
		}
	}
	result
}

pub fn seconds(segments: &[(Lang, String)]) -> u64 {
	(segments.iter().map(|(_, text)| text.chars().count()).sum::<usize>() / 15) as u64
}

#[cfg(test)]
mod tests {
	use super::{language, seconds, segments, Lang};

	#[test]
	fn the_language_follows_each_paragraph() {
		assert_eq!(language("Le test échoue depuis ce matin et la CI est rouge."), Lang::French);
		assert_eq!(language("The build fails on the Windows runner because of the cache."), Lang::English);
	}

	#[test]
	fn markdown_becomes_sentences_with_code_announced() {
		let parts = segments("# Résultat\n\nLe test passe maintenant. Il manquait la migration.\n\n```rust\nfn main() {}\n```\n\nThen run `cargo test` and check the [report](https://example.com).");
		let texts: Vec<&str> = parts.iter().map(|(_, text)| text.as_str()).collect();
		assert_eq!(texts, ["Résultat.", "Le test passe maintenant.", "Il manquait la migration.", "Bloc de code.", "Then run cargo test and check the report."]);
		assert_eq!(parts[4].0, Lang::English);
		assert!(seconds(&parts) >= 5);
	}
}