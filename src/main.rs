//! Checks eBraille publications, and shows what is in them.

use std::{env, path::Path, process::ExitCode};

use ebraille::{CellType, NavigationItem, Publication, Result, check};

const USAGE: &str = "\
Checks eBraille publications against eBraille 1.0, and shows what is in them.

Usage:
  ebraille check <publication>...
  ebraille info <publication>...

A publication is an .ebrl file or a folder.

check exits with 0 if there are no errors, 1 if there are, and 2 if a publication can't be read.";

fn main() -> ExitCode {
	let arguments: Vec<_> = env::args_os().skip(1).collect();
	let command = arguments.first().and_then(|command| command.to_str());
	let publications = arguments.get(1..).unwrap_or_default();
	let run: fn(&Path) -> Result<bool> = match command {
		Some("-h" | "--help" | "help") => {
			println!("{USAGE}");
			return ExitCode::SUCCESS;
		}
		Some("-V" | "--version") => {
			println!("ebraille {}", env!("CARGO_PKG_VERSION"));
			return ExitCode::SUCCESS;
		}
		Some("check") if !publications.is_empty() => print_report,
		Some("info") if !publications.is_empty() => print_info,
		_ => {
			eprintln!("{USAGE}");
			return ExitCode::from(2);
		}
	};
	let mut worst = 0;
	for path in publications.iter().map(Path::new) {
		if publications.len() > 1 {
			println!("{}", path.display());
		}
		let status = match run(path) {
			Ok(true) => 0,
			Ok(false) => 1,
			Err(error) => {
				eprintln!("{} can't be read: {error}", path.display());
				2
			}
		};
		worst = worst.max(status);
	}
	ExitCode::from(worst)
}

fn print_report(path: &Path) -> Result<bool> {
	let report = check(path)?;
	for finding in &report.findings {
		println!("{finding}");
	}
	let (errors, warnings) = (report.errors().count(), report.warnings().count());
	println!("{}, {}", counted(errors, "error"), counted(warnings, "warning"));
	Ok(report.passed())
}

fn print_info(path: &Path) -> Result<bool> {
	let mut publication = Publication::open(path)?;
	let package = publication.package().clone();
	let metadata = &package.metadata;
	let cells = metadata.cell_type().map(|cells| match cells {
		CellType::Six => "6 dots",
		CellType::Eight => "8 dots",
		CellType::SixAndEight => "mostly 6 dots, some 8",
		CellType::EightAndSix => "mostly 8 dots, some 6",
	});
	let joined = |values: Vec<&str>| values.join(", ");
	let rows = [
		("Title", metadata.title().unwrap_or_default().to_owned()),
		("Creator", joined(metadata.creators().collect())),
		("Language", joined(metadata.languages().collect())),
		("Braille code", joined(metadata.values("a11y:brailleSystem").collect())),
		("Cells", cells.unwrap_or_default().to_owned()),
		("Producer", joined(metadata.producers().collect())),
		("Tactile graphics", joined(metadata.tactile_graphics().collect())),
		("Renditions", publication.renditions().len().to_string()),
		("Content documents", package.reading_order().count().to_string()),
	];
	for (name, value) in rows.iter().filter(|(_, value)| !value.is_empty()) {
		println!("{name}: {value}");
	}
	let navigation = publication.navigation(&package)?;
	println!("Pages: {}", navigation.pages.len());
	if !navigation.contents.is_empty() {
		println!("Contents:");
		print_contents(&navigation.contents, 1);
	}
	Ok(true)
}

fn print_contents(items: &[NavigationItem], depth: usize) {
	for item in items {
		println!("{}{}", "  ".repeat(depth), item.label);
		print_contents(&item.children, depth + 1);
	}
}

fn counted(count: usize, noun: &str) -> String {
	format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}
