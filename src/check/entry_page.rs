use roxmltree::Node;

use super::{Checker, Rule};
use crate::{
	Package, Reference,
	container::ENTRY_PAGE,
	navigation::find,
	xml::{self, Lines, OPS, XHTML},
};

impl Checker<'_> {
	/// Checks what the primary entry page needs beyond other content documents.
	pub fn entry_page(&mut self, package: &Package, root: Node<'_, '_>, lines: &Lines) {
		let publication = root.descendants().filter(|node| xml::is(*node, XHTML, "link")).find(|node| {
			let target = node.attribute("href").map(|href| Reference::resolve(ENTRY_PAGE, href));
			xml::has_token(node.attribute("rel"), "publication")
				&& node.attribute("type") == Some("application/oebps-package+xml")
				&& target.is_some_and(|target| target.path() == Some(&package.path))
		});
		if publication.is_none() {
			let message = format!("has no link to {} with rel=\"publication\" and its media type", package.path);
			self.report.add(Rule::PublicationLink, ENTRY_PAGE, None, message);
		}
		match find(root, "toc") {
			Some(nav) => self.list(Rule::TableOfContents, nav, Some("doc-toc"), lines),
			None => self.report.add(Rule::TableOfContents, ENTRY_PAGE, None, "has no table of contents"),
		}
		if let Some(nav) = find(root, "page-list") {
			self.list(Rule::PageList, nav, Some("doc-pagelist"), lines);
			self.pages(nav, lines);
		}
		if let Some(nav) = find(root, "landmarks") {
			self.list(Rule::Landmarks, nav, None, lines);
			for link in nav.descendants().filter(|node| xml::is(*node, XHTML, "a")) {
				if link.attribute((OPS, "type")).is_none_or(|kind| kind.trim().is_empty()) {
					self.report.add(Rule::Landmarks, ENTRY_PAGE, lines.of(link), "has a landmark without epub:type");
				}
			}
		}
	}

	/// Checks a list's role, and that its entries are in one ordered list.
	fn list(&mut self, rule: Rule, nav: Node<'_, '_>, expected_role: Option<&str>, lines: &Lines) {
		let at = lines.of(nav);
		if let Some(role) = expected_role.filter(|role| !xml::has_token(nav.attribute("role"), role)) {
			self.report.add(rule, ENTRY_PAGE, at, format!("has a list without role=\"{role}\""));
		}
		let mut lists = xml::elements(nav).filter(|node| xml::is(*node, XHTML, "ol"));
		match (lists.next(), lists.next()) {
			(None, _) => self.report.add(rule, ENTRY_PAGE, at, "has a nav element without an ordered list"),
			(Some(_), Some(_)) => self.report.add(rule, ENTRY_PAGE, at, "has a nav element with more than one list"),
			(Some(entries), None) => {
				if !entries.children().any(|node| xml::is(node, XHTML, "li")) {
					self.report.add(rule, ENTRY_PAGE, lines.of(entries), "has an empty list");
				}
			}
		}
	}

	fn pages(&mut self, nav: Node<'_, '_>, lines: &Lines) {
		let entries = nav.descendants().filter(|node| xml::is(*node, XHTML, "li"));
		for entry in entries {
			let at = lines.of(entry);
			if xml::child(entry, XHTML, "ol").is_some() {
				self.report.add(Rule::PageList, ENTRY_PAGE, at, "has a list inside the page list");
			}
			let Some(link) = xml::child(entry, XHTML, "a") else {
				self.report.add(Rule::PageList, ENTRY_PAGE, at, "has a page without a link");
				continue;
			};
			if link.attribute("title").is_none_or(|title| title.trim().is_empty()) {
				self.report.add(Rule::PageList, ENTRY_PAGE, at, "has a page without its print number as the title");
			}
		}
	}
}
