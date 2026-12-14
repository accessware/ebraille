use std::collections::HashMap;

use super::{Checker, Rule};
use crate::{
	Error, Result,
	container::{self, CONTAINER, ENTRY_PAGE, PACKAGE},
};

const ENCRYPTION: &str = "META-INF/encryption.xml";

impl Checker<'_> {
	/// Checks the files themselves, and gives the path of the package document.
	pub fn file_set(&mut self) -> Result<String> {
		if !self.files.mimetype_ok() {
			let message = "has to be the first file, uncompressed, and hold only application/epub+zip";
			self.report.add(Rule::Mimetype, "mimetype", None, message);
		}
		let path = self.container()?;
		for name in [PACKAGE, ENTRY_PAGE] {
			if !self.files.contains(name) {
				self.report.add(Rule::RequiredFile, name, None, "isn't in the publication root");
			}
		}
		self.file_names();
		if let Some(text) = self.text(ENCRYPTION, Rule::Encoding)?
			&& text.contains("http://www.idpf.org/2008/embedding")
		{
			self.report.add(Rule::FontObfuscation, ENCRYPTION, None, "obfuscates fonts");
		}
		Ok(path)
	}

	fn container(&mut self) -> Result<String> {
		if self.files.is_packaged() && !self.files.contains(CONTAINER) {
			self.report.add(Rule::Container, CONTAINER, None, "is missing");
		}
		let renditions = match container::renditions(self.files) {
			Ok(renditions) => renditions,
			Err(Error::Xml { source, .. }) => {
				self.malformed(CONTAINER, &source);
				return Ok(PACKAGE.to_owned());
			}
			Err(Error::NotUtf8(_)) => {
				self.report.add(Rule::Encoding, CONTAINER, None, "isn't UTF-8");
				return Ok(PACKAGE.to_owned());
			}
			Err(error) => return Err(error),
		};
		let Some(first) = renditions.into_iter().next() else {
			self.report.add(Rule::Container, CONTAINER, None, "names no package document");
			return Ok(PACKAGE.to_owned());
		};
		if first.path != PACKAGE {
			self.report.add(Rule::Container, CONTAINER, None, format!("names \"{}\" first, not {PACKAGE}", first.path));
		}
		if let Some(mode) = first.access_mode.filter(|mode| mode != "tactile") {
			let message = format!("gives the default rendition the access mode \"{mode}\", not \"tactile\"");
			self.report.add(Rule::DefaultRendition, CONTAINER, None, message);
		}
		Ok(if self.files.contains(&first.path) { first.path } else { PACKAGE.to_owned() })
	}

	fn file_names(&mut self) {
		let mut seen: HashMap<String, &str> = HashMap::new();
		for path in self.files.paths() {
			if let Some(problem) = name_problem(path) {
				self.report.add(Rule::FileName, path, None, problem);
			}
			if let Some(other) = seen.insert(path.to_lowercase(), path) {
				self.report.add(Rule::FileName, path, None, format!("differs from \"{other}\" only by case"));
			}
		}
	}
}

/// What EPUB 3's rules for file names say is wrong with a path.
fn name_problem(path: &str) -> Option<String> {
	if path.len() > 65535 {
		return Some("has a path longer than 65535 bytes".to_owned());
	}
	for name in path.split('/') {
		if name.is_empty() || name == "." || name == ".." {
			return Some("has an empty or relative part in its path".to_owned());
		}
		if name.len() > 255 {
			return Some("has a name longer than 255 bytes".to_owned());
		}
		if name.ends_with('.') {
			return Some("has a name that ends with a full stop".to_owned());
		}
		if let Some(c) = name.chars().find(|&c| is_forbidden(c)) {
			return Some(format!("has the forbidden character U+{:04X} in its name", u32::from(c)));
		}
	}
	None
}

fn is_forbidden(c: char) -> bool {
	let noncharacter = u32::from(c) & 0xFFFE == 0xFFFE || matches!(c, '\u{FDD0}'..='\u{FDEF}');
	let private = matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFF}');
	let special = matches!(c, '\u{FFF0}'..='\u{FFFF}' | '\u{E0000}'..='\u{E0FFF}');
	"\"*:<>?\\|".contains(c) || c.is_control() || noncharacter || private || special
}

#[cfg(test)]
mod tests {
	use super::name_problem;

	#[test]
	fn knows_names_some_systems_refuse() {
		for path in ["ebraille/one.html", "a b/⠁.png", ".hidden"] {
			assert_eq!(name_problem(path), None, "{path}");
		}
		for path in ["a:b", "what?.html", "a//b", "../a", "a./b", "a\u{7F}", "a\\b", &"x".repeat(256)] {
			assert!(name_problem(path).is_some(), "{path}");
		}
	}
}
