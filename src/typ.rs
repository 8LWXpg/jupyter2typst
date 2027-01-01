use std::path::Path;

pub fn path(p: &Path) -> String {
	p.to_string_lossy().replace('\\', "/")
}

pub fn escape_string(s: &str) -> String {
	const ESCAPE: &[char] = &['\\', '"'];

	// Assume worst case
	let mut result = String::with_capacity(s.len() * 2);
	for c in s.chars() {
		if ESCAPE.contains(&c) {
			result.push('\\');
		}
		result.push(c);
	}
	result
}

pub fn is_word(c: Option<char>) -> bool {
	// Typst lets * and _ work next to CJK characters
	c.is_some_and(|c| {
		c.is_alphanumeric()
			&& !matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}')
	})
}

/// Escape Typst markup in content text.
///
/// - `prev`: character before `s`, used for word-boundary escaping
/// - `next`: character after `s`, used for word-boundary escaping
/// - `at_line_start`: whether `s` has no preceding character on its line
pub(crate) fn escape_content_inner(s: &str, prev: Option<char>, next: Option<char>, at_line_start: bool) -> String {
	let chars: Vec<char> = s.chars().collect();
	let mut result = String::with_capacity(s.len() * 2);
	let mut leading_digits = 0usize;

	for (i, &c) in chars.iter().enumerate() {
		let prev_c = if i == 0 { prev } else { Some(chars[i - 1]) };
		let next_c = chars.get(i + 1).copied().or(next);
		let line_start = prev_c.map_or(at_line_start, |p| p == '\n');

		let escape = match c {
			'.' if leading_digits > 0 => true,
			'\\' | '`' | '$' | '#' | '<' | '@' | '~' | '[' | ']' => true,
			'*' | '_' => !(is_word(prev_c) && is_word(next_c)),
			'-' => line_start || matches!(next_c, Some('-' | '?')),
			'+' | '=' => line_start,
			'/' => line_start || matches!(next_c, Some('/' | '*')),
			_ => false,
		};

		if escape {
			result.push('\\');
		}
		result.push(c);

		if c == '\n' {
			leading_digits = 0;
		} else if line_start {
			leading_digits = usize::from(c.is_ascii_digit());
		} else if leading_digits > 0 {
			leading_digits = if c.is_ascii_digit() { leading_digits + 1 } else { 0 };
		}
	}
	result
}

pub fn escape_content(s: &str) -> String {
	escape_content_inner(s, None, None, true)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn escapes_only_ambiguous_markup() {
		assert_eq!(escape_content("snake_case"), "snake_case");
		assert_eq!(escape_content("a - b"), "a - b");
		assert_eq!(escape_content("- item"), r"\- item");
		assert_eq!(escape_content("1. item"), r"1\. item");
		assert_eq!(escape_content("a//b"), r"a\//b");
		assert_eq!(escape_content("[a]"), r"\[a\]");
		assert_eq!(escape_content(r#""quoted""#), r#""quoted""#);
	}
}
