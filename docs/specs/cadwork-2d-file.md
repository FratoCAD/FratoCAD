# cadwork 2D files (`.2d`)

What we know about the native format of cadwork 2D, for reading only. Implemented in `crates/frato-io-cadwork2d`. Written
2026-12-22.

## Sources and marks

There is no public description of this format that we know of. Everything here comes from comparing data files; no cadwork
program and no viewer was run or taken apart.

- **O**, observed in the sample files, with the number of files.
- **A**, assumed: plausible, not proven. Where the reader acts on an assumption, section 10 says so.

There are two forms. The **older form** (sections 1 to 7) is a chain of Fortran records; its file versions count up to 44.
The **newer form** (section 8) has named sections; its file versions begin again, we have 29, 30 and 33. From about cadwork
24 on the file is a ZIP archive around either form.

Some of the files were given to the project by their author, the others were downloaded from public web pages. None of them
is in the repository (see `docs/independence.md`).

In sections 1 to 7 a mark O3 means 3 of 3 files, two of version 40 and one of version 42. They are independent drawings but
share templates. What two files of version 43 add is said where it differs; O5 means these and the three. In section 8 a mark
O6 means 6 of 6 files of the newer form. Two of these show the same drawings as the two of version 43: 18,660 and 20,303
lines have the same points in both forms.

**Privacy.** The files hold more than the drawing: the licence of the program and paths near the start, names of clients,
addresses in the title blocks, embedded pictures. The dump tool shows records with letters by their length only. Whoever
gives a file away gives all of this away.

## 1. Frame

### The archive

A ZIP archive (7 files, one of them a `.2dc`) with these entries:

| Entry | Content |
|---|---|
| `CONTENT_2D.BIN` | the drawing: the older form in version 43, the newer in versions 29 and 33 |
| `PNG1.PNG`, `PNG2.PNG`, `PNG3.PNG` | the plan, probably as it was on the screen (A), 96, 200 and 1024 pixels square |
| `CONTENT_2D.FDB`, `.BBK` | a Firebird database (see `cadwork-file.md`) and its backup. It has tables for 3D models, materials, attributes and the history of saving, but no lines, layers or colours of the plan (looked through in three files). Not read |
| `*.xml`, `Variants/` | settings of a few bytes. Not read |

A 3D file is an archive too; it has `CONTENT_3D.FDB` instead.

### The records of the older form

- The file is a chain of records: length (u32), data, the same length again (u32). There is nothing between the records and
  nothing after the last (O3). This is how Fortran programs write "unformatted" files.
- All numbers have the high byte first (O3): i16, i32, f32, f64.
- In the head and in some later parts every single value is a record of its own. The large tables are one record each, with
  the number of their values (not of their rows) in a record before it.
- Texts of fixed size are padded with blanks.

| Record | Content |
|---|---|
| 0 | i32, file version: 40, 42 (O3), 43 (2 files) |
| 1 | preview picture, a PNG of 200 x 200 pixels (O3). Missing in version 43, where the archive has it |
| 2 | i32, main version of the program: 21, 23 (O3) |
| 3 | 72 bytes, program version and dates as text (O3) |
| 4 to 12 | 72 bytes each, blank but for the last, which looks like a licence (O3). Not read |
| then | about 23,000 to 27,000 records of settings: tables of 256 colours with their pen widths, line and hatch patterns, paper sizes, names, and the table of views (section 2) |
| from `***** POINTS *****` | the drawing, sections 3 to 7 |
| the last two | 146 bytes of XML and `***EOF-OK***` (version 40; version 42 has them in its last section) |

A section begins with a record `***** NAME *****`. In this order: `POINTS`, `PARABOLES`, `CONIQUES`, `NOEUDS` (point marks),
`LIGNES` (lines), `TEXTES`, `COTES` (dimensions); version 42 adds `BITMAPS`, `METAFILES` and `VARIANTES`. `PARABOLES` and
`CONIQUES` are empty (O3), so we know nothing about them.

### Relatives

`.2dc`, parts of the catalogue, have the frame but no section names in the older form (nine files, versions 31, 32, 38, 41,
43 and 44). They are refused. Those of the newer form (2 files) are built like plans and are read.

## 2. Views

A plan consists of views. Each has a name and a scale, and every element belongs to one view.

The table of views stands in the head. A view has 61 records, the first is its number (i32). Counted from the record with the
name:

| Record | Size | Content |
|---|---|---|
| -1 | 4 | number of the view |
| 0 | 256 | name |
| 1 | 8 | scale, paper over reality: 0.02 is 1:50 |
| 2 to 33 | 4,4,4,2,2,2,2,8,4,8,8,4,4,4,4,4,8,4,4,4, 12 x 8 | not known |
| 34 | 4 | number of points |
| 37, 38, 39, 40 | 4 | number of point marks, lines, texts, dimensions |

- The tables of points and elements hold one view after the other in the order of this table (O3). Proof: the sums of the
  five counts equal the sizes of the five tables in all files, and every element uses only points of its own view, except ten
  reference points of level marks in one file.
- **Coordinates have true size** (O3), whatever the scale of the view, but **their unit differs from file to file**: metres
  in the files of O3, millimetres in the two of version 43. It does not follow from the version: of the `.2dc` files, 41 and one of 43 have
  metres, 38 and 44 millimetres. We found no place that says it. But the box of a text is as high as a capital letter, and
  that height on paper is known (section 5), so every text tells the unit; all texts of a file agree (O5).
- **The place on paper is the coordinate times the scale of the view**, with a common origin (O3). Drawn like this, views lie
  on their sheets, and the result fits the preview picture (share of common pixels 0.68, 0.47 and 0.39 in the files of O3, against
  0.31, 0.45 and 0.21 with all views in true size; in the second one view fills most of the picture, so both fit).
- Sheet frames and title blocks belong to a view with scale 1:1 (O3).
- Views may lie over each other in true size, and far from the origin: 943 m in one file.
- We found nothing that switches a view on and off. The records 2 to 33 may hold it; record 2 is 1 in all views of all files.

## 3. Points

Count, then f64 x, y, z for each point. Count, then four i16 for each point: kind of the owner (2 line, 3 point mark, 4 text,
5 dimension), number of the owner (i32), 0 (O3). Other tables name points by number, **counted from 1**.

z is not zero for many points (O3), also in floor plans. The reader drops it.

## 4. Lines

Count and one record with all lines, then a record with one i32 per line: each number from 1 to the number of lines once
(O3), probably the order of drawing (A).

A line is a row of **50 values of 16 bits in version 40, 53 in version 42, 57 in version 43**, the number of its corners
(i16) and the corners. Offsets in steps of 16 bits:

| Offset | Type | Content |
|---|---|---|
| 0 | i32 | group |
| 2 | i16 | colour, section 8. Negative: not drawn; only the frame of the print page has it (O3, one per file) |
| 3 | i16 | second colour, of the hatch (A) |
| 11 | i16 | line type: 1 solid, 999 as usual, which is solid too (section 9), 0 the frame of a formatted text, 5 the frame of a picture (O3). 2, 3, 4, 12 and 998 occur; 3 looks like hidden edges, 2 like helper lines (A) |
| 12 | i16 | pen in 1/100 mm; 997 and 999 seem to mean "by colour" (A) |
| 13 | i16 | hatch pattern; 0 and 1 are none, 2 fills the area with the second colour (section 9). 17 numbers from 2 to 201 occur; their link to the table of patterns in the head is not known |
| 14 | i16 | priority (A) |
| 16 | i32 | kind of sheet for sheet frames; number of the picture for line type 5 |
| 27 | f32 | scale of the pattern (A) |
| 33 | i32 | length of the name in the letters of section 5 |

Each corner has six values of 16 bits:

| Offset | Type | Content |
|---|---|---|
| 0 | i16 | how the line goes on: 0 end, 1 straight, 2 arc counterclockwise, 3 arc clockwise |
| 1 | i32 | for an arc: number of **a point on the arc**, its middle. For a straight piece: 1 if it is **not drawn**, else 0 |
| 3 | i32 | number of the corner's point |
| 5 | i16 | 1 (O3) |

- The point on the arc is not the centre: in 210 rounded corners between two straight lines, an arc over that point meets the
  lines without a kink in 94.8 % of the cases (within one degree), an arc about it in none.
- A circle is a line with two arcs (O2). A closed line has its first corner again at the end.
- Pieces that are not drawn (O1: 280 in 148 lines): the way from an outline to a hole and back, or to the middle of the
  sheet and back (256 pieces, each walked in both directions), and the gap in the middle of a section line, of which only the
  ends are drawn (24).
- Names look like `name|group|subgroup` for lines that show a part of the 3D model.
- A formatted text is a line of type 0; its name is the text as RTF, and all lines of type 0 are such texts (O3). The first
  corner is the upper left one, the second the upper right one. The RTF size (`\fs`) is 8 for each millimetre of capital
  letter on paper: the frames are 2.0 times as high as that (O3; 1.95 to 2.0, one 3.6).
- A picture is a line of type 5 (O3). The pictures themselves stand after the dimensions, in version 42 under `BITMAPS`, as JPEG.

## 5. Texts and letters

i32 0; number of fonts and one name of 32 bytes for each; count and one record with all texts; count and one record with all
letters of the drawing.

A text is a row of **36 values of 16 bits in version 40, 38 in version 42, 42 in version 43**:

| Offset | Type | Content |
|---|---|---|
| 0, 2, 4, 6 | i32 | points of the box: lower left, lower right, upper left, upper right, along the writing |
| 8 | f32 | height of a capital letter on paper, in 1/10 mm |
| 10 | i16 | font: 51 the first of the list, 52 the second; 2 and 6 built in |
| 14 | i16 | colour; 999 none of its own |
| 21 | i16 | width of the letters in percent |
| 22 | i16 | 2 value of a dimension, 3 running value, 9 filled in by the program, 1 other text (A for the names) |
| 24 | i32 | 10000 for texts from a drawing of another program (A) |
| 26 | i32 | number of the dimension |
| 28 | i32 | number of letters |
| 30 | i16 | number of letters of a second text, the name of the part |

- The box is as high as a capital letter: box height x scale of the view equals the height at offset 8 for all 7,051 texts
  (O3). This also proves which view a text belongs to.
- **Letters** follow each other without a mark: for every text its letters and its second text, then the names of the point
  marks, of the lines and of the dimensions. The lengths in the tables use up the record exactly (O3).
- Letters are Windows-1252 with exceptions (O3). After a digit, 0xB1 to 0xB9 is a small raised 1 to 9: the millimetres of a
  dimension in centimetres, `3.45` and a small 5 for 3.455 m. 0xBE is the degree sign, 0xC0 plus-minus. In texts with 10000
  at offset 24 these bytes have their normal meaning (O1).

## 6. Dimensions

Count and one record with rows of **52 values of 16 bits in version 40, 53 in version 42**. The two files of version 43 have no dimensions, and
then version 43 leaves out the count and the table: the groups follow at once, whose first record is -1. How wide the rows
are in version 43 is not known; the table of views says how many there are.

| Offset | Type | Content |
|---|---|---|
| 0 | i16 | 1 length (O3), 3 angle (O2), 4 level (O1) |
| 1 to 11 | 6 x i32 | points p1 to p6 |
| 13 | i32 | number of its text, from 1; 0 none |
| 15, 17 | f32, i16 | size and kind of the marks at the ends |
| 18 | i16 | length of the extension lines in 1/10 mm on paper, 9999 all the way |
| 23 | i16 | colour |
| 26 | i32 | next dimension of the chain (A) |
| 30 | i32 | number of the text with the running value |
| 33 | i16 | length of the name |

- Length: p1 and p2 are measured, p3 to p4 is the dimension line, p5 to p3 and p6 to p4 are the extension lines.
- Angle: p1 is the corner, the arc runs from p3 to p4 the short way about p1, extension lines as above.
- Level: a line from p5 to p6; p4 is the reference point.

Proof: the text of a dimension says the drawn length within half a millimetre in 53 of 53, 39 of 43 and 1,601
of 1,612 cases (O3). The others are rounded or typed by hand. Angles agree in 17 of 18 cases.

## 7. Point marks and the rest

- Point marks (`NOEUDS`) have 22 records each and no count: point number (i32), group (i32), colour (i16), i32, symbol (i16),
  pen (i16), size (f32), i32, i16, i32, **length of the name (i32, record 10)**, i32, i16, i32, i16, i32, angle (f64), then
  five records of 2 bytes, of which the third has 4 bytes in version 42 (O3). Version 43 has one more, an f64 after the size,
  so the length of the name is record 11.
- After the dimensions come groups, the formatted texts once more, pictures and variants. Nothing of it is needed for the
  drawing.

## 8. The newer form

Everything here is from six files: three of version 29, one of 30, two of 33. "O6" means in all six.

### Frame

- All numbers have the **low byte first**, nothing is aligned (O6): i32, i64, f64. A text is its length (i32, in units of 16
  bits, with the zero at its end) and UTF-16. Coordinates are three f64 in **millimetres**, true size (O6: box height x scale
  fits the height on paper for all 1,610 texts).
- The drawing is a chain of sections. Each begins with its name as a text, `\n***** NAME *****\n`. The last one, `TABLE OF
  CONTENT`, has a count and an i64 for each other section: where it begins (O6).
- `INFORMATION` comes first: i32 version, i32 0, then path, program and licence as texts. Not read.
- `HEADER` lists the numbers of all kinds of elements as text. Parabolas and splines are 0 in all files.
- Sections with elements begin with their count. In this order: `LAYER`, `NODE`, `LINE`, `TEXT`, `DIMENSION`, `PARAGRAPH`,
  `TEXTBOX`, `IMAGE`, `PDF`. `GENERAL STACK` has one entry for each line and picture, probably the order of drawing (A).

### Layers

A layer is what the older form calls a view. Number (i32, not consecutive), name, then 200 bytes in versions 29 and 30, 221
in version 33; the first f64 of them is the scale. At byte 8 stands an i32 that is 1 in all 109 layers and may say that the
layer is shown (A). After the last layer follow 56 or 60 bytes.

### Elements

Every element begins the same way (O6):

| Byte | Type | Content |
|---|---|---|
| 0 | i64 | number of the element; no two lines have the same |
| 8 | i32 | number of its layer |
| 12 | byte | 1 drawn, 0 not. Proof: the frame of the print page in the two files of version 43, which has a negative colour there, has 0 here in the same drawings of version 29; all other elements have 1 |

A colour is a number (i32) as in section 9. **996 means a colour of its own**, whose value stands in another place: red in
the lowest byte, then green and blue.

**Line**, bytes from the beginning:

| 29, 30 | 33 | Type | Content |
|---|---|---|---|
| 16 | 16 | i32 | group |
| 20, 24 | same | i32 | colour, second colour (of the area) |
| 28, 32 | same | i32 | their values if the number is 996 |
| 44 | same | i32 | line type; here 0 and 5 are types like others |
| 48 | same | i32 | pen |
| 52 | same | i32 | hatch pattern |
| 68, 76 | same | i32 | kind and number of a sheet frame |
| 216 | 224 | i32 | count, and as many i32: always 10 in versions 29 and 30, the number of points in version 33 |
| +40 | - | text | after those: the name; empty but for one line |
| +16 | +12 | i32 | after that: number of corners, and 4 x i32 for each |
| then | then | i32 | number of points, and 3 x f64 for each |
| +24 | +92 | | end of the line after the points |

The corners are those of section 4 (how the line goes on; point on the arc, or 1 for a piece that is not drawn; point; 1)
with points counted from 1 within the line. Point **-1 is the first point again**: a closed line does not repeat it. Only the
last corner has 0 (O6).

**Text**: 4 points from byte 16 on, 24 bytes apart in versions 29 and 30, 28 in version 33 (4 unknown bytes after each):
lower left, lower right, upper left, upper right. From the end of the points: +4 group, +16 colour, +20 its value, +32 pen,
+36 width in percent, +40 kind. At 217 (29, 30) or 233 (33) the content; the f64 before it is the height of a capital letter
in 1/10 mm on paper. Then 180 or 100 bytes. The content is real Unicode: the raised millimetres and the degree sign are the
usual letters.

**Dimension**: i32 kind at 16, the points p1 to p6 of section 6 from byte 20 on, spaced as in texts. From their end: number
of the text, from 1 (i32), size of the marks (f64), their kind (+20), length of the extension lines (f64, +24), +36 colour.
428 bytes (29) or 376 (33). Kind 2 occurs once and is not understood.

**Point mark**: the point at 13; from its end: group, +4 colour, +12 symbol, +16 pen. The name at 142 and then 209 bytes
(29); at 146 and then 145 bytes (33, A: no point mark had a name there).

**Framed text** (`PARAGRAPH`): a text with formatting, which the older form keeps as a line of type 0. Colour of the frame at
22, code page at 78, height at 94 (f64, mm on paper; it differs from the size in the text in 6 of 15, and the frame then fits
the size in the text), width 102, line spacing 110. The corners are upper left, upper right, lower right, lower left, from
byte 354 (29, 30) or 274 (33) on, spaced as in texts. Then the text as RTF at 450 or 386, and 16 bytes. `\cf` in it is a
colour number of section 9.

Proof: with these lengths the elements fill their sections to the last byte (O6).

Not known: what fills the rest. In version 33 no line had a name, so we do not know where it stands; other texts may be
hidden in places that are empty in our files. Section 10 says how the reader copes.

## 9. Colours, line types, patterns

A colour is a number; 0 and 999 mean none of its own (A). The values of 28 numbers are in `src/color.rs`:

- 18 come from the 3D files, which hold the number and the red, green and blue values of a solid side by side: 1,871 solids
  in five files give each number always the same colour (O5).
- 10 come from the preview of 1024 pixels in 2 files, which has no smoothed edges: we looked at the pixels that only lines
  of one colour touch (1, 4, 10, 42, 65, 80, 90, 121, 220 and 254; between 10 and 2,500 pixels each). The numbers 2, 3, 5, 6,
  8 and 9 occur in both sources with the same values, so 2D and 3D use the same colours. 220 is less certain than the others:
  only half of its pixels show this colour.
- Red, green and blue of number 996 are proven the same way: 137 and 56 pixels for two values.

In the same pictures lines of the types 1 and 999 are solid (O2; 237 lines of 25 pixels or more), and pattern 2 fills the
area without a gap with the second colour (O1, 6 of 6 areas). Frames of print pages have type 2 and look dashed, one dash for each 10 mm of paper (O1); that may be the
line type or the way pages are shown. The gaps of other types are too fine to be seen.

The preview shows every view that has elements in its frame, so no view was switched off when it was taken (3 files).

## 10. What the reader does

The result is the `Drawing` of `frato-io-dxf`, so that a plan can lie under the model like a DXF plan.

| In the file | In the drawing |
|---|---|
| view with elements | a layer, named by view and scale: `Schnitt 1:50`. True size, millimetres, z = 0 |
| line | line, arc, circle or polyline; pieces that are not drawn cut it |
| closed line with a hatch pattern | also a hatch with all its outlines, holes included; pattern 2 is a filled area |
| text, formatted text | text; of a formatted one the letters, the first size and the first colour |
| dimension | its lines, without the marks at the ends; its value is a text of the file |
| point mark | point |
| picture, text box, elements that are not drawn | left out, counted in a note |

- Assumptions it acts on: 0 and 999 are no colour of their own, 10000 marks a text of another program.
- Views that show nothing are left out. All others are visible, as nothing certain says which one is switched off.
- The unit of the older form comes from the texts (section 2). Without a text it is metres up to version 42 and millimetres
  from 43 on, with a note that says so.
- Colours without known values become white, the "no colour" of the DXF reader, and are counted in a note.
- Line types get the name `cadwork` and their number, hatches as well. Pens, draw order, groups, symbols of point marks,
  fonts and the names of parts are not handed on.
- Names and texts in Cyrillic letters. In the three files of version 29 dozens of names read as `Øòàìï`: the bytes of Windows-1251, taken for
  Windows-1252 by the program and written again as UTF-16, beside names in French and Lithuanian that are right (O3). No code page
  stands near them, so the letters decide, for each text by itself: a word of accented letters alone, three or more, with a
  vowel when read as Cyrillic and capitals only at its start or everywhere, is Cyrillic, and so are the other words of its
  text that have no letter from A to Z. One such word of five letters or two different ones in the file are needed. Other code
  pages (Baltic, Central European) mix with the letters A to Z and cannot be told like this: their letters stay as they are.
- Views of different scales lie side by side on the paper but far apart in true size: beside a map at 1:150000 a house can
  be 300 km away. So the views of each scale are moved together, which keeps their places to each other, by the lower left
  corner of the first of them (without its outermost half percent), in whole metres. The offset is in the result, for each
  layer.
- Widths of rows in the older form: those of the version are tried first, then all up to 80 (texts 60). Lines must fill their
  table with as many as there are, texts and names must use up the letters exactly; the width for dimensions follows from
  their number in the table of views. So other versions can be read as well, with a note that nobody has tried them.
- The newer form is read with the lengths of its version, or with the other ones if those fit better. Where an element does
  not end as usual, the next one is looked for: a number, a layer that exists, 0 or 1, and then a box, points or corners that
  fit together. Tried with 2 files after putting 15,633 and 13,512 texts into places where we know none: nothing was lost.
  What is not found is counted in a note; if that is more than half, the version counts as unknown.
- If the table of views does not add up, everything goes on one layer, with a note.
- An element with a point that does not exist or is not a finite number is left out and counted. A damaged record or a length
  that does not fit is an error for the whole file in the older form: all later letters would be wrong.
- Limits: size of the file and of the unpacked drawing, number of records and elements, length of a text (`Limits`). The
  archive has the limits of the 3D files (`frato_io_cadwork::archive`), and the search for elements a bounded number of
  steps.

## 11. Open questions, and the sample that would answer them

| Question | A plan made for it |
|---|---|
| Colours 13, 34, 54, 96, 110, 136, 138, 144, 150, 160, 210, 256 and others | one line in each of the 256 colours, saved by a program from cadwork 24 on: its preview shows them |
| Line types, hatch patterns, marks at the ends of dimensions | one of each, with its name as a text beside it, and a PDF of the sheet |
| Which views are switched off | the same plan twice, one view switched off in one of them. The files from the web do not answer it: every flag is the same in all layers |
| Parabolas, ellipses, radius and other dimensions | one of each. No file has one; the reader draws an unknown curve straight and says so |
| Order of drawing | two filled areas over each other, in both orders |
| Dimensions in version 43; names of lines and point marks in version 33 | a small plan made from a 3D model, saved by either program |

Not tested: a real plan (not a template) in version 43 or in the newer form, versions other than 29, 30, 33, 40, 42 and 43,
right-to-left or Cyrillic texts.
