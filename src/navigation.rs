use roxmltree::Node;

use crate::{
	Reference, Result,
	xml::{self, OPS, XHTML},
};

/// Deeper lists than this are left out, so a hostile table of contents can't exhaust the stack.
const MAX_DEPTH: usize = 64;

/// The ways into a book that its primary entry page gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Navigation {
	/// The table of contents.
	pub contents: Vec<NavigationItem>,
	/// Where each page of the original starts.
	pub pages: Vec<NavigationItem>,
	/// Places readers often look for, such as the start of the main text or the glossary.
	pub landmarks: Vec<NavigationItem>,
}

/// An entry in a [`Navigation`] list.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NavigationItem {
	/// What it is called, usually in braille.
	pub label: String,
	/// The `title`, which holds a page's number in print.
	pub title: Option<String>,
	/// Where it leads. A heading for the entries under it may lead nowhere.
	pub target: Option<Reference>,
	/// What kind of place a landmark is, such as `bodymatter`.
	pub kind: Option<String>,
	/// The entries under it.
	pub children: Vec<Self>,
}

impl Navigation {
	pub(crate) fn parse(path: &str, text: &str) -> Result<Self> {
		let document = xml::parse(path, text)?;
		let list = |kind| {
			let nav = find(document.root_element(), kind);
			nav.and_then(|nav| xml::child(nav, XHTML, "ol")).map(|list| items(path, list, 0)).unwrap_or_default()
		};
		Ok(Self { contents: list("toc"), pages: list("page-list"), landmarks: list("landmarks") })
	}
}

pub fn find<'a, 'i>(root: Node<'a, 'i>, kind: &str) -> Option<Node<'a, 'i>> {
	root.descendants().find(|node| xml::is(*node, XHTML, "nav") && xml::has_token(node.attribute((OPS, "type")), kind))
}

fn items(path: &str, list: Node<'_, '_>, depth: usize) -> Vec<NavigationItem> {
	if depth == MAX_DEPTH {
		return Vec::new();
	}
	let entries = xml::elements(list).filter(|node| xml::is(*node, XHTML, "li")).filter_map(|entry| {
		let label = xml::child(entry, XHTML, "a").or_else(|| xml::child(entry, XHTML, "span"))?;
		Some(NavigationItem {
			label: label_text(label),
			title: label.attribute("title").map(str::to_owned),
			target: label.attribute("href").map(|href| Reference::resolve(path, href)),
			kind: label.attribute((OPS, "type")).map(str::to_owned),
			children: xml::child(entry, XHTML, "ol").map(|list| items(path, list, depth + 1)).unwrap_or_default(),
		})
	});
	entries.collect()
}

fn label_text(label: Node<'_, '_>) -> String {
	let parts = label.descendants().filter_map(|node| {
		if xml::is(node, XHTML, "img") { node.attribute("alt") } else { node.text().filter(|_| node.is_text()) }
	});
	xml::collapse(&parts.collect::<String>())
}
