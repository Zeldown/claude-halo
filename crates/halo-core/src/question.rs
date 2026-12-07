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

#[cfg(test)]
mod tests {
	use super::ellipsis;

	#[test]
	fn ellipsis_cuts_on_characters() {
		assert_eq!(ellipsis("é".repeat(10).as_str(), 5), "éééé…");
		assert_eq!(ellipsis("a  b
 c", 10), "a b c");
	}
}