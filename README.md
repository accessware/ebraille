# ebraille

Reads [eBraille 1.0](https://daisy.github.io/ebraille/published/1.0/) publications, and checks them against the specification.

eBraille is the DAISY Consortium's format for braille books: an EPUB 3 publication whose text is Unicode braille, as one `.ebrl` file or a folder of files.

## Installation

```sh
cargo add ebraille
```

Requires Rust 1.89 or newer.

## Reading

```rust
use ebraille::Publication;

fn main() -> ebraille::Result<()> {
    let mut book = Publication::open("book.ebrl")?;
    let package = book.package().clone();
    println!("{}", package.metadata.title().unwrap_or("Untitled"));
    for code in package.metadata.braille_codes() {
        println!("in {code}");
    }
    for path in package.reading_order() {
        let chapter = book.read_text(path)?;
        println!("{path} is {} bytes", chapter.len());
    }
    Ok(())
}
```

Opening is forgiving, so books with mistakes can still be read. The crate also gives you the table of contents, the page list, the landmarks, and the other renditions, such as a print version beside the braille.

It doesn't translate braille. It tells you the braille code, such as `UEB grade2`, for a translator such as [liblouis](https://liblouis.io).

## Checking

```rust
let report = ebraille::check("book.ebrl")?;
for finding in &report.findings {
    println!("{finding}");
}
```

For a file that is in memory, use `ebraille::check_reader`.

Or from the command line:

```sh
cargo install ebraille
ebraille check book.ebrl
```

```text
warning: package.opf: dc:rights is recommended (5.3.4, recommended-metadata)
error: package.opf:2: dc:language is "en-US", but has to be a language tag with the script Brai, such as en-Brai-US (5.3.3, metadata-value)
warning: ebraille/css/book.css:17: uses the property color (6.3.2, font-property)
1 error, 2 warnings
```

Each finding ends with the section of the specification and the name of the rule. Errors are what the specification requires, and warnings are what it recommends.

`ebraille info book.ebrl` shows the metadata and the table of contents.

[`web/`](https://github.com/accessware/ebraille/tree/master/web) is a web page that does the same in the browser, without uploading the book.

### What isn't checked

- The rest of EPUB 3. An eBraille publication must also be a valid EPUB, so use [EPUBCheck](https://www.w3.org/publishing/epubcheck/) too.
- Renditions other than the default one, which is the braille.
- Accessibility, media overlays, and whether the braille is right.

## License

MIT
