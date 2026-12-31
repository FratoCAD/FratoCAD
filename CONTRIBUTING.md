# Contributing

Reports of mistakes help as much as code: [open an issue](https://github.com/FratoCAD/FratoCAD/issues/new/choose), in English
or German. Anything larger than a small fix starts with an issue, so that the work fits the [roadmap](ROADMAP.md).

## Build and check

Needed are Windows, [Rust](https://rustup.rs) and the Visual Studio Build Tools with the C++ tools. The version of Rust is set in
`rust-toolchain.toml`; `rustup` fetches it by itself.

```
cargo run --release -p fratocad -- --demo
```

The full check, with [cargo-nextest](https://nexte.st):

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo test --workspace --doc
```

For a single change the format, clippy and the tests of the crates touched are enough. Tests that need private sample files
are skipped without them. No checks run on GitHub.

## Rules for the code

- **Everything is a command.** Window, command line, scripts and tests call the same commands. One that fails leaves the model
  unchanged, one that succeeds can be undone.
- **The program never crashes.** Outside tests no `unwrap`, `expect`, `panic!`, `unsafe` or unchecked indexing. Files and
  parameters are hostile input.
- **Measures come from the exact solid,** never from the display mesh. Millimetres and radians, Z is up.
- **Layers point downwards only** ([architecture](docs/architecture.md)). Nothing below the user interface knows the window.
- **Look for a maintained crate before writing something new.** MIT, Apache-2.0, BSD, Zlib and MPL-2.0 are fine; GPL, LGPL and
  AGPL are not. Every new dependency gets a row in [docs/dependencies.md](docs/dependencies.md).
- **Few tests, and each one catches a realistic fault.** Expected values are worked out by hand.
- **Texts that a user sees** exist in German and English. The repository is in English.
- **Out of scope:** machine connections, CNC post-processors and structural analysis.

## Pull requests

- Against `main`, one change each. The description says what was checked and what was not.
- Commit messages: `type: short description` with feat, fix, refactor, chore, docs or test.
- Somebody other than the author reviews each one.
- Accepted changes may reach `main` together with other work instead of through the merge button. The author stays named as
  author or co-author of the commit, and the pull request is closed with a link to it.

## Independence

Read [docs/independence.md](docs/independence.md) before working on anything that touches the behaviour or the files of another
product. In short: public sources and own words. No code, decompiled or leaked, no icons, texts, templates or catalogues of
another product, and no GPL, LGPL or AGPL source, not even for reading.

**Sample files** enter the repository only through a pull request in which their author states that they made the file and release it
under MIT OR Apache-2.0. Do not attach files of customers or of other people. Files of other programs can hold names, paths and
licence data that cannot be seen.

## Licence and sign-off

Contributions are licensed under MIT OR Apache-2.0, like the project.

Every commit from outside the project needs a sign-off. It certifies the
[Developer Certificate of Origin 1.1](https://developercertificate.org): that the author wrote the contribution or may pass it on
under this licence. `git commit -s` adds the line:

```
Signed-off-by: Your Name <you@example.com>
```

The line is public, with the address in it. The noreply address of a GitHub account is fine.

## AI assistance

Contributions made with the help of AI are welcome if a person stands for them: has read and understood them, checked them as
described above, and signs them off. The same rules on sources apply.
