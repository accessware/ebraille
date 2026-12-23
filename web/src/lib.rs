//! What the web page needs of `ebraille`, in terms that JavaScript has.

use std::io::Cursor;

use ebraille::{Rule, Severity};
use wasm_bindgen::prelude::wasm_bindgen;

/// Something wrong with a publication.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
	/// Whether it is an error, and not a warning.
	pub error: bool,
	/// The file it is in.
	pub path: String,
	/// The line it is on, if it is on one.
	pub line: Option<u32>,
	/// What is wrong.
	pub message: String,
	/// How many times the file does this.
	pub count: usize,
	/// The rule's short name.
	pub rule: String,
	/// The section of the specification.
	pub section: String,
	/// The address of that section.
	pub url: String,
	/// All of it on one line, as the command-line tool writes it.
	pub text: String,
}

impl Problem {
	fn new(rule: Rule, path: String, line: Option<u32>, message: String, count: usize, text: String) -> Self {
		Self {
			error: rule.severity() == Severity::Error,
			path,
			line,
			message,
			count,
			rule: rule.id().to_owned(),
			section: rule.section().to_owned(),
			url: rule.url(),
			text,
		}
	}
}

/// Checks the packaged publication in `bytes`, which came from a file called `name`. One that can't be read is an error, which JavaScript gets as a thrown string.
#[wasm_bindgen]
pub fn check(name: &str, bytes: Vec<u8>) -> Result<Vec<Problem>, String> {
	let report = ebraille::check_reader(Cursor::new(bytes)).map_err(|error| error.to_string())?;
	let mut problems = Vec::new();
	if !name.ends_with(".ebrl") {
		// The library checks this only when it is given a path.
		let rule = Rule::FileExtension;
		let message = "a packaged publication needs the extension .ebrl";
		let text = format!("{}: {name}: {message} ({}, {})", rule.severity(), rule.section(), rule.id());
		problems.push(Problem::new(rule, name.to_owned(), None, message.to_owned(), 1, text));
	}
	problems.extend(report.findings.into_iter().map(|finding| {
		let text = finding.to_string();
		Problem::new(finding.rule, finding.path, finding.line, finding.message, finding.count, text)
	}));
	Ok(problems)
}

#[cfg(test)]
mod tests {
	use super::check;

	/// A ZIP file with nothing in it.
	const EMPTY: &[u8] = b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

	#[test]
	fn an_empty_book_is_reported_and_not_refused() {
		let problems = check("book.ebrl", EMPTY.to_vec()).unwrap();
		assert!(problems.iter().any(|problem| problem.error && problem.path == "package.opf"));
		assert!(problems.iter().all(|problem| problem.rule != "file-extension"));
	}

	#[test]
	fn the_extension_is_checked_as_the_library_does() {
		let path = std::env::temp_dir().join(format!("ebraille-web-{}.epub", std::process::id()));
		std::fs::write(&path, EMPTY).unwrap();
		let report = ebraille::check(&path);
		std::fs::remove_file(&path).unwrap();
		let expected: Vec<_> = report.unwrap().findings.iter().map(ToString::to_string).collect();
		let name = path.file_name().unwrap().to_str().unwrap();
		let texts: Vec<_> = check(name, EMPTY.to_vec()).unwrap().into_iter().map(|problem| problem.text).collect();
		assert_eq!(texts, expected);
	}

	#[test]
	fn a_file_that_is_not_a_zip_is_refused() {
		assert!(check("book.ebrl", b"braille".to_vec()).unwrap_err().contains("ZIP"));
	}
}
