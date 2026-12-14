//! The files of a publication, whether they are in a ZIP file or a folder.

use std::{
	collections::BTreeMap,
	fmt,
	fs::{self, File},
	io::{BufReader, Read, Seek, SeekFrom},
	path::{Path, PathBuf},
};

use zip::ZipArchive;

use crate::{Error, Result};

/// The most bytes read from one file, so a small ZIP file can't unpack to fill the memory.
pub const MAX_FILE_SIZE: u64 = 512 * 1024 * 1024;

/// The most files a publication can hold.
pub const MAX_FILES: usize = 100_000;

pub trait Source: Read + Seek + Send {}

impl<T: Read + Seek + Send> Source for T {}

enum Storage {
	Zip(Box<ZipArchive<Box<dyn Source>>>),
	Folder(PathBuf),
}

/// Paths are relative to the publication root, with forward slashes.
pub struct Files {
	storage: Storage,
	/// Each file's place in the ZIP file, or 0 in a folder.
	paths: BTreeMap<String, usize>,
	mimetype_ok: bool,
}

impl fmt::Debug for Files {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("Files")
			.field("packaged", &self.is_packaged())
			.field("paths", &self.paths.keys())
			.finish_non_exhaustive()
	}
}

impl Files {
	/// Opens a ZIP file, a folder, or the folder that holds a package document or entry page.
	pub fn open(path: &Path) -> Result<Self> {
		if path.is_dir() {
			return Self::folder(path);
		}
		let names_folder = path.file_name().is_some_and(|name| name == "package.opf" || name == "index.html");
		if names_folder {
			return Self::folder(
				path.parent().filter(|parent| *parent != Path::new("")).unwrap_or_else(|| Path::new(".")),
			);
		}
		Self::zip(Box::new(BufReader::new(File::open(path)?)))
	}

	pub fn zip(mut source: Box<dyn Source>) -> Result<Self> {
		let mimetype_ok = starts_with_mimetype(&mut source)?;
		let mut archive = ZipArchive::new(source)?;
		if archive.len() > MAX_FILES {
			return Err(Error::TooLarge("the ZIP file's list of files".to_owned()));
		}
		let mut paths = BTreeMap::new();
		for index in 0..archive.len() {
			let file = archive.by_index_raw(index)?;
			if !file.is_dir() {
				paths.insert(file.name()?.into_owned(), index);
			}
		}
		Ok(Self { storage: Storage::Zip(Box::new(archive)), paths, mimetype_ok })
	}

	fn folder(root: &Path) -> Result<Self> {
		let mut paths = BTreeMap::new();
		let mut folders = vec![(root.to_path_buf(), String::new())];
		while let Some((folder, prefix)) = folders.pop() {
			for entry in fs::read_dir(folder)? {
				let entry = entry?;
				let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
				// Links are left out, as they could lead outside the publication.
				let kind = entry.file_type()?;
				if kind.is_dir() {
					folders.push((entry.path(), format!("{name}/")));
				} else if kind.is_file() {
					paths.insert(name, 0);
				}
				if paths.len() > MAX_FILES {
					return Err(Error::TooLarge(root.display().to_string()));
				}
			}
		}
		Ok(Self { storage: Storage::Folder(root.to_path_buf()), paths, mimetype_ok: true })
	}

	pub const fn is_packaged(&self) -> bool {
		matches!(self.storage, Storage::Zip(_))
	}

	/// Whether the ZIP file starts with an OCF `mimetype` file. Always true of a folder, which needs none.
	pub const fn mimetype_ok(&self) -> bool {
		self.mimetype_ok
	}

	pub fn contains(&self, path: &str) -> bool {
		self.paths.contains_key(path)
	}

	pub fn paths(&self) -> impl Iterator<Item = &str> {
		self.paths.keys().map(String::as_str)
	}

	pub fn read(&mut self, path: &str) -> Result<Vec<u8>> {
		let &index = self.paths.get(path).ok_or_else(|| Error::NotFound(path.to_owned()))?;
		let mut bytes = Vec::new();
		match &mut self.storage {
			Storage::Zip(archive) => archive.by_index(index)?.take(MAX_FILE_SIZE + 1).read_to_end(&mut bytes)?,
			Storage::Folder(root) => File::open(root.join(path))?.take(MAX_FILE_SIZE + 1).read_to_end(&mut bytes)?,
		};
		if bytes.len() as u64 > MAX_FILE_SIZE {
			return Err(Error::TooLarge(path.to_owned()));
		}
		Ok(bytes)
	}

	/// Reads an XML or CSS file, without its byte order mark.
	pub fn read_text(&mut self, path: &str) -> Result<String> {
		let text = String::from_utf8(self.read(path)?).map_err(|_| Error::NotUtf8(path.to_owned()))?;
		Ok(text.strip_prefix('\u{FEFF}').map(str::to_owned).unwrap_or(text))
	}
}

/// Whether a ZIP file starts as OCF asks: an uncompressed file named `mimetype`, without extra fields, holding EPUB's media type.
fn starts_with_mimetype(source: &mut Box<dyn Source>) -> Result<bool> {
	const MEDIA_TYPE: &[u8] = b"application/epub+zip";
	let mut start = Vec::new();
	source.by_ref().take(58).read_to_end(&mut start)?;
	source.seek(SeekFrom::Start(0))?;
	let Some((header, rest)) = start.split_at_checked(30) else { return Ok(false) };
	let uncompressed = header.starts_with(b"PK\x03\x04") && header[8..10] == [0, 0];
	let plain_name = header[26..30] == [8, 0, 0, 0];
	// The size is in the header, unless its flags say it follows the data.
	let size_follows = header[6] & 8 != 0;
	let size_fits = size_follows || header[22..26] == [20, 0, 0, 0];
	Ok(uncompressed && plain_name && size_fits && rest.starts_with(&[b"mimetype", MEDIA_TYPE].concat()))
}
