macro_rules! warn {
	($($arg:tt)*) => { eprintln!("warning: {}", format_args!($($arg)*)) };
}

macro_rules! info {
	($($arg:tt)*) => { println!("info: {}", format_args!($($arg)*)) };
}

#[allow(unused_macros)]
#[cfg(debug_assertions)]
macro_rules! debug {
	($($arg:tt)*) => { println!("debug: {}", format_args!($($arg)*)) };
}

#[allow(unused_macros)]
#[cfg(not(debug_assertions))]
macro_rules! debug {
	($($arg:tt)*) => {};
}

mod body;
mod katex;
mod math;
mod md;
mod typ;

use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::{PathBuf, absolute};
use std::sync::OnceLock;

use clap::{Parser, ValueEnum};
use serde_json::Value;

#[derive(Parser)]
#[command(about = "Convert a Jupyter Notebook to Typst document")]
struct Args {
	/// the input file
	input: PathBuf,

	/// the output file path (without extension)
	#[arg(short, long)]
	output: Option<PathBuf>,

	/// the output image path, defaults to "img"
	#[arg(short, long, default_value = "img")]
	img_path: PathBuf,

	/// how to handle math in markdown
	#[arg(short, long, value_enum, default_value_t = Math::Builtin)]
	math: Math,
}

#[derive(Clone, Debug, ValueEnum)]
enum Math {
	/// convert to Typst math
	Builtin,
	/// wrap in `#mitex()` block
	Mitex,
}

const INDENT: &str = "  ";

fn indent(level: usize) -> String {
	INDENT.repeat(level)
}

static IMG_PATH: OnceLock<PathBuf> = OnceLock::new();
static MATH: OnceLock<Math> = OnceLock::new();

fn main() {
	let args = Args::parse();
	IMG_PATH.set(args.img_path).unwrap();
	MATH.set(args.math).unwrap();

	let json: Value = match args.input.extension().and_then(|s| s.to_str()) {
		Some("ipynb") => {
			let contents = fs::read_to_string(&args.input).expect("Failed to read file");
			serde_json::from_str(&contents).expect("Failed to parse JSON")
		}
		_ => panic!("Invalid file extension"),
	};

	let abs_path = absolute(&args.input).expect("Failed to get absolute path");
	env::set_current_dir(abs_path.parent().unwrap()).expect("Failed to set current directory");
	fs::create_dir_all(IMG_PATH.get().unwrap()).expect("Failed to create image directory");
	let output = body::ipynb_parse(json);

	let out_file = args
		.output
		.unwrap_or_else(|| PathBuf::from(args.input.file_stem().expect("Failed to get file stem")));
	let mut file = File::create(format!("{}.typ", out_file.display())).expect("Failed to create/open file");
	file.write_all(output.as_bytes()).expect("Failed to write file");
}
