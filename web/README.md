# The web page

Checks an `.ebrl` file against eBraille 1.0. It is a static page: the library runs in the browser, as WebAssembly, and the book isn't sent anywhere.

- `src/lib.rs` is what the page uses of the library.
- `site/` is the page. `site/worker.js` runs the library, so that a large book doesn't freeze the page, and `site/app.js` shows what it found.
- `site/pkg/` is made by the build, and is not in the repository.

## Building it

```text
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version 0.2.130
sh build.sh
```

The version of `wasm-bindgen-cli` has to be the one in `Cargo.toml`. Browsers don't load WebAssembly from a file, so a local server is needed to look at it:

```text
python -m http.server --directory site
```

`cargo test` tests the part in Rust. No test opens the page in a browser.

## Publishing it

`.github/workflows/pages.yml` publishes `site/` with GitHub Pages when `master` changes. In the settings of the repository, the source of Pages has to be "GitHub Actions".
