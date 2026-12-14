use std::{
	io::{Read, Seek},
	path::Path,
};

use crate::{
	Error, Navigation, Package, Rendition, Report, Result, check,
	container::{self, PACKAGE},
	files::Files,
};

/// An eBraille publication, packaged as an `.ebrl` file or as a folder of files.
///
/// Opening one is forgiving, so books with mistakes can still be read. [`check`](Self::check) says what is wrong with them.
#[derive(Debug)]
pub struct Publication {
	files: Files,
	renditions: Vec<Rendition>,
	package: Package,
}

impl Publication {
	/// Opens an `.ebrl` file, a publication's folder, or the `package.opf` or `index.html` in that folder.
	///
	/// # Errors
	///
	/// If the file can't be read, or has no package document that can be.
	pub fn open(path: impl AsRef<Path>) -> Result<Self> {
		Self::from_files(Files::open(path.as_ref())?)
	}

	/// Opens an `.ebrl` file from any source of bytes.
	///
	/// # Errors
	///
	/// If it isn't a ZIP file, or has no package document that can be read.
	pub fn from_reader(reader: impl Read + Seek + Send + 'static) -> Result<Self> {
		Self::from_files(Files::zip(Box::new(reader))?)
	}

	fn from_files(mut files: Files) -> Result<Self> {
		let renditions = container::renditions(&mut files)?;
		let path = renditions.first().map_or(PACKAGE, |rendition| &rendition.path).to_owned();
		let package = Package::parse(&path, &files.read_text(&path)?)?;
		Ok(Self { files, renditions, package })
	}

	/// The package document of the default rendition, which is the braille.
	#[must_use]
	pub const fn package(&self) -> &Package {
		&self.package
	}

	/// Every version of the book the publication holds, the default one first.
	#[must_use]
	pub fn renditions(&self) -> &[Rendition] {
		&self.renditions
	}

	/// Reads the package document of one of the [`renditions`](Self::renditions).
	///
	/// # Errors
	///
	/// If the package document is missing or can't be read.
	pub fn rendition_package(&mut self, rendition: &Rendition) -> Result<Package> {
		Package::parse(&rendition.path, &self.files.read_text(&rendition.path)?)
	}

	/// Reads the table of contents, page list and landmarks of a package, which can be [`package`](Self::package) or another rendition's.
	///
	/// # Errors
	///
	/// If the package has no primary entry page, or it can't be read.
	pub fn navigation(&mut self, package: &Package) -> Result<Navigation> {
		let path = package.entry_page().and_then(|item| item.location.path());
		let path =
			path.ok_or_else(|| Error::Incomplete { path: package.path.clone(), missing: "primary entry page" })?;
		Navigation::parse(path, &self.files.read_text(path)?)
	}

	/// Whether it is one packaged file, and not a folder.
	#[must_use]
	pub const fn is_packaged(&self) -> bool {
		self.files.is_packaged()
	}

	/// The paths of all its files, from the publication root.
	pub fn paths(&self) -> impl Iterator<Item = &str> {
		self.files.paths()
	}

	/// Reads a file, by its path from the publication root.
	///
	/// # Errors
	///
	/// If there is no such file, or it can't be read.
	pub fn read(&mut self, path: &str) -> Result<Vec<u8>> {
		self.files.read(path)
	}

	/// Reads a text file, such as a content document, by its path from the publication root.
	///
	/// # Errors
	///
	/// If there is no such file, it can't be read, or it isn't UTF-8.
	pub fn read_text(&mut self, path: &str) -> Result<String> {
		self.files.read_text(path)
	}

	/// Checks it against eBraille 1.0, as [`check`](crate::check()) does. The extension of the file it came from isn't checked.
	///
	/// # Errors
	///
	/// If its files can't be read. Mistakes in them are in the report.
	pub fn check(&mut self) -> Result<Report> {
		check::run(&mut self.files)
	}
}
