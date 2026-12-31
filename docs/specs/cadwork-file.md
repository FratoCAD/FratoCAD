# cadwork 3D files (`.3d`)

What we know about the native format of cadwork 3D, for reading only. Implemented in
`crates/frato-io-cadwork`.

## Sources and marks

- **P**, published: [Firebird
  Internals](https://www.firebirdsql.org/file/documentation/html/en/firebirddocs/firebirdinternals/firebird-internals.html)
  (pages, record headers, compression), [Firebird 2.5 language
  reference](https://www.firebirdsql.org/file/documentation/html/en/refdocs/fblangref25/firebird-25-language-reference.html)
  (system tables), and the type stubs of the [cadwork Python interface](https://pypi.org/project/cwapi3d/)
  (MIT), used for terms only.
- **O**, observed in the sample files, with the number of files. O4 means in 4 of the 4 files examined first, O3 and
  O1 in three or one of these. A plain count such as "2 files" takes the later files in as well.
- **A**, assumed: plausible, not proven. The reader never acts on an assumption silently.

The format was described from the published sources above and by looking at sample files. Some of the files were
given to the project by their author, the others were downloaded from public web pages. None of them is in the
repository (see `docs/independence.md`). O4 stands for only **two independent models**. For one of the other files
there is a list that cadwork itself made (section 7). It is the only proof that does not come from the files
themselves.

Table and column names are quoted because a reader needs them. They were read from the schema that every file
carries. The program text stored in the database (triggers, procedures) was not read.

**Privacy.** `CW3D_SAVE_HISTORY` has columns for the user, the computer, its network addresses and the licence
of every save, `CW_PROJECT_WORKING_TIME` for the user and working hours, and `CONTENT_3D.BBK` begins with a
path that contains a user name (O3). A list file contains the path of the drawing on the server. The reader
does not open them and the dump tool refuses to show them. Whoever gives a file away gives these away too.

## 1. Container

A `.3d` file is a ZIP archive with deflated entries (6 files).

| Entry | Content | Used |
|---|---|---|
| `CONTENT_3D.FDB` | the database: all data except geometry | yes |
| `CONTENT_3D.SAB` | the geometry: a binary ACIS stream | handed on untouched |
| `Project.xml` | UTF-8; the root element `Cadwork3D` has `version` (`V30`, `V32`) and `version-string` (build). Its other data repeat the database | version only |
| `Projekt.xml` | older form of it, the only one in 2 files of versions 19 and 22 (also O3). It names no version, and every field it has is also in `CW_PROJECTS` (2 files). It claims UTF-8 but one file has a letter in Windows-1252, so it is not even valid XML | no |
| `CONTENT_3D.BBK` | a Firebird backup (gbak) written in the same save as the database, no more recent (O3) | no |
| `PNG1.PNG`, `PNG2.PNG` | preview pictures | no |
| comment of the archive | names the program (`Cadwork 3D 24.0`) in files of version 18 to 24, with a date | no |
| `ShopDrawing/*.2dc`, `Debug/`, `mfb/`, `MultiLayerWalls/`, `Variants/`, `architecture/`, `dpp/` | drawing templates, logs, settings, window and wall templates | no |

`version` in `Project.xml` is the program, not the format: one file says `V32` and has a database of 30.16.

**Locked files.** In two of the 104 catalogues the beginning of the database entry is overwritten, and so is
its name in front of the content, in the same way in both. Everything else in the archive is intact and passes
its checksum. That is no accident, so it is most likely a lock (**A**). The reader says so and opens nothing;
how the bytes are changed was deliberately not looked into.

## 2. Database

Firebird 2.5 with on-disk structure 11.2 (from version 22 on) or Firebird 2.1 with 11.1 (versions 18 and 19), pages of 8192
bytes, little-endian. Byte offsets below count from the start of the page or record. The only difference that
matters here: in 11.1 `RDB$RELATIONS.RDB$EXTERNAL_FILE` holds 253 bytes instead of 255 and
`RDB$RELATION_FIELDS.RDB$EDIT_STRING` 125 instead of 127, as both kinds of files say about themselves.

- **Header, page 0** (P): page type 1 at 0; page size, u16 at 16; structure version, u16 at 18, with bit 15
  set for Firebird; first page of `RDB$PAGES`, u32 at 20; minor version, u16 at 62.
- **Transaction inventory, type 3** (P): two bits per transaction from byte 20, value 3 is committed.
  Transaction 0 is the system. All current rows were committed (O4).
- **Pointer page, type 4** (P): sequence u32 at 16, next page at 20, count u16 at 24, table u16 at 26, page
  numbers from 32. One page has room for (page size - 32) x 8 / 34 numbers.
- **Data page, type 5** (P): sequence u32 at 16, table u16 at 20, count of slots u16 at 22, then per slot
  offset and length (u16 each) from 24.
- **Record** (P): transaction i32 at 0, older version at 4 and 8, flags u16 at 10, format u8 at 12, data from
  13. Flags: 1 deleted, 2 older version, 4 fragment, 8 incomplete, 16 blob, 32 stream blob. An incomplete
  record has the page (u32 at 16) and slot (u16 at 20) of its next piece and data from 22. Pieces are joined
  before unpacking.
- **Run-length code** (P): a signed byte n; n > 0 is followed by n plain bytes, n < 0 by one byte to be
  repeated -n times. Zeros at the end are padding.
- **Row**: null flags, one bit per column, set for null, in whole 32-bit words; then the columns at the
  offsets of the format (P).
- **Formats**: `RDB$FORMATS.RDB$DESCRIPTOR` holds 12 bytes per column: type u8, scale i8, length u16, sub type
  i16, flags u16, offset u32 (O4). Column n of it is the one with `RDB$FIELD_ID` n. Type 0 is a column that
  did not exist yet (O1: one file has tables with several formats). For text the low byte of the sub type is the
  character set; for blobs the scale is.
- **Types that occur** (O4): 1 char, 3 varchar, 8 short, 9 long, 11 float, 12 double, 14 date, 16 timestamp,
  17 blob, 19 int64. Character sets: 0 none, 1 binary, 4 UTF-8. Set 0 holds Windows-1252 in places (2 files,
  versions 19 and 22). In these two most texts are of type 1: filled up with blanks and cut after 30 letters.
- **Blob reference**: table u16 at 0, record number in byte 3 (high) and u32 at 4. The record number counts
  (page size - 28) / 17 records per data page.
- **Blob** (O4): first page u32 at 0, flags at 10, level u8 at 12, length u32 at 20, data from 28. Level 0 has
  the content there, level 1 a list of blob pages. Without the stream flag the content consists of segments,
  each with a u16 length. Level 2 (a list of lists) is read but does not occur in the files (A).
- **Blob page, type 8** (O4): first page of the blob u32 at 16, sequence u32 at 20, length u16 at 24, data
  from 28.
- **System tables**: `RDB$PAGES`, `RDB$RELATIONS`, `RDB$RELATION_FIELDS` and `RDB$FORMATS` are needed to read
  everything else and have a fixed layout. Their columns are packed in the order of their ids, each on its
  natural boundary (blobs on 8 bytes). The layout in the code equals the description of these tables inside
  the files (6 files).

One record or page that cannot be read costs what it describes and is reported; the rest of the file opens.

How we know that the reader is right (all files): every row of every table unpacks to exactly the length of
its format; all pointer, data and blob pages carry the expected table and sequence; 2.6 million foreign key
values were followed and each one has its target; all primary keys are unique.

## 3. Elements

One row of `CW_MODELS` is one element. `ID` is unique in the file, below 2^31 so far, and stays the same when
the file is saved again: three files that are states of one model share most ids. Every foreign key named here is declared in the schema.

### Kinds

`ELEMENT_TYPE` with `INTERNAL_TYPE` and, from `CW3D_COMMON_DATA`, `ELE_COVER_TYPE` (0 if not given):

| Type | Flags | Cover | Kind | Evidence |
|---|---|---|---|---|
| 1 | 0 | 0 | part with section, length and solid: beam or panel, see below | row in `CW3D_ELE_SC`, body has faces (6 files); these and nothing else are in the list (1 file, 523 lines) |
| 1 | 0x3F800000, 0x40000000, 0x40400000 | 0 | the same | 1 file, 92 studs and sheets of framed walls, all in the list as ordinary parts. Read as floating-point numbers these are 1, 2 and 3. Something wrote a number into a column of flags; what it counts is not known and makes no difference |
| 1 | 0x20 | 0 | auxiliary solid | none of the 161 is in the list (1 file); frames and leaves of windows and doors, battens, reference volumes (2 files). Scenes carry the flag too. The word is that of the published interface, that it means this flag is **A** |
| 1 | 0 | 1 | envelope of a wall | 24 and 20 in 2 files: whole wall volumes. In the first the framing hangs below 23 of them |
| 1 | 0 | 32 | envelope of a wall, versions 30 and 33 | 66 and 3 in 2 files, whole wall volumes too, with a material for envelopes; 54 parts hang below the 3. `CW_ARCHITECTURE_ELEMENTS` leads from them to a wall type |
| 1 | 0x21 | 0 | export solid | 2 in 1 file, both with a name and a page layout (`CW3D_ELE_SC.EXPORT_SOLID_LAYOUT_ID`), and one with 27 saved views: a box that says what goes on a sheet. No element is linked to it |
| 1 | 0 | 2 | opening | 16 in 1 file, all named as windows or doors; 11 of them stand in a wall, the others aside |
| 1 | 0 | 8 | envelope of a roof element | 12 in 1 file, as large as the whole roof element, material air |
| 1 | 0x420 | 0 | scene | exactly the elements that `CW3D_SCENE.EXPORT_SOLID_ID` names; the body is a cube of 10 m without meaning (5 files) |
| 1 | 0x10 | 0 | cutter of a profiled beam end | exactly the elements that `CW3D_BEAM_END_PROFILES.CHILD_ID` names (O1) |
| 7 | 0 | | line | row in `CW3D_ELE_LN`; body of edges only (4 files) |
| 8 | 0 | | surface | row in `CW3D_ELE_SU`; body of flat faces (O4) |
| 100 | 0 | | node | row in `CW3D_ELE_NOEU`; body is one point (versions 22, 24 and 33, 48). `REAL_LENGTH` is its distance from the origin and no length |
| 101 | 6 | | axis of a bore with fasteners | row in `CW3D_ELE_SEG` with a fastener group; body is one line (5 files, 67) |
| 101 | 2 | | axis of a bore, or a bar, without fasteners | the same without a group (1 file, 95) |
| 300, 301, 302 | 0 | | auxiliary point, line, circle | row in `CW3D_ELE_AUX_POINTS`, `_LINES`, `_CIRCLES` (2 files) |
| 600 | 0 | | dimension | row in `CW3D_ELE_DIMENSION`, no body (1 file, 6) |
| 800 | 0 | | building or storey | named by `CW_IFC_MODEL_ASSIGNMENT` (O4 and others of versions 30, 32 and 33) |
| 900 | 0 | | text object | row in `CW3D_ELE_LETTER` (O4) |

The published interface lists wall, opening, floor and roof in this order, so cover 4 is probably a floor
(**A**). It does not occur, and other flags or covers are reported as unknown. **No file has a container.**

**Beams and panels** are told apart by `CW3D_ELE_SC.X_SECTION_TYPE`: 2 rectangular beam, 3 round beam, 17
panel, 1000 section from a library. The list gives the same number as the type of the element: 366 lines with
2 and 157 with 17 agree without exception (1 file). Names agree as well: studs, plates, rafters, purlins have 2;
sheets, cladding, floor and wall panels, glass have 17. For panels the height of the section is the thickness,
also where another side is shorter. The connectors in the files of O4 have 17 for every shape that is no plain bar.

For type 1000 `CW_MODELS.TEMPLATE_ID` leads to `CW3D_TEMPLATES.DATA`, an XML text with the name of the section
and its outline (1 file, three steel posts of one square hollow section; volume by length gives the area stated
there within 0.5 %).

### Size, axes and points

- `REAL_WIDTH`, `REAL_HEIGHT`, `REAL_LENGTH` in millimetres are the size of the **finished** part: the extent
  of its body along the local axes, within 0.05 mm for all 1058 solids in 2 files and for the 288 flat-sided
  ones in others that store their directions (O4 for uncut parts within 0.02 mm). The one exception are
  eight cutting bodies in catalogues (section 8), stated up to 2 mm wider and higher and 20 mm longer than they are. The
  stated volume is that of the body within 0.01 % (1051 bodies in 2 files, calculated from their faces).
- **A lengthening by an end type is not in the length**, nor in the volume. In 1 file every end type in use is a
  lengthening of 6 mm: the beam ends exactly on the surface of the part it is let into (1160 of 1161 places),
  and for the 383 uncut ones the volume is width by height by the stored length. Who cuts the beam has to add
  the 6 mm at each such end.
- **The length is measured from tip to tip**, also when both ends are cut at an angle (104 beams in 2 files),
  and the axis is exactly as long: it begins and ends where the body does. A cut at an angle therefore reaches
  back from the end of the axis, never beyond it. The angles are not stored; cadwork works them out for lists.
  Extra lengths for ordering are in `CW3D_ELE_SC.OVERLENGTH`, `OVERWIDTH`, `OVERHEIGHT` (always 0) and
  `ROUNDVALUE_*`, the step for rounding up in tenths of a millimetre (44 parts in 1 file, 40 of them by the list).
  Not read.
- For lines `REAL_LENGTH` is the summed length of all edges (O3, 65 of 65 lines in the two files checked).
  Surfaces have extents there, of which one is 0.
- For uncut parts of section type 2 and 3 `VOLUME` equals section area times length (46 of 46 per file, O3).
- `POINTS` is a blob: n x values, n y values, n z values (doubles, mm), then n integers of unknown meaning; n
  is in `POINTS_BLOBSIZE`. `AXIS_POINT1..3` are the numbers, from 1, of the beginning of the axis, its end and
  a point in height direction; 1, 2, 3 (O4), often 9, 10, 11 or higher in 2 files.
- `LOCAL_X_AXIS_*`, `LOCAL_Y_AXIS_*`, `LOCAL_Z_AXIS_*`: right-handed unit vectors. X runs from point 1 to
  point 2, Z from point 1 to point 3 (O4, every element that has them). Width is measured along Y and height
  along Z.
- The axis lies in the middle of the section and the solid begins at point 1, for all solids in 2 files and
  the rectangular and round parts of O3. The free shapes of the connectors can lie beside their axis (O4).
- For surfaces the distance from point 1 to point 2 is 1 mm: a direction, not an axis (O4). **For lines the
  points are stale**: in 61 of 65 lines the first point is not on the line, so only the body tells where it is
  (O3).
- The other points are corners and other marks of the part (A).

### Texts and attributes

`CW_ATTRIBUTES` holds every text once, with one column per language (`NAME_AL` German, `NAME_AN` English,
`NAME_FR`, `NAME_IT`, ...). `CW_SYSTEM.CURRENT_LANGUAGE` is the suffix of the language in use, `_al` (O4).
Each attribute has a type in `CW_ATTRIBUTE_TYPES`, which names itself in `ENUM_NAME`:

| `ENUM_VALUE` | Name in the file | Reached through | Evidence |
|---|---|---|---|
| 1 | Name | `CW_MODELS.NAME_ID` | O4 |
| 2, 3, 4 | Group, Subgroup, Comment | `GROUP_ID`, `SUBGROUP_ID`, `COMMENT_ID` | 1 file by the list (groups), 2 more (comment, 53 parts); not used in O4 |
| 5 | Edvcode, the article number | `EDVCODE_ID` | 1 file by the list |
| 10001 to 10010 | Usertext1 to 10 | `USERTEXT_1_ID` to `USERTEXT_10_ID` | 1 and 5 in 1 file by the list |
| 10011 and up | user attribute 11 and up | `CW_MODEL_ATTRIBUTES` | Version 24: 11, 12 and 13 on 86 parts, all filled |
| 20001 | title of a user attribute | `CW_ATTRIBUTE_TYPES.USER_TITLE_ID` | O4 |
| 30002, 30004 | processing group, scene name | `CW_MODEL_ATTRIBUTES` | O1, O4 |

Attributes of other types are passed on with number and name.

**Versions 19 and 22** have no `CW_ATTRIBUTE_TYPES`. `CW_ATTRIBUTES.ATTRIBUTE_TYPE` is 1 to 5 as above, 6 to
15 for the user texts 1 to 10 and 16 for their ten titles (every one of the 15 columns refers to its
own type only). `CW3D_GENERAL_SETTINGS.TEXTUSER_TITLE_ID_1` to `_10` say which title belongs to which; they
are the headings of the ten user columns in the list (1 file).

**Version 18** has a table for every type: `CW_NAMES`, `CW_GROUPS`, `CW_SUBGROUPS`, `CW_COMMENTS`,
`CW_EDVCODES` and `CW_USERTEXTS_1` to `_10`. The ids are unique across them, and all 2910 references of the
elements lead to the table that the column says. The text is in the column `NAME`; the columns per
language exist and are empty. The titles are texts in `CW3D_GENERAL_SETTINGS.TEXTUSER_TITLE_1` to `_10`.

### Material

`MATERIAL_ID` refers to `CW_MATERIALS`, with names per language. `WEIGHT_VALUE` is in kN per m³ for
`WEIGHT_TYPE` 1, per m² for 2, per m for 3 and per piece for 4; `CW_MATERIALS_WEIGHT_TYPE` says so and gives
the factor 101.97 for kg (O4). The reader gives a density for type 1 only. In the list the weight of each of
the 526 lines is volume times this value (1 file).

### Numbers for lists

`CW3D_COMMON_DATA`, one row per element with a body and per text object (6 files): `PRODUCTION_NUMBER`
(3 files), `TIMBER_NUMBER` (only on two nodes, 1 file), `ASSEMBLY_NUMBER` (a text; never more than `0`, 1 file). 0, `0`
and -1 mean none. The production number is the one of the list: the parts were numbered anew in between, but
the lines with equal numbers are still the same parts, except for 5 of 283 numbers. The published interface
calls the number in the timber list the part number; that `TIMBER_NUMBER` is this number is **A**.
`CW_MODELS.QUANTITY` is 1, or 0 for the building tree.

### Visibility and colour

- `VISIBILITY`: 1 visible, -1 hidden, -20 never shown. In the 63 catalogues of version 24 every element has 3,
  scenes included, so 3 says nothing; the reader takes it for visible. One auxiliary point has 0. Observed
  from what has which value: all scenes have -20, text objects -20 or -1, normal parts 1 or -1; six parts
  differ between two files of one model. The words are **A**.
- `ACCESS_RIGHT` is 0 for every element of 111 files, so nothing locked was ever seen; that it is the lock is
  **A**.
- `COLOR` is a number in a colour table. Each body carries the colour itself (`rgb_color`), and the same
  number has the same colour in all files (O4, 12 numbers). The building tree has 0xFFFFFF, meaning none.

### Belonging together

`CW3D_CONTAINER_CHILDS` links `PARENT_ID` and `CHILD_ID` with a `RELATION_TYPE`:

| Number | Parent | Meaning |
|---|---|---|
| 6 | scene | the element is shown in this scene; it can be in several (O4) |
| 11 | text object | the surface is a letter of this text (O4) |
| 21 | building or storey | the element is in this storey, once at most; storeys are in the building (O4) |
| 4 | wall | the part belongs to this wall, given by the framing of walls. 444 in 1 file: the part always has the group and subgroup of its wall, belongs to one wall only, and its centre is inside the volume of the wall for 401; of the other 43, 38 are sheets on its faces |
| 2 | wall, roof element | the same, chosen by hand (**A**). 3 and 22 in 2 files: they lie in their wall or roof element, some have another group than it, such as the parts of a skylight. The published interface has a function to add and remove such parts by hand |
| others | | unknown. **Containers and export solids are probably here** |

In 1 file only two of twelve roof elements have such links. The others share just the group and subgroup with their
parts, and 122 of the 129 parts found in this way have their centre inside the envelope.

- **Windows and doors:** the opening and its auxiliary solids share a `JOIN_ID` and a
  `CW3D_COMMON_DATA.VARIANT_ID` (1 file, 15 of 15). The row of that id in `CW_VARIANTS` names a wall in
  `AUTOBEAM_ID` (12 of 15); where the opening touches a wall it is this one (10 of 10), two openings have been
  moved away from it. The size parameters of the window are in `CW_VARIANTS_PARAMETER_*`. Not read yet.
- `CW3D_WALLSITUATIONS` names wall types and their corners in short texts. Not read.
- **Build-up of walls** (1 file): `CW_ARCHITECTURE_ELEMENTS` leads from an envelope with cover 32 to a row of
  `CW_ARCHITECTURE_WALL`, which has the name of a plan (`.2dc`) with the section of the wall.
  `CW_ARCHITECTURE_WALL_RECT` has its rectangles with thickness and place. The only wall type has a single
  one, as thick as the whole wall, so that a rectangle is a layer is **A**. Not read. Layers of roofs are XML
  texts in `CW3D_ROOF_COATS` that no element uses.
- `JOIN_ID` is a number shared by elements that are joined (published: "joined elements"). The numbers are
  given anew on every save; the groups stay (two files of one model).
- **Storeys**: `CW_IFC_MODEL_ASSIGNMENT` leads from an element of type 800 to `CW_IFC_MODEL_ATTRIBUTES`, whose
  `ENUM_VALUE` is 1 for the building and 2 for a storey and whose `IFC_GUID` is the global id of an entity in
  the IFC text `CW_IFC_MODEL.IFC_MODEL_FILE`. There is the name. All ids match an `IFCBUILDING` or
  `IFCBUILDINGSTOREY` (O4).
- Ids are 16 bytes in Windows order (first three groups little-endian). `CW_MODELS.IFC_GUID` is set for every
  element (O4).

### Joints

**Two files of whole buildings, versions 19 and 22, store no joint as a joint.** There is no end type on any part, no connector
axis and no bore; tenons, laps, notches and plain cuts exist only in the shape of the bodies. What that leaves
for a later recognition, comparing the body with the uncut timber of `REAL_*` (without auxiliary solids and
envelopes):

| | uncut | only straight cuts | notches or holes |
|---|---|---|---|
| Beams (508) | 256 | 89 | 163 |
| Panels (293) | 155 | 75 | 63 |

**One file has 1158 end types in use, on 636 beams**, and O3 has 12 on surfaces:

- `CW3D_ENDTYPES_USED` is one use: `MODEL_ID` is the element, `ENDTYPE_ID` the definition. `MAGIC_VALUE` 1 is
  the beginning of the axis and 2 its end (1 file, 1158 of 1158). `ORIGIN_*` lies on the end face, in the middle of
  the width for 1150 of them. `DIRECTION_*` is the height direction on the end face, at right angles to the
  width (1158). On the surfaces of O3 the numbers are 2 without an end to go with, and the body has the id of
  the use in its attribute `cwketype_bridge` (12 of 12).
- `CW3D_ENDTYPES_CONTACT_MODELS` has the counterparts: `ENDTYPE_USED_ID` is the `GUID` of the use, `MODEL_ID`
  the other element. 1149 have one, 6 have two, 3 have none (1 file).
- `CW3D_ENDTYPES` has the name and in `ENDTYPE_TYPE` the kind: 2 tenon, 3 lengthening, 4 dovetail groove
  (`_DOVETAIL_DADO`, not read), 5 dovetail. The measures are in a table for each kind, `ENDTYPE_ID` leads
  back. Their names say the same as the numbers:

| Table | Columns | Agrees with names such as |
|---|---|---|
| `_LENGTHENING` | `LENGTHENING` if `IS_LENGTHENING`, otherwise `SHORTENING` | `L+6mm`, `L+20`, `L-03`, `L-10` |
| `_TENON` | `LENGTH_VALUE`, `WIDTH_VALUE` (thickness), `BACK_CUT_TOP`, `BACK_CUT_BOTTOM`; only if `LENGTH_MODE` and `WIDTH_MODE` are 0 | `Breite_10_40`, `Zapfen B=40` |
| `_DOVETAIL` | `DOVETAIL_LENGTH`, `WIDTH_BOTTOM`, `BACKCUT_BOTTOM`, `FLANK_ANGLE`; `WIDTH_TOP` if `WIDTH_MODE` is 1, otherwise `CONE_ANGLE` | `Bu=45 Bo=50`, `Bu=45 10°` |

- A tenon or a dovetail in use on a beam was never seen, so whether the body, the length or the volume has it
  is open.
- **Up to version 22** there are no such tables. `CW3D_ENDTYPES` has the name in `NAME`, a number of the kind
  in `TYPE_NR` and 25 numbers without names. Newer files keep these as `OLD_*`. The reader gives the name
  only.
- `CW3D_ELE_SC.ENDTYPE_INITIAL_ID` and `ENDTYPE_END_ID` are declared and empty in all files.
- `CW3D_CUT_WITH_OFFSET_USED` marks 23 parts in 1 file that were cut with a gap, without saying by what.
- `CW3D_CMI_OPERATION` (versions 19 and 22) and `CW3D_CMI_PROCESSINGS` (from 24, 1 file: 2512 rows) hold operations
  for machines, 269 for 19 parts and 328 for 49 in 2 files. They exist only for parts that were sent to a
  machine. Not read; machines are out of scope. The two variants of each plate connector (8 files) have the same
  bodies in the same places. The one for machines differs in these operations, in the names and in the stated
  size of the cutting bodies, which it also puts into a processing group; for one size it states volumes of 0.

### Connector axes, bores and fasteners

`CW3D_ELE_SEG` has `BOLT_DIAMETER` and, in `VBM_GROUP_ID`, the group with everything else; each axis has a
group of its own (2 files, 60 axes; O3, 7 in each file).

- `CW3D_VBM_GROUPS`: `BOLT_ID` is the bolt in the catalogue, `USED_BOLT_LENGTH` its length, equal to that of
  the axis (5 files, every one).
- `CW3D_VBM_DRILLINGS` has one row for each part the axis goes through, numbered from 1 in `SECTION`:
  `DIAMETER`, 0 if there is no hole, and wider holes `COUNTERBORE_1_*` and `COUNTERBORE_2_*` with `DIAMETER`,
  `DEPTH` and `IS_CONICAL`.
- **The numbers run along the axis.** An anchor of 180 mm goes through 60 mm of sill, 15 mm of mortar, 5 mm of
  sealing strip and 100 mm into the slab, and its three rows are 40 mm wide for the connector in the sill, 12
  mm, and 12 mm for the anchor.
- **Number 2 is the far side of the part, 1 the near side.** The middle row has a counterbore 2 of 30 by 12.5
  mm. That is the nut (10 mm) and the washer (2.5 mm) that `CW3D_VBM_ITEMS` puts at `INTERSECTION_NUMBER` 3,
  where the axis enters the third part (21 of 21). A counterbore 1 was never seen; its side follows from the
  name (**A**).
- **Which parts are meant is not stored.** Going by the boxes of the parts, without those joined to the axis,
  as many are crossed as there are rows for 23 of 60 axes. For 21 there is one more, the sealing strip next to
  the mortar. 9 cross nothing and have one row all the same. The other 7 cross one more or one less, for
  reasons not known.
- **The parts have no holes.** Of 141 parts that the axes cross, none has a cylinder there; only the metal
  parts have. Who needs the bore has to cut it from these numbers.
- `CW3D_VBM_ITEMS` are the nuts and washers, `CW3D_VBM_ITEM_CATALOG` says what they and the bolts are:
  `ELEMENT_TYPE` 1 nut, 2 washer, 10002 threaded rod, 10004 anchor, 10005 screw, 10011 screw with a thread at
  both ends. Name, norm and strength are texts in `CW3D_VBM_ITEM_ATTRIBUTES`; up to version 19 they are in the
  catalogue itself. What the sign and the order of `ITEM_POSITION` mean is open.
- `IS_CONICAL` and the columns for slotted holes (`IS_OBLONG`) exist from version 24 on, those for a thread in
  the hole from 30 on. None of them is ever set.

### Texts and roofs

- `CW3D_ELE_LETTER.TEXT` is the text of a text object, plain UTF-8 (5 files).
- `CW_ROOFSTAIR` can hold the drafts of roofs and stairs as XML (O3 and others of versions 18, 19 and 33). In O3 they are mere leftovers
  of a template, so nothing is said about them.

### Project

One row in `CW_PROJECTS`: name, number, part, architect, customer, designer, deadline, address, ten free
fields with titles and a description, equal to `Project.xml` (O4). Versions 19 and 22 have five free fields
and no address, and call the description `DESCRIPTION` instead of `DESCRIPTION_BLOB`. A place that is not set
is stored as 1000 degrees (O4).

## 4. Link to the solids

Every element with a `POINTS` blob has exactly one body in `CONTENT_3D.SAB`, and every body belongs to one
element (6 files). The body has an attribute `cwkdbid` (derived from
`cwkbase`, `attrib`). Behind the five links every attribute starts with, it has three integers: 14413477 in
every file, **the element id**, and 0.

- The order of the bodies is not the order of the elements.
- Coordinates in the stream are **metres**, those of the database millimetres. The scale in the header of the
  stream is 1 all the same. Bodies stand where they are in the model. 15 bodies in 1 file have a transform, and it
  changes nothing.
- The stream repeats its table of class names for every body (5 files). In 1 file of version 19 it is one stream with full class
  names, and links count records from the beginning of the whole stream.

## 5. Versions

| Version | Tables of its own | Files examined |
|---|---|---|
| 18.5 | 140 | 32 |
| 19.33, 19.47 | 146, 144 | 2 |
| 22.34 | 172 | 1, with the list |
| 24.26 | 222 | 68, two of them locked |
| 30.16 | 290, 307 | 4 |
| 32.17, 32.18 | 384, 367 or 384 | 9 |
| 33.11 | 408 | 3 |

What matters to a reader:

| From | Difference |
|---|---|
| 19 | one table for all texts instead of fifteen; the columns `LOCAL_*_AXIS_*`, `VOLUME` and `CENTER_OF_GRAVITY_*` (18 has none of them, so directions come from the points); the language of the file |
| 22 | structure 11.2 of the database |
| 24 | the table of attribute types; scenes; the place of the project |
| 30 | longer texts, the building tree and its IFC text, text objects, `Project.xml` with the version of the program |

The versions 23, 25 to 29 and 31 are not known, so a difference can have come a little earlier than the table
says. From 30 to 32 the new tables are for drawings (`CWPS_*`, 75) and exports; in the tables the reader uses
only `CW3D_COMMON_DATA` and `CW3D_SCENE` changed, in columns the reader does not touch. Two files of one model, one of each version, read as
equal, except for the visibility of six elements.

The reader asks for columns by name, treats missing tables and columns as empty, and takes the older way of
numbering attributes when the table of attribute types is missing. **It is sure of 18, 19, 22, 24, 30, 32 and
33**; for every other main version it says so in a note and reads on. Those in between use one of the known
ways, so they should open; older than 18 is open. Firebird structures other than 11.1 and 11.2 and files from
before the ZIP container are refused with a message.

The database names the lowest version that can open the file as well (`MINIMAL_MAIN_VERSION`, 19 in 2 files).
The version of the program is only in `Project.xml`, so up to 24 it is not known.

## 6. What is answered, and what a sample still has to show

| Question | Answer |
|---|---|
| Do beams and panels differ? Where is the thickness? | Answered: section type 2, 3, 17; the thickness is the height |
| Group, subgroup, comment, article number, user attributes | Answered, from 11 on in version 24 |
| Walls, openings, wall members, roof elements | Answered. Floors as envelopes and walls of several layers are open |
| Library sections | One kind seen (1000). User-made outlines are open |
| Length with angled ends | Answered: tip to tip, equal to the axis |
| Export solid | Answered (1 file) |
| Container | **Open**, none in 117 files |
| Joints by end type | Answered for the lengthening (1 file), and for the measures of tenon and dovetail from version 24 on. **Open**: a tenon in use, and the older way of storing it |
| Bores and counterbores of a connector axis | Answered (5 files). Slotted holes and a counterbore on the near side never occur |
| Part and assembly numbers | **Open**, no part has one |
| Shown, hidden, locked | Open: that -1 is hidden is still **A**, and nothing locked occurs |

## 7. The list file (`.lstm`)

Only read by a test, to check the reader. Records stand between their lengths, `u32` in front and behind,
big-endian, as Fortran writes them. The first records are the version (1901), the path of the drawing, date
and time, and the project. A description of the columns follows: key, heading, unit, decimals. Then comes a
block of 119 records per line. A line begins with the kind (`i32`), the id of the element (`i64`, equal to
`CW_MODELS.ID`), and four texts of 30 letters. Numbers are doubles, texts Windows-1252, filled up with zeros
or blanks. Counted from the first of the four texts: 1 production number, 13 name, 14 group, 15 subgroup, 18
article, 21 pieces, 22 material, 31 weight in kN per m³, 34 width, 38 height, 42 length, 53 volume in mm³, 60
weight in kN, 75 to 78 angles at the ends, 79 to 88 user texts.

The list has 526 lines, all with an id of their own. It was made from an earlier state of the drawing.

| Compared with the file | Equal | Of |
|---|---|---|
| Element is still there | 524 | 526 |
| Kind, name, subgroup, article, material, density, user texts, height | 524 | 524 |
| Group | 520 | 524 |
| Width (0.01 mm) | 513 | 524 |
| Length (0.01 mm) | 486 | 524 |
| Volume (one in a million) | 474 | 524 |
| Width, height, length and volume together | 471 | 524 |

The 53 parts that differ in size are changes to the drawing and not faults of the reader, because the sizes in
the file are those of its bodies. The production numbers were given anew.

## 8. Catalogues (`.3dc`)

A catalogue is the same kind of file as a drawing. Nothing in it says that it is one: no entry, no table and
no value separates the 104 catalogues from the drawings of the same versions. Only the ending of the name
does.

- **The origin of the file is the point the parts are held by.** Of 99 catalogues with parts 83 have a corner
  exactly there, 10 have it on a face (all eight plate connectors in the middle of the upper side), and 6 are
  up to 22 mm away from it. The parts of drawings are where they belong in the building, metres away.
- To put one into a drawing, a program needs all elements that are geometry, moved from the origin to the
  place wanted, with new ids, names and materials by their text. Scenes and the building tree belong to the
  catalogue. Only the file keeps the parts together: all of them are joined by a `JOIN_ID` in just 3 of 46
  catalogues with several parts.
- **A catalogue can hold cutting bodies**: solids that are no parts and only show what is to be cut out of the
  timber around the connector. Eight catalogues have two each, and one drawing has ten. They are of type
  1 like any part, visible, and no value marks them; only the name or the material says so in words. A list
  would count them as timber.
- Three have a node or nothing at all instead of parts.

## 9. Standard beams (`.stdbeam`), a survey only

Seven files with 679 beams of one maker. The file is an SQLite database, structure 1.37 in `VERSION`. There
are seven tables, of which two matter: `STDELEM_ELEMENTS` has one row for each beam, and `STDELEM_STRUCTURE`
with `STDELEM_NAMES` are the folders and names in all languages.

`STDELEM_ELEMENTS.DATA` is an XML text, the same kind as `CW3D_TEMPLATES.DATA` in a `.3d` file:

| Element below `template/element` | Content |
|---|---|
| `name` | name in the list of standard beams |
| `properties/component_name`, `group`, `subgroup`, `comment`, `edv-code` | texts per language (`_al`, `_an`, ...) |
| `properties/material/name`, `weight`, `weight_type` | the material, weights as in a `.3d` file |
| `properties/section_type` | the numbers of `X_SECTION_TYPE` |
| `geometries/width`, `height`, `length` | millimetres; the length is only a default |
| `geometries/face/sat_string` | the outline, one flat face as an ACIS text |

Component name, width, height and length of all 679 beams are the same as those of the beams in the IFC files
of the same maker, taken as a whole set for each file; four beams are in the IFC only. The outline is as large
as width and height say (679 of 679), and never a rectangle: it has 12 to 44 edges, and holes in more than
half of them.

A reader would need an SQLite library (`rusqlite`, MIT, brings the C source of SQLite in the public domain) or
one's own reading of its pages. The rest is XML and little work. For the outline `frato-io-acis` would have to
read the text form of ACIS, which it refuses so far. Without the outline these beams would become plain
rectangles, which is wrong for every one of them.

## 10. What becomes of a file in a drawing

`file.import_cadwork` and `file.open` (`crates/frato-session/src/cadwork.rs`). Which kinds of elements come in is
decided in one place, `role_of`.

| In the file | In the drawing |
|---|---|
| Beam whose solid is the timber of the database (0.02 mm) with nothing but straight cuts and notches, up to 12 | Beam, with a plane cut or a notch (`joint.recess`) for each. It can be changed like any other |
| Panel with straight edges, sides square to the face and nothing drilled | Panel |
| Every other closed solid | Body: the exact shape, moved, cut and joined like timber, but never longer |
| A solid that encloses nothing | Body that is only shown, without volume and joints |
| A part without a solid | The uncut timber as a beam, with a note |
| Auxiliary solid, opening | The same as above, but with the role "auxiliary": hidden, not listed, not exported |
| Envelope of a wall or a roof element with parts | Body with the role "auxiliary", because it would count the timber a second time, and hidden, because it covers its parts. It makes an assembly with them |
| Such an envelope without parts | An ordinary body: solid timber, or a wall that is not framed yet. The file does not tell which |
| Unknown kind with a body | As a part |

- Straight cuts and notches are seen from the shape alone (`frato_geom::Carving`), in a closed solid of one piece with
  flat faces. A face with all corners of the solid behind it is a side of the timber or a straight cut. The others form
  notches: those that meet at an inner edge belong to one, which takes away what lies in front of 2 to 6 of them.
  The sides of a tenon with a shoulder around it make one notch each, together with the shoulder. Then
  it is checked: the faces of a notch lie on its outside, no face runs through a notch, and the timber without cuts and notches has the volume of the solid, but for
  the rounding of the file on its sides. If one of them fails, the solid stays a body.
- Faces that are square to the timber but for the rounding of the file (0.02 mm) are made square, and skins thinner than
  that between a notch and a side of the timber are left out. In the two files with rafters and studs a volume changes by
  up to 58 mm3 (1.3e-5) for 6 timbers, and by less than 1e-6 for all others.
- Length and section of a body are those of the database if the solid stays inside that timber (0.1 mm), otherwise the box
  around the solid. Equal solids (0.001 mm) are kept once.
- Name, group, subgroup, comment and material by name; the density of the material goes into the drawing and wins over our
  own table. Article, assembly number, profile, user attributes and the other titled values become attributes.
- `production_number` becomes the number for production, `part_number` the one for orders, as long as the drawing has none.
- The parts of a wall are those that name it (relations 2 and 4). If none does, they are those with its group and subgroup.
  The assembly gets the name of the wall, its group and subgroup, and its production number.
- Hidden and internal elements come in hidden. If all are hidden, all are shown but the envelopes, openings and auxiliary
  solids. These stay visible where nothing else would be, and an envelope whose parts are all hidden in the file stays as
  the file has it: it covers nothing. Saved as `.frato`, the drawing keeps what is hidden.
- The remark after opening has at most three sentences: what came in, what is hidden and how to show it, what is missing or
  not sure (the three that matter most). All the rest, with reasons and names, stands in `Outcome::details`, which the
  window shows among its messages only.
- The lengthening of both ends together becomes the oversize in length of the part.
- A catalogue (`.3dc`) comes in the same way, but without its numbers. `at` of `file.import_cadwork` is the place for the
  origin of the file.
- Left out and counted in a note: lines, surfaces, letters, joints of end types by name, auxiliary points, lines and nodes, dimensions, and things of an unknown kind without a body. Left out without a
  word: scenes, texts, storeys as things of their own, the boxes of sheets and the cutters of profiled ends.
- The storey of an element (relation 21) is its attribute `storey`.
- Not used yet: scenes, containers, colours, the names, norms and strengths of fasteners.

**Connector axes** (`cadwork/axes.rs`). The parts are found by position: those in which the axis runs through at least 1 mm
of wood between its ends, in its order, without auxiliary parts and without those joined to the axis, unless there are no
others. Then the first of these that fits is taken:

1. A screw whose first holes are equal and which has no nut, or a bolt or a threaded rod with equal holes and its nuts and
   washers outside: a fastener with the length, the holes, washers and countersinks of the file. If parts are drilled at
   all, there must be as many holes as parts. A screw that starts inside the first part is countersunk by that much.
   `BOLT_DIAMETER` is the core of some screws; the size after `Ø` or `M` in the name counts if it is up to twice as large.
2. Bores for each hole and counterbore. They go through the whole part, but end where the axis ends. They do the same at
   its start if the face is further away than the axis is long, because no bolt could be put in from there. The nut between
   two parts, as anchors have it, is lost and so is the anchor in the list of hardware.
3. If there are three holes and more parts, the parts between the first and the last all get the hole in the middle, without
   its counterbore. These are counted and the user is asked to check them (21 axes in 2 files, see section 3: the strip beside
   the mortar).

An axis that crosses nothing, or whose holes do not go with its parts, is counted and left out. Of the 60 axes in 2 files 26
become fasteners, 25 leave their holes, 9 cross nothing; the 21 in O3 cross nothing.
