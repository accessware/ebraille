//! Checks a publication against eBraille 1.0.

mod content;
mod css;
mod entry_page;
mod file_set;
mod package;

use std::{
	collections::HashMap,
	fmt,
	io::{Read, Seek},
	path::Path,
};

use crate::{Error, Reference, Result, files::Files};

/// How much a broken rule matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
	/// Advice, which the specification gives with "should".
	Warning,
	/// A requirement, which the specification gives with "must".
	Error,
}

macro_rules! rules {
	($($(#[doc = $doc:literal])+ $rule:ident = $id:literal, $severity:ident, $section:literal;)+) => {
		/// A rule of the specification that [`check()`] looks at.
		#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
		#[non_exhaustive]
		pub enum Rule {
			$($(#[doc = $doc])+ $rule,)+
		}

		impl Rule {
			/// Every rule.
			pub const ALL: &[Self] = &[$(Self::$rule),+];

			/// A short name that stays the same between versions, such as `manifest-fallback`.
			#[must_use]
			pub const fn id(self) -> &'static str {
				match self {
					$(Self::$rule => $id,)+
				}
			}

			/// Whether breaking it is an error.
			#[must_use]
			pub const fn severity(self) -> Severity {
				match self {
					$(Self::$rule => Severity::$severity,)+
				}
			}

			/// The section of eBraille 1.0 it comes from, such as `3.4`.
			#[must_use]
			pub const fn section(self) -> &'static str {
				match self {
					$(Self::$rule => $section,)+
				}
			}
		}
	};
}

rules! {
	/// A packaged publication has the extension `.ebrl`.
	FileExtension = "file-extension", Error, "4.7";
	/// A packaged publication starts with an uncompressed `mimetype` file.
	Mimetype = "mimetype", Error, "4.7";
	/// `META-INF/container.xml` names the package document first.
	Container = "container", Error, "4.7";
	/// The default rendition is the braille one.
	DefaultRendition = "default-rendition", Error, "4.5";
	/// `package.opf` and `index.html` are in the publication root.
	RequiredFile = "required-file", Error, "4.2";
	/// File names work on every system.
	FileName = "file-name", Error, "4.3";
	/// Fonts aren't obfuscated.
	FontObfuscation = "font-obfuscation", Warning, "4.7";
	/// XML files are UTF-8.
	Encoding = "encoding", Error, "3.8";
	/// XML files are well-formed.
	WellFormed = "well-formed", Error, "3.8";
	/// Resources without guaranteed support have a fallback.
	ForeignResource = "foreign-resource", Error, "3.3";
	/// Fallbacks aren't in the manifest.
	ManifestFallback = "manifest-fallback", Error, "3.4";
	/// Resources are inside the publication.
	RemoteResource = "remote-resource", Error, "3.5";
	/// References don't start with a slash.
	PathAbsolute = "path-absolute", Error, "4.4";
	/// The package element is an EPUB 3 one, with a unique identifier.
	PackageElement = "package-element", Error, "5.2";
	/// The required metadata is there.
	MissingMetadata = "missing-metadata", Error, "5.3.3";
	/// Metadata allowed only once is there only once.
	RepeatedMetadata = "repeated-metadata", Error, "5.3.3";
	/// Metadata has a value the specification allows.
	MetadataValue = "metadata-value", Error, "5.3.3";
	/// Metadata is written in the recommended way.
	MetadataForm = "metadata-form", Warning, "5.3.3";
	/// The recommended metadata is there.
	RecommendedMetadata = "recommended-metadata", Warning, "5.3.4";
	/// The manifest lists every resource, and each one exists.
	Manifest = "manifest", Error, "5.4";
	/// The spine lists content documents from the manifest.
	Spine = "spine", Error, "5.5";
	/// The package document has no collections, or deprecated or legacy features.
	UnsupportedFeature = "unsupported-feature", Error, "5.6";
	/// Content documents are XHTML.
	ContentDocument = "content-document", Error, "6.2";
	/// Text is in Unicode braille.
	NonBrailleText = "non-braille-text", Warning, "6.2.1";
	/// Styles don't add text that isn't braille.
	NonBrailleStyle = "non-braille-style", Warning, "6.2.1";
	/// There are no scripts.
	Script = "script", Error, "6.2.3";
	/// Forms don't submit.
	FormAction = "form-action", Error, "6.2.3";
	/// Style sheets are UTF-8.
	StyleEncoding = "style-encoding", Error, "6.3.2";
	/// Styles don't use `-epub-` properties.
	EpubProperty = "epub-property", Error, "6.3.2";
	/// Styles leave fonts and colors to the reading system.
	FontProperty = "font-property", Warning, "6.3.2";
	/// Lengths are relative to the font.
	AbsoluteLength = "absolute-length", Warning, "6.3.2";
	/// Media queries don't use the `braille` type.
	BrailleMedia = "braille-media", Error, "6.3.3";
	/// Media queries don't tell braille displays from screens.
	DeviceMedia = "device-media", Warning, "6.3.3";
	/// Lengths in media queries are relative to the font.
	MediaLength = "media-length", Warning, "6.3.3";
	/// The layout isn't fixed.
	FixedLayout = "fixed-layout", Error, "7";
	/// The entry page links to the package document.
	PublicationLink = "publication-link", Error, "8.2";
	/// The entry page isn't part of the reading order.
	EntryPageInSpine = "entry-page-in-spine", Warning, "8.2";
	/// The entry page has a table of contents.
	TableOfContents = "table-of-contents", Error, "8.3.1";
	/// A page list gives each page in braille and print.
	PageList = "page-list", Error, "8.3.2";
	/// Landmarks say what they are.
	Landmarks = "landmarks", Error, "8.3.3";
}

impl Rule {
	/// The address of its [`section`](Self::section) in the published specification.
	#[must_use]
	pub fn url(self) -> String {
		let anchor = match self.section() {
			"3.3" => "foreign-res",
			"3.4" => "fallbacks",
			"3.5" => "res-location",
			"3.8" => "xml-conformance",
			"4.2" => "fileset-structure",
			"4.3" => "fileset-naming",
			"4.4" => "fileset-urls",
			"4.5" => "multiple-renditions",
			"4.7" => "ebrl-packaged-fileset",
			"5.2" => "package-elem",
			"5.3.3" => "meta-req",
			"5.3.4" => "meta-rec",
			"5.4" => "manifest",
			"5.5" => "spine",
			"5.6" => "package-unsupported",
			"6.2" => "xhtml",
			"6.2.1" => "xhtml-char-encoding",
			"6.2.3" => "xhtml-no-support",
			"6.3.2" => "css-req",
			"6.3.3" => "media-queries",
			"7" => "ebrl-rendering-control",
			"8.2" => "nav-req",
			"8.3.1" => "nav-toc",
			"8.3.2" => "page-list",
			"8.3.3" => "landmarks",
			_ => "",
		};
		format!("https://daisy.github.io/ebraille/published/1.0/#{anchor}")
	}
}

/// A place where a publication breaks a [`Rule`].
///
/// It displays as one line, such as `error: package.opf: dc:format is missing (5.3.3, missing-metadata)`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Finding {
	/// The rule it breaks.
	pub rule: Rule,
	/// The file it is in, from the publication root.
	pub path: String,
	/// The line it is on, or the first when there are several.
	pub line: Option<u32>,
	/// What is wrong, in English.
	pub message: String,
	/// How many times the file does this.
	pub count: usize,
}

/// What [`check()`] found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Report {
	/// Everything found, file by file.
	pub findings: Vec<Finding>,
}

impl Report {
	/// Whether there are no errors. There might still be warnings.
	#[must_use]
	pub fn passed(&self) -> bool {
		self.errors().next().is_none()
	}

	/// The findings that are errors.
	pub fn errors(&self) -> impl Iterator<Item = &Finding> {
		self.findings.iter().filter(|finding| finding.rule.severity() == Severity::Error)
	}

	/// The findings that are warnings.
	pub fn warnings(&self) -> impl Iterator<Item = &Finding> {
		self.findings.iter().filter(|finding| finding.rule.severity() == Severity::Warning)
	}
}

/// Findings as they are made, with the same problem in one file as one finding.
#[derive(Default)]
struct Findings {
	list: Vec<Finding>,
	/// Where each problem of the latest file is in the list.
	places: HashMap<(Rule, String), usize>,
}

impl Findings {
	fn add(&mut self, rule: Rule, path: &str, line: Option<u32>, message: impl Into<String>) {
		let message = message.into();
		self.add_problem(rule, path, line, &message, || message.clone());
	}

	/// Adds a finding that gives the first example in the file, and only counts the ones after it.
	fn add_example(
		&mut self,
		rule: Rule,
		path: &str,
		line: Option<u32>,
		problem: &str,
		example: impl FnOnce() -> String,
	) {
		self.add_problem(rule, path, line, problem, || format!("{problem}, such as {}", example()));
	}

	fn add_problem(
		&mut self,
		rule: Rule,
		path: &str,
		line: Option<u32>,
		problem: &str,
		message: impl FnOnce() -> String,
	) {
		if self.list.last().is_some_and(|finding| finding.path != path) {
			self.places.clear();
		}
		let place = *self.places.entry((rule, problem.to_owned())).or_insert(self.list.len());
		if let Some(finding) = self.list.get_mut(place) {
			finding.count += 1;
			return;
		}
		self.list.push(Finding { rule, path: path.to_owned(), line, message: message(), count: 1 });
	}
}

impl fmt::Display for Severity {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Warning => "warning",
			Self::Error => "error",
		})
	}
}

impl fmt::Display for Finding {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{}: {}", self.rule.severity(), self.path)?;
		if let Some(line) = self.line {
			write!(f, ":{line}")?;
		}
		write!(f, ": {}", self.message)?;
		if self.count > 1 {
			write!(f, ", {} times", self.count)?;
		}
		write!(f, " ({}, {})", self.rule.section(), self.rule.id())
	}
}

/// Checks a publication against eBraille 1.0: an `.ebrl` file, or a publication's folder.
///
/// Only the default rendition is checked, as most of the rules are for braille. See the [crate's introduction](crate#checking) for what is left to `EPUBCheck`.
///
/// # Errors
///
/// If the publication can't be opened, such as when it isn't a ZIP file. Mistakes in its files are in the report.
pub fn check(path: impl AsRef<Path>) -> Result<Report> {
	let path = path.as_ref();
	let mut files = Files::open(path)?;
	let mut report = run(&mut files)?;
	if files.is_packaged() && path.extension().is_none_or(|extension| extension != "ebrl") {
		let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
		let message = "a packaged publication needs the extension .ebrl".to_owned();
		report.findings.insert(0, Finding { rule: Rule::FileExtension, path: name, line: None, message, count: 1 });
	}
	Ok(report)
}

/// Checks an `.ebrl` file from any source of bytes, as [`check()`] does. The extension of the file it came from isn't checked.
///
/// Unlike [`Publication::check`](crate::Publication::check), this also works when the package document is missing or damaged, which is then in the report.
///
/// # Errors
///
/// If it isn't a ZIP file, or can't be read. Mistakes in its files are in the report.
pub fn check_reader(reader: impl Read + Seek + Send + 'static) -> Result<Report> {
	run(&mut Files::zip(Box::new(reader))?)
}

pub fn run(files: &mut Files) -> Result<Report> {
	let mut checker = Checker { files, report: Findings::default(), media_types: HashMap::new() };
	let path = checker.file_set()?;
	if let Some(package) = checker.package(&path)? {
		checker.contents(&package)?;
	}
	Ok(Report { findings: checker.report.list })
}

struct Checker<'a> {
	files: &'a mut Files,
	report: Findings,
	/// The media type of each file in the manifest, by path.
	media_types: HashMap<String, String>,
}

impl Checker<'_> {
	/// Reads an XML or CSS file. One that is missing gives `None`, as it is reported where it is referred to.
	fn text(&mut self, path: &str, encoding: Rule) -> Result<Option<String>> {
		match self.files.read_text(path) {
			Ok(text) => Ok(Some(text)),
			Err(Error::NotFound(_)) => Ok(None),
			Err(Error::NotUtf8(_)) => {
				self.report.add(encoding, path, None, "isn't UTF-8");
				Ok(None)
			}
			Err(error) => Err(error),
		}
	}

	fn malformed(&mut self, path: &str, error: &roxmltree::Error) {
		self.report.add(Rule::WellFormed, path, Some(error.pos().row), format!("isn't well-formed XML: {error}"));
	}

	/// Reports a reference to a resource that isn't in the publication, and gives back the path of one that is.
	fn resource(&mut self, path: &str, line: Option<u32>, href: &str, reference: &Reference) -> Option<String> {
		let (rule, problem) = match reference {
			Reference::Local { path, .. } if !self.files.contains(path) => {
				(Rule::Manifest, "which isn't in the publication")
			}
			Reference::Local { path, .. } if !self.media_types.contains_key(path) => {
				(Rule::Manifest, "which isn't in the manifest")
			}
			Reference::Local { path, .. } => return Some(path.clone()),
			Reference::Data => return None,
			Reference::Absolute => (Rule::RemoteResource, "which is outside the publication"),
			Reference::PathAbsolute => (Rule::PathAbsolute, "which starts with a slash"),
			Reference::Outside => (Rule::RemoteResource, "which is outside the publication root"),
		};
		self.report.add(rule, path, line, format!("refers to \"{href}\", {problem}"));
		None
	}
}

/// Whether text has only what eBraille allows in content: Unicode braille, white space and soft hyphens.
fn is_braille(text: &str) -> bool {
	text.chars().all(is_allowed)
}

const fn is_allowed(c: char) -> bool {
	matches!(c, '\u{2800}'..='\u{28FF}' | '\t' | '\n' | '\r' | ' ' | '\u{A0}' | '\u{AD}')
}

/// The first part of a text that isn't braille, up to the next braille.
fn print_in(text: &str) -> Option<&str> {
	let print = &text[text.find(|c| !is_allowed(c))?..];
	print.split(|c| matches!(c, '\u{2800}'..='\u{28FF}')).next()
}

/// The start of a text, to show what a finding is about.
fn sample(text: &str) -> String {
	const LENGTH: usize = 40;
	let text = crate::xml::collapse(text);
	match text.char_indices().nth(LENGTH) {
		Some((end, _)) => format!("\"{}…\"", &text[..end]),
		None => format!("\"{text}\""),
	}
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;

	use super::Rule;

	#[test]
	fn every_rule_has_its_own_id() {
		assert_eq!(Rule::ALL.iter().map(|rule| rule.id()).collect::<HashSet<_>>().len(), Rule::ALL.len());
	}

	#[test]
	fn every_rule_links_to_its_section() {
		for rule in Rule::ALL {
			assert!(!rule.url().ends_with('#'), "{} has no anchor", rule.section());
		}
	}
}
