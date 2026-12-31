# Joist floor

What `frato-floor` works out and what the commands `floor.*` do with it, in our own words. Sources are trade
practice and these public texts:

- Joists 40 to 80 cm apart, openings best with their long side along the joists:
  [baunetzwissen.de, timber joist floors](https://www.baunetzwissen.de/holz/fachwissen/bauteile/balkendecke--stabfoermiges-system-6979331).
- The words Wechsel, Wechselbalken, Stichbalken, Streichbalken: textbooks on building of 1895 and 1908 (Barkhausen,
  Esselborn), out of copyright.
- Timber and chimneys: [Bavarian FeuV, section 8](https://www.gesetze-bayern.de/Content/Document/BayFeuV2008-8): 5 cm to
  parts that burn for some flues, 2 cm to wooden beams; the distance the maker of the chimney states comes first.
- Sheets across the joists, their short joints on joists and staggered; double headers and trimmers at wide openings;
  blocking or a rim that keeps joists from tipping:
  [jlconline.com, common framing errors](https://www.jlconline.com/how-to/framing/field-guide-to-common-framing-errors_o).

The crate is pure calculation: millimetres, Z up, no session, no kernel, no window. **Every size is a usual one and no
proof of strength.**

Why a crate of its own: joists that are cut by the edge of the floor and by openings have nothing in common with studs
between two plates. What is the same for walls and floors, the build-up in layers and the joints of sheets, is taken
from `frato-wall` (`Layer`, `row_boundaries`, `row_joints`).

## 1. Outline

- One closed line, any simple polygon, either way round. It is the edge of the joists and of the sheets.
- The joists have a direction. Everything is counted from the left, looking along them: the **first edge** is the left one.
- Each side has a number that stays with it while the outline changes.
- The underside of the joists lies at one height.

## 2. Joists

| Rule | Default |
|---|---|
| Section | 80 x 240, C24 |
| Spacing, middle to middle | a grid of 625 from the first edge, like the studs of a wall from its end |
| Joists along the edges | yes, flush inside every side that is not square to the joists |
| Double joists | none; can be asked for joists, edges, trimmers, headers and those at walls, each by itself |
| Least clear distance | 50 |
| Shortest joist | 300; shorter ones are left out and a note counts them |

- The grid begins at the first edge, at the last one or at a line through a point. Instead of a grid the gaps can be
  **even**: as wide as possible up to a largest one, between the joists at the edges.
- Joists at edges and openings have their place. A joist of the grid that would lie in one of them is not needed. One
  that would be nearer than the least clear distance moves away by what is missing, but never by more than half of the
  free space between two joists. **No field is wider than the grid**, from the middle of one joist to that of the next: one whose place
  is taken stands beside what is in its way if the field would be wider without it, as far aside as it has to be.
- **Straight or askew.** A side that is off the direction of the joists, or off the square to it, by no more than 5 over its whole
  length is straight: its corners go to the middle between them, and everything is worked out on that. So points that are rounded, or a
  room that is built 5 out of square, give the floor of a rectangle. Several sides in one line count together. This one limit (`area.rs`) holds for
  the timbers at the edge, the cuts, the sheets and the walls below.
- **Sides askew to the joists**, without a rim. Where the joists meet one at **45 degrees or more** they run through to it with a slanting cut and keep
  what they have of the wall below; between them lie **noggings** along the edge, as high and as wide as blocking at the ends, so that the sheets have wood
  (`s2/block-joist4`). They reach from one joist to the next: where the side ends before that, noggings go on along the side beside it, also a
  square one, and a piece under 100 is covered by the one beside it. Where a header or a girder level with the joists comes into their way they are cut along it. Where they meet it at **less than 45 degrees** a timber lies along it like the edge joists: 80 wide for joists of 80, as high as they are,
  from corner to corner and cut to these. The joists end at it and are cut along it, and where the next joist does not fit any more for 300 or
  longer and the field is wider than the grid, one stands aside (`joist12a`). A side gets that timber however short it is, one that runs with the joists too if it is too short for a joist and
  lies beside an askew one; sides in one line share one. Beside a side without a timber that turns by less than 30 degrees away from the floor it ends square, else it is cut along that side; at a corner that points into the floor the joist along that side goes on beside it.
  Where the timbers of two sides meet before the end of a short side between them, they are cut to that point. Where the floor is too narrow for all of
  them, the longest sides come first; the others get noggings where these have room, and a note names them. With a rim, the rim lies along every side.
- **Bearing.** What a joist has of the studs below at its end is measured as area over its width. Less than 40 is named in a note, with the
  place and the millimetres, as such a joist needs a hanger; so with `inside`, where none has any. A joist with no wall at its end is named with 0 if a
  wall lies along a part of the side it runs to and it is carried at fewer than two places (walls, girders, hangers; within 300 they are one). With two
  it stands out on purpose, as over a recessed entrance, and so does a side with no wall along it: nothing is said. A wall is looked for up to 200 from
  the end, square to it, and followed along the joist as far as its angle needs.
- **Ends.** A joist reaches as far as its whole width is floor. If a single slanting side ends it, it reaches to the far
  corner and gets a cut along the side. Where a corner of the outline lies within its width, it ends square at the
  nearer side. In a floor with a recess one line of the grid may give several joists.
- Two joists along edges that would lie in each other: the longer one stays.

### Walls under the floor and on it

The floor knows the walls that carry it and those that stand on it, each as a line with the depth of its studs and the
faces of the whole wall. `frato-session` looks for them after every change of a wall or a floor, so that a joist goes
where its wall goes; the outline does not do that (section 5).

- A wall **carries** the floor if its studs end at the underside of the joists or up to 50 below: a strip or a shim
  may lie between. A floor between walls hangs on those beside it. A wall **stands on** the floor if it begins between
  the top of the joists and 50 above the uppermost layer.
- Its line runs to the outer face of the studs of the wall it ends at. The strip of studs must reach the
  floor in plan (1 mm allowance). A wall beyond the end or in a recess does not set the feet of the posts. Where a floor
  hangs between walls it may meet their lining instead.
- A floor that finds no wall at all keeps those it knew. So a floor that is copied by itself is like the first one.
- When walls change and a floor gets more or fewer parts by that, the answer says how many.
- With `split` the answer names every wall across the joists that would divide them if it did not end more than 50 below their underside, and by how
  much it does; if there is no wall for it at all, it says that. A wall that carries a floor below this one is not named. No wall is lifted. A later change of the floor says it again only if it is not the same as before.

- **A wall that runs with the joists** gets a joist of its own: **on** it, in its middle (default, *Wandbalken*), or
  one **beside** each side of its studs (*Streichbalken*), or none. The same under a wall that stands on the floor.
  Such joists have their place like those at the edges, and the grid keeps clear of them. They can be double. A wall
  under an edge joist or a trimmer needs none.
- **Length.** A joist runs over the walls that carry it, up to a longest length (13 000, what is usually sold). A
  longer one is made of pieces that meet over the middle of a wall, each as long as possible. On request they meet
  over every wall they cross. If there is no wall to meet on, the joist stays as long as it is and a note counts them.
- **How pieces meet** over a wall, or over a girder under them, is a value of the floor (`joist_joint`). Code: `walls.rs`, `beside.rs`.
  - **Blunt** (`butt`, default): over the middle of the wall. Nothing holds them together.
  - **Side by side** (`beside`): both run past the middle of the wall by half of the overlap (`overlap`, 300 in all unless given, 100 to 3000 and
    no more than a third of the longest joist), and at least over the whole wall. Every second piece stands aside by the width of the joist, a
    double one by both; so the third lies in line with the first. They go to the right as seen along the joists, else to the left. A trimmer or a joist that
    holds a header stays in that piece, and the other one goes aside, past the header if need be. A joist that stands to the other side than its neighbour, or beside
    one that stays, leaves a field that is up to two joists wider.
  - They stay blunt where a piece has no room on either side, where it lies on, under or right beside a wall that runs with it, where the wall under the joint runs
    askew, within two widths of the blocking of the edge of the floor, and between the elements of a floor that is divided. A note gives their places; those between elements are not named.
  - Rows of sheets end over a wall behind which joists go on in another line, since no joint along them lies on timber on both sides. Noggings,
    blocking, battens, rim and hangers follow the piece that they touch.
  - Battens that run with the joists, and the supports of the sheets, lie in each stretch between two such walls only along the joists of that
    stretch, over their whole length. A joist that is there with less than the shortest batten (100) does not count. The battens at the edges go
    along with an edge joist that stands aside.
  - **Spliced** (`scarf`): in one line, with a joint of the drawing (`joint.splice`) over the middle of the wall, straight and lying (`joist_splice` `lying`,
    default), straight and upright, or slanted. It is twice as long as the joist is high, upright twice its width. It belongs to the floor as its hangers do: what is changed by hand
    stays. No bolts come with it. Where a header, a girder or the edge of an opening meets the splice, the pieces stay blunt and are named.
    The same where a hanger would have no room beside it: a header or a flush girder that ends less than 42 from the splice, or a hanger of the piece itself less than 80 from it.
  - A spliced end is no short bearing where the splice covers the whole wall. Where it is shorter than the wall is wide, the note stays.
  - The longest length counts what is sawn, once all pieces lie in their place: with the overlap or the splice where there is one, and with the slant at an edge. A splice made longer by hand is not checked against it.
- **Span.** The answer gives the largest clear distance between two walls that carry a joist, without stretches where the
  joist lies on a wall. It is a number for whoever works out the section, not a proof.

### Girders

A girder (Unterzug) is a beam that carries the joists between the walls. It belongs to the floor, like an opening: a line in plan, a
section (160 x 280 unless given, or as high as the joists), its place and its posts. Code: `girders.rs`.

- **Under the joists** (default): they lie on it as on a wall that crosses them, at any angle. So joists meet over it, blocking stands over
  it, and the span ends at it. A joist lies on a girder that runs with the joists.
- **Level with them at the top** (*deckengleich*): the joists end at both sides of it and hang in it, by the rule for what hangs. It runs
  square to them and is at least as high; drawn askew by up to 3 degrees it is laid square. What is higher reaches below the joists. One
  that is as high as the joists stays so when they get higher or lower.
- **Its ends.** The command that changes a floor cuts its girders at the edge. If more than 1 mm of an end that was given goes, a note says so. No
  girder is built over a gap between two parts of the floor. Each stretch is measured separately: it must
  be at least 300 long. Where joists rest on it, at least one must bear for 40 mm (as on a wall,
  averaged over the joist width and rounded to whole millimetres). A piece left out is named. The same
  applies after an edit. One that is laid where nothing of it is under the floor is refused. So is a wall
  that would leave only the gap between two wings for the girder. A saved girder with too little
  bearing stays on opening the drawing and when only the spacing changes.
  A girder with its underside at that of the joists lies on the walls that carry the floor and ends at the edge of the
  joists. One that reaches lower would run into the walls, whose tops lie at the underside of the joists. It ends at their faces, a wall in
  its way parts it, and pieces under 300 are left out. It does not go into a wall: pockets and studs under it there are made by hand.
- **Posts** (Stützen) stand at every end that no wall carries, and evenly between two bearings, no further apart than 3000 from middle to
  middle. They are as thick as the girder is wide. They stand at the foot of the lowest wall that carries the floor, which is the top of the
  floor below, and get longer when the walls get higher. With a height of their own (`foot`) they stand there, whatever moves.
- **When the outline changes**, in whatever way, the line of a girder keeps its place on the building, and only its ends move. An end at the
  edge of the floor (1 mm) goes along the line to the new edge. An end at a face of a wall that carries the floor, or of its studs, belongs to
  that face: it goes along when the wall goes or gets another thickness, and stays when only the edge of the floor goes. If the new place of
  the wall is outside the floor, the end waits until the floor follows. An end elsewhere over such a wall keeps its distance to the edge. An end
  further inside keeps its place, and a note says so if the edge before it went. Which of these an end is
  is stored when the girder is drawn or changed by hand (`FloorGirder::ends`). So one that was drawn inside keeps its place also when the edge comes to it and goes again. Where
  the edge cuts it off, the end stays at that edge's place, with a note. Girders of older drawings have nothing stored: there it is seen from where the end lies at each change. A girder of which nothing can be built any more goes, with a
  note that names it. Posts follow from the ends, as when drawing.
  A post that was moved by hand keeps its place while the girder is over it; otherwise it stands again where the girder needs it, and a note says so.
  Opening a drawing changes no girder. One of an older version that lies outside its floor, wholly or in part, stays as it was drawn until the
  next change of that floor.
- A girder longer than the longest joist is made of pieces that meet over a post or a wall. Joists hang in one that is level with them, so its
  joint moves back, by 200 at most, until it is 43 clear of the side of the nearest joist, which is the flange and the bend. Its post goes along and the posts behind it are spread anew. Over
  a wall it stays. The piece that is behind more of a joist carries it. A joist that has not its whole width (0.5) on that piece gets no
  hanger but a remark, and a note names it by the place of its middle; with tenons and dovetails there is the note alone.
- The layers below the joists end at a girder that reaches into them, and at posts.
- Without posts, ends that lie on nothing are named. So is a girder that crosses under an opening. One that joists hang in cannot run
  through an opening; two girders cannot cross where both take the same height. Both are refused.

### Blocking and rim

- **Blocking** (Füllhölzer) stands between the joists, as high as they are and as wide unless another width is given.
  It can be asked for **at the ends** (flush with the edge of the floor), **over the walls** that cross the joists (in
  the middle of the wall), and **in rows** no further apart than a given distance. No piece is made in an opening,
  where a header is in the way, in a gap under 100, or along a slanting wall; at a side that is askew it lies as said in section 2. Of two pieces in one place the
  first named stays.
- **Rim** (Randbohle): a timber as high as the joists along every side that they end at. Its outer face lies on the
  edge of the floor, and the joists are shorter by its width. It runs through from corner to corner, past the joists
  at the edges; at a slanting side it is cut to the corners. An opening at the edge of the floor ends at the rim.

### What hangs

Tail joists hang in headers, headers in trimmers, joists in girders level with them. How is one value for the floor: joist **hangers** (default; the
parts stay blunt, each end that hangs gets one, and the answer counts them), **tenon**, **dovetail**, or
**blunt** without anything. All of them are joints of the drawing like those made by hand. A hanger ([fasteners.md](fasteners.md)) has the usual sizes for its timber. Its
flanges are turned in where less than 42 is free beside the timber: the one that carries ends there, another timber stands there, or the steel of any other hanger does: beside it, or that of the
timber that carries. The timber is not
made 2 shorter for it, as the elements of older drawings would then count as made by other rules; a note counts these ends.
An end that lies on a wall with its whole width for 40 or more does not hang and gets no hanger, such as an edge joist on an end wall at a girder level with it. If a wall is
only in the way of the bottom, or the floor has layers below the joists, the bottom is let into the timber.
Where another timber meets the side of the hung one less than 80 from its end, such as a tail joist close to a trimmer, the hanger is only so deep, less 2 for the sheet beside it, down to 38. With less, and for
double timbers side by side, there is no hanger, and a note counts these ends: they need one for both timbers together, which is not made yet. A remark on
the timber, `1 Balkenschuh 80 × 240`, keeps them in the part list. The answer counts the hangers that are there.
Up to 0.4.0 there was such a remark in place of every hanger. It stays until the floor changes; then the hangers come and it goes where one is. A tenon lies flat in
the middle: as wide as the timber, a third of its height, 40 long. A dovetail is 30 long, 70 % of the timber wide and
three quarters of it high, let in from above. Neither goes deeper than 45 % of the timber it goes into, so that two
from both sides fit. How joists between walls are held at those walls is not said, and no hanger is made there: at the height of the joists a wall mostly has no face to nail to. Whoever has a timber there names the pair with `joint.hanger`.

## 3. Openings

An opening is a rectangle for stairs, a chimney or something else. It lies with the joists or square to them; one that lies
askew is refused. Timbers and sheets keep a distance from it, 50 for a chimney and 0 otherwise. That distance is a
value the carpenter sets, because the rules of the place and the maker of the chimney decide it.

- **Trimmers** (Wechselbalken) lie beside it and run through over the full span.
- **Headers** (Wechsel) lie across at its ends, between the trimmers, as wide as the joists unless another width is given.
- Joists that meet the opening end at the headers as **tail joists** (Stichbalken).
- An opening that reaches the edge of the floor (to 1 mm, or with its distance) needs no trimmer or header there; its
  headers end at the edge.
- Next to an edge with room for less than a trimmer and an edge joist, the trimmer alone is enough. With room for less
  than a trimmer the opening is refused, and the answer says how much to leave.
- **Several openings.** One trimmer can serve two openings. A trimmer that would run through another opening moves away
  beside that one; the headers get longer accordingly, and a short timber closes the edge of the opening. If timbers of
  two openings would still lie in each other, the answer names both.

### Joints around openings (trim2)

Use [roof §10](roof.md#10-joints-around-openings-trim2) at zero pitch for stairs, chimneys and other
openings. In `frato-floor` take the pairs from `build::connections` with a header as guest or host, including
short sides and double headers. Keep §2 for bearing, missing or partial supports and hanger fit. Reuse
`f1/<guest key>/hold/start` or `/hold/end` in `frato-session` (`floor_plan::holds`, `floor_rules`, `floors`).
As on the roof, leave independently held ends to their hand joints and exclude them from the bare count.
Apply the 16 mm clearance and head access check to neighbouring screw fields on a shared trimmer.

`joists trimmer_joint=screws` / `balkenlage wechselanschluss=schrauben` changes only openings. Offer it in
`floor.create`, `floor.opening` and `settings.floors` too; use these command words in the note for none.
Store `recipe.trimmer_joint` in version 9. Values: none (also butt), tenon, dovetail, screws, hanger.
The existing joint choice still refuses screws. Check with 60 × 200 joists, one interrupted:
12 opening screws 8 × 110 at 24 and 176; flush girder ends retain 60 × 150 shoes.
Without it keep `recipe.joint` as before, **not** none: no old
shoes, tenons, dovetails or blunt ends change. The old `floor.frame joint` / `wechselverbindung` still sets both
openings and flush girders, clearing the override unless given alongside it. This keeps old commands working.
Out of the box `settings.floors` says hangers: a new floor is held as before, and somebody who wants screws chooses them. Never change `joist_joint` over walls.

## 4. Layers

Layers on the joists are named from the joists upwards, those below from the joists downwards, with the words of a
wall: sheets, battens, and insulation, membrane or air, which take up height and make no parts. The default is one
layer of 22 mm OSB/3 on the joists and none below. What lies between the joists (`between`: insulation, membrane, air, together no
higher than they are; a lower `joist_height` is refused and names what fits) makes no parts and counts for the U-value (`u-value.md`). An older file may have
more between them: then lists and U-value count what goes in, and opening the file and `model.check` name the floor.

- Sheets of 1250 x 2500 lie with the long side across the joists, or along them.
- Rows begin at the lower edge, sheets where the grid of the joists begins. Every second row is moved by 625. A second
  layer of sheets begins with a moved row, so that no short joint lies on one below.
- Joints that run with the joists lie in the middle of a joist, as long as one is under them over the whole width of
  the row and under both sheets. A joist that moved aside a little keeps the joint in the line of the grid, so that whole sheets still fit;
  30 of each sheet lie on it at least. No strip gets narrower than 100.
- **Battens** (*Lattung*) lie across the joists, *Konterlattung* runs with them, under or over each one. Battens are
  60 wide and 500 apart, middle to middle, the first and the last flush at the edges. One that has no room beside these moves aside if the
  field would be wider without it. Sheets on battens lie across
  them, and their short joints lie on battens.
- **Boards** (*Schalung*) are 160 wide and at most 5000 long, lie across the joists or across the battens under them, and
  meet on these; every second row is moved by 2500, and no strip is narrower than 40. The rules for sheets do not change them.
- **Below the joists every room is laid by itself**: the layers end at the faces of the walls under the floor. Rooms
  of less than 0.1 m² are the corners of walls and get nothing.
- Sheets are cut along the outline and around openings. A sheet that falls apart becomes several parts. Corners of less
  than 1 mm or 4 cm² are not made.

## 5. Commands

Parameters are in `commands.md`.

- **`floor.create`** (Decke erzeugen) takes the outline from points or from walls, as `roof.create` does: around the
  chosen walls, or around the only house; of several storeys the uppermost.
  - `edge` `outside`: to the outer face of the studs, underside on top of the walls. `rest`: so far onto the studs, seen
    from the inside. `edge` `inside`: between the inner faces of the walls, with all their layers, and the top of the joists level with the
    top of the walls. The inner sheets go on behind the ends of the joists.
  - Points give the height if they all have the same and it is not 0. Walls of different height need `height`.
  - `measure` says whether the height is the underside of the joists (default) or their top.
  - Without `along` the joists run along the shorter way: with the longest side or square to it.
  - Joist, spacing, layers above and material that nobody says come from the settings (`settings.md`, "What new constructions are made of").
- **`floor.opening`** takes two opposite corners, or the middle with length (along the joists) and width. Usual:
  stairs 3000 x 1000, chimney 400 x 400. Of floors above each other, the one whose top is nearest to the point is
  meant. With the number of an opening that one is changed or, with `remove`, taken out. One that is only moved takes its stair and railing along (`stair.md`, section 9).
- **`floor.girder`** takes one point, and the girder then runs square to the joists over the whole floor, or both ends. It is meant for the lowest
  floor over the point. With the number of a girder that one is changed or, with `remove`, taken out. Like openings, girders keep their place
  when the walls move, but end where the walls are then, and with another outline of the floor at its edge (section 2).
- **`floor.edit`** changes height, outline, direction, name. **Outline and height do not follow the walls by themselves**;
  `from_walls` takes both from them again, in the storey the floor lies in. `edge` and `rest` do the same.
- **`floor.frame`** changes the rules for joists, what is between and below them, and sheets. A width of the rim or a
  distance of the rows asks for them; without numbers a rim is as wide as the joists and rows are 2500 apart. A rim as wide
  as the joists goes along when they get another width, one of another width stays. An `overlap` asks for pieces side by side and a
  `joist_splice` for spliced ones, unless `joist_joint` is given too. A new floor has the joint of the settings (`settings.md`), else blunt ones.
  **`floor.delete`** takes the floor away.
- **`floor.divide`** and **`floor.joint`** take a floor apart into elements that are built and carried one by one: `elements.md`, section 3, with the keys of
  what stands at their joints.

A floor is a construction (`constructions.md`): its parts keep their numbers and what was changed by hand. Copying all
of it gives another floor.

### Names

Deckenbalken, Randbalken (along an edge), Wandbalken, Streichbalken, Wechselbalken, Wechsel, Stichbalken, Füllholz,
Randbohle, Unterzug, Stütze, Beplankung oben, Beplankung unten, Lattung, Konterlattung; joist, edge joist, wall joist, joist beside a
wall, trimmer, header, tail joist, blocking, rim, girder, post, upper sheathing, lower sheathing, batten, counter batten. The group
is the floor; the subgroup is Balkenlage, the opening, the girder, or the layer.

### Keys of the parts

Part of the file format. `f1/` and then:

| Key | Part |
|---|---|
| `joist4`, `joistm2` | joist of the grid, fourth line; before the line the grid begins at, `m` |
| `joist12a` | a joist beside line 12 for a field along an askew side |
| `s2/joist` | joist along side 2, also along an askew one that the others meet at less than 45 degrees |
| `o1/trimmer-left`, `-right` | beside opening 1 |
| `o1/header-start`, `-end` | at its ends, `start` where the joists begin |
| `o1/side-left`, `-right` | the short timber at the edge of opening 1 |
| `w3/joist`, `w3/joist-left`, `-right` | on wall 3, beside it |
| `s1/rim` | rim along side 1 |
| `g1/beam`, `g1/beam.1` | girder 1, its next piece behind a wall |
| `g1/post0` | its first post, from the left or from below |
| `g1/joist`, `g1/block-joist4` | joist and blocking on girder 1, as on a wall |
| `s1/block-joist4`, `w3/block-joist4`, `row1/block-joist4` | blocking at side 1, also the noggings along an askew one, over wall 3, in the first row; to the right of `joist4` |
| `a0/r1c2`, `a0/r1c2-1` | sheet: layer, row, column; a further piece of it |
| `a1/batten2` | batten on the joists |
| `u0/m1/r1c2`, `u0/m1/batten2` | below the joists: layer, room |

The second timber of a double one ends in `b` (`joist4b`). A further joist in the same line beyond a recess gets `.1`, a
further piece beyond an opening `-1`, a further one behind a joint over a wall or behind a girder it hangs in `+1`. The cut at an end of a timber is its key with `/cut/start` or `/cut/end`, the splice to the piece before it with `/splice`.

## 6. Floor and roof on the same walls

A roof from walls stands on what lies on those walls. `stacking.rs` in `frato-session` works that out from where things
lie; the drawing does not keep it.

- **`roof.create` on walls and `roof.edit from_walls`:** where the wall plate of a side would run into a floor, it stands on
  top of the floor, sheets and all. This is worked out for each side of the house by itself. A floor between the walls is not in its way; one that rests on
  a part of the studs is, as soon as it reaches under the plate.
- **Why on the sheets and not on the joists:** the sheets run to the edge of the joists, so that the floor is a stiff
  platform before anything stands on it, and the plate is fixed through them into the joists. Whoever wants the plate on
  the joists lays the floor with `above` `none` or gives the height of the roof. The same for layers that are too soft to
  build on: insulation counts as part of the floor, because the sheets on it run to the edge as well.
- **A floor under a roof that is there** lifts the roof (section 7): each side goes up by what is missing, and keeps what its
  height is measured at. With `lift_above` no the roof stays, and the answer names it and the command that puts it on the floor:
  `roof.edit from_walls`, or the height in numbers for a roof that has none from walls.
- **Gable walls** that run up to the roof end under a floor that lies on them, and a note names the command that closes the
  gable above it (`wall.above`, section 7; `roof.md`, section 5).
- Every command for walls, floors and roofs says so when a roof runs into a floor that it did not touch before (thicker
  joists, more layers, another edge), or lies on a floor no longer (thinner, deleted). It is said once.
- A height that a person gives counts, whatever is there.

## 7. Storeys

**Built: walls over the walls that carry a floor.** `wall.above` puts them there in one step; code: `storeys.rs`. A wall
carries a floor if that lies on its top, over its studs. Its new wall has the same line, side, layers and rules, and the
corner rule (`run_through`) is copied with it, so corners and tees come out as below. The foot is the top of the floor.
Openings come along with `openings`, each with the windows and doors in it: their values, rules and names, under numbers of their own.
One that the new wall refuses, because it is lower or ends at a roof, is left out, and a note names it with the reason. From then on it is a
wall like any other; nothing says that it came from one below.

A wall over one with a name of its own is called like that one and its storey: `Süd` and `Süd OG`, over that `Süd DG`. Without a
name for the storey it is `Süd oben`. If a wall has that name already, a number follows. Over walls without a name nothing is named.

- **Which walls.** Those that are chosen: the ones that carry no floor, or have a wall above already, are left out and named, and
  if none is left the command is refused. Without a choice the gable walls under a roof that lies on the floor. If there
  are none, all walls that carry a floor, inner ones too, and have nothing above them yet: the next storey.
- **How high.** A gable wall goes up to the roof and follows it, and so does an inner wall under a roof that lies on the floor. Every
  other wall is as high as the one below. With `height` all of them are level at that, and without a choice all walls
  that carry a floor are meant: that is how low walls (*Kniestock*) are made. The roof stays, and a note names
  `roof.edit from_walls`, which puts it on the new walls and takes the gables up.
- **The ends of a gable wall** that meets no wall on the floor: it goes on to the outer face of the studs of the walls that
  the one below meets, which is the edge of the house. The foot purlin crosses it there, and it begins beside that.
  Its layers outside the studs go on as far as their partners in the wall that the one below meets (`Layer::start`, `end`), so that sheets and battens
  of both storeys end in one line at the corner, also where the walls below have other thicknesses. With 15 and battens of 40 these are 15 and 55
  beyond the studs. Walls that meet on the floor go around their corner by themselves (`wall.md`, section 6).
- **A gable beside a wing.** Where the wall below runs on more than 100 beyond the gable, as a wall that is the gable of the house and the eaves wall of its wing, the new
  one ends with the gable: beyond that the roof of the wing lies on the floor. Openings keep their place over those below.

### What stands on a storey goes up and down with it

Code: `lifting.rs`. `wall.edit`, `floor.create`, `floor.edit` and `floor.frame` have `lift_above`, yes unless said
otherwise. What stands on a wall or floor that is higher or lower afterwards goes along by the difference, and so does what
stands on that, in one step. `lift_roof` of `floor.create` is the same thing under the name of earlier versions; what is said with
`lift_above` counts more.

**What stands on what** is asked of the geometry as it was before the change; nothing of it is kept. Links would need an
answer for every wall that is copied, split, dissolved or deleted; heights that touch need none.

| Thing | stands on |
|---|---|
| floor | the walls that carry it (section 2). One that ends level with the walls keeps to their tops; one that hangs on walls that go on above it goes along only if the whole wall does |
| wall | the floor whose top, or whose joists, are at its foot; a wall that ends at its foot, if both share some of the plan |
| side of a roof | the floors and walls under its plate, but no wall that ends below a roof (`top=roof`) after a change of its own: it goes up to the roof and carries none. One that only goes along with its floor still does. A wall across the plate counts with the height at which it ends at the outer edge of the plate, not with its highest place: a gable wall with `heights=2500;4500;2500` leaves plates at 2500 where they are. One along the plate counts with its highest place, since a straight plate lies on that. If all eaves do the same, the whole roof moves, with the purlins and collar ties that have a height of their own |
| timber-framed wall | the floor whose top, or whose joists, are at its foot. If it ends at the underside of a floor, its height is what lies between then (`timber-frame-wall.md`, section 5) |
| railing along an edge | the floor whose top is at its foot |
| carport or terrace roof | the floor whose top, or whose joists, are at its foot, if the middle of a post is over it. Rafters and the ledger at the house do not count |
| stair | the floor at its foot. Its height is what lies between the two floors then, if it ended level with the upper one; the steps follow by its own rule, a fixed number stays. If its run changes with that, the answer names both runs and the line that keeps the old one. Where the exit was flush with the opening, it also says how far short of the edge or into the floor the stair ends now |

- **On several things** a thing keeps to the one that is highest afterwards. Walls that no longer reach it are named. For a floor all walls
  under it count, also one that did not carry it before: it comes down with the wall that had lifted it, and goes up again with the next one that gets higher. With `lift_above` no the note says by how much it lies too low or too high.
- **The wall that had lifted a floor is deleted.** Nothing comes down with that. The answer says how far the floor lies above the highest wall that is left under it now, with the line that puts it down (*Decke 1 liegt jetzt 100 über
  ihrer höchsten Wand.*), and `model.check` finds it. The drawing remembers it (`Doc::aloft`, in `left_behind` of the file as an entry of the floor without a side; `gap` is how high above the wall it belongs, for strips under its
  joists). As soon as a wall under it gets another height it lies on the highest one again: over walls of 2600 at 2700, one of them to 2750 gives 2750. That ends when the floor is put at a height by hand. More than 300 above
  them it is only told: a wall that low is one of half height. With girders, a timber-framed wall or a wall that goes up beside the floor nothing is said.
  Only while this correction is pending does it require file version 8: 0.7.0 drops floor entries without a side.
- **A floor that comes to where a wall or a plate stands**, because it is new, gets thicker or gets another edge, lifts it onto
  its top. What stood in it before stays; that was said when it happened.
- **What the command itself puts at a height** (`base`, `on_floor`, `height` of a floor) stays there.
- **Loose timbers.** Those that touch or are joined are one group. It goes along if it stands on something that goes, if all it touches
  goes by the same, and if none of it reaches below the lowest top that changed. Every other group that touches what goes stays,
  and is named. Boxes around the timbers decide, without cuts, so a slanting timber touches more than it really does; then the
  group stays and is named rather than moved by mistake.
- The answer says it in one sentence for each direction (*Um 100 mit angehoben: …*) and has it as `lifted`. With `lift_above` no it
  names what stays at its old height.
- **A roof that stays above a wall** (`aloft.rs`). If only the walls along the eaves get lower and walls across them still hold the
  plate, the roof stays. The note names both walls and the gap, and so does `model.check` (`above`) as long as it is so, for a side that
  has its height from a wall. A side with a typed height gets the note only if this wall carried it before, and no find: it may
  be meant to stand there. Less than 3 mm are not told. To bring the roof down, end walls that end level get lower as a whole, not at
  one end: sloping, they would reach into the plate. If one plate goes down and the other one stays, the answer names the way of the one that went.
- **A floor that stays above a wall** (`resting.rs`). The floor stays level, and it does not come down while another wall holds it. If a wall that carried it ends more than 3 mm below it after a change, anywhere under
  the floor, every command that changes walls says so, once for each wall, with the largest gap and the line that brings the wall up again: *Decke 1 liegt bis zu 65 über Wand 1: Dort haben die Balken kein Auflager.*
  The line has `lift_above=no` for a wall that ends up to 50 below: it still counts as carrying the floor and would lift it further.
  What was there before the change is not told again.
- **The check** (`model.check`, `above`) sees only how things are, not what carried the floor before. So it asks what the joists do over a wall that ends up to 300 below a floor which another wall carries; a lower one is a wall of half height and meant so.
  - Joists end over it, or the edge of the floor lies along over it: a warning from more than 3 on, with the words above. Ends that hang in a header or a girder do not count.
  - Joists only pass on over it: nothing up to 20, as a partition is kept a little lower so that it takes no load. From more than 20 on it is a hint: *Wand 5 endet 65 unter Decke 1 und trägt sie nicht. Bei einer Trennwand ist das richtig; soll sie tragen:* and the line.
  - A girder, a loose wall plate or anything else lies on it and reaches up to the floor: it carries the floor, and nothing is said, here and after a change with girders.
  - The line is tried on a copy first. If it is refused, or if the wall would run into a part that belongs to no wall and no floor, or into a girder, the finding has no line.
- **A floor on no wall.** The check also finds a floor that no wall carries any more, with the walls that it lay on last. That is left out where the floor has girders or a timber-framed wall is in the drawing, as those may
  hold it. A wall that ends at the rafters, and one that carries a lower floor, are never named.
- Moving walls or a floor up or down by hand lifts nothing; the answer names what stood on them, loose timbers too, and a stair that
  now ends beside its floor or beside its opening. Deleting a floor, and `wall.above`
  under a roof lift nothing either.
- The window shows the first few notes only. So first comes what no longer fits and needs a hand, then what went along, then
  the remarks of the constructions. One that only went up or down does not repeat what it remarked before.

**The outer layers at the floor** (`floor_edge.rs`). Where a wall stands at the edge of a floor, the layers outside the studs go down
to the underside of the joists, where the wall below ends; otherwise one sees the ends of the joists, or the rim before them, between two storeys.
They follow the floor when it gets another height. This is the rule `over_floor` of the wall (`Wall::skirt`); the length in its layers is
worked out after each change (`hang_skirts`).

- **New walls get the rule by themselves**, from `wall.above` and from `wall.create`, if they have a layer outside the studs and stand at an
  edge. Walls inside, whose outer layer has the floor below it, do not. `wall.frame` with `over_floor` no switches it off, and the wall
  remembers that somebody did (`Skirt::declined`): `wall.above` hands that on, and `outer_below` too.
- **Walls that were there before** keep what they have, whatever else changes, and so do their copies.
- `outer_below` lets the layers go further down, or with a negative number less far, such as for a joint between the storeys; without
  `over_floor` it counts from the foot.
- **What is in the way.** The strip of the outer layers, from 5 before the studs to the outer face, is held against this floor, all others
  between the underside of the joists and the foot of the wall, and the walls that reach up there. A wall counts as it is built: one of which the
  line ends in another wall goes up to the face of that one, so the walls of a wing are in nobody's way. At a corner that goes into the house as much
  as both walls are thick does not count, for the layers end earlier there.
- **The layers go down beside what is in the way** and are left out only there, up to the top of it: sheets get a notch, battens
  begin higher (`Wall::notches`, worked out like the length). If the whole length is taken, they end on the lowest of it; if that is no lower than the foot,
  the wall is inside, or a lower wing goes on beside it, and there is no open edge.
- **What stays open is said once**, for each floor and reason, with the numbers of its sides, the walls, and the stretch if it is not the whole
  wall: the floor stands out before the studs (up to
  500; beyond that it is a balcony or a part of the house), or there is no layer outside the studs. What another part of the house
  hides does not count. It is said of walls with the rule and of
  new ones, when it comes about, not again with every change.

**The inner sheets where a wall stands directly on the wall below** (`storey_lap.rs`). With a floor hung in between the walls, one storey's walls stand on the
other's, and the joint is made like that of two elements (`details.md`, section 2a; a carpenter's answer, December 2026): the inner sheet of one wall stands
over by 27, that of the other stays back by the same, and on the site it is fastened there every 70. No proof.

- **Two values of the upper wall,** as its rules about the floor below are too: `storey_lap` 0 to 300, 0 for none, and `storey_lap_on`, which of the two walls stands over: `lower` (usual) or `upper`.
  The lower one is the proposal because its sheet then stands ready behind the bottom plate when the next wall is put on it, and nothing hangs below a wall at the crane. Both are typed with
  `wall.frame`; no group has them, and new walls have none. Drawings without the value stay as they are.
- **All layers inside of the framing** move, as at the joint of elements. How far is worked out after each change (`Wall::inner`) and comes on top of `bottom` and `top` of the layers.
- **Which walls:** the foot of the upper one lies on the level top of the lower one, and both cover each other in plan with the inner face of the studs, the side of the room and both ends in one line, 1 mm at most between them.
  Both need a panel or boards inside of the framing; a membrane or battens cover no joint. If one of them has none, the other one's sheets would only leave a gap, so they stay as they are.
  A wall drawn the other way round is the same wall. A wall that stands on a floor has no wall directly below it and gets nothing.
- **Openings:** where a door of the upper wall goes down to its foot, the sheet of the lower wall ends at its top, and one that hangs down from the upper wall is left out there.
- **On wood:** if the lower wall stands over, the strip lies on the bottom plate of the upper one, otherwise on the top plate of the lower one. The other sheet has its row on the same plate, so 10 have to be left there, as beside a stud.
- **Three storeys:** a wall can carry a lap at its foot and at its head. Each joint has its own row on the site.
- **Said once,** when it comes about: no wall stands directly below; the two are not in one line; one of them has no inner sheet, with the name of that wall; the plate is lower than the lap and 10 more, or there is none; and a floor hangs before the row.
  Any change can bring it about, also one that only makes the wall below longer with its neighbour or deletes it (`rework`). Walls with the same are named in one sentence. A plate that is too low is told again
  when the lap or the height of the plate changes. In the first three cases no sheet is moved. All but the floor stays a finding of `model.check` (`storey_lap`), one for each joint. **The floor:** `edge` `inside` ends before the inner faces of the walls. If the row lies between its underside and its top, behind joists or the
  layers on them, it can only be driven before the floor is hung. That is all that is said; an order of work is not made up.
- **One of the two walls is dissolved:** its sheets stay where they are and those of the other one lose their lap. `construction.dissolve` says so, with the measure: a gap if the wall that is left stood over, an overlap if it
  stayed back. If both are dissolved, their sheets fit as before.
- **In the window** both values are fields beside the height of a wall in the list of constructions, for a wall that stands directly on another one or has a lap.
- **By hand:** two walls of 2700, OSB 15 inside, bottom and top plate 60, `storey_lap` 27. Lower sheet 0 to 2727, upper one 2727 to 5400, that is 2727 and 2673 high; without it both are 2700.
  The row on the site lies in the middle of the strip at 2713.5. On a sheet of 1250 with half a stud at both sides it runs from 15 to 1235: 1220 / 70 = 17.4 → 18 spacings, 19 places with both corners. The row of the
  upper sheet lies on the 33 that are left, at 2743.5, and is driven in the hall. With `upper` the edge lies at 2673 and the row at 2686.5, on the top plate of the lower wall.

**The outer layers at the corners of the house** (`line_up` in `storeys.rs`). A gable over walls that have none on them ends at the
outer face of the studs of the wall below its end. There its layers outside the studs go on to the outer faces of their partners in that
wall, and one without a partner to the outermost, so that both storeys end in one line.

- Each layer is measured on its own line. At a slanting corner that is another length for each: sheets cover the whole corner, upright
  battens stand where all of them is inside, as in the storey below.
- It is a rule of the place, worked out for walls that are new or get other ends or layers, another side or another foot: at an end that stands
  at such a corner and meets no wall of its own storey. At every other end the layers end with the wall. All other walls keep
  what they have.

**The foot of a wall.** `on_floor` of `wall.create` and `wall.edit` gives the number of a floor instead of `base`: the foot is the top
of that floor. It is worked out once and kept as a height.

### What lies on a wall goes aside with it

Code: `along.rs`. `wall.edit`, `modify.move` and `modify.stretch` have `take_along`, by default the usual value of the settings, no
at first. `house.settle` (*nachziehen*, *settle*) does the same afterwards, for one `wall` or for all. (`along` is the direction of a
motion already, so the choice has a name of its own.)

**Going aside is what the faces of the studs do**, not the line. Other layers, another detail group or the other side of the line move the outer
face of the studs, and that is the same as moving the wall by as much: studs of 200 instead of 160 take floor, roof and the walls above 40 further out. The line is the
inner face of the wall, so a thicker layer inside of the studs pushes them out too; one outside changes nothing. A wall above that was flush with the inner face alone goes by that one.
**The side of a floor or a roof goes by the face at which it lies**, as does the end of a wall above:

- It goes over the studs up to their outer face (less than 20 before it) or beyond: that face. A move of the inner one changes nothing for it.
- It ends before the studs, as a floor between the walls does: the face of the wall on this side, with its layers. Thicker studs that grow outwards leave it where it is. Those that grow inwards push it away.
- It ends on a part of the studs: their face on this side, so that as much of it lies on the wall as before. If another floor comes from the other side as well, both go by the line of the wall and still meet. Thicker studs
  change nothing for them, and a wall that is moved takes both along.

Where the house has its outside is told by the sides of the floors and roofs. Several walls in one command go as one: walls of both storeys that get
the same studs stay in one plane. If the lower storey is changed first, the walls above go out by 40, and studs of 200 in them after that stand 40 before those below.

**What goes by which wall** is asked of the geometry as it was before the change:

| Thing | goes by |
|---|---|
| wall above | the wall right below it with the outer face of the studs in the same plane within 1 mm, or the inner one if one of them is thinner, over a common stretch. If there is none, a wall flush with the edge of the floor it stands on goes with that edge: a storey that juts out keeps doing so |
| end of a wall above that meets no wall of its storey, as at a gable | the uppermost wall below that this end stands over; the wall gets longer or shorter there |
| side of a floor | the wall that carries the floor, runs with the side and is nearest to it. A girder with the side, between it and that wall, holds it: a balcony keeps its posts |
| side of a roof | the wall below it that runs with the side and is nearest; of several equally near the uppermost. It reaches up to the foot of the roof, or there is a floor between them (1 m at most) |

- **It keeps its distance.** A side goes by as much as its wall, square to it. One that juts out goes on jutting out as far. A side
  more than 2 m before its wall belongs to none: that floor stays, with the storey at its edge and the roof on it, and all of them are named.
- **Order:** from below upwards. First, where a wall gets longer, the wall at the corner of the end that moved goes along as a whole. One on whose
  line the new end still lies (1 mm, for ends typed at a slanting corner) stays, and only its own end follows. Then the
  walls above, by their height, the floors, the roofs. Ends of walls that meet one that went follow as always (`wall.md`, section 6).
- **What the command itself moves** is where it was put. Heights stay. Openings, stairs, chimneys, dormers, roof windows, rooms, girders,
  divisions into elements and what was done by hand keep their place on the building, by the rules that they have. An end of a girder at the face of a wall goes with that wall before the girder is cut at the new edge of the floor.
- **All or nothing.** The command is refused and nothing changes if walls under one side go by different ways, if a wall no longer runs
  as it did, if a side would vanish or break, if a neighbour cannot follow, if a stair would stand in or behind a wall
  that was moved, got thicker or has its body on the other side of its line now, if a side roof would not meet its main roof any more, or if a floor or a roof cannot be worked out. The message says what is in the way, and that the wall moves by itself without
  `take_along`. That is tried first: if the wall cannot go alone either, the message is the one of the wall alone.
- **The answer** says it in one sentence, *Mitgenommen: Wand 6, Decke 1, Dach 1.*, and has it as `along`. What
  that only crosses the moved wall or touches its end is where it belongs and is not named as left behind. What lies along it and
  stays is named as without `take_along`: an upper wall with other layers, for example.
  An edge of a floor right over the wall with air between, up to 1000 or with a wall on it that goes by the one below, is tied to nothing and
  stays: *Über Wand 1 bleibt, wo es war: Decke 1, Seite über Wand 1 (300 höher).*, with `take_along` or without. Each edge is judged by its own way
  square to itself, so one that went along does not hide one that stayed.
- **Off the floor.** A wall that stood on a floor and lies wholly beside it afterwards, at the same height and on no other floor or wall, is named:
  *Nicht mehr auf Decke 1, nichts darunter: Wand 5.* It does not matter which command did it. As long as the floor is under a part of its studs, nothing is said, nor of a wall that the answer names as left behind.
  For a floor between the feet of the walls that stays, the answer gives the distance the wall moved across the edge and the line for changing the outline.

**Afterwards.** Once a wall has gone, geometry does not tell any more what lay on it. So the drawing keeps for each thing that was left behind
the side, the wall and the distance that it had (`Doc::strays`, `left_behind` in the file). It is no link: nothing moves unless somebody asks. An entry goes away when the distance is right again,
when the thing or the wall is gone or runs another way, and when the thing itself is moved by hand. Moving the whole house keeps it.
If two walls lie under one side and only one of them got other layers, the side cannot go along with one alone. Both walls are kept then: the note says how far it is off and why it cannot be brought along, and `house.settle` refuses with the same
reason until both agree. A wall under such a side that was moved is named, but nothing is kept: a step in the house is meant.
A wall that only gets another name or height did not go anywhere and leaves nothing behind. If a wall above that was left behind is deleted,
what lay on it goes by the wall below from then on.
Drawings from before have none.

- The note says how far each thing lies too far in or out now.
- Without `take_along` one note names all that stayed and the one line that brings it along: *„nachziehen wall=2“*, or *„nachziehen“* if things
  were left behind at several walls. If that would be refused, the note has the lines for each thing as before.
- `house.settle` with nothing left behind changes nothing and says so.

### The name of a storey

Code: `storey_names.rs`. A storey (*EG*, *Obergeschoss*) is a name and carries no height. There is one representation of it, the
attribute `storey` of an element; everything reads that: lists, plans, views, selection, and the files that go out. IFC and
cadwork files fill it when they are read.

- **Who has it.** Of a wall, floor, roof or stair it stands in the recipe, which gives it to all parts; so a part that is made later has it
  too. `storey.name` gives it: one timber stands for its whole wall or floor, a loose timber for itself. An empty name takes it away.
  A name is written in one way: `eg` becomes `EG` if other timbers have that. Who gives up a wall keeps the names on its parts.
- **What is new** takes the name from the geometry if none is given (`storey` of `wall.create`, `wall.above`, `floor.create`, `stair.create`): a
  wall or a stair from the walls with their foot at its height, a floor from the walls that carry it. If these do not agree, it gets
  none. A floor therefore belongs to the storey below it (*Decke über EG*). Roofs and loose timbers get none by themselves.
- **Copies** keep the name, unless they stand 1000 or more higher or lower.
- **Where it counts.** `edit.show` with `storey` shows one alone, `edit.select` and `edit.select_like` choose by it, `view.save` keeps it as a
  filter. `list.export` and `list.cutting` take one storey, and so do the lists in the window, where it can be given in the
  properties as well; the production list gets a column as soon as there is a name. `sheet.plans`
  draws one plan for each storey (`by=storey`), or the plans of the walls or groups of one (`storey=EG`). IFC gets one `IfcBuildingStorey` for each,
  BTLx the attribute `Storey`.
- **Their order** is that of their heights: the lowest foot of the walls, or without walls the lowest timber. This height goes into the IFC file.

### Not built

- **Order.** One command makes the usual house: walls, floor, walls, floor, roof.

To settle first:

- **Walls of the ground floor with different heights** give no floor today. A split level needs two floors.

**Drawings from before these rules** keep the parts of their floors as they are saved until a floor is worked out anew: by a change of the floor
itself or of a wall that it goes by. A new name, storey, material or language is none. A note then says how many parts changed because of the rules (`constructions.md`, section 5). Then the timbers along
askew sides, the joists that stand aside and the ends of joists between walls (with `from_walls`) are those of today. What was changed by
hand stays with the part of the same key; the file keeps these changes, not a version of the rules.

## 8. Limits and open points

- 200 sides, 100 m in both directions, 100 openings, 8 layers, 10 000 parts.
- 500 walls under and on one floor.
- Nothing nails pieces side by side together, and nothing bolts a splice; whoever builds it adds that.
- Pieces side by side need a wall square to the joists.
- Blocking and rim stand square to the joists and to the floor. Along a wall that slants there is no blocking.
- Battens are cut square; along a slanting wall they end where their whole width is free.
- A girder lies level, is one timber wide and carries only the floor it belongs to; a beam drawn
  by hand is no girder for a floor. What is said at once about the headroom of a stair knows floors only; `model.check` measures it
  to girders and posts too.
- 100 girders.
- Openings are rectangles. Round ones and stairs that turn need a panel cut by hand.
- One direction of joists for the whole floor. For a house with wings, make a floor for each.
- The joints between rows of sheets have nothing under them from joist to joist; that is usual with tongue and groove.
