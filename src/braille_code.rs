use std::{fmt, str::FromStr};

/// How much a braille code contracts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grade {
	/// `grade0`: no contractions.
	Zero,
	/// `grade1`: only some of the code's contractions.
	One,
	/// `grade2`: all the code's contractions.
	Two,
	/// `no-grade`: the code has no contractions or grades.
	None,
}

/// What a braille code is for, when it isn't ordinary text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Specialization {
	/// `comp6`: 6-dot computer braille.
	Computer6,
	/// `comp8`: 8-dot computer braille.
	Computer8,
	/// `math`: mathematics.
	Math,
	/// `music`: music.
	Music,
	/// `phonetic`: phonetics.
	Phonetic,
}

/// A braille code as the [eBraille registry](https://daisy.github.io/ebraille/published/registries/codes/) writes them, such as `UEB grade2` or `Nemeth no-grade math`.
///
/// ```
/// use ebraille::{BrailleCode, Grade};
///
/// let code: BrailleCode = "UEB grade2".parse()?;
/// assert_eq!((code.name.as_str(), code.grade), ("UEB", Grade::Two));
/// # Ok::<(), ebraille::InvalidBrailleCode>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BrailleCode {
	/// The code's name, in English.
	pub name: String,
	/// How much it contracts.
	pub grade: Grade,
	/// What it is for, if it isn't ordinary text.
	pub specialization: Option<Specialization>,
}

/// A braille code that isn't written the registry's way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
	"a braille code is a name, then grade0, grade1, grade2 or no-grade, then optionally comp6, comp8, math, music or phonetic"
)]
pub struct InvalidBrailleCode;

impl Grade {
	const ALL: [Self; 4] = [Self::Zero, Self::One, Self::Two, Self::None];

	const fn as_str(self) -> &'static str {
		match self {
			Self::Zero => "grade0",
			Self::One => "grade1",
			Self::Two => "grade2",
			Self::None => "no-grade",
		}
	}
}

impl Specialization {
	const ALL: [Self; 5] = [Self::Computer6, Self::Computer8, Self::Math, Self::Music, Self::Phonetic];

	const fn as_str(self) -> &'static str {
		match self {
			Self::Computer6 => "comp6",
			Self::Computer8 => "comp8",
			Self::Math => "math",
			Self::Music => "music",
			Self::Phonetic => "phonetic",
		}
	}
}

impl FromStr for BrailleCode {
	type Err = InvalidBrailleCode;

	fn from_str(code: &str) -> Result<Self, InvalidBrailleCode> {
		if !code.is_ascii() {
			return Err(InvalidBrailleCode);
		}
		let mut words: Vec<&str> = code.split_ascii_whitespace().collect();
		let last = words.last().ok_or(InvalidBrailleCode)?;
		let specialization = Specialization::ALL.into_iter().find(|item| item.as_str() == *last);
		if specialization.is_some() {
			words.pop();
		}
		let grade = words.pop().ok_or(InvalidBrailleCode)?;
		let grade = Grade::ALL.into_iter().find(|item| item.as_str() == grade).ok_or(InvalidBrailleCode)?;
		if words.is_empty() {
			return Err(InvalidBrailleCode);
		}
		Ok(Self { name: words.join(" "), grade, specialization })
	}
}

impl fmt::Display for Grade {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.as_str())
	}
}

impl fmt::Display for Specialization {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.as_str())
	}
}

impl fmt::Display for BrailleCode {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "{} {}", self.name, self.grade)?;
		self.specialization.map_or(Ok(()), |specialization| write!(f, " {specialization}"))
	}
}

#[cfg(test)]
mod tests {
	use super::{BrailleCode, Grade, InvalidBrailleCode, Specialization};

	#[test]
	fn reads_registry_codes_and_writes_them_back() {
		for code in ["UEB grade2", "German grade0", "Nemeth no-grade math", "CBC 6dot no-grade comp6"] {
			assert_eq!(code.parse::<BrailleCode>().unwrap().to_string(), code);
		}
		let code: BrailleCode = "  CBC 8dot\n no-grade  comp8 ".parse().unwrap();
		assert_eq!(code.name, "CBC 8dot");
		assert_eq!((code.grade, code.specialization), (Grade::None, Some(Specialization::Computer8)));
	}

	#[test]
	fn refuses_codes_the_registry_would_not_write() {
		for code in ["", "UEB", "grade2", "UEB grade 2", "UEB grade3", "math", "Français grade1"] {
			assert_eq!(code.parse::<BrailleCode>(), Err(InvalidBrailleCode), "{code}");
		}
	}
}
