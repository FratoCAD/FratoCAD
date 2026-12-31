# DXF import

Status: written with the first version of `frato-io-dxf` (2026-12-22). The crate reads a DXF file into plain 2D or 3D
data; it knows no session and no window. The command `file.import_dxf` and the display belong to the session and the
user interface crates. Writing DXF is `frato-drawing`'s job and is not covered here.

## What it is for

A carpenter gets the architect's floor plan or section as DXF and draws walls and roof on top of it. So the reader
delivers the plan as drawn: layers with their colour and visibility, lines, polylines with arcs, arcs, circles,
ellipses, splines, points, texts, hatch outlines and dimensions as their lines and text, with blocks resolved. It
delivers exact curves (centre, radius, axes, bulges) for snapping and chains of points for display, and it can join
loose lines into closed outlines.

## Sources

| Fact | Status |
|---|---|
| Group codes, entity layouts, extrusion direction (arbitrary axis algorithm), bulge, block insertion, `$INSUNITS`, `$MEASUREMENT`, binary DXF layout, colour index rules, MTEXT inline codes | *published*: Autodesk's DXF reference (public) |
| Code page names in `$DWGCODEPAGE`; files before 2007 use a code page, 2007 and later use UTF-8 | *published* |
| Comment records (group 999) may stand anywhere, many writers put one first | *observed* in 2 of 18 sample files, then added |
| Mirrored angles of clockwise arc edges in hatch boundaries (the angles of a clockwise edge are stored negated) | *observed*: the outline of one sample hatch closes only with this reading; for clockwise elliptic edges the same rule is *assumed*, as ezdxf (MIT) has it |
| An arc edge of a hatch without group 73 (its direction) | *assumed* counterclockwise; a note counts them. A whole circle is the same either way and not counted |
| Groups 50 and 51 of an elliptic hatch edge are angles in degrees from the long axis, seen from the centre, not the parameter of the ellipse | *observed*: in the one elliptic edge of the sample files (`hatches_2.dxf` of ezdxf, 2018 format) the ends meet the neighbouring lines to four decimals with this reading and miss them by 6 units with the other. ezdxf reads angles; ACadSharp (MIT) and dxf-viewer (MPL-2.0) take the parameter |
| Group 50 of an MTEXT is in degrees, though the reference says radians | *observed* by others: ezdxf, ACadSharp and dxf-viewer all read degrees; no sample file of our own. It is measured in the plane of the text, as in a TEXT, which counts where the extrusion points down: *assumed*, as ezdxf (MIT) has it |
| The vertical alignment is group 73 in a TEXT and group 74 in an ATTRIB, where 73 is the field length. A TEXT or ATTRIB without the second point (11, 21) stands with 10, 20 at the left end of its base line | *published* |
| The text after `101 Embedded Object` in an MTEXT is column data, not text | *observed* in 1 sample file |
| The 256 colour palette: 9 fixed colours, 6 greys, 216 colours built by a rule (24 hues, 5 strengths, 2 saturations) | *assumed*; matches the usual look, not compared value by value |

Manual check files: 18 public DXF files from the MIT licensed project ezdxf (examples of versions R10 to 2018, nested
blocks with dimensions, hatches, texts with negative extrusion, MTEXT columns, geographic data). They were not copied
into the repository. What came out is under "Manual check" below.

## DWG

DWG is a different, closed binary format and is not read. A file that starts like DWG gives the error "the file is a DWG
drawing; save it as DXF first". The user turns DWG into DXF either with "Save as" in the program that made it (choose
DXF, version 2000 or later, ASCII), or with the free ODA File Converter of the Open Design Alliance (input folder,
output folder, output version "ACAD2018 DXF", ASCII). FratoCAD does not link or run any such converter.

## What is read

Model space only: elements that say they lie on a paper layout (group 67) are left out and counted.

| Entity | Result |
|---|---|
| LINE | `Line` |
| LWPOLYLINE, POLYLINE with VERTEX | `Polyline` with bulges; closed flag; 3D polylines keep Z. Mesh and polyface variants are left out |
| ARC, CIRCLE | `Arc`, `Circle` (exact centre, radius) |
| ELLIPSE | `Ellipse` (centre, major axis vector, ratio, parameter range) |
| SPLINE | `Spline` (degree, control points, weights, knots, fit points); damaged ones are drawn through fit or control points |
| POINT | `Point` |
| TEXT, MTEXT, ATTRIB | `Text`: position, anchor, height, rotation, width factor, plain content. Inline codes (`\P`, fonts, heights, colours, `\S1/2;`, `\U+00E4`, `%%d`, `%%p`, `%%c`) are resolved; invisible attributes are left out |
| HATCH | `Hatch` with its boundary loops as shapes (lines, arcs, ellipse arcs, splines, polylines). The arcs are counterclockwise whichever way the loop runs; `to_paths` turns arcs and parts of ellipses so that they meet their neighbours; the other pieces run as the file says, and a path may hold several contours |
| SOLID, TRACE, 3DFACE | closed `Polyline` of three or four corners |
| LEADER | open `Polyline` |
| INSERT, MINSERT | the block's elements, placed (see Blocks); attributes of the insert become texts |
| DIMENSION | the block the dimension names (`*D1` and so on): its lines, arrows and text |

Left out with a note by kind and count: IMAGE, WIPEOUT, OLE, 3DSOLID, BODY, REGION, SURFACE, MESH, MLINE, MULTILEADER,
RAY, XLINE, TOLERANCE, underlays, tables, polyface and polygon meshes, external references, VIEWPORT and ATTDEF (the
last two without a note). Hidden elements (group 60) are left out.

## Layers, colours, line types

A layer has a name (compared without regard to case), a colour, `visible` (false when switched off, that is a negative
colour, or frozen) and a line type. Elements of switched-off layers are still delivered, with `visible = false` on their
layer, so the caller decides. Element colours are resolved: "by layer" takes the layer's colour, "by block" the colour
of the insertion, true colours (group 420) and colour indexes are read. Colour index 7 is delivered as white; a viewer
on a white sheet shows it black. An element on layer `0` inside a block takes the layer of the insertion, as the
format says.

## Geometry conventions

Millimetres, radians, Z up. Everything is in world coordinates; the extrusion direction (group 210) is applied by the
arbitrary axis algorithm. A flat plan therefore comes out flat, also when the file draws it mirrored:

- Arcs, circles, ellipses and polylines whose extrusion direction points down are turned the right way up: the normal
  becomes +Z, angles and bulges change so that the geometry stays the same. Example: an arc with centre (10,0), radius
  5, 0 to 90 degrees and extrusion (0,0,-1) is the arc with centre (-10,0), 90 to 180 degrees, normal +Z.
- In a flat plan `Arc` has normal +Z, x axis +X, `start` in [0, 2 pi) and `end` up to `start + 2 pi`, angles as usual.
  An `Arc` of a drawing plane that is not horizontal keeps its normal and x axis; angles are then measured from the
  x axis about the normal.
- A polyline bulge is tan(sweep/4), positive counterclockwise about `normal`.
- A block scaled unequally (or inserted into one that is) turns circles and arcs into `Ellipse` (full or partial) and
  polyline arcs into short straight pieces (a note says how many polylines). A circle, arc or polyline that stays round
  under the scale stays one.

For display, `Shape::to_paths(tolerance)` and `Polyline::flatten(tolerance)` cut curves into chains of points so that
no chord is further than `tolerance` millimetres from the curve (at most 20 000 chords per curve). The exact shapes
stay in the drawing; `Shape::snap_points()` gives ends, centres and points. The ends of a spline are those of the curve
that is drawn, not its outer control points.

## Units and origin

Unit. `$INSUNITS` names the unit (1 inch, 2 foot, 4 millimetre, 5 centimetre, 6 metre, 14 decimetre, ...). Many files
say nothing (0). The reader looks at the larger side of the plan, without the one in two hundred most distant points on
each side so that a stray point does not spoil it:

- A declared unit is kept if the plan in it is between 30 mm and 1000 m wide. Otherwise it is not believed.
- Without a believable declaration the unit is guessed: the first of millimetre, centimetre, metre (for files with
  `$MEASUREMENT` 0, English, first inch and foot) that makes the plan between 3 m and 150 m wide, else between 0.1 m and
  1000 m. A plan 12 units wide is in metres, 1200 in centimetres, 12 000 in millimetres.
- A note says when the file's unit was not believed or had to be guessed, with both widths. The caller can overrule with
  `UnitChoice::Fixed`; the report keeps the proposal. A new read is fast, the dialog can read again after the choice.

Origin. Survey coordinates (millions of metres) must not reach single precision viewports. If the plan lies further than
100 m from the origin on an axis, that axis is moved so that the plan's corner (the lower end of the same trimmed
range) lies within the first metre: the shift is the corner rounded down to a whole metre. `Layer::offset` reports it
in millimetres, the same for all layers of a DXF file; `file = here + offset`. `OriginChoice::Keep` shifts nothing, `OriginChoice::Offset(v)` shifts by a
given amount (to read a second file into the same place).

## Blocks

Insertions are resolved with insertion point, base point of the block, scale in X, Y and Z (also negative), rotation
about the extrusion direction, and rows and columns (MINSERT). They nest to `max_nesting` (16). A block that contains
itself, a missing block, an external reference and too deep nesting are left out and counted. The total number of
elements and visits is limited, so a file that expands to billions of lines ends in an error after a bounded amount of
work.

## Text encoding

Files before 2007 are in the code page named by `$DWGCODEPAGE`: Windows-1252 (`ANSI_1252`, also used when the name is
missing or `ASCII`), Windows-1250, DOS 850, DOS 437 and ISO 8859-1 are supported; others give a note and are read as
Windows-1252. A value that is valid UTF-8 is read as UTF-8 in any file (some writers put UTF-8 into old files; a
German word in Windows-1252 is practically never valid UTF-8). `\U+XXXX` escapes are decoded. The caller can name a
code page (`Options::encoding`) for files that say it wrongly.

## Outlines

`Drawing::outlines(layer, join_tolerance, chord_tolerance)` (and `outlines_from` for any shapes) joins the lines,
arcs, polylines and splines of a layer whose ends lie within `join_tolerance` of each other. Closed polylines and
circles are outlines by themselves. The result has `closed` outlines (arcs stay arcs as bulges where they lie flat; a
circle is two half circles) and `open` chains. Where three or more pieces meet, the chains end; nothing is guessed
there. At a joint with a gap the vertex of the earlier piece is kept, so an outline of loose lines can be off by the
size of the gaps; closing the gaps exactly is the job of the walls tool that uses the outline.

## Binary DXF and old files

ASCII and binary DXF, versions R10 (AC1006) to 2018 (AC1032). R12 binary files (one byte group codes) and later ones
(two bytes) are told apart by the bytes after the sentinel. Line ends `\n`, `\r\n` and `\r` are read. A missing or
partial HEADER is allowed (a file that starts with `SECTION` and `ENTITIES` only is read).

## Limits and hostile files

`Limits` (defaults): file 512 MiB, 80 million value pairs, 4 million elements, 40 million points, nesting 16, 200 000
blocks, 100 000 layers, text 4096 characters. A file beyond a global limit is an error (`DxfError::Limit`), a text
beyond its limit is cut and counted. A file that is not DXF is `NotDxf` (also text without group codes), DWG is `Dwg`,
a group code that is not a number is `Syntax` with the byte position; a file without `EOF` was
cut off: it gives a note and the elements that are whole, that is those after which another record began. A polyline
is whole only with its `SEQEND` or a record of another kind after its vertices. The last value without a line end is
not used, as it may be half a number. Numbers that cannot be read, are not finite or are larger than 1e15 make that
element unreadable: it is left out and counted. That holds for each vertex of a polyline and each edge of a hatch too.
An edge of a hatch that lacks a number is left out, does not take one of the next edge, and is counted in a note of its own,
and a block without a readable base point is left out with its insertions, which one note says. The time is linear in
the size of the file; every loop advances through the data or a counter that
has a limit. There is no `unwrap`, indexing, panic or `unsafe` in the crate outside tests.

Speed: a synthetic plan of 20 MB (lines, polylines with arcs, circles, texts; 226 000 elements) is read in 0.85 s in a
release build.

## Notes

`Drawing::notes` is a list of bilingual texts (`en`, `de`), one per kind and reason with the count, for example
"2 element(s) of type IMAGE are not supported and were left out." The caller shows them after the import. Errors have
`DxfError::localized()` in both languages.

## Manual check (outside the repository)

18 files of ezdxf's examples, release build. Read without error: all 18; "not a DXF file" before the comment fix for 2
files, read after it. Observed: nested blocks with turns and dimensions (Pythagoras figure with dimension arrows)
come out right; a hatch with nested boundary loops draws as nested outlines; a hatch whose edges are clockwise arcs
closes smoothly after the angle fix; texts with negative extrusion are placed; MTEXT columns were rotated wrongly
before the embedded object fix. Not compared: text sizes against another viewer; the ellipse edges of hatches with
the clockwise flag (no sample has one); the colour palette values.

## Open points

- The unit warning uses fixed sizes (30 mm, 3 m to 150 m, 1000 m); a wall elevation of 2 m guessed from a unitless
  file may be proposed in centimetres. The dialog must show the proposal and the plan size and let the user choose.
- Fonts, text mirroring and oblique angle are not read; text is delivered with position, anchor, height, rotation and
  width factor only.
- Line weights are not read. Line type names are read, the dash patterns are not.
- Paper space layouts and viewports are ignored on purpose.
- Mesh and solid entities (3DSOLID, MESH, polyface) are not read; a timber 3D model would come as IFC or STEP.

## The command `file.import_dxf`

Parameters, in the order the dialog asks them (German labels, English in brackets):

1. `path`, "DXF-Datei" (DXF file). Required.
2. `unit`, "Einheit der Zahlen" (unit of the numbers): "Automatisch (Vorschlag der Datei)", "Millimeter", "Zentimeter",
   "Dezimeter", "Meter", "Zoll", "Fuß". Default automatic. Under it the dialog shows `units.warning` and the plan width.
3. `origin`, "Nullpunkt" (origin): "Automatisch (weit entfernte Pläne an die Ecke schieben)", "Nicht verschieben".
   Default automatic.
4. `layers`, "Ebenen" (layers): the list of layers with element counts and colour swatches, all ticked that are
   `visible`. The dialog gets it from a first read; the command takes the names of the ticked ones.
5. `include_hidden_layers`, "Ausgeschaltete und eingefrorene Ebenen mitnehmen" (also take switched-off layers).
   Default off.
6. `texts`, "Texte und Maße übernehmen" (take texts and dimensions). Default on.
7. `encoding`, "Zeichensatz (nur bei falschen Umlauten)" (code page, only for wrong umlauts): "Automatisch",
   "Windows 1252", "Windows 1250", "DOS 850", "DOS 437", "ISO 8859-1". Default automatic.
8. `curve_tolerance`, "Genauigkeit der Kurven (mm)" (curve accuracy, mm): default 0.5; used only for the picture.
9. `join_tolerance`, "Lücken schließen bis (mm)" (close gaps up to, mm): default 1; used by the outlines the tools
   ask for.

The command reads once with the first four settings, shows the notes, and keeps the `Drawing` (as an underlay, not as
timber elements). It must show every `Drawing::notes` entry and the unit warning to the user in the current language.
A failing read leaves the model unchanged and reports `DxfError::localized()`. If nothing is left to show, the refusal
names the first five notes.
