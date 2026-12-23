//! Builds small publications, breaks them one way at a time, and checks that each break is found.

use std::{
	collections::HashSet,
	env, fs,
	io::{Cursor, Write},
	path::PathBuf,
	process,
};

use ebraille::{CellType, Error, Grade, Publication, Reference, Report, Rule};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MIMETYPE: &str = "application/epub+zip";

const CONTAINER: &str = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0">
	<rootfiles><rootfile full-path="package.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

const PACKAGE: &str = r##"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
	<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
		<dc:title>World
			Cultures</dc:title>
		<dc:creator id="author">Sarah Bednarz</dc:creator>
		<meta property="role" refines="#author">aut</meta>
		<dc:format>eBraille 1.0</dc:format>
		<dc:identifier id="uid">41f1328c-0571-4e71-8be8-e65bc148281a</dc:identifier>
		<dc:language>en-Brai-US</dc:language>
		<dc:date>2025-02-14T12:00:00+00:00</dc:date>
		<meta property="dcterms:dateCopyrighted">2004</meta>
		<meta property="dcterms:modified">2025-02-14T12:00:00Z</meta>
		<meta property="a11y:brailleCellType">6</meta>
		<meta property="a11y:brailleSystem">UEB grade2</meta>
		<meta property="a11y:completeTranscription">false</meta>
		<meta property="a11y:producer">DAISY Consortium</meta>
		<meta property="a11y:tactileGraphics">PNG, PDF</meta>
		<dc:publisher>DAISY Consortium</dc:publisher>
		<dc:description>A sample.</dc:description>
		<dc:rights>All rights reserved.</dc:rights>
		<dc:source id="src">urn:isbn:9780618596645</dc:source>
		<meta property="dcterms:date" refines="#src">2004</meta>
		<dc:subject>Social Studies</dc:subject>
		<meta property="dcterms:educationLevel">06 and up</meta>
	</metadata>
	<manifest>
		<item id="nav" href="index.html" media-type="application/xhtml+xml" properties="nav"/>
		<item id="one" href="ebraille/one.html" media-type="application/xhtml+xml" properties="mathml"/>
		<item id="notes" href="ebraille/notes.html" media-type="application/xhtml+xml"/>
		<item id="css" href="ebraille/book.css" media-type="text/css"/>
		<item id="map" href="ebraille/map%201.png" media-type="image/png"/>
		<item id="pdf" href="ebraille/map.pdf" media-type="application/pdf"/>
	</manifest>
	<spine><itemref idref="one"/><itemref idref="notes" linear="no"/></spine>
</package>"##;

const ENTRY_PAGE: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
	<head><title>Contents</title><link rel="publication" href="package.opf" type="application/oebps-package+xml"/></head>
	<body>
		<nav epub:type="toc" role="doc-toc" aria-label="Contents"><ol>
			<li><span>⠠⠏⠜⠞</span><ol><li><a href="ebraille/one.html">⠠⠕⠝⠑</a></li></ol></li>
			<li><a href="ebraille/notes.html">⠠⠝⠕⠞⠑⠎</a></li>
		</ol></nav>
		<nav epub:type="page-list" role="doc-pagelist"><ol><li><a href="ebraille/one.html#p1" title="1">⠼⠁</a></li></ol></nav>
		<nav epub:type="landmarks"><ol><li><a epub:type="bodymatter" href="ebraille/one.html">⠃⠕⠙⠽</a></li></ol></nav>
	</body>
</html>"#;

const CHAPTER: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<?xml-stylesheet href="book.css" media="print"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml">
	<head><title>One</title><link rel="stylesheet" href="book.css"/></head>
	<body>
		<h1 id="p1">⠠⠕⠝⠑&#xA0;</h1>
		<p style="margin: 1em">⠠⠺⠑<wbr/>⠇⠇ <a href="https://example.com">⠺⠑⠃</a> <a href="notes.html#n">⠼⠁</a></p>
		<object data="map.pdf"><img src="map%201.png" alt="⠍⠁⠏"/></object>
		<math xmlns="http://www.w3.org/1998/Math/MathML"><mi>x</mi></math>
	</body>
</html>"#;

const NOTES: &str = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Notes</title></head><body><p id="n">⠝</p></body></html>"#;

const CSS: &str = "p { margin: 0 2ch }\n.toc { list-style: none }\n";

const IMAGE: &[u8] = include_bytes!("map.png");

type Book = Vec<(String, Vec<u8>)>;

fn book() -> Book {
	let files = [
		("mimetype", MIMETYPE),
		("META-INF/container.xml", CONTAINER),
		("package.opf", PACKAGE),
		("index.html", ENTRY_PAGE),
		("ebraille/one.html", CHAPTER),
		("ebraille/notes.html", NOTES),
		("ebraille/book.css", CSS),
		("ebraille/map.pdf", "%PDF-1.4"),
	];
	let image = ("ebraille/map 1.png".to_owned(), IMAGE.to_vec());
	files.into_iter().map(|(name, text)| (name.to_owned(), text.as_bytes().to_vec())).chain([image]).collect()
}

/// The book with one piece of text replaced.
fn with(path: &str, old: &str, new: &str) -> Book {
	let mut book = book();
	let (_, file) = book.iter_mut().find(|(name, _)| name == path).expect("a file to change");
	let text = String::from_utf8(file.clone()).unwrap();
	assert!(text.contains(old), "{path} has no {old}");
	*file = text.replacen(old, new, 1).into_bytes();
	book
}

fn with_file(path: &str, contents: &[u8]) -> Book {
	let mut book = without(path);
	book.push((path.to_owned(), contents.to_vec()));
	book
}

fn without(path: &str) -> Book {
	book().into_iter().filter(|(name, _)| name != path).collect()
}

fn zip(book: &Book) -> Vec<u8> {
	let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
	for (name, contents) in book {
		let method = if name == "mimetype" { CompressionMethod::Stored } else { CompressionMethod::Deflated };
		zip.start_file(name.as_str(), SimpleFileOptions::default().compression_method(method)).unwrap();
		zip.write_all(contents).unwrap();
	}
	zip.finish().unwrap().into_inner()
}

fn open(book: &Book) -> Publication {
	Publication::from_reader(Cursor::new(zip(book))).expect("a publication that opens")
}

/// A folder that is deleted at the end of a test.
struct Folder(PathBuf);

impl Folder {
	fn new(name: &str) -> Self {
		let path = env::temp_dir().join(format!("ebraille-{}-{name}", process::id()));
		fs::create_dir_all(&path).unwrap();
		Self(path)
	}

	fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
		let path = self.0.join(name);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, contents).unwrap();
		path
	}
}

impl Drop for Folder {
	fn drop(&mut self) {
		fs::remove_dir_all(&self.0).ok();
	}
}

fn check(name: &str, book: &Book) -> Report {
	let folder = Folder::new(name);
	ebraille::check(folder.write("book.ebrl", &zip(book))).expect("a publication that can be read")
}

fn check_bytes(book: &Book) -> Report {
	ebraille::check_reader(Cursor::new(zip(book))).expect("a publication that can be read")
}

fn lines(report: &Report) -> Vec<String> {
	report.findings.iter().map(ToString::to_string).collect()
}

#[test]
fn a_good_publication_has_no_findings() {
	assert_eq!(lines(&check("good", &book())), Vec::<String>::new());
}

#[test]
#[expect(clippy::too_many_lines, reason = "most of it is the table of cases")]
fn every_broken_rule_is_found_alone() {
	let (package, page, chapter, css) = ("package.opf", "index.html", "ebraille/one.html", "ebraille/book.css");
	let item = r#"<item id="pdf""#;
	let body = "<h1 id=\"p1\">";
	let cases: Vec<(Rule, Book)> = vec![
		(Rule::Mimetype, without("mimetype")),
		(Rule::Mimetype, with("mimetype", MIMETYPE, "application/epub+zip\n")),
		(Rule::Container, without("META-INF/container.xml")),
		(Rule::Container, with("META-INF/container.xml", "rootfile ", "other ")),
		(Rule::Container, with("META-INF/container.xml", "package.opf", "missing.opf")),
		(
			Rule::DefaultRendition,
			with(
				"META-INF/container.xml",
				"<rootfile ",
				r#"<rootfile xmlns:rendition="http://www.idpf.org/2013/rendition" rendition:accessMode="textual" "#,
			),
		),
		(Rule::FileName, with_file("ebraille/what?.txt", b"")),
		(Rule::FileName, with_file("ebraille/MAP.pdf", b"")),
		(Rule::FontObfuscation, with_file("META-INF/encryption.xml", b"<e a='http://www.idpf.org/2008/embedding'/>")),
		(Rule::Encoding, with_file("ebraille/notes.html", b"\xFF\xFE<\0h\0")),
		(Rule::WellFormed, with(chapter, "</h1>", "")),
		(Rule::WellFormed, with(package, "</metadata>", "")),
		(Rule::WellFormed, with("META-INF/container.xml", "</container>", "")),
		(Rule::ForeignResource, with(chapter, r#"<img src="map%201.png" alt="⠍⠁⠏"/>"#, "")),
		(Rule::ForeignResource, with(chapter, r#"src="map%201.png""#, r#"src="map.pdf""#)),
		(Rule::ManifestFallback, with(package, item, r#"<item fallback="map" id="pdf""#)),
		(Rule::RemoteResource, with(chapter, "map%201.png", "https://example.com/map.png")),
		(Rule::RemoteResource, with(css, "0 2ch", "0; background: url(../../map.png)")),
		(Rule::PathAbsolute, with(chapter, "notes.html#n", "/ebraille/notes.html")),
		(Rule::PackageElement, with(package, r#"version="3.0""#, r#"version="2.0""#)),
		(Rule::PackageElement, with(package, r#"unique-identifier="uid""#, r#"unique-identifier="src""#)),
		(Rule::PackageElement, with(package, "http://www.idpf.org/2007/opf", "http://example.com")),
		(Rule::MissingMetadata, with(package, "<dc:format>eBraille 1.0</dc:format>", "")),
		(Rule::RepeatedMetadata, with(package, "<dc:format>", "<dc:format>eBraille 1.0</dc:format><dc:format>")),
		(Rule::MetadataValue, with(package, "en-Brai-US", "en-US")),
		(Rule::MetadataValue, with(package, "2025-02-14T12:00:00Z", "2025-02-14")),
		(Rule::MetadataValue, with(package, "PNG, PDF", "false")),
		(Rule::MetadataValue, with(package, "Sarah Bednarz", " ")),
		(
			Rule::MetadataValue,
			with(package, "<dc:format>", r#"<meta property="a11y:minimumCells">0</meta><dc:format>"#),
		),
		(Rule::MetadataForm, with(package, "UEB grade2", "UEB grade 2")),
		(Rule::MetadataForm, with(package, "urn:isbn:9780618596645", "9780618596645")),
		(Rule::RecommendedMetadata, with(package, "<dc:subject>Social Studies</dc:subject>", "")),
		(Rule::Manifest, without("ebraille/map.pdf")),
		(Rule::Manifest, with(chapter, "notes.html#n", "missing.html")),
		(Rule::Manifest, with(package, r#" properties="nav""#, "")),
		(Rule::Manifest, with(package, item, r#"<item id="map""#)),
		(
			Rule::Manifest,
			with(
				package,
				item,
				r#"<item id="again" href="ebraille/map.pdf" media-type="application/pdf"/><item id="pdf""#,
			),
		),
		(Rule::Spine, with(package, r#"idref="one""#, r#"idref="none""#)),
		(Rule::Spine, with(package, r#"idref="one""#, r#"idref="map""#)),
		(Rule::Spine, with(package, r#"idref="one""#, r#"idref="notes""#)),
		(Rule::Spine, with(package, r#"<itemref idref="one"/><itemref idref="notes" linear="no"/>"#, "")),
		(Rule::UnsupportedFeature, with(package, "</spine>", "</spine><guide/>")),
		(Rule::UnsupportedFeature, with(package, "<spine>", r#"<spine toc="nav">"#)),
		(Rule::UnsupportedFeature, with(package, "</metadata>", r#"<meta name="cover" content="map"/></metadata>"#)),
		(Rule::ContentDocument, with(chapter, "http://www.w3.org/1999/xhtml", "http://example.com")),
		(Rule::NonBrailleText, with(chapter, body, "<h1 id=\"p1\">One ")),
		(Rule::NonBrailleText, with(chapter, "alt=\"⠍⠁⠏\"", "alt=\"map\"")),
		(Rule::NonBrailleStyle, with(css, "none", "decimal")),
		(Rule::Script, with(chapter, body, "<script/><h1 id=\"p1\">")),
		(Rule::FormAction, with(chapter, body, "<form action=\"one.html\"/><h1 id=\"p1\">")),
		(Rule::StyleEncoding, with_file(css, b"p { margin: 0 } /* \xE9 */")),
		(Rule::EpubProperty, with(css, "margin", "-epub-hyphens: none; margin")),
		(Rule::FontProperty, with(chapter, "margin: 1em", "color: red")),
		(Rule::FontProperty, with(chapter, "</head>", "<style>p { font-size: 2em }</style></head>")),
		(Rule::AbsoluteLength, with(css, "2ch", "2px")),
		(Rule::BrailleMedia, with(chapter, r#"media="print""#, r#"media="braille""#)),
		(Rule::DeviceMedia, with(chapter, r#"rel="stylesheet""#, r#"rel="stylesheet" media="screen""#)),
		(Rule::MediaLength, with_file(css, b"@media (width > 600px) { p { margin: 0 } }")),
		(
			Rule::FixedLayout,
			with(package, "</metadata>", r#"<meta property="rendition:layout">pre-paginated</meta></metadata>"#),
		),
		(Rule::FixedLayout, with(package, r#"idref="one""#, r#"idref="one" properties="rendition:spread-none""#)),
		(Rule::PublicationLink, with(page, r#"rel="publication""#, r#"rel="other""#)),
		(Rule::EntryPageInSpine, with(package, "<spine>", r#"<spine><itemref idref="nav"/>"#)),
		(Rule::TableOfContents, with(page, r#"epub:type="toc""#, "")),
		(Rule::TableOfContents, with(page, r#"role="doc-toc""#, "")),
		(Rule::PageList, with(page, r#"role="doc-pagelist""#, "")),
		(Rule::PageList, with(page, r#" title="1""#, "")),
		(
			Rule::PageList,
			with(page, "⠼⠁</a>", "⠼⠁</a><ol><li><a href=\"ebraille/one.html\" title=\"2\">⠼⠃</a></li></ol>"),
		),
		(Rule::Landmarks, with(page, r#"epub:type="bodymatter""#, "")),
	];
	let mut tested: HashSet<Rule> = HashSet::new();
	for (index, (rule, book)) in cases.iter().enumerate() {
		let report = check(&format!("case-{index}"), book);
		let found: HashSet<Rule> = report.findings.iter().map(|finding| finding.rule).collect();
		assert_eq!(found, HashSet::from([*rule]), "case {index}: {:#?}", lines(&report));
		tested.insert(*rule);
	}
	// These have tests of their own below.
	tested.extend([Rule::FileExtension, Rule::RequiredFile]);
	let untested: Vec<_> = Rule::ALL.iter().filter(|rule| !tested.contains(rule)).collect();
	assert!(untested.is_empty(), "rules without a test: {untested:?}");
}

#[test]
fn findings_say_where_and_what() {
	let report = check("messages", &with("package.opf", "UEB grade2", "UEB grade 2"));
	let expected = r#"warning: package.opf:14: a11y:brailleSystem is "UEB grade 2", but should be written as the registry does, such as "UEB grade2" (5.3.3, metadata-form)"#;
	assert_eq!(lines(&report), [expected]);
	assert!(report.passed(), "a warning is not a failure");
	let report = check("counts", &with("ebraille/book.css", "0 2ch", "1px 2px 3px"));
	assert_eq!(lines(&report), ["warning: ebraille/book.css:1: has a length in px, 3 times (6.3.2, absolute-length)"]);
	let report = check("text", &with("ebraille/one.html", "⠠⠕⠝⠑&#xA0;", "⠠⠕⠝⠑ One, two ⠠⠕⠝⠑"));
	let expected =
		r#"warning: ebraille/one.html:7: has text that isn't braille, such as "One, two" (6.2.1, non-braille-text)"#;
	assert_eq!(lines(&report), [expected]);
	let report = check("break", &with("ebraille/one.html", "⠠⠕⠝⠑", "⠠⠕\u{200B}⠝⠑"));
	let expected = "warning: ebraille/one.html:7: has U+200B in its text, where eBraille uses the wbr element (6.2.1, non-braille-text)";
	assert_eq!(lines(&report), [expected]);
}

#[test]
fn a_missing_package_document_or_entry_page_is_reported() {
	for path in ["package.opf", "index.html"] {
		let report = check(&format!("without-{path}"), &without(path));
		assert!(report.errors().any(|finding| finding.rule == Rule::RequiredFile && finding.path == path));
		assert!(!report.passed());
	}
}

#[test]
fn a_book_too_damaged_to_open_can_be_checked_from_memory() {
	assert_eq!(lines(&check_bytes(&book())), Vec::<String>::new());
	let cases = [
		(Rule::RequiredFile, without("package.opf")),
		(Rule::WellFormed, with("package.opf", "</metadata>", "")),
		(Rule::WellFormed, with("META-INF/container.xml", "</rootfiles>", "")),
		(Rule::Encoding, with_file("package.opf", b"<package>\xFF</package>")),
	];
	for (rule, book) in cases {
		assert!(Publication::from_reader(Cursor::new(zip(&book))).is_err(), "{} should not open", rule.id());
		assert!(check_bytes(&book).errors().any(|finding| finding.rule == rule), "{} is not reported", rule.id());
	}
	assert!(matches!(ebraille::check_reader(Cursor::new(b"not a zip".to_vec())), Err(Error::Zip(_))));
}

#[test]
fn only_a_packaged_publication_needs_the_extension() {
	let folder = Folder::new("extension");
	let report = ebraille::check(folder.write("book.epub", &zip(&book()))).unwrap();
	assert_eq!(report.findings.iter().map(|finding| finding.rule).collect::<Vec<_>>(), [Rule::FileExtension]);
}

#[test]
fn a_folder_needs_no_container_or_mimetype() {
	let folder = Folder::new("folder");
	for (name, contents) in book().iter().filter(|(name, _)| name != "mimetype" && !name.starts_with("META-INF/")) {
		folder.write(name, contents);
	}
	for path in [folder.0.clone(), folder.0.join("package.opf"), folder.0.join("index.html")] {
		assert_eq!(lines(&ebraille::check(&path).unwrap()), Vec::<String>::new(), "{}", path.display());
		let mut publication = Publication::open(&path).unwrap();
		assert!(!publication.is_packaged());
		assert_eq!(publication.read("ebraille/map 1.png").unwrap(), IMAGE);
		assert!(matches!(publication.read("../book.ebrl"), Err(Error::NotFound(_))));
	}
}

#[test]
fn scripts_are_allowed_in_the_entry_page_only_outside_the_spine() {
	let scripted = with("index.html", "</head>", "<script>start()</script></head>");
	assert_eq!(lines(&check("scripted", &scripted)), Vec::<String>::new());
	let missing = check("script-file", &with("index.html", "</head>", "<script src=\"app.js\"></script></head>"));
	assert_eq!(missing.findings.iter().map(|finding| finding.rule).collect::<Vec<_>>(), [Rule::Manifest]);
	let mut in_spine = with("package.opf", "<spine>", r#"<spine><itemref idref="nav"/>"#);
	in_spine.retain(|(name, _)| name != "index.html");
	in_spine.extend(scripted.into_iter().filter(|(name, _)| name == "index.html"));
	assert!(check("scripted-spine", &in_spine).errors().any(|finding| finding.rule == Rule::Script));
}

#[test]
fn the_specifications_own_example_breaks_two_of_its_rules() {
	// Example 41 of eBraille 1.0 gives these two values.
	let mut book = with("package.opf", "UEB grade2", "UEB grade 2");
	let (_, package) = book.iter_mut().find(|(name, _)| name == "package.opf").unwrap();
	*package = String::from_utf8(package.clone()).unwrap().replace("PNG, PDF", "false").into_bytes();
	let rules: Vec<_> = check("example", &book).findings.iter().map(|finding| finding.rule).collect();
	assert_eq!(rules, [Rule::MetadataForm, Rule::MetadataValue]);
}

#[test]
fn reads_what_a_publication_is() {
	let mut publication = open(&book());
	let package = publication.package().clone();
	let metadata = &package.metadata;
	assert_eq!(metadata.title(), Some("World Cultures"));
	assert_eq!(metadata.creators().collect::<Vec<_>>(), ["Sarah Bednarz"]);
	assert_eq!(metadata.languages().collect::<Vec<_>>(), ["en-Brai-US"]);
	assert_eq!(metadata.braille_codes().map(|code| code.grade).collect::<Vec<_>>(), [Grade::Two]);
	assert_eq!(metadata.cell_type(), Some(CellType::Six));
	assert_eq!(metadata.is_complete(), Some(false));
	assert_eq!(metadata.tactile_graphics().collect::<Vec<_>>(), ["PNG", "PDF"]);
	assert_eq!(metadata.values("dcterms:date").count(), 0, "that date is the source's");
	assert_eq!(metadata.refining("src").map(|entry| entry.value.as_str()).collect::<Vec<_>>(), ["2004"]);
	assert_eq!(package.identifier(), Some("41f1328c-0571-4e71-8be8-e65bc148281a"));
	assert_eq!(package.reading_order().collect::<Vec<_>>(), ["ebraille/one.html", "ebraille/notes.html"]);
	assert_eq!(package.spine.iter().map(|item| item.linear).collect::<Vec<_>>(), [true, false]);
	assert_eq!(package.item("map").unwrap().location.path(), Some("ebraille/map 1.png"));
	assert!(publication.read_text("ebraille/one.html").unwrap().contains("⠠⠕⠝⠑"));
	let navigation = publication.navigation(&package).unwrap();
	assert_eq!(navigation.contents[0].label, "⠠⠏⠜⠞");
	assert_eq!(navigation.contents[0].target, None);
	assert_eq!(navigation.contents[0].children[0].label, "⠠⠕⠝⠑");
	assert_eq!(navigation.pages[0].title.as_deref(), Some("1"));
	let target = Reference::Local { path: "ebraille/one.html".to_owned(), fragment: Some("p1".to_owned()) };
	assert_eq!(navigation.pages[0].target, Some(target));
	assert_eq!(navigation.landmarks[0].kind.as_deref(), Some("bodymatter"));
}

#[test]
fn reads_and_checks_a_book_with_its_print_beside_it() {
	let print = r#"<rootfile xmlns:rendition="http://www.idpf.org/2013/rendition" full-path="original/package.opf" media-type="application/oebps-package+xml" rendition:accessMode="textual"/></rootfiles>"#;
	let mut book = with("META-INF/container.xml", "</rootfiles>", print);
	let package = PACKAGE.replace("en-Brai-US", "en-US").replace("ebraille/", "").replace("World", "Print");
	book.push(("original/package.opf".to_owned(), package.into_bytes()));
	assert_eq!(lines(&check("renditions", &book)), Vec::<String>::new());
	let mut publication = open(&book);
	assert_eq!(publication.package().path, "package.opf");
	let print = publication.renditions()[1].clone();
	assert_eq!(print.access_mode.as_deref(), Some("textual"));
	let package = publication.rendition_package(&print).unwrap();
	assert_eq!(package.metadata.title(), Some("Print Cultures"));
	assert_eq!(package.item("one").unwrap().location.path(), Some("original/one.html"));
}

#[test]
fn hostile_books_give_an_error_and_nothing_worse() {
	assert!(matches!(Publication::from_reader(Cursor::new(b"not a zip".to_vec())), Err(Error::Zip(_))));
	assert!(matches!(Publication::open("no such book.ebrl"), Err(Error::Io(_))));
	let whole = zip(&book());
	for length in (0..whole.len()).step_by(97) {
		if let Ok(mut publication) = Publication::from_reader(Cursor::new(whole[..length].to_vec())) {
			publication.check().ok();
		}
	}
	let depth = 20_000;
	let nested = format!("{}⠁{}", "<ol><li><a href=\"#a\">⠁</a>".repeat(depth), "</li></ol>".repeat(depth));
	let page = ENTRY_PAGE.replace("<ol>\n", &format!("{nested}<ol>\n"));
	let mut publication = open(&with_file("index.html", page.as_bytes()));
	let package = publication.package().clone();
	publication.navigation(&package).ok();
	publication.check().ok();
	let entities = r#"<!DOCTYPE html [<!ENTITY a "⠁⠁⠁⠁⠁⠁⠁⠁"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;">]>"#;
	let chapter = CHAPTER.replace("<!DOCTYPE html>", entities).replace("⠠⠺⠑", "&d;&d;&d;&d;&d;&d;&d;&d;");
	open(&with_file("ebraille/one.html", chapter.as_bytes())).check().unwrap();
}
