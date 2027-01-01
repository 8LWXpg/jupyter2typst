use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write;

use itertools::Itertools;
use markdown::mdast::{AlignKind, Link, LinkReference, Node};
use markdown::{Constructs, ParseOptions, to_mdast};
use sha1::{Digest, Sha1};
use url::Url;

use crate::{IMG_PATH, math, typ};

pub fn md_to_typst(md: &str, attachments: HashMap<String, String>) -> String {
	let root = to_mdast(
		md,
		&ParseOptions {
			constructs: Constructs {
				math_flow: true,
				math_text: true,
				gfm_footnote_definition: false,
				gfm_label_start_footnote: false,
				..Constructs::gfm()
			},
			..Default::default()
		},
	)
	.unwrap();

	let mut definitions = HashMap::new();
	collect_definitions(&root, &mut definitions);
	let renderer = Renderer {
		definitions,
		attachments,
	};
	renderer.block(&root) + "\n"
}

/// Collect link and image reference definitions. The first definition wins.
fn collect_definitions(node: &Node, definitions: &mut HashMap<String, String>) {
	if let Node::Definition(node) = node {
		definitions
			.entry(node.identifier.clone())
			.or_insert_with(|| node.url.clone());
	}
	if let Some(children) = node.children() {
		for child in children {
			collect_definitions(child, definitions);
		}
	}
}

struct Renderer {
	definitions: HashMap<String, String>,
	attachments: HashMap<String, String>,
}

/// Indent every non-empty line by one level.
fn indent(text: &str) -> String {
	let pad = crate::indent(1);
	text.split('\n')
		.map(|line| {
			if line.is_empty() {
				String::new()
			} else {
				format!("{pad}{line}")
			}
		})
		.join("\n")
}

/// Wrap with markup syntax if applicable, otherwise in function.
fn wrap(delim: char, func: &str, body: &str, prev: Option<char>, next: Option<char>) -> String {
	let first = body.chars().next();
	let last = body.chars().last();
	let safe = first.is_some_and(|c| !c.is_whitespace())
		&& last.is_some_and(|c| !c.is_whitespace())
		&& !(typ::is_word(prev) && typ::is_word(first))
		&& !(typ::is_word(last) && typ::is_word(next))
		&& prev != Some(delim)
		&& next != Some(delim);
	if safe {
		format!("{delim}{body}{delim}")
	} else {
		format!("#{func}[{body}]")
	}
}

/// Collect plain text from link children, or `None` if formatting is present.
fn link_text(children: &[Node]) -> Option<String> {
	let mut text = String::new();
	for child in children {
		match child {
			Node::Text(node) => text.push_str(&node.value),
			Node::Link(node) => text.push_str(&link_text(&node.children)?),
			Node::LinkReference(node) => text.push_str(&link_text(&node.children)?),
			_ => return None,
		}
	}
	Some(text)
}

fn needs_semicolon(next_text: Option<&str>) -> bool {
	let Some(text) = next_text else {
		return false;
	};
	let mut chars = text.chars();
	match chars.next() {
		Some('(' | ';') => true,
		Some('.') => chars.next().is_some_and(char::is_alphabetic),
		_ => false,
	}
}

impl Renderer {
	fn blocks(&self, children: &[Node], separator: &str) -> String {
		children
			.iter()
			.map(|node| self.block(node))
			.filter(|output| !output.is_empty())
			.join(separator)
	}

	fn block(&self, node: &Node) -> String {
		match node {
			Node::Blockquote(node) => {
				let inner = self.blocks(&node.children, "\n\n");
				if inner.is_empty() {
					"#block-quote[]".into()
				} else {
					format!("#block-quote[\n{}\n]", indent(&inner))
				}
			}
			Node::Code(node) => {
				// Extend fence if there's more than 3 consequtive '`' in code
				let longest = node.value.split(|c| c != '`').map(str::len).max().unwrap_or(0);
				let fence = "`".repeat((longest + 1).max(3));
				let lang = node.lang.as_deref().unwrap_or_default();
				if node.value.is_empty() {
					format!("{fence}{lang}\n{fence}")
				} else {
					format!("{fence}{lang}\n{}\n{fence}", node.value)
				}
			}
			Node::Definition(_) => String::new(),
			Node::Heading(node) => {
				let content = self
					.inline_children_in(&node.children, false, true, false)
					.replace('\n', " ");
				format!("{} {content}", "=".repeat(node.depth as usize))
			}
			Node::Html(node) => html_to_typst(&node.value),
			Node::List(node) => {
				let item_sep = if node.spread { "\n\n" } else { "\n" };
				let mut items = node.children.iter().enumerate().map(|(index, child)| {
					let Node::ListItem(item) = child else {
						return self.block(child);
					};
					let content_sep = if node.spread || item.spread { "\n\n" } else { "\n" };
					let content = self.blocks(&item.children, content_sep);
					let marker = if node.ordered {
						let start = node.start.unwrap_or(1);
						if start == 1 {
							"+".into()
						} else {
							format!("{}.", start + index as u32)
						}
					} else {
						"-".into()
					};
					match indent(&content).strip_prefix("  ") {
						Some(body) => format!("{marker} {body}"),
						None => marker,
					}
				});
				items.join(item_sep)
			}
			Node::Math(node) => math::block_latex_to_typst(&node.value, 0).join("\n"),
			Node::Paragraph(node) => self.inline_children(&node.children),
			Node::Root(node) => self.blocks(&node.children, "\n\n"),
			Node::Table(node) => {
				let align = node
					.align
					.iter()
					.map(|a| match a {
						AlignKind::Left => "left",
						AlignKind::Right => "right",
						AlignKind::Center => "center",
						AlignKind::None => "auto",
					})
					.join(", ");
				let mut lines = vec![
					"#table(".into(),
					format!("  columns: {},", node.align.len()),
					format!("  align: ({align}),"),
					"  table.header(".into(),
				];
				let mut rows = node.children.iter();
				if let Some(header) = rows.next() {
					lines.push(indent(&indent(&self.block(header))));
				}
				lines.push("  ),".into());
				lines.extend(rows.map(|row| indent(&self.block(row))));
				lines.push(")".into());
				lines.join("\n")
			}
			Node::TableRow(node) => {
				format!("{},", node.children.iter().map(|cell| self.inline(cell)).join(", "))
			}
			Node::ThematicBreak(_) => "#line(length: 100%)".into(),
			other => {
				eprintln!("warning: unhandled markdown block node: {other:?}");
				match other.children() {
					Some(children) => self.blocks(children, "\n\n"),
					None => String::new(),
				}
			}
		}
	}

	fn inline_children(&self, children: &[Node]) -> String {
		self.inline_children_in(children, true, true, false)
	}

	/// Render inline children inside a Typst content block or delimiter.
	///
	/// - `children`: inline nodes to render
	/// - `in_link`: flatten nested links to their label text
	fn nested(&self, children: &[Node], in_link: bool) -> String {
		self.inline_children_in(children, true, false, in_link)
	}

	fn inline(&self, node: &Node) -> String {
		self.inline_children(std::slice::from_ref(node))
	}

	/// Render inline children while tracking the syntax context around them.
	///
	/// Nodes are processed left to right. The previous emitted character and
	/// the first character of the next text node drive word-boundary escaping
	/// and strong/emph shorthand decisions. After rendering a node that starts
	/// with `#`, a `;` is added when the following text would otherwise attach
	/// to the call.
	///
	/// - `at_line_start`: whether the first node starts a Typst line; updated from emitted newlines
	/// - `end_is_line_end`: whether the end of `children` is a line end, allowing a bare URL
	/// - `in_link`: flatten nested links to their label text
	fn inline_children_in(
		&self,
		children: &[Node],
		mut at_line_start: bool,
		end_is_line_end: bool,
		in_link: bool,
	) -> String {
		let mut out = String::new();
		for (index, node) in children.iter().enumerate() {
			let next_node = children.get(index + 1);
			let next_text = match next_node {
				Some(Node::Text(text)) => Some(text.value.as_str()),
				_ => None,
			};
			let next_char = next_text.and_then(|text| text.chars().next());
			let prev = out.chars().last();
			let bare_ok = match next_node {
				None => end_is_line_end,
				Some(Node::Text(text)) => text.value.chars().next().is_none_or(char::is_whitespace),
				Some(Node::Break(_)) => true,
				_ => false,
			};
			let mut piece = self.inline_node(node, prev, next_char, at_line_start, bare_ok, in_link);
			if piece.starts_with('#') && needs_semicolon(next_text) {
				piece.push(';');
			}
			if !piece.is_empty() {
				at_line_start = piece.ends_with('\n');
				out.push_str(&piece);
			}
		}
		out
	}

	/// Render one inline node as a Typst snippet without a trailing `;`.
	///
	/// Nested content is rendered through `nested`, which marks the start of
	/// a content block.
	///
	/// - `prev`: previous emitted character, for escaping and shorthand safety
	/// - `next`: first character of the following text node, for escaping and shorthand safety
	/// - `at_line_start`: whether text starts a Typst line
	/// - `bare_ok`: whether a bare URL link may end here
	/// - `in_link`: flatten nested links to their label text
	fn inline_node(
		&self,
		node: &Node,
		prev: Option<char>,
		next: Option<char>,
		at_line_start: bool,
		bare_ok: bool,
		in_link: bool,
	) -> String {
		match node {
			Node::Break(_) => " \\\n".into(),
			Node::Delete(node) => format!("#strike[{}]", self.nested(&node.children, in_link)),
			Node::Emphasis(node) => {
				let body = self.nested(&node.children, in_link);
				wrap('_', "emph", &body, prev, next)
			}
			Node::Html(node) => html_to_typst(&node.value),
			Node::Image(node) => self.image(&node.url),
			Node::ImageReference(node) => match self.definitions.get(&node.identifier) {
				Some(url) => self.image(url),
				None => {
					eprintln!("warning: unresolved image reference: {}", node.identifier);
					typ::escape_content(&node.alt)
				}
			},
			Node::InlineCode(node) => {
				if node.value.contains(['`', '\n']) {
					format!("#raw(\"{}\")", typ::escape_string(&node.value))
				} else {
					format!("`{}`", node.value)
				}
			}
			Node::InlineMath(node) => math::inline_latex_to_typst(&node.value),
			Node::Link(Link { children, .. }) | Node::LinkReference(LinkReference { children, .. }) if in_link => {
				self.nested(children, true)
			}
			Node::Link(node) => self.link(&node.url, &node.children, bare_ok),
			Node::LinkReference(node) => match self.definitions.get(&node.identifier) {
				Some(url) => self.link(url, &node.children, bare_ok),
				None => {
					eprintln!("warning: unresolved link reference: {}", node.identifier);
					self.nested(&node.children, in_link)
				}
			},
			Node::Strong(node) => {
				let body = self.nested(&node.children, in_link);
				wrap('*', "strong", &body, prev, next)
			}
			Node::TableCell(node) => format!("[{}]", self.nested(&node.children, in_link)),
			Node::Text(node) => typ::escape_content_inner(&node.value, prev, next, at_line_start),
			other => {
				eprintln!("warning: unhandled markdown inline node: {other:?}");
				match other.children() {
					Some(children) => self.nested(children, in_link),
					None => String::new(),
				}
			}
		}
	}

	fn link(&self, url: &str, children: &[Node], bare_ok: bool) -> String {
		let bare = bare_ok
			&& (url.starts_with("http://") || url.starts_with("https://"))
			&& !url.chars().any(char::is_whitespace)
			&& link_text(children).is_some_and(|text| text == url);
		if bare {
			url.to_string()
		} else {
			format!(
				"#link(\"{}\")[{}]",
				typ::escape_string(url),
				self.nested(children, true)
			)
		}
	}

	fn image(&self, url: &str) -> String {
		let path = if let Some(name) = url.strip_prefix("attachment:") {
			let Some(path) = self.attachments.get(name) else {
				eprintln!("warning: missing attachment: {name}");
				return String::new();
			};
			path.clone()
		} else if let Ok(parsed) = Url::parse(url)
			&& matches!(parsed.scheme(), "http" | "https")
		{
			let Some(path) = download_image(parsed) else {
				return format!("#link(\"{}\")[{}]", typ::escape_string(url), typ::escape_content(url));
			};
			path
		} else {
			url.to_string()
		};
		format!("#image(\"{}\")", typ::escape_string(&path))
	}
}

pub fn sha1(s: &str) -> String {
	let mut sha1 = Sha1::new();
	sha1.update(s);
	sha1.finalize().iter().fold(String::new(), |mut output, p| {
		write!(output, "{p:02x}").unwrap();
		output
	})
}

/// Download an image into the image directory and return its Typst path.
fn download_image(url: Url) -> Option<String> {
	println!("Downloading image from {url}");
	let mut response = match ureq::get(url.as_str())
		.config()
		.http_status_as_error(false)
		.build()
		.call()
	{
		Ok(r) => r,
		Err(e) => {
			eprintln!("warning: download image at {url} failed: {e}");
			return None;
		}
	};

	let img_bytes = match response.body_mut().read_to_vec() {
		Ok(bytes) => bytes,
		Err(e) => {
			eprintln!("warning: download image at {url} failed: {e}");
			return None;
		}
	};
	let content_type = match response
		.headers()
		.get("content-type")
		.and_then(|value| value.to_str().ok())
	{
		Some("image/png") => "png",
		Some("image/jpeg") => "jpg",
		Some("image/gif") => "gif",
		Some("image/svg+xml") => "svg",
		Some(c) => {
			eprintln!("warning: unsupported image format: {c}");
			return None;
		}
		None => {
			// Guess image format, not containing SVG
			match image::guess_format(&img_bytes) {
				Ok(image::ImageFormat::Png) => "png",
				Ok(image::ImageFormat::Jpeg) => "jpg",
				Ok(image::ImageFormat::Gif) => "gif",
				Ok(format) => {
					eprintln!("warning: unsupported image format: {format:?}");
					return None;
				}
				Err(e) => {
					eprintln!("warning: {e}");
					return None;
				}
			}
		}
	};

	let path = IMG_PATH
		.get()
		.unwrap()
		.join(format!("{}.{content_type}", sha1(url.as_str())));
	let mut file = File::create(&path).unwrap();
	file.write_all(&img_bytes).unwrap();
	println!("Downloaded image to {}", path.display());
	Some(typ::path(&path))
}

pub fn html_to_typst(html: &str) -> String {
	// TODO
	typ::escape_content(html)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn convert(md: &str) -> String {
		convert_with(md, HashMap::new())
	}

	fn convert_with(md: &str, attachments: HashMap<String, String>) -> String {
		let _ = crate::MATH.set(crate::Math::Builtin);
		md_to_typst(md, attachments)
	}

	#[test]
	fn heading_math() {
		assert_eq!(convert("## heading $math$"), "== heading $m a t h$\n")
	}

	#[test]
	fn block_math() {
		assert_eq!(convert("$$\nx\n$$"), "$ x $\n");
	}

	#[test]
	fn nested_block_math() {
		assert_eq!(convert("> $$\n> x\n> $$"), "#block-quote[\n  $ x $\n]\n");
	}

	/// Ensure all heading depths convert, including escaped h7.
	#[test]
	fn headings() {
		let md = "\
# h1
## h2
### h3
#### h4
##### h5
###### h6
####### h7
";
		assert_eq!(
			convert(md),
			r#"= h1

== h2

=== h3

==== h4

===== h5

====== h6

\#\#\#\#\#\#\# h7
"#
		);
	}

	/// Ensure inline formatting and nested emphasis convert correctly.
	#[test]
	fn inline_formatting() {
		let md = "\
**bold**
*italic*
***bold italic***
~~strike through~~
- ~~***Recursive***~~
- ***~~Recursive reversed~~***
";
		assert_eq!(
			convert(md),
			"\
*bold*
_italic_
_*bold italic*_
#strike[strike through]

- #strike[_*Recursive*_]
- _*#strike[Recursive reversed]*_
"
		);
	}

	#[test]
	fn inline_shorthand_and_escaping() {
		assert_eq!(convert("foo**bar**baz"), "foo#strong[bar]baz\n");
		assert_eq!(convert("**中**文"), "*中*文\n");
		assert_eq!(convert("**a**(b)"), "*a*(b)\n");
		assert_eq!(convert("x**a**(b)"), "x#strong[a];(b)\n");
		assert_eq!(convert("snake_case"), "snake_case\n");
		assert_eq!(convert("a - b + c = d / e"), "a - b + c = d / e\n");
		assert_eq!(convert("\\- item"), "\\- item\n");
		assert_eq!(convert("1\\. item"), "1\\. item\n");
		assert_eq!(convert("1. item"), "+ item\n");
		assert_eq!(convert("**- a**"), "*\\- a*\n");
		assert_eq!(convert("[- a](url)"), "#link(\"url\")[\\- a]\n");
		assert!(convert("| A |\n| --- |\n| - a |").contains("[\\- a]"));
	}

	#[test]
	fn links_and_code() {
		assert_eq!(
			convert("[link](https://example.com/a_b)"),
			"#link(\"https://example.com/a_b\")[link]\n"
		);
		assert_eq!(convert("<https://example.com/a_b>"), "https://example.com/a_b\n");
		assert_eq!(
			convert("https://example.com/a_b tail"),
			"https://example.com/a_b tail\n"
		);
		assert_eq!(
			convert("[https://example.com/a_b](https://example.com/a_b).(next)"),
			"#link(\"https://example.com/a_b\")[https:\\//example.com/a_b].(next)\n"
		);
		assert_eq!(convert("`code`"), "`code`\n");
		assert_eq!(convert("``a`b``"), "#raw(\"a`b\")\n");
		assert_eq!(convert("a `b` (c)"), "a `b` (c)\n");
	}

	#[test]
	fn images_and_references() {
		assert_eq!(convert("![](fig.png)"), "#image(\"fig.png\")\n");
		let mut attachments = HashMap::new();
		attachments.insert("a.png".to_string(), "img/a.png".to_string());
		assert_eq!(
			convert_with("![](attachment:a.png)", attachments),
			"#image(\"img/a.png\")\n"
		);
		assert_eq!(convert("![](attachment:missing.png)"), "\n");
		assert_eq!(convert("![alt][img]\n\n[img]: fig.png"), "#image(\"fig.png\")\n");
	}

	#[test]
	fn footnotes_and_references() {
		let md = "\
Here is a simple footnote[^1]. With some additional text after it[^2].

[^1]: https://www.example.com

[^2]: *some*
";
		assert_eq!(
			convert(md),
			"Here is a simple footnote#link(\"https://www.example.com\")[^1]. With some additional text after it#link(\"*some*\")[^2].\n"
		);
		assert_eq!(convert("[^1]: some *text*"), "\\[^1\\]: some _text_\n");
		assert_eq!(convert("missing[^nope]"), "missing\\[^nope\\]\n");
		assert_eq!(convert("[a][b]\n\n[b]: url"), "#link(\"url\")[a]\n");
		assert_eq!(convert("[a][b]\n\n[b]: first\n\n[b]: second"), "#link(\"first\")[a]\n");
	}

	#[test]
	fn nested_indent() {
		assert_eq!(convert("- outer\n  - inner"), "- outer\n  - inner\n");
		assert_eq!(
			convert("> - quoted\n>   - nested"),
			"#block-quote[\n  - quoted\n    - nested\n]\n"
		);
		assert_eq!(convert("- > quoted"), "- #block-quote[\n    quoted\n  ]\n");
		assert_eq!(convert("- ```\n  code\n  ```"), "- ```\n  code\n  ```\n");
	}

	/// Ensure deeply nested lists convert with stable indentation.
	#[test]
	fn nested_lists() {
		let md = "\
- list1
  - list2
    - list3
      - list4
        - list5
          - list6
            - list7
";
		assert_eq!(
			convert(md),
			"\
- list1
  - list2
    - list3
      - list4
        - list5
          - list6
            - list7
"
		);
	}

	/// Ensure deeply nested quotes convert with stable indentation.
	#[test]
	fn nested_quotes() {
		let md = "\
> aa
> aa
> > bb
> > bb
> > > cc
> > > cc
> > bb
> > bb
> aa
> aa
";
		assert_eq!(
			convert(md),
			"\
#block-quote[
  aa
  aa

  #block-quote[
    bb
    bb

    #block-quote[
      cc
      cc
      bb
      bb
      aa
      aa
    ]
  ]
]
"
		);
	}

	/// Ensure ordered and loose list variants convert correctly.
	#[test]
	fn list_variants() {
		let md = "\
1. Item
2. Item
3. Item
4. Item

5. c
6. c
";
		assert_eq!(
			convert(md),
			"\
+ Item

+ Item

+ Item

+ Item

+ c

+ c
"
		);
		assert_eq!(convert("3. a\n4. b"), "3. a\n4. b\n");
	}

	/// Ensure thematic breaks convert to Typst lines.
	#[test]
	fn thematic_breaks() {
		assert_eq!(convert("---\n***\n"), "#line(length: 100%)\n\n#line(length: 100%)\n");
	}

	/// Ensure fenced code blocks preserve language and whitespace.
	#[test]
	fn code_blocks() {
		let md = "\
~~~
code
~~~

```
int method() {
\treturn 2137;
}
```
";
		assert_eq!(
			convert(md),
			"\
```
code
```

```
int method() {
\treturn 2137;
}
```
"
		);
		assert_eq!(
			convert("````md\n```\ncode\n```\n````"),
			"````md\n```\ncode\n```\n````\n"
		);
	}

	#[test]
	fn table() {
		let table = "\
| Syntax test | Description | Test | XXX | XXX |
| ----------- | ----------- | ---- | --- | --- |
| Header      | Title       | AAAA | XXX | XXX |
| Header      | Title       | AAAA | XXX | XXX |
| Paragraph   | Text        | BBBB | XXX | XXX |";
		assert_eq!(
			convert(table),
			"\
#table(
  columns: 5,
  align: (auto, auto, auto, auto, auto),
  table.header(
    [Syntax test], [Description], [Test], [XXX], [XXX],
  ),
  [Header], [Title], [AAAA], [XXX], [XXX],
  [Header], [Title], [AAAA], [XXX], [XXX],
  [Paragraph], [Text], [BBBB], [XXX], [XXX],
)
"
		)
	}
}
