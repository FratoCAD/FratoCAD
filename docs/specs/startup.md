# Startup and file identity

The app tile and the folded drawing sheet share one mark: a rafter that sits with its birdsmouth on a purlin.
Use the dark workspace, folding-rule yellow and chalk blue from the application.
On interactive Windows launches show a centred, borderless illustration while the
renderer and drawing initialise. It must not take focus, delay the editor, or be
required for startup. No splash for MCP or picture exports.

Sources: FratoCAD's own theme and timber geometry. Original artwork.
Check the two icons at Explorer sizes on both grounds, launch with a private
profile, and check that picture export still produces only the drawing window.

## Visual reference

![Startup artwork](../../crates/fratocad/assets/splash.svg)

| Surface | Colour | Use |
|---|---|---|
| Graphite | `#19201F` | App tile, also on the sheet |
| Folding rule | `#F2C438` | Rafter and folded corner |
| Pale | `#EDF3ED` | Purlin, wordmark |
| Chalk | `#77C0E0` | Construction lines and dimensions |
| Paper | `#F3F6F1` | Drawing sheet |

![Application](../../crates/fratocad/assets/png/fratocad-48.png)
![Drawing](../../crates/fratocad/assets/png/frato-file-48.png)

Keep the gap between rafter and purlin open at small sizes: 16 and 24 pixels are drawn from the simpler
`fratocad-small.svg` and `frato-file-small.svg`. Use the tile for the application,
the sheet for drawings, and the unboxed mark on the dark splash.
The wordmark uses the bundled IBM Plex Sans at weights 660 and 340, outlined
so startup needs no font lookup. The standalone `wordmark.svg` is for dark
backgrounds. The ticks are a ruler, not a progress indicator.

Run `cargo run -p xtask -- icons` after editing an icon master.
The splash is embedded directly from SVG; no export step is needed.
