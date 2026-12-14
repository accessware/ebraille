use std::collections::HashMap;

use roxmltree::{Document, Node};

use crate::{
	BrailleCode, Error, Reference, Result,
	xml::{self, DC, Lines, OPF},
};

/// The media type of eBraille content documents.
pub const XHTML_TYPE: &str = "application/xhtml+xml";

/// A package document: what the book is, the files it is made of, and the order to read them in.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Package {
	/// The package document's path.
	pub path: String,
	/// The EPUB version, `3.0` in every eBraille publication.
	pub version: Option<String>,
	/// The `id` of the identifier that is the publication's own.
	pub unique_identifier: Option<String>,
	/// What the book is.
	pub metadata: Metadata,
	/// The files the book is made of.
	pub manifest: Vec<ManifestItem>,
	/// The order to read them in.
	pub spine: Vec<SpineItem>,
}

/// The metadata of a [`Package`], in the order it is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Metadata {
	/// Every Dublin Core element and `meta` property.
	pub entries: Vec<MetadataEntry>,
}

/// One piece of metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MetadataEntry {
	/// Its name with a prefix, such as `dc:title` or `a11y:brailleSystem`.
	pub name: String,
	/// Its text, with runs of white space as one space.
	pub value: String,
	/// Its own `id`.
	pub id: Option<String>,
	/// The `id` of the entry or file it describes, or `None` when it describes the publication.
	pub refines: Option<String>,
	/// The line it starts on in the package document.
	pub line: Option<u32>,
}

/// A file of the book.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ManifestItem {
	/// Its `id` in the package document.
	pub id: String,
	/// Where the file is.
	pub location: Reference,
	/// Its media type, such as `application/xhtml+xml`.
	pub media_type: String,
	/// What is special about it, such as `nav` or `svg`.
	pub properties: Vec<String>,
	/// The `id` of the media overlay that narrates it.
	pub media_overlay: Option<String>,
}

/// A content document in the reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SpineItem {
	/// The `id` of its [`ManifestItem`].
	pub idref: String,
	/// Whether it is part of the main text, and not something read on its own, such as a note.
	pub linear: bool,
	/// What is special about how it is shown.
	pub properties: Vec<String>,
}

/// The sizes of braille cell a book uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellType {
	/// Only 6-dot cells.
	Six,
	/// Only 8-dot cells.
	Eight,
	/// Both, mostly 6-dot.
	SixAndEight,
	/// Both, mostly 8-dot.
	EightAndSix,
}

impl CellType {
	pub(crate) fn parse(value: &str) -> Option<Self> {
		match value.split(',').map(str::trim).collect::<Vec<_>>()[..] {
			["6"] => Some(Self::Six),
			["8"] => Some(Self::Eight),
			["6", "8"] => Some(Self::SixAndEight),
			["8", "6"] => Some(Self::EightAndSix),
			_ => None,
		}
	}
}

impl Metadata {
	/// The values of a property that describe the publication itself, and not another entry.
	pub fn values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
		self.about_publication(name).map(|entry| entry.value.as_str())
	}

	/// The entries describing the one with this `id`, such as the role of a creator.
	pub fn refining<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a MetadataEntry> {
		self.entries.iter().filter(move |entry| {
			entry.refines.as_deref().is_some_and(|refines| refines.strip_prefix('#').unwrap_or(refines) == id)
		})
	}

	/// The book's main title.
	#[must_use]
	pub fn title(&self) -> Option<&str> {
		self.values("dc:title").find(|title| !title.is_empty())
	}

	/// The authors, editors and others who made the book.
	pub fn creators(&self) -> impl Iterator<Item = &str> {
		self.values("dc:creator")
	}

	/// The languages, such as `en-Brai-US`. The first is the main one.
	pub fn languages(&self) -> impl Iterator<Item = &str> {
		self.values("dc:language")
	}

	/// The braille codes, the most used first, leaving out any that isn't written as the registry asks. Their text is in `values("a11y:brailleSystem")`.
	pub fn braille_codes(&self) -> impl Iterator<Item = BrailleCode> {
		self.values("a11y:brailleSystem").filter_map(|code| code.parse().ok())
	}

	/// The sizes of braille cell the book uses.
	#[must_use]
	pub fn cell_type(&self) -> Option<CellType> {
		self.values("a11y:brailleCellType").find_map(CellType::parse)
	}

	/// Those who made the braille.
	pub fn producers(&self) -> impl Iterator<Item = &str> {
		self.values("a11y:producer")
	}

	/// Whether the braille holds the whole of the original book.
	#[must_use]
	pub fn is_complete(&self) -> Option<bool> {
		self.values("a11y:completeTranscription").find_map(|value| value.parse().ok())
	}

	/// The formats of the tactile graphics, the most used first: `JPG`, `PNG`, `SVG` or `PDF`.
	pub fn tactile_graphics(&self) -> impl Iterator<Item = &str> {
		let formats = self.values("a11y:tactileGraphics").flat_map(|value| value.split(',').map(str::trim));
		formats.filter(|format| ["JPG", "PNG", "SVG", "PDF"].contains(format))
	}

	/// The fewest cells a line needs for the book to show properly.
	#[must_use]
	pub fn minimum_cells(&self) -> Option<u32> {
		self.values("a11y:minimumCells").find_map(|value| value.parse().ok())
	}

	/// The fewest lines a page needs for the book to show properly.
	#[must_use]
	pub fn minimum_lines(&self) -> Option<u32> {
		self.values("a11y:minimumLines").find_map(|value| value.parse().ok())
	}

	pub(crate) fn about_publication<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a MetadataEntry> {
		self.entries.iter().filter(move |entry| entry.name == name && entry.refines.is_none())
	}
}

impl ManifestItem {
	/// Whether it has a property, such as `nav`.
	#[must_use]
	pub fn has_property(&self, property: &str) -> bool {
		self.properties.iter().any(|item| item == property)
	}
}

impl Package {
	pub(crate) fn parse(path: &str, text: &str) -> Result<Self> {
		Self::from_document(path, &xml::parse(path, text)?, &Lines::new(text))
	}

	pub(crate) fn from_document(path: &str, document: &Document<'_>, lines: &Lines) -> Result<Self> {
		let root = document.root_element();
		if !xml::is(root, OPF, "package") {
			return Err(Error::Incomplete { path: path.to_owned(), missing: "package element" });
		}
		let items = |parent, name| {
			xml::child(root, OPF, parent)
				.into_iter()
				.flat_map(|node| node.children())
				.filter(move |node| xml::is(*node, OPF, name))
		};
		let metadata = xml::child(root, OPF, "metadata").map(|node| metadata(node, lines)).unwrap_or_default();
		Ok(Self {
			path: path.to_owned(),
			version: root.attribute("version").map(str::to_owned),
			unique_identifier: root.attribute("unique-identifier").map(str::to_owned),
			metadata,
			manifest: items("manifest", "item").filter_map(|node| manifest_item(path, node)).collect(),
			spine: items("spine", "itemref").filter_map(spine_item).collect(),
		})
	}

	/// The manifest item with this `id`.
	#[must_use]
	pub fn item(&self, id: &str) -> Option<&ManifestItem> {
		self.manifest.iter().find(|item| item.id == id)
	}

	/// The manifest item for the file at this path.
	#[must_use]
	pub fn item_at(&self, path: &str) -> Option<&ManifestItem> {
		self.manifest.iter().find(|item| item.location.path() == Some(path))
	}

	/// The primary entry page, which holds the table of contents.
	#[must_use]
	pub fn entry_page(&self) -> Option<&ManifestItem> {
		self.manifest.iter().find(|item| item.has_property("nav"))
	}

	/// The publication's own identifier.
	#[must_use]
	pub fn identifier(&self) -> Option<&str> {
		let id = self.unique_identifier.as_deref()?;
		self.metadata
			.about_publication("dc:identifier")
			.find(|entry| entry.id.as_deref() == Some(id))
			.map(|entry| entry.value.as_str())
	}

	/// The paths of the content documents, in reading order.
	pub fn reading_order(&self) -> impl Iterator<Item = &str> {
		let items: HashMap<&str, &ManifestItem> = self.manifest.iter().map(|item| (item.id.as_str(), item)).collect();
		self.spine.iter().filter_map(move |item| items.get(item.idref.as_str())?.location.path())
	}
}

fn metadata(node: Node<'_, '_>, lines: &Lines) -> Metadata {
	let entries = xml::elements(node).filter_map(|node| {
		let name = match node.tag_name().namespace() {
			Some(DC) => format!("dc:{}", node.tag_name().name()),
			Some(OPF) if node.tag_name().name() == "meta" => node.attribute("property")?.trim().to_owned(),
			_ => return None,
		};
		let attribute = |name| node.attribute(name).map(str::to_owned);
		Some(MetadataEntry {
			name,
			value: xml::text(node),
			id: attribute("id"),
			refines: attribute("refines"),
			line: lines.of(node),
		})
	});
	Metadata { entries: entries.collect() }
}

fn manifest_item(path: &str, node: Node<'_, '_>) -> Option<ManifestItem> {
	Some(ManifestItem {
		id: node.attribute("id")?.to_owned(),
		location: Reference::resolve(path, node.attribute("href")?),
		media_type: node.attribute("media-type").unwrap_or_default().trim().to_owned(),
		properties: words(node.attribute("properties")),
		media_overlay: node.attribute("media-overlay").map(str::to_owned),
	})
}

fn spine_item(node: Node<'_, '_>) -> Option<SpineItem> {
	Some(SpineItem {
		idref: node.attribute("idref")?.to_owned(),
		linear: node.attribute("linear") != Some("no"),
		properties: words(node.attribute("properties")),
	})
}

fn words(value: Option<&str>) -> Vec<String> {
	value.unwrap_or_default().split_ascii_whitespace().map(str::to_owned).collect()
}
