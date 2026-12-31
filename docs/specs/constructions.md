# Constructions: walls, roofs, floors, stairs, carports, railings and windows that stay what they are

A wall is drawn with two points and stays a wall: when its height, its openings or its framing change, its
parts follow. So does a roof with its pitch, its overhang and its rules, a floor with its joists and openings, and a stair with its steps. What is said of a roof below holds for a floor and a stair. This document states how, in our own words;
what a wall consists of is in `wall.md`, what a roof consists of in `roof.md`, a floor in `floor.md`, a stair in `stair.md`, a carport or terrace roof in `canopy.md`, a railing in `railing.md`, a timber-framed wall in `timber-frame-wall.md`, a window in `window.md`. Code: `crates/frato-session`,
`constructions.rs` (the mechanism, which knows neither walls nor roofs), `handwork.rs` (telling what was changed by
hand), `former.rs` (the same across files of other versions), `partly.rs` (walls of such a file that stay as they are), `aged.rs` (what becomes another when such a file is changed), `recipe.rs` (the list of kinds), `wall_plan.rs`, `wall_layers.rs` and `walls.rs` (walls), `roof_plan.rs`,
`roof_rules.rs`, `roof_openings.rs`, `dormers.rs` and `roofs.rs` (roofs), `gables.rs` (walls that end at a roof), `floor_plan.rs`, `floor_rules.rs`, `floor_openings.rs`, `floor_girders.rs`, `floor_walls.rs` and `floors.rs` (floors),
`stair_plan.rs` and `stairs.rs` (stairs), `canopy_plan.rs`, `canopy_rules.rs` and `canopies.rs` (carports), `railing_plan.rs`, `railing_edge.rs` and `railings.rs` (railings), `timberwall_*.rs` and `timberwalls.rs` (timber-framed walls), `window_plan.rs`, `window_follow.rs` and `windows.rs` (windows and house doors in walls).

## 1. What the drawing keeps

A construction has a number, a name, a **recipe** and a memory of what became of its parts. The recipe holds the
values, for walls the `WallSet` of `frato-wall` and the language of the part names. It always gives the same parts,
and each part has a key that says what it is, not where it stands (`w2/l1/stud5`: wall 2, layer 1, fifth stud; those of a
roof are in `roof.md`). The memory says which element each key became, which joint each joint of the recipe became, and which keys were deleted.

The parts are ordinary elements. Every command works on them, lists count them, files of other programs get them.

## 2. When the values change

The old recipe and the new one are both worked out and compared key by key, as one undo step:

- **The same key** keeps its element, and so its number, its place in the selection and in its assembly, and the
  joints that were made on it by hand.
- **A new key** becomes a new element. If all other parts of its wall or roof are in one assembly, it goes there too.
- **Top plates under an edge with kinks** are counted from the left. If a row gets more or fewer of them, each plate keeps its
  element if one lies in the same place afterwards, whatever its number is then; the others go as below. Code:
  `constructions/plates.rs`.
- **A key that is gone** takes its element away. Joints made by hand go with it, and a note names them and the other timbers that lose a bore or a cut by it. A row of bores or fasteners, or a notch, goes on in the timbers that are left ([fasteners.md](fasteners.md)). If somebody wrote something on
  the part or changed it, a note names the part and what that was: the text of a remark, of a field of one's own, of a material or a group, and a number by hand. Of a long text it has the first
  60 characters and `…`. It names up to ten parts, fewer if their texts are long, and counts the others. If the whole wall, floor,
  roof, stair or window was deleted, the note says that they were deleted with it, not that they are no longer needed. The
  parts of a layer that a new build-up lacks are no longer needed.
- If the new values cannot be worked out, the command is refused with the reason and nothing changes.

**Another build-up.** The keys count the layers, but the parts belong to a layer and not to its place in the list. When the
layers of a wall, floor or roof change, a layer is the same as before if it lies on the same side of the studs, is of the same
kind (studs, sheets, boards, battens, counter battens) and is the same one of its kind, counted from the studs outwards. So the
studs of an outer wall stay the same studs when only the framing is left, and get their sheets back as new ones. The parts
of a layer that is gone go, and what was deleted of them is forgotten.

**What was changed by hand stays.** The old recipe says what a part was. Whatever of the element differs from that
was changed by hand and is kept, each of these by itself: the place along the wall, across it and in height, the
direction, the section, the length, the outline and the thickness of a sheet, name, material, colour, group, subgroup, and
whether it is auxiliary. The rest follows. A stud that was moved along the wall still gets longer with the wall; one
that was cut to length keeps its length. A note names up to ten such parts and what of them was kept. Remarks and
values of the user's own are never touched and only mentioned when their part goes. Its number by hand, its assembly and whether it is hidden belong to the element and stay with it. A remark that the recipe wrote changes with the recipe until
somebody writes another one.

When an opening, girder or element joint divides a timber, do not lay a new piece over wood kept by
hand on that line. This includes the loose end of a sawn timber even if the first piece is gone.
Refuse the change and name the wall, floor or roof and the timber. On a roof this holds for
rafters only: battens kept by hand never hold up a change of the roof.

**On a slope**, keep the place set by hand along the level line, measured from the anchor of the construction.
For a common rafter this is the distance along the eaves, for a hip the distance square to its run in plan,
for a batten the distance along the batten. A new division moves only parts whose place along that line was not
changed. In the other two directions keep the displacement of the held point, in millimetres up the slope and
square to it. A part turned by hand keeps its place and direction in the construction instead.

When the length axis itself slopes and was not turned by hand, keep how much was added or taken off at each end.
Shortening the foot by 200 leaves the head at the new ridge. Two exceptions keep the length given by hand:
a piece cut at the far end alone to less than half the shorter of the old and new recipe lengths, and one that would otherwise be shorter
than the larger side of its section (or the new recipe length if that is less). A level batten keeps its cut
length even when its faces follow the pitch.
If following the slope takes a piece below that halfway mark, it keeps this shorter length on the way back
and the note names it among the parts whose size was kept.

**What is left of a sawn part takes its place.** Cutting through leaves the part on the first piece; the others are timbers of
no construction. If that piece is deleted, the part passes to the piece that was sawn from the same timber and goes on where it
ended, the kerf allowed for, with the same axes, section, name and group. From then on that is a part changed by hand, as if
its first end had been cut off, and joints, neighbours and lists find it. Of several pieces deleted at once each passes on what it would have got. If the piece
in between is gone, was moved or is called otherwise, or if all of the wall, floor or roof is deleted, nothing passes on.
A timber that somebody drew in the same line does not count, whatever it is called. Geometry does not tell the two apart, so the
program remembers what was sawn. Undo knows it, **a file does not**: of a timber sawn before the drawing was saved and opened the
rest stays loose, as in files of earlier versions. Opening a file never passes a part on.

**A part that was deleted stays deleted**, and so does a joint of the recipe. A cut of the recipe that was made for the sake of another part, such as
that of a loose wedge beside a riser (`stair.md`, section 5), goes with that part or its housing although it does not name it, and comes back with it. `construction.reset` makes the chosen parts
what the recipe wants; with the number of a construction, all of them, and the deleted ones come back.

## 3. Moving, copying, dissolving

- **Moving or turning all parts of a wall or roof** moves the wall or roof itself, if it stays upright: any displacement,
  and any turn about a vertical axis. The neighbours of a wall open or close the corner. "All" means all that are left.
- Moving some of the parts is a change by hand.
- **Tipping or mirroring all parts of a wall or roof** leaves plain parts, and a note says so. The neighbours of a wall end
  as if it had never been there.
- **Copying all parts of a wall or roof** (`modify.copy`, `modify.divide`) makes another wall or roof with the next free
  numbers, with its openings, with what was changed by hand and without what was deleted. A wall that is copied
  without its neighbours ends as if it had been drawn there alone, so studs that belonged to a corner are gone; one
  that is copied to a place where it touches others joins them. Copies of some of the parts, and mirrored ones, are plain
  parts; for mirrored ones a note says so.
- **Deleting all parts of a wall or roof** deletes it.
- `construction.dissolve` leaves plain parts where they are. It takes all walls that touch, because the corner
  between a wall and plain parts could not be kept right.

## 4. Walls

**Numbers.** Walls and openings are counted through the whole drawing. The commands take a wall by its number
(`wall`), or by any of its elements.

**Sets.** Walls that touch belong to one construction, directly or through others. Two walls touch if their feet are at
one height and an end of one lies within 5 mm of the base line of the other, which is the inside face; that is when
`frato-wall` makes a corner or a tee of them. The sets are worked out anew after every change: drawing a wall between
two sets makes one of them, and it keeps the lower number; taking it out makes two, and the one with the lowest wall
keeps the number. Nobody has to join walls, and nobody can forget to.

**Build-up** (`build_up`), from the inside to the outside:

| Key | Layers |
|---|---|
| `outer` | OSB 15, studs 160, gypsum fibre board 15, counter battens 40 |
| `inner` | gypsum fibre board 12.5, studs 100, gypsum fibre board 12.5 |
| `frame` | studs 160 |

**Layers of one's own** (`layers`) are one line of text, from the inside to the outside, separated by semicolons: a word,
the thickness, and the material if it is not the usual one (C24 for timber, OSB/3 for sheets), for example
`platte 15 OSB; ständer 160; konterlattung 40` or `panel 15 OSB; studs 160; counterbattens 40`. The words are
`platte`, `ständer`, `lattung` (lying), `konterlattung` (standing), `dämmung`, `folie`, `luft`; `panel`, `studs`,
`battens`, `counterbattens`, `insulation`, `membrane`, `air`. The last three of each take up room and make no parts.

**Names.** Schwelle, Rähm, Ständer (all that stand upright, also the short ones), Riegel, Sturz, Brüstungsriegel, Latte,
Konterlatte; bottom plate, top plate, stud, nogging, lintel, sill, batten, counter batten. A sheet is called after its
layer (Beplankung innen, Beplankung außen). The group of a part is its wall, the subgroup its layer. The names are data
of the drawing: they come in the language of the window, one for all constructions (`commands.md`, "Language of the names"), and what was named by hand stays.

**Openings.** `at` is a point on or beside a wall (up to 500 mm); it gives the wall and the distance from its start.
`measure` says which place of the opening is meant: the near edge, the middle or the far edge. When a wall gets another
start, its openings stay where they are; when it gets another end, too.

**Counter battens** lie on the studs: as long as their grid is that of the studs, it follows a new spacing.

**Joints.** Where timbers of a wall only meet, no joint is made (`ConnectionKind::Butt`). Those that end under a
slope are cut by one.

**The upper edge** is level, typed in as heights, or that of a roof over the wall, which it follows. The recipe keeps both the
link (`under`: wall and roof) and the edge as it was worked out last, so that a wall can be built without its roof. See
`roof.md`, section 5.

**A window** belongs to an opening of a wall by its number (`window.md`, section 5). It has parts of its own, and the wall keeps in
the opening where its layers end there (`reaches`). What the joiner brings (`Constructions::bought`) is not cut and stands in no list
of timbers.

## 5. In the file

`model.json` has the key `constructions`, a list, left out when empty: `id`, `name`, `recipe` (`kind`: `walls` with `language`,
`set` and `under`, `roof` with `number`, `name`, `language`, `corners`, `sides`, `next_side`, `openings`, `dormers`, `rules`, `material`, `timbers`, `floor` with `number`, `name`, `language`, `corners`, `sides`, `next_side`, `along`, `level`, `edge`, `openings`, `walls`, `rules`, `joint`, `above`, `below`, `sheets`, `battens`, `material`, or `stair` with `number`, `name`, `language`, `start`, `along`, `side`, `bottom`, `height`, `rises`, `goings`, `rules`, `limits`, `material`, or `canopy` with `number`, `name`, `storey`, `language`, `stand`, `wall`, `start`, `along`, `base`, `length`, `depth`, `height`, `rise`, `posts`, `fixing`, `rules`, or `railing` with `number`, `name`, `storey`, `language`, `edge`, `stair`, `gaps`, `rules`, `material`, or `timberwall` with `number`, `name`, `storey`, `language`, `points`, `closed`, `base`, `height`, `posts`, `rails`, `braces`, `crosses`, `stepped`, `sill_through`, `openings`, `longest`, `infill`, `rules`, or `window` with `number`, `name`, `storey`, `language`, `opening`, `hold`, `unit`, `rules`, `host`, `spot`, `material`, `remark`), `made` (`parts`: key and element, `deleted`, `joints`, `deleted_joints`) and `by_hand` (see below). **The keys are part of the file format.**

A file is never refused for this. A construction whose recipe cannot be read or worked out, or that claims a number or a
wall that another one has, is dropped; its parts stay as plain parts and a note says how many there were. So a drawing
with a kind of construction of a later version opens. Limits: 2000 walls, roofs, floors, stairs, railings and windows, 1000 constructions; while reading, 240 000 parts
and joints.

**What was changed by hand is noted while saving** (`by_hand`), because the version that saves is the one that worked the
parts out. Under `parts` stands, for each part that differs from its recipe, the key and the element as the recipe gave it;
under `joints` the same for joints. Both are left out when empty, but `parts` stays with `remarks`. Under `elements` stand the elements of a wall, floor or roof as they were worked out (below).
A construction that nobody touched and that has neither elements nor remarks has `"by_hand": {}`.
`remarks` says that the drawing has remarks and that those by hand are noted as well. It only counts as `true` and with `parts`; otherwise remarks are found as in
files without it (below).
Whatever is not named there is as the recipe made it. So a later version that works the same values out in another way can
tell the two apart:

- Opening a file changes nothing, whatever the program would make of its values today.
- A wall, floor or roof that only gets other words, such as a name, a storey, a material or a language, keeps its parts where they are, and what is remembered of them
  (`Former::reworded`), unless the weight of another material takes it apart in another way. So do the walls that end at such a roof. If one of these walls changes so that its upper edge is worked out again, the roof and all its walls are.
- **Walls** are one construction as far as they meet, but not all are worked out anew (`partly.rs`). What this version makes of the values before and after a
  change is compared wall by wall. Where that differs, or parts are moved or set back, the wall is worked out anew, and so are the walls that touch it, and walls whose parts would lie in those of such a neighbour if they stayed. The parts of all others stay as they are, and
  what is remembered of them too.
- A note names every wall, floor and roof that got parts by the rules of today, and how many parts would have been others without any change.
- At the next other change of any other construction, all its parts that were not changed by hand become what the program makes of
  them now, as if it had always done so. Parts that it no longer makes go, new ones come.
- A note names the parts that only this version makes, by number and kind: a packing beside a dormer, a nogging. It stands in one note with those that changed.
  This includes rafters that the old roof never had, also when the whole roof is copied to another place. Parts taken out by hand stay out.
- A note names the parts whose place, length or cuts are others only because of that (`aged.rs`): how far they went, how much longer or shorter they are, or that they are cut in another
  way; the ten that changed most, and the number of the rest. The finished parts are compared (`frato_timber::Finished`), as they were and as this version makes them of the
  values before the change, and what differs by no more than 0.1 at every corner is the same. So what the change itself makes of a part is not named. Walls that end
  at such a roof are compared as well. The note also names the timbers outside that were joined to a part that went elsewhere or touched it and do not any more as before.
- **Elements of a roof.** `by_sides` in `by_hand` says that each side of the ridge found its own joints. Without it the roof is held against what the joints of version 0.2.0 give, the same on both sides, and if that differs its elements stay
  as they were there until it is worked out anew. A note then says that it is divided in another way. Saved before that, the mark is left out again.
- **Elements** (`former_elements.rs`). What an element weighs and where it hangs belongs to the timbers in the drawing. So `elements` keeps for each element of a wall, floor or roof all that this is worked out from:
  key, name, number, from and to, keys of its parts, layers without parts, rooms with insulation, plates and studs that carry. They count until the wall, floor or roof is worked out anew, whatever the program makes of the same values by then; then a note names it if its timbers are divided in another way.
  They are read as hostile input: at most 10 000 elements, finite numbers within the drawing, unit directions, sound outlines with at most 2000 corners, every key and part once and of the wall, floor or roof it claims. `in_no_element` names the parts that are in none, such as a ridge purlin.
  A part that is there and in neither, an element without insulation or a layer that all of today's elements of its wall, floor or roof have, or the same room twice: if anything is wrong the list counts as missing.
- **Files without `elements`,** of versions up to 0.2.0 and of builds before this. A wall or floor whose parts are all where this version puts them has the elements of today. One in a single piece has all its parts, whatever they are, unless something is another from which its weight or points come otherwise:
  a plate, or a batten in a layer with insulation; in a floor any joist that stands elsewhere. In all other cases the assemblies say at most what is in an element. It is **not certain** then: no weight, no centre, no points, no loads and no sum in the list, on the sheet and in the window, but why. Opening such a file names these walls and floors.
- `construction.reset` with `rules` works a wall, floor or roof of an older version out by the rules of today. What was changed by hand stays. Without `rules` nothing happens to such a construction until somebody says `true` or `false`, so nobody loses changes by hand to a question that was left open.
- What was changed by hand stays, as in section 2.
- Saved before such a change, the file still says how the parts were made.
- **Remarks in files without `remarks`,** of versions up to 0.2.0: a part with nothing but a remark by hand is not noted there. A remark that the recipe does not give
  today counts as written by hand and stays. Only where this version makes the part in another way or not at all, one with the words of the recipe's own and other numbers, such as
  `2 Balkenschuhe 80 × 240` in a floor, counts as the recipe's and changes with it. No recipe writes remarks today; those of floors up to 0.4.0 go when the hangers of steel come.

A part whose note cannot be read is held against what the recipe gives today. So is every part of a file without
`by_hand`, from versions before there was one: what differs counts as changed by hand there and stays until it is reset, and
parts with keys that the program does not make are plain parts.

## 6. For another kind of construction

A kind is a variant of `Recipe` with an answer in each of its functions: work out the parts and joints, say which unit (one
wall, one roof) a key belongs to, move, leave a unit out, give other numbers for a copy, show the values. What it gives:

- `Built::parts`: a key, the element, and the **anchor**, the frame in which a place that was changed by hand is kept: along
  the wall, along the side of the roof and up from its plate, across and along the joists of a floor, or along a stair from its start. Keys start with the
  number of the unit (`w2/...`, `r1/...`, `f1/...`, `st1/...`, `c1/...`, `rl1/...`, `tw1/...`, `win1/...`), because no two parts of a drawing may share one. Parts whose keys begin
  with the same two steps share their anchor. Those of a canopy, of a railing and of a timber-framed wall do not: each has its own, in the middle of its section
  (`hold`), so that one with another section stays where it belongs.
- `Built::bays`, only of a construction whose timbers fill the room between others: which bay each of them is in. A length changed by
  hand then keeps its difference to the recipe and not itself, see `timber-frame-wall.md`, section 5.
- `Built::joints`: a key and `JointParams` that name the elements by their place in `parts` (`ElementId(0)` is the first).
  Of a joint that was changed by hand what was changed stays, a diameter, washers or a number; everything else, its place above all, follows
  the recipe. Fasteners that were put elsewhere go along with their timbers as those of `fastener.create` do. Those at a timber that
  was changed by hand lie as that took them along. Cuts and notches at ends stay whole and follow their end. One whose part is missing is left out. If the recipe has no joint there any
  more, one that was changed by hand becomes a joint like any other as long as both timbers are there and it fits;
  when the recipe has a joint with the same key between the same timbers again, it is that joint, as it was changed. A note names those that stay and those that went.
- `Built::outlines`: closed lines that show the construction where it has no parts, as the surfaces of a roof do. They are in
  the scene (`Scene::outlines`) as long as not all parts of the construction are hidden.
- `needs_parts`: whether it is nothing without parts. A roof without timbers still is a roof.
- `settled`, if units of the kind join each other or follow units of another, as walls follow a roof and windows their openings. It gets the recipes as
  they were, so that only what changed is worked out.

## 7. Limits and open points

- That a part was hidden, in an assembly or in a storey is not said when it goes. A hidden part that goes and comes back with `undo` is visible.
- A new version of the program shows only when something is changed. Stairs and windows also get what it does better with
  a new name alone.
- Numbers in keys are counted (`stud5` is the fifth grid line). With another spacing the fifth stud is another
  place, but the same element.
- The number of an opening or a wall can come back after the last one was deleted.
