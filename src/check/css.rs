//! Checks style sheets, `style` elements and attributes, and media queries.

use std::{iter::Peekable, str::CharIndices};

use super::{Rule, is_braille};

/// Something in a style sheet that breaks a rule.
#[derive(Debug, PartialEq, Eq)]
pub struct Problem {
	pub rule: Rule,
	/// Where it is, in bytes from the start.
	pub offset: usize,
	pub message: String,
}

/// What a style sheet breaks, and the files it refers to.
#[derive(Debug, Default)]
pub struct Styles {
	pub problems: Vec<Problem>,
	pub references: Vec<(usize, String)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
	Word(String),
	At(String),
	Hash,
	Text(String),
	Url(String),
	/// A number, and whether it is zero, with its unit.
	Number(bool, String),
	Symbol(char),
}

const FONT_PROPERTIES: [&str; 5] = ["font", "color", "text-decoration", "text-shadow", "text-underline-position"];

const ABSOLUTE_UNITS: [&str; 7] = ["px", "cm", "mm", "q", "in", "pc", "pt"];

/// Markers that a reading system makes from letters, numbers or symbols that aren't braille.
const PRINT_MARKERS: [&str; 17] = [
	"disc",
	"circle",
	"square",
	"decimal",
	"decimal-leading-zero",
	"lower-roman",
	"upper-roman",
	"lower-greek",
	"lower-latin",
	"upper-latin",
	"lower-alpha",
	"upper-alpha",
	"armenian",
	"georgian",
	"hebrew",
	"disclosure-open",
	"disclosure-closed",
];

/// Checks a style sheet, or the declarations of a `style` attribute.
pub fn check(css: &str) -> Styles {
	let mut styles = Styles::default();
	let mut statement: Vec<(usize, Token)> = Vec::new();
	let mut blocks: Vec<String> = Vec::new();
	let mut parentheses = 0_usize;
	for (offset, token) in tokens(css) {
		match token {
			Token::Symbol('{') => {
				parentheses = 0;
				let name = match statement.first() {
					Some((_, Token::At(name))) => name.clone(),
					_ => String::new(),
				};
				if name == "media" {
					media_tokens(&statement[1..], &mut styles.problems);
				}
				blocks.push(name);
				statement.clear();
			}
			Token::Symbol('}') => {
				parentheses = 0;
				styles.statement(&statement, &blocks);
				statement.clear();
				blocks.pop();
			}
			Token::Symbol(';') if parentheses == 0 => {
				styles.statement(&statement, &blocks);
				statement.clear();
			}
			token => {
				match token {
					Token::Symbol('(') => parentheses += 1,
					Token::Symbol(')') => parentheses = parentheses.saturating_sub(1),
					_ => {}
				}
				if let Token::Url(url) = &token {
					styles.references.push((offset, url.clone()));
				}
				statement.push((offset, token));
			}
		}
	}
	styles.statement(&statement, &blocks);
	styles
}

/// Checks a media query, such as the `media` attribute of a link.
pub fn check_media(query: &str) -> Vec<Problem> {
	let mut problems = Vec::new();
	media_tokens(&tokens(query).collect::<Vec<_>>(), &mut problems);
	problems
}

fn media_tokens(query: &[(usize, Token)], problems: &mut Vec<Problem>) {
	let mut depth = 0_usize;
	for (offset, token) in query {
		let (rule, message) = match token {
			Token::Symbol('(') => {
				depth += 1;
				continue;
			}
			Token::Symbol(')') => {
				depth = depth.saturating_sub(1);
				continue;
			}
			Token::Word(word) if depth == 0 && word == "braille" => {
				(Rule::BrailleMedia, "has a media query for the type braille".to_owned())
			}
			Token::Word(word) if depth == 0 && word == "screen" => {
				(Rule::DeviceMedia, "has a media query for the type screen".to_owned())
			}
			Token::Word(word) if depth > 0 && word == "grid" => {
				(Rule::DeviceMedia, "has a media query for the feature grid".to_owned())
			}
			Token::Number(_, unit) if ABSOLUTE_UNITS.contains(&unit.as_str()) => {
				(Rule::MediaLength, format!("has a media query with a length in {unit}"))
			}
			_ => continue,
		};
		problems.push(Problem { rule, offset: *offset, message });
	}
}

impl Styles {
	fn add(&mut self, rule: Rule, offset: usize, message: impl Into<String>) {
		self.problems.push(Problem { rule, offset, message: message.into() });
	}

	/// Checks a statement that ends without a block: a declaration, or a rule such as `@import`.
	fn statement(&mut self, statement: &[(usize, Token)], blocks: &[String]) {
		match statement {
			[(_, Token::At(name)), (offset, first), rest @ ..] if name == "import" => {
				if let Token::Text(url) = first {
					self.references.push((*offset, url.clone()));
				}
				media_tokens(rest, &mut self.problems);
			}
			[(offset, Token::At(name)), (_, Token::Text(encoding)), ..] if name == "charset" => {
				if !encoding.eq_ignore_ascii_case("utf-8") {
					self.add(Rule::StyleEncoding, *offset, format!("says its encoding is {encoding}"));
				}
			}
			[(offset, Token::Word(name)), (_, Token::Symbol(':')), value @ ..] => {
				self.declaration(*offset, name, value, blocks.last().is_some_and(|block| block == "font-face"));
			}
			_ => {}
		}
	}

	fn declaration(&mut self, offset: usize, name: &str, value: &[(usize, Token)], font_face: bool) {
		if name.starts_with("-epub-") {
			self.add(Rule::EpubProperty, offset, format!("uses the property {name}"));
		}
		let family = |prefix| name.starts_with(prefix);
		if !font_face && (FONT_PROPERTIES.contains(&name) || family("font-") || family("text-decoration-")) {
			self.add(Rule::FontProperty, offset, format!("uses the property {name}"));
		}
		for (offset, token) in value {
			match token {
				Token::Number(false, unit) if ABSOLUTE_UNITS.contains(&unit.as_str()) => {
					self.add(Rule::AbsoluteLength, *offset, format!("has a length in {unit}"));
				}
				Token::Text(text)
					if matches!(name, "content" | "list-style" | "list-style-type") && !is_braille(text) =>
				{
					self.add(Rule::NonBrailleStyle, *offset, format!("uses {name} to add {}", super::sample(text)));
				}
				Token::Word(word) if name == "content" && (word == "counter" || word == "counters") => {
					self.add(Rule::NonBrailleStyle, *offset, "uses content to add a counter");
				}
				Token::Word(word) if name.starts_with("list-style") && PRINT_MARKERS.contains(&word.as_str()) => {
					self.add(Rule::NonBrailleStyle, *offset, format!("uses {name} to add {word} markers"));
				}
				_ => {}
			}
		}
	}
}

fn tokens(css: &str) -> impl Iterator<Item = (usize, Token)> {
	let mut tokens = Tokens { chars: css.char_indices().peekable() };
	std::iter::from_fn(move || tokens.next())
}

struct Tokens<'a> {
	chars: Peekable<CharIndices<'a>>,
}

impl Tokens<'_> {
	fn next(&mut self) -> Option<(usize, Token)> {
		loop {
			let (offset, c) = self.chars.next()?;
			let token = match c {
				c if c.is_ascii_whitespace() => continue,
				'/' if self.peek() == Some('*') => {
					self.chars.next();
					self.comment();
					continue;
				}
				'"' | '\'' => Token::Text(self.quoted(c)),
				'@' => Token::At(self.name(String::new()).to_ascii_lowercase()),
				'#' => {
					self.name(String::new());
					Token::Hash
				}
				'0'..='9' => self.number(c),
				'.' if self.peek().is_some_and(|next| next.is_ascii_digit()) => self.number(c),
				'\\' => {
					let first = self.escape();
					self.word(first)
				}
				c if is_name(c) => self.word(Some(c)),
				c => Token::Symbol(c),
			};
			return Some((offset, token));
		}
	}

	fn peek(&mut self) -> Option<char> {
		self.chars.peek().map(|&(_, c)| c)
	}

	fn next_if(&mut self, wanted: impl Fn(char) -> bool) -> Option<char> {
		self.chars.next_if(|&(_, c)| wanted(c)).map(|(_, c)| c)
	}

	fn comment(&mut self) {
		let mut star = false;
		for (_, c) in self.chars.by_ref() {
			if star && c == '/' {
				return;
			}
			star = c == '*';
		}
	}

	/// The character after a backslash, or `None` when the backslash only continues a line.
	fn escape(&mut self) -> Option<char> {
		let mut digits = String::new();
		while digits.len() < 6
			&& let Some(digit) = self.next_if(|c| c.is_ascii_hexdigit())
		{
			digits.push(digit);
		}
		if digits.is_empty() {
			return self.chars.next().map(|(_, c)| c).filter(|&c| c != '\n');
		}
		self.next_if(|c| c.is_ascii_whitespace());
		u32::from_str_radix(&digits, 16).ok().and_then(char::from_u32).or(Some('\u{FFFD}'))
	}

	fn quoted(&mut self, quote: char) -> String {
		let mut text = String::new();
		while let Some((_, c)) = self.chars.next() {
			match c {
				'\\' => text.extend(self.escape()),
				c if c == quote => break,
				c => text.push(c),
			}
		}
		text
	}

	fn name(&mut self, mut name: String) -> String {
		loop {
			if self.next_if(|c| c == '\\').is_some() {
				name.extend(self.escape());
			} else if let Some(c) = self.next_if(is_name) {
				name.push(c);
			} else {
				return name;
			}
		}
	}

	fn word(&mut self, first: Option<char>) -> Token {
		let name = self.name(first.map(String::from).unwrap_or_default()).to_ascii_lowercase();
		if name == "url" && self.next_if(|c| c == '(').is_some() { Token::Url(self.url()) } else { Token::Word(name) }
	}

	fn url(&mut self) -> String {
		while self.next_if(|c| c.is_ascii_whitespace()).is_some() {}
		let mut url = String::new();
		if let Some(quote) = self.next_if(|c| c == '"' || c == '\'') {
			url = self.quoted(quote);
			while self.next_if(|c| c != ')').is_some() {}
			self.chars.next();
			return url;
		}
		while let Some((_, c)) = self.chars.next() {
			match c {
				')' => break,
				'\\' => url.extend(self.escape()),
				c => url.push(c),
			}
		}
		url.trim_ascii_end().to_owned()
	}

	fn number(&mut self, first: char) -> Token {
		let mut digits = String::from(first);
		while let Some(c) = self.next_if(|c| c.is_ascii_digit() || c == '.') {
			digits.push(c);
		}
		let unit = self.name(String::new()).to_ascii_lowercase();
		Token::Number(digits.chars().all(|c| c == '0' || c == '.'), unit)
	}
}

const fn is_name(c: char) -> bool {
	c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

#[cfg(test)]
mod tests {
	use super::{check, check_media};
	use crate::Rule;

	fn rules(css: &str) -> Vec<Rule> {
		check(css).problems.iter().map(|problem| problem.rule).collect()
	}

	#[test]
	fn accepts_the_styles_the_specification_recommends() {
		let css = r#"@charset "UTF-8"; /* font: none } */
			p { margin: 0 0 0 2ch; text-indent: -2em; width: 50%; border: 0px }
			ul { list-style-type: '⠸⠲ ' } ol { list-style: none }
			li::before { content: "\2838\2832" } a::after { content: "⠿" attr(title) }
			@media (min-width: 30ch) { p { margin: 1lh } }
			@font-face { font-family: Braille; src: url(braille.woff2) }"#;
		assert_eq!(rules(css), []);
	}

	#[test]
	fn finds_what_the_specification_rules_out() {
		assert_eq!(rules("p { -epub-hyphens: none }"), [Rule::EpubProperty]);
		assert_eq!(rules("@charset 'iso-8859-1';"), [Rule::StyleEncoding]);
		assert_eq!(rules("p{font-size:2em;COLOR:red;text-decoration-line:none}"), [Rule::FontProperty; 3]);
		assert_eq!(rules("p { margin: 3px 1.5cm 0pt .5IN }"), [Rule::AbsoluteLength; 3]);
		assert_eq!(rules("ol { list-style: decimal inside } li::marker { content: '* ' }"), [Rule::NonBrailleStyle; 2]);
		assert_eq!(rules("li::before { content: counter(item) '⠲' }"), [Rule::NonBrailleStyle]);
	}

	#[test]
	fn checks_declarations_wherever_they_are() {
		assert_eq!(rules("color: red"), [Rule::FontProperty], "in a style attribute");
		assert_eq!(rules("@media print { a:hover { color: red } }"), [Rule::FontProperty], "in a media rule");
		assert_eq!(rules("p { & b:hover { margin: 1px } color: red }"), [Rule::AbsoluteLength, Rule::FontProperty]);
		assert_eq!(rules("color:hover { margin: 1em }"), [], "a selector is not a declaration");
		assert_eq!(rules("p { width: calc(1em; 2px) }"), [Rule::AbsoluteLength]);
	}

	#[test]
	fn checks_media_queries() {
		let media = |query: &str| check_media(query).iter().map(|problem| problem.rule).collect::<Vec<_>>();
		assert_eq!(media("braille"), [Rule::BrailleMedia]);
		assert_eq!(media("not screen and (grid: 1)"), [Rule::DeviceMedia; 2]);
		assert_eq!(media("(width >= 600px)"), [Rule::MediaLength]);
		assert_eq!(media("print, (min-width: 40ch)"), []);
		assert_eq!(rules("@import 'a.css' braille; @media screen { }"), [Rule::BrailleMedia, Rule::DeviceMedia]);
	}

	#[test]
	fn finds_the_files_a_style_sheet_needs() {
		let css = "@import 'a.css'; @import url( \"b.css\" ) print; p { background: url(c\\ d.png) }";
		let references: Vec<_> = check(css).references.into_iter().map(|(_, url)| url).collect();
		assert_eq!(references, ["a.css", "b.css", "c d.png"]);
	}

	#[test]
	fn survives_unfinished_style_sheets() {
		for css in ["p { color", "'", "\\", "url(", "/*", "@", "#", "}}}", "p{content:'\\", "url('a'", "{{{{", "((((;"]
		{
			check(css);
			check_media(css);
		}
	}
}
