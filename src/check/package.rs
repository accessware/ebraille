use std::{
	collections::{HashMap, HashSet},
	ops::RangeInclusive,
};

use roxmltree::Node;

use super::{Checker, Rule, sample};
use crate::{
	BrailleCode, Error, MetadataEntry, Package, Reference, Result,
	container::ENTRY_PAGE,
	package::{CellType, XHTML_TYPE},
	xml::{self, Lines, OPF},
};

/// The required metadata, and whether more than one is allowed.
const REQUIRED: [(&str, bool); 13] = [
	("dc:title", true),
	("dc:creator", true),
	("dc:date", false),
	("dc:format", false),
	("dc:identifier", true),
	("dc:language", true),
	("dcterms:dateCopyrighted", false),
	("dcterms:modified", false),
	("a11y:brailleCellType", false),
	("a11y:brailleSystem", true),
	("a11y:completeTranscription", false),
	("a11y:producer", true),
	("a11y:tactileGraphics", false),
];

const RECOMMENDED: [&str; 6] =
	["dc:description", "dcterms:educationLevel", "dc:publisher", "dc:rights", "dc:source", "dc:subject"];

const GRAPHICS: [&str; 4] = ["JPG", "PNG", "SVG", "PDF"];

impl Checker<'_> {
	/// Checks the package document, and gives it back if it can be read.
	pub fn package(&mut self, path: &str) -> Result<Option<Package>> {
		let Some(text) = self.text(path, Rule::Encoding)? else { return Ok(None) };
		let document = match xml::parse(path, &text) {
			Ok(document) => document,
			Err(Error::Xml { source, .. }) => {
				self.malformed(path, &source);
				return Ok(None);
			}
			Err(error) => return Err(error),
		};
		let lines = Lines::new(&text);
		let Ok(package) = Package::from_document(path, &document, &lines) else {
			self.report.add(Rule::PackageElement, path, Some(1), "has no EPUB package element");
			return Ok(None);
		};
		let located = package.manifest.iter().filter_map(|item| Some((item.location.path()?, &item.media_type)));
		self.media_types = located.map(|(path, media_type)| (path.to_owned(), media_type.clone())).collect();
		self.package_element(&package);
		self.metadata(&package);
		self.unsupported_features(path, document.root_element(), &lines);
		self.manifest(&package, document.root_element(), &lines);
		self.spine(&package, document.root_element(), &lines);
		Ok(Some(package))
	}

	fn package_element(&mut self, package: &Package) {
		let path = &package.path;
		let version = package.version.as_deref().unwrap_or_default();
		if version != "3.0" {
			self.report.add(Rule::PackageElement, path, None, format!("has the version \"{version}\", not \"3.0\""));
		}
		if package.identifier().is_none() {
			self.report.add(Rule::PackageElement, path, None, "has no unique-identifier that names a dc:identifier");
		}
	}

	fn metadata(&mut self, package: &Package) {
		let (path, metadata) = (&package.path, &package.metadata);
		for (name, _) in REQUIRED {
			if metadata.about_publication(name).next().is_none() {
				self.report.add(Rule::MissingMetadata, path, None, format!("{name} is missing"));
			}
		}
		let once = REQUIRED.iter().filter(|(_, many)| !many).map(|(name, _)| *name);
		for name in once.chain(["a11y:minimumCells", "a11y:minimumLines"]) {
			if let Some(second) = metadata.about_publication(name).nth(1) {
				self.report.add(Rule::RepeatedMetadata, path, second.line, format!("{name} is allowed only once"));
			}
		}
		for name in RECOMMENDED {
			if metadata.about_publication(name).next().is_none() {
				self.report.add(Rule::RecommendedMetadata, path, None, format!("{name} is recommended"));
			}
		}
		for entry in &metadata.entries {
			if entry.value.is_empty() {
				self.report.add(Rule::MetadataValue, path, entry.line, format!("{} is empty", entry.name));
			} else if entry.refines.is_none()
				&& let Some((rule, expected)) = value_problem(entry)
			{
				let message = format!("{} is {}, but {expected}", entry.name, sample(&entry.value));
				self.report.add(rule, path, entry.line, message);
			}
		}
	}

	fn unsupported_features(&mut self, path: &str, root: Node<'_, '_>, lines: &Lines) {
		for node in xml::elements(root) {
			let name = node.tag_name().name();
			if ["collection", "guide", "bindings", "tours"].contains(&name) {
				self.report.add(Rule::UnsupportedFeature, path, lines.of(node), format!("has a {name} element"));
			}
		}
		for node in xml::child(root, OPF, "metadata").into_iter().flat_map(xml::elements) {
			if !xml::is(node, OPF, "meta") {
				continue;
			}
			let Some(property) = node.attribute("property").map(str::trim) else {
				self.report.add(Rule::UnsupportedFeature, path, lines.of(node), "has an EPUB 2 meta element");
				continue;
			};
			let value = xml::text(node);
			let fixed = match property {
				"rendition:orientation" | "rendition:spread" | "rendition:viewport" => true,
				"rendition:layout" => value != "reflowable",
				_ => false,
			};
			if fixed {
				let message = format!("sets {property} to {}", sample(&value));
				self.report.add(Rule::FixedLayout, path, lines.of(node), message);
			}
		}
		let Some(spine) = xml::child(root, OPF, "spine") else { return };
		if spine.has_attribute("toc") {
			let message = "uses an EPUB 2 table of contents";
			self.report.add(Rule::UnsupportedFeature, path, lines.of(spine), message);
		}
		for node in xml::elements(spine) {
			for property in node.attribute("properties").unwrap_or_default().split_ascii_whitespace() {
				let fixed = ["rendition:orientation-", "rendition:spread-", "rendition:page-spread-"];
				if property == "rendition:layout-pre-paginated" || fixed.iter().any(|name| property.starts_with(name)) {
					let message = format!("gives a spine item the property {property}");
					self.report.add(Rule::FixedLayout, path, lines.of(node), message);
				}
			}
		}
	}

	fn manifest(&mut self, package: &Package, root: Node<'_, '_>, lines: &Lines) {
		let path = &package.path;
		let Some(manifest) = xml::child(root, OPF, "manifest") else {
			self.report.add(Rule::Manifest, path, None, "has no manifest");
			return;
		};
		let (mut ids, mut targets) = (HashSet::new(), HashSet::new());
		for node in xml::elements(manifest).filter(|node| xml::is(*node, OPF, "item")) {
			let at = lines.of(node);
			for attribute in ["id", "href", "media-type"] {
				if node.attribute(attribute).is_none_or(|value| value.trim().is_empty()) {
					self.report.add(Rule::Manifest, path, at, format!("has a manifest item without {attribute}"));
				}
			}
			if node.has_attribute("fallback") {
				self.report.add(Rule::ManifestFallback, path, at, "uses a manifest fallback");
			}
			if let Some(id) = node.attribute("id")
				&& !ids.insert(id)
			{
				self.report.add(Rule::Manifest, path, at, format!("has two manifest items with the id \"{id}\""));
			}
			let Some(href) = node.attribute("href") else { continue };
			let reference = Reference::resolve(path, href);
			let Some(target) = self.resource(path, at, href, &reference) else { continue };
			if target.starts_with("META-INF/") {
				let message = format!("lists \"{target}\", but META-INF can't hold resources");
				self.report.add(Rule::Manifest, path, at, message);
			}
			if targets.contains(&target) {
				self.report.add(Rule::Manifest, path, at, format!("lists \"{target}\" twice"));
			}
			targets.insert(target);
		}
		if package.entry_page().and_then(|item| item.location.path()) != Some(ENTRY_PAGE) {
			self.report.add(Rule::Manifest, path, None, format!("doesn't give {ENTRY_PAGE} the property nav"));
		}
	}

	fn spine(&mut self, package: &Package, root: Node<'_, '_>, lines: &Lines) {
		let path = &package.path;
		let items: HashMap<&str, _> = package.manifest.iter().map(|item| (item.id.as_str(), item)).collect();
		let nodes = xml::child(root, OPF, "spine").into_iter().flat_map(xml::elements);
		let mut seen = HashSet::new();
		for node in nodes.filter(|node| xml::is(*node, OPF, "itemref")) {
			let at = lines.of(node);
			let id = node.attribute("idref").unwrap_or_default();
			if !seen.insert(id) {
				self.report.add(Rule::Spine, path, at, format!("lists \"{id}\" twice in the spine"));
			}
			let Some(item) = items.get(id) else {
				self.report.add(Rule::Spine, path, at, format!("has \"{id}\" in the spine but not in the manifest"));
				continue;
			};
			if item.media_type != XHTML_TYPE {
				let message = format!("has \"{id}\" in the spine, which is {}, not {XHTML_TYPE}", item.media_type);
				self.report.add(Rule::Spine, path, at, message);
			}
			if item.has_property("nav") {
				self.report.add(Rule::EntryPageInSpine, path, at, "has the primary entry page in the spine");
			}
		}
		if seen.is_empty() {
			self.report.add(Rule::Spine, path, None, "has an empty spine");
		}
	}
}

/// The rule a value breaks, and what it should be.
fn value_problem(entry: &MetadataEntry) -> Option<(Rule, &'static str)> {
	let value = entry.value.as_str();
	let (ok, rule, expected) = match entry.name.as_str() {
		"dc:format" => (is_format(value), Rule::MetadataValue, "has to be \"eBraille 1.0\""),
		"dc:language" => {
			let expected = "has to be a language tag with the script Brai, such as en-Brai-US";
			(is_braille_language(value), Rule::MetadataValue, expected)
		}
		"dc:date" => (is_date_time(value), Rule::MetadataForm, "should be a date, such as 2026-01-31"),
		"dc:source" => {
			let urn = value.get(..4).is_some_and(|start| start.eq_ignore_ascii_case("urn:"));
			(urn, Rule::MetadataForm, "should be a URN, such as urn:isbn:9780618596645")
		}
		"dcterms:dateCopyrighted" => {
			(is_date(value), Rule::MetadataValue, "has to be a date, such as 2026, 2026-01 or 2026-01-31")
		}
		"dcterms:modified" => {
			let exact = value.len() == 20 && value.ends_with('Z') && is_date_time(value);
			(exact, Rule::MetadataValue, "has to be a time in UTC, such as 2026-01-31T12:00:00Z")
		}
		"a11y:brailleCellType" => {
			(CellType::parse(value).is_some(), Rule::MetadataValue, "has to be \"6\", \"8\", \"6, 8\" or \"8, 6\"")
		}
		"a11y:brailleSystem" => {
			let expected = "should be written as the registry does, such as \"UEB grade2\"";
			(value.parse::<BrailleCode>().is_ok(), Rule::MetadataForm, expected)
		}
		"a11y:completeTranscription" => {
			(["true", "false"].contains(&value), Rule::MetadataValue, "has to be \"true\" or \"false\"")
		}
		"a11y:tactileGraphics" => {
			(is_graphics(value), Rule::MetadataValue, "has to be \"none\", or a list of JPG, PNG, SVG and PDF")
		}
		"a11y:minimumCells" | "a11y:minimumLines" => {
			let positive = value.parse::<u32>().is_ok_and(|number| number > 0);
			(positive, Rule::MetadataValue, "has to be a whole number above 0")
		}
		_ => return None,
	};
	(!ok).then_some((rule, expected))
}

fn is_format(value: &str) -> bool {
	let words: Vec<&str> = value.split(' ').collect();
	words.contains(&"eBraille") && words.contains(&"1.0")
}

fn is_graphics(value: &str) -> bool {
	value == "none" || value.split(',').all(|format| GRAPHICS.contains(&format.trim()))
}

fn is_braille_language(tag: &str) -> bool {
	let subtags: Vec<&str> = tag.split('-').collect();
	let is_subtag = |text: &&str| (1..=8).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric());
	let language = subtags[0].len() >= 2 && subtags[0].chars().all(|c| c.is_ascii_alphabetic());
	// A single character starts an extension or private use, where Brai would not be the script.
	let mut before_extensions = subtags.iter().skip(1).take_while(|subtag| subtag.len() > 1);
	language && subtags.iter().all(is_subtag) && before_extensions.any(|subtag| subtag.eq_ignore_ascii_case("Brai"))
}

/// Whether text is a number with this many digits, in this range.
fn is_number(text: &str, digits: usize, range: RangeInclusive<u32>) -> bool {
	let only_digits = text.len() == digits && text.bytes().all(|byte| byte.is_ascii_digit());
	only_digits && text.parse().is_ok_and(|number| range.contains(&number))
}

fn is_date(value: &str) -> bool {
	let parts: Vec<&str> = value.split('-').collect();
	let year = parts[0].parse::<u32>().unwrap_or_default();
	let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
	let days = match parts.get(1) {
		Some(&"02") if leap => 29,
		Some(&"02") => 28,
		Some(&("04" | "06" | "09" | "11")) => 30,
		_ => 31,
	};
	let month_fits = parts.get(1).is_none_or(|month| is_number(month, 2, 1..=12));
	let day_fits = parts.get(2).is_none_or(|day| is_number(day, 2, 1..=days));
	parts.len() <= 3 && is_number(parts[0], 4, 0..=9999) && month_fits && day_fits
}

/// Whether text is a date, or a date and time, in a form from W3C's note on dates.
fn is_date_time(value: &str) -> bool {
	let Some((date, time)) = value.split_once('T') else { return is_date(value) };
	let Some(zone) = time.find(['Z', '+', '-']) else { return false };
	let (time, zone) = time.split_at(zone);
	let is_clock = |text: &str| {
		text.split_once(':').is_some_and(|(hour, minute)| is_number(hour, 2, 0..=23) && is_number(minute, 2, 0..=59))
	};
	let (clock, seconds) = time.split_at_checked(5).unwrap_or((time, ""));
	let seconds_fit = seconds.strip_prefix(':').map_or(seconds.is_empty(), |seconds| {
		let (whole, part) = seconds.split_once('.').unwrap_or((seconds, "0"));
		is_number(whole, 2, 0..=59) && !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
	});
	date.len() == 10 && is_date(date) && is_clock(clock) && seconds_fit && (zone == "Z" || is_clock(&zone[1..]))
}

#[cfg(test)]
mod tests {
	use super::{is_braille_language, is_date, is_date_time, is_format, is_graphics};

	#[test]
	fn knows_dates() {
		for date in ["2004", "2010-01", "2010-01-02", "2024-02-29", "2000-02-29"] {
			assert!(is_date(date) && is_date_time(date), "{date}");
		}
		for date in ["Unknown", "", "04", "2010-13", "2010-1-2", "2023-02-29", "1900-02-29", "2010-04-31", "+010"] {
			assert!(!is_date(date), "{date}");
		}
		for time in ["2025-02-14T12:00:00+00:00", "2025-02-14T12:00Z", "2025-02-14T12:00:00.25-05:00"] {
			assert!(is_date_time(time), "{time}");
		}
		for time in ["2025-02-14T12:00:00", "2025-02T12:00Z", "2025-02-14T25:00Z", "2025-02-14T1é:00Z", "2025-02-14TZ"]
		{
			assert!(!is_date_time(time), "{time}");
		}
	}

	#[test]
	fn knows_braille_languages() {
		for tag in ["en-Brai-US", "it-Brai", "zh-cmn-brai"] {
			assert!(is_braille_language(tag), "{tag}");
		}
		for tag in ["en-US", "Brai", "", "en-x-Brai", "en_Brai", "en-Brai-"] {
			assert!(!is_braille_language(tag), "{tag}");
		}
	}

	#[test]
	fn knows_formats_and_graphics() {
		assert!(is_format("eBraille 1.0"));
		assert!(!is_format("ebraille 1.0") && !is_format("eBraille") && !is_format("eBraille 1.01"));
		assert!(is_graphics("none") && is_graphics("PNG, PDF") && is_graphics("SVG"));
		assert!(!is_graphics("false") && !is_graphics("none, PNG") && !is_graphics("png") && !is_graphics("PNG,"));
	}
}
