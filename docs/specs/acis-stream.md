# ACIS streams in cadwork 3D files

What `crates/frato-io-acis` reads. A cadwork 3D file keeps the solids of all its elements in one
binary ACIS stream (SAB). How the file holds the stream and its database is in
[cadwork-file.md](cadwork-file.md).

Marks: *published* (in public descriptions of SAT and SAB, or in the Apache-2.0 sources of
`cadmpeg-asm`), *observed n/6* (seen in that many of the first six sample files, written between 2014
and 2026), *observed n/110* (in that many of 110 more files, most of them catalogues, read later). What
is marked 6/6 holds for the later files too. All integers are little endian.

There are three forms. They differ only in how names are written and whether there are segments:

| Version of the stream | Segments | Number of a name | Files |
|---|---|---|---|
| 2000, 2200 | no | none, every name is written out | 32, 2 |
| 2500 | yes | decimal digits: `body%1`, later `%1` | 1 |
| 2700, 3200, 3400 | yes, but 10 files of version 2700 with a single body have none | 32-bit integer behind the `%` | 66, 3, 12 |

## Header

| Field | Form | Mark |
|---|---|---|
| Magic | `ACIS BinaryFile`, 15 bytes. 32-bit integers follow; a form with 64-bit integers exists and is not read | published |
| Version, records, bodies, flags | four bare 32-bit integers. The number of bodies is right. The number of records is right in one file, up to 21 % too large in the others and 0 without segments; the flags are 2, there 0 | observed 6/6 |
| Product, ACIS version, date | three texts; the product is `cadwork` | observed 6/6 |
| Scale, distance tolerance, angle tolerance | three reals. The scale means millimetres per unit | published |
| | cadwork writes a scale of 1, but **the coordinates are metres**: storey heights near 2.6, radii of round parts from 0.004, the tolerance 1e-6 | observed 6/6 |
| Key | `true` and a text of 52 to 77 characters; not there where names have no numbers | observed 5/6, 77/110 |

## Tokens

A tag byte, then the value (published; all but 2, 3, 5, 8, 9, 18, 22 and 23 observed).

| Tag | Value | Tag | Value |
|---|---|---|---|
| 2, 3, 4, 23 | integer of 1, 2, 4, 8 bytes | 12 | number of a record, -1 for none |
| 5, 6 | real of 4, 8 bytes | 13, 14 | last part, earlier part of a name; 1 byte length |
| 7, 8, 9 and 18 | text with a length of 1, 2, 4 bytes | 15, 16 | opens, closes a group |
| 10, 11 | true, false | 17 | ends a record |
| 21 | choice from a list, 4 bytes | 19, 20 | place, direction: 3 reals |
| 22 | place on a surface: 2 reals | | |

## Segments and names (observed 5/6, 67/110)

- Behind the key stands the number of segments, then the segments, then the bare name
  `End-of-ACIS-data`. One segment is one body.
- A segment starts with its number from 0, its length in bytes and `true`. The length counts from the
  first record to the next segment, exactly.
- Records are numbered from 0 **within their segment**. Record 0 is the body.
- Names are written once: the text, `%` and a number. After that the text is empty and only `%` and the
  number stand there. Every segment starts again with 1. Names of attributes stored as texts share the
  numbers, always in digits. Four bytes that all look like digits would be a number above 800 million, so
  the reader needs no version to tell the two ways apart.
- A group `{ ref n }` stands for a group written out elsewhere. `n` counts the groups that are written
  out from 0 **over the whole stream**, not the segment. One such reference in each of four files; the
  curve found this way ends exactly at the vertices of its edge. In 2/110 they stand only in `pcurve`,
  which is not used.
- Without segments (observed 1/6, 43/110) the records follow the header or the key at once, numbered
  through. The `body` records of all bodies come first.

## Records

A record name goes from the special to the general: `plane-surface`, `cwkdbid-cwkbase-attrib`. Each
record begins with its attributes, one or two integers and its history. Attributes have the next
attribute, the one before and the owner instead of the history. A
`transform` has one integer and no history. Then follow (observed 6/6, `wire` 4/6 and 7/110):

| Record | Fields used, in order |
|---|---|
| `body` | integer, first lump, wire, transform |
| `lump` | next, shell |
| `shell` | next, subshell, first face, wire |
| `face` | next, first loop, shell, subshell, surface, reversed, two-sided |
| `loop` | next, first coedge |
| `coedge` | next, previous, partner, edge, reversed |
| `edge` | start vertex, start parameter, end vertex, end parameter, coedge, curve, reversed |
| `vertex` | edge, point |
| `wire` | next, first coedge |

- A loop has the face on its left, seen against the direction the face looks.
- A reversed edge or curve counts its parameter backwards: `t` on the edge is `-t` on the curve.
- An edge with start 1 and end 0 states no range; its vertices lie on the curve (observed 1/6).
- An edge without a curve is a point, as at the tip of a cone (published). A body with only a `wire` of
  one such edge is a single point (observed 1/6, two bodies).
- A `tvertex-vertex` is a vertex with a tolerance of its own behind the point (observed 1/6, one vertex,
  3 thousandths of a millimetre beside its curve, and 2/110). A `tedge-edge` has the fields of `edge` and
  its tolerance last, a `tcoedge-coedge` those of `coedge` and some more (observed 2/110). They stand
  where a curve only comes near its surfaces: the edges between the flats and the chamfer of a nut are
  circular arcs, 0.018 mm beside the cone. The tolerances are not used, the kernel measures them.
- A solid with a hollow has a second shell (observed in 30 bodies of 2/110).
- A body with one-sided faces is a solid. With two-sided faces it is a surface: texts and areas. A body
  with only a `wire` is an axis.
- A `transform` has three rows for the axes, a movement, a scale and three flags. The form is observed
  1/6, 15 bodies, but all of them stay where they are. That a point is first turned and enlarged and then
  moved is published. A mirroring one is refused.
- A closed circle starts at any angle, also where the next one round the same axis starts elsewhere. Two
  turned parts on one axis can be 2.5e-7 mm beside each other, and planes be given by a point 12 m from
  their part (observed in 4 of the later files). For the kernel see `rims_in_line` and `combined` in
  `frato-kernel`.
- 6 to 19 bodies in five of the files are cubes of exactly 10 m. They belong to scenes, not to
  timber; the database tells which ([cadwork-file.md](cadwork-file.md)).

| Geometry | Fields | Mark |
|---|---|---|
| `straight-curve` | point, direction. The parameter counts lengths of the direction. Version 3400: unit direction and its length behind it | observed 6/6, 1/6 |
| `ellipse-curve` | centre, normal, long half axis, ratio | observed 4/6, 10/110 |
| `intcurve-curve` | reversed, group with a spline. `exactcur`, always of degree 2 | observed 4/6 |
| | `surfintcur`, where two surfaces meet: a spline of degree 3, how far it is off, then both surfaces. Only the spline is read; it lies closer than stated, 0.002 instead of 0.1 mm | observed 1/110 |
| `pcurve` | the outline of a face in the coordinates of its surface; not read, the kernel makes its own | observed 15/110 |
| `plane-surface` | point, normal, U direction | observed 6/6 |
| `cone-surface` | centre, axis, radius as a vector, ratio, range, sine, cosine. Sine 0 is a cylinder. The radius grows along the axis by sine / cosine; with a negative cosine the normal points to the axis | observed 4/6, 10/110 |
| `sphere-surface` | centre, radius, equator, pole; a negative radius turns the normal inwards | published |
| `torus-surface` | centre, axis, two radii, start; a negative small radius turns the normal inwards | published, observed 2/110 |
| `spline-surface` | reversed, group `exactsur` with a spline surface | published |

A range is two ends, each `false` for open or `true` and a real. A spline is `nubs`, or `nurbs` with
weights: degree, form, number of knots, each knot with how often it counts, then the points. The first
and last knot count once less than usual. For a surface: both degrees, optionally a name, four choices,
two numbers of knots, both knot lists, points with U running fastest (published).

## Attributes

| Attribute | Fields | Mark |
|---|---|---|
| `rgb_color-st-attrib` | integer, then red, green, blue from 0 to 1; one per body | observed 6/6 |
| `cwkdbid-cwkbase-attrib` | an integer that is the same everywhere, a number unique in the file, 0; one per body | observed 6/6 |
| | the number is the `ID` of the element in the file's database | observed 5/6, the sixth database is not readable yet |
| `cwketype_bridge`, `cwkfac`, `cwklump`, `cwk_generic_int`, `integer_attrib`, `string_attrib`, `real_attrib`, `vertedge`, `group_ptr` and the record `collection` | not used | observed |

## Checked against the database

The database holds a volume and a centre of gravity for most parts. In the first six files all 1,506
solids with such a volume agree with it to 0.01 %, and their centres to 0.1 mm. The other 43 are scenes.

The 110 later files hold 1,041 solids. All are exact and can be cut.

- 338 have a volume in the database. 298 agree to 0.01 %. The other 40 are one kind of nut; the database
  says 0.1 % less than a calculation by hand, with which ours agrees to 0.01 %.
- Of these 338, the centres of 296 agree to 0.1 mm. The other 42 are parts of catalogues whose stored
  centre lies some 20 m from the part.
- 443 are scenes, exactly 10 m each way.
- 260 are parts without a volume. 258 are as large as their length and section in the database, and the
  143 plain boxes among them fill it. For two, twins, the database gives other sizes; another file has the
  same shape with a volume that agrees.

The other bodies there are 83 surfaces, 202 lines and 46 points, all of which the database calls so. In
the preview pictures of four files they are lettering, axes of fasteners and nodes.

## Limits and damage

512 MB, 100,000 bodies. Records are read at most 16 times over in all, no part of the topology twice.
A damaged segment is left at its end, or at the next record 0 if its length is wrong, and its body gets
a note. After damage, `{ ref n }` into later segments is not followed, because the count is off.

Not read: the text form SAT, streams of 64-bit integers, elliptical cylinders and cones, surfaces given
by a rule (blends, sweeps), subshells. Such faces are left out with a note.
