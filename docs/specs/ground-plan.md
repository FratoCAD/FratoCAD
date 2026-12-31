# Ground plans

A level section through each storey, to put up walls, set doors and windows and check the rooms by. The contents follow
general drafting practice for buildings (level section about a metre over the floor, cut timber black, chains of
dimensions outside from the small to the large). No plan, sheet or sign of another product was looked at; the signs below
are our own. Sheet, typeface, title block and state are those of [plans](plans.md).

## Command

`sheet.ground_plan` (`grundriss` / `groundplan`): `path`, `storey` (only this one), `cut` (height over the floor of the storey,
1000 mm; 200 to 3000), `beams` (the timbers of the floor above, on), `paper`, `units` (`mm` or `m`), `language`. One sheet for each storey, from the lowest
one up. A drawing that names no storeys gets a sheet for each level on which walls stand. Without walls there is
nothing to draw, and the answer says so. If some storeys have names, a level over them on which only walls without one stand gets a
sheet too (`rooms.md`, section 1), and the answer also names what is in none and
therefore on no ground plan: how many walls, and which other parts. It is the message of the plans by storey. The files are those of the plans: one PDF, or an SVG or DXF for each sheet.

`drawing.ground_plan` (`grundrissplan` / `keepgroundplan`) keeps the same plan in the drawing, one for each storey and named after it. What is on
none of them is named with the same message. If walls are among it, `sheet.permit` says so too, and that ±0.00 is the floor of the storey that has a name.
What a point by hand hangs on there, and how things on it are found again, stands in [drawings](drawings.md#on-a-ground-plan).

## What is drawn

- Every wall with its openings is cut `cut` over its own foot. If the walls of a storey stand at different heights, the cut is
  stepped: parts that belong to no wall go by the level that has the most length of wall, stairs by the level where they begin or
  end, and the sheet says that each part is cut over its own floor.
- A wall that ends below the cut is drawn as seen from above: its outline, without filling. The sheet explains that as well.
- The fixing batten beside a bottom plate (`element-screws.md`, section 11) is seen from above. It belongs to no thickness and no dimension of its wall.
- The sheet lies along the walls: the direction most of their length runs in goes to the right. Y points up if the walls lie
  along the axes.
- **Walls** with all their layers and timbers, cut from the solids. Cut timber is solid black, so that studs, posts and jambs
  are seen at once; sheets, boards and other layers have the hatching of the plans or, if thin, only their outline. What is no part (insulation,
  foils) is empty.
- **Elements**: if walls of the storey are built in elements to be carried, `Nr. 3` / `No. 3` stands at each, its number in the element list
  (`elements.md`), and the sheet explains it.
- **Windows** as their parts are cut: frame, casement and pane, white, since black is what bears.
- **Doors**: frame as cut; the leaf stands open by a right angle, with a quarter circle from its edge to the frame, on the side of
  the hinges and into the side that is the inside for its wall. Of two leaves both. An opening for a door in which no door was put
  shows the opening alone: nobody has said where the hinges are. An empty window opening has a thin line in its middle.
- **Openings over the cut** (sill at or above the cut): dashed over the wall. A window also has a dashed centre line
  because the outline coincides with the wall edges. One note per plan names up to five such window openings and
  counts the rest. It gives a cut height strictly inside all openings of layered walls on that storey, including doors,
  or says that no single cut up to 3000 meets them all. If there are half-timbered walls, the note says their
  openings are not included. Kept plans and permit ground plans give the same note.
- **Windows in the roof and in the front of dormers** in the storey right below them, seen from above: dashed if they lie wholly over the cut. Beside
  them width and length or height, and the height of the lower edge over the foot of the walls; for a window in the slope that is the edge
  in the surface of the roof, to the millimetre. Those over a floor without walls are on no ground plan, and the answer counts them.
- **Stairs** that begin in the storey: steps below the cut as one sees them, at the cut two slanting strokes as a break, what is higher
  dashed. The line of travel runs from a circle at the first front edge to an arrow at the last one. Beside it number of rises,
  rise and going: `15 × 184.1 / 270`. At winding steps the line of travel turns in quarter circles. Angles of steps and strings are
  not given. A stair that comes up from the storey below is drawn whole under it, with its own line of travel; then the dashed part of
  the upper one is left out where it would lie over it.
- **Timbers of the floor above** dashed, by both edges, or by their axis where the edges would be less than 1.4 mm apart on the paper. They give way to every
  text and are left out over the walls. `beams=no` leaves them out. Stairs and
  floors more than 2 m beside the walls of the storey belong to another building and are left out.
- The step of a stair that lies in the cut is shown from above like those below it. Its strings and risers are cut.
- Loose timbers and roof timbers only if the cut goes through them. With beams on, ordinary ground plans name loose horizontal beams whose underside lies between the cut and the underside of the floor above at their centre (without a floor, up to 500 mm above the wall tops). Only beams visible in the requested building state count. No such note on permit plans. A loose one that stands in a lower storey and goes through, such as a chimney, is
  shown in each storey that it passes. Floors under the feet are not drawn, but for their holes.
- **Holes in the floor** under the storey, for a stair, a chimney or anything else, belong to the plan of the storey that stands on that floor, as they
  take from the area of its rooms. The four edges of the hole are visible lines where no wall stands on them, 0.25 mm. If one looks through it,
  thin lines of 0.13 mm run from corner to corner both ways, and in it, or beside it if it is small, stands its size, `2500 × 1000`: first
  the side that runs across the sheet, then the one that runs up the sheet. It stands at the middle of the upper side, or of the left side if that is longer,
  1.2 mm off it and along it; where there is no room for that it takes the opposite side, then the other two, and only then the same places outside. The remark over the title block explains the cross. If the
  stair in the hole is drawn itself, or if a loose timber such as a chimney fills more than a quarter of it, there is only the edge, so that their own lines stay readable. The
  timbers keep off a chimney by some more; the edge is that of the hole that was asked for. The text is `ground/note/hole-<floor>-<opening>` by the numbers of
  the floor and of the opening. No later opening gets the number of one that a kept plan has named.
  *By hand:* from 2000;2000 to 4500;3000 the size is 2500 × 1000, and a room of 24.00 m² has 21.50 m².
- Names of the walls beside them and along them, where there is room. There is no north.
- **Rooms** with name and area, and a thin dashed line where the clear height under a roof passes 2 m and 1 m. A gap between walls that
  keeps a room open is named in the answer. See [rooms](rooms.md).

## Line widths

Outline of cut parts 0.18 mm, layer `LAYER` in DXF: with a wider pen the faces of a board of 15 mm would run into one at 1:50.
Edges below, door leaves and steps 0.25 mm; dashed lines 0.13 mm, layer `ABOVE`; swing of a door, line of travel,
break, dimensions and hatching 0.13 mm.

## Dimensions

All in millimetres, or with `units=m` as is usual on plans for buildings, see below. Outside, on each of the four sides, from the house outwards:

1. the openings of the walls that one sees from there: from the outer corner to the jambs. An opening is measured between the timbers, as
   it is made;
2. where the outer face steps back or forward, if it does;
3. the whole length.

A line that would say the same as the next one is left out. Every place is a corner of the walls as they are drawn, low walls and
walls askew included; nothing is worked out from their thickness. The same outlines decide which walls one sees from a
side. The corner beside an askew wall is where one puts the tape on outside: where the outer faces of both walls, as drawn, meet.
What is seen of one of the two over up to 300 mm there belongs to the corner and gets no size of its own, also where both walls are askew.
The whole length ends at the outermost corner that is drawn. Where a wall leans outwards the boards end blunt there, a little before
the faces would meet: about 5 mm at 20 degrees and 30 mm at 45 degrees.

Inside:

- lines across the rooms, as few as meet every inner wall once, with the faces of all walls they meet, layers included. They keep off
  doors and stairs if they can;
- along an inner wall with openings, and along any wall that ends free in a room, close to it: from the wall at its one end over the jambs to the wall at the other end.

At each opening stand its width and height, `1200 / 1200`, and at a window under that the height of the sill over the foot of the
wall: `BRH 900`, in English `sill 900`. They stand clearly nearer to their opening than to any other opening or wall, and never in a
row of dimensions. Where that is not possible a line leads from the opening to them; without room for that either they
are left out and counted. As no paper gives a scale above 1:50, the sheet and the answer then do not advise a larger
one: the answer names the command that measures in the drawing. A line over the title block explains these words, the height of the cut and the dashed lines.

**Metres and centimetres.** With `units=m` a length from 1 m up stands in metres with two decimals and a shorter one in centimetres, both
without a unit; the millimetres that remain are a small raised digit behind it: 2135 is `2,13⁵`, 885 is `88⁵`, 1200 is `1,20`, 5 is `0⁵`.
So plans for buildings are written in general drafting practice in Germany. Every length is rounded to the whole millimetre by
itself. It holds for all chains, the sizes at openings, sills, stairs and the height of the cut;
areas and the clear heights in a room stay as they are. A remark over the title block says how to read them, and the field `Measures` of
the title block too. The raised digits are characters of their own (U+2070, U+00B9, U+00B2, U+00B3, U+2074 to U+2079), so a DXF file needs a
typeface that has them. Lists, part sheets and workshop plans stay in millimetres.

Walls that stand askew to the others are drawn and carry the sizes of their openings, but no automatic chains. The answer names
those still without a chain and says how to add one on a kept plan: `measureview` / `ansichtbemaßen`. The same goes for a ground plan in a permit set.

The command uses the very same test of direction as the automatic chains. It measures **along** each such wall, from
outer corner to outer corner through both jambs of every opening, not along the edges of the paper. Without openings
there is one length. If the corners cannot be held by wall points within 0.5 mm, both ends of the built face count
instead and the answer says so. Between two rooms the line goes into the room with more space, from face to face.
Either face of a partition counts on the next call. A chain of just a door or the inside length of a room does not
stand for the outside chain. Both neighbouring faces at a corner must look away from the room. A built end within
0.5 mm takes precedence over a fixed distance. If an end no longer follows the corner after a change, the command
names the wall instead of adding a new point beside the old one. Where both built ends are identifiable the sheet
also says how far the end is from the corner. A wall made square again keeps its chain by hand; the command says
that it can be deleted when the automatic chain has returned.
Outside it goes beyond the automatic lines. Where there is no room the answer names the wall and what helps.
These are [dimensions by hand](drawings.md#measured-in-one-go); the automatic lines stay as they were.

## Scale

1:50 if that has room on A3, A2 or A1, landscape or upright; else 1:100, else 1:200. A paper that was chosen decides for itself. There is no list of parts: the
plans of the walls have them.

## Limits

Those of the plans, and 20 000 lines of its own, 2000 texts and 2000 dimension lines.
