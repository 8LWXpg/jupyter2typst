use std::borrow::Cow;
use std::iter::Peekable;
use std::str::Chars;

use itertools::Itertools;
use regex::Regex;
use thiserror::Error;

use crate::typ;

const BINARY_OPERATORS: &[char] = &['_', '^'];

#[derive(Debug, Error)]
pub enum ScannerError {
	#[error("Unexpected end of input while parsing {context}")]
	UnexpectedEof { context: String },
}

impl ScannerError {
	pub fn unexpected_eof(context: impl Into<String>) -> Self {
		Self::UnexpectedEof {
			context: context.into(),
		}
	}
}

#[derive(Debug, Clone)]
/// A simple one way scanner is enough of most KeTeX parsing
struct Scanner<'a>(Peekable<Chars<'a>>);

impl From<Scanner<'_>> for String {
	fn from(value: Scanner) -> Self {
		value.collect()
	}
}

impl From<&mut Scanner<'_>> for String {
	fn from(value: &mut Scanner) -> Self {
		value.collect()
	}
}

impl<'a> Scanner<'a> {
	pub fn new(text: &'a str) -> Self {
		Self(text.chars().peekable())
	}

	/// Returns character at the cursor without advancing the cursor.
	pub fn peek(&mut self) -> Option<&char> {
		self.0.peek()
	}

	/// Returns the next non-whitespace character, consuming any leading whitespace.
	pub fn peek_char(&mut self) -> Option<char> {
		self.find(|c| !c.is_whitespace())
	}

	/// Return characters until one of the characters **not** in `chars` is found.
	/// The ending character is consumed
	pub fn until_chars_not(&mut self, chars: &str) -> String {
		self.take_while(|&c| !chars.contains(c)).collect()
	}

	/// Returns the next word (ASCII alphabet only) in the scanner.
	pub fn next_word(&mut self) -> String {
		let mut ret: String = self.0.peeking_take_while(|c| c.is_ascii_alphabetic()).collect();
		// pick up `\operatorname*` specifically
		if ret == "operatorname"
			&& let Some('*') = self.peek()
		{
			self.next(); // Consume '*'
			ret.push('*');
			return ret;
		}
		ret
	}

	/// Returns the next parameter in the scanner.
	pub fn next_param(&mut self) -> Result<String, ScannerError> {
		let mut ret = String::new();

		// trim whitespace
		let Some(next) = self.peek_char() else {
			return Err(ScannerError::unexpected_eof(self));
		};

		// check if next character is `\`, `{`, or any other character
		match next {
			'\\' => {
				ret.push('\\');
				match self.next_word().as_str() {
					"" => ret.push(self.next().ok_or_else(|| ScannerError::unexpected_eof(&mut *self))?),
					word => ret += word,
				}
				// process training binary operators
				while let Some(&c) = self.peek() {
					if c.is_whitespace() {
						self.next();
					} else if BINARY_OPERATORS.contains(&c) {
						self.next();
						ret.push(c);
						ret.push_str(&self.next_param()?);
					} else {
						break;
					}
				}
			}
			'{' => {
				let mut depth = 0;
				ret.extend(self.by_ref().take_while(|&c| match c {
					'{' => {
						depth += 1;
						true
					}
					'}' if depth == 0 => false,
					'}' => {
						depth -= 1;
						true
					}
					_ => true,
				}));
			}
			c => ret.push(c),
		}
		Ok(ret)
	}

	/// Returns the next optional parameter in the scanner
	/// returns empty string if there's no optional parameter
	pub fn next_param_optional(&mut self) -> String {
		let mut ret = String::new();

		// trim whitespace
		let _ = self.by_ref().0.peeking_take_while(|&c| !c.is_whitespace());

		// check if next character is '\\', '{', or any other character
		if let Some('[') = self.peek() {
			self.next();
			ret.extend(self.take_while(|&c| c != ']'));
		}
		ret
	}

	/// Returns the next delimiter without consuming trailing whitespace or attaching scripts,
	/// unlike [`Scanner::next_param`]. `.` is returned as an empty string.
	pub fn next_delim(&mut self) -> Result<String, ScannerError> {
		let eof = || ScannerError::unexpected_eof("delimiter");
		let c = self.peek_char().ok_or_else(eof)?;
		if c != '\\' {
			return Ok(if c == '.' { String::new() } else { c.to_string() });
		}
		let word = self.next_word();
		Ok(match word.as_str() {
			"" => format!("\\{}", self.next().ok_or_else(eof)?),
			_ => format!("\\{word}"),
		})
	}

	/// Returns the text up to the `close` matching an already consumed `open`, consuming `close`
	pub fn until_matching(&mut self, open: &str, close: &str) -> String {
		let mut ret = String::new();
		let mut depth = 0;
		while let Some(c) = self.next() {
			ret.push(c);
			// don't let `\left` match `\leftarrow`
			if c.is_ascii_alphabetic() && self.peek().is_some_and(|n| n.is_ascii_alphabetic()) {
				continue;
			}
			if ret.ends_with(close) {
				if depth == 0 {
					ret.truncate(ret.len() - close.len());
					break;
				}
				depth -= 1;
			} else if ret.ends_with(open) {
				depth += 1;
			}
		}
		ret
	}

	pub fn until_end(&mut self, env: &str) -> String {
		self.until_matching(&format!("\\begin{{{env}}}"), &format!("\\end{{{env}}}"))
	}

	pub fn xarrow(&mut self, sym: &str) -> Result<String, ScannerError> {
		// `next_param_optional` doesn't skip whitespace itself
		while self.peek().is_some_and(|c| c.is_whitespace()) {
			self.next();
		}
		let below = self.next_param_optional();
		let above = latex_to_typst(self.next_param()?.into())?;
		let mut ret = format!("stretch({sym})^({above})");
		if !below.is_empty() {
			ret += &format!("_({})", latex_to_typst(below.into())?);
		}
		Ok(ret)
	}
}

impl Iterator for Scanner<'_> {
	type Item = char;

	fn next(&mut self) -> Option<Self::Item> {
		self.0.next()
	}
}

macro_rules! single {
	($scanner:expr, $fn:expr) => {{ format!("{}({})", $fn, latex_to_typst($scanner.next_param()?.into())?) }};
	($scanner:expr, $fn:expr, $params:expr) => {{
		format!(
			"{}({}, {})",
			$fn,
			$params,
			latex_to_typst($scanner.next_param()?.into())?
		)
	}};
}

macro_rules! double {
	($scanner:expr, $fn:expr) => {{
		format!(
			"{}({}, {})",
			$fn,
			latex_to_typst($scanner.next_param()?.into())?,
			latex_to_typst($scanner.next_param()?.into())?
		)
	}};
	($scanner:expr, $fn1:expr, $fn2:expr) => {{
		format!(
			"{}({}({}, {}))",
			$fn1,
			$fn2,
			latex_to_typst($scanner.next_param()?.into())?,
			latex_to_typst($scanner.next_param()?.into())?
		)
	}};
}

macro_rules! accent {
	($scanner:expr, $accent:expr) => {{
		format!(
			"accent({}, {})",
			latex_to_typst($scanner.next_param()?.into())?,
			$accent
		)
	}};
}

pub fn latex_to_typst(latex: Cow<str>) -> Result<Cow<str>, ScannerError> {
	let mut scanner = Scanner::new(&latex);
	let mut text = String::with_capacity(latex.len());
	while let Some(c) = scanner.next() {
		let push: Cow<str> = match c {
			'\\' => match scanner.next_word().as_str() {
				// same one goes to default
				"" => {
					let c = scanner.next().unwrap();
					match c {
						'\'' | '"' | '.' | '`' | '=' | '~' | '^' => {
							let func = match c {
								'\'' => "acute",
								'"' => "dot.double",
								'.' => "dot",
								'`' => "grave",
								'=' => "macron",
								'~' => "tilde",
								'^' => "hat",
								_ => unreachable!(),
							};
							single!(scanner, func).into()
						}
						// escape characters in Typst
						'_' | '&' | '#' => format!("\\{c}").into(),
						'!' => "#h(-1em/6)".into(),
						' ' => "space".into(),
						'(' | ')' => "".into(),
						',' => "thin".into(),
						':' | '>' => "med".into(),
						';' => "thick".into(),
						'|' => "||".into(),
						'\\' => "\\".into(),
						_ => format!("{c}").into(),
					}
				}
				// A
				"AA" => "circle(A)".into(),
				"aa" => "circle(a)".into(),
				"acute" => single!(scanner, "acute").into(),
				"AE" => "Æ".into(),
				"ae" => "æ".into(),
				"alefsym" => "aleph".into(),
				"amalg" | "coprod" => "product.co".into(),
				"And" => "\\&".into(),
				"approxeq" => "approx.eq".into(),
				"approxcolon" => "approx:".into(),
				"approxcoloncolon" => "approx::".into(),
				"arcctg" => "#math.op(\"arcctg\")".into(),
				"arctg" => "#math.op(\"arctg\")".into(),
				"argmax" => "arg max".into(),
				"argmin" => "arg min".into(),
				"ast" => "*".into(),
				"asymp" => "asymp".into(),
				// B
				"backepsilon" => "in.rev.small".into(),
				"backprime" => "prime.rev".into(),
				"backsim" => "tilde.rev".into(),
				"backsimeq" => "tilde.eq.rev".into(),
				"backslash" => "\\\\".into(),
				"bar" => single!(scanner, "macron").into(),
				"barwedge" => "⊼".into(),
				"Bbb" => single!(scanner, "bb").into(),
				"Bbbk" => "bb(k)".into(),
				"bcancel" => single!(scanner, "cancel", "inverted: #true").into(),
				"begin" => {
					let env = scanner.next_param()?;
					if matches!(env.as_str(), "alignat" | "alignat*" | "alignedat" | "array" | "darray") {
						scanner.next_param()?;
					}
					if env.ends_with("matrix*") {
						scanner.next_param_optional();
					}
					let body = scanner.until_end(&env);
					environment(&env, body)?.into()
				}
				"between" => "≬".into(),
				"bigcap" => "inter.big".into(),
				"bigcirc" => "circle.stroked.big".into(),
				"bigcup" => "union.big".into(),
				"bigdot" => "dot.o.big".into(),
				"bigoplus" => "plus.o.big".into(),
				"bigotimes" => "times.o.big".into(),
				"bigsqcup" => "union.sq.big".into(),
				"bigstar" => "star.stroked".into(),
				"bigtriangledown" => "triangle.stroked.b".into(),
				"bigtriangleup" | "vartriangle" | "triangle" => "triangle.stroked.t".into(),
				"biguplus" => "union.plus.big".into(),
				"bigvee" => "or.big".into(),
				"bigwedge" => "and.big".into(),
				"binom" => double!(scanner, "binom").into(),
				"blacklozenge" => "lozenge.filled".into(),
				"blacksquare" => "square.filled".into(),
				"blacktriangle" => "triangle.filled.t".into(),
				"blacktriangledown" => "triangle.filled.b".into(),
				"blacktriangleleft" => "triangle.filled.l".into(),
				"blacktriangleright" => "triangle.filled.r".into(),
				"bm" | "bold" | "boldsymbol" => single!(scanner, "bold").into(),
				"bmod" | "pmod" => "mod".into(),
				"bowtie" | "Join" => "bowtie.stroked".into(),
				"Box" => "square.stroked".into(),
				"boxdot" => "dot.square".into(),
				"boxed" => format!(
					"#box(inset: (left: 3pt, right: 3pt), outset: (top: 3pt, bottom: 3pt), stroke: 0.5pt)[${}$]",
					latex_to_typst(scanner.next_param()?.into())?
				)
				.into(),
				"boxminus" => "minus.square".into(),
				"boxplus" => "plus.square".into(),
				"boxtimes" => "times.square".into(),
				"Bra" | "bra" => format!("lr(chevron.l {} |)", latex_to_typst(scanner.next_param()?.into())?).into(),
				"Braket" | "braket" => format!(
					"lr(chevron.l {} chevron.r)",
					latex_to_typst(scanner.next_param()?.into())?.replace('|', "mid(|)")
				)
				.into(),
				"breve" | "u" => single!(scanner, "breve").into(),
				"bull" | "bullet" => "circle.filled.small".into(),
				"Bumpeq" => "≎".into(),
				"bumpeq" => "≏".into(),
				// C
				"cancel" => single!(scanner, "cancel").into(),
				"Cap" | "doublecap" => "inter.double".into(),
				"cap" => "inter".into(),
				"cdot" | "cdotp" | "centerdot" | "sdot" => "dot.op".into(),
				"cfrac" => double!(scanner, "display", "frac").into(),
				"char" => {
					let code = match scanner.peek().unwrap() {
						'"' => {
							scanner.next();
							scanner.until_chars_not("0123456789abcdefABCDEF")
						}
						'\'' => {
							scanner.next();
							format!(
								"{:x}",
								u32::from_str_radix(&scanner.until_chars_not("01234567"), 8).unwrap()
							)
						}
						_ => format!("{:x}", scanner.until_chars_not("0123456789").parse::<u32>().unwrap()),
					};
					// scanner.cursor -= 1;
					format!("\\u{{{code}}}").into()
				}
				"cdots" | "dots" | "dotsb" | "dotsc" | "dotsi" | "dotsm" => "dots.h.c".into(),
				"check" | "V" | "widecheck" => single!(scanner, "caron").into(),
				"circ" => "compose".into(),
				"circeq" => "≗".into(),
				"circlearrowleft" => "arrow.ccw".into(),
				"circlearrowright" => "arrow.cw".into(),
				"circledast" => "ast.op.o".into(),
				"circledcirc" => "compose.o".into(),
				"circleddash" => "dash.o".into(),
				"circledR" => "trademark.registered".into(),
				"circledS" => "Ⓢ".into(),
				"clubs" | "clubsuit" => "suit.club".into(),
				"cnums" => "CC".into(),
				"Colonapprox" => "::approx".into(),
				"colonapprox" => ":approx".into(),
				"coloncolon" => "::".into(),
				"coloncolonapprox" => "::approx".into(),
				"coloncolonequals" | "Coloneqq" => "::=".into(),
				"coloncolonminus" | "Coloneq" => "\"::−\"".into(),
				"coloncolonsim" | "Colonsim" => "::tilde.op".into(),
				"coloneq" | "colonminus" => "\":−\"".into(),
				"colonequals" | "coloneqq" => ":=".into(),
				"colonsim" => ":tilde.op".into(),
				"colorbox" => format!(
					"#box(inset: (left: 3pt, right: 3pt), outset: (top: 3pt, bottom: 3pt), fill: {})[{}]",
					color_to_typst(&scanner.next_param()?),
					text_to_typst(&scanner.next_param()?)?
				)
				.into(),
				"complexes" => "CC".into(),
				"cong" => "tilde.equiv".into(),
				"cosec" => "#math.op(\"cosec\")".into(),
				"cotg" => "#math.op(\"cotg\")".into(),
				"cth" => "#math.op(\"cth\")".into(),
				"Cup" | "doublecup" => "union.double".into(),
				"cup" => "union".into(),
				"curlyeqprec" => "eq.prec".into(),
				"curlyeqsucc" => "eq.succ".into(),
				"curlyvee" => "or.curly".into(),
				"curlywedge" => "and.curly".into(),
				"curvearrowleft" => "arrow.ccw.half".into(),
				"curvearrowright" => "arrow.cw.half".into(),
				// D
				"dag" => "dagger".into(),
				"Dagger" | "ddag" | "ddagger" => "dagger.double".into(),
				"daleth" => "ℸ".into(),
				"Darr" | "dArr" | "Downarrow" => "arrow.b.double".into(),
				"darr" | "downarrow" => "arrow.b".into(),
				"dashleftarrow" => "arrow.l.dash".into(),
				"dashrightarrow" => "arrow.r.dash".into(),
				"dashv" => "tack.l".into(),
				"dbinom" => double!(scanner, "display", "binom").into(),
				"dbcolon" => "::".into(),
				"ddot" => single!(scanner, "dot.double").into(),
				"ddots" => "dots.down".into(),
				"digamma" => "digamma".into(),
				"dfrac" => double!(scanner, "display", "frac").into(),
				"diagdown" => "╲".into(),
				"diagup" => "╱".into(),
				"Diamond" => "lozenge.stroked".into(),
				"diamond" => "diamond.stroked.small".into(),
				"diamonds" | "diamondsuit" => "suit.diamond.stroked".into(),
				"displaystyle" => single!(scanner, "display").into(),
				"divideontimes" => "times.div".into(),
				"dot" => single!(scanner, "dot").into(),
				"Doteq" | "doteqdot" => "eq.dots".into(),
				"doteq" => "eq.dot".into(),
				"dotplus" => "plus.dot".into(),
				"dotso" | "ldots" | "mathellipsis" => "...".into(),
				"doublebarwedge" => "⩞".into(),
				"downdownarrows" => "arrows.bb".into(),
				"downharpoonleft" => "harpoon.bl".into(),
				"downharpoonright" => "harpoon.br".into(),
				// E
				"ell" => "cal(l)".into(),
				"empty" | "emptyset" => "empty".into(),
				"enspace" => "space.en".into(),
				"epsilon" => "epsilon.alt".into(),
				"eqcirc" => "≖".into(),
				"Eqcolon" | "minuscoloncolon" => "\"−::\"".into(),
				"eqcolon" | "minuscolon" => "dash.colon".into(),
				"Eqqcolon" | "equalscoloncolon" => "\"=::\"".into(),
				"eqqcolon" | "equalscolon" => "=:".into(),
				"eqsim" => "eq.tilde".into(),
				"eqslantgtr" => "⪖".into(),
				"eqslantless" => "⪕".into(),
				"eth" => "ð".into(),
				"exist" => "exists".into(),
				// F
				"fallingdotseq" => "eq.dots.down".into(),
				"fbox" => format!(
					"#box(inset: (left: 3pt, right: 3pt), outset: (top: 3pt, bottom: 3pt))[$upright({})$]",
					text_to_typst(&scanner.next_param()?)?
				)
				.into(),
				"fcolorbox" => format!(
					"#box(inset: (left: 3pt, right: 3pt), outset: (top: 3pt, bottom: 3pt))(stroke: {}, fill: {})[$upright({})$]",
					color_to_typst(&scanner.next_param()?),
					color_to_typst(&scanner.next_param()?),
					text_to_typst(&scanner.next_param()?)?
				)
				.into(),
				"Finv" => "Ⅎ".into(),
				"flat" => "flat".into(),
				"frac" => double!(scanner, "frac").into(),
				"frak" | "mathfrak" => single!(scanner, "frak").into(),
				"frown" => "frown".into(),
				// G
				"Game" => "⅁".into(),
				"ge" | "geq" => ">=".into(),
				"geqq" => "ge.equiv".into(),
				"geqslant" => "gt.eq.slant".into(),
				"gets" | "larr" | "leftarrow" => "<-".into(),
				"gg" => ">>".into(),
				"ggg" | "gggtr" => ">>>".into(),
				"gnapprox" => "gt.napprox".into(),
				"gneq" => "gt.neq".into(),
				"gneqq" => "gt.nequiv".into(),
				"gnsim" => "gt.ntilde".into(),
				"grave" => single!(scanner, "grave").into(),
				"gt" => ">".into(),
				"gtapprox" => "gt.approx".into(),
				"gtreqless" => "gt.eq.lt".into(),
				"gtreqqless" => "⪌".into(),
				"gtrless" => "gt.lt".into(),
				"gtrsim" => "gt.tilde".into(),
				// H
				"H" => single!(scanner, "acute.double").into(),
				"Harr" | "hArr" | "Leftrightarrow" | "Lrarr" | "lrArr" => "<=>".into(),
				"harr" | "leftrightarrow" | "lrarr" => "<->".into(),
				"hat" | "widehat" => single!(scanner, "hat").into(),
				"hbar" | "hslash" => "planck".into(),
				"hbox" | "mathnormal" | "mathop" => latex_to_typst(scanner.next_param()?.into())?,
				"hearts" | "heartsuit" => "suit.heart.stroked".into(),
				"hookleftarrow" => "arrow.l.hook".into(),
				"hookrightarrow" => "arrow.r.hook".into(),
				"hphantom" => format!(
					"#box(height: 0pt, hide[${}$])",
					latex_to_typst(scanner.next_param()?.into())?
				)
				.into(),
				"hspace" | "mskip" => single!(scanner, "#h").into(),
				// I
				"i" | "imath" => "dotless.i".into(),
				"iff" | "Longleftrightarrow" => "<==>".into(),
				"iiint" => "integral.triple".into(),
				"iint" => "integral.double".into(),
				"image" => "Im".into(),
				"impliedby" | "Longleftarrow" => "<==".into(),
				"implies" => "==>".into(),
				"infin" | "infty" => "infinity".into(),
				"injlim" => "#math.op(\"inj\\u{{2009}}lim\", limits: true)".into(),
				"int" | "intop" => "integral".into(),
				"intercal" => "⊺".into(),
				"isin" => "in".into(),
				// JK
				"j" | "jmath" => "dotless.j".into(),
				"KaTeX" => "\"KaTeX\"".into(),
				"Ket" | "ket" => format!("lr(| {} chevron.r)", latex_to_typst(scanner.next_param()?.into())?).into(),
				// L
				"lang" | "langle" => "chevron.l".into(),
				"Larr" | "lArr" | "Leftarrow" => "arrow.l.double".into(),
				"LaTeX" => "\"LaTeX\"".into(),
				"lBrace" => "brace.l.stroked".into(),
				"lbrace" => "{".into(),
				"lbrack" => "[".into(),
				"lceil" => "ceil.l".into(),
				"ldotp" => ".".into(),
				"le" | "leq" => "<=".into(),
				"leadsto" => "arrow.r.squiggly".into(),
				"left" => {
					let left = latex_to_typst(scanner.next_delim()?.into())?;
					let body = latex_to_typst(scanner.until_matching(r"\left", r"\right").into())?;
					let right = latex_to_typst(scanner.next_delim()?.into())?;
					// keep `chevron.l` from gluing to the body
					let sep = if left.ends_with(char::is_alphabetic) && body.starts_with(char::is_alphanumeric) {
						" "
					} else {
						""
					};
					let sep2 = if body.ends_with(char::is_alphanumeric) && right.starts_with(char::is_alphabetic) {
						" "
					} else {
						""
					};
					format!("lr({left}{sep}{body}{sep2}{right})").into()
				}
				"lfloor" => "floor.l".into(),
				"lgroup" => "shell.l".into(),
				"lhd" | "vartriangleleft" => "lt.closed".into(),
				"limits" | "nolimits" => "".into(),
				"ll" => "<<".into(),
				"llbracket" => "bracket.l.stroked".into(),
				"llcorner" => "corner.l.b".into(),
				"Lleftarrow" => "arrow.l.triple".into(),
				"lll" | "llless" => "<<<".into(),
				"lnapprox" => "lt.napprox".into(),
				"lneq" => "lt.neq".into(),
				"lneqq" => "lt.nequiv".into(),
				"lnot" => "not".into(),
				"lnsim" => "lt.ntilde".into(),
				"longleftarrow" => "<--".into(),
				"longleftrightarrow" => "<-->".into(),
				"longmapsto" => "arrow.r.long.bar".into(),
				"Longrightarrow" => "==>".into(),
				"longrightarrow" => "-->".into(),
				"looparrowleft" => "arrow.l.loop".into(),
				"looparrowright" => "arrow.r.loop".into(),
				"lor" | "vee" => "or".into(),
				"lozenge" => "lozenge.stroked".into(),
				"lparen" => "(".into(),
				"lrcorner" => "corner.r.b".into(),
				"lq" => "quote.l.single".into(),
				"Lsh" => "↰".into(),
				"lt" => "<".into(),
				"ltimes" => "times.l".into(),
				"lVert" | "rVert" | "Vert" => "parallel".into(),
				"lvert" | "rvert" | "vert" => "divides".into(),
				// M
				"mapsto" => "arrow.r.bar".into(),
				"mathbb" => single!(scanner, "bb").into(),
				"mathbf" => single!(scanner, "bold").into(),
				"mathbin" => format!("#math.op(\"{}\")", typ::escape_string(&scanner.next_param()?)).into(),
				"mathcal" => single!(scanner, "cal").into(),
				"mathclap" => single!(scanner, "#box", "width: 0pt").into(),
				"mathclose" => format!("#h(0pt) {}", latex_to_typst(scanner.next_param()?.into())?).into(),
				"mathit" => single!(scanner, "italic").into(),
				"mathopen" => format!("{} #h(0pt)", latex_to_typst(scanner.next_param()?.into())?).into(),
				"mathring" | "r" => single!(scanner, "circle").into(),
				"mathrm" => single!(scanner, "upright").into(),
				"mathsf" => single!(scanner, "sans").into(),
				"mathsterling" => "pound".into(),
				"mathstrut" => "#hide(box(width: 0pt, \")\"))".into(),
				"measuredangle" => "angle.arc".into(),
				"medspace" => "med".into(),
				"mho" => "Omega.inv".into(),
				"mid" => "|".into(),
				"middle" => single!(scanner, "mid").into(),
				"minuso" => "minus.o".into(),
				"models" | "vDash" => "tack.rr".into(),
				"mp" => "minus.plus".into(),
				// N
				"N" | "natnums" => "NN".into(),
				"natural" => "natural".into(),
				"negmedspace" => "#h(-2em/9)".into(),
				"ncong" => "tilde.equiv.not".into(),
				"ne" | "neq" => "!=".into(),
				"nearrow" => "arrow.tr".into(),
				"neg" => "not".into(),
				"negthickspace" => "#h(-5em/18)".into(),
				"negthinspace" => "#h(-1em/6)".into(),
				"nexist" => "exists.not".into(),
				"ngeq" => "gt.eq.not".into(),
				"ngtr" => "gt.not".into(),
				"ni" | "owns" => "in.rev".into(),
				"nLeftarrow" => "arrow.l.double.not".into(),
				"nleftarrow" => "arrow.l.not".into(),
				"nLeftrightarrow" => "arrow.l.r.double.not".into(),
				"nleftrightarrow" => "arrow.l.r.not".into(),
				"nleq" => "lt.eq.not".into(),
				"nless" => "lt.not".into(),
				"nmid" => "divides.not".into(),
				"nobreakspace" => "space.nobreak".into(),
				"notin" => "in.not".into(),
				"notni" => "in.rev.not".into(),
				"notparallel" => "parallel.not".into(),
				"nprec" => "prec.not".into(),
				"npreceq" => "prec.eq.not".into(),
				"nRightarrow" => "arrow.r.double.not".into(),
				"nrightarrow" => "arrow.r.not".into(),
				"nsim" => "tilde.not".into(),
				"nsubseteq" | "nsupseteq" => "subset.eq.not".into(),
				"nsucc" => "succ.not".into(),
				"nsucceq" => "succ.eq.not".into(),
				"ntriangleleft" => "lt.closed.not".into(),
				"ntrianglelefteq" => "lt.closed.eq.not".into(),
				"ntriangleright" => "gt.closed.not".into(),
				"ntrianglerighteq" => "gt.closed.eq.not".into(),
				"nVDash" => "⊯".into(),
				"nVdash" => "forces.not".into(),
				"nvDash" => "tack.rr.not".into(),
				"nvdash" => "tack.r.not".into(),
				"nwarrow" => "arrow.tl".into(),
				// O
				"O" => "Ø".into(),
				"o" => "ø".into(),
				"odot" => "dot.o".into(),
				"OE" => "Œ".into(),
				"oe" => "œ".into(),
				"oiiint" => "integral.vol".into(),
				"oiint" => "integral.surf".into(),
				"oint" => "integral.cont".into(),
				"ominus" => "minus.o".into(),
				"operatorname" => format!("#math.op(\"{}\")", typ::escape_string(&scanner.next_param()?)).into(),
				"operatorname*" | "operatornamewithlimits" => format!(
					"#math.op(\"{}\", limits: true)",
					typ::escape_string(&scanner.next_param()?)
				)
				.into(),
				"oplus" => "plus.o".into(),
				"origof" => "original".into(),
				"oslash" => "slash.o".into(),
				"otimes" => "times.o".into(),
				"overbrace" => {
					let param1 = latex_to_typst(scanner.next_param()?.into())?;
					match scanner.peek() {
						Some('^') => {
							scanner.next();
							format!(
								"overbrace({}, {})",
								param1,
								latex_to_typst(scanner.next_param()?.into())?
							)
							.into()
						}
						_ => format!("overbrace({param1})").into(),
					}
				}
				"overgroup" => accent!(scanner, "\\u{{0311}}").into(),
				"overleftarrow" => single!(scanner, "arrow.l").into(),
				"overleftharpoon" => accent!(scanner, "harpoon.lt").into(),
				"overleftrightarrow" => accent!(scanner, "arrow.l.r").into(),
				"overline" => single!(scanner, "overline").into(),
				"overlinesegment" => accent!(scanner, "\\u{{20e9}}").into(),
				"overrightarrow" | "vec" => single!(scanner, "arrow").into(),
				"overrightharpoon" => accent!(scanner, "harpoon.rt").into(),
				// P
				"P" => "pilcrow".into(),
				"perp" => "bot".into(),
				"phantom" => format!("#hide[${}$]", latex_to_typst(scanner.next_param()?.into())?).into(),
				"phi" => "phi.alt".into(),
				"pitchfork" => "⋔".into(),
				"plim" => "#math.op(\"plim\", limits: true)".into(),
				"plusmn" | "pm" => "plus.minus".into(),
				"pounds" => "pound".into(),
				"precapprox" => "prec.approx".into(),
				"preccurlyeq" => "prec.curly.eq".into(),
				"preceq" => "prec.eq".into(),
				"precnapprox" => "prec.napprox".into(),
				"precneqq" => "prec.nequiv".into(),
				"precnsim" => "prec.ntilde".into(),
				"precsim" => "prec.tilde".into(),
				"prime" | "rq" => "'".into(),
				"prod" => "product".into(),
				"projlim" => "#math.op(\"proj\\u{{2009}}lim\", limits: true)".into(),
				"propto" | "varpropto" => "prop".into(),
				// QR
				"qquad" => "wide".into(),
				"quad" => "quad".into(),
				"R" => "RR".into(),
				"raisebox" => format!(
					"#text(baseline: -{})[{}]",
					scanner.next_param()?,
					latex_to_typst(scanner.next_param()?.into())?
				)
				.into(),
				"rang" | "rangle" => "chevron.r".into(),
				"Rarr" | "rArr" | "Rightarrow" => "=>".into(),
				"rarr" | "rightarrow" | "to" => "->".into(),
				"ratio" => ":".into(),
				"rBrace" => "brace.r.stroked".into(),
				"rbrace" => "}".into(),
				"rbrack" => "]".into(),
				"rceil" => "ceil.r".into(),
				"Reals" | "reals" => "RR".into(),
				"restriction" => "harpoon.tr".into(),
				"rfloor" => "floor.r".into(),
				"rgroup" => "shell.r".into(),
				"rhd" | "vartriangleright" => "gt.closed".into(),
				"rightarrowtail" => ">->".into(),
				"rightharpoondown" => "harpoon.rb".into(),
				"rightharpoonup" => "harpoon.rt".into(),
				"rightleftarrows" => "arrows.rl".into(),
				"rightleftharpoons" => "harpoons.rtlb".into(),
				"rightrightarrows" => "arrows.rr".into(),
				"rightsquigarrow" => "arrow.r.squiggly".into(),
				"rightthreetimes" => "times.three.r".into(),
				"risingdotseq" => "eq.dots.up".into(),
				"rmoustache" => "mustache.r".into(),
				"rparen" => ")".into(),
				"rrbracket" => "bracket.r.stroked".into(),
				"Rrightarrow" => "arrow.r.triple".into(),
				"Rsh" => "↱".into(),
				"rtimes" => "times.r".into(),
				"rule" => match scanner.next_param_optional().as_str() {
					"" => format!(
						"#box(fill: black, width: {}, height: {})",
						scanner.next_param()?,
						scanner.next_param()?
					)
					.into(),
					p => format!(
						"#box(inset: (bottom: {}), box(fill: black, width: {}, height: {}))",
						p,
						scanner.next_param()?,
						scanner.next_param()?,
					)
					.into(),
				},
				// S
				"S" | "sect" => "section".into(),
				"searrow" => "arrow.br".into(),
				"Set" | "set" => format!("{{{}}}", latex_to_typst(scanner.next_param()?.into())?).into(),
				"setminus" | "smallsetminus" => "without".into(),
				"sharp" => "sharp".into(),
				"sim" => "tilde.op".into(),
				"simcolon" => "tilde.op:".into(),
				"simcoloncolon" => "tilde.op::".into(),
				"simeq" => "tilde.eq".into(),
				"sh" => "#math.op(\"sh\")".into(),
				"smallint" => "inline(integral)".into(),
				"smallsmile" => "smile".into(),
				"sout" => single!(scanner, "cancel", "angle: #90deg").into(),
				"spades" | "spadesuit" => "suit.spade".into(),
				"sphericalangle" => "angle.spheric".into(),
				"sqcap" => "inter.sq".into(),
				"sqcup" => "union.sq".into(),
				"square" => "square.stroked".into(),
				"sqrt" => {
					let p = scanner.next_param_optional();
					match p.as_str() {
						"" => single!(scanner, "sqrt").into(),
						_ => format!(
							"root({}, {})",
							latex_to_typst(p.into())?,
							latex_to_typst(scanner.next_param()?.into())?
						)
						.into(),
					}
				}
				"sqsubset" => "subset.sq".into(),
				"sqsubseteq" => "subset.eq.sq".into(),
				"sqsupset" => "superset.sq".into(),
				"sqsupseteq" => "superset.eq.sq".into(),
				"ss" => "ß".into(),
				"star" => "star.op".into(),
				"sub" => "subset".into(),
				"sube" | "subseteq" => "subset.eq".into(),
				"Subset" => "subset.double".into(),
				"subseteqq" => "subset.equiv".into(),
				"subsetneq" | "varsubsetneq" => "subset.neq".into(),
				"subsetneqq" | "varsubsetneqq" => "subset.nequiv".into(),
				"succapprox" => "succ.approx".into(),
				"succcurlyeq" => "succ.curly.eq".into(),
				"succeq" => "succ.eq".into(),
				"succnapprox" => "succ.napprox".into(),
				"succneqq" => "succ.nequiv".into(),
				"succnsim" => "succ.ntilde".into(),
				"supe" | "supseteq" => "supset.eq".into(),
				"Supset" => "superset.double".into(),
				"supseteqq" => "supset.equiv".into(),
				"supsetneq" | "varsupsetneq" => "superset.neq".into(),
				"supsetneqq" | "varsupsetneqq" => "supset.nequiv".into(),
				"surd" => "√".into(),
				"swarrow" => "arrow.bl".into(),
				// T
				"tbinom" => double!(scanner, "inline", "binom").into(),
				"TeX" => "\"TeX\"".into(),
				"text" | "textmd" | "textnormal" | "textrm" | "textup" => {
					format!("#[{}]", text_to_typst(&scanner.next_param()?)?).into()
				}
				"textbf" => format!("bold(#[{}])", text_to_typst(&scanner.next_param()?)?).into(),
				"textcolor" => format!(
					"#text(fill: {})[{}]",
					color_to_typst(&scanner.next_param()?),
					text_to_typst(&scanner.next_param()?)?
				)
				.into(),
				"textit" => format!("italic(#[{}])", text_to_typst(&scanner.next_param()?)?).into(),
				"textsf" => format!("sans(#[{}])", text_to_typst(&scanner.next_param()?)?).into(),
				"textstyle" => format!("inline({})", latex_to_typst(scanner.next_param()?.into())?).into(),
				"texttt" => format!("mono(#[{}])", text_to_typst(&scanner.next_param()?)?).into(),
				"tfrac" => double!(scanner, "inline", "frac").into(),
				"th" => "#math.op(\"th\")".into(),
				"thetasym" => "theta.alt".into(),
				"thickapprox" => "bold(approx)".into(),
				"thicksim" => "bold(tilde)".into(),
				"thickspace" => "thick".into(),
				"thinspace" => "thin".into(),
				"tilde" | "widetilde" => single!(scanner, "tilde").into(),
				"triangledown" => "triangle.stroked.b".into(),
				"triangleleft" => "triangle.stroked.l".into(),
				"trianglelefteq" => "lt.closed.eq".into(),
				"triangleq" => "eq.delta".into(),
				"triangleright" => "triangle.stroked.r".into(),
				"trianglerighteq" => "gt.closed.eq".into(),
				"twoheadleftarrow" => "<<-".into(),
				"twoheadrightarrow" => "->>".into(),
				// U
				"Uarr" | "uArr" | "Uparrow" => "arrow.t.double".into(),
				"uarr" | "uparrow" => "arrow.t".into(),
				"ulcorner" => "corner.l.t".into(),
				"underbar" | "underline" => single!(scanner, "underline").into(),
				"underbrace" => {
					let param1 = latex_to_typst(scanner.next_param()?.into())?;
					match scanner.peek() {
						Some('_') => {
							scanner.next();
							format!(
								"underbrace({}, {})",
								param1,
								latex_to_typst(scanner.next_param()?.into())?
							)
							.into()
						}
						_ => format!("underbrace({param1})").into(),
					}
				}
				"undergroup" => accent!(scanner, "\\u{{032e}}").into(),
				"underleftrightarrow" => accent!(scanner, "\\u{{034d}}").into(),
				"unlhd" => "lt.closed.eq".into(),
				"unrhd" => "gt.closed.eq".into(),
				"Updownarrow" => "arrow.t.b.double".into(),
				"updownarrow" => "arrow.t.b".into(),
				"upharpoonleft" => "harpoon.tl".into(),
				"upharpoonright" => "harpoon.tr".into(),
				"uplus" => "union.plus".into(),
				"upuparrows" => "arrows.tt".into(),
				"urcorner" => "corner.r.t".into(),
				// V
				"varDelta" => "italic(Delta)".into(),
				"varepsilon" => "italic(epsilon)".into(),
				"varGamma" => "italic(Gamma)".into(),
				"varkappa" => "italic(kappa)".into(),
				"varnothing" => "italic(nothing)".into(),
				"varOmega" => "italic(Omega)".into(),
				"varPhi" => "italic(Phi)".into(),
				"varphi" => "italic(phi)".into(),
				"varPi" => "italic(Pi)".into(),
				"varpi" => "italic(pi.alt)".into(),
				"varPsi" => "italic(Psi)".into(),
				"varrho" => "italic(rho.alt)".into(),
				"varSigma" => "italic(Sigma)".into(),
				"varsigma" => "italic(sigma.alt)".into(),
				"varTheta" => "italic(Theta)".into(),
				"vartheta" => "italic(theta.alt)".into(),
				"varUpsilon" => "italic(Upsilon)".into(),
				"varXi" => "italic(Xi)".into(),
				"vcentcolon" => ":".into(),
				"Vdash" => "forces".into(),
				"vdash" => "tack.r".into(),
				"vdots" => "dots.v".into(),
				"veebar" => "⊻".into(),
				"vphantom" => format!(
					"#box(width: 0pt, hide[${}$])",
					latex_to_typst(scanner.next_param()?.into())?
				)
				.into(),
				"Vvdash" => "⊪".into(),
				// W
				"wedge" | "land" => "and".into(),
				"weierp" | "wp" => "pee".into(),
				"wr" => "wreath".into(),
				// X
				"xcancel" => single!(scanner, "cancel", "cross: #true").into(),
				"xhookleftarrow" => scanner.xarrow("arrow.l.hook")?.into(),
				"xhookrightarrow" => scanner.xarrow("arrow.r.hook")?.into(),
				"xLeftarrow" => scanner.xarrow("arrow.l.double")?.into(),
				"xleftarrow" => scanner.xarrow("arrow.l")?.into(),
				"xleftharpoondown" => scanner.xarrow("harpoon.lb")?.into(),
				"xleftharpoonup" => scanner.xarrow("harpoon.lt")?.into(),
				"xLeftrightarrow" => scanner.xarrow("arrow.l.r.double")?.into(),
				"xleftrightarrow" => scanner.xarrow("arrow.l.r")?.into(),
				"xleftrightharpoons" => scanner.xarrow("harpoons.ltrb")?.into(),
				"xlongequal" => scanner.xarrow("=")?.into(),
				"xmapsto" => scanner.xarrow("arrow.r.bar")?.into(),
				"xRightarrow" => scanner.xarrow("arrow.r.double")?.into(),
				"xrightarrow" => scanner.xarrow("arrow.r")?.into(),
				"xrightharpoondown" => scanner.xarrow("harpoon.rb")?.into(),
				"xrightharpoonup" => scanner.xarrow("harpoon.rt")?.into(),
				"xrightleftharpoons" => scanner.xarrow("harpoons.rtlb")?.into(),
				"xtofrom" => scanner.xarrow("arrows.rl")?.into(),
				"xtwoheadleftarrow" => scanner.xarrow("arrow.l.twohead")?.into(),
				"xtwoheadrightarrow" => scanner.xarrow("arrow.r.twohead")?.into(),
				// YZ
				"Z" => "ZZ".into(),
				word => Cow::Owned(word.to_string()),
			},
			_ if BINARY_OPERATORS.contains(&c) => {
				while scanner.peek().is_some_and(|c| c.is_whitespace()) {
					scanner.next();
				}
				match scanner.peek() {
					Some('{') => format!("{c}({})", latex_to_typst(scanner.next_param()?.into())?).into(),
					_ => c.to_string().into(),
				}
			}
			'%' => format!("//{}\n", scanner.until_chars_not("\n")).into(),
			'~' => "space.nobreak".into(),
			'/' | '"' => format!("\\{c}").into(),
			'{' | '}' => "".into(),
			_ => c.to_string().into(),
		};
		// Insert space if current and next character is an alphabetic character
		if let Some(first) = push.chars().next()
			&& let Some(prev) = text.chars().last()
			&& prev.is_alphabetic()
			&& (first.is_alphabetic() || first.is_ascii_digit())
		{
			text.push(' ');
		}
		text += &push;
	}

	Ok(text.into())
}

fn color_to_typst(color: &str) -> Cow<'_, str> {
	if color.starts_with('#') {
		format!("rgb(\"{color}\")").into()
	} else {
		color.into()
	}
}

pub fn text_to_typst(text: &str) -> Result<String, ScannerError> {
	let mut scanner = Scanner::new(text);
	let mut ret = String::with_capacity(text.len());
	while let Some(c) = scanner.next() {
		let push: Cow<str> = match c {
			'\\' => match scanner.next_word().as_str() {
				"textasciitilde" => "~".into(),
				"textasciicircum" => "\\^".into(),
				"textbackslash" => "\\\\".into(),
				"textbar" => "|".into(),
				"textbardbl" => "bar.v.double".into(),
				"textbraceleft" => "{".into(),
				"textbraceright" => "}".into(),
				"textdagger" => "#sym.dagger".into(),
				"textdaggerdbl" => "#sym.dagger.double".into(),
				"textdegree" => "#sym.degree".into(),
				"textdollar" => "\\$".into(),
				"textellipsis" => "...".into(),
				"textemdash" => "---".into(),
				"textendash" => "--".into(),
				"textgreater" => "#sym.gt".into(),
				"textless" => "#sym.lt".into(),
				"textquotedblleft" => "#sym.quote.l.double".into(),
				"textquotedblright" => "#sym.quote.r.double".into(),
				"textquoteleft" => "#sym.quote.l.single".into(),
				"textquoteright" => "#sym.quote.r.single".into(),
				"textregistered" => "trademark.registered".into(),
				"textsterling" => "#sym.pound".into(),
				"textunderscore" => "\\_".into(),
				word => word.to_owned().into(),
			},
			'$' => {
				let math: Cow<str> = scanner.by_ref().take_while(|&c| c != '$').collect();
				format!("${}$", latex_to_typst(math)?).into()
			}
			_ => c.to_string().into(),
		};
		ret += &push;
	}
	Ok(ret)
}

/// split with `\\`, then split with `&` (not `\&`), finally process element by element
///
/// for example:
/// ```
/// a& b\\
/// c& d\\
/// ```
///
/// will be converted to:
/// ```
/// a, b;
/// c, d
/// ```
fn environment(env: &str, body: String) -> Result<String, ScannerError> {
	let cases = |body: &str| -> Result<String, ScannerError> {
		Ok(body
			.split("\\\\")
			.map(|s| latex_to_typst(s.into()))
			.collect::<Result<Vec<_>, _>>()?
			.join(","))
	};
	let delim = match env.trim_end_matches('*') {
		"align" | "aligned" | "alignat" | "alignedat" | "equation" | "gather" | "gathered" | "split" => {
			return Ok(latex_to_typst(body.trim().into())?.into_owned());
		}
		"cases" | "dcases" => return Ok(format!("cases({})", cases(&body)?)),
		"rcases" => return Ok(format!("cases(reverse: #true, {})", cases(&body)?)),
		"smallmatrix" => return Ok(format!("inline(mat(delim: #none, {}))", matrix_to_typst(body)?)),
		"array" | "darray" | "matrix" => "#none",
		"pmatrix" => "\"(\"",
		"bmatrix" => "\"[\"",
		"Bmatrix" => "\"{\"",
		"vmatrix" => "\"|\"",
		"Vmatrix" => "\"||\"",
		// unsupported (e.g. CD): pass through instead of panicking
		_ => return Ok(format!("{env}({body})")),
	};
	Ok(format!("mat(delim: {delim}, {})", matrix_to_typst(body)?))
}

fn matrix_to_typst(content: String) -> Result<String, ScannerError> {
	Ok(Regex::new(r"\\\\|\\cr")
		.unwrap()
		.split(&content)
		.map(|row| {
			let mut s: Vec<String> = row.split('&').map(|s| s.into()).collect();
			let mut i = 0;
			while i < s.len() {
				if s[i].ends_with('\\') {
					let temp = s[i + 1].clone();
					s[i].push('&');
					s[i] += &temp;
					s.remove(i + 1);
				}
				i += 1;
			}
			Ok(s.iter()
				.map(|col| latex_to_typst(col.into()))
				.collect::<Result<Vec<_>, _>>()?
				.join(","))
		})
		.collect::<Result<Vec<_>, _>>()?
		.join(";"))
}

#[cfg(test)]
mod function_tests {
	use super::*;

	#[test]
	fn next_word() {
		let mut scanner = Scanner::new("\n\\frac\t\\land\\abc");
		let mut count = 0;
		let assert = ["frac", "land", "abc"];
		while let Some(c) = scanner.next() {
			if c == '\\' {
				let word = scanner.next_word();
				// println!("{}", word);
				assert_eq!(word, assert[count]);
				count += 1;
			}
		}
	}

	#[test]
	fn next_param() {
		let mut scanner = Scanner::new("\n\t\\land\\%=3aa\\\\");
		let mut count = 0;
		let assert = ["\\land", "\\%", "=", "3", "a", "a", "\\\\"];
		while let Ok(c) = scanner.next_param() {
			// println!("{}", c);
			assert_eq!(c, assert[count]);
			count += 1;
		}
	}

	#[test]
	fn until_matching() {
		let mut scanner = Scanner::new(r"a(b)c)rest");
		assert_eq!(scanner.until_matching("(", ")"), "a(b)c");
		assert_eq!(scanner.collect::<String>(), "rest");

		let mut scanner = Scanner::new(r"x\begin{a}y\end{a}z\end{a}rest");
		assert_eq!(scanner.until_end("a"), r"x\begin{a}y\end{a}z");
		assert_eq!(scanner.collect::<String>(), "rest");
	}

	#[test]
	fn color() {
		assert_eq!(color_to_typst("#00ff00"), "rgb(\"#00ff00\")");
		// println!("{}", color_to_typst("#00ff00".to_string()));
		assert_eq!(color_to_typst("red"), "red");
		// println!("{}", color_to_typst("red".to_string()));
	}

	#[test]
	fn matrix1() {
		assert_eq!(matrix_to_typst("a& b\\\\\nc& d".to_string()).unwrap(), "a, b;\nc, d")
	}

	#[test]
	fn matrix2() {
		assert_eq!(matrix_to_typst("a& b\\cr\nc& d".to_string()).unwrap(), "a, b;\nc, d")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parse_typ() {
		assert_eq!(
			latex_to_typst(r#"\bcancel{N = N_oe^{ln2(t/t_2)}}"#.into()).unwrap(),
			r#"cancel(inverted: #true, N = N_o e^(l n 2(t\/t_2)))"#
		);
		assert_eq!(latex_to_typst("hello".into()).unwrap(), "h e l l o");
		assert_eq!(
			latex_to_typst(r#"\binom {asdf}  {aas}"#.into()).unwrap(),
			"binom(a s d f, a a s)"
		);
		assert_eq!(
			latex_to_typst(r#"\overbrace{x+⋯+x}^{n\text{ times$\int$}}"#.into()).unwrap(),
			"overbrace(x+⋯+x, n#[ times$integral$])"
		);
		assert_eq!(latex_to_typst(r"\dot\sum _ 0 ^n".into()).unwrap(), "dot(sum_0^n)");
		assert_eq!(
			latex_to_typst(r#"\frac54 = 1\tfrac   {1}   {4}\\"#.into()).unwrap(),
			r#"frac(5, 4) = 1inline(frac(1, 4))\"#
		);
		assert_eq!(
			latex_to_typst(r"h\raisebox{2pt}{$\psi ighe$}r".into()).unwrap(),
			"h#text(baseline: -2pt)[$psi i g h e$]r"
		);
		assert_eq!(
			latex_to_typst(r#"\left(\frac{3}{2}\middle| B\right)"#.into()).unwrap(),
			"lr((frac(3, 2)mid(|) B))"
		);
	}

	#[test]
	fn regressions() {
		for (input, expected) in [
			(r"x_\alpha", "x_alpha"),
			(r"x_ {ab}", "x_(a b)"),
			("% note\nx", "// note\nx"),
			(r"\left( a \rightarrow b \right)", "lr(( a -> b ))"),
			(r"\left\langle x \right.", "lr(chevron.l x )"),
			(
				r#"\begin{align}
a &= b \\
c &= d
\end{align}"#,
				"a &= b \\\nc &= d",
			),
			(r"\xrightarrow[n \to \infty]{f}", "stretch(arrow.r)^(f)_(n -> infinity)"),
			(r"\xrightarrow{f}", "stretch(arrow.r)^(f)"),
		] {
			assert_eq!(latex_to_typst(input.into()).unwrap(), expected, "input: {input}");
		}
	}

	#[test]
	fn matrix() {
		assert_eq!(
			latex_to_typst(
				r#"\begin{array}{cc}
a& b\\
c& d
\end{array}"#
					.into()
			)
			.unwrap(),
			"mat(delim: #none, \na, b;\nc, d\n)"
		);
		assert_eq!(
			latex_to_typst(
				r#"\begin{matrix}
a& b\\
c& d
\end{matrix}"#
					.into()
			)
			.unwrap(),
			"mat(delim: #none, \na, b;\nc, d\n)"
		);
	}

	#[test]
	fn print() {
		println!("{}", latex_to_typst(r"x_\alpha, e^\pi".into()).unwrap())
	}
}
