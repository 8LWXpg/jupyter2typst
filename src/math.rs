use crate::{MATH, Math, katex};

fn convert_builtin(math: &str) -> String {
	katex::latex_to_typst(math.into()).unwrap().into_owned()
}

fn inline_latex_to_typst_with(backend: &Math, math: &str) -> String {
	match backend {
		Math::Builtin => format!("${}$", convert_builtin(math)),
		Math::Mitex => format!("#mi(`{}`)", math),
	}
}

pub fn inline_latex_to_typst(math: &str) -> String {
	inline_latex_to_typst_with(MATH.get().unwrap(), math)
}

fn block_latex_to_typst_with(backend: &Math, math: &str, level: usize) -> Vec<String> {
	let pad = crate::indent(level);
	let body_pad = crate::indent(level + 1);
	match backend {
		Math::Builtin => {
			let converted = convert_builtin(math);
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
		Math::Mitex => {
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
	}
}

pub fn block_latex_to_typst(math: &str, level: usize) -> Vec<String> {
	block_latex_to_typst_with(MATH.get().unwrap(), math, level)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mitex_inline_wraps_content() {
		assert_eq!(inline_latex_to_typst_with(&Math::Mitex, "x + y"), "#mi(`x + y`)");
	}

	#[test]
	fn mitex_block_wraps_content() {
		assert_eq!(
			block_latex_to_typst_with(&Math::Mitex, "a\nb", 0),
			vec!["#mitex(`", "  a", "  b", "`)"]
		);
		assert_eq!(
			block_latex_to_typst_with(&Math::Mitex, "x", 1),
			vec!["  #mitex(`", "    x", "  `)"]
		);
	}
}
