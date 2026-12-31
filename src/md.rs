use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write;
use std::sync::{LazyLock, Mutex};

use itertools::Itertools;
use markdown::mdast::{AlignKind, Node};
use markdown::{Constructs, ParseOptions, to_mdast};
use sha1::{Digest, Sha1};
use url::Url;

use crate::{IMG_PATH, math, typ};

static FOOTNOTE_DEFINITIONS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
/// <name in attachments, file path>
static ATTACHMENTS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn md_to_typst(md: &str, attachments: HashMap<String, String>) -> String {
	let tree = to_mdast(
		md,
		&ParseOptions {
			constructs: Constructs {
				math_flow: true,
				math_text: true,
				..Constructs::gfm()
			},
			..Default::default()
		},
	)
	.unwrap();

	// Write tree to debug file
	// let mut file = File::create("debug.txt").unwrap();
	// file.write_all(format!("{:#?}", tree).as_bytes()).unwrap();
	{
		let mut w_fd = FOOTNOTE_DEFINITIONS.lock().unwrap();
		*w_fd = footnote_grep(&tree);

		let mut w_a = ATTACHMENTS.lock().unwrap();
		*w_a = attachments;
	}
	ast_parse(&tree, 0).join("\n") + "\n"
}

/// Split text into lines and indent every non-empty line.
fn indented_lines(text: &str, level: usize) -> Vec<String> {
	let pad = crate::indent(level);
	text.split('\n')
		.map(|line| {
			if line.is_empty() {
				String::new()
			} else {
				format!("{pad}{line}")
			}
		})
		.collect()
}

/// Render a sequence of inline AST nodes.
fn inline_children(children: &[Node]) -> String {
	children.iter().map(inline_parse).join("")
}

/// Render a block AST node into indented output lines.
fn ast_parse(node: &Node, level: usize) -> Vec<String> {
	let pad = crate::indent(level);
	match node {
		Node::Blockquote(node) => {
			let mut lines = vec![format!("{pad}#block-quote[")];
			for child in &node.children {
				lines.extend(ast_parse(child, level + 1));
			}
			lines.push(format!("{pad}]"));
			lines
		}
		Node::Code(node) => {
			let mut lines = vec![format!("{pad}```{}", node.lang.as_deref().unwrap_or_default())];
			lines.extend(indented_lines(&node.value, level));
			lines.push(format!("{pad}```"));
			lines
		}
		Node::FootnoteDefinition(_) => Vec::new(),
		Node::Heading(node) => {
			let mut lines = indented_lines(
				&format!(
					"{} {}",
					"=".repeat(node.depth as usize),
					inline_children(&node.children)
				),
				level,
			);
			lines.push(String::new());
			lines
		}
		Node::Html(node) => indented_lines(&html_to_typst(&node.value), level),
		Node::List(node) => {
			let marker = if node.ordered { '+' } else { '-' };
			let child_pad = crate::indent(level + 1);
			let mut lines = Vec::new();
			for child in &node.children {
				let mut item = ast_parse(child, level + 1).into_iter();
				let first = item.next().unwrap_or_default();
				let first = first.strip_prefix(&child_pad).unwrap_or(&first);
				let sep = if first.is_empty() { "" } else { " " };
				lines.push(format!("{pad}{marker}{sep}{first}"));
				lines.extend(item);
				if node.spread {
					lines.push(String::new());
				}
			}
			lines
		}
		Node::ListItem(node) => node.children.iter().flat_map(|child| ast_parse(child, level)).collect(),
		Node::Math(node) => math::block_latex_to_typst(&node.value, level),
		Node::Paragraph(node) => indented_lines(&inline_children(&node.children), level),
		Node::Root(node) => node.children.iter().flat_map(|child| ast_parse(child, level)).collect(),
		Node::Table(node) => {
			let inner = crate::indent(level + 1);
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
				format!("{pad}#table("),
				format!("{inner}columns: {},", node.align.len()),
				format!("{inner}align: ({align}),"),
				format!("{inner}table.header("),
			];
			let mut rows = node.children.iter();
			if let Some(header) = rows.next() {
				lines.extend(ast_parse(header, level + 2));
			}
			lines.push(format!("{inner}),"));
			lines.extend(rows.flat_map(|row| ast_parse(row, level + 1)));
			lines.push(format!("{pad})"));
			lines.push(String::new());
			lines
		}
		Node::TableRow(node) => vec![format!("{pad}{},", node.children.iter().map(inline_parse).join(", "))],
		Node::ThematicBreak(_) => vec![format!("{pad}#line(length: 100%)")],
		_ => unreachable!(),
	}
}

/// Render an inline AST node as a single string.
fn inline_parse(node: &Node) -> String {
	match node {
		Node::Break(_) => "\n".into(),
		Node::Delete(node) => format!("#strike[{}]", inline_children(&node.children)),
		Node::Emphasis(node) => format!("#emph[{}]", inline_children(&node.children)),
		Node::FootnoteReference(node) => {
			let id = &node.identifier;
			if let Some(link) = FOOTNOTE_DEFINITIONS.lock().unwrap().get(id) {
				format!("#link(\"{link}\")[^{id}]")
			} else {
				format!("[^{id}]")
			}
		}
		Node::Html(node) => html_to_typst(&node.value),
		Node::Image(node) => match Url::parse(&node.url) {
			Ok(url) => match url.scheme() {
				"http" | "https" => format!("#image(\"{}\")", download_image(url)),
				_ => {
					let name = node.url.strip_prefix("attachment:").unwrap();
					let a = ATTACHMENTS.lock().unwrap();
					if let Some(path) = a.get(name) {
						format!("#image(\"{path}\")")
					} else {
						String::new()
					}
				}
			},
			Err(_) => {
				let name = node.url.strip_prefix("attachment:").unwrap();
				if let Some(path) = ATTACHMENTS.lock().unwrap().get(name) {
					format!("#image(\"{path}\")")
				} else {
					String::new()
				}
			}
		},
		Node::InlineCode(node) => format!("`{}`", node.value),
		Node::InlineMath(node) => math::inline_latex_to_typst(&node.value),
		Node::Link(node) => format!("#link(\"{}\")[{}]", node.url, inline_children(&node.children)),
		Node::Strong(node) => format!("*{}*", inline_children(&node.children)),
		Node::TableCell(node) => format!("[{}]", inline_children(&node.children)),
		Node::Text(node) => typ::escape_content(&node.value),
		_ => unreachable!(),
	}
}

/// Collect all footnote definitions in an AST subtree.
fn footnote_grep(node: &Node) -> HashMap<String, String> {
	let mut definitions: HashMap<String, String> = HashMap::new();
	match node {
		Node::FootnoteDefinition(node) => {
			let mut item = String::new();
			for child in &node.children {
				item = footnote_def_parse(child);
			}
			definitions.insert(node.identifier.clone(), item);
		}
		_ => {
			if let Some(children) = node.children() {
				for child in children {
					let mut d = footnote_grep(child);
					definitions.extend(d.drain());
				}
			}
		}
	}
	definitions
}

/// Extract plain text from a footnote definition node.
fn footnote_def_parse(node: &Node) -> String {
	match node {
		Node::Paragraph(node) => node.children.iter().map(footnote_def_parse).join(""),
		Node::Text(node) => node.value.to_owned(),
		Node::Link(node) => node.url.to_owned(),
		_ => unreachable!("footnote_def_parse unhandled node: {:?}\n", node),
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

/// Download an image into the image directory and return its Typst path or URL.
fn download_image(url: Url) -> String {
	println!("Downloading image from {url}");
	let mut response = match ureq::get(url.as_str())
		.config()
		.http_status_as_error(false)
		.build()
		.call()
	{
		Ok(r) => r,
		Err(e) => {
			println!("Download image at {url} failed: {e}");
			return url.as_str().to_string();
		}
	};

	let img_bytes = match response.body_mut().read_to_vec() {
		Ok(bytes) => bytes,
		Err(e) => {
			println!("Download image at {url} failed: {e}");
			return url.as_str().to_string();
		}
	};
	let content_type = match response.headers().get("content-type").map(|v| v.to_str().unwrap()) {
		Some("image/png") => "png",
		Some("image/jpeg") => "jpg",
		Some("image/gif") => "gif",
		Some("image/svg+xml") => "svg",
		Some(c) => {
			println!("Unsupported image format: {c}");
			return url.as_str().to_string();
		}
		None => {
			// guess image format, not containing svg
			match image::guess_format(&img_bytes) {
				Ok(format) => match format {
					image::ImageFormat::Png => "png",
					image::ImageFormat::Jpeg => "jpg",
					image::ImageFormat::Gif => "gif",
					_ => {
						println!("Unsupported image format: {format:?}");
						return url.as_str().to_string();
					}
				},
				Err(e) => {
					eprintln!("{e}");
					return url.as_str().to_string();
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
	typ::path(&path)
}

pub fn html_to_typst(html: &str) -> String {
	// TODO
	typ::escape_content(html)
}

#[cfg(test)]
mod tests {
	use super::*;

	static TEST_LOCK: Mutex<()> = Mutex::new(());

	/// Convert Markdown while serializing tests that share global state.
	fn convert(md: &str) -> String {
		let _guard = TEST_LOCK.lock().unwrap();
		let _ = crate::MATH.set(crate::Math::Builtin);
		md_to_typst(md, HashMap::new())
	}

	#[test]
	fn heading_math() {
		assert_eq!(convert("## heading $math$"), "== heading $m a t h$\n\n")
	}

	#[test]
	fn block_math() {
		assert_eq!(convert("$$\nx\n$$"), "$ x $\n");
	}

	#[test]
	fn nested_block_math() {
		assert_eq!(convert("> $$\n> x\n> $$"), "#block-quote[\n  $ x $\n]\n");
	}

	#[test]
	fn mdast() {
		let md = "$$\n\\LaTeX\n$$\n$\\KaTeX$";
		println!(
			"{:#?}",
			to_mdast(
				md,
				&ParseOptions {
					constructs: Constructs {
						math_flow: true,
						math_text: true,
						..Constructs::gfm()
					},
					..Default::default()
				}
			)
			.unwrap()
		);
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
#emph[italic]
#emph[*bold italic*]
#strike[strike through]
- #strike[#emph[*Recursive*]]
- #emph[*#strike[Recursive reversed]*]
"
		);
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
	}

	/// Ensure thematic breaks convert to Typst lines.
	#[test]
	fn thematic_breaks() {
		assert_eq!(convert("---\n***\n"), "#line(length: 100%)\n#line(length: 100%)\n");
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
	}

	/// Ensure footnote definitions and unresolved references convert correctly.
	#[test]
	fn footnotes() {
		let md = "\
Here is a simple footnote[^1]. With some additional text after it[^2].

[^1]: https://www.example.com

[^2]: ./out.typ no
";
		assert_eq!(
			convert(md),
			r#"Here is a simple footnote#link("https://www.example.com")[^1]. With some additional text after it#link("./out.typ no")[^2].
"#
		);
		assert_eq!(convert("missing[^nope]"), "missing[^nope]\n");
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
