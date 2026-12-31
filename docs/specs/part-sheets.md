# Single-part sheets

What `frato-drawing` puts on the sheet of one part, so that a carpenter can cut from it. The contents follow
general drafting practice and the needs of a hand-cut part. No sheet, template or title block of another product
was looked at; the design is our own. What the session has to supply is described in the crate's documentation.

## Sheet

- A4 (the usual one) to A0, landscape or upright, frame 10 mm from the edge, or 20 mm at the edge that gets the holes of a folder (`plans.md`, "Direction").
  By itself a sheet is only upright if the part gets a larger scale by that and is whole on it: a long timber stays landscape. Typeface IBM Plex Sans, figures 2.2 mm high.
- Lines: visible edges 0.45 mm, hidden edges 0.22 mm dashed, centre lines 0.13 mm dash-dotted, dimensions 0.13 mm.
- German or English. Lengths in millimetres and angles in degrees with at most one decimal and no trailing zeros;
  the volume in cubic metres with at most four, below 0.001 with six. The decimal sign follows the language.
- The strip below holds the views of the ends, a small picture of the part (not to scale) and the title block:
  part number, name, quantity, material, section, length, group, volume and weight of one part, remark with
  what is wrong with its joints (a birdsmouth deeper than allowed; hints such as a countersink are left out),
  project, file, date, scale and the state of the part. A sheet for several equal parts has the remarks of all of them:
  one that all share stands once, any other with the numbers of its parts. What is wrong stands before the remarks, and "…" says that some of
  them had no room. What else it can say, and how it is arranged, is in
  "Title block" below.

- One sheet for each number. With `only_worked` a part has none if it is only cut to length at right angles, which a part list says as well:
  the volume of the finished part is that of its whole finished section times its length, or of the rectangle around a panel, to within a ten millionth
  and 1 mm³. A part with a joint that is more than a square end cut, with a remark of its own or on its joints, one that any of its equals has included, with places to be marked or with a number that other parts carry too keeps its sheet, and
  so does whatever cannot be told apart from a worked part. The answer says how many sheets are left out, of how many parts; if none is left
  the command is refused.

## Views

- A beam shows its four long sides one below the other: 1 front, 2 top, 3 back, 4 underside. The left end is on the
  left in all of them, as when the beam is rolled over on the trestles. The front is the side at local Y = 0, the top
  the one with the largest Z.
- An end is shown if it is not cut square or if something else than its outline is to be seen. It carries the
  numbers of the sides, and may have a scale of its own if its dimensions find no room at that of the sides; it then stands beside its name.
- A panel shows its face and one edge; the reverse only if something has to be done from there.
- Hidden edges come from the visibility on the exact cut body. An edge that lies behind a visible one is not drawn.

## Scale and break lines

- 1:1, 1:2, 1:5, 1:10, 1:20, 1:25, 1:50; for exceptional sizes also 1:100 and 1:200. The largest at which all views and
  their dimensions fit is taken.
- Where nothing happens over a long stretch the views may be broken, all at the same places. The numbers stay true,
  and the title block says "shortened".
- If all four sides with all dimensions do not fit, a side that would repeat the dimensions of the opposite one is
  drawn without them and says "as 1", if that allows a larger scale.
- If the dimensions are higher than the sheet at every scale, as with a hip rafter notched in many places on A4, each chain gets one row of upright numbers
  instead of two; if that is not enough, each side has one chain only, below it. What finds no room there is counted on the sheet, as always.

## Dimensions

- Overall length, width and height, once each. The length is that of the finished part (`lists.md`): the sheet begins
  and ends with the wood that is there. What was drawn longer and cut off square is not shown.
- Running dimensions from the left end for every place where something begins or ends on that side, above or below the
  view, whichever is nearer. The start is a small circle, every place a tick. Nothing is measured from the right.
- Curves that are cut in straight strokes, as at a slotted hole or a round tenon, are dimensioned where they begin and end and where they go
  furthest to a side, not at every stroke.
- Curves that are cut in straight strokes, as at a slotted hole, a round tenon, a profiled head or an edge profile, are
  dimensioned where they begin and end and where they go furthest to a side, not at every stroke.
- Positions across a side as running dimensions that always start at the same edge of the wood: at the underside in
  front and back, at the front in top and underside. Those of a cut at an end stand in the view of the end, and on
  the side as well if the end does not show them all, such as both ledges of a hook, and those of a recess that has wood on
  both sides, beside its depth. The depth of a recess is a note in it or beside it.
- A mortise that is closed all round, with a level ground and an end across its long side that is not square to the face, says how it slants, read from
  the exact cut: "50 deep, ends 45° and 90°, 77.3 long at the bottom" ([tenon-end.md](tenon-end.md), section 4). Without room for that it has the depth only.
- Four or more equal recesses at equal distances, such as the housings in the string of a stair, are dimensioned once: the
  first with all its places, the others only where they begin, with a note such as "14× every 300". That goes for
  recesses with three or more places along the part; a mortise has two and is dimensioned each time.
- End cuts: the angle between the cut and the long edge as it is drawn on that side, which is what a bevel is set to. Only a cut that leaves a
  face on the wood has one: a plane that touches it along an edge, because another cut takes more, is not on the sheet at all.
- The slanting shoulder beside a tenon has the same angle, at the long edge where it begins. So has any slanting face beyond which
  the wood is gone up to the end of the part; a notch with wood behind it has none.
- A mortise whose ground is not level with the side it is cut from has, behind its greatest depth, the angle of each slanting
  face of the ground to that side, such as "max. 53 deep, bottom left 45°, right 45°". Without room for that, or with more than two such
  faces, it has the least and the greatest depth: "0 to 53 deep". A curved ground, as that of a rounded tenon that
  leans, has the greatest depth only.
- The depth is that of this mortise alone, also where another one has taken its ground away. If it cannot be told, the
  sheet says so instead of a depth.
- A notch that is deeper inside than at both sides, such as that of a hip rafter over the corner of two plates: the side has the depth there, for
  marking out, and the front has a note at the deepest place with the greatest depth and the wood left between it and the opposite side or its bevel.
- Holes: position of the centre, and a note with number, diameter and depth, or "through". A hole through the part is
  marked on both sides. The depth runs along the axis from the surface of the blank.
- Named points: a cross with its name and position.

A body that another program made has the views and the overall sizes of the box around it. Its round holes are looked for as when an IFC file is
read and drawn and labelled like any other. If it has at most 40 flat faces besides, the places where they meet are dimensioned too. Eight or
more flat faces in a row that meet at less than 30° are the strips of something round: the lines between them are not drawn. Then, and with
more than 40 faces, the remark says that the sheet cannot show every size.

Every number comes from the blank and the cuts, by intersecting their planes. The mesh only tells which corners
exist and what is visible, so its accuracy never shows in a number.

## Room

No text may touch another. Running numbers are spread, then set in two rows, then turned upright. Notes are moved
beside the part with a leader. What still finds no room is left out, counted and noted on the sheet: "n dimensions
without room, use a larger sheet".

## Title block

This section holds for the plans (`plans.md`, `ground-plan.md`) too. The arrangement is our own; what a title block has
to say follows general drafting practice (ISO 7200 names the usual fields).

### What it can say

- About the sheet itself: number, name, quantity, material, section or size, length, group, volume, weight, remark, what the
  dimensions mean, paper, file, date, scale, state. Each kind of sheet has those that make sense for it.
- About the project, kept in the drawing (`project.data`): name, number, client, building site, parcel, author of the design, drawn by, checked by, a
  remark, and up to six lines of one's own with a heading and a text each. `project.change` adds a change: an index, a
  date and one line of what changed. Without an index it is the next one after the newest: A, B … Z, AA, or
  1, 2, 3, or 01, 02, whichever was begun with. An index that is there already is corrected. All of this can be undone,
  and belongs to nobody but the drawing. It counts for the print mark and `sheet.check`; the firm profile does not.
- About the firm, kept in the profile (`sheet.firm`, `sheet.logo`): name, up to four lines of address, a logo. It is put into
  a sheet when that is written. A drawing that is handed on does not contain it, a sheet does.

A field about the project, the changes or the firm that has nothing to say is left out, and the others in its row share
the width. A row without fields is left out. A field about the sheet itself stays although it is empty, with its heading, so
that somebody can write into it by hand. So a drawing without any of this gives the same sheets as before there was any.

### Arrangement

A title block is data, `TitleForm`: a width from 90 to 190 mm, and 1 to 20 rows. A row has a height from 6 to 30 mm (at least 9
with large letters), 1 to 8 fields with their shares of the width, and says whether its letters are large and whether it may
stand beside. All rows but the table of changes, which may stand there once, are together at most 100 mm high. A field may have up to three others below it in the
same row; they share its height, an address and a logo with twice the part of the others, and each needs at least 6 mm (9 with large letters).
A title block of one's own has three of these forms, for the sheets of parts, for plans and for the plans of a building permit, and a name.

- The block stands in the lower right corner. Rows that may stand beside form a second column left of the others if the
  paper has room for two widths and 110 mm more, which is from A3 on, punched or not. On A4 they are stacked in the order of the form.
- The strip it stands in is at least 46 mm high, because the views of the ends need that. A higher block takes room from the
  views only over its own width where the part list or the ends do not need it.
- The table of changes has a row to itself, as high as it needs: headings and the five newest changes, the newest on top. How
  many older ones there are stands in the heading.
- A field has its share of the width, but never less than its heading and its longest word need in letters of 1.4 mm (as far as
  that is no more than an equal part of the row). The others then share the rest.
- The drawing comes before the block. A sheet is laid out first as if nobody had said anything about project, firm and changes.
  That gives its scale and what it shows. With all of that filled in, the block gives way step by step until the sheet keeps
  every dimension, every line of the part list and every side it shows without, and is at most one step of scale smaller. The
  numbers of the four sides in the views of the ends, and the numbers that a plan has only where there is room, do not count:
  the long views and the part list have them. If two columns leave too little width for that, the block stands in one, whole at first,
  and gives way from there. If the smallest
  block does not reach that, the scale goes further down: a sheet is never lost to its block. Rows without a word in them go
  first; then the older changes, one by one, down to the newest; then whole rows, the least important first: lines of one's own,
  the remark on the project, who drew and checked, the project's number, client and site, the firm, the index and the newest
  change, paper, file and what the dimensions mean, group, volume, weight and state, the remark. A row with the number, name,
  quantity, material, section, length, project, scale or date always stays. A message names the sheets on which something went.
  If not even that makes room and the block is the reason, the message says so.

### The foot of a plan for a building permit

What such a plan has to name is said by the building document rules of the Länder, which are public law: the project, client, site, content, scale and
date, the author of the design, and the signatures. The form is our own.

- **Fields** besides those above: content of the plan, parcel, author of the design, and an empty field each for the signature of the client and of the
  author. The number of the sheet comes with "3 of 8" if the plan says of how many it is one. Fields that only make sense in the workshop (name of
  the part, quantity, size, group, weight, remark, dimensions, state) are neither offered nor taken. One field that stays when it is empty has to be there,
  so that the block cannot go away as a whole. The number is headed "Blatt-Nr." on every such plan.
- **Nothing is filled in by itself** but what the sheet knows (content, scale, number) and the date: that of the newest change of the drawing
  if there is one, else that of the output. The project is what somebody entered; the name of the file does not stand in for it here.
- Project, client, site, parcel, author, content, number, scale, date and signatures stay with their heading when they are empty, to be written by hand,
  and never give way to the drawing. Firm, logo, changes and all else are left out when empty.
- **Letters**: headings 2 mm, values 2.8 mm, large ones 4.2 mm. What is too long gets smaller down to 1.8 mm, then breaks, first between words, and ends
  with "…" if it still has no room. Lines leave what room they do not need below them, so that no tail touches the line of the field. So each field needs 8 mm of height, 10 mm with large letters.
- A block is never wider than the frame: a form of 190 mm would be 180 mm wide on an upright A4 with holes. The strip has no least height, because there
  are no ends of a part.
- **Two title blocks come with the program.** "Mitgeliefert": project, content and number large on top; below site over parcel, client over author, scale
  over date; at the bottom logo, firm over address, and the two signatures; the changes above all of it. "Mitgelieferter Streifen": one low row, logo and
  firm over address on the left, project over content over site in the middle, scale over date at the right. It differs from the first only in this form.
  A block of one's own that had one of these names before is kept as "… (eigen)" or "… (own)", with a number if that is taken, and stays on the sheets.
- The plan passes on what only it knows as `PermitSheet` (content, number, which of how many) in `PlanInput::permit`; a plan with it gets this form. With
  `sheet.setup plans=permit` all other plans get it too, with their name as content.

`project.data` keeps parcel and author, and `north`: the degrees clockwise from the top of a plan (the Y axis) to the north, for the names of elevations
and the arrow on a ground plan. It is no field of the block.

### Texts and logo

A text stands on one line in its usual size. If it is too long it is wrapped, in the largest size at which all its lines fit
into the field, down to that of the headings (1.4 mm); only a text that does not fit then is cut, with "…" at its end. Words
break at spaces and hyphens, and a longer word anywhere. Large fields go through 4.2, 3.4 and 2.8 mm first.

A logo is fitted into its field with its proportions, and is not drawn coarser than 72 dots per inch, so a tiny one stays small. It is read
from PNG, JPEG or SVG of at most 10 MiB and kept as a PNG of our own of at most 1200 pixels, `logo.png` in the profile. Bytes of
the given file never get into a sheet. Refused, each with its reason: another kind of file, a damaged one, more than 20 000 pixels on a side, a
side more than 40 times the other, nothing visible.

An SVG goes through a list of what is allowed before anything draws it: paths and simple shapes in groups, plain fills and lines, opacity,
linear and radial gradients, and a style sheet with plain selectors, as drawing programs write it. All else is
refused with its reason: scripts, links to anything outside of the file, text (turn it into paths), pictures, markers, patterns,
masks, clips, filters, uses, dashes, blending and entities. A small file can make these cost minutes. For the same reason there are limits: 4 MiB,
5000 elements, 60 levels, 200 000 letters and numbers in the outlines, and, counted on what is to be drawn, 30 000 pieces of outline and
200 times the area of the picture, where gradients, see-through areas and long outlines count for more, as measured (`logo.rs`).

### Own title blocks

`sheet.title` makes or changes one, or begins a new one from another (`from`). A name that is taken is then refused, unless
`replace` says that the old one is to go; the same holds for `new_name`. It is written in the words that a line of `commands.md` explains, and the dialog "Blätter und Schriftfeld"
does it with a picture that shows the block as it will be printed: a chosen field goes by click to the left or right, to the row above or below, below its left
neighbour, or off. A field that goes below another brings its share of the width along, and takes half of the whole when it leaves again. The foot for a
building permit can be replaced by a delivered one at any time; the label says so when changes would be lost. `sheet.setup` says which one the sheets get. They lie in the
profile, at most 50. `file.export_titles` and `file.import_titles` write them to a file and read it: JSON with the version
`fratocad_title_blocks` and the array `title_blocks`, at most 1 MiB. The file holds neither firm nor logo. A block of the file that cannot
be drawn refuses the whole file, and so does another version; another block of the same name comes in with a number behind it, and
one that is here already, also under such a number, does not come in again. A field that a
newer version knows and this one does not is kept and not drawn. A block from before there was a form for building permits gets the delivered one. What agents may change is the drawing: firm, logo and
title blocks are refused to them like everything that is kept for all drawings, with a window and without. The sheets they make
carry the firm like all others, but no command answers with its name or address.

A drawing that begins with a template (`settings.md`) takes over who draws, designs and checks, the remark and the headings of the lines
of one's own, but not the name, number, client, site, parcel, north and changes, nor the texts of those lines: they belong to another project.

There is no free drawing of frames and lines, and title blocks of other programs are not read.

## Files

- PDF: any number of sheets in one file, lines and text as such, only the used glyphs embedded. The document says title and author (the
  one who drew it, or the firm). A logo is there once, with its transparency.
- SVG: one sheet, in millimetres. The typeface is named, not embedded; the width of each text is fixed, so that
  another typeface does not run into its neighbours. A logo is a PNG inside the file.
- DXF: release 12, `$INSUNITS` 4 for millimetres, one sheet in model space, paper millimetres times the scale, so that one unit is one millimetre of
  the part except across break lines and in end views with their own scale. Layers `VISIBLE`, `HIDDEN`, `CENTRE`,
  `DIMENSION`, `FRAME`, `ARROWS`, `TEXT`. Dimensions are lines and texts, not dimension objects.
  A logo is a frame with the name of the firm in it.
  Texts are bytes of Windows-1252, which the header names (`$DWGCODEPAGE`); `\U+XXXX` stands only for what is not in it,
  and for a text whose bytes would pass for UTF-8.

## State of the part

The title block carries twelve hexadecimal digits, a hash of everything the sheet shows about the part: names,
quantity, blank, features, volume and weight. It depends neither on the order of the cuts nor on the mesh. A
sheet whose value differs from that of the present part is out of date.

## Two steps

The drawing crate draws a sheet in two steps. `SeenPart::new` looks at the part from all sides; that is most of the work, and
it stays the same however the sheet is arranged. `SeenPart::sheet` then draws the sheet as it comes by itself, the same as
`part_sheet`, and `SeenPart::arranged` draws it with a `PartArrangement` and with changes by hand. Every sheet says in
`Sheet::part` how it stands. Drawn again with that, it comes out the same.

An arrangement holds the scale, the height of the title block, the lower left corner of every view, whether a side only points to the
opposite one, in how many rows the lengths stand, the size of the small picture and the breaks. All of that stays as it is whatever
becomes of the part:

- A break is a stretch of the timber, from where to where, measured on its axis from its own origin and not from where the finished part begins
  (`PartRow::begins`). It stays over the same wood as long as the picture keeps its width by that. A shortened part is as wide as the paper allows,
  and stays so: if its length or a cut in a break would change that by more than 0.5 mm on the paper, the breaks are worked out anew at the same
  scale, as for a new sheet, and only what is left out grows. If it fits whole at this scale there is no break any more. A part that was whole
  gets breaks only when it is longer than the paper allows. The arrangement keeps the breaks it had, so that they are back when the timber is.
- A dimension of one's own can measure beyond the present end of the timber, when that got shorter and a point keeps its distance from the other end.
  Then the timber is drawn as much shorter as that takes on the paper, so that the dimension stays on it. If the timber cannot be shortened that far, it is
  drawn as wide as without the dimension, which runs over the edge.
- Only if the timber cannot be shortened that far at this scale it is drawn as short as it goes, runs over the edge and is told. A break that has something cut in it then keeps
  away from it by as much as a new one would, becomes two, or goes. `Sheet::opened` names those that gave way to a cut, `Sheet::passed` those that
  gave way only because the timber ends there or before now. The part gets longer on the paper
  by that. The arrangement keeps the whole break, so that it closes again when the cut has moved on.
- A side that points to the opposite one shows its dimensions as soon as the two differ or the opposite one is not on the sheet.
- A view for which there is no place, such as that of an end that was square before, is not drawn. `Sheet::unplaced` names it, and it counts among
  what found no room, which the sheet says.
- What reaches over the frame, into the title block or into another view is drawn and told, as on a plan (`Sheet::clashes`).
- The title block takes no more height than it had, unless the sides leave it more. It gives way as on every sheet.

## Keys

Everything on a sheet of a part is a thing with a key, as on a plan (`drawings.md`, "Changes by hand"). A change by hand finds its thing by
that key on the next drawing. Keys never say how far something is from the end, how many there are before it or what number the part
has.

The views are `side-1` to `side-4` (front, top, back, underside), `end-start` and `end-end`, for a panel `face`, `reverse`,
`edge` and `far-edge`, and the small `picture`. Before a view come only `sheet/frame`, `sheet/title` and `sheet/remarks`. In a view
stand:

| Key | What |
| --- | --- |
| `part`, `name`, `sides` | the edges, the name, the numbers of the sides around an end |
| `chain/above`, `/below`, `/left`, `/right` | a dimension line; in it one key for each value |
| `overall/width`, `overall/height` | the full length and the full height |
| `heights/…` | the heights beside a recess or a row of holes; in it one key for each value |
| `slope/…` | the angle of a cut |
| `note/…`, `note/deepest/…`, `bore/…` | the note on a recess, how deep it is within, the label of holes |

What stands for the dots, and for each value of a line, is what makes it:

- `j3` is a cut of joint 3 on this part. If the joint makes the same cut for each of several timbers, the key names the timber it is
  made for: `j3-e12` is the notch for element 12. If it makes several cuts of different kinds, `j3c2` is the second kind, as the
  wood on the other side of a tenon; `j3-e12c2` is both. The kind is fixed by the way the joint is made. The holes of bolts and screws
  have the numbers that they have on [plans](drawings.md): `j3c5` is the hole of the second bolt of the joint. It is counted also when the
  cut is left out, because the tenon is flush there or the cut would take nothing. So a cut never gets the key of another one that is gone.
- `j3/to-end` is the face of that cut that looks to the end of the timber, see "The faces of a cut" below. `j3/to-end.to-start` is the edge between two
  faces. A cut that is a single plane, such as a slanting end, has only one face and no word: `j3`. With `.1` behind it, as in `j3.1` and `j3c5.1`, the
  place is a hole.
- `j3+j7/to-end` is where two joints meet, the lower number first.
- `/top`, `/under`, `/front`, `/back` after it say at which other face of the timber the place lies, for a cut that slants across. `/in` says
  that it lies within the wood and not on the side that is seen.
- `start`, `end` and the names of the four faces are the ends of the part. Where a joint makes the end, its
  key is the main one and the name of the end is the last further key.
- `o2` is the second edge of the outline of a panel as it was drawn. A rebate moves a piece of an edge outwards. What it moved has the key
  of the joint, `j5c2`, and so have the short edges that lead there, `j5c3` before and `j5c4` behind it. What is left of the drawn edge
  keeps its number on both sides, and all other edges keep theirs.
- `point-…` is a place that is marked, with its text.
- `p350` is a place 350 mm from the low end of the view that nothing in the drawing makes, such as a hole in a body of another program.
  Such a key does not stay when the place moves.

A place that several things make has their keys as further ones, at most sixteen. The first in this order is the main one: a face of one joint at the
surface, one within the wood, two joints, the same place of another recess of the row, the end.

Equal recesses that are dimensioned once, their note, and the label of equal holes are one thing that knows all its joints. A
change belongs to every such thing that holds any of them, as with rows of fasteners on a plan. That is so too when a row is no longer one:
if only three of four recesses are left, each has a note and heights of its own, and all of them are hidden or moved as the one was.

Things that still have one key, such as two marks with the same text, are `…~1of2` and `…~2of2`. The order is that of the places on the timber that they
measure or belong to, in millimetres: to the right in the view and then up. Neither the scale nor where a text found room counts. Two that lie at one place, to
a hundredth of a millimetre, are both `…~1-2of2`, and a change belongs to both. If one of them goes, the other one is
called something else, and the changes of both sleep instead of going to the wrong one. The sign `~` stands for nothing else; in the text of a mark it
becomes `_`. It is the same on plans.

### The faces of a cut

A face of a cut is called by the way that the wood looks there, in the frame of the timber that is cut. It is never counted in the body that is taken away: that body
is built from the joint and the other timber, and its first face becomes another one when a notch gets deeper or the other timber is turned.

| Word | The face looks |
| --- | --- |
| `to-start`, `to-end` | to an end of the timber, as soon as it leans that way by more than a thousandth |
| `to-front`, `to-back`, `to-under`, `to-top` | to a long side, if it lies along the timber; for a panel `to-low`, `to-high`, `to-reverse`, `to-face` |
| `to-front-top` | between two sides, along the timber |
| `to-end-under`, `to-end-straight` | to the end and down, and straight to the end: only if several flat faces of the cut look to that end |
| `to-end-under-1of2` | the same as another face; the one that looks most along the timber first, and of parallel ones the first along the timber, or else across it |
| `to-end-under-round` | a piece of a round face |

A notch from 900 to 1050 has `to-end` at 900, `to-start` at 1050, and its ground is `to-under` or `to-top`. A face counts only if it reaches into the uncut timber. When one of
several faces that look the same way goes or comes, the words of the others change, and what was done by hand at them sleeps: it does not go to a neighbour.

*Limit:* `…-1of2` rests on an order. A hooked splice, a hooked scarf, a notch around a steel beam and a notch drawn with several slanting sides make such faces. The order goes by the
slopes of the faces, and by the distance only for parallel ones, so it does not depend on the size of the timber. If one of them goes, the changes at all of them sleep. If another
such face comes then, at once or later, or if a notch is drawn anew so that the slopes of two faces change places, the change goes to the one that has its place in the order.

The faces of bodies from other programs are called in the same way. A cut that turns from a body into a single plane, or back, has other keys.

### A timber that is turned

`start` and `end`, the four sides and the words above go by the frame of the timber. If that is turned round while a cut stays where it is in the building, the face that looked to the start looks
to the end. So when a timber is turned end for end or about its axis, is mirrored where it stands or gets other axes, the changes by hand on its sheet get the new names of
their faces in the same step of undo (`frato_drawing::Renamed`). For each cut it is looked which of its faces are there again: at the same place in the building, along with the timber, or in
the mirror. A turn of less than about 45 degrees keeps the names of cuts still there. If a cut disappears during a turn, a change at a lost face sleeps
under a word with `was-` before it. The sheet says to set the change again: even if the cut returns, the same name may now mean the opposite face.
Undo restores the old change. For instance, four turns of 45 degrees can lose a lap when the timbers are parallel halfway through, unlike one turn of 180 degrees.

The views stay what they are: `side-1` is the front of the timber, whichever way that looks now. `start` and `end` as the ends of the part change sides.

## A sheet that is kept

`drawing.new parts=…` makes a plan of the sheet of each kind of equal parts, and `drawing.keep` takes the sheets of a part number that `sheet.part`
printed, in the language they were printed in. If the file was opened again since, nobody knows that language any more: the plan takes the one of the program, and the answer says so. The plan is the printed sheet to the last line. In the window the properties of a chosen part have a button for it. If the sheet is kept already, the answer names the plan.

- **It belongs to one element** (`recipe.scope`: `{"by": "part", "of": 7}`) and to those equal to it at the moment, never to a number. If one of them stops
  being equal, the sheet stays with its element, quantity and number follow, and the plan names the ones that left. `part.equals` holds the ids of those for which it was when somebody last worked
  on it.
- If its element goes, it goes on with the smallest id of the equal ones, in the same step of undo, and the answer names that. Points that hang on the part
  hang at the same places of the other one. If none is left it waits as a plan does.
- **All at once.** `drawing.new parts=[]` means every production part. `drawing.keep` without `plan` takes the sheets of all part numbers that were printed, if nothing else was printed;
  `plan=parts` (`teile`) says so beside printed plans, unless one of these has that name. The answer names what is kept already and what cannot be kept once each; the rest is kept. More sheets than a
  drawing takes are refused before one is drawn, with the number it would be.
- **Its name follows the part:** `12 Sparren`, number and name of the part, only the name as long as there is no number. The name that the program gave stands in `title`; `drawing.edit name=` drops it, and
  from then on nothing follows. Plans of an older file have no `title` and keep their names. No two plans have the same name: the second one gets a number behind.
- **In a set.** Several sheets made in one step lie in a plan set, see `drawings.md`, "Sets of single parts".
- `part` in the plan holds what a sheet has beside the places of its views: `picture`, `rows` (`full`, `one`, `below`), `breaks` on the axis of the timber, and `without`, the
  views for which there was no room when the program laid it out.
- **What is given:** the views, what the program dimensions by itself, the number. `drawing.view_add`, `view_edit`, `view_delete`, `drawing.chain`, and in `drawing.edit` all but
  `scale`, `paper`, `orientation`, `arrange`, `name` and `language`, and `drawing.level`, are refused with the way that there is instead. Everything on the sheet can be moved and hidden, a side as well, and everything
  of one's own can be put on it, but nothing into the small picture, which has no scale.
- `drawing.arrange` lays it out as `sheet.part` would now. A scale that somebody chose stays.
- **A break in the window:** `DrawnView::pieces` says which stretches of the length are drawn and where. A point on the break belongs to the nearer piece. A dimension
  across it says the true length, and a line across it is broken like the edges.
- A notch that is moved up to the end of the timber has one face less there. What was done by hand at that one sleeps until the notch is moved back.
- A sheet whose timber is gone, auxiliary or bought now says so on the sheet, in `drawing.list` (`waits`) and in `drawing.things`; `drawing.arrange` and `drawing.print` refuse with that reason.
- *Limit:* a point of one's own hangs at a place of the part or on a hole. On the ground of a notch it stays where it was when the notch gets deeper or moves.
  A point of a dimension that lies on nothing that is drawn any more is told: on the sheet, by `sheet.check` and by `drawing.print`. A point that somebody typed
  into the middle of a face cannot be told apart from one left behind and is told as well (`drawings/loose.rs`).
  Every line that is drawn counts, also one that belongs to no timber, such as the outline of a closed wall in the plans for a permit.
  `sheet.check` does not draw a plan of several parts for that: it goes by the edges of the parts and only looks at what lies at a point without a mark
  (`Guess`). The middle of an edge that is hidden in part, so of what is left to see of it, is known only when the plan is drawn. Until then `sheet.check` names a
  dimension with such a point.
- *Limit:* the middle of a timber counts as a place of its own, although nothing is to be seen there. A point that was put at a notch exactly in the middle of the
  timber is therefore not told when that notch moves.

## Limits

- Holes in a body with round surfaces of their own (not flat strips) are drawn but not labelled.
- 50 000 features, 1 000 000 triangles and a bounded amount of work per part; beyond that an error, never a crash.
- The curve of a rounded notch is drawn but gets no dimensions of its own.
- A hole that starts on the ground of a notch still counts its depth from the surface of the blank.
- Holes in the edge of a panel are noted in the view of the face.
- Characters missing in the typeface appear as an empty box in the PDF.
- A value can change from the dimension line above a side to the one below, when a cut there comes or goes, and also when another
  scale or section leaves room for one line only. A change by hand of that value finds nothing then and is told as asleep.
- The leader of a note that stands in its recess does not appear when the note is moved out by hand.
- When a sheet goes over to an equal part, because the one it was drawn for is gone, the changes at joints that the other part does not have
  sleep and are told. Those at joints of both parts stay.
- The outline of a panel does not say where it was moved by a rebate. The program sees it by the cut of the joint. When the joint is deleted, the
  outline stays as it is and its edges count as drawn. A step in the drawn outline that is shorter than the overlap and lies right at a rebate is taken for a part
  of it.
- Where the views lie on the paper is measured on the paper. A part that gets longer at its start grows to the right there.
- The places of a chain of the program cannot be changed by hand on the sheet of a part (`drawing.chain`).
- On a sheet that somebody arranged, values that no longer fit beside each other are left out and counted. They do not get another row.
