use crate::{MATH, Math, katex};

fn builtin(inline: bool, math: &str, level: usize) -> Vec<String> {
	let converted = katex::latex_to_typst(math.into()).unwrap().into_owned();
	if inline {
		return vec![format!("${}$", converted)];
	}

	let pad = crate::indent(level);
	let body_pad = crate::indent(level + 1);
	if converted.contains('\n') {
		let mut lines = vec![format!("{pad}$")];
		lines.extend(converted.lines().map(|line| {
			if line.is_empty() {
				String::new()
			} else {
				format!("{body_pad}{line}")
			}
		}));
		lines.push(format!("{pad}$"));
		lines
	} else {
		vec![format!("{pad}$ {converted} $")]
	}
}

fn mitex(inline: bool, math: &str, level: usize) -> Vec<String> {
	if inline {
		return vec![format!("#mi(`{}`)", math)];
	}

	let pad = crate::indent(level);
	let body_pad = crate::indent(level + 1);
	let mut lines = vec![format!("{pad}#mitex(`")];
	lines.extend(math.lines().map(|line| {
		if line.is_empty() {
			String::new()
		} else {
			format!("{body_pad}{line}")
		}
	}));
	lines.push(format!("{pad}`)"));
	lines
}

pub fn inline_latex_to_typst(math: &str) -> String {
	let lines = match MATH.get().unwrap() {
		Math::Builtin => builtin(true, math, 0),
		Math::Mitex => mitex(true, math, 0),
	};
	lines.join("\n")
}

pub fn block_latex_to_typst(math: &str, level: usize) -> Vec<String> {
	match MATH.get().unwrap() {
		Math::Builtin => builtin(false, math, level),
		Math::Mitex => mitex(false, math, level),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mitex_inline_wraps_content() {
		assert_eq!(mitex(true, "x + y", 0), vec!["#mi(`x + y`)"]);
	}

	#[test]
	fn mitex_block_wraps_content() {
		assert_eq!(mitex(false, "a\nb", 0), vec!["#mitex(`", "  a", "  b", "`)"]);
		assert_eq!(mitex(false, "x", 1), vec!["  #mitex(`", "    x", "  `)"]);
	}

	#[test]
	fn builtin_inline_wraps_content() {
		assert_eq!(builtin(true, "x", 0), vec!["$x$"]);
	}

	#[test]
	fn builtin_block_wraps_content() {
		assert_eq!(builtin(false, "x", 1), vec!["  $ x $"]);
	}
}
