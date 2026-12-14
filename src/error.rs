use std::io;

use zip::result::ZipError;

/// What can go wrong when reading a publication.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
	/// The publication could not be opened or read.
	#[error(transparent)]
	Io(#[from] io::Error),
	/// The packaged publication is not a ZIP file, or is a damaged one.
	#[error("not a readable ZIP file: {0}")]
	Zip(#[from] ZipError),
	/// The publication has no file at this path.
	#[error("the publication has no file \"{0}\"")]
	NotFound(String),
	/// The file is larger than [`MAX_FILE_SIZE`](crate::MAX_FILE_SIZE), or the publication holds more than [`MAX_FILES`](crate::MAX_FILES) files.
	#[error("\"{0}\" is too large to read")]
	TooLarge(String),
	/// An XML or CSS file is not UTF-8, the only encoding eBraille allows.
	#[error("\"{0}\" is not UTF-8")]
	NotUtf8(String),
	/// A file is not well-formed XML.
	#[error("\"{path}\" is not well-formed XML: {source}")]
	Xml {
		/// The file's path in the publication.
		path: String,
		/// What the XML parser found.
		source: roxmltree::Error,
	},
	/// A file is well-formed XML, but not the document it should be.
	#[error("\"{path}\" has no {missing}")]
	Incomplete {
		/// The file's path in the publication.
		path: String,
		/// What the file lacks.
		missing: &'static str,
	},
}

/// A [`Result`](std::result::Result) with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
