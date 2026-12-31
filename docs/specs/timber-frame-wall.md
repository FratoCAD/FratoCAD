# Timber-framed wall (Fachwerkwand)

A wall of visible timbers, posts, rails and braces between a sill and a plate, as one construction that stays changeable:
what the commands `timberwall.*` make and what follows from which value, in our own words. It is not the light framed wall
of [wall.md](wall.md): no layers, no studs behind sheets, every timber joined by carpentry. The geometry of
the single joints is that of the joints a user sets by hand; the wall only says where they go.

Terms are those of public glossaries: [Baunetz Wissen, Fachwerkbauweise](https://www.baunetzwissen.de/holz/fachwissen/holzbausysteme/fachwerkbauweise-7820010)
(Schwelle, Ständer or Stiel, Riegel, Strebe, Rähm, Gefach), the
[Timber Framers Guild glossary](https://www.tfguild.org/documents/Glossary2015.pdf) (sill, post, rail, brace, plate) and the
[U.S. National Park Service on wall brace joints](https://www.nps.gov/subjects/ncptt/upload/IV-Wall-Brace-Joints.pdf).
They say which timber does what and how it is joined, but give no sizes: **the sections below are usual sizes of today's sawn
timber, chosen by us, and no proof of strength.** The texts of the program say so.

## 1. What is given

A line over the outer face, two points or more, with corners of 90 degrees to either side, open or closed. The wall lies to
the left of the line, and one with corners so that they enclose the inside. `inside=left` or `right` says it for an open wall,
always as seen along the line as it was drawn; what is in the wall stays where it is when that is changed. Seen from outside,
sides, openings and bays count from left to right.

| Value | Usual | | Value | Usual |
|---|---|---|---|---|
| height, or up to the underside of a floor | 2500 | | greatest distance of posts, middle to middle | 1100 |
| thickness, the same for all timbers | 140 | | greatest height between rails | 1100 |
| sill and plate | 160 high | | braces | `ends` |
| posts, braces | 140 | | gap between a brace and its post | 100 |
| posts at corners and ends | 160 | | tenons | 60 long, 40 thick |
| rails | 120 high | | pins | wooden peg of 20, or 16 in a tenon without room for that; a named one is as named; 0 for none |

Posts can be placed by hand (`posts=1200/2300`, middle of each from the left end of its side), rails by number or by the
height of their upper edges (`rail_heights=900/1700`, or `none`).

## 2. What follows

With height `H`, sill `s`, plate `p` and post `a`:

- **Corners.** The post belongs to the side that ends there: 160 along it, as thick as the wall. The next side begins behind it.
  With a corner in the wall `corner_width` is at least the thickness, else the post would not fill it.
- **Posts** stand at both ends and beside every opening. A gap `G` between two of them gets the fewest posts for which clear
  width and post are at most 1100: `n = ceil((G + a) / 1100) − 1`, with equal bays of `(G − n·a) / (n + 1)`.
- **Rails**: `ceil((H − s − p) / 1100) − 1` rows with equal spaces, or as given. Beside an opening's own rails a row needs
  100 mm of room, else it is left out in that bay.
- **Openings** are given by the distance of their near edge from the left end of the side, width, height and height above the
  floor. A post on either side runs from sill to plate, a rail lies above and below. No rail is needed where the opening ends
  at sill or plate. An opening that ends exactly at the post of its neighbour or of the corner shares that post; one that would
  need half a post is refused with the places that are possible. A door interrupts the sill (`door_sill=cut`) or stands on it
  (`through`, its height then counts from the top of the sill). The piece of sill beside a door carries at least two posts.
- **Braces** go from sill to plate, the gap away from both posts: with the free width `W' = W − 2·100` and `C = H − s − p` the
  angle is `atan2(C, W') + asin(b / √(W'² + C²))`. One flatter than 45 degrees is made at 45 degrees and ends before the next post.
  Steeper than 80 degrees, or without room, there is none, and a note says so. Rails butt against it from both sides.
  `ends` gives one to the first and the last bay without an opening on each side, its head towards that corner; `all` and
  `fields=2/5` others. `kind=cross` puts two crossed ones, half lapped, between the sill and the rail below a window
  (20 to 70 degrees). They are only made if they lap each other with 10 mm of wood above and below the lap; if not, a note names
  the bay. They divide the field below the window and no other.
- **Bays** are numbered over the whole wall. A bay meant by number is kept by its place, so another post in front of it does
  not move the brace.

## 3. Joints

| Where | Joint |
|---|---|
| post in sill and plate, rail in post | tenon; at the end of a sill it keeps 50 mm away from the end |
| brace in sill and plate | tenon with a level mortise (`tenon_direction=flat`, usual, [tenon-end.md](tenon-end.md)) or square to the timber (`square`), so that the plate comes down from above, or `brace_joint=step` |
| sill and plate at a corner | half lap; the post of the corner stands in the upper half and under the lower one |
| sill or plate longer than the longest timber in stock | half lap splice over a post, as long as twice its height, and at least 20 mm longer on both sides than the tenon of the post is wide |
| through each tenon | a wooden peg, across the wall |

Tenons that would meet in one timber are made shorter until 10 mm of wood stay between them, but not below 30 mm: posts in which
those of the rails still meet are refused with the width that they need. In lapped and spliced timber a tenon stays in its half.
Timbers in stock that are shorter than three splices are refused as well. The square tenon of a brace gets narrower the longer it
is; in a thin brace it is made shorter until it is 20 mm wide. One with a level mortise keeps its width and is made shorter until
10 mm of its end stay. A tenon along the brace is not offered: the plate could not be lowered onto it, and a file that asks for
one is refused. A file without the value means `square`.

**Pins.** New walls and walls edited with `pins` get wooden pegs in their holes. Older walls keep their empty holes
until `pins` is given or `joint.pegs` fills them. A wall pin does not duplicate a peg already set by hand; the answer
counts those kept and names their diameter. Around each hole there is as much wood as it is wide: between it and the nose and the shoulder of its tenon, the
edges of both timbers and every other hole, and 5 mm to the tenons beside it. The usual place is the middle of the tenon; with a
level mortise that is half its depth, between the lines that are a diameter away from heel and toe. Where
that does not do it goes aside along the width of the tenon; in the post of a corner, where the rails of both sides end at the same
height, those of one side go up and those of the other down by one diameter. Where there is no such place the hole is left out,
and one note says where.

## 4. Fields

What is left between the timbers are the fields (Gefache). The wall gives their number and their areas, without timbers, and
with `infill=<material>` a body in each of them, `infill_thickness` thick and `infill_inset` behind the outer face. A thickness that
nobody gave is that of the wall less the inset, worked out anew each time and not saved. A given one is saved and stays; if it no longer
fits, the change is refused and the message names `infill_thickness`.

## 5. Changes

As in [constructions.md](constructions.md): every value can be changed afterwards in one undo step, and what was done to a
timber by hand stays as long as the wall still has that timber. Its name in the wall comes from what it belongs to, the corner,
the opening or its place after one of them, not from a count over the whole wall.

A length changed by hand keeps its difference to that of the wall. If less than the section of the timber would be left, it does
not go with the new values: the timber gets the length that the wall wants, and a note names it. New timbers go to where the wall
wants their neighbours. If one of these was moved or deleted by hand, a note names it and the bay.

**With the floor** (`lifting.rs`, [floor.md](floor.md), section 7). A wall that stands on the top or the joists of a floor goes along with it.
One that ends at the underside of a floor goes on reaching it, so its height changes; under several it ends at the lowest. A wall between two
floors does both. Where it is decides, not how it was typed, and the file keeps no link. Openings, posts and rails set by hand keep their
measures. If they do not fit into the new height the whole command is refused, with the name of the wall and the reason;
`lift_above=no` leaves it as it is. The wall itself carries nothing: a floor over it does not follow it.

A length of the longest timber that came from the stock is that of the new material when the material changes.

## 6. Corners that are not right

They are refused today, with a text: the line takes corners of 90 degrees only, and a crooked house is drawn with a wall of its own for each side
(two opposite sides over the full length, the others between their inner faces). What crooked corners in one wall would take:

- **The post.** It is 160 along one side and as thick as the wall, square to that side. At a corner of another angle the next side begins behind
  a face that stands askew to it. Either the post keeps its square section and the timbers of the next side are cut along its face, or it is sawn to
  the angle, as in many old houses. That is a choice for the user, and a post sawn to an angle is a section that the timbers do not have yet.
- **Sill and plate** end askew against each other: the shoulder of the tenon lies in the slanting face, and the least length of the tenon and the wood
  around its pin count along that face.
- **Rails and braces** of the next side likewise. The holes of the two sides in the post no longer cross at 90 degrees, so the rule that keeps tenons
  10 mm apart needs the real distance.
- **Fields** at the corner end in a slanting plane; `infill` has to be cut along it, and its area and volume come from the cut body.
- **Slight bends** below 5 degrees need no post at all if sill and plate are joined end to end there. That is the splice of a long timber with a turn in it.
- **Lengths** along the outer and the inner face differ at each such corner, and every measure from the left end of a side has to say which face it means.
