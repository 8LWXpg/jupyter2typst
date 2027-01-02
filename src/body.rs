use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::sync::OnceLock;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use itertools::Itertools;
use serde_json::Value;

use crate::{IMG_PATH, katex, md, typ};

static LANG: OnceLock<String> = OnceLock::new();
static TEMPLATE: &str = "#import \"template.typ\": *\n#show: template\n\n";

pub fn ipynb_parse(json: Value) -> String {
	// https://nbformat.readthedocs.io/en/latest/format_description.html
	let mut output = String::from(TEMPLATE);
	LANG.set(json["metadata"]["language_info"]["name"].as_str().unwrap().into())
		.unwrap();

	for cell in json["cells"].as_array().unwrap() {
		// attachments
		let mut attachments: HashMap<String, String> = HashMap::new();
		if let Some(item) = cell["attachments"].as_object() {
			for (name, value) in item {
				let extension = name.split('.').next_back().unwrap();
				let content = value[format!("image/{extension}")].as_str().unwrap();
				let file_path = IMG_PATH
					.get()
					.unwrap()
					.join(format!("{}.{}", md::sha1(content), extension));
				let mut file = File::create(&file_path).unwrap();
				file.write_all(&STANDARD.decode(content).unwrap()).unwrap();
				attachments.insert(name.clone(), typ::path(&file_path));
			}
		};

		// source and output
		output += &format!(
			"#block[\n{}]\n",
			match cell["cell_type"].as_str().unwrap() {
				"markdown" => md::md_to_typst(
					&cell["source"]
						.as_array()
						.unwrap()
						.iter()
						.map(|v| v.as_str().unwrap())
						.join(""),
					attachments,
				),
				"code" => format!(
					"{}]\n#block[\n{}",
					code_parse(
						&cell["source"]
							.as_array()
							.unwrap()
							.iter()
							.map(|v| v.as_str().unwrap())
							.join(""),
						cell["execution_count"].as_i64().unwrap_or_default(),
					),
					code_output_parse(&cell["outputs"]),
				),
				_ => "".into(),
			},
		);
	}

	output
}

fn code_parse(code: &str, count: i64) -> String {
	format!(
		"#code-block(\"{}\"\n, lang: \"{}\", count: {})\n",
		typ::escape_string(code),
		LANG.get().unwrap(),
		count
	)
}

// SageMath includes a framed text representation alongside its HTML table.
// Only convert complete grids; keep other output in the normal result block.
fn framed_table(text: &str) -> Option<String> {
	let mut lines = text.lines();
	let border = lines.next()?;
	let widths: Vec<_> = border
		.strip_prefix('+')?
		.strip_suffix('+')?
		.split('+')
		.map(str::len)
		.collect();
	if widths.iter().any(|&width| width < 2) || !border.bytes().all(|c| matches!(c, b'+' | b'-')) {
		return None;
	}

	let mut table = format!("#table(\n  columns: {},\n", widths.len());
	let mut rows = 0;
	while let Some(line) = lines.next() {
		let cells: Vec<_> = line.strip_prefix('|')?.strip_suffix('|')?.split('|').collect();
		if cells.len() != widths.len()
			|| cells
				.iter()
				.zip(&widths)
				.any(|(cell, &width)| cell.chars().count() != width)
		{
			return None;
		}
		let values = cells
			.iter()
			.map(|cell| format!("\"{}\"", typ::escape_string(cell.trim())))
			.join(", ");
		let separator = lines.next()?;
		if separator == border {
			table += &format!("  {values},\n");
		} else if rows == 0 && separator == border.replace('-', "=") {
			table += &format!("  table.header({values}),\n");
		} else {
			return None;
		}
		rows += 1;
	}
	if rows < 2 {
		return None;
	}
	Some(table + ")\n")
}

fn code_output_parse(outputs: &Value) -> String {
	let img_path = IMG_PATH.get().unwrap();

	outputs
		.as_array()
		.unwrap()
		.iter()
		.map(|output| {
			match output["output_type"].as_str().unwrap() {
				"stream" => format!(
					"#result-block(\"{}\")\n",
					output["text"]
						.as_array()
						.unwrap()
						.iter()
						.map(|v| v.as_str().unwrap())
						.join("")
				),
				"display_data" | "execute_result" => {
					let data = &output["data"];
					if let Some(img) = data["image/svg+xml"].as_array() {
						fs::create_dir_all(img_path).unwrap();
						let content = img.iter().map(|v| v.as_str().unwrap()).join("");
						let file_path = img_path.join(format!("{}.svg", md::sha1(&content)));
						let mut file = File::create(&file_path).unwrap();
						file.write_all(content.as_bytes()).unwrap();
						format!("#image(\"./{}\")\n", typ::path(&file_path))
					} else if let Some(img) = data["image/png"].as_str() {
						// base 64 image data
						fs::create_dir_all(img_path).unwrap();
						let file_path = img_path.join(format!("{}.png", md::sha1(img)));
						let mut file = File::create(&file_path).unwrap();
						file.write_all(&STANDARD.decode(img).unwrap()).unwrap();
						format!("#image(\"./{}\")\n", typ::path(&file_path))
					} else if let Some(text) = data["text/plain"]
						.as_array()
						.map(|parts| parts.iter().map(|v| v.as_str().unwrap()).join(""))
						.or_else(|| data["text/plain"].as_str().map(str::to_owned))
					{
						framed_table(&text)
							.unwrap_or_else(|| format!("#result-block(\"{}\")\n", typ::escape_string(&text)))
					} else if let Some(text) = data["text/latex"].as_array() {
						katex::text_to_typst(&text.iter().map(|v| v.as_str().unwrap()).join("").replace("$$", "$"))
							.unwrap()
					} else if let Some(text) = data["text/html"].as_array() {
						md::html_to_typst(text.iter().map(|v| v.as_str().unwrap()).join("").as_str())
					} else {
						"".into()
					}
				}
				"error" => format!(
					"#result-block(\"{}\")\n",
					output["traceback"]
						.as_array()
						.unwrap()
						.iter()
						.map(|v| v.as_str().unwrap())
						.join("\n"),
				),
				other => unreachable!("unhandled output type: {other}\n"),
			}
		})
		.join("")
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn render(kind: &str, text: Value) -> String {
		IMG_PATH.get_or_init(|| "img".into());
		code_output_parse(&json!([{
			"output_type": kind,
			"data": { "text/plain": text, "text/html": ["<table>...</table>"] }
		}]))
	}

	#[test]
	fn sage_table_uses_header_and_rows() {
		let result = render(
			"execute_result",
			json!([
				"+---------+-----+---------------+\n",
				"| Name    | Age | City          |\n",
				"+=========+=====+===============+\n",
				"| Alice   | 25  | New York      |\n",
				"+---------+-----+---------------+\n",
				"| Bob     | 30  | San Francisco |\n",
				"+---------+-----+---------------+"
			]),
		);
		assert_eq!(
			result,
			concat!(
				"#table(\n  columns: 3,\n",
				"  table.header(\"Name\", \"Age\", \"City\"),\n",
				"  \"Alice\", \"25\", \"New York\",\n",
				"  \"Bob\", \"30\", \"San Francisco\",\n)\n"
			)
		);
	}

	#[test]
	fn table_cells_are_literal_strings() {
		let result = render(
			"display_data",
			json!("+-----+---+\n| #x  |   |\n+-----+---+\n| a\"b | \\ |\n+-----+---+\n"),
		);
		assert_eq!(
			result,
			"#table(\n  columns: 2,\n  \"#x\", \"\",\n  \"a\\\"b\", \"\\\\\",\n)\n"
		);
	}

	#[test]
	fn ordinary_text_and_incomplete_grids_stay_plain() {
		for text in [
			"ordinary text",
			"+---+---+\n| a | b |",
			"+---+---+\n| a |\n+---+---+",
			"+---+\n| a |\n+---+\nextra",
			"+---+\n| a |\n+---+",
		] {
			let result = render("execute_result", json!([text]));
			assert_eq!(result, format!("#result-block(\"{text}\")\n"));
		}
	}
}
