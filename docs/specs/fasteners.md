# Fasteners

Rows 23 and 24 of the gap table in `workflows.md`, section 5. The carpenter gives two points, or a
point and a direction. A bolt, screw, dowel, threaded rod or only a hole goes through every timber on that line,
with the right hole in each, the right length, washers and nuts, and it is counted in the list of hardware.

## What a fastener is

A joint of its own kind (`JointParams::Fastener`), so deleting, copying, mirroring, undo, issues, presets and
`joint.edit` work as for every joint. One joint holds one fastener or a field of up to 500 equal ones.

| Data | Meaning |
|---|---|
| `elements` | the timbers it goes through, found when it is placed; the first one carries it |
| `axes` | start, direction and the steps of the field, in the frame of the first timber |
| `parts` | kind, diameter, length, holes, washers, countersinks, steel plate, slotted hole |
| `least` | how many timbers each fastener of the field goes through at least |
| `limited` | true if only the selected timbers were meant |

What is not given stays open in the file and follows from the kind and the timbers, so a length that was not typed
follows when a timber gets thicker.

## Which timbers it goes through

The axis is cut with the blank of each timber, including what trims and tenons add to its length, less the cuts of
all other joints. That is done with the exact shapes, not with a mesh and not with the kernel, so it costs little.

- Other fasteners and bores are left out of this: two bolts must not depend on each other, and a hole that is
  there already must not hide the wood around it.
- The timbers are looked for when the fastener is set or when its place, kind or length is given again. Wood that comes to it later
  gets no hole by itself; `model.check` says so and names the line that bores it ([checks.md](checks.md)).
- A timber counts if the axis runs through at least 1 mm of its wood after `start` and, with two points, before
  `end`. It is then gone through as a whole, also where it lies before the start or after the end: the two points
  say which timbers are meant, not how long the hole is.
- A screw, dowel or bore whose length is given by hand reaches only the timbers its tip gets to.
- Air between timbers is allowed and counts for the length. If a partner moves beyond the tip, report
  the full gap to it, even when the screw ends in the gap: 120 mm top timber, 10 mm recess and 160 mm
  screw leave 50 mm beyond the first timber; after a 90 mm move the gap is 90, not 50 or zero.
  A notch beyond the tip in the same timber that holds the tip is not such a gap.
- The axis decides. One that lies in a face (to a millionth of a millimetre, on either side) counts as inside, also in a cut or in a notch, so a turned house has the same fasteners; a timber that only the edge of the hole would
  graze is not cut. Where a notch has taken the wood at an outer face, a line in that face goes through nothing.
- With `only_selected` only the selected timbers are looked at; `joint.edit` with that value keeps to the timbers it
  has, and to choose others it is switched off and on again. The command has no parameter `elements`, because
  that falls back to the selection everywhere, while a bolt is to go through every timber it meets.

Placing is refused if there is no wood on the line, if one fastener of a field hits nothing, or if a plate cannot
work. A fastener that goes through more than five timbers, or has more air than wood between the first and the last,
is made, and a note gives its length, the number of timbers and the air, and says how to limit it. One that gets more air than wood when a timber moves is named by a note as well. Later changes never delete anything: a timber that is no longer met gives an issue in words, and the others
keep their holes.

**Moving.** A fastener belongs to the place where its timbers are joined. If they all move as one piece, it goes with
them. If only some of them move, are lengthened or get another section, it moves by as much as the joint between
them does (for a guest on a host: the place where the axis of the guest meets the side of the host), the nearest one
if there are several; without a joint, by as much as the crossing of their axes; if they do not cross either, with
its first timber. A screw beside a cut (`fastener.crossings` on a ridge purlin) goes to where that place is now. With another section only the share square to the fastener counts. Making the first timber longer
at its start does not shift the fastener. Splitting and welding find
the timbers again among the pieces. For a screw count only pieces reached by its previous shaft,
even when its length was chosen automatically. A saw cut beyond the tip must not lengthen the screw.

When either timber moves or changes section, a bolt through the old middle of the bearing goes to the new middle. This
includes the uncut partner and a cut carried along by its timber. It holds for a bolt set by hand and after opening a file.

When only a cut is added, changed or removed, only an individual bolt known to have been set by `fastener.crossings` follows
the middle between its two timbers. Giving the position by hand ends this link. Undo remembers it; the file does not
distinguish an automatic bolt from one set by hand in exactly the same place. After opening a drawing the bolt therefore
stays put on a change of the cut alone. A hole that now opens at a side or an end is named by the command and stays in
`model.check` under `joint`.

**When a timber goes** (`frato-timber/src/remains.rs`), deleted by hand or because a wall, floor, roof or stair does not need it any more,
a fastener, a bore (`joint.drill`) and a notch go on in the timbers that are left: the same lines, the same sizes, the same joint. If the timber
was the first one, whose frame holds the axes, the next one takes them over. A joint goes when what is left makes no sense: a bore without
wood, a fastener that would hold one part where it held two, a notch without its host or its guests, and every joint of two timbers. The
note about it names the timbers that lose their bore or cut with it, five by name.

Nothing is seated anew, so no hole gets deeper or wider than it was:

- A screw goes as a whole when the timber with its head goes, or the one in which its tip stands. In a row that goes for each screw: the
  joint stays if at least one of its screws keeps both and none of the others would find its head in another timber. Those whose tip is
  in the air then are told like every fastener that misses a timber. A dowel of a given length goes with its first timber.
- A bore of a given length ends where it did, so it gets shorter by the timber in which it began.
- A countersink, a slotted hole in the first or the last timber and a steel plate go with the timber that has them. A plate stays where it is otherwise.
  If the bolt stays without its plate, the answer names the joint and the timber that took the plate with it.
  If some screws of a field hold fewer timbers, also after cutting the timber or changing a wall, roof or floor,
  the answer names those screws in one line, counting from one along each row, then the next row.
  For more than five on one timber it gives their total and the first five numbers.
- Bolts, rods and dowels that go through are as long as the timbers that are left need.

The hole of a peg goes with its joint; with a tenon only if it goes across it and touches it. One along the tenon stays in the other timber.

**When a wall or the like is worked out anew**, a row in its timbers keeps its place in the world. A row is what has more air than wood between
its first and its last timber, or whose timbers neither are joined nor cross. What is at a joint or a crossing is no row: a screw, bolt, dowel,
rod or bore there goes along with the joint or the crossing, however short the way is, also if it would still find the same timbers at the old place. A row
goes along with its first timber only if all of its timbers went as one piece, or if fewer of them are met at the old
place than where the first one took it; a screw also if its head or its tip would be in another timber at the old place. If that is so at
both places, a screw of a row goes and a note says so. If a row went along and the wall as a whole did not, a note names the row and the
millimetres.

**New timbers on the line** (`passed_by.rs`) of the same wall, floor, roof or stair are not bored by themselves. The command that made
them names the row, the timbers and the line that takes them in: `joint.edit` with `add` and their numbers. It takes in the timbers that
are named and no others, whether those of the row were chosen or not. A timber that has a hole on the same axis from another joint is left out if
that goes all through it and is no thinner than the row. `model.check` reminds of them where a row takes every timber on its line.

**New crossings** (`refastening.rs`). If the wall, floor, roof or the like gets new timbers across one that stays, their crossings get the
fastener that the others on this timber have, set as `fastener.crossings` does it: before the change every crossing of this timber with
those of the same name had one, made by hand, all with the same values, square to the timber or plumb. The new timbers belong to one
construction, and the one that stays to the same or to none. One note counts what was set, with size and timbers; what does not fit is told with the reason, as there. It is one step with
the change. If any crossing that is fastened in this way elsewhere in the same construction was left out or has something else, somebody decides by
hand: then nothing is set, and one note counts the new crossings without a fastener and gives the line that sets them. The same if most of the others
are fastened, but not with exactly one in the middle: two each, or one that was moved aside.

- Timbers that cross the lower one on one line are one crossing, as for `fastener.crossings`. A new crossing with fewer or more timbers than the others is only told.
- On a ridge purlin each rafter is a crossing of its own ([frames.md](frames.md), "Beside a cut"). Up to 0.7.0 one screw went down through the joint of both rafters into
  the purlin, and another one lay across in it. They stay where they are. The one into the purlin counts as the fastener of both rafters, so new rafters get one each.
- Rafters that are halved at the ridge cross each other. Such pairs of one name are one group, whichever timber is new.
- The lower or the upper timber can also be one that belongs to no construction, such as a girder under the joists or a purlin drawn by hand. Its crossings are judged apart from those
  that the construction has of its own: what was left out on the one does not stop the other.
- If a fastener is at a new crossing already but holds only some of its timbers, nothing is set beside it, and a note says so.
- Not covered, neither by the note nor by the check: hangers, brackets, steel plates and slotted holes at the others, a new lower timber (a further purlin), and fasteners
  through three timbers of which none is crossed by all the others.

Rows are only told, as above.

**What stays behind** (`stayed.rs` in both crates) is only told; nothing moves by itself. After a change of walls, floors, roofs and the like:

- Fasteners made by hand whose timbers changed: what they complain about and did not before, such as a timber that they do not go through any more.
- Air: if the timbers of a screw, bolt, rod or dowel lay against each other before and there is more than 1 mm of air between them now, a note names them with the
  largest gap. The joint is marked (`strained`, as for joints that are too deep), so `model.check` finds it also after saving and opening. The mark goes when the air
  does or when the joint itself is changed. After a move by hand it is marked too, but told only if there is more air than wood, as above. Bores and the pegs of tenons are left out.
- Free timbers, which belong to no construction: those that stayed where they are although a timber of the construction moved or turned at the joint they share. One
  note counts them by name, and its button chooses them. A timber that only got longer did not move. With a joint that cuts the free timber to fit, such as the
  tenon of a post under a purlin, only what goes across the free timber counts, as its end follows by itself. A bracket or a hanger cuts nothing, so with them every way counts. Braces and posts that went along are not in it.
  If the purlin went out of the plane of post and brace, a note names the braces that do not meet their timbers any more, and does not count them among those that went along.

**Changing.** `joint.edit` looks for the timbers again if the place, the field, the kind, the length or
`only_selected` changes, or if the start is given, even the same one; other values keep them. So after a new timber
was pushed under a bolt, giving the start again is enough. If the new place hits nothing, the change is made, the timbers stay as they were and the issue
says what is missed, so that typing can pass through such values. A row that finds wood but no longer goes
through one of its timbers, with all of its fasteners or some, stays changed as well; a note names the timbers and the new length.

**At every crossing.** `fastener.crossings` finds the places itself: one fastener wherever chosen timbers lie across each
other ([frames.md](frames.md), section 2).

## Pegs through tenons

`joint.pegs` puts wooden pegs, or only their holes, through every tenon between the chosen timbers; with a single timber chosen,
through all of its tenons. They are fasteners of kind `peg` or `bore` like any other: one joint for each tenon, which goes with
its timbers and is changed with `joint.edit`. Where timbers cross or are lapped, `fastener.crossings` with `kind=peg` does the same.

A wooden peg (Holznagel) is not a steel dowel (Stabdübel). It reaches from face to face, without rounding to stock lengths.
Only newly set pegs store `kind: "peg"` and require version 8. An old dowel without a plate that crosses and touches a tenon
counts and reads as a wooden peg, without rewriting the joint. A dowel in a lap or through a plate stays a dowel.
The hardware list says how many empty holes cross tenons. Running `joint.pegs` fills these where they are, at their own
diameter, naming any difference from the request. It does not drill another hole there. Holes larger than the largest
usual peg (20 mm) and rows that only partly cross the tenon stay empty. Both commands say why. Asking for a dowel
across a tenon tells how it will be counted; either kind releases it.

When rebuilding a canopy, timber-framed wall or floor, new tenons get the same pegs if all the old tenons
of that kind in that construction have the same number, diameter, length setting and spacing. The answer counts
the new pegs and names new tenons without pegs. A peg taken out by hand does not come back. When a tenon goes,
its pegs and their empty holes go with it, even when the timbers are taken out after the joint.
A rip can put part of a pierced cheek in a third timber. The saw records it among the pieces of the joint.
Every timber on the shaft must belong to the same tenon or be a known piece of one of its timbers. Two mortises
for the same guest at the same shoulder after a rip count as one. A pin that also joins another sill does not
belong to the tenon. If a rip turns the joint into separate cuts that stay in the wood, the peg or hole stays too.

- They go square to the flat side of the tenon, whichever of its two sizes is the smaller one, through both cheeks of the mortise, side by side along the width of the tenon.
- Without `spacing` their axes are 4 diameters apart, or less if the tenon has no more room, but never less than 2.
- Around every peg stays as much wood as it is thick: their axes are 1.5 diameters away from the edges of both timbers, from the
  shoulder, from the nose of the tenon and from its narrow sides. These are our own limits, the same as in
  timber-framed walls, and no proof. If a change of the timbers or of the
  joint leaves less of the tenon beside a peg, a note says how much, and `model.check` keeps it as a find until there is enough again.
  The holes that a timber-framed wall sets itself count as drawn, also after `timberwall.edit`: a find comes only when somebody
  changes a timber or a joint by hand and less wood is left than before.
- Without `diameter` they are 20 thick, and 16 in a tenon that has no room for 20; the answer says once in how many. A named diameter is never changed.
- They stand in the middle of the tenon. Where its heel leans (`tenon_direction=flat`), that is the middle between the lines 1.5 diameters away from heel and toe, at the depth of the peg, [tenon-end.md](tenon-end.md), section 5. If there is another fastener or too little wood, they go aside in steps of half a diameter, then
  towards the shoulder or the nose.
- Left out, each reason in a message with the names of the timbers: a tenon through which a fastener goes already, one that is too small, one
  without a place, one whose peg would have to go through a third timber, and one that lies across the timber with the mortise, where
  a peg would run along the grain from end to end. If none is left, the command is refused.

A hole in the tenon that is set nearer to its shoulder, so that the peg pulls the joint tight, cannot be made: a fastener has one straight axis.

## Holes

| Kind | Through the timbers | Where the thread holds |
|---|---|---|
| bolt, threaded rod | diameter + 1 mm | - |
| dowel, peg, bore | diameter | - |
| screw up to 6 mm | none | none |
| screw above 6 mm | diameter | 70 % of the diameter, to 0.5 mm |

From EN 1995-1-1:2004+A1:2008: bolt holes at most 1 mm larger than the bolt (10.4.3 (1)), holes for dowels not
larger than the dowel (10.4.4), no pre-drilling for screws up to 6 mm in softwood, else the shank hole as wide as
the shank and the thread hole about 70 % (10.4.5). `hole` and `thread_hole` override this; 0 means no hole.

The thread of a screw holds in the last timber it reaches; its hole there is as deep as the screw. A dowel or bore
with a length of its own that ends in the wood makes a blind hole.

## Countersinks

`head_depth` and `nut_depth` are measured on the axis from the face of the timber, so on a slanting face they are
the depth in the middle. The diameter is, if not given, that of the washer, or of the head or nut over its corners,
plus 2 mm and rounded up to whole 5 mm. A dowel that is driven in deeper needs no wider hole.
An explicit diameter must also clear the corners of a bare hexagon, allowing 0.1 mm on the
diameter for rounded corners. This check does not apply to a washer or a countersunk or flange
screw head. A new fastener that does not fit is refused;
an existing one stays in the drawing with an issue. A bore replaces the countersink only where
it already cuts the full width and depth, never on the strength of an unused shank diameter.

On a slanting face without a countersink the washer rests on the edge that touches first, and the length allows for
it. That is not good practice, so an issue says how deep a countersink would have to be: half the washer times the
tangent of the angle between the axis and the square to the face.

## Slotted holes

`slot_length` makes the hole longer than wide: it is its length in all, from round end to round end, and the fastener sits in the
middle. Its width is that of `hole`. `slot_in` says which timbers get it, counted along the axis: `all` (default), `head` the first,
`nut` the last, `middle` those between. It is found anew for each fastener of a field, so it needs no numbers that change when a
timber is split. `slot_along` is its direction, less what of it runs along the axis; without it, that of the row, as for a single
fastener along the first timber. It lies in the frame of the first timber like the rest of the axes.

- A countersink in such a timber gets longer by as much, because the washer moves along.
- Where the thread of a screw holds, the hole stays round. The holes in the steel plate stay round as well.
- The ends go in straight strokes that miss the circle by at most 0.05 mm, as at round tenons
  ([commands.md](commands.md), `joint.tenon`).
- Refused: no hole at all, a length not above the width, a direction along the axis, `nut` for a screw, `middle` where there are only two
  timbers, `slot_in` or `slot_along` without `slot_length`.
- Refused as well: a slotted hole that goes right through a timber and reaches from side to side of it, alone or together with
  others it runs into, because it saws the timber in two. Measured is where the hole goes in, across the timber and along it. If the
  timber gets smaller later, the joint stays and reports it.
- Only noted: one that runs out of one edge, or is not as deep as the timber, and holes in a row that run into one another.
- Lengths, washers and the list of hardware do not change by it.

## Length

For the protrusion check alone a screw can continue into another beam in direct contact on its axis. A gap ends the wood. This does not change holes, thread engagement or forces.


If no length is given:

Without `diameter` a new fastener has the one of the settings for its kind ([settings.md](settings.md)), delivered 16 for bolts, rods and bores, 12 for dowels and 8 for screws.

| Kind | Length |
|---|---|
| bolt | wood between the seats + washers + nut + one turn of the thread, rounded **up** to a usual length |
| threaded rod | the same with two nuts and two turns, rounded up to whole 10 mm |
| screw | up to the last timber + 6 diameters in it, rounded up; the tip stays one diameter inside |
| peg | the wood between the ends |
| dowel | the wood between the ends, rounded **down** to a usual length and centred, so that it does not stand out |
| bore | right through |

The 6 diameters are the least penetration of the thread in EN 1995-1-1, 8.7.2 (3). If no usual length keeps both
rules, the longest that leaves the tip inside is taken as long as it holds with 4 diameters, with a remark. The 6 are
for pull; the 4 are our own lower limit and count for shear only. With less than 4 a new screw is refused, and one
whose timber got thinner stays as long as the wood allows and says so. A length by hand is always made, with the remark
below 6. All of them name what sits in the last timber, what is
needed, and the usual screw that would hold: another length, or else the thickest thinner one. Usual lengths go in steps of 5 mm
to 70, 10 mm to 160 and 20 mm from there; that follows ISO 888 as commonly quoted and was not checked against the
standard itself. Each bolt or rod of a field is as long as its own timbers need; screws and dowels of a field all have one length, that
does for all of them. A length by hand holds for the whole field.

Example, M16 through 100 + 100: 200 + 2 x 5 washers + 14.8 nut + 2.0 turn = 226.8, so 240.

A length by hand is taken as it is. If it is too short, or a screw or dowel stands out, an issue says by how much.

## Sizes

Own table in `fastener_sizes.rs`, in millimetres, from public standards; no maker's catalogue.

| Thread | Pitch | Head | Flats | Nut | Washer |
|---|---|---|---|---|---|
| M8 | 1.25 | 5.3 | 13 | 6.8 | 28 x 3 |
| M10 | 1.5 | 6.4 | 16 | 8.4 | 34 x 3 |
| M12 | 1.75 | 7.5 | 18 | 10.8 | 44 x 4 |
| M16 | 2 | 10 | 24 | 14.8 | 56 x 5 |
| M20 | 2.5 | 12.5 | 30 | 18 | 72 x 6 |
| M24 | 3 | 15 | 36 | 21.5 | 85 x 6 |

Heads ISO 4014, nuts ISO 4032, coarse pitch ISO 261, washers for timber ISO 7094, hexagon wood screws of 6 to 12 mm
DIN 571. The figures were read from the tables of fastener dealers that quote these standards. Other diameters are
allowed; their head, nut and washer follow in proportion, the washer by EN 1995-1-1, 10.4.3 (2): 3 diameters wide
and 0.3 thick. The washer of the M24 is thinner than that rule asks for (6 instead of 7.2 mm).

## Fields

`count` fasteners stand `spacing` apart in a row along `along`; `rows` such rows lie `row_spacing` apart, to the
right of the row as seen from the head. `along` is the first timber's length if left out. Without a spacing the
largest least distances of EN 1995-1-1 are taken, tables 8.2, 8.4 and 8.5: along the row 5 diameters (12 for screws
without a hole), across it 4 (dowels 3, screws without a hole 5). They depend on the angle to the grain and on the
load, so they do not replace a proof. Distances to edges and ends are not checked.

## Steel plate

`plate` is the thickness of a steel plate square to the fasteners, let into slots of the timbers.

- `plate_at` is its middle, measured from the face where the fastener enters; left out, it is the middle of all
  timbers. In the joint between two timbers each gives half of the slot; in a gap that is wide enough nothing is cut.
- **In one timber** the slot is open to the end of the beam that is nearest to the fasteners, or, if `plate_depth` does not
  reach them from there, to the nearest side. `plate_depth` left out is two diameters past the last fastener, in whole
  10 mm; `plate_width` left out is the whole beam.
- **Two beams end to end** are slotted like that each from its own end, and hold one plate, from the ground of the one slot
  to the ground of the other: 150 deep and 100 wide in each is a plate of 300 x 100. A gap between them is bridged. If they
  are not equally high and no width is given, it is two diameters past the outermost fasteners.
  - What nobody draws on purpose does not count: a bend up to 0.5 degrees and a gap, an overlap or an offset up to 2 mm. The plate
    is that of the straight beams, along the first of them, and each slot fits the place where its beam really is. Where both ends are apart
    or overlap, the depth counts from the middle between them.
  - With more bend, up to 10 degrees, `plate_depth` and `plate_width` still count from the end of each beam, along the first one, so that a size
    means the same with and without a bend. Only if neither is given the next rule holds. The limit of 10 degrees is
    ours: beyond it, and with more than 10 mm of overlap besides that of the bend, the beams form a corner.
- **All other timbers that meet** (a post on a sill, rafters at the ridge, the foot of a truss, three timbers at one point)
  get one plate that is worked out first: the smallest rectangle that takes in all fasteners with two diameters to every
  edge. It lies along the axis of one of the timbers, the one that needs the least steel, or, if that is the same, the
  first. `plate_depth` is its longer side then and `plate_width` the other, both around the middle of the fasteners. Left out they are what is
  needed, up to whole 10 mm. An axis closer than about 45 degrees to the fasteners does not count for this.
- Then each timber of the joint that this plate reaches into is slotted for it, however little of the steel is in it. The slot is the room for the plate and goes straight on
  from one of its four edges out of the timber, there where that takes the least additional wood. Mostly that is none, because the
  plate comes out of the timber towards the others anyhow. With equal ones an end goes before a side and a lower face before
  an upper one. A plate that lies in the face of a timber, or in its lap, is laid in from there, and no slot can be seen. As a slot
  always goes on to the outside, there is no beam into which the plate cannot be put; if it leaves two loose halves of a short timber,
  `model.check` names the timber that falls apart.
- **Drawings from before this rule** keep plate and slots as they are (`is_shared` is missing in the file) until the joint is
  changed; to suspend it and make it active again is no change. Sizes that were given are carried over then, so that the plate keeps its size:
  300 wide and 130 deep in a sill and in a post becomes 260 x 300 in all, around the middle of the fasteners. If that does not hold all
  fasteners, the joint says what size would. Until then each timber has a slot from its own end or side, and slots that are no rectangle together get the plate of the
  first timber. The joint then names each timber whose slot it does not fill and how many of the fasteners there miss the steel, as a
  warning in `model.check`.
- A fastener of the joint that goes past the edge of the plate, as in a post that ends beside the steel, is told by the joint and as a
  warning in `model.check`. It is made all the same.
- The slot is exactly as thick as the plate. Refused: a plate that does not take in all fasteners with two diameters
  from each axis to every edge, let in or in a gap, with the size that would do, and plates in panels. A joint from
  an older file with less keeps its holes and its slot and says it. It can be changed like any other, also put at other
  timbers, and goes on saying it.

## Joist hangers and angle brackets

Folded sheet steel that holds one timber at another one, at a wall face or at a sheet. Each is a joint of its own kind (`JointParams::Hanger`,
`JointParams::Bracket`) between a `guest` and a `host`. It has no place of its own in the world: it is worked out from the two
timbers whenever they change, so it follows when they are moved, turned, lengthened, get another section, are mirrored,
copied or split, and goes when one of them is deleted.

**Joist hanger.** The end of the guest stands at a side of the host. Two cheeks, a bottom and two flanges:

| Value | If left open | Allowed |
|---|---|---|
| `width`, inside | the width of the timber | see "Told" |
| `height` of the cheeks, from the underside of the timber | three quarters of its height, down to whole 10 mm, at least 90, never more than the timber | 30 to the height of the timber |
| `depth` of the bottom along the timber | 80 | 30 to 200 |
| `flange`, from the side of the timber | 40; turned in, as much of it as leaves 5 mm between the two, in whole 5 mm | 10 to 200 |
| `sheet` | 2 | 0.5 to 6 |

A value outside is refused, and the answer names it with its limits.

- The bottom is under the timber, or with `let_in` in it: then the timber gets a pocket as deep as the sheet. Nothing else
  is cut. Flanges that are turned in (`flanges=inside`) stand between the end and the host. The timber is not
  made shorter by the sheet; the manual says so, and a floor counts these ends in a note.
- The timber may meet the host at a slant in plan of up to 45 degrees; the hanger is bent to it, and the comment in the list names the angle and the side. In height
  it has to be square to the face. A sloping one is refused, or told if it became so later.
- A cheek is measured from where the slanting face meets that side of the timber, not from its middle.
- The hanger turns with its timber. If the bottom no longer points down, that is told with the change and by `model.check`; it is not turned back by itself.
- `nails_host` and `nails_guest` are numbers of nails somebody took from the papers of the maker. Left open they are not guessed: the list says "as the maker
  says". FratoCAD computes no load. **What a hanger or a bracket carries stands in the approval of its maker, and nowhere here.**

**Angle bracket.** Two faces that stand at a right angle to each other, one of each timber: legs of 90 and 90, 65 wide, sheet 2.5. The corner is
the line in which both faces meet, as far as both timbers reach along it. One bracket sits in the middle of it, moved by
`offset`; `count` of them are spread evenly, or stand `spacing` apart. `both` puts the same on the other side of the guest.
Without `side` the side is taken at which most of both legs lies on wood. If one of two brackets loses its corner, such as when the sill is split
beside the post, the other one stays, and the answer of the split and the joint name the one that is gone.

**Told** in words, by the joint and by `model.check`: the timber ends more than 5 mm before the face; the typed width is less than the timber, or
more than 5 mm wider; less than three quarters of a flange, a cheek or a leg lies on wood; the faces do not stand square; the steel stands in a timber that it does not hold.

**Weight** is the volume of the sheet with 7850 kg/m3, without the holes. Example, timber 80 x 240: cheeks 180 high, so
2 x (40 + 80 - 2) x 2 x 180 + (80 + 2 x 2) x 80 x 2 = 98 400 mm3, 0.77 kg. Bracket: (90 + 90 - 2.5) x 2.5 x 65 = 28 844 mm3, 0.23 kg.

**List.** The size of a hanger is its width inside and the height of its cheeks, `80 x 180`, that of a bracket its legs, width and sheet.
Sheet, bottom, flanges, slant and nails stand in the comment; what differs in one of them is another row. The price of one comes from the row of the list of
materials that is called like the article with its size, else from the one called like the article, in either language, and only if it
is per piece.

**Floors.** With `joint=hanger` a floor makes a real hanger for each end that hangs ([floor.md](floor.md), "What hangs").

**Other programs.** IFC4 knows both: `IfcDiscreteAccessory` with the predefined type `SHOE` or `BRACKET`. STEP gets one solid each.

## Equal parts

Holes are described by the wood, not by the fastener: two parts with the same holes get the same production number,
no matter whether a joint of one or of two timbers made them, and different ones if a diameter, place or
countersink differs.

## List of hardware

A screw may say its head, `screw_head`: `countersunk` or `flange` (a wide flange, which lies on the wood and needs no countersink). It belongs to the article then: a screw 10 x 120 with a wide flange has a line of its own. A screw
that does not say it is listed as ever. Rows of screws that follow a rule for the elements of walls are in `element-screws.md`; they are fasteners like all others.

`list.hardware` counts bolts, screws, wooden pegs, dowels and rods by diameter and length, then nuts, washers, plates, joist hangers and angle brackets by size.
What is made of sheet steel has a weight (7850 kg/m3, holes not taken off). The columns for weight, price and comment are there if a row has one.
Bolts, rods, nuts and their washers are called by the thread, `M12`; screws and dowels by the diameter in mm.
Bores are not hardware. Fasteners whose timbers are all auxiliary are left out. The answer always carries the rows
as `hardware`; with `path` they are also written as CSV like the part list. Bought model parts have a row each, with
their name, local length × width × height, and model element number (`element` in the answer). They have no production
number. A bought timber has the length that the timber list would give it, with tenons and end cuts (only then the list
waits for solids); panels, steel and bodies have their drawn size.
Pieces of a window or door that is still kept together are ordered by the window list instead. Generated
infill of a timber-framed wall is not hardware; its existing mark is still used for weight. An empty list is
reported when there are neither fasteners nor those bought parts. `Session::hardware_list(language)` gives
the same as a `Table`; the language is needed because the names of the articles are cells.
What fastens sheathing by a rule is not among them, it has a list of its own: [sheathing-fasteners.md](sheathing-fasteners.md).

## For display and exchange

`Scene::fasteners` holds a `FastenerItem` for every fastener and plate that has a visible timber,
`Session::fasteners()` all of them (it waits until the joints are worked out, not for solids). Each has the joint,
the elements, a mesh, a frame and `Hardware`:

- `Fastener { kind, diameter, length, nuts, washers }`: the shank starts at the origin of the frame, right below the
  head, and runs `length` along Z.
- `Plate { depth, width, thickness }`: from the origin along X, Y and Z.
- `Hanger { width, height, depth, flange, sheet }` and `Bracket { legs, width, sheet }`: several flat bodies that touch each other, bends
  without a radius.

Equal items share one mesh, and an unchanged one keeps it when the document changes. Bores have no item.

`file.export_step` and `file.export_ifc` write the hardware along with the timbers. That is the default: whoever gets the
file expects to see how the timbers are held, and sees at once what is too much for him. `hardware` off leaves it out.
Hardware whose timbers are all auxiliary stays out like in the list, unless `auxiliary` is on.

- **Shape.** Cylinders and hexagons, without thread, edges broken or the tip of a screw. Nuts and washers have a hole as
  wide as the shank, and nothing reaches into anything else. A steel plate has a hole for each fastener whose circle lies
  wholly in it, as wide as the fastener: the model does not know how much play the locksmith gives.
- **STEP.** One solid for each article of the hardware list, under its name and size (`Bolt M16 x 260`, `Nut M16`,
  `Washer 56 x 5`), in the language of the lists. One that cannot be built is left out with a note.
- **IFC.** One `IfcMechanicalFastener` for a fastener with its nuts and washers, `BOLT` for bolts and rods, `SCREW`,
  `DOWEL`, with `NominalDiameter` and `NominalLength`. A plate is an `IfcDiscreteAccessory`: an `IfcPlate` would come back
  as a panel. Details in `file-interop.md`, section 10.

## Left out

Conical countersinks, slotted holes of different length in one joint or in the steel plate, parts at every face, and stored catalogues of makers. A field is a grid; single
places in it cannot be left out.

## Sources

EN 1995-1-1:2004+A1:2008, clauses 8.5 to 8.7 and 10.4 (public PDF). Hangers and brackets: `IfcDiscreteAccessoryTypeEnum` in the public
IFC4 documentation of buildingSMART; EAD 130186-00-0603 names three-dimensional nailing plates and leaves their capacity to the assessment of each maker;
the start sizes are our own round numbers and taken from no catalogue. Workflow: `workflows.md`, 3.5.
