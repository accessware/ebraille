//! Reads [eBraille 1.0](https://daisy.github.io/ebraille/published/1.0/) publications, and checks them against the specification.
//!
//! eBraille is the DAISY Consortium's format for braille books: an EPUB 3 publication whose text is Unicode braille, as one `.ebrl` file or a folder of files.
//!
//! ```no_run
//! use ebraille::Publication;
//!
//! # fn main() -> ebraille::Result<()> {
//! let mut book = Publication::open("book.ebrl")?;
//! let package = book.package().clone();
//! println!("{}", package.metadata.title().unwrap_or("Untitled"));
//! for code in package.metadata.braille_codes() {
//!     println!("in {code}");
//! }
//! for entry in book.navigation(&package)?.contents {
//!     println!("{}", entry.label);
//! }
//! for path in package.reading_order() {
//!     let chapter = book.read_text(path)?;
//!     println!("{path} is {} bytes", chapter.len());
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Checking
//!
//! [`check()`] reports where a publication breaks the specification's rules. Each [`Finding`] names the [`Rule`] and the section it comes from. [`check_reader()`] does the same for a file that is in memory.
//!
//! ```no_run
//! # fn main() -> ebraille::Result<()> {
//! let report = ebraille::check("book.ebrl")?;
//! for finding in &report.findings {
//!     println!("{finding}");
//! }
//! # Ok(())
//! # }
//! ```
//!
//! An eBraille publication must also be a valid EPUB 3, which is a much larger set of rules. This crate checks what eBraille adds and takes away, with enough of EPUB to find missing files and broken lists. Use [EPUBCheck](https://www.w3.org/publishing/epubcheck/) for the rest.
//!
//! # Untrusted files
//!
//! Books come from anywhere, so damaged or hostile ones give an [`Error`] or a finding. Files larger than [`MAX_FILE_SIZE`] aren't read, and links out of a publication's folder aren't followed.

mod braille_code;
mod check;
mod container;
mod error;
mod files;
mod navigation;
mod package;
mod publication;
mod url;
mod xml;

pub use braille_code::{BrailleCode, Grade, InvalidBrailleCode, Specialization};
pub use check::{Finding, Report, Rule, Severity, check, check_reader};
pub use container::Rendition;
pub use error::{Error, Result};
pub use files::{MAX_FILE_SIZE, MAX_FILES};
pub use navigation::{Navigation, NavigationItem};
pub use package::{CellType, ManifestItem, Metadata, MetadataEntry, Package, SpineItem};
pub use publication::Publication;
pub use url::Reference;
