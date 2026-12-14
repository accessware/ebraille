use roxmltree::{Document, Node};

use super::{Checker, Rule, css, print_in, sample};
use crate::{
	Error, Package, Reference, Result,
	container::ENTRY_PAGE,
	package::{ManifestItem, XHTML_TYPE},
	xml::{self, Lines, XHTML},
};

const SVG: &str = "http://www.w3.org/2000/svg";
const MATHML: &str = "http://www.w3.org/1998/Math/MathML";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// EPUB 3's core media types, which need no fallback.
const CORE_TYPES: [&str; 25] = [
	"image/gif",
	"image/jpeg",
	"image/png",
	"image/svg+xml",
	"image/webp",
	"audio/mpeg",
	"audio/mp4",
	"audio/ogg",
	"audio/ogg; codecs=opus",
	"text/css",
	"font/ttf",
	"application/font-sfnt",
	"font/otf",
	"application/vnd.ms-opentype",
	"font/woff",
	"application/font-woff",
	"font/woff2",
	XHTML_TYPE,
	"application/javascript",
	"application/ecmascript",
	"text/javascript",
	"application/x-dtbncx+xml",
	"application/smil+xml",
	"application/pls+xml",
	"application/ttml+xml",
];

/// Elements that load a file, and the attribute that names it.
const LOADERS: [(&str, &str, &str); 12] = [
	(XHTML, "img", "src"),
	(XHTML, "source", "src"),
	(XHTML, "audio", "src"),
	(XHTML, "video", "src"),
	(XHTML, "video", "poster"),
	(XHTML, "track", "src"),
	(XHTML, "object", "data"),
	(XHTML, "embed", "src"),
	(XHTML, "iframe", "src"),
	(XHTML, "input", "src"),
	(XHTML, "script", "src"),
	(SVG, "image", "href"),
];

impl Checker<'_> {
	/// Checks the content documents and style sheets.
	pub fn contents(&mut self, package: &Package) -> Result<()> {
		for item in &package.manifest {
			let Some(path) = item.location.path() else { continue };
			match item.media_type.as_str() {
				XHTML_TYPE => self.content_document(package, item, path)?,
				"text/css" => {
					if let Some(text) = self.text(path, Rule::StyleEncoding)? {
						let lines = Lines::new(&text);
						self.styles(path, &text, |offset| lines.at(offset));
					}
				}
				_ => {}
			}
		}
		Ok(())
	}

	fn content_document(&mut self, package: &Package, item: &ManifestItem, path: &str) -> Result<()> {
		let Some(text) = self.text(path, Rule::Encoding)? else { return Ok(()) };
		let document = match xml::parse(path, &text) {
			Ok(document) => document,
			Err(Error::Xml { source, .. }) => {
				self.malformed(path, &source);
				return Ok(());
			}
			Err(error) => return Err(error),
		};
		let lines = &Lines::new(&text);
		if !xml::is(document.root_element(), XHTML, "html") {
			self.report.add(Rule::ContentDocument, path, lines.of(document.root_element()), "isn't an XHTML document");
			return Ok(());
		}
		let entry_page = path == ENTRY_PAGE;
		// Scripts are allowed in the entry page, for a user interface on the web, as long as the page isn't read as part of the book.
		let scripts = entry_page && !package.spine.iter().any(|entry| entry.idref == item.id);
		self.text_nodes(path, &document, lines);
		for node in document.descendants().filter(Node::is_element) {
			self.element(path, node, scripts, lines);
		}
		for node in document.root().children() {
			if let Some(instruction) = node.pi().filter(|instruction| instruction.target == "xml-stylesheet") {
				self.stylesheet_instruction(path, node, instruction.value.unwrap_or_default(), lines);
			}
		}
		if entry_page {
			self.entry_page(package, document.root_element(), lines);
		}
		Ok(())
	}

	/// Checks the text readers get, which leaves out the head, styles and scripts, and math and drawings, which can't be in braille.
	fn text_nodes(&mut self, path: &str, document: &Document<'_>, lines: &Lines) {
		let mut nodes = document.descendants();
		while let Some(node) = nodes.next() {
			if node.is_text() {
				self.braille(path, lines.of(node), node.text().unwrap_or_default(), "text");
				continue;
			}
			let name = node.tag_name().name();
			let hidden = ["head", "style", "script"].contains(&name) && xml::is(node, XHTML, name);
			if hidden || xml::is(node, MATHML, "math") || xml::is(node, SVG, "svg") {
				let inside = node.descendants().count() - 1;
				nodes.by_ref().take(inside).for_each(drop);
				continue;
			}
			for attribute in ["alt", "abbr", "title"] {
				// Page lists give each page's number in print as its title.
				if attribute != "title" || path != ENTRY_PAGE {
					self.braille(path, lines.of(node), node.attribute(attribute).unwrap_or_default(), attribute);
				}
			}
		}
	}

	/// Reports text that isn't braille, and where it is: in the `text`, or in an attribute.
	fn braille(&mut self, path: &str, line: Option<u32>, text: &str, place: &str) {
		let Some(print) = print_in(text) else { return };
		let rule = Rule::NonBrailleText;
		match print.chars().next() {
			Some('\u{200B}') => {
				let message = format!("has U+200B in its {place}, where eBraille uses the wbr element");
				self.report.add(rule, path, line, message);
			}
			Some(c) if !c.is_alphanumeric() && !c.is_ascii_graphic() => {
				let message = format!("has U+{:04X} in its {place}, which isn't braille", u32::from(c));
				self.report.add(rule, path, line, message);
			}
			_ => {
				self.report.add_example(rule, path, line, &format!("has {place} that isn't braille"), || sample(print));
			}
		}
	}

	fn element(&mut self, path: &str, node: Node<'_, '_>, scripts: bool, lines: &Lines) {
		let name = node.tag_name().name();
		let in_html = node.tag_name().namespace() == Some(XHTML);
		if !scripts && name == "script" && (in_html || xml::is(node, SVG, "script")) {
			self.report.add(Rule::Script, path, lines.of(node), "has a script");
		}
		if in_html && name == "form" && node.has_attribute("action") {
			self.report.add(Rule::FormAction, path, lines.of(node), "has a form with an action");
		}
		if in_html && name == "style" {
			let css: String = node.children().filter_map(|text| text.text()).collect();
			self.styles(path, &css, |_| lines.of(node));
		}
		if let Some(css) = node.attribute("style") {
			self.styles(path, css, |_| lines.of(node));
		}
		if in_html && let Some(query) = node.attribute("media") {
			self.media(path, query, lines.of(node));
		}
		if in_html && name == "link" && xml::has_token(node.attribute("rel"), "stylesheet") {
			self.load(path, lines.of(node), node.attribute("href"));
		}
		for (namespace, loader, attribute) in LOADERS {
			if xml::is(node, namespace, loader) {
				let href = node.attribute(attribute).or_else(|| node.attribute((XLINK, attribute)));
				let target = self.load(path, lines.of(node), href);
				if attribute != "poster"
					&& let Some(target) = target
				{
					self.fallback(path, node, &target, lines);
				}
			}
		}
		if in_html && ["img", "source"].contains(&name) {
			for candidate in node.attribute("srcset").unwrap_or_default().split(',') {
				self.load(path, lines.of(node), candidate.split_ascii_whitespace().next());
			}
		}
		if in_html
			&& ["a", "area"].contains(&name)
			&& let Some(href) = node.attribute("href")
		{
			let reference = Reference::resolve(path, href);
			// Links to the web are fine, as following one is the reader's choice.
			if reference != Reference::Absolute {
				self.resource(path, lines.of(node), href, &reference);
			}
		}
	}

	fn load(&mut self, path: &str, line: Option<u32>, href: Option<&str>) -> Option<String> {
		let href = href?;
		self.resource(path, line, href, &Reference::resolve(path, href))
	}

	/// Reports a foreign resource with no fallback in the HTML around it.
	fn fallback(&mut self, path: &str, node: Node<'_, '_>, target: &str, lines: &Lines) {
		let is_core = |target: &str| {
			self.media_types.get(target).is_some_and(|kind| CORE_TYPES.contains(&kind.to_ascii_lowercase().as_str()))
		};
		if is_core(target) {
			return;
		}
		let parent = node.parent_element();
		let has_fallback = match node.tag_name().name() {
			"object" => node.children().any(|child| {
				let text = child.is_text() && child.text().is_some_and(|text| !text.trim().is_empty());
				text || (child.is_element() && child.tag_name().name() != "param")
			}),
			"source" if parent.is_some_and(|parent| parent.tag_name().name() == "audio") => {
				let mut sources =
					parent.into_iter().flat_map(xml::elements).filter_map(|source| source.attribute("src"));
				sources.any(|href| Reference::resolve(path, href).path().is_some_and(is_core))
			}
			// EPUB exempts video, and reading systems choose among the sources of a picture.
			"video" | "track" | "source" => true,
			_ => false,
		};
		if !has_fallback {
			let media_type = self.media_types.get(target).map_or("", String::as_str);
			let message = format!("needs a fallback for \"{target}\", which is {media_type}");
			self.report.add(Rule::ForeignResource, path, lines.of(node), message);
		}
	}

	fn styles(&mut self, path: &str, css: &str, line: impl Fn(usize) -> Option<u32>) {
		let styles = css::check(css);
		for problem in styles.problems {
			self.report.add(problem.rule, path, line(problem.offset), problem.message);
		}
		for (offset, href) in styles.references {
			// A reference to a part of the same file, such as an SVG filter, loads nothing.
			if !href.starts_with('#') {
				self.resource(path, line(offset), &href, &Reference::resolve(path, &href));
			}
		}
	}

	fn media(&mut self, path: &str, query: &str, line: Option<u32>) {
		for problem in css::check_media(query) {
			self.report.add(problem.rule, path, line, problem.message);
		}
	}

	/// Checks an `<?xml-stylesheet href="…" media="…"?>` instruction.
	fn stylesheet_instruction(&mut self, path: &str, node: Node<'_, '_>, value: &str, lines: &Lines) {
		let element = format!("<link {value}/>");
		let Ok(attributes) = Document::parse(&element) else { return };
		let attribute = |name| attributes.root_element().attribute(name);
		self.load(path, lines.of(node), attribute("href"));
		if let Some(query) = attribute("media") {
			self.media(path, query, lines.of(node));
		}
	}
}
