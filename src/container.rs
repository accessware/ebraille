use crate::{
	Result,
	files::Files,
	xml::{self, RENDITION},
};

pub const CONTAINER: &str = "META-INF/container.xml";
pub const PACKAGE: &str = "package.opf";
pub const ENTRY_PAGE: &str = "index.html";

/// One version of the book, such as its braille or its print. The first is the one to read by default.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Rendition {
	/// The path of its package document.
	pub path: String,
	/// How it is read: `tactile` for braille, `textual` for print. Often missing.
	pub access_mode: Option<String>,
	/// Its language.
	pub language: Option<String>,
	/// A name for it, to show the reader.
	pub label: Option<String>,
}

impl Rendition {
	fn braille() -> Self {
		Self { path: PACKAGE.to_owned(), access_mode: None, language: None, label: None }
	}
}

/// The renditions `container.xml` names. Without that file, there is one, in the place eBraille fixes for it.
pub fn renditions(files: &mut Files) -> Result<Vec<Rendition>> {
	if !files.contains(CONTAINER) {
		return Ok(vec![Rendition::braille()]);
	}
	let text = files.read_text(CONTAINER)?;
	let document = xml::parse(CONTAINER, &text)?;
	Ok(document
		.descendants()
		.filter(|node| node.is_element() && node.tag_name().name() == "rootfile")
		.filter_map(|node| {
			let rendition = |name| node.attribute((RENDITION, name)).map(str::to_owned);
			Some(Rendition {
				path: node.attribute("full-path")?.to_owned(),
				access_mode: rendition("accessMode"),
				language: rendition("language"),
				label: rendition("label"),
			})
		})
		.collect())
}
