# Plans

What `frato-drawing` puts on the sheet of many parts together: a truss, a wall, a floor or a roof to scale, for
putting it together and for checking. The contents follow general drafting practice for buildings. No sheet, template
or title block of another product was looked at; the design is our own and that of the
[part sheets](part-sheets.md). What the session has to supply is described at the top of `src/plan.rs`.

## Sheet

- A4 to A0, landscape or upright, with the frame, the typeface, the languages and the title block of the part sheets
  (`part-sheets.md`, "Title block").
- Lines: outlines of cut faces 0.5 mm, visible edges 0.25 mm, hidden edges 0.22 mm dashed, hatching and dimensions
  0.13 mm, the building grid 0.13 mm dash-dotted. Visible edges are thinner than on a part sheet, because many parts lie
  close together.
- The strip below holds the part list and the title block: number and name of the plan, count of parts, group if all
  parts share one, overall length, width and height, weight, paper, how is measured, remark, project, file, date, scale
  and state.

- The part list has a column for the remark of the parts as soon as one of them has any; parts that differ only there stand in rows of
  their own. If rows have no room on the paper chosen, the whole list follows on sheets of its own, with the same title block and without a scale (`plan_lists`);
  overviews of a house or a storey only count them. The same happens on an upright sheet whose room beside the title block would cut numbers,
  quantities or sizes, such as an A4: there it only says how many rows the list has.
- **Direction** (`orientation`): `landscape`, `upright`, or `auto`, the default of the commands: upright if the views get a larger scale by
  that and nothing is left out for it, else landscape, also when both scales are equal. Rows of the part list that get no room and texts cut in it count as left out. A
  list on sheets of its own lies as its plan does. The title block says `A3 upright` (`A3 hoch`) for the one, and the size alone for the other. If a
  folder takes the long edge, its holes are above on a landscape sheet and on the left of an upright one.
- The size in the title block says what it is of when the plan shows the timbers alone or the layers alone.
  On the sheet of one element it is measured in the directions of that, whichever way the house is turned: along the wall × its thickness × its
  height, across the joists × along them × thickness, along the eaves × up the slope × thickness. On any other plan (several elements, a part of one, a
  whole house, a truss, single timbers) the figures are along X, Y and Z. A sheet of one element from a version that measured all along X, Y
  and Z is out of date if its size reads otherwise now.

## Views

- Up to twelve views in the order given, in rows from the top left. Views from the side in one row stand at equal
  heights of the building, if there is room for that.
- Front, back, left, right, top, bottom, isometric, or square to any direction. The front is the side at low Y. In the
  view from above Y points up the sheet.
- Over each view stands its name, or the direction, and its scale.
- Hidden edges are left out unless they are asked for.

## Sections

- A view may be cut open by a plane. What lies between the plane and the viewer is gone. With a depth, parts that begin
  farther behind the plane are left out; the others are shown whole.
- A part that only touches the plane is not cut. So a cut between the studs and the sheets of a wall shows the studs.
- Cut faces are filled with the pattern of their material, see below.
- Sections are lettered A, B, C in the order of the views. Every other view square to the plane shows it: a thick
  stroke at both ends, an arrow in the direction one looks, and the letter.
- Where sections run so close to each other (12 mm) that a letter before its arrow would stand nearer to another line or on
  another mark, their marks stand in rows, the same at both ends: some strokes get longer, each letter stands at the end of its own
  stroke, nearer to its line than to any other, and an arrow gets shorter or longer so that its head lies on no other
  stroke. This holds for slanting and crossing lines too, by the strokes as they are printed. Where no place is free the
  letter keeps to its line and a stroke may run through it. All other marks stay as they are.

## Cut faces

The material decides the pattern, by the same `Filling` as in the 3D view (`viewport.md`, "Cut faces"; the caller
gives it with each part). Across and along the grain, and from face to face or opened flat, are told apart as there.
All lines are 0.13 mm wide and black; the distances are those on the paper, whatever the scale. A sheet does not imitate
the look of the 3D view: it keeps to few and simple lines.

| `Filling` | Pattern on the sheet |
|---|---|
| `Timber` | across the grain: lines at 45 degrees, 1.9 mm apart; along it: lines in its direction about 2.2 mm apart, every second one broken |
| `Glued` | the joints of the lamellas as full lines; between them across the grain slanting lines that change their side from lamella to lamella, along the grain broken lines. Lamellas under 1.9 mm on the paper are left out: then as `Timber` |
| `Sheet` | short lines from face to face, nearly square to them, half the thickness apart (1.2 to 2.4 mm); opened flat: slanting, 3 mm |
| `Gypsum` | dots |
| `Insulation` | a wave from face to face; opened flat: rows of waves |
| `Mineral` | slanting lines, a full and a broken one in turn |
| `Metal` | slanting lines in close pairs; under 2 mm solid black |
| `Glass` | groups of three short slanting strokes |
| `Covering` | lines crossing each other |
| `Membrane` | under 2 mm solid black; opened flat as `Other` |
| `Other` | lines steeper than in wood, at 65 degrees, 2.6 mm apart |

A closed body of a plan for a permit has no material of its own: lines at 45 degrees both ways, 1.5 mm apart
([permit plans](permit-plans.md), "Closed bodies").

- Thin faces are not hatched: under 0.7 mm on the paper they are solid black, from there to 1.1 mm empty. The width is
  that of the rectangle with the same area and girth.
- Neighbours in the list of parts slant to different sides.
- The pattern leaves out what is written on a face. A sheet has at most 300,000 lines and dots; a face beyond that keeps
  its outline.

## Scale

1:5, 1:10, 1:20, 1:25, 1:50, 1:100, and 1:200 for what is larger still. All views share the largest scale at which they
fit with their dimensions and numbers. Isometric views, which are for a first look, may be smaller than the others, but
not below 25 mm.

## Dimensions

- Every view but an isometric one can have: none; only its overall width and height; also the axes of the beams that
  stand square to the direction of measuring (the default); or their faces. Heights in a view from the side are always
  those of the faces, because beams are laid on their undersides.
- The overall dimensions stand above and on the left. The chains stand below and between the view and its overall
  height. They are running dimensions from the left or lower end of the view, as on a part sheet.
- Overall sizes, the ends of chains and the overall size in the title block are those of the timber. Hardware (bolts, screws, dowels, nuts, washers, plates,
  brackets, shoes) does not count, however it is drawn, also on plans that are not kept. It still counts for the room a view takes, so the lines of the dimensions
  begin beyond it and none runs through a bolt. Two crossed timbers of 80 with a bolt that is 50 longer are 160 deep. Where hardware stands out beyond the timber, the state of the sheet says so, because older sheets have the size with it; all others keep the state they had. A view that shows nothing but hardware is measured
  by that. Of a piece of a view the values count from the edge of the timber too. The distances of fasteners have lines of their own, see [Fasteners](#fasteners).
- Panels seen from their edge give their two faces, panels seen from their face the corners of their outline up to the
  one where the next panel begins.
- Only parts of which something is seen are measured, and a place that several parts share is measured once.
- With a zero height the heights in views from the side count from there, with a sign. Without one they count from the
  lowest edge of the view.
- A slanting beam whose axis lies in the picture gets its angle to the level, each angle once in a view.

- On the overview of a house the chain under a view from the side has the openings of the walls that somebody sees from
  there: no other wall of that storey stands before them. A door in an inner wall behind the front is not in it.
- Beside walls of the program the timbers that belong to no construction keep the places they have on a plan without a
  wall: the axes of the upright ones, their heights and the shoulders of posts. If the walls have taken the first chain, the
  axes get one of their own behind it, from edge to edge of the view; a place that both give stands once. If such timbers
  stand askew to the views, a note says that distances along them are shortened there and that a plan of them alone is square to
  them. The sheet says it too, in the line under the views. It depends on timbers whose distances are shown: posts that
  stand behind each other in an askew direction, and askew rafters. What is seen in a view from the side and has neither place nor angle in any is named by the answer, with the views.
- Three or more parallel slanting timbers with the same slope get their distances above the view that looks along the
  slope, equal ones as one value (`4 × 736.7 = 2946.8`), however flat the slope is. So do three or more level ones at
  one height, such as joists, unless all of them lie over posts. One or two level ones give their height only.
- The lines and the heights for these timbers never make the scale smaller. Where they would, the view concerned leaves them out, and the
  sheet, in the line under the views, and the answer name the timbers without a dimension. The plan keeps that when it is
  edited, until its views are laid out anew.
- Four or more level boards or battens of one section in a row, up to 40 thick, whatever their distance, give the
  lowest and the highest edge of the row as heights.
- The view from above has dimension lines inside, if neither floor nor roof covers the walls: each runs across the rooms
  and gives the faces of all walls it meets, and every inner wall is met by one.
- A post ends in the heights at its shoulder, taken from the finished solid and not from the length it was drawn with. The tip of a
  tenon in the timber over it is no height.

**Bores**, only with `bores=yes` (`sheet.plan`, `sheet.plans`), for whoever drills the parts as they lie together:

- Counted is a round hole that runs along the view and is open towards it: a hole through a part, or a blind one drilled from the side one sees.
  One that a part lies over is not; the head of a bolt, its washer and a plate do not count as a part here. In a section it is a hole that the
  cut opens, or one behind it as in any view.
- Its middle is a place in both chains, like those of the timbers, and a cross marks it. Holes in several parts on one axis are one place.
- For each diameter a text says how many places of that kind the view has: `4× Ø14`, and `4× Ø50/14` where a wider hole lies around a smaller
  one, such as for a washer. How deep a hole is stands on the sheet of its part.
- Where the plan chooses its places itself, as in a frame of posts with loose timbers beside it, the holes stand in the same chains: in the
  one of the axes below, with the edges of the view, and among the heights at the left.
- Slanting holes have no place; the sheet of the part has them. An isometric view and the overview of a house with walls stay without bores. If
  no view of the plan looks into one, a note says so, and names `views=front` if that does.

Every number comes from the blanks, the cuts and the frames of the parts. The mesh tells which corners exist; beside
round holes its points stray from the solid by up to a tenth, so an end of a part is put on the blank or on its last corner. Only where
a section makes new corners do numbers come from the cut mesh, which is exact on flat faces.

## Part numbers

- Every visible part with a number carries it: inside the part, level or upright, if it fits there without a line
  running through; otherwise beside it, with a line to a dot on the part.
- On the overview of a house numbers stand only where there is room near the part. Those without room are not counted as
  missing, for each wall has its own plan.
- No number touches a line, a dimension or another number, and none stands in the row of a dimension line, where it would be
  read as a dimension; nor does its line run through one. Only if there is no other place for a number, its line may do so, or the
  number may stand beyond the end of a row. On overviews, where numbers
  may be left out, there is no such exception. A part of which less than 2 mm of edge can be seen gets none.

## Fasteners

`PlanInput::fasteners` says of every bolt, rod, screw, dowel, hole and steel part which joint it belongs to, its diameter, its axis with
both ends, where head and nut sit, the parts it joins, where along the axis it goes into each of them and comes out, and the text of its label. Its body is still one of the parts. Without `look`
a plan shows the bodies and says nothing of them; `sheet.plan` and `sheet.plans` do that, and their lines are the ones they always were.

The look is `True` (the bodies, as far as they are seen), `Symbol` or `None`. That of a joint in a view (`front/fastener/j3`) goes before that of
the view (`front`), and that before the one of the plan. A view keeps its place and size whatever is left out.

**The signs are our own.** They are made of what general descriptions of technical drawing say everywhere: a cross is the middle of a hole, a line of dashes and
dots is an axis, a circle is a round thing seen from its end. No sign was taken from another program or from the text of a standard. The sizes are ours.
The diameter is the true one at the scale of the view, all else is measured on the paper:

| | Along the axis | From the side or at a slant |
|---|---|---|
| Bolt, rod | circle with a cross that reaches 0.4 mm beyond it | centre line, 1 mm beyond both ends; a stroke square to it at the head and at each nut, 1.5 diameters long and at least 1.8 mm; a nut has a second one of 0.55 of that, 0.7 mm farther out |
| Screw | the cross alone | centre line with a stroke at the head and an arrow at the tip |
| Dowel | circle, filled | two dashed lines, at least 0.8 mm apart |
| Hole with nothing in it | circle | centre line |
| Plate, hanger, bracket | true to shape, with a thicker outline; dashed where the timbers it joins cover it | the same |

- A circle is at least 1.2 mm wide. M16 is 1.6 mm at 1:10 and 1.2 mm at 1:50.
- One looks along a fastener when its axis would be shorter on the paper than its circle is wide. Otherwise the axis is as long as it looks: 240 at 45° and 1:10 are 16.97 mm.
- Fasteners sit in the wood, so what they join does not cover their signs. Where another timber lies over them the sign is left out, for the part of the axis that is
  covered. In a section stands what lies behind the cut, and what the cut meets.
- Signs in the same place are one sign; the label counts all of them.
- A nut is told from a head by its second stroke, so that the plan shows from which side a bolt is put in.

**Labels** say the number and what it is: `6× M12×240`, `4× 8×240` for screws, the kind before it where the measures do not tell it, and the washers only where
they are not the usual ones. The words are those of the hardware list. Equal fasteners between the same parts have one label, also from several joints, and so
do equal ones that lie within 6 mm of each other on the paper, and those that lie in a row on one timber, however long it is. A row holds what lies no more than 6 mm apart
across the timber, whose axis has to lie in the picture. Each fastener goes with one row, the longest first. So of boards on rafters those of which there are fewer have a label each. A label
looks for a free place within 32 mm of one of its fasteners, with a line there, and then up to 150 mm away where the sheet is empty, but not in another view. Part numbers do the same. Without
room it is left out and named among the texts that are missing. Views without part numbers have none, and the isometric view neither.

- The number counts all fasteners of the place that the view would show if nothing lay before them, and says how many are covered: `5× M12×240, 2 covered`. Where all
  are covered there is no label.
- A section counts what it shows: each sign once. What lies behind another sign in the same place, or behind what is cut, does not count and is not said to be covered. Of a truss with
  bolts at 200, 5800 and two at 3000 the section through the middle says `2×`.
- What was hidden or moved by hand makes no difference to which fasteners a label sums up. It is there as a whole or not at all, never with a part of the sum.
- Views that have part numbers only where there is room name no single label that is missing. The sheet and the answer say in one line how many fasteners go without: `Fasteners without a label: 133`.

**Distances** (`measured`) stand in lines along each timber whose axis lies in the picture. The joints in its lower half are measured from its lower end,
those in its upper half up to its upper end. Where one looks along the fasteners, a line across the timber always goes from edge to edge, also where a second timber
crosses it. `Groups` takes the first and the last one of each joint, `All` every one. Lines with the same places stand once.

- **Where a fastener is measured:** at the point where its axis goes into the timber that the line belongs to, never at the head. If one looks at the timber from the side where the axis
  comes out, it is that point. A bolt at 45° through two timbers of 100 that goes into the upper one at 1000 is at 1100 in the lower one.
- **Where a line begins:** at what one can put a rule against. That is the end of the timber if it can be seen. If it is hidden, such as the tip of a tenon, it is the corner of the timber
  at which what can be seen ends, such as the shoulder. If there is no such corner, or the view cuts the timber off, that end is not used.
- Covered fasteners have no distance, but they keep their number in the keys, so that the others have the same key when something is put before them.
- The notices of the plan say how many fasteners are covered in every view that shows their place, and in which timbers not every fastener has its distance to an end or to an edge,
  for example because the timber lies at a slant to all views.

Whether the distances are large enough is not checked.

*Limit:* what an electrician leads through a wall has no signs yet.

## Rows on sheathing

A kept plan can show the [rows of the sheets](sheathing-fasteners.md#5-interface-for-the-plans).
Look squarely at the fastened face (within one degree). Only the visible stretches of a row
stand on the paper, as a thin dash-dot line from first to last place, with wider gaps for work
on site. A single place gets a small cross. No individual staples, nails or screws along the line.

A dot and a leader point from the short text of the rule to a visible row. Sheets of one layer
of an element share one text per distinct rule: one for the common rule, another for a sheet
that differs. Equal texts are not repeated. The dot points at a site row whenever the label
names site work. Without visible site rows the site words go, and without any visible rows
the label goes too. Part numbers and labels avoid the rows. A text without room counts among
the labels left out.

## Boards laid one by one

Four or more rows of boards or battens, up to 40 thick, of one thickness and one direction, in one plane with no more than
20 between neighbours and lying on other timbers, are a layer like that of a wall. Joists or battens with wider gaps are none.

- On plans of a whole drawing, a storey or an element they go where layers go. The plan of the framing leaves them out, and
  the answer says how many and that `layers=all` draws them. A frame, unlike a house, gets a second plan with them.
- If the parts were chosen, or there is nothing but boards, all are drawn.
- Drawn, the layer gives its lowest and its highest edge as heights and no other place. Its part numbers come last and only
  where there is room.

## Building grid

Planes with names. A view square to such a plane that it runs through shows it as a dash-dotted line with the name in a
circle, above or on the right, and the distances between neighbours. These have a row of their own beyond all other chains on that
side, and the circles stand beyond that.

## Part list

Equal parts share a row: number, quantity, name, size, material. The length is that of the finished part, written as in
the lists (`lists.md`): never shorter than the timber. Rows follow the numbers, 2 before 10. The list takes
the room beside the title block and, if the scale of the views allows it, more, up to two fifths of the sheet. Rows
without room are counted in the last one, with a hint to the full list.

## Room

A value stands over, under or beside its own piece of a dimension line, never at another piece, where it would be read as the length of that.
Without room there it goes out level, with a thin line from the middle of its piece.

No text touches another, and all keep off the rings of lifting points and centres of gravity as far as there is room at the same scale. No sheet gets larger or loses a number for that: a text without any other place stands on the ring, whose line is interrupted there, so that it stands on light ground. The load of a point stands beside it or, without room there, farther off at the end of a thin line. Dimensions, numbers and labels without room are left out, and the sheet
names up to three and counts the others: `without room: M12×240, No. 4, dimension 270 and 5 more`. It says what helps: a larger sheet where the paper chooses the scale and a larger scale is still to be had, a larger scale where
that is given, and nothing for a ground plan at its largest. The answers of the commands name all (`without_room`). The sum behind `4 × 50` counts as missing if it has no room. The first and the last number of a chain
do not where the overall dimension says the same.

If nobody chose a paper, a plan takes the smallest of A3, A2 and A1 on which nothing is wrong. Wrong are, the worst first:
rows of the part list without room; dimensions and numbers without room; a scale below 1:100, on ground plans below 1:50; and,
but for ground plans and overviews of a house or a storey, values that have to stand off their line because it is too short at this
scale. If something is wrong on all of them, it takes the one on which the least is wrong, of equal ones the smallest; but if
dimensions or numbers are missing on all of them, A1, and for ground plans the smallest. Each of them is tried in the direction that suits the plan. A0 is
only taken when somebody asks for it.

The overview of a whole house stays on A3 if it has room there at 1:100: an office prints that itself. If not, it takes the paper
that shows it at 1:50. A plan by storey takes the smallest paper on which nothing is missing.

## Files and state

- PDF, SVG and DXF as with the part sheets; the DXF has the further layers `CUT`, `EDGE` and `HATCH`, those of a ground
  plan also `LAYER` and `ABOVE`. `HATCH` is also
  for what is solid black in a cut face. An isometric view with a scale of its own is not at the scale of the file.
- The state in the title block is a hash of the numbers, names, blanks, cuts and frames of all parts and of the views,
  the grid, the zero height and the texts. It depends neither on the order of the parts nor on their meshes. A sheet
  whose value differs from that of the present model is out of date.

The drawing keeps the original content hash together with a tag for fixed or visible parts and the project data of the title block, in the same stamp. The stamp covers kept plans, part sheets, permit sheets and loads as well. A change of profile, date or file name alone does not count. A plain plan printed without a selection and a view follow visibility, including on renewal. Explicit part choices stay fixed. A kept plan uses its own sources. A change of material counts on a load through its weight.

Older stamps can disprove a match but cannot confirm it. If the old content still agrees, each `sheet.check` reports the number of uncertain sheets and plans together (`unknown`), neither current nor out of date. Opening the file gives one reminder to print again to be sure. Plan renewal includes uncertain prints.

## Printing anew

`sheet.check` says which plans are out of date. `sheet.renew` draws these once more, and only these: one goes to the workshop with the
sheets that changed and leaves the others there. Source: `workflows.md` 3.12 (drawing manager); the form is ours.

- Each plan has the name, parts, views and layers it was printed with, and the file the language of the first of them. The paper is chosen anew unless it is given: it is not
  kept with the print, and the plan may have grown.
- The title of a plan from `sheet.plans` follows the name of its wall, element or assembly. A plan of its own (`sheet.plan`) keeps the title it was printed with.
- A ground plan keeps the same walls and foot as a [kept plan](drawings.md#on-a-ground-plan), in the same `storey` entry of the request.
  Its title follows the storey, but its fingerprint stays that of the last print. A surviving name comes first, even if
  most walls now belong to another storey. Printing replaces other prints of the same storey in the same language.
- Opening a file draws no plans. Older prints without walls go by name, by the only storey if there was only one,
  or by position from below if the numbered set covers exactly the present levels 1 to n. This cannot tell when one
  level was removed and another added in its place. The renewed title and contents both refer to the current level.
  Other unbound prints are listed as doubtful by `sheet.check`. Only renewal or keeping tries the original fingerprint,
  with the old title and number, once per candidate. Exactly one match identifies the storey; otherwise print afresh.
- A plan whose parts are gone is not drawn. Its record is dropped, so that it is not out of date for ever, and the answer names it.
- The plans of a building permit belong together, with one scale and numbers that go through. They are left to `sheet.permit`, and a
  note says so if one of them is out of date.
- If nothing is out of date the command refuses with these words and writes no file.
- For single parts `only_stale` of `sheet.part` prints only numbers listed as out of date by `sheet.check` and says how many sheets were written. Uncertain prints, parts without a number and numbers never printed are left out. Even a refusal counts the chosen production parts without a sheet, names their first ten numbers and counts the remaining numbers and uncertain sheets. On success the details give all missing numbers. An outdated sheet of a former production part cannot be reprinted.
- Drawing and record are one step of undo, as with every print.

## What the session passes on

- One part for every element of the plan (not one per number), made like the sheet of a part, with its frame moved back by
  `Part::extension.0`. Bolts, screws, dowels and steel plates through those parts go in as parts with their mesh and no number; the list calls them as the list of hardware does (`Bolzen`, `M12 × 460`).
- `auto` looks at the corners of all blanks: if the smallest extent is at most 0.3 of the middle one the parts are flat. An upright
  plane is a truss (beams only) or a wall (panels, or all parts of one wall); a level one a floor; anything else a house. The front of
  a truss or wall is the direction square to its own plane; its sections look along its length through the middle.
  The parts of one stair are seen the way it goes up, whatever way that is: from above, cut along the middle of the first and the last flight seen
  from its right-hand side, and if it is straight from its foot. The sections of a floor look along its timbers and across them: in the level direction, or square to it, in which most of their
  length lies. The parts of an element of a roof are seen square to their slope and in one section up the slope (`elements.md`, section 3). What is to be known
  at the crane stands under the views to its last word: a line too long for the paper goes on in the next one.
- One plan for each storey: what is in no storey, though others are, gets sheets of its own after them, one for each roof or
  other construction and one for the rest, and the answer names them, walls by their count. A roof does not go onto the plan of the topmost
  storey: it would cover the walls there.
- Groups are in the order people count, `Wand 2` before `Wand 10`.
- The weight in the title block is that of the drawn parts. If the plan leaves something out that belongs to it, such as
  sheets and battens, the field is named "weight drawn / in all" and has both. The whole is that of the production list, without the
  windows that the joiner brings.
- The building grid comes from the grid aids, the weight from the densities known for the materials. Bolts, screws and
  steel plates are drawn and listed, but neither in the number of parts nor in the weight. Parts without number are named in
  the notes, as is a weight that leaves parts out.
- The record of a printed plan (the parts, views and texts it was drawn from, and its fingerprint) is kept in the document. Printing a plan for the first time, or after its parts changed, adds or replaces that record: it is one step of undo and the drawing counts as changed, and the answer says so. Printing it again just as it was kept changes nothing: no step, no mark.

## Limits

- 20 000 parts, 12 views, 500 grid lines, 1 000 000 triangles and a bounded amount of work per plan; beyond that an
  error, never a crash.
- Openings in walls have no dimensions of their own; the faces of the timbers around them have.
- Beams that lie askew in a view get neither axes nor faces, only their angle.
- Joints are drawn but not dimensioned, nor are holes without `bores=yes`; that is what part sheets are for.
- Fasteners have signs, labels and distances only where a plan asks for them, see [Fasteners](#fasteners).
