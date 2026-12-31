# Plans for a building permit

All plans that go with an application for a building permit, in one file: four elevations, two sections and a ground plan for each
storey. The contents follow general drafting practice for buildings and the wishes of the carpenter who tests the program; no plan or
sheet of another product was looked at. Views, cuts, chains, typeface and files are those of [plans](plans.md) and
[ground plans](ground-plan.md); only what differs is written here.

## Command

`sheet.permit` (`bauantrag` / `permit`): `path`, `views` (some of `elevations`, `sections`, `ground_plans`; all), `scale` (100; one of 20,
25, 50, 100, 200), `paper`, `orientation`, `sheets` (`together`, the default, or `single`), `text` (height of the letters, 2 mm; 1.8 to 5), `ground` (height of the ground from ±0.00; without it at
±0.00, and the answer says that nobody gave it and how far down the finished parts of the building reach, if that is lower), `walls` (`closed`,
the default, or `built`: studs, sheets and layers one by one, as on a workshop plan), `units` (`mm`, the default, or `m`: see [ground plans](ground-plan.md), "Metres and centimetres"), `language`. PDF has one page for each sheet; SVG and DXF are one file for each.
The answer lists the sheets in their order with name, number of views, scale and what found no room. What holds for several plans it says once, with the names of them all.

- The order is: elevations, sections, ground plans from the lowest storey up. The number of a sheet is its place, `1 of 4`.
- With `sheets=single` every plan has a sheet of its own. The elevations come as front, back, left, right.
- With `sheets=together` plans of a kind share a sheet: from the first one on as many as have room there at the scale that each has on a sheet of its
  own, with nothing more left out. The elevations come as one walks around the house: front, right, back, left. They stand in the fewest rows
  that have room, with as many in each, at least 12 mm apart, and what lies beside each other has its heights on one line. A sheet lies as
  `orientation` says; with `auto` landscape is tried first. Four elevations that do not fit on one sheet stand two and two on sheets that lie
  the same way, if they have room so, rather than three and one. Remarks that several ground plans need stand there once.
- A sheet with all plans of a kind is called `Ansichten`, `Schnitte` or `Grundrisse` (`Elevations`, `Sections`, `Ground plans`), one with some of them
  names these: `Ansichten vorn, rechts`. Three storeys or more whose names count on are one: `Grundrisse Geschoss 1 bis 12`. A plan alone on its sheet keeps its name. Every plan is still kept on its own for `sheet.check`.
- Plans whose scales differ on sheets of their own do not share one, so none gets smaller by it.
- Together is the default because a house of usual size at 1:100 fills less than half of an A3: eight sheets become four.
- A section that would run through no part, such as one along a single wall, is left out; the answer says so, the numbers have no gap, and no
  ground plan shows it.
- A plan that cannot be drawn is left out too: the answer gives its name and the reason, and the other sheets are numbered and counted
  without it.
- Without `paper` all sheets take the smallest one on which every plan of the set has room at the scale with nothing left out: from A4 up, and from A3 up
  if plans share sheets, since an A4 has hardly room for two. If A1
  has none, the next smaller scale is taken for that plan and the answer says so.
- Without walls and roofs of the program the single timbers and panels are drawn, see below. If nothing is built, there is nothing to draw.
- `sheet.check` knows these plans like all others and says when one is out of date.
- `drawing.permit` makes the same sheets as a set of plans to work on, and `drawing.keep` with a plan of a printed permit takes the whole of it
  as such a set: see [drawings](drawings.md), "Plan sets". Unchanged, the set prints what `sheet.permit` prints.

## Heights

±0.00 is the top of the finished floor of the ground storey.

- **Finished floor** of a storey: the top of the floors of the program that lie in it, else the foot of its walls. A floor lies in a storey if at
  least half of it, or of the storey, is where both are; the storey is its rooms or, if its walls enclose none, the outline around them. So a terrace
  beside the house or with a strip under it, a balcony and the floor of another house do not count, whatever their height. Floors with equal
  tops count together, and of floors over each other the upper one, but for its openings. The largest top counts if it is at least half of the storey.
  The answer names each other height that is more than a tenth, with its difference and its area; so also a wing of the same storey whose walls stand higher.
- **Ground storey**: the only one that is called `EG`, `Erdgeschoss`, `ground floor` or `GF`. Without one, or with several, the one whose finished floor
  lies nearest to the height zero of the project; one whose walls enclose a room goes before a carport or a garden wall, however far away its floor is. Only an open one
  that stands on it, with at least half of it below, is as good, so that a cellar does not become ±0.00. Of two that are as near the larger one counts.
- The answer says which storey it is if its floor is not at the height zero of the drawing, or if the floor of another storey lies up to 1500 mm higher
  or lower: that one has a height mark of its own. It also says if the walls of that storey enclose no room although those of another do.
- A set that is kept says the same when it is brought up to date or printed, once, if ±0.00 is not at the height zero of the drawing or a floor has a step. It
  does not compare: the file does not keep how the heights were.

A height mark is a triangle on a thin
line at the right edge of the view, with the height in metres and two decimals and what lies there: finished floors, eaves (`Traufe`), ridge
(`First`), ground. A height mark put there by hand counts from the same ±0.00. Eaves and ridge are the edges of the covering of each roof, with its layers. Heights that would touch stand
apart, with a bent line. Equal ones come once: nearer than 5 mm, with `units=m` in the same millimetre. Of the highest roof both stand on every view, of the others the eaves
and the ridge only where each is seen or cut. The ridge is where the two finished faces meet. Two eaves levels
say left and right only when all their edges are seen end-on and their spans are separate. A change by hand to the
lowest visible eaves stays with the lowest level, even when another side becomes lower. A building without a roof of the program, or a part of one such as a flat garage beside the house, gets the
height of its uppermost wall or floor (`Oberkante`) where that is over the ground and seen or cut; without any roof the highest one always stands there.
A building is all walls that touch, with the floors on them. With `units=m` the millimetres stand behind a height as a raised digit, `+2,73⁵`, and every sheet, the elevations too, says at its foot how to read that.

## Closed bodies

The roof outline follows the uppermost walls under it, including several storeys if they start at the same height
and the roof covers them. Each dormer wall and roof or dormer window first follows the highest level of walls
under its own place. At equal levels, prefer the storey under the point; if that does not decide, prefer the
named storey of the roof or one it covers by at least half of the smaller footprint. The affected plan names
any roof for which it had to guess, or whose windows lie on no ground plan.

Whoever reads the plans for a permit looks for rooms and outlines, not for studs. With `walls=closed`, ground plans and sections
show a wall with all its layers as one body, from its outer to its inner face; so they show a floor from its finished surface to
the lowest layer below it, and a roof from its covering to the layers inside, which end at the walls of the building under it. Bodies that touch are one area.

- The bodies come from the recipes of walls, floors, roofs and dormers, so nothing has to be built for them. Openings, stairwells, skylights and the
  room of a dormer are taken out.
- **Outline**: 0.5 mm, the widest line on the sheet. Public drawing rules for state buildings give the outlines of cut faces 0.35 to 1.0 mm, rising
  with the scale, and dimension lines less
  ([Saxony, SIB, layers in drawings](https://www.sib.sachsen.de/download/CAD/Anlage_II_3_Layerstruktur_in_Vorlagezeichnungen(1).pdf)).
- **Filling**: thin lines at 45 degrees that cross each other, 1.5 mm apart: the sign for planned parts in black and white, in
  [Bavaria's rules for building documents, annex 1](https://www.gesetze-bayern.de/Content/Document/BayBauVorlV2008-ANL_1). Lines in one direction only
  mean existing parts there, and grey stands for these too, so neither is used. Rules after the
  [model regulation, § 3](https://bauministerkonferenz.de/Dokumente/4239297.pdf) ask for no sign at all if everything is planned; it does no harm there. A
  body narrower than 0.7 mm on the paper is solid black. The remark under a ground plan names the sign.
- Rafters, battens and layers that somebody made longer or moved by hand still stand as the recipe has them: a closed body knows only the recipe.
  If more than 5 mm are between the two, the answer says so once, with the roof or wall and how many parts it is.
- Timbers that lie wholly in a body are not drawn. Posts, purlins below the rafters, chimneys, stairs and windows keep their own cut faces.
- Existing parts and parts to be removed are not told apart: the program does not know them.

## Elevations

- Seen square to the walls. If the project says where north is, they are named after the side of the building that is seen (`Ansicht Süd`), with
  eight points of the compass; else front, back, left, right.
- Outside faces, windows, doors, roof, chimneys, dormers and loose timbers as one sees them: no part numbers, no hidden edges, and no joints
  between sheets, boards or battens that lie in one plane.
- The outermost battens of a wall or a roof stand for the cladding or the covering that goes on them, which the program does not know: the
  layer is drawn as a closed surface.
- The ground as a thick line that goes a little beyond the building on both sides. What lies below it is dashed.
- What stands out of a wall that is seen from its end by less than 1 mm on the paper is left out, such as the sill of a window round the corner.
- The pitch at every slope of the roof that is seen from its edge over more than 2 m, as an angle; on a slope that faces the viewer `DN 40°`,
  once for each roof and side, 2 mm off the edges of windows and dormers where there is room for it.

## Sections

- One lengthwise, along the ridge of the largest roof, and one across it; without a roof along and across the longer side of the building
  unless single timbers show where the ridge runs (below). If there is
  a stair, both go through its longest flight, else through the middle. With several buildings the middle can lie between them: then the section
  goes through the one with the largest roof, without roofs through the longest wall across. A section that would run inside a wall or along its
  face moves out of it.
- They are called `Längsschnitt A–A` and `Querschnitt B–B`. The ground plans show where they run, with the letters and the direction one looks.
  In a kept set each ground plan follows the section views still on its sheets, including added sections at their
  present cuts. Hidden sections and added cuts with no visible members leave no marks. New cuts and details
  share one row of letters across the permit set. Copies of the same cut with the same letter give one mark.
  For different cuts under one letter, warn and omit their marks on other sheets without changing either title.
  Without sections the set has no marks; if a ground plan asked for them, explain why once per set.
  Removing a view removes its marks. A changed mark makes a previous print out of date.
- Walls, floors and roofs are closed bodies; with `walls=built` they are cut as in the plans, timber hatched, layers filled.
  For a roof without timbers the section traces the surface where the plane cuts it, at the height of the covering.
  A cut through a corner counts that crossing once. Separate stretches of a slope stay separate; pieces shorter than
  1 mm are left out. It adds no thickness or hatching for the missing timbers. A note names the roof and says if the plane misses it.
- In each storey that is cut, a chain upwards with the clear height and the thickness of the floor, both between finished surfaces and in whole
  millimetres, in the room between the walls of that storey it goes through longest. The clear height begins on the floor that lies at that place, best
  where that is the finished floor, else at the foot of the walls around that room. In an opening it is the floor below. Floors that lie directly on
  each other count together for the thickness. It stands where that room is highest, clear of what stands there and of windows behind it.
  Purlins and ties that lie over that place take from the height, whichever way the house lies in the project. The thickness of a roof stands outside on it, measured square to it with all
  layers.
- Heights as in the elevations, ground and pitch as well. No other angle, such as that of a stair, is given.
- Where a building stands in the ground, as with a cellar, the line of the ground ends at its outermost walls and leaves out what lies between, also
  where only the floor over the cellar lies at that height. Between two buildings the line is there.

## Ground plans

As `sheet.ground_plan`, but for this:

- no names of walls, no numbers of elements, no timbers of the floor above;
- walls are closed bodies, and those of dormers too: cut where the cut meets them, dashed where they begin over it. Of a wall that ends below the
  cut one sees the outline. Rafters are not drawn;
- instead the outline of the roof stands dashed around the uppermost storey whose walls are under it; that of a roof on posts, such as a pergola, around
  the storey of the posts, and loose posts under it that the cut meets are there too. Where the roof of a wing runs into the main one, the main one goes through;
- chains outside, from the outside inwards: the whole; the walls, with the inner ones that reach the side; the openings. A chain that
  has only the whole in it is left out. The marks of the sections stand beyond the chains;
- the height of the sill at every opening where it is not zero, also of those over the cut, which are dashed;
- rooms by name and area; those without a name by number. Where it is narrow they come before the sizes of the openings;
- where the sections run, and an arrow to the north if the project says where that is.

## A building of single timbers

A hall or a carport that was drawn timber by timber, or a carport of `canopy.create`, has no walls, roofs, storeys or rooms that the program knows. As soon as there is a wall or a
roof of the program, the building is drawn as a house and nothing of this section holds.

- It lies as most of its timbers do, so the elevations of a turned hall look at its own faces.
- ±0.00 is the height zero of the drawing. The heights are the lowest and the highest place of the finished timbers (`Unterkante`,
  `Oberkante`) and the ground.
- Elevations and sections show every timber and panel as it is built, also with `walls=closed`. The pitch stands at the longest timber over 2 m that rises
  like a rafter, once for each pitch and side.
- The ridge follows one of the building axes. Count the plan lengths of rising timbers within 20° of either axis,
  in both directions, if their upper edges reach the top tenth of the building. The ridge runs square to the greater
  sum, provided those upper ends span at least half the building along the ridge. Otherwise, or on a tie, the longer
  side decides. Kept sections follow the same rule;
  if a dimension added by hand reads differently along the old and new directions, a note names the section and asks
  for a check. This also applies to new sections, since the file does not distinguish them from old ones.
- The sections go lengthwise and across through the middle, moved to the nearest place where they run along no timber: at least 100 beside it.
- One ground plan, cut 1000 above the lowest place: the posts black, what lies below seen from above. Chains give the distances of the axes of the posts and
  the whole over their outer faces; the upper and the right side have one of their own only if their posts stand otherwise.
- A post stands plumb within 1 degree, and its place is its section at the height of the cut. Timbers that lean are drawn as they are cut and never
  measured; the note of the plan says how many there are, and how many posts start above the cut.
- If neither a post nor a leaning timber is cut there, the ground plan is left out and the answer names `overview views=top`.

## Foot of the sheet

The title block for a permit of [part sheets](part-sheets.md), also where `sheet.setup` asks for another one: its content is the name of the
plan, its number the place in the set. Client, site, parcel and author come from the data of the project. Where north is comes from there too.

## Letters

Every text but those of the title block is as high as `text` says: 2 mm. No text touches another one or a line that belongs to
something else. What has no room at its place gets a line that leads to it; if there is no room for that either, the sheet and the answer say how
many are missing.

## Limits

- The cheeks of a dormer over the cut are dashed over their whole length, also where they would meet the slope of the roof.
- With letters of 5 mm a value in the chain of a section can find no room at its own dimension and stand beyond the end of it.
- No furniture, no insulation, no foundation: only what is in the model.

## Existing, demolished, new

The [model regulation, §8(3–4) and Annex 1](https://www.bauministerkonferenz.de/IndexSearch.aspx?File=bya892ba82y1b9bbba8a4a8yb9bb92b8y9ya8ayyb9y884b992a2a0a1a0a1ay49494b80b8y0ebn1im2hhbht5kfzp2dclini&method=get)
asks for signs **and** colours. [Bavaria, §8](https://www.gesetze-bayern.de/Content/Document/BayBauVorlV2008-8)
allows signs **or** colours. The [Bavarian annex](https://www.gesetze-bayern.de/Content/Pdf/BayBauVorlV2008-ANL_1?all=False)
and the model agree on grey for what stays, yellow for removal and red for new work. These are drafting
aids, not a check of local requirements.

- `sheet.permit`, `drawing.permit`, `sheet.ground_plan` and `drawing.ground_plan` take
  `stage=change|before|after` (`stand=umbau|vorher|nachher`). Without marks all three keep the old output.
  With marks, the change ground plan (default) draws all three kinds, with different hatching or line patterns for a
  monochrome print, a key for just the kinds drawn on the sheet and separate DXF layers. Before draws
  existing and demolished; after draws existing and new. These two are ordinary single-state drawings.
  Report the number and example names of built parts omitted by the stage within the plan scope.
- Names, areas and dimensions describe after, except on before. Stage and marks never enter view or
  dimension keys. A new door in existing work shows the removed wall between jambs (885 mm by wall
  thickness for an 885 mm door) in yellow under the ordinary opening lines on the ground plan.
  Elevations and sections use ordinary lines. On change they show the finished building and say
  once that the ground plan shows demolition and new work. Before closes later openings, also
  in solid walls and bare frames, or names the wall and opening it could not close.
- A new wall butts against old work. It must not change its corners or the lengths or counts of its
  parts, even if it stands in the place of a demolished wall. Say if the new wall can be unjoined.
- Mark the whole unit, never one generated layer, part of its height or an infill of a former opening.
  No further phases, user palette or colouring of workshop and part sheets.

### Native file

One optional array `building_state` in model.json. Each row, e.g.
`{"kind":"wall","id":4,"mark":"existing"}`, names one drawing-wide unit by kind and positive
number (wall, timberwall, opening, floor, roof, stair, railing, canopy including carports; part for a loose element including a chimney).
Wall openings have their own numbers; fitted windows take the opening's mark. Roof work including
dormers belongs to the roof. Never store generated member ids for a unit. Only `existing` and
`demolished` are written; absence means new. Skip bad rows, unknown words, duplicate or missing
targets and inconsistent host marks with a note naming each, keeping the other rows. Check hosts
after reading all rows. Deleting a target clears its mark before its number can be used again.
Omit the empty array. Nonempty marks or a saved non-default stage require version 9 through
Doc::needs_ninth in Doc::format; extend UPGRADES once (shared with other version 9 features).

The optional `stage` on a ground or permit request (including the permit set's shared request)
is `before` or `after`. Omit the default `change`. This is a choice about a plan: keep it when
copying, saving and opening, even without marks. While there are none the plan shows everything;
on marking the next unit the choice applies again. Setting a plan back to change removes its key.
When neither a mark nor a stage remains the header goes back to the minimum, also on undo.
