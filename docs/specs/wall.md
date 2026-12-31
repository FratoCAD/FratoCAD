# Walls: layers, openings, framing (spec for `crates/frato-wall`)

Our own description of what the wall calculation does. Sources: the public manuals and the wall
sections of `workflows.md` (3.11) and `feature-inventory.md` (2.10), and the common practice of German
timber frame construction (Holzrahmenbau: Schwelle, Rähm, Ständer, Sturz, Brüstungsriegel, Plattenstoß
auf Ständer). No file, drawing or program of another product was used. The crate is a pure calculation:
it knows no session, no kernel and no window; the commands `wall.create`, `wall.opening` and
`wall.frame` store its input as data and turn its output into elements.

## 1. Coordinates

A wall has a base line from start to end in plan, a height, a side and a build-up. **The base line is
the inside face of the wall.** `Side` says on which side of the line (looking from start to end) the
body lies. Layers are listed from the inside to the outside; layer 0 touches the base line, the last
layer is the outermost.

Inside the crate every wall has its own coordinates `(u, t, h)`: `u` along the base line from the
start, `t` from the base line into the body, `h` up from the foot (`Wall::base` is the world height of
the foot). Every part has such a box (`wall_min`, `wall_max`) next to its exact frame.

**The upper edge.** Usually a wall ends level at its height. `Wall::line` gives it another edge: points
`(u, h)` from left to right, joined by straight lines; two points at one `u` make a step. Beyond its ends
the line goes on as it began and ended, for layers that reach round a corner. `Layer::line` gives one
layer an edge of its own, for example a cladding that closes the wall in front of a purlin. `Layer::fill` says what is between the
timbers of a layer; nothing is made of it (`u-value.md`). With
`Wall::gable_apart` the wall is built level up to its height, with its plates, and what is higher stands on it
as a second part with a bottom plate of its own. Of less than 400 nothing is made there, and an opening
across the level plate is refused. Where the line comes from (typed in, or from a roof) does not matter
here; for roofs see `roof.md`, section 5.

**The lower edge.** `Wall::foot` gives it a slope: one straight line through two places, from end to end, at most 85
degrees steep. The cheek of a dormer stands on a rafter like that. `Layer::bottom` counts upright from this line.
Where the lower edge meets the upper one the wall ends in a tip. A wall with a gable apart has no such foot.

## 2. Output

- **Member** (a beam): frame as in `frato-timber` (origin at the start reference corner, X along the
  length, Y across the width, Z up the section height), rectangular section, length, role, wall,
  layer, material, opening it belongs to. Studs have X vertical; plates, lintels, sills, blocking and
  horizontal battens have X along the wall. A flat plate has width 160 across the wall and height 60.
- **Panel** (a sheet): frame with X along the wall and Y up, outline as `frato_geom::Region` (holes for
  openings inside the sheet, a notch where the opening reaches an edge, several panels where it cuts the
  sheet in two), thickness along Z. The frame origin lies on the face from which the layer is reached,
  so the sheet fills its layer on both sides of the base line.
- **Connection**: `Butt` (the end of the guest lies against a face of the host) or `Notch` (the guest
  reaches into the host: one must be cut). The generator itself never makes parts that overlap, so
  `Notch` only appears for input the generator is changed to produce.
- **Junction**, **WallSums** per wall: gross area (base line length times height), openings, net area,
  running metres and volume of timber, sheet area, per layer too.
- **Keys.** Every part has a key `w<wall>/l<layer>/<place>` that depends only on its place: `stud5`
  (the fifth grid line from the grid start), `end-stud-start`, `bottom-plate0`, `top-plate2`,
  `o3/jack-left`, `o3/king-right`, `o3/lintel1`, `o3/sill`, `o3/above4`, `o3/below4`,
  `blocking0-2`, `junction-stud2-a`, `corner-stud-start`, `tip-end`, `batten-3-0`, `sheet-r0c2` (a sheet cut in
  pieces by an opening gets `-0`, `-1`). The same input gives the same parts in the same order, and a
  changed wall keeps the keys of everything that stays. Grid lines left of the start are `stud-m1`.
  Under a sloping edge there are also `top-plate1.1` (the second piece of a top plate), `post0`,
  `post0-left`, `foot-start-right`, `step-stud0` and `ridge-stud0`, see section 3. In a gable on a level
  plate `w1/g0/…` takes the place of `w1/l0/…`.
- **Cuts.** A member that ends under a slope is given as the shortest square-ended blank it can be sawn
  from, with the planes that take the rest off (`Member::cuts`). A plane that is the underside of a top
  plate names it, so that the cut can follow the plate. `Member::shape` is what is left, seen square to the
  wall, and `volume()` is exact.
- **Bevels.** Upright planes that take the slanting end off a member or a sheet at a corner that is not square
  (`Member::bevels`, `Panel::bevels`): the plane in the world, and its line seen from above. The blank and the outline
  reach out to the furthest edge, and so does `shape`; `Member::volume()` leaves out what the bevels take. In the model they are plane cuts with
  the keys `<part>/bevel/start` and `<part>/bevel/end`.

## 3. Framing layer, default rules

Millimetres. Stud 60 along the wall by the layer thickness across it (`stud_depth` may be smaller),
spacing 625 axis to axis, measured from the wall start (or the wall end, or a given grid line). The
grid line at the wall start itself is the end stud; lines that fall inside an end stud are dropped.

| Rule | Default |
|---|---|
| bottom plate, flat | yes, 60 high |
| top plates | 2, 60 high each |
| end studs | yes |
| king stud (full height) beside each opening | yes |
| jack stud (carries the lintel, from the plate to the underside of the lintel) | yes |
| lintel | 2 timbers 60 x 160 on edge, flush with the two faces of the layer; one in the middle where two are wider than the studs are deep; or flat, no wider than the studs |
| sill timber | 60 thick, flat, between the jacks, top at the sill height |
| short studs above and below openings on the grid | yes |
| blocking | none at fixed heights; one row at every horizontal sheet joint |
| corner stud with nailing base | yes |
| minimum clear distance | 50; a grid stud closer than that is moved away, or dropped if no field gets wider than the grid by that |

Studs stand between the plates: bottom at `plate + h0`, top at `wall height - top plates`
(2320 long in a 2500 wall with the defaults).

**Openings.** An opening has a position (from the wall start to its near edge), width, height and sill.
A sill of at most the bottom plate means the opening reaches the floor: the bottom plate is cut out
between the jacks. Otherwise the sill must leave room for the sill timber; the studs under it are
short studs. The lintel lies over the jacks, from king to king (opening plus two jack widths); with
no jacks it spans the opening. Grid studs inside the span of the lintel become short studs above it
(they run from the lintel to the top plate); those that also lie between the jacks and have a sill get
a short stud below it. Studs shorter than 100 are not made there, nobody can nail them: where less is
left between the lintel and the top plate, the lintel is that much higher (180 instead of 160 over an
opening that ends 180 below the plates), and the sill timber grows down to the bottom plate in the same
way. Of lintel timbers that lie flat on each other the upper one grows. Under a slope the lintel stays as
it is, and the studs over it end where they would be shorter than 100. A grid stud that straddles the
edge of an opening, or stands in a king or jack,
is dropped.

**No field is wider than the grid**, from the middle of one upright to that of the next, at the foot, under the plates, over and under
openings. Where a grid stud was dropped and the two beside its line are further apart than the spacing, a stud stands aside from the
line, no further than it has to and 50 clear of the others where that is possible. It keeps the name of the line it stands for
(`stud5`, `o1/below4`), with a `b` if that is taken. The same holds for upright battens.

 Kings that would come closer than the minimum clear distance to an end stud or to a
neighbour's studs are dropped (the neighbour does their work). Jacks may not touch anything: that is
refused.

Sheets and battens end at the opening, unless it says for their layer how far they reach into it at the start, the end, below and
above (`reaches`; up to 1000, negative stays back). So they cover the frame of a window, or make room for boards around it, see
`window.md`. The framing knows nothing of this. At least 1 of the opening stays open in every layer.
Under an opening that goes down to the foot of the layer, no piece lower than the smallest strip is made this way: nothing is behind it.

**Under an upper edge that is not level** everything follows it:

- *Top plates* lie in the slope, one piece for each straight stretch, mitred where two slopes meet and
  plumb at steps. Their thickness is square to the slope. No plate is shorter than 50, and every row reaches from
  end to end. Between two slopes each row is shorter than the one above: where one would get less than 50, the plates beside it
  are mitred with each other and sawn off along the edge. The same goes for a short stretch that falls to the end of the wall.
  Any other stretch shorter than 50, in a step or a valley, is taken by what is beside it and not higher. How little the edge
  would lose by it does not count: ten metres between two slopes of 0.2 degrees have plates of their own.
- *Studs* run up to the lowest plate and are cut to its slope. Under a ridge stands a stud of its own,
  half on each side, cut from both.
- *A purlin that lies in the wall* is a short low stretch, up to 300 wide. The plates stop beside it; under
  it stands a post as wide as the purlin, and beside it a stud on each side that carries the ends of the
  plates. Is there no room left between two of them, they are one. At the end of a wall the purlin lies on
  the other wall, and only the stud on the inner side is added.
- *At any other step* a stud stands on the higher side.
- Over an opening these stand on the lintel. If one would hit a jack or king, that one does its work.
- *Noggings* end at the slope and are cut to it.
- *An opening* may be as high as the plate at its lower corner lets the lintel be.

**On a lower edge that slopes:**

- *The bottom plate* lies on the slope, plumb at its ends or cut to the upper edge at a tip. The top plates end at it.
- *Studs*, also those beside and below an opening, stand on it and are cut to its slope.
- *Noggings and battens* end at the slope. The lowest batten lies along it.
- *An opening* needs its sill timber above the plate. A door is not possible.
- *Sheets* are cut along the slope.

**Properties kept for any wall:** no two members of a layer overlap; every upright member stands between
the plates; the distance between the middles of neighbouring upright members never exceeds the spacing (apart
from the openings themselves); sheet joints lie on studs.

## 4. Sheets

**How long a sheet is.** Sheets are 1250 wide and stand (the long side up) or lie. If nobody gave a length, each layer of standing sheets of a
new wall takes the shortest one that covers it from its lower to its upper end, with what reaches over the edge of a floor: 2500, 2800 or 3000
(`LengthBy::Wall`). Where somebody gave the material sheet sizes of his own in the drawing, those as wide as the sheets of the wall count
instead; the sizes in the shipped table do not, as they are examples and no stock. If none covers the layer, the sheets are 2500 long (or the longest there is,
if the material has none of 2500), and under a level edge no piece is lower than 400: the last joint moves down, with its blocking.
Under a slope the last piece is as high as it comes out. Lying sheets are 2500 long. A length given with `sheet_length` stays
(`LengthBy::Hand`), and so do the 2500 of walls from drawings that say nothing of it (`LengthBy::Unsaid`). A group of details hands on
a length that somebody gave.

Joints lie on a grid that starts at the wall
start, the wall end or a given line, and the joints of every second row move by 625. Rows start at the
layer's bottom; a leftover row or strip narrower than 100 is avoided by moving the last joint. A
vertical joint lies on a stud of the wall's framing layer: it moves to the nearest stud axis at or
before the grid position, and from there the next sheet is again at most one sheet wide. If the grid does not fit
to the studs at all, as under a roof or a floor with timbers evenly spaced, the row goes on with whole sheets and does not come back to the grid with a short one. If the first joint has no stud
before it but the one at the edge, it goes to the next stud after it, so that the joints of two rows never lie above each other. A joint also
needs a stud behind the whole sheet: a stud that exists only above or only below a window does not
count; a short stud that exists on both sides does, and so does a lintel that reaches the plate. A lintel that lies 10 or more behind
the faces of the studs, as the single one of a thin wall, holds no joint: the joint goes to a stud beside the opening. Is the opening
too wide for a sheet to span it, boards on both sides pack the lintel out (`o1/lintel-inside`, `-outside`, named Futterholz / Packing, as they carry nothing), and the joint lies there.
Openings are cut out of every sheet. A joint that would leave less than 50 of a sheet beside, above or
below an opening goes elsewhere: rows end lower, a vertical joint takes another stud. Where rows of
sheets meet, the framing gets a row of blocking, unless the joint lies on a plate or a row is there
already. Close to a plate, the row lies against the plate. Behind such a joint a nogging may be as short as 50; a narrower gap needs none. In rows at a fixed
height and behind the end of another wall none is shorter than 100: it would split when it is nailed.

**Boards** (*Schalung*, a layer of its own kind) are 160 wide and at most 5000 long. They lie across the studs, with joints
on studs and every second row moved by 2500; on level battens they stand, without joints on purpose. The last one is not
narrower than 40. The rules for sheets do not change them, and the framing gets no blocking for them.

Under a sloping edge sheets are cut to it, on the same grid. A purlin in the wall cuts a row that lies above its underside in
two stretches, and each of them has a low or a high end like the row itself. No sheet shows less than the smallest strip there, along the
wall or upright: where a joint leaves less at the end of a stretch, the sheet beside it covers that too, if it is wide enough;
the joint then lies in the gap that the purlin leaves, or falls away. Is that sheet too narrow, the joint goes to the nearest stud where both
sides are wide enough, not over a joint of the row below if there is another. Under a roof so low that no stud stands there, it lies free. Where only a tip would stand over a joint between two rows, as beside
a ridge purlin under a steep roof, that joint moves down by whole millimetres until the tip is as wide and as high as the
smallest strip. Tips and slivers under 10 are not made.

**Beside a step the edge is level where less than 100 would rise** (`Edge::tidy`), as between a foot purlin and the outer face of the
cladding. The layers of the eaves wall end at the same height, the underside of the purlin, along their whole length, and a tongue
of sheet that is so narrow would only break off. A window beside the end of a wall has nothing to do with this: the sheet goes
around it in one piece.

## 5. Battens

Horizontal or vertical strips of a given width and spacing, one flush at each edge. Where an opening
is in the way they are cut into pieces; pieces shorter than 100 are not made. Under a sloping edge the
last horizontal batten lies along the slope, and vertical ones are cut to it.

No field between two battens is wider than the spacing. One of the grid that lies too near to the one at an edge (less
than 20 between them) moves aside for that. If it finds no room, all between the two at the edges are spread evenly, with
one more if needed. This happens only with a spacing under twice the width plus 40. If they would then lie too near to each
other, the grid stays and a note gives the width of the field.

## 6. Junctions

Found within a tolerance (5 mm): two wall ends that meet are a **corner**; the end of one wall in the body of
another, or at either face of it, is a **tee**. Only walls of one storey (same foot height) meet. Two
that would meet but for their feet are not cut. If they share more than 1 mm of height and of length, as
built and under the real heads, `overlaps` gives the pair, how deep the one end stands in the other wall and
where it has to end. The session says it when that is new or has changed. Openings are not looked at. Who
runs through at a corner is given (`RunThrough`) or the wall that comes first in the list.

Any number of walls may end at one point. Two of them that go on in one line, on the same side of it and equally
thick, are one wall that the others end at. Otherwise the two that come first in the list are the corner. The others
are tees at the walls whose side they stand against.

Nothing of this is refused. Where walls can be meant in two ways, `Junction::doubt` says so, and the command has a
note with what was assumed, once: more than two walls end at one point and others could be the corner; two walls
end each in the body of the other (one of them runs through, as at a corner, and the other is a tee; with a
`RunThrough` there is no doubt).

**Every layer goes round the corner to its partner** in the other wall: framing to framing, and from there outwards and inwards sheet
to sheet, battens to battens. Layers without a partner count to the partner nearer to the framing, so walls of different build-ups close
as well. Layer and partner fill the depths `from` to `to` of their walls, each its own. Seen from the corner of the inner faces, in the
direction of the wall:

| | wall that runs through | wall that butts |
|---|---|---|
| **corner of a room** (the bodies lie away from each other) | out to `to` of the partner | against the partner, at its `from` |
| **corner where the bodies overlap** (the inner corner of an L-shaped house) | ends at `from` of the partner | begins at `to` of the partner |

Seen from above, each layer is one ring around the room, without a gap and with nothing in it twice. With 15, 160, 15 and counter battens
of 40 the outer sheet of a wall that runs through ends 190 behind the inner faces, flush with the outer face of the other one's sheet,
and not 230.

**The edge of every sheet at a corner has at least 30 to nail on.** The wall that runs through gets a **corner stud**, 60 wide, that
reaches 30 past the corner into the room (`reach`). Behind thick inner layers it stands further out, so that it begins at the edge of the
sheet. Where the edge of another sheet on the framing has less, a further stud stands behind it (`corner-stud-start2`). At a corner
where the bodies overlap the wall that runs through gets a pair of studs behind the framing of the other one, as at a tee, unless
`corner_nailing` is off. Has a stud of a tee no room there, because an opening is near, it stands beside what is in the way or right behind the framing of the other
wall. Neither is needed where other studs fill 30 or more of its place, or of the 60 right behind that framing. If there is no room at all, a note names both walls.

*One case the timbers of the walls cannot hold:* where the other wall has a thick layer, such as a soft board of 60, right on its framing, the outer sheet of the
wall that runs through goes round it and stands past the last timber of both walls by that thickness. By more than 50 a note says so, with the millimetres.

**Corners that are not square** (`oblique.rs`). The *turn* is how much the second wall leaves the direction of the first:
0 for one line, 90 at a square corner, 45 where the room has a corner of 135 degrees. Every layer ends in an upright plane
that stands askew in the wall:

- *Turn up to 60 degrees*, and half a degree more, so that all corners of a hexagon with rounded points are alike: the corner is halved.
  The plane goes from the corner of the inner faces through those between the partners to the
  corner of the outer ones, so it bends where the build-ups differ. With equal build-ups it is the bisector. If the caller
  said who runs through, it is halved only up to 30 degrees (and that half), because the plates of that wall would end in tips there half a
  metre long and more.
- *Sharper, or said:* one wall runs through. Its layers go out to the same sides of the other wall as in the table and are cut along
  them, and the other wall ends against its side. Where the bodies overlap, the wall that runs through ends at the inside face of the
  other one.
- *Turn under 5 degrees* is a wall that goes on with a bend. Both walls end in the plane that halves it, every layer at its own depth, also
  where the build-ups differ: framing need not meet framing then, as in one line. (Round the corner from partner to partner the plane would
  run 2.3 m along the wall at a bend of 1 degree and framings that lie 40 apart.) It is a halved corner in everything else. It goes before other corners at the same
  point, as one line does. Where a third wall runs through between the two and comes out on both sides of them, both end at its sides. The same if it
  goes up to their other face and is the one that runs through, or if the caller said so. One that only ends in them, however deep, ends at their faces
  and leaves the plane between them closed.
- *One line* are two walls whose square ends would leave less than 0.5 mm open at the face, or lie less than that in each other: up to 0.09 degrees at a
  thickness of 315, 0.14 at 200. No saw cuts to so little. There is no corner and both ends stay square; where they would lie in each other by more
  than 0.05 mm, each gets its half of that shorter.
- *Over 160 degrees* the walls fold back, and that is refused.

What stands upright (studs, upright battens) keeps to where the layer has its full thickness, so the grid does not
depend on the tip. Plates, lying battens and sheets run out to the tip and are cut along the plane. The end stud gets the
slanting side itself: its blank is wider by the thickness of the layer times the tangent of the angle, for 160 at a halved corner of
135 degrees by 66.3. If it became wider than 2.5 times its section, it stays as it is and a timber of its own fills the tip
(`tip-start`, `tip-end`). A halved corner needs no corner stud: both end studs have their full width at the inside.
The rules of a corner ([details.md](details.md)) hold at any angle. At a halved corner `studs` and `gap` are for both walls, and `base`
and `reach` for none.

**Tee.** The butting wall goes up to the face on the side it comes from, whichever side the base line of the other wall
is on: drawn to the base line through the body, it gets shorter by the thickness. Where two walls stand in the way, it
ends at the face that it reaches first. In the inner corner of two walls, slight bends included, each of its faces goes up to the wall in front
of it, so that no layer lies in either wall. Over an outer corner that is a slight bend likewise. A layer is sawn in one plane, so the one that stands over the bend
itself leaves a wedge there, at most a quarter of its length on the walls times the sine of the bend. Its base line and with it the places of its openings stay as drawn. A wall that
arrives at an angle is cut along the face, as at a corner. The
wall that is hit gets two studs behind the end stud of the other one, that reach 30 past the edges of its framing on both sides, so that the
sheets in both corners have that to nail on; one stud if there is no room for two. Where an opening or its own studs are, they are left out, and at an opening a note
says so.

**When a wall changes its place** (session, `neighbours.rs`), its side or its thickness, the ends that stood at it go
with it, in the same undo step and whichever command it was. Such an end moves along its own wall: to the new base line, if it was
at the base line, as at a corner; to the new face, if it was at the face; otherwise it stays as deep in the wall as it was.
Openings and upper edges of a wall that gets longer or shorter keep their place in the building. A wall whose two ends
move alike goes along as a whole, with its openings. The answer names these walls with their new and old lengths.

A wall stays as it is, and the answer says why, if it runs in the direction of the changed one now (up
to 20 degrees, where a small step would make it much longer), if all of it lies behind the changed one now, or if it could not be built like that, such as with an opening
that lies beyond its end. Two walls that met before and do not any more are named as well: one was made too short, moved away or
put at another height. The changed wall itself has the ends that it was given, with one exception: if it lies beside its old line now,
in the same direction and with both ends equally far aside, it ends at its slanting corners where the neighbours meet it now. So the front
of a bay that goes further out gets shorter, and the answer says so. How long it is given does not count.

After `modify.move` of a whole wall, check both the ends moved and the ends left behind at that wall.
Compare each end with the nearest wall face on its storey before and after the move, even across a step
where the wall number changes. Report each gap beyond 5 mm that grows by at least 1 mm, even if both
ends come free and the room check can no longer identify the partition. Ignore existing passages (600 mm
or more). Name the end even when no distance is available. Otherwise give both walls and the shortest distance
between the built faces. Point to `wall.edit` for setting that end on the other wall and remind the reader
to check the foot and top against floor and ceiling. At a skew wall the distance is not necessarily the
length to add. The note does not change the fit.

An end that is drawn back but still lies in the wall beside it belongs to the corner: that wall goes along if this one goes aside.
Drawn back further it has left the corner. The other wall stays where it is, and the answer names the two if they do not touch any more. It names them too, and
the one that stayed behind, if they still touch but the end of neither lies on the line of the other, so that a corner has become a tee.

**What was edited before counts through the drawing only.** Nothing is remembered: all parts follow from the ends, heights,
sides and layers that the walls have in the drawing, and which walls are neighbours is asked of the drawing as it is when the command comes.
Two ways to the same values of one wall can still leave its neighbours in different places:

- If one command takes a wall away from its corner and the next one puts it back beside its old place, the neighbour stays where it is, for the
  two had parted. In one step it would have gone along.
- At slanting corners a wall that went aside gets the length that fits there, not the one it was given. The same command once more
  finds it in its place already, so that it only gets the length: then it has the one that was given.

What stood or lay on a wall that went aside stays where it is: floors, roofs, and walls right above, through one floor at
most. One note names it with the line that brings it along: `house.settle` for what lay or stood on the wall at a known distance (`floor.md`,
section 7, "What lies on a wall goes aside with it"), and where that does not do it, as after a turn, `from_walls` for floors and
roofs and the new ends for a wall that had the same ends (`left_behind` in `lifting.rs`). With `take_along` it goes along at once. A roof that stands on a floor over the wall counts as well. Floors and roofs
get such a command only if they had the outline that the walls give: one over a part of the house would get all of it.
Things further up stand on what stays and are not named.

## 7. Refusals (each in German and English, `WallError::german`)

Not a number or out of range; duplicate id; opening unknown wall; wall shorter than two studs; wall too
low; no layers; layer without thickness; unusable rule (stud width, spacing, plates, lintel, sheet size,
...); opening beyond the wall; openings that overlap or touch; opening too high for the lintel; sill too
low (neither floor nor room for the sill timber); opening too close to the end;
opening across the plate under a gable; an upper edge that runs back or has more than 500 points; a lower edge that is
steeper than 85 degrees, or slopes under a gable that is apart;
lintel wider than the stud depth; framing depth larger than the layer; corner that folds back; blocking outside the plates; more than 4000 parts in one layer of a wall
(60 000 in all, sheets included); more than 500 walls, 200 openings in one wall (5000 in all),
16 layers.

## 8. Parameters of the commands

German labels in the order the window asks them; all lengths in mm.

**`wall.create` (Wand zeichnen).** 1 Anfangspunkt, 2 Endpunkt, 3 Höhe (2500), 4 Seite der Wand
(rechts / links der Linie), 5 Aufbau (a named build-up, or the layers in a dialog: Name, Dicke,
Material, Art: Ständerwerk / Platte / Lattung waagerecht / Lattung senkrecht / Folie oder Dämmung;
Versatz unten, oben, am Anfang, am Ende), 6 Fußhöhe (0), 7 Name, 8 Wer läuft an Ecken durch (die erste
Wand / diese Wand).

The group of details, or layers, stud width and spacing of a new wall that nobody says otherwise come from the settings (`settings.md`, "What new constructions are made of").

**`wall.edit` (Wand ändern)**, for the upper edge: *Oberkante* (waagerecht / bis unter das Dach), *Höhen
entlang der Wand* (`2500; 5300; 2500` spreads them evenly, `0: 2500; 3000: 5300; 6000: 2500` puts them at
distances from the start), *Rähm waagerecht, der Giebel steht darauf*, and the number of the roof if the
wall stands under several.

**`wall.opening` (Öffnung).** 1 Wand, 2 Art (Fenster / Tür), 3 Lage (Abstand vom Wandanfang bis zur
nahen Kante; the window may offer Bezug: Anfang, Mitte, Ende), 4 Breite, 5 Höhe, 6 Brüstungshöhe
(Fenster 900, Tür 0). Changing or deleting an opening is `wall.opening` on its number; the frame is
rebuilt by `wall.frame`.

**`wall.frame` (Ständerwerk).** 1 Wände (selection, default all walls), 2 Ständerbreite (60),
3 Ständertiefe (Schichtdicke), 4 Ständerabstand (625), 5 Rasterbeginn (Wandanfang / Wandende /
Rasterlinie mit Abstand), 6 Schwelle (ja), 7 Anzahl Rähme (2), 8 Randständer (ja), 9 Öffnungsständer
(ja), 10 Sturzständer (ja), 11 Sturz: Breite (60), Höhe (160), hochkant / flach, Anzahl (2),
12 Brüstungsriegel: Dicke (60), 13 Kurzständer über und unter Öffnungen (ja), 14 Riegelhöhen (leer),
15 Riegel an Plattenstößen (ja), 16 Eckständer mit Nagelbasis (ja), 17 Mindestabstand (50),
18 zu nah: verschieben / weglassen; then the sheets: 19 Plattenbreite (1250), 20 Plattenlänge (von selbst, section 4),
21 stehend / liegend, 22 Plattenraster beginnt (Wandanfang / Wandende / Rasterlinie), 23 Versatz der
Reihen (625), 24 kleinster Streifen (100), 25 Stöße auf Ständern (ja); and the battens: 26 Lattenbreite
(60), 27 Abstand senkrecht (625), 28 Abstand waagerecht (500); `storey_lap` and `storey_lap_on` (`floor.md`, section 7). The command runs `frato_wall::build`
for the whole set, replaces the parts of the walls by key (keeping numbers of parts with the same key),
gives them the wall's group and creates the connections as joints that the model supports.

**Drawings from before these rules** keep their parts as they are saved. A new name, storey, material or language, a remark, or a value that was
there already works nothing out anew. When a wall really changes, it is worked out anew, and so are the walls whose corner or tee it touches, and further ones only where
their old parts would lie in the new ones of such a neighbour; all others of the set stay as they are (`partly.rs`). A note names the walls that got parts by the rules of today, and how many. Then the rules of today hold: layers go to their partners, corner and tee studs reach 30 unless a rule of the
drawing says otherwise, no field is wider than the grid, corners up to 60.5 degrees are halved. What was changed by hand on a part stays with
the part of the same key; the file keeps these changes, not a version of the rules. When only some parts are turned, the answer names those that went from inside the wall to outside its length, thickness or height, and the wall that stayed behind.

## 9. Limits and open points

Walls are plumb, openings are rectangles in the wall's plane, one framing layer is treated as the main
one (corners, tees, sheet supports). No round or arched openings, no
different thickness over the length of a layer, no stacked openings (over each other they are possible
where the gable stands on a level plate and one of them is in it) and no floor or roof elements. Which
rules apply at corners, tees, windows, doors and ends, and details that are drawn once, are in
`details.md`. Stud sections other than rectangles are not supported. Sheets without studs behind them
may leave narrow strips beside an opening.
