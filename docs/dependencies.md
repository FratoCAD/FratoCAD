# Dependencies

One row per adopted module: what it does here, its licence and why it was chosen. Indirect
dependencies are covered by the licence check before each release.

| Module | Licence | Used in | Purpose |
|---|---|---|---|
| [SolidCore](https://github.com/tangency-labs/solidcore) `c78570db7790` (`solidcore-ops`, `-record`, `-tess`, `-step`, `cad-values`, `cad-mesh`) | Apache-2.0 | `frato-kernel` only | Exact solids, booleans, measures, display meshes, STEP; known faults below |
| [glam](https://crates.io/crates/glam) | MIT OR Apache-2.0 | `frato-geom` | Vector maths |
| [sha2](https://crates.io/crates/sha2) 0.11 | MIT OR Apache-2.0 | `frato-session` | Recognise the bytes of a saved drawing and each written file, not just its date and length. Uses digest, block-buffer, crypto-common, hybrid-array and typenum. |
| [serde](https://crates.io/crates/serde), [serde_json](https://crates.io/crates/serde_json) | MIT OR Apache-2.0 | everywhere | Saving, command parameters |
| [thiserror](https://crates.io/crates/thiserror) | MIT OR Apache-2.0 | everywhere | Error types |
| [zip](https://crates.io/crates/zip) (`deflate-flate2` only), [flate2](https://crates.io/crates/flate2) with `rust_backend` (miniz_oxide) | MIT; MIT OR Apache-2.0; MIT OR Zlib OR Apache-2.0 | `frato-io-native`, `frato-io-cadwork`, `xtask`, tests of `frato-io-cadwork2d`; `flate2` also `frato-drawing` | The `.frato` archive, the `.3d` archive of cadwork and the streams in PDF files; pure Rust deflate, no C code |
| [rust_xlsxwriter](https://crates.io/crates/rust_xlsxwriter) 0.107 (no features) | MIT OR Apache-2.0 | `frato-lists` | Writes `.xlsx` lists with real numbers, widths, frozen header and formulas; its only dependency is `zip`, which it asks for with `deflate`; that adds `zopfli` (Apache-2.0) to the tree |
| [bin-packing](https://crates.io/crates/bin-packing) 0.4 (`two-d` and `parallel`, whose `rayon` the kernel brings already) | MIT | `frato-lists` | Divides the panels of a drawing among whole boards with cuts from edge to edge and a saw kerf; gives the same plan every time, forbids `unsafe` and gives errors instead of panics; pure Rust, needs `serde`, `thiserror` and `rand` 0.9, which brings `rand_core`, `rand_chacha`, `ppv-lite86` and `getrandom` 0.3 (all MIT OR Apache-2.0). Version 0.5 and later need a newer Rust than the one this workspace promises. 0.4 panics when it plans several sizes at once (mended by 0.9.1), so it gets one size at a time |
| [calamine](https://crates.io/crates/calamine) 0.40 | MIT | tests of `frato-lists` and `frato-session` | Reads the written `.xlsx` back to check values and formulas; brings quick-xml, encoding_rs, cfb, codepage, atoi_simd, fast-float2, byteorder, log |
| [quick-xml](https://crates.io/crates/quick-xml) 0.41 | MIT | `frato-io-cadwork`, `frato-io-btlx` | Reads the attributes of one element of `Project.xml` in cadwork files; reads BTLx files (already in the tree below other crates) |
| [gltf](https://crates.io/crates/gltf) 1.4 (`names`, `utils`) | MIT OR Apache-2.0 | tests of `frato-io-mesh` only | Reads the written GLB files back and checks them. Writing needs no crate: the tree is JSON and the numbers behind it are plain; its `gltf-json` would add its own types for each of them |
| [pdf-writer](https://crates.io/crates/pdf-writer) 0.16 | MIT OR Apache-2.0 | `frato-drawing` | Writes the objects of a PDF file; what is drawn is ours. Small, maintained by the Typst project |
| [subsetter](https://crates.io/crates/subsetter) 0.2.6 | MIT OR Apache-2.0 | `frato-drawing` | Cuts the typeface down to the glyphs a PDF uses, at one weight of the variable font (that part brings `write-fonts` and `kurbo`, MIT OR Apache-2.0) |
| [skrifa](https://crates.io/crates/skrifa) 0.42 | MIT OR Apache-2.0 | `frato-drawing` | Widths and glyph numbers of the typeface. The version `subsetter` uses, already below it; `egui` has a newer one of its own |
| [i_overlay](https://crates.io/crates/i_overlay) 9.4 (no default features; brings i_float, i_shape, i_tree, i_key_sort, all MIT) | MIT OR Apache-2.0 | `frato-floor`, `frato-roof`, `frato-geom`; tests of `frato-wall` | Cuts sheets along any outline and around openings, and roof surfaces where two roofs meet, and finds the rooms between walls, on whole numbers, so that edges that touch give the same corners. The cutting of `frato-wall` knows only rectangles |
| [rstar](https://crates.io/crates/rstar) 0.14 | MIT OR Apache-2.0 | `frato-drawing` | Search tree over triangles for the hidden lines. A grid and columns of our own were tried first and were far slower with the long thin triangles of a panel with many holes |
| [pulldown-cmark](https://crates.io/crates/pulldown-cmark) 0.13 (`html` only) | MIT | `xtask` only | Turns the Markdown pages of the manual into one HTML file (`cargo run -p xtask -- manual`). Not in the program. Brings `pulldown-cmark-escape` (MIT) and `unicase` (MIT OR Apache-2.0); `bitflags` and `memchr` were in the tree already |
| [cpu-time](https://crates.io/crates/cpu-time) 1 | MIT OR Apache-2.0 | tests of `frato-session` | Measures the thread time of a selection preview, excluding waits for other work. Uses winapi on Windows and libc on Unix. |
| [ureq](https://crates.io/crates/ureq) 3.6 (`native-tls-no-default`, `win-system-proxy`, no other features) | MIT OR Apache-2.0 | `fratocad` | Asks for the list of published versions, without an async runtime. TLS, trusted certificates and proxy are those of Windows, so that it works in a firm with certificates of its own and no C code or list of certificates comes along (`rustls` would bring `ring` or `aws-lc`, both partly in C and assembler). On Windows it brings `ureq-proto`, `utf8-zero`, `native-tls`, `der`, `pem-rfc7468`, `base64ct`, `rustls-pki-types` (all MIT OR Apache-2.0), `schannel` and `winreg` (MIT); the other new names in `Cargo.lock` (`openssl` and so on) belong to other systems and are not built |
| [minisign-verify](https://crates.io/crates/minisign-verify) 0.3 | MIT | `fratocad` | Checks the signature of a loaded installer (Ed25519 over BLAKE2b, streamed). No dependencies, no signing |
| [minisign](https://crates.io/crates/minisign) 0.11 | MIT | `fratocad`, tests only | Makes the key pairs and signatures of the tests. Never part of the program |
| [tempfile](https://crates.io/crates/tempfile) | MIT OR Apache-2.0 | `fratocad`, `frato-io-native`; tests of `frato-session` | Place a new file without replacing one that appeared meanwhile; the folder in which the example is built before it is opened; temporary folders in tests |
| [egui](https://crates.io/crates/egui) 0.38, [eframe](https://crates.io/crates/eframe), [egui-wgpu](https://crates.io/crates/egui-wgpu) | MIT OR Apache-2.0 | `frato-ui`, `frato-viewport`, `fratocad` | Window, widgets, texture hand-over of the viewport picture. The fonts of its crate `epaint_default_fonts` only fill gaps in our typeface: Ubuntu Light (Ubuntu-font-1.0), Hack (MIT, with the Bitstream Vera licence for the older part) and `egui-icons` (MIT, five signs out of `emoji-icon-font`) are in the program; Noto Emoji (OFL-1.1) and the whole `emoji-icon-font` (MIT) lie in the crate, but their feature `monochrome_emoji_fonts` is off. With `accesskit` (MIT OR Apache-2.0) for screen readers and `arboard` (MIT OR Apache-2.0, on Windows through `clipboard-win`, BSL-1.0) for copy and paste |
| [wgpu](https://crates.io/crates/wgpu) 30 | MIT OR Apache-2.0 | `frato-viewport` | GPU rendering (D3D12 and Vulkan on Windows) |
| [bytemuck](https://crates.io/crates/bytemuck) | Zlib OR Apache-2.0 OR MIT | `frato-viewport` | Safe casts for GPU buffers |
| [pollster](https://crates.io/crates/pollster) | Apache-2.0 OR MIT | `frato-viewport`, `fratocad` | Blocks on the adapter request for the windowless device, and on the look whether a card answers to an interface |
| [sys-locale](https://crates.io/crates/sys-locale) 0.3 | MIT OR Apache-2.0 | `fratocad` | The display language of Windows, for the language of the first start |
| [windows-registry](https://crates.io/crates/windows-registry) 0.101 | MIT OR Apache-2.0 | `fratocad` | Enters the type of `.frato` files for the current user (already below other crates of Microsoft) |
| [arboard](https://crates.io/crates/arboard) 3.7 (no features) | MIT OR Apache-2.0 | `fratocad` | Looks whether parts are in the clipboard when somebody comes back to the window (already below egui) |
| [dirs](https://crates.io/crates/dirs) 7 | MIT OR Apache-2.0 | `fratocad` | The user's profile folders (`%APPDATA%`, `%LOCALAPPDATA%`) through the Windows Known Folder API; brings `dirs-sys` and `option-ext` (MPL-2.0) |
| [jiff](https://crates.io/crates/jiff) with `tz-system`, `tzdb-bundle-platform` | MIT OR Unlicense | `fratocad` | The local time of a copy for recovery in the question after a crash; the features add the Windows time zone lookup and its bundled zone data (`jiff-tzdb`, `jiff-tzdb-platform`). `frato-session` already used it for a time stamp |
| [png](https://crates.io/crates/png) | MIT OR Apache-2.0 | `fratocad`, `frato-ui` (pictures of the grains) and its demo, pictures of `frato-viewport`, examples of `frato-io-dxf` and `frato-io-cadwork2d` | Screenshot files, pictures of plans, reading the pictures of the grains |
| [jiff](https://crates.io/crates/jiff) | Unlicense OR MIT | `frato-session` | The date in the head of an IFC file |
| [rmcp](https://crates.io/crates/rmcp) 3.16 (`server`, `transport-streamable-http-server`; tests also `client`, `transport-child-process`, `transport-streamable-http-client-reqwest`) | Apache-2.0 | `frato-mcp` | The official Rust SDK of the Model Context Protocol; follows new protocol versions. Brings about 60 indirect crates (futures, tracing, schemars, jiff, uuid, rand, sse-stream, tokio-util and others, all permissive) |
| [tokio](https://crates.io/crates/tokio) (`rt-multi-thread`, `sync`, `time`, `net`, `io-util`, `macros`), [tokio-util](https://crates.io/crates/tokio-util) | MIT | `frato-mcp` | Async runtime of the server; it lives inside `frato-mcp` and no async type is part of its public interface. `tokio-util` only for the cancellation token that `rmcp` also uses |
| [hyper](https://crates.io/crates/hyper) (`server`, `http1`), [hyper-util](https://crates.io/crates/hyper-util) (`tokio`), [http](https://crates.io/crates/http), [http-body-util](https://crates.io/crates/http-body-util), [bytes](https://crates.io/crates/bytes) | MIT; MIT OR Apache-2.0 for `http` | `frato-mcp` | HTTP/1.1 server for the loopback transport; `rmcp` offers a tower service but no listener. These crates are already below `rmcp`'s HTTP transport |
| [base64](https://crates.io/crates/base64) | MIT OR Apache-2.0 | `frato-mcp`, `frato-session`, `frato-drawing` | Encodes pictures for the agent (already below `rmcp`), parts in the clipboard, and the logo in an SVG sheet |
| [image](https://crates.io/crates/image) 0.25 (`png`, `jpeg`) | MIT OR Apache-2.0 | `frato-drawing` | Reads the logo of a firm and writes it as our own PNG; its limits on size and memory are set |
| [getrandom](https://crates.io/crates/getrandom) 0.4 | MIT OR Apache-2.0 | `frato-mcp` | Operating system randomness for the access token of the HTTP transport (already below `rmcp`) |
| [reqwest](https://crates.io/crates/reqwest) without TLS, via `rmcp`'s client feature | MIT OR Apache-2.0 | tests of `frato-mcp` only | HTTP client for the tests with a real MCP client |
| [rfd](https://crates.io/crates/rfd) | MIT | `frato-ui`, `fratocad` | File dialogs of Windows, and its message window when the own window cannot be opened |
| [raw-window-handle](https://crates.io/crates/raw-window-handle) | MIT OR Apache-2.0 OR Zlib | `frato-ui` | Tells the file dialogs their window |
| [IBM Plex Sans](https://github.com/IBM/plex) 3.201, variable | OFL-1.1 | `frato-ui`, `frato-drawing` | Typeface, unmodified; licence beside the file in `crates/frato-ui/assets/fonts`. `frato-drawing` includes the same file; its PDF files carry the used glyphs, which the licence allows for documents |
| [egui_kittest](https://crates.io/crates/egui_kittest) | MIT OR Apache-2.0 | tests and demo of `frato-ui` | Drives the interface without a window, takes pictures |
| [resvg](https://crates.io/crates/resvg) 0.51 (`text`, `system-fonts`; brings usvg, tiny-skia, fontdb, harfrust, skrifa and others) | Apache-2.0 OR MIT | examples of `frato-wall`, `frato-roof` and `frato-floor` only | Draws the pictures (SVG to PNG) to look at walls, roofs and floors; dev-dependency, its text features are never part of a build of the program |
| [egui_kittest](https://crates.io/crates/egui_kittest) | MIT OR Apache-2.0 | tests and demo of `frato-ui`, tests of `frato-viewport` | Drives the interface without a window, takes pictures |
| [geo-straight-skeleton](https://crates.io/crates/geo-straight-skeleton) 0.1 | MIT OR Apache-2.0 | tests of `frato-roof` only | A second opinion on roofs with one pitch all round |

### Device loss in egui-wgpu

At the next dependency update, check for [egui #8952](https://github.com/emilk/egui/pull/8952).
Use the fallible buffer upload once released so a failed upload reports an error instead of panicking.

### Known faults of SolidCore

Found with the version pinned above. Each has a small case in `crates/frato-kernel/tests/joints.rs` that is switched
off; run them when the version changes, `cargo test -p frato-kernel --test joints -- --ignored`: one that passes is
repaired, and what we do about it may go.

| Fault | Smallest case | What we do |
|---|---|---|
| Two holes that cross are taken for two that do not, if both tools are very long: the volume is too small by what they share | `crossing_holes_with_long_tools`: a cube of 100, holes of 30 and 25 with axes 25 apart, both tools 10 m long. At one of eight turns of the seam of the first tool the 256 mm³ that both holes share are taken off twice. Right with tools of 5 m, or with one long and one short tool | Tools of holes are as short as the timber allows, see below |
| A slanting hole does not pass the full check after it went through a STEP file: the edge has control points that coincide, or its knots are wrong. The volume is right | `a_slanting_hole_with_a_long_tool_through_step`: a cube of 100, a hole of 8 at 30 degrees through its middle, the tool 1 m to either side, at two of eight turns of its seam. Right with 120 mm to either side | The same |
| Faces 1.5e-5 to 2e-5 mm apart are refused with status 1001 | `faces_as_far_apart_as_twice_the_tolerance` | Nothing yet |
| Two pockets that overlap by 2e-5 mm give a solid that fails its check | `pockets_overlapping_by_twice_the_tolerance` | Nothing yet |
| The union loses bores of a row that are apart, without an error, if boxes along the axes around them overlap, the axes of the bores lie 1e-11 to 1e-8 mm beside one plane and their seams point across it. So far off are the slanting bores of a row in a timber some hundred metres from the origin, by rounding | `bores_that_are_apart_are_all_there_when_they_are_united`: four bores of 14 at 40 degrees, 150 apart | Shapes that a plane parts though their boxes overlap are removed one after the other (`rounds` in `crates/frato-kernel/src/cut.rs`) |
| A long timber with a hole that is not exactly square to its end is built, sound and right in size, but cannot be read: "a conic's NURBS is off its own frame and radii" or "the surface's NURBS form is off its analytic kind". If the middle of the box around both bodies is more than 1000 mm from the origin, a boolean moves them there and back. The mouth of the hole is then rounded as if it lay metres away, and the proof near the origin allows for tens of millimetres only. 1e-7 rad off square is enough, as the screws of a trimmer are in a roof that slants | `a_hole_into_the_end_of_a_long_timber_without_our_help`: a hole of 30 in the corner of a timber 80 x 200, 1e-4 off square. Right up to 3.5 m, refused at 13 of 26 lengths up to 13 m | What a cut leaves is read once, unless all its faces are plane. If that fails, the cut is made again with a block of 1 mm added to the tool in the empty space opposite: the box around all, the loose one that SolidCore goes by, has its middle at the origin, and nothing is moved (`counterweight` in `crates/frato-kernel/src/cut.rs`). Of 2880 holes 107 were refused before and none is now |

The tool of a drilling, bolt, screw or dowel ends 10 mm (a countersink 20 mm) past the point where its whole round is out
of the box around the timber. Until 2026-12-23 it went on to the far end of the timber along the hole: 2370 mm for a screw
straight down through a rafter 4.4 m long, where 200 mm do. 11 of the 22 rafters of a hall failed the check after STEP because of
it, and none does now. Still long is a round timber that notches another one: its tool is the timber itself.

## Not adopted

- Straight skeletons for `frato-roof` (searched 2026-12-22): [straight-skeleton](https://crates.io/crates/straight-skeleton)
  (GPL-2.0-or-later) and [surfer2](https://crates.io/crates/surfer2) (GPL-3.0-or-later) are out for their licences and were not
  read. geo-straight-skeleton knows neither different pitches nor gables, breaks and eaves at different heights, so it serves the
  tests only and the roof has its own solver.
- [step-p21](https://crates.io/crates/step-p21) 0.1.1 (Apache-2.0, `nom` 8, plus Inflector, derive_more, derive-new, itertools, serde) was examined for the IFC Part 21 text and left out
  (2026-12-22). Its licence is fine and it is maintained, but it brings seven direct dependencies including proc-macro crates for a
  grammar of a few hundred lines, its parser is a recursive `nom` parser with no bound on list nesting, string length or number of
  entities (the rules for hostile files need all three), and it hands over values only after the whole file is parsed. We
  did not fuzz it; the decision rests on the missing limits and the weight. `frato-io-ifc` has its own reader (`p21.rs`, about 400
  lines, no dependency besides `frato-geom`) with limits on bytes, entities, values, nesting and string length.
- [krilla](https://crates.io/crates/krilla) 0.8.2 (MIT OR Apache-2.0) was examined for the PDF files and left out (2026-12-22).
  It would save us the page and font objects, but brings a parser for foreign PDF files and `yoke` and `zerofrom` under
  Unicode-3.0 only, a licence outside our list. `pdf-writer`, on which it stands, is enough for lines and one typeface.
  Our writers for SVG and DXF release 12 are about 250 lines together and need no crate.
- [dxf](https://crates.io/crates/dxf) 0.6.2 (MIT, ixmilia) was examined for the DXF import and left out
  (2026-12-22). It reads and writes the whole format into one typed model of every entity and object, and it is
  maintained. Against it for reading plans: it brings `image`, `chrono`, `uuid`, `itertools`, `num`, `byteorder`,
  `encoding_rs` and `serde`; its reader has no bound on file size, number of values or entities (the rules for
  hostile files need them); it has 67 `unwrap()` calls outside tests (read in the source, not fuzzed); it
  decodes the whole file with one encoding (Windows-1252 unless the caller names another; whether it follows
  `$DWGCODEPAGE` was not checked), and it does not resolve blocks,
  extrusion directions, units or outlines, which are most of the work. `frato-io-dxf` has its own tokenizer
  (ASCII and binary, R10 to 2018, comments, code pages of old files, UTF-8) and entity readers with limits on
  bytes, pairs, elements, points, layers, blocks, nesting and text length, and no dependency besides
  `frato-geom`. Writing DXF belongs to `frato-drawing`. We did not measure the `dxf` crate. The old plan in
  `docs/architecture.md` to use `craft-dxf` is dropped for the same reasons (that crate was not examined).
- SolidCraft's `viewport`, `viewport-gpu`, `viewport-egui` and `color` crates (MIT OR Apache-2.0) were
  examined for reuse and left out; the reasons are in `docs/viewport.md`.
- Readers for Firebird database files, for `frato-io-cadwork` (2026-12-22): [rfirebird](https://crates.io/crates/rfirebird) 0.1.0 (MIT) is a study
  project for the structure of Firebird 3, `fire-crab-ods` for structure 14 only; cadwork writes structure 11.2 of Firebird 2.5. The
  Firebird client library is C code and needs a server or its embedded engine. The crate has its own reader (module `firebird`,
  read only, no dependency) with limits on sizes, pieces and chains.
- `frato-io-cadwork2d` (2026-12-22) needs no new dependency; it opens archives with the code of `frato-io-cadwork`. crates.io has
  nothing for cadwork files. The records of Fortran files are 30 lines. [rtf-parser](https://crates.io/crates/rtf-parser) 0.5.0 (MIT) builds a styled document from
  UTF-8 text; the few formatted texts of a plan are one line of Windows-1252 bytes each, of which only the letters and the first size are
  used, so a small function reads them.

## Obligations

- SolidCore's `LICENSE` and `NOTICE` (it derives from NVIDIA's USD BRep, Apache-2.0) ship with every
  release.
- SolidCraft's name, logo and icon artwork are not covered by its open licence and are not used.

## Release tools

| Module | Licence | Used in | Purpose |
|---|---|---|---|
| [resvg](https://crates.io/crates/resvg) (without text and image features), `usvg`, `tiny-skia` | Apache-2.0 OR MIT; BSD-3-Clause for `tiny-skia` | `xtask`; `frato-drawing`; `fratocad` (startup artwork) | Draws the icon PNGs and ICO sizes from the SVG masters; in the program, turns the SVG logo of a firm into pixels after our own check of the file (only shapes, lines and gradients, within limits) |
| [ico](https://crates.io/crates/ico) | MIT | `xtask` only | Writes the ICO files |
| [msi](https://crates.io/crates/msi), [cab](https://crates.io/crates/cab) | MIT | `xtask` only | Writes the Windows Installer package and its embedded cabinet |
| [uuid](https://crates.io/crates/uuid) | Apache-2.0 OR MIT | `xtask` only | GUID type of the `msi` crate |
| [winsafe](https://crates.io/crates/winsafe) 0.0.29 | MIT | `fratocad` on Windows | Native startup and restart windows independent of the graphics device |
| [winresource](https://crates.io/crates/winresource) | MIT | build script of `fratocad` | Icon, version information and manifest in the exe, with the resource compiler of the Windows SDK (`rc.exe`); the build goes on with a warning if there is none |
| [cargo-nextest](https://nexte.st) 0.9.154 | Apache-2.0 OR MIT | our own machines, no dependency of any crate | Runs the tests of all programs side by side, each in a process of its own; its settings are in `.config/nextest.toml` |

`xtask` and the other release tools never end up in `fratocad.exe`; `resvg` does, for logos (`frato-drawing`). The licence check
(`cargo run -p xtask -- licenses`) looks only at what does: the normal dependencies of the
program for Windows.
## Looked at and not taken

| Module | Licence | For | Why not |
|---|---|---|---|
| [cadmpeg-codec-sat](https://crates.io/crates/cadmpeg-codec-sat) 0.7.12 with `cadmpeg-asm`, `-ir`, `-core` | Apache-2.0 | ACIS streams | Read 0 of 1,006 bodies in four cadwork streams: each body is a segment with its own numbering and names, which it does not know. One damaged place ends the whole stream. 250,000 lines and 5.5 minutes of release build, 26 releases in under five months, for five kinds of geometry that occur. In its favour: no `unsafe`, no panic in 108 damaged streams. Its sources served as a reference for spheres, tori and spline surfaces |
| [acis-core](https://crates.io/crates/acis-core) 0.4.4 | MIT | ACIS streams | Takes only the versions 20800 and 21800, cadwork writes 3200 and 3400; knows neither segments nor numbered names (read in its code, not run) |
| [cut-optimizer-2d](https://crates.io/crates/cut-optimizer-2d) 0.4.2 | MIT OR Apache-2.0 | Boards to order | A genetic search with `panic!` and `unwrap` in its code; one piece that fits no board spoils the whole plan |

`frato-io-acis` therefore has a small reader of its own, without new dependencies.
