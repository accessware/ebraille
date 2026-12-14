//! References from one file of a publication to another.

/// Where a reference leads.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reference {
	/// A file of the publication, which might not exist.
	Local {
		/// The file's path from the publication root.
		path: String,
		/// The part after `#`, decoded.
		fragment: Option<String>,
	},
	/// Data held by the reference itself, as a `data:` URL.
	Data,
	/// An absolute URL, with a scheme such as `https:`.
	Absolute,
	/// A path from the root of the server, such as `/book/one.html`, which eBraille doesn't allow.
	PathAbsolute,
	/// A path that leaves the publication root.
	Outside,
}

impl Reference {
	/// Resolves `href`, as written in the file `base`.
	#[must_use]
	pub fn resolve(base: &str, href: &str) -> Self {
		let href = href.trim_matches(|c: char| c.is_ascii_whitespace());
		if let Some(scheme) = scheme(href) {
			return if scheme.eq_ignore_ascii_case("data") { Self::Data } else { Self::Absolute };
		}
		if href.starts_with("//") {
			return Self::Absolute;
		}
		if href.starts_with('/') {
			return Self::PathAbsolute;
		}
		let (path, fragment) = href.split_once('#').map_or((href, None), |(path, fragment)| (path, Some(fragment)));
		let path = path.split_once('?').map_or(path, |(path, _)| path);
		let fragment = fragment.map(percent_decode);
		if path.is_empty() {
			return Self::Local { path: base.to_owned(), fragment };
		}
		let mut segments: Vec<String> = base.split('/').map(str::to_owned).collect();
		segments.pop();
		for segment in path.split('/') {
			match percent_decode(segment).as_str() {
				"." | "" => {}
				".." => {
					if segments.pop().is_none() {
						return Self::Outside;
					}
				}
				name => segments.push(name.to_owned()),
			}
		}
		Self::Local { path: segments.join("/"), fragment }
	}

	/// The path from the publication root, if the reference leads to a file in it.
	#[must_use]
	pub fn path(&self) -> Option<&str> {
		match self {
			Self::Local { path, .. } => Some(path),
			_ => None,
		}
	}
}

fn scheme(href: &str) -> Option<&str> {
	let (scheme, _) = href.split_once(':')?;
	let starts_with_letter = scheme.starts_with(|c: char| c.is_ascii_alphabetic());
	(starts_with_letter && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))).then_some(scheme)
}

fn percent_decode(text: &str) -> String {
	let bytes = text.as_bytes();
	let mut decoded = Vec::with_capacity(bytes.len());
	let mut index = 0;
	while index < bytes.len() {
		let digit = |offset: usize| bytes.get(index + offset).and_then(|&byte| char::from(byte).to_digit(16));
		if bytes[index] == b'%'
			&& let (Some(high), Some(low)) = (digit(1), digit(2))
		{
			decoded.push(u8::try_from(high * 16 + low).unwrap_or_default());
			index += 3;
		} else {
			decoded.push(bytes[index]);
			index += 1;
		}
	}
	String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
	use super::Reference;

	fn local(base: &str, href: &str) -> (String, Option<String>) {
		match Reference::resolve(base, href) {
			Reference::Local { path, fragment } => (path, fragment),
			other => panic!("{href} resolved to {other:?}"),
		}
	}

	#[test]
	fn resolves_paths_from_the_file_they_are_in() {
		assert_eq!(local("index.html", "ebraille/one.html#a%20b"), ("ebraille/one.html".into(), Some("a b".into())));
		assert_eq!(local("ebraille/one.html", "../css/a.css?v=1"), ("css/a.css".into(), None));
		assert_eq!(local("ebraille/one.html", "./two%20b.html"), ("ebraille/two b.html".into(), None));
		assert_eq!(local("ebraille/one.html", "#x"), ("ebraille/one.html".into(), Some("x".into())));
		assert_eq!(local("a.html", "50%.html"), ("50%.html".into(), None));
	}

	#[test]
	fn tells_apart_what_leaves_the_publication() {
		assert_eq!(Reference::resolve("a/b.html", "../../c.html"), Reference::Outside);
		assert_eq!(Reference::resolve("a/b.html", "%2E%2E/%2e%2e/c.html"), Reference::Outside);
		assert_eq!(Reference::resolve("a.html", "/c.html"), Reference::PathAbsolute);
		assert_eq!(Reference::resolve("a.html", "//example.com/c.html"), Reference::Absolute);
		assert_eq!(Reference::resolve("a.html", "https://example.com"), Reference::Absolute);
		assert_eq!(Reference::resolve("a.html", "DATA:image/png;base64,AA"), Reference::Data);
	}
}
