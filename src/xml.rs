use roxmltree::{Document, Node, ParsingOptions};

use crate::{Error, Result};

pub const XHTML: &str = "http://www.w3.org/1999/xhtml";
pub const OPS: &str = "http://www.idpf.org/2007/ops";
pub const OPF: &str = "http://www.idpf.org/2007/opf";
pub const DC: &str = "http://purl.org/dc/elements/1.1/";
pub const RENDITION: &str = "http://www.idpf.org/2013/rendition";

pub fn parse<'a>(path: &str, text: &'a str) -> Result<Document<'a>> {
	let options = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
	Document::parse_with_options(text, options).map_err(|source| Error::Xml { path: path.to_owned(), source })
}

pub fn is(node: Node<'_, '_>, namespace: &str, name: &str) -> bool {
	node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == Some(namespace)
}

pub fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
	node.children().filter(Node::is_element)
}

pub fn child<'a, 'i>(node: Node<'a, 'i>, namespace: &str, name: &str) -> Option<Node<'a, 'i>> {
	node.children().find(|child| is(*child, namespace, name))
}

/// Runs of white space become one space, and none is left at the ends. A blank braille cell is not white space.
pub fn collapse(text: &str) -> String {
	text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text in an element, at any depth.
pub fn text(node: Node<'_, '_>) -> String {
	collapse(&node.descendants().filter(Node::is_text).filter_map(|text| text.text()).collect::<String>())
}

pub fn has_token(value: Option<&str>, token: &str) -> bool {
	value.is_some_and(|value| value.split_ascii_whitespace().any(|item| item == token))
}

/// Where each line of a file starts, so many lookups don't each read the file again.
pub struct Lines(Vec<usize>);

impl Lines {
	pub fn new(text: &str) -> Self {
		Self(text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n').map(|(offset, _)| offset).collect())
	}

	/// The line at an offset, from 1.
	pub fn at(&self, offset: usize) -> Option<u32> {
		u32::try_from(self.0.partition_point(|newline| *newline < offset) + 1).ok()
	}

	pub fn of(&self, node: Node<'_, '_>) -> Option<u32> {
		self.at(node.range().start)
	}
}
