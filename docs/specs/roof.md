# Roof

What `frato-roof` works out, in our own words. Sources are trade practice (laying out hips, valleys and jack
rafters by hand), school geometry and the public descriptions named in `workflows.md`, section 3.10, for *what*
such a function is asked for. The method for the surfaces is the known one of a moving front ("straight
skeleton"), written by ourselves; crates that were looked at are in `docs/dependencies.md`.

The crate is pure calculation: millimetres, radians, Z up, no session, no kernel, no window.

## 1. Input: outline and sides

- One closed line of walls, any simple polygon, clockwise or not. Courtyards are further closed lines inside it.
- Side *k* runs from corner *k* to the next corner. Sides are counted through, the outline first, then each
  courtyard. Texts count from 1.
- Each side has one profile:
  - **Eaves** (`Side::Eaves`): `height`, `pitch`, `overhang`, `breaks`.
  - **Gable** (`Side::Gable`): `overhang`. The surfaces beside it reach out over the wall by that much.
- `height` is the height of the **roof surface**, the upper edge of the rafters, in the plumb plane through the
  side. The side is the outer face of the wall plate. With the top of the plate and the depth of the rafter that
  stays above the birdsmouth ("Obholz", square to the rafter): height = plate + Obholz / cos(pitch). The function
  `eaves_height` does this sum and `FramingRules::above_plate` gives the Obholz that fits the rules.
- `overhang` is measured level and square to the side. The surface runs on downwards with its pitch.
- `breaks`: from a height upwards another pitch, up to four times. Flatter above: mansard. Steeper above:
  sprocket ("Aufschiebling").
- **Half hip** ("Krüppelwalm"): an eaves side whose height lies above that of its neighbours. No separate kind.
- Unequal pitches with the same overhang give eaves at unequal heights, and a short piece of verge at the corner.
  Whoever wants one gutter line chooses overhang = (height - gutter height) / tan(pitch).

## 2. Surfaces

Picture a level cut through the roof that rises. Seen from above it is a closed line that shrinks: a pitched side
moves inwards by 1 / tan(pitch) for each millimetre of height, a gable stands still, a side with higher eaves
stands still until the cut reaches them. What a side sweeps is its surface, the path of a corner is a hip (corner
of the open area) or a valley (corner that points into it), and where two sides close on each other there is a
ridge. This one picture covers unequal pitches and heights, gables, breaks, half hips, courtyards, and lower
wings that run against a wall.

- Everything that happens at one height is resolved together, so squares, crosses and other regular houses come
  out exactly: a square with equal pitches gives a point, no ridge of length 0.
- Points nearer than 0.01 mm are one point.
- The result is checked before it is handed out: the surfaces close, their corners lie on their planes, and their
  areas in plan add up to the outline with overhang. If not, the answer is the refusal "cannot be worked out with
  these values", never a wrong roof.

**Neighbours in one line.** With the same values they share one surface (`Surface::sides` names both). With
different values a plumb step stays between them, square to the wall: the higher part ends in a verge, the lower
one at a wall. The same happens when sides come into one line further up.

### Kinds of lines

| Kind | German | What it is |
|---|---|---|
| `Eaves` | Traufe | lower edge of a surface |
| `Verge` | Ortgang | edge at a gable or beside a higher part, the surface on the inner side |
| `Ridge` | First | two sides facing each other; level if they are parallel, whatever their heights and pitches |
| `TopEdge` | Pultfirst | upper edge of a surface with nothing behind it |
| `Hip` | Grat | outer corner |
| `RidgeHip` | Verfallgrat | hip that climbs from the end of a lower ridge to a higher one |
| `Valley` | Kehle | inner corner |
| `Break` | Knick | the pitch of one side changes |
| `Wall` | Wandanschluss | the surface runs against a wall that goes on upwards |

Every line has its lower end first, its true length, its slope, one surface or two, and for plumb edges the side
whose plane it lies in. A ridge between sides that are not parallel slopes; it counts as a ridge if the sides are
no neighbours and face each other within 44.5 degrees. Sides at 45 degrees are common and meet in a hip, so the limit lies
beside them: neither the place of the house nor corners rounded to a tenth of a millimetre decide.

### Refused, with a text in both languages

Fewer than 3 corners, more than 200 sides, numbers that are not finite or beyond 1 km, an outline that crosses or
touches itself, a courtyard outside or touching, a side under 1 mm, a corner under 5 degrees, a pitch outside 1 to
85 degrees, breaks that do not rise, an overhang below 0 or over 5000 mm, overhangs that swallow a side or run
into each other, gables only, and a roof that does not close because only gables stand around a part of it.

Solved with a note: a side whose eaves lie above the finished roof gets no surface.

## 3. Timbers

Input: the solved roof and `FramingRules`. Output: `Framing` with members, connections and notes.

**Decision on length.** A member is the shortest square-ended blank that the finished timber can be cut from. The
joints only take away; none of them makes the blank longer. So the length is the one to order, without oversize.

Frames are those of the timber model: origin at the start reference corner, X along the length, Y across the
width, Z up the height. Rafters, hip and valley rafters start at the bottom, and Y is always level. Purlins and
plates run with the house on their left; their face `YMin` is the outer one.

### Defaults

Rules of thumb, not a proof of strength. Rafter, spacing, birdsmouth, plate, purlins and both overhangs can have other values in the settings (`settings.md`, "What new constructions are made of").

| Rule | Default | Remark |
|---|---|---|
| `rafter` | 80 × 200 | |
| `spacing` | even, at most 800 | middle to middle |
| `birdsmouth` | 40 deep | square to the rafter; less where the seat would get longer than the purlin is wide |
| `eaves_cut` | plumb | or square, level, plumb and level |
| `plate` | 120 × 120 | none possible |
| `middle_purlins` | none | each by height of its top or share of the slope between the walls |
| `purlin` | 140 × 240 | middle purlins and the purlin under a break |
| `ridge` | purlin 140 × 240 | or board, or none |
| `hip` | 120 × 240 | |
| `valley` | 120 × 220 | as deep as the plumb cuts of the jack rafters up to 38°; a deeper one runs into the cladding of the walls at the inner corner, and 260 at 35° into their top plates, which stay level |
| `backed_hips` | yes | no: the hip rafter lies lower and stays square |
| `collar_ties` | none | section and height of the underside |
| `shortest` | 300 | rafters shorter than this on their middle line are left out and counted in a note; so no slivers beside a hip |

### Where the rafters stand

- Surfaces that face each other over a level ridge, and all surfaces of one side, share one set of places, so
  rafters stand opposite each other and the upper ones of a mansard over the lower ones.
- The first and the last rafter lie flush with the verge, or beside the wall.
- **Even:** a rafter also stands at each end of a hipped ridge and under the point of a hipped end ("Anfallspunkt").
  Between these fixed places the gaps are equal and at most the given spacing; from there to the corner likewise.
  With equal pitches the jack rafters of both surfaces then meet at the hip.
- **Fixed:** always the given distance from the chosen end. Left and right are as seen from outside, in front of the
  side with the lowest number. From a hip corner the first rafter stands one spacing away. A place nearer than two
  rafter widths to the rafter at a verge is left out.

### What cuts what

- **Eaves:** as chosen, through the edge of the surface. Hip and valley rafters are always cut plumb there, along
  both eaves; level cuts go through them at the same height.
- **Ridge without board:** opposite rafters lean against each other, both cut plumb. Under equal pitches they are joined
  (`RidgePair`); under unequal ones each has its own plumb cut, since the joint would cut on the plane that halves their angle. With a
  **board**, its upper edges lie in the surfaces and the rafters end at its sides. With a **purlin**, the rafters lean against each
  other and have a birdsmouth on it.
- **Ridge purlin under unequal pitches.** Its top is always as high as the birdsmouths allow: on neither side deeper than given, or than a seat up to
  the ridge allows. A seat is what the notch covers of the top of the purlin, measured level. The place across the ridge follows in this order:
  1. In the middle, if both sides have a seat of at least 30 there. The notches may differ in depth.
  2. Else moved towards the flatter side by the least distance that gives both at least 30.
  3. Else it carries the flatter rafters alone: its face lies in the plumb cut of the steeper ones, and the flatter ones have their usual notch over its
     whole width. The steeper ones have none there. The step from 2 to 3 is a jump and is meant to be: a few millimetres of seat carry nothing.

  A note (`ShortSeats`) names each side below 30, says that rafters without a seat have to be held at the ridge, and names the least width of the purlin in steps
  of 20 up to 300 that leads to 1 or 2, or that there is none. Between equal pitches the purlin stays in the middle whatever its width; below 60 the note comes there too. The
  30 are a rule of thumb, not from a standard. Two purlins that meet in a corner are mitred where their middles cross. By hand, rafters 200, notch 40, purlin 140: 22 and
  27 degrees, in the middle, the top 200 / cos 27 = 224.47 below the ridge, where the steeper rafters lie on it up to the ridge (70) and the flatter ones
  70 - (224.47 - 200 / cos 22) / tan 22 = 48.3. 35 and 45 degrees: 15.25 aside, seats 30 and 54.75. The least width is 60 + (200 / cos b - 200 / cos a) / tan a: for 30 and 45
  degrees 149.9, so on 140 the flatter ones lie on it alone (80), and 160 is named; against 30 degrees the limit on 140 lies at 43.8. 30 and 60 degrees: 352.8, none is named.
  A middle purlin lies under one side only, at the height that its pitch asks for.
- **Hip rafter:** its middle lies under the hip. Backed: the top reaches the hip and is bevelled by two plane cuts
  in the surfaces ("Abgratung"). Not backed: lowered until the higher of its edges touches the surface.
- **Valley rafter:** its top is flat and its middle lies in the valley line; it is not hollowed out. Where one of the
  two surfaces falls away beside it (very unequal pitches), that side is bevelled like a hip rafter.
- Where a hip and a valley nearly coincide, beside a step of a few millimetres in the outline, one timber does for
  both.
- **Without a wall plate** every rafter lies on the wall with its whole height, its underside on the outer edge of the
  studs. There is nothing in the roof that a hip or valley rafter could be notched over, so it gets no lower than the
  rafters beside it: where the given section is too high for that, it is as high as fits, in full centimetres, and a note
  says so. The layers outside of the studs are the wall's business.
- **Jack rafters** end at the side of the hip or valley rafter: one upright plane, which on the sloping rafter is the
  compound cut ("Schifterschnitt"). It is a `Trim` linked to that side where the timber model can link it, that is
  where the rafter's axis meets the side and a single plane makes the end; otherwise a plane cut.
- **Where a hipped ridge ends** the pair of rafters goes through, the hip rafters end at its sides and against each
  other, and the middle jack rafter fits between them with two cuts. Without a pair there the hip rafters meet on
  the plane that halves their angle. Over skew corners that plane is not the one of the ridge: the hip rafters are cut on it all the same, and beside
  the pair only at its sides, never along its cuts in the ridge. Three or more hip and valley rafters at a point are all cut that way.
- What reaches into the next surface at such a point is cut down to it, so nothing stands out of the roof: hip rafters to 0.05, others if it is
  more than 0.5.
- Of two timbers that meet, the one that ends there gives way to the one that runs past.
- **Break:** both rafters are cut plumb on the line. The upper one stands on a purlin whose outer face lies in it.
- **Plates and purlins** carry each rafter with a birdsmouth: seat on the top, heel at the outer face. They run out
  to the verge. At right-angled corners they lap by half their height, at others they are mitred. Middle purlins do so
  only where they meet under the hip or valley; at different heights each one ends there by itself. Hip and valley
  rafters are notched over them (`Notch`). Ridge purlins that meet are mitred; where the ends of two ridges lie
  close together the lower purlin gives way.
- The share of a middle purlin counts from the wall to the highest place of its side over the walls. The overhang above the high wall of a lean-to
  does not count: 50 % is the middle between both walls.
- A middle purlin needs its whole width under its surface. Where a ridge, valley or wall comes nearer it ends, and
  where there is no room at all it is left out with a note.
- A rafter that does not touch a purlin gets no birdsmouth on it, and a note says so. This happens with a square or
  level cut at the eaves of a steep roof without overhang: the rafter then begins behind the plate.
- A rafter that meets a purlin of the *next* surface, at corners between unequal pitches, is notched over it (`Notch`).
  If less than half of its height is left there, a note says so.
- Under the top edge of a lean-to lies a ridge purlin, its outer face over the wall.
- **Collar ties** stand between the rafters of each pair that reach their height, cut to the undersides.

| Connection | Joint of the timber model |
|---|---|
| `Birdsmouth` | `Birdsmouth` (its depth follows from the geometry) |
| `RidgePair` | `RidgeCut::Pair` |
| `Trim` | `Trim` |
| `PlaneCut` | `PlaneCut`; the plane is given in the world, its normal points to what goes |
| `Notch` | `Notch`, clearance 0; the host is a hip or valley rafter, a rafter, or a timber around an opening |
| `HipFoot` | `Recess`, in the hip rafter's own frame |
| `Lap` | `HalfLap`, ratio 0.5 |

Where two wall plates meet at their lower outer edges, a steep hip can hook under them even after the notch.
`HipFoot` removes only the wood below the plates and inside both outer faces, leaving the tail outside the walls intact.

### Limits

- At most 5000 timbers.
- A sloping ridge gets no ridge timber. A note says so; its rafters are cut plumb along it.
- No rafter runs along a slanting verge; the common rafters are cut off at it.
- A rafter, hip or valley rafter that brushes an inner corner of the roof edge or of a wall cannot pass it. It ends
  there and a note counts such timbers; the rest of its way stays without a timber.
- A sprocket is made as a rafter of its own, not as a wedge on top of the rafter.
- No struts and posts, no proof of strength.
- Collar ties do not look for purlins in their way; a note says if they hit one.
- Over a plan with corners that are not square: where a hip rafter ends over the middle of a gable wall, it cuts up to 5 cm³ into the top
  plate of that wall (seen on an octagon with a gable roof); `model.check` names the place. Hipped roofs over such plans have none of this.

## 4. The commands

A roof is a construction like a wall: it keeps its values, and its timbers follow them. What stays of a change by hand,
moving, copying and dissolving are in `constructions.md`; all parameters are in `commands.md`. Code: `crates/frato-session`,
`roof_plan.rs` (the recipe), `roofs.rs`, `roof_rules.rs`, `roof_list.rs` (the commands), `wall_outline.rs` (walls to
outline).

**`roof.create`** (Dach erzeugen) makes surfaces, timbers and joints in one go. Only the outline is needed:

1. *Umriss*: corners by clicking; or walls by choice, one part of each is enough; or neither, then all walls.
2. *Dachform*: gable (default), hipped, or a shed roof that rises from the longest side. With gables every end of a wing gets
   one: an end with two outer corners whose wing is at least as long as it is wide. A bend of less than 5 degrees in a side is no such corner, if both halves lie at one height.
   `gables` names the sides instead.
3. *Dachneigung* 38 degrees, *Überstand an der Traufe* 500, *am Giebel* 400. The high side of a shed roof is a gable to the
   model; `high_overhang` gives it an overhang of its own only at a level top edge. Without one the roof has
   no ridge purlin. A note says so when a purlin is wanted, also when explicitly requested again.
4. *Höhe*: *Oberkante Fußpfette* (default) or *Oberkante Sparren*. Points that all lie at one height other than 0 give it
   too. On walls it is not needed: the plate lies on the studs, or on a floor that lies on them (`floor.md`, section 6).
5. *Obholz* (160) and *Sparrenabstand* (800), and the sizes of rafters, wall plate and ridge purlin. All other rules are in
   `roof.frame`.
6. *Die Wände an den Giebeln* run up to the roof (default), do so on a level plate, or stay level; see section 5.

**The outline** is the outer edge of the wall plates. On walls that is the outer face of the studs, not of the cladding.
Walls inside the house and walls that lead away do not count, and it does not matter which way they were drawn. Of
several storeys the upper one counts. That is so as well if walls of a lower storey happen to be selected: they are what is left of a
choice made for something else, and a note says it. The storeys have to share their outline, up to 500 that one may jut out.
Walls that the command names (`elements`) are meant: the roof goes on them, and a note says that it runs into the storey on top; the
same if the upper storey covers only a part of the house. Gables that stand on the floor by themselves are no storey. Code:
`upper_storey` in `stacking.rs`. Walls in one line make one side if they are of one height. Of two walls with a
bend of less than 5 degrees between them both sides go along the face that lies further out, as in one line: the lines of faces that lie 40
apart would meet 2.3 m beside a bend of 1 degree. If the halves of a side lie at different heights, or only one is a gable, the roof often does not close
at the bend, as the lower surface runs on over the higher wall. It is refused then, with both sides named and what to do. Several houses, or walls
that do not close, are refused with a text that says what to do. Walls of unequal height give sides of unequal height.

**The height of a side** is kept as it was given: top of the wall, top of the plate, or upper edge of the rafters over the
outer edge of the plate. With another pitch the plate stays where it is, or the edge does. *Obholz* is kept as the depth of
the birdsmouth. The seat is never longer than the plate is wide, so less than a certain depth above the plate is not
possible; asked for less, the command says how much it is.
If the roof stays when a wall rises into its plate or drops clear of it, the answer names the roof, the overlap or gap and the line that seats the plate again.

**`roof.edit`** (Dach ändern) changes pitch, overhangs, heights, name or outline. With `at` (a point beside a side) or
`side` (its number) only that side changes. End cuts made by hand at its rafters stay plumb or level if they were, as with `modify.stretch`, and keep the corner that a plumb and a level one have. See also *Cuts and notches by hand* below. It can become a gable (`kind`), eaves again, or get a break: *Höhe des Knicks (über der Traufe)*,
measured from the upper edge of the rafters over the plate, and the pitch above it. A steeper one below
makes a mansard, a flatter one a sprocket. `from_walls` takes outline and heights from the walls again, and
from a floor that lies on them. On the command line `eaves=` and `traufe=` are the overhang there, as in `roof.create`. Up to version 0.2.0 `eaves=`
and `traufe=` set the break; so on a side with a break the answer says, unless `break_height` is given too, that this is the overhang and that `break_height=` sets the break.

**Cuts and notches by hand.** What a plane cut, an end cut or a notch without a partner belongs to is stored when somebody makes or changes it
(`Joint::bound`, code: `bound.rs` in `frato-timber`), and whatever changes the roof (`roof.edit`, `roof.opening`, `roof.join`, `roof.frame`) goes by that. So it does not matter
in which order things are changed, or whether in one step: the result is that of a roof drawn at once.

- A **notch** belongs to the foot or the head of its rafter if it was counted from there by name (`end`, which holds until another one is named) or takes wood from there. Every other one keeps its
  place in the building: its distance in plan from the line of the wall or from the ridge, whichever was nearer. Of a notch near the ridge the upper edge counts, of the others the lower one.
- A **cut at the foot** keeps its measures: a level one its height over the lower corner of the rafter, every other one its distance along the rafter from the cut of the roof.
  Where the roof cuts the foot level or square, or changes from one to the other, both count from the corner of the timber before that cut.
  Plumb and level ones stay so. An askew one keeps its angle to the timber.
- A **cut at the ridge** belongs to that ridge. If the rafter gets another end, as with another pitch, a break or a window, the cut stays before the ridge, and a note says that it takes nothing now.
  The ridge is looked for in the same surface first, then over the break. The high edge of a lean-to is treated alike, and the line of a break is an end of its own.
  Only if the roof has no such ridge or break any more and the rafter runs through there, the cut goes, and a note names it.
- An end that a window, a chimney, a dormer or another roof made, and one at a hip or valley, is none to belong to: there the place in the building counts. The plates of a wall
  have no verge, a cut there stays in its place.
- What does not touch its rafter any more, because a window parts it for example, goes along with what it belongs to all the same. A note names it, and it is there again when the rafter is.
- A drawing of an older version has nothing stored. There it is seen from where the cut lies at each change, until somebody changes the cut. An older version opens a new file and leaves the entry out.

What an end is follows from the joints that the roof makes there (`ends.rs`): rafters that lean against each other or end at both sides of a ridge board, and plane cuts that stay the same joint.

**`roof.frame`** (Hölzer des Daches) changes the rules of section 3; what is not given stays. With `timbers` false there
are only the surfaces: the roof is there, is drawn by their outlines (`Scene::outlines`) and has its areas.

**`roof.delete`** takes the roof with all timbers. **`list.roof`** (Dachflächen ausgeben) writes one row for each surface with area
and pitch, and one for each kind of line (eaves, verge, ridge, hip, valley ...) with number and length. The answer includes each dormer roof surface once in `surfaces`, marked with its `dormer` number; their areas together with the main surfaces give `area_m2`. A dormer gets the same rows of
its own, with its cheeks and its front, and what lies under it does not count. Roof windows and chimneys have a row each, with their side, size and kind (a chimney is measured level, so on the sloping surface it takes its plan area divided by the cosine of the pitch). Roofs are measured by one rule: an opening of up to and including 2.5 m² each is measured over, its area stays in the surface; a larger one is taken off, as a dormer is. This is the rule of VOB part C, DIN 18338, section 5 (Abrechnung nach Flächenmaß); public source: the free excerpt "VOB/C in Bildern" (https://www.wissenschaft-shop.de/out/media/docs/407905-vob-c-in-bildern-leseprobe.pdf). The excerpt could not be opened when this was written: not confirmed by us. The row says which of the two it is, and the title of the list says the rule in one line. The rows of the layers count the parts that are there: a layer loses the share of its area that belonged to deleted parts. For battens count the pieces and add their finished lengths, including pieces cut apart or changed in length by hand. Sawn boards and sheets count piece by piece. Only one keeps its key; loose pieces count if they fit in the original sheet in the same plane, orientation and thickness and cover some area still missing there. The outlines include holes. Where the blanks overlap at a bevel, their common strip counts once. Names, groups and materials do not decide this. A layer without parts, such as a foil, has the area of the rule. The same numbers are in the answers of the commands and in `ConstructionView::params`, there with the corners of every surface and all lines.

**Names** are data of the drawing and follow `language`. The group of a timber is its roof (*Dach 1*), the subgroup its side
for rafters (*Seite 2*), the opening for what lies around one (*Öffnung 1*), else *Pfetten*, *Grate und Kehlen* or
*Kehlbalken*.

### Numbers of sides, keys of timbers

The sides are numbered anticlockwise from 1 when the roof is made; a number stays with its side and is used only once.
A key names the roof, the side or the two sides, and what the timber is:

| Key | Timber |
|---|---|
| `r1/s1/plate`, `r1/s1/purlin/0` | wall plate, first middle purlin |
| `r1/s1-3/ridge`, `r1/s1-2/hip`, `r1/s2-3/valley` | between the surfaces of two sides |
| `r1/s1/rafter/g2` | the rafter at the gable of side 2 |
| `r1/s1/rafter/f0` | the first other rafter with a place of its own, at the end of a hipped ridge |
| `r1/s1/rafter/1.4` | the fourth rafter after the first of those |
| `r1/s1.1/rafter/1.4` | the same above the first break |
| `r1/s1/rafter/1.4/o2` | what is left of it above opening 2; the piece below keeps the key |
| `r1/s1/o2/header-below`, `header-above` | the headers of opening 2; the second of two ends in `b` |
| `r1/s1/o2/trimmer-left`, `-right` | the second rafter beside it, as seen from outside |
| `r1/s1/o2/side-left`, `-right` | the short rafter at its side |
| `r1/d1/s2/rafter/1.4`, `r1/d1/s2-4/board` | of the roof of dormer 1 with a gable or a hip: its sides are the front, the right cheek, the back and the left cheek |

Rafters are counted along the eaves, the house on the left, and those of the surface behind the ridge from the same end.
So with another pitch, overhang or height every timber keeps its key. A longer house or a smaller spacing adds rafters at
the end of each stretch; the ones before keep their keys and move to their new places.

**Another outline.** Every new side takes the number and the values of the old side that runs the same way (within 45
degrees) and lies nearest to it; the best pairs are found first. A side that is left over is new: it gets the next number
and the values of the first eaves. So when a corner is cut out of a rectangle, the four old sides keep their numbers and
two are new. The timbers at the old sides stay what they were, with one exception: where the ridge now ends at another
place, a rafter with a place of its own is added there, and the rafters behind it are counted from there. They are new
timbers, and what was done to the old ones by hand is gone; a note names them. Those before it, and the ones at the
gables, are the same as before.

### Limits of the commands

- The roof does not follow the walls by itself; `roof.edit` with `from_walls` does it when the carpenter wants it, and `take_along` at the wall
  or `house.settle` keep each side at its distance (`floor.md`, section 7).
- One break per side. No courtyards. `frato-roof` can do both.
- Two roofs know of each other only after `roof.join` (section 7). Until then their timbers go through each other.
- The window draws the outlines of a roof without timbers only. With timbers these lead to the roof, and an edge would
  catch their clicks.

### Release notes: drawings from before

What a roof makes of the same values has changed after 0.2.0. A drawing opens as it was saved. A new name, storey, material or language, also of a layer, and whatever is
changed on the timbers themselves leaves them where they are. The timbers move with the first change of the roof beyond that, or of a wall that ends at it. A note then names the parts that moved, got another length or are cut in another way because the
rules changed, with the distance or the difference in length, and what outside of the roof was joined to them or touched them and does not any more as before, such as posts. Adding or taking out a layer and moving the roof are such changes too.

- Middle purlins of a lean-to that are given as a share move down by that share of the overhang above the high wall. Those given by height stay.
- Under unequal pitches both rafters are plumb at the ridge. The ridge purlin stays where it was as long as both sides have a seat of 30; else it lies beside the ridge, and gable walls that end there follow.
- Hip rafters over skew corners, and between unequal pitches, have another tip, a few millimetres longer or shorter.

## 5. Walls that end at a roof

A gable wall ends under the roof: its studs run up to the rafters, its plates lie in the slope, and the purlins lie on it.
What such a wall is made of is in `wall.md`, section 3; this section says where its upper edge is and when it changes. Code:
`gables.rs` in `crates/frato-session`.

**Hips that nobody chose.** The shape `gable` puts gables at the ends of the wings. On an L two eaves still meet at the outer
corner, and there is a hip. `roof.create` says between which sides and walls, and which `roof.edit` makes a gable of the shorter
side, if the roof can have one there. Nothing is said of a bend of less than 5 degrees between halves at one height, nor if `shape` or `gables` was chosen otherwise.

**Which walls.** `roof.create` links the walls that stand under its sides: parallel to the side, with the outer face
of the studs on it or less than 100 inside of it, and of several storeys the uppermost. Those at the gables run up to the
roof, unless `gable_walls` says otherwise; those under the eaves stay level, see below. When `roof.edit` makes a gable of a
side, or eaves of a gable, the walls there are told anew, and with `from_walls` so are walls that came since. Any other wall,
such as one inside the house, is linked by `wall.edit` with `top`. A wall that cannot end there, because an opening is too high for the slope or because less
than half of it is under the roof, stays level and a note says why; asked for by `wall.edit`, that is refused.

**What is said of walls without a link.** Nothing is linked and no outline is moved by itself; a note names the walls and a
line that mends it. The program tries the line on a copy before it names it. Code: `roof_walls.rs`.

- *Beside the edge.* Somebody who draws the outline on the lines of the walls is as far beside their studs as the inner layers
  and the studs are thick, and the gables stay open. `roof.create`, and `roof.edit` with another outline or for a side that becomes a gable
  or eaves, name each wall with its side that runs along it and is up to its own thickness further away than a linked one:
  the outer face of the studs less than 100 and the thickness inside of the edge, or the inner face less than the thickness outside. The line is
  `roofdata roof=1 from_walls=yes`, which takes outline and height from the walls, or, where the walls close no ring,
  `walldata 2 top=roof roof=1` for a gable. Where a floor lies on
  the walls the line lays the roof on it, and the command says that the gables end under the floor. No note for a wall behind a wall that is linked, one
  outside of the roof that turns its outer face to it (the house beside a porch), and gables that are to be level.
- *Through the rafters.* Any other wall under a roof is level at its height. `roof.create`, `roof.edit` and `wall.create` name in one
  note all walls without a link whose studs reach more than 1 above the underside of the rafters, as if these stood everywhere,
  with `walldata 9 top=roof roof=1`. Only the part inside of the outline counts, and none under a dormer. `roof.edit` names
  those that did not reach into the roof before. Where a floor lies on the wall, the roof is too low, and the note says that.
  A wall that ends below the rafters but in a purlin is not named; `model.check` finds the overlap.
- *Between open rafters* such a wall may come out without touching a timber. `model.check` compares the solids of its parts with the
  room above the roof surfaces inside of the outline, and warns (`through`, `checks.md`).

**A floor on the walls.** A wall that went up from the ground to the roof would run through the edge of a floor that lies
on it. So a gable wall with a floor over its studs ends under the floor, level at its own height, and has no link. What stands above it is
a wall of its own whose foot is the top of the floor. `roof.create`, `roof.edit` and every command that puts a floor there (new, moved,
or with another edge) say which walls end under which floor and name the command that makes it, `wall.above` (`floor.md`,
section 7); asked for by `wall.edit`, going up is refused with the same words. A wall already there on the floor is
the uppermost one at that gable, and `roof.create` takes it up by itself. A floor between the walls is not in the way; one
that rests on a part of the studs is. If a window in the gable has no place under the floor, the floor is refused with its
number. When the floor goes, the walls stay as they are until `roof.edit from_walls`. Whether a floor is in the way is asked of the
geometry at every change (`stacking.rs`) and not kept.

**The upper edge** is worked out for each layer by itself from three things, of which the lowest counts:

1. *The underside of the rafters*, as if they stood everywhere: every surface of the roof lowered by their height, square to
   the slope. It is taken over the whole depth of the layer, so a wall that is not square to the slope stays below it too.
   Between a slope of 45 and one of 30 degrees the undersides meet beside the ridge and leave a step there; the lower one
   goes on until they meet.
2. *All other timbers*, where they lie in the layer: purlins, plates, hip and valley rafters, collar ties. Their undersides
   are taken from their boxes, before any cut. A timber that crosses the wall at an angle gets a level seat at its lowest
   place, if it takes up less than 300 of the wall. Two corners of a box in one plumb line (a hip rafter over a wall at 45
   degrees) count with the lower one, also where rounding puts them a hair apart. Where the surfaces themselves dip below that
   seat, as under a valley, the seat lies as low as they do.
3. *The edge of the studs*: no cladding rises above them. It may be lower, or close the wall in front of a short timber
   that ends in the studs.

**Collar ties at a gable.** A tie along a gable is not a ceiling over that wall. The wall continues up to the
rafters, with room for the tie only where the wood lies inside the wall. Each board of a pair counts separately.
A tie beside the wall takes nothing away. If the wall cannot be made around the tie, it stops below it and a
note locates the open part and gives its area. Inner walls and level ends keep the rule above. As with purlins,
the wall follows changes to the roof; opening an old drawing does not rework it. The first change that closes
an open gable names the wall. The pocket follows the sawn length of the tie, including those of a second
roof at the same wall. Changing its clearance, switching it off or turning the tie by hand does not reset
it on the next rebuild. A pocket that can no longer be kept is named. Dissolving either construction
leaves the pocket as a plain joint.

Where a rafter surface comes out from under another timber, a stretch shorter than 100 may be left between two longer ones. One
of those beside it goes on until it meets the other, or up to a step behind it, if the edge gets no more than 5 lower by that.

So the wall touches the roof and never reaches into it. The gap that a carpenter leaves for movement is not made.

**Side walls under the eaves** carry the foot purlin and stay level: their height is what the roof stands on, and it changes
only when the carpenter changes it. The foot purlin lies on their top plate. Their link has the mark `level`: the studs end
at the height of the wall, and only the layers on them give way to the roof. Steep roofs and thick cladding need that: with
the usual timbers the rafters come down on a cladding that reaches further out from the studs than 88 at 38 degrees, or 43 at
52 degrees. It ends below them then. Without the roof the cladding is as high as the studs again.

A wall without studs, such as one of concrete between two linings, carries the plate with its layers: each layer on which at
least a quarter of the width of the plate lies, or that is at least half under it, stays level at the height of the wall. The others
give way to the roof like a cladding, and so do insulation, air and foils, however much of the plate lies above them. Insulation is what the shipped list of materials
says or the name does, and sheets below 0.1 W/(mK); a material that only the drawing knows counts by its name. Masonry is none, whatever its name says of insulation (Wärmedämmziegel). A layer is cut as a whole and not askew, so where the layer that carries goes further
out than the plate, the rafters may come down on its outer edge. `model.check` names that as an overlap, as it does for a top plate.

**A plate without a bearing** (`bearing.rs`, kind `above` of `model.check`). For every side at the eaves under whose plate a wall
of the uppermost storey runs, more along it than across, the check looks at the finished parts under the plate, where the plate lies now, also after it was moved by hand. What comes up to 3
below it holds it there: a wall, a floor, a post. Insulation holds nothing. The plate lies free if nothing holds it, if more than 500 of an
end (a quarter of a short plate) stand out over the last bearing, the overhang not counted, or if two bearings are more than 5000 apart. So walls across
hold a short plate, and posts under both ends do too. These limits are assumptions and wide on purpose: where it is not sure, nothing is said, as for a plate that was
turned or whose pieces are out of line. Every limit holds up to and including its value, 10 of the width, 3 and 350 below, in whichever direction the house stands (0.01 of tolerance).
Parts of the checked roof hold nothing. Of another roof wall plates and purlins do, rafters and layers do not, and none of its parts is named as the nearest thing below.

The wall need not run exactly like the eaves: on a house as measured hardly any does. Its link to the roof counts only if it has one: a wall that runs up to this roof or belongs to
another one is not asked for, one without a link (out of line, or made after the roof) is taken as ending level. Asked is the uppermost one that begins below the plate; what begins above the plate
does not hide it. The program does not keep on what a plate once lay. So if no wall is under it, a wall beside it is meant if it is no further away than it is thick, does not end higher than the plate and carries no
further storey: a plate that slipped off its wall stays told, one beside the higher wall of a house next to it is not. The wall holds the plate up to where less than 10 of the
width lies on it.

The finding names the side and how much lower the nearest thing below the free stretch ends, be it the wall or something else. If nothing is below it but any other part of the plate is held, it gives the length of the free stretch. It gives a line only if the
wall is what ends there and the line closes just that gap: with a single wall, a plate where the rule has it, and nothing else that would go up with the wall. If all
ends more than 350 below, there is room for a floor or a beam, and the roof was meant to stand there. What is told of walls that were made lower
(`floor.md`, section 7) is not told twice.

The gable wall meets the foot purlin at its two ends: there it is as high as the side wall, and beyond the purlin it goes up
to the rafters. A gable that becomes eaves gets a foot purlin, and the wall under it is level again.

**When something changes.** The link stays with the wall. Whenever the wall or its roof is another than before, the edge is
worked out again, in the same undo step: another pitch, height or overhang, other timbers, a moved roof or a moved wall, a
longer wall, another build-up. Parts that were changed by hand stay as `constructions.md` says, and studs keep their
keys. A window that is too high for the new slope refuses the change of the roof with its number. A copied house gets walls
that end at the copied roof.

**Notches made by hand that are no longer needed.** Somebody may have cut studs and plates free of a hip rafter by hand. If the
wall or the roof changes and nothing reaches into one of the notched timbers any more, this timber leaves the notch, and a notch
without notched timbers goes, also when the timbers lie far apart now. Notes name all of them by number, the first ten with their
timbers, and undo brings them back. Only notches between parts that belong to constructions are looked at, and only if one of
these constructions changed in this step and one of the timbers of the notch lies elsewhere since, has another section or length
or is cut in another way. A name, a remark, a colour or a group takes nothing away. A timber that nothing reached into before
stays as long as the notch takes wood from another one and it does not lie apart; so do notches in timbers drawn by hand. A notch that cannot be made for another reason stays with its finding. Code:
`needless.rs`.

If the roof is deleted or turned into plain parts, or if the wall moves out from under it, the wall keeps its last shape, the
link is gone and a note says so. `wall.edit` with `top` or `heights` gives it another edge. The height of a wall stays what
it was typed in as: it is the height of the level plate, and what `from_walls` takes for the roof.

**Joints.** A stud that ends under a sloping plate is trimmed by it (`Trim`), so it follows when the plate is moved by hand.
Plates, noggings and battens are cut by planes, and so is a stud that is cut from two sides or steeper than 75 degrees.

## 6. Openings

An opening is a rectangle in one surface, for a window or a chimney. It lies with the eaves of that surface. Code: `openings.rs`
in `crates/frato-roof`, `roof_openings.rs` in `crates/frato-session`.

- **A window** goes through the roof square to its surface; its length is measured up the slope. **A chimney** stands upright;
  its length is level, and timbers stay 50 away from it (`clear`) unless another distance is given. That is no rule of any
  country: what the maker and the authority ask for counts.
- **Rafters** keep the places they have without the opening. Those in its way end at **headers** (*Wechsel*) above and
  below it, which have the section of the rafters, lie square to the slope and reach from the next rafter on the left to the next one
  on the right. Under a chimney the lower edge of the header leans towards it and keeps the distance.
- **At the sides**, where there is room for a timber between the opening and that next rafter, a short one
  (*Hilfssparren*) stands between the headers, so that the opening is framed all around.
- **`double`** in `roof.frame` asks for two timbers side by side: `trimmers` for the rafters that carry the headers, `headers` for
  those. The second rafter runs from the eaves to the ridge. It stands on the side of the opening if there is room, or else
  on the other side. One that carries the headers of two openings is doubled once. Whether it is needed is the carpenter's
  choice or that of the structural engineer: the program does not reckon loads.
- A header, or a rafter at the side, that lies over a purlin is notched over it. All ends at an opening are square and
  blunt: how they are held (hangers, tenons, screws) is not said, unlike in floors.
- **Refused**, with the number of the opening: one that with its headers reaches over the edge of its surface; one beside which no
  rafter runs through, as next to a hip; two so near each other that no rafter runs between them, or no header has room above
  the lower one. The same when a change of the roof leaves no room for an opening.
- **Said**: a purlin that runs through an opening, since it is not cut; an opening that takes less than half of a rafter's
  width, and how far to move it so that the rafter stays whole; no place for a second rafter; pairs without a collar tie
  because the opening lies at its height (one below or above the tie leaves it); pieces of rafters shorter than `shortest`, which are left out.

**`roof.opening`** takes two opposite corners, or the middle, or the place on a side: `side`, `position` from the left end of the
side as seen from outside, and `up` from the eaves up the slope to the lower edge. What of these is missing puts it in the middle.
Usual are 800 by 1200 for a window and 400 by 400 for a chimney. Of roofs above each other the nearest to the point is meant. With
the number of an opening that one is changed or, with `remove`, taken out. A new size keeps the middle.

The opening is kept by its middle, seen from above. So it stays over the same place of the house when pitch, overhang or
outline change, and goes with the roof when that is moved, lifted, turned or copied. The areas in the lists are those of the surfaces, openings
included.

Not made: openings that reach over a ridge, a hip or a break, and chimneys that stand askew to the eaves.

## 7. Two roofs that meet

A **side roof** (*Nebendach*: a wing, a porch, a cross gable) ends at a surface of a **main roof** (*Hauptdach*). Both are
roofs of their own, with values of their own. Code: `meeting.rs` and `roof_ends.rs` in `crates/frato-roof`, `roof_joins.rs` in
`crates/frato-session`. Wings of one outline are something else: they are one roof with valley rafters (section 2).

### Where they meet

- One side of the side roof is joined. The roof runs on over it, along the two sides next to it, until its highest
  line reaches the main surface. What lies below that surface goes. The line in which both meet is a valley.
- How far it runs on is worked out, never asked: (height of the ridge - height of the main surface over the joined side) /
  tan(pitch of the main roof), if the ridge runs square to the main eaves. The joined side may be drawn at the wall of the
  main house, before it or within it.
- The main surface counts from the edge of its overhang. If the eaves of the side roof lie more than 300 above that edge, as at a
  cross gable, the main roof goes on under them up to the wall below.
- **Layers** (section 8) of both roofs end at the valley.
- **Refused**, and said why: a side roof that is higher than the main roof, or whose eaves would run into the wall below the
  edge of the main roof; a house of the side roof that reaches past the end of the wall it meets (by more than 100, for its
  cladding); valleys that cross a ridge, a hip, a break or another valley of the main roof; a side whose neighbours do not
  run straight towards the main roof, or both are gables; roofs that do not reach each other; an opening or a dormer in the
  way, in either roof; two side roofs in the same place; roofs that would end at each other in a ring.

### Timbers

There are two ways in trade practice: valley rafters with an open roof below, or a closed main roof with boards on it. This
is the second one, usual for wings and porches at a main roof that stands by itself [ISB] [JLC] (sources in `dormers.md`).

- **The main rafters run through** under the side roof. Only where the house of the side roof stands before the main wall they
  have no tail and end plumb at the wall. Next to that house 100 are left for its cladding.
- **Valley boards** (*Kehlbohlen*) lie flat on the main rafters along both valleys and belong to the side roof. They reach from the outer face
  of the main wall to the tip and are mitred there. The upper outer edge lies in the surface of the side roof. They are
  40 thick. Without a width given they are as wide as the cuts of the jack rafters that stand on them: height of the rafters / sin(angle between
  both surfaces), rounded up to 20. For 200 and two roofs of 45 degrees at a right angle (60 degrees between them) that is 240.
- **Jack rafters** (*Schifter*) of the side roof stand on the boards: one plane, the main surface raised by the thickness of the boards,
  cuts them all. With thickness 0 they stand on the main rafters. Those shorter than `shortest` (300) on their middle line are
  left out, and a note counts them.
- **Before the main wall**, over the overhang of the main roof, there are no boards. A rafter of the side roof there lies on the
  tails of the main rafters, if there is anything of it left on its own wall plate. If not, it ends plumb at its wall.
- **Purlins, plates and ridge boards** of the side roof end plumb at the main wall if they are lower than the main surface
  there, else on the main roof. If that wall goes up past the plates, as with a full upper storey, they end before its outer layers, and a rafter that would
  stand in these layers is left out with its pair and its collar tie, which a note counts; one that carries the header of an opening stays. Whether there are such layers
  is found out by `roof.join` and kept with the join. A join that was made without them stays so, whatever becomes of the wall, until the
  roofs are joined again. If other layers of the wall change the plates later, a note names them with their lengths. A purlin that ends on the roof needs a support, which is not made: a note counts them.
  An edit that brings a plate into the outer layers or increases the overlap warns without cutting anything. The note offers a fresh join only if it clears the overlap and only shortens plates. Undo and redo return to a state the user has already seen and been told about; `model.check` names the overlaps there.
  A collar tie that would reach into the main roof goes.
- How the ends are held is not said. The program does not reckon loads: what the side roof puts on the main rafters is for the engineer.

Openings, collar ties, purlins and spacing follow the rules of each roof as before. The spacing of the side roof is that of its
whole length including the part under the main roof, so the rafters stay where they are when the main roof goes.

### It stays a construction

`roof.join` takes two roofs, by timbers of both or by their numbers (`roof` ends at `main`). Without `side` it tries all sides,
gables first, and takes the one that has the shortest way. If both ways round are possible, the same holds. `thickness` and `width` are those of
the boards; given again they change them. Whether walls run into each other there is told by their solids. While these are still being
built the window says so and runs the command as soon as they are there. It can be given up meanwhile, and it is dropped with a remark if the
drawing is another one or was changed. `remove` parts the roofs: each is what it would be without the other.

- The join says which side ends at which roof, and nothing more. Where they meet is worked out anew after every change of either: moved,
  lifted, turned, with another pitch, outline or overhang. A main roof that is a side roof itself comes first.
- A **wall of the wing drawn up to the corner of the house**, in line with a wall that goes on there, ends at the walls of its own storey. If it goes up past a
  floor that lies on them, it can lie in that floor and in the walls above. Its solids tell: if one that reaches higher than the walls below goes past the
  outer face of the wall across it, the answer names the wall and the line that ends it at that face. With other studs than the house, or with its body on the
  other side of its line, it mostly ends there by itself, and nothing is said. The place in the line lies on the face or, where that is no round number, it
  has four decimal places and lies up to 0.0002 before it, never behind it: with fewer the wall is turned so much that slivers are left. Nothing is changed by itself, and nothing is said of a wall that ends anywhere else.
- If they no longer meet, the side roof ends at its own side, a note says why, and the join **waits**. As soon as they
  meet again it is there again, with a note. So nobody has to take care in which order both are moved.
- Copied together the copies are joined to each other. A copy of the side roof alone ends at the same main roof if it
  reaches it and finds room there; if not, its join waits, and the list of constructions says so. Without its main roof the join goes, with a note.
- `construction.dissolve` makes plain parts of all roofs that are joined, since the timbers of one are cut to the other.
- Lists and the answers count what one sees: the areas of both without what lies under the other one, and the valleys with the
  side roof. Walls that end at a roof end at the whole surface.
- The keys of the boards are `r2/s1/valley-board`: side 1 of roof 2.

### By hand

Main house 10 000 by 8000, wing 4000 wide and 3000 long before its side, both at 45 degrees with the upper edge of the rafters
2500 over the walls, overhang 500, verge 400. The ridge of the wing is 2000 above the walls and runs on by 2000. The valleys start where
both eaves meet, 500 before the walls, and go 2500 along each axis: 2500 √3 = 4330.1. Each surface of the wing is 2500 wide in plan,
2900 long at the eaves and 5400 at the ridge: 10.375 m². The main surface loses a triangle of 5000 by 2500: 48.6 - 6.25 = 42.35 m².
A board is 3415.1 long, a jack rafter at *y* behind the wall 2828.4 - √2 (y - 40) - 80. All of this is in `tests/meeting.rs`.

### Not made

Valley rafters with an open roof below; a side roof over a ridge or a hip of the main roof, or higher than it; a joined side
with a hip; supports under the purlins.

## 8. Layers

What lies on, between and below the rafters. A roof has none until somebody asks for them; so drawings from before stay as they are. Code:
`layers.rs` in `crates/frato-roof`, `roof_layers.rs` in `crates/frato-session`. Sheets and battens are laid by `frato-floor`, as those of a floor are.

### What it is made of

`roof.layers` (dachaufbau / rooflayers) takes a ready build-up by one word, or the layers as text, with the words of walls and floors:

- `above`: from the rafters upwards, for example `boards 24; membrane 1; counterbattens 30; battens 30`.
- `between`: between the rafters, `insulation 200 mineral wool`. It cannot be higher than the rafters.
- `below`: from the rafters downwards, `membrane 1; battens 30; panel 12.5 Gypsum board`.
- `build_up`: `tiles` (Ziegeldach: the first line above), `insulated` (the same, insulated between the rafters as high as they are, and the last line
  below), `none`.

| Word | What is made |
|---|---|
| `boards` (Schalung) | boards of 160 by at most 5000 across the rafters, joints on rafters, in the next row on other ones |
| `panel` (Platte) | sheets of 2500 by 1250, long side across the rafters, joints on rafters, rows staggered by 625, no strip under 100 |
| `counterbattens` (Konterlattung) | one on the middle of every rafter; above the rafters also one along the cheeks and the valleys of a dormer on the main roof |
| `battens` (Lattung) | level rows across; above the rafters by the gauge, below them 500 apart |
| `insulation`, `membrane`, `air` | no parts; they take up height and stand in the list with their area, the rafters between them included |

Battens are 50 wide up to a thickness of 30, else 60, and in pieces of at most 5000 that meet on rafters. [WD] [BR] A piece under 100 is not made.
The sizes of boards, sheets and battens are parameters: `board_width`, `sheet_length`, `batten_spacing` and so on (`commands.md`).

**Battens and boards end on wood.** No batten and no board above the rafters should end more than 100 beyond the last timber or counter batten below it. Beside a dormer
the rows of the main roof end at its cladding and at its valleys, between two rafters. So counter battens lie there too: along the edge, flush with it, cut like the rows at both ends and 50
longer than the edge, so that a row at its very end finds them. None is made where a counter batten on a rafter lies within 100 of the edge, or where the edge is level. The packing
beside a cheek is under them (`dormers.md`, section 9). Everywhere else what ends free is counted, with the longest end, in **one hint**: rows and boards at the hips and valleys of the roof and
on the roof of a dormer, boards of the main roof at the laid valleys of a dormer, boards over a cladding of more than 100, and rows at a sloping ridge or a slanting
verge, where no rafter goes along. Strips of boarding under 60 wide, as the last one below a ridge, do not count. `bearings` in `bearing.rs` measures all this on the solids.

When laying the layers, use the rafters where they stand after changes by hand, also for the joints of rows across them.
A rafter moved along the ridge takes its counter batten with it. A missing rafter, or one turned out of line with the slope,
does not carry a row. A new edge row needs support too. Count the places left without a counter batten of their own
and name the sides, not counting a shared row as missing. Keep each row's original number across a gap or a move:
an edit of a batten must not pass to the next rafter. A split rafter still carries its row on both pieces.
Laying the same layers again takes account of the new places; a change of name alone does not.

**Two rafters side by side share a counter batten.** Beside an opening the rafter that is cut and the one that closes the side can stand closer than a batten is wide,
up to 50. Then one batten lies for both, as wide as usual, halfway between their middles; if it would end at the opening there, beside the edge of the opening, on one of them
at the most. The battens on it have their joints in its middle. A joint between two elements parts them: then each has its own, up to the joint. Of a rafter that two
elements share the batten lies in the middle of the joint, and what the next element lays along a dormer begins beside it.

The layers need rafters: a roof without timbers takes none. The word alone gives the tiled roof, if there are no layers yet.

### Gauge

The gauge is measured on the slope from upper edge to upper edge [WD]. The upper edge of the **first** batten lies 350 above the eaves edge, that of the
**last** one 40 below the line in which the undersides of the battens of both sides meet at the ridge (*Lattenabstand Traufe*, *First*) [BR]. What
is between is divided **evenly** into as few gaps as possible, none wider than the greatest gauge. That is what the tiles allow; without a value it
is 320 below 22 degrees, 335 up to 30, 345 above, as for common concrete tiles [BR]. All three can be given (`gauge`, `first_batten`,
`last_batten`), and **what the maker of the tiles says counts**. If the first distance is less than the batten width,
the batten lies flush with the eaves and the answer gives the width used instead. Above a break the first batten lies so far up that the gap over the break is the
greatest gauge. The answer names gauge and number of rows for each pitch. Every surface has its own gauge, so rows meet at a
hip if both surfaces have the same pitch and the same eaves.

### Where a layer ends

A layer from *h* to *h + t* above the rafters has edges square to its surface.

Moving or turning the house as a whole changes neither the number of pieces nor the lengths of individual
battens or the areas of individual boards. Where the valleys meet at the ridge of a wing, the two slopes
share one edge. Join their outlines before offsetting the edges of the layers: a rounding gap there is not
a third valley. The point tolerance of section 2 applies, not a minimum length for offcuts. A real strip of
boarding 5 mm wide beside an opening stays.
Not covered yet: with gabled and hipped dormers the number of counter battens still depends on the angle, the areas
do not; and a house more than 10 km from the origin keeps the rounding gap.

- **Eaves:** in the plane square to the surface through the end of the rafters. **Verge:** plumb over the edge of the surface.
- **Ridge, hip, valley, break:** the plane between both surfaces is the limit. Every layer goes up to it with the corner that comes there first: the
  lower one at a ridge or a hip, the upper one in a valley. At a ridge of two pitches *p* a layer is *h* tan *p* longer than the rafters. Boards,
  sheets and battens are cut along hips and valleys. At an inner corner of two pitches the eaves of one side stand over the other one: the layers of
  the lower side keep clear of them.
- **Upper edge of a shed roof:** flush. **Wall connection:** plumb at the wall.
- **Roof windows:** at the headers and trimmers, square to the surface. **Chimneys:** plumb, with the distance of the opening.
- **Two roofs that meet:** in the valley like two sides of one roof, in the plane between both surfaces. The main roof has no layers under the
  side roof: they end where the rafters of the side roof, and the layers of the main roof itself, would not find room any more. Under eaves of the side roof that
  lie clear above the main roof they go on up to its wall, less 100 for the cladding. Before the wall of a house that stands before the main wall
  nothing goes on.
- **The same two roofs below the rafters:** the main roof is lined as if it stood alone, since its rafters run through. The lining of the side roof, and what
  is between its rafters, ends at the outer face of the main wall if something of its house stands before that. If not, as on a cross gable with its front
  over the wall, it ends on the upper face of the main rafters. Where the end of the side roof was drawn does not count: before the wall, at it or
  within the house, the lining is the same. So the main wall or the main rafters lie between both linings, and nothing is in the same place twice.
- **Dormers:** the layers of the main roof end at the outer face of front and cheeks, and at the roof of the dormer in the plane between both
  surfaces. The roof of the dormer gets the same layers and a gauge of its own, for its own pitch. At its eaves and verges they end as those of a roof do.
  Inside, the lining of the dormer reaches from stud to stud and from the front to the header, that of the main roof ends at cheeks, front and header.
  The rafters of a dormer are often lower than those of the roof. If the insulation does not fit between them, a hint says so. A layer that finds no
  height at all there is left out: it does not count for the order, and the hint names it.
  A dormer with a gable or a hipped roof is a side roof: its layers meet those of the main roof in the valleys as above, and its lining ends at the
  gable over the header (`dormers.md`, section 10).
- **Below the rafters:** at the inner face of the walls, or of the wall plate where the roof stands on none; at every wall inside that runs up to the
  roof; and at every timber that comes down into the layer, such as purlins and collar ties, as its slanting cuts leave it: a valley board begins at the
  wall and takes nothing before it. What is left between them is laid piece by piece. The vapour brake in the insulation list covers the same rooms as in the roof list, without remnants under 0.1 m². Walls
  are found in the drawing after each change. A roof that is copied without its walls, or outlives them, keeps the lining it had, with a wall plate or
  without. A side that is joined to another roof knows nothing of walls until both are parted.

### Parts

Battens are timbers, boards and sheets are panels. They belong to the roof, so they go with it, weigh what the materials say, stand in the lists, on the
sheets and in IFC (there as parts of the one `IfcRoof`), and are checked. Name and subgroup are the layer: above *Schalung*, *Dachplatten*, *Konterlattung*,
*Dachlattung*, below *Innenschalung*, *Lattung*, *Innenbekleidung*. Keys: `r1/s1/a0/r3c1` is the second board of the fourth row of the first layer above side 1,
`r1/s1/a2/batten4`, `r1/s1/u1/m2/batten3` below in the second part. On the roof of a dormer `r1/d1/s1/…` stands for `r1/s1/…`. What was changed by hand stays when a layer comes or goes under it. `list.roof` adds
a row for every layer: area, and for battens the length in all; so does the answer of the command. These are the areas that are really there, for the order: every opening
is taken off, the small ones too, unlike in the areas of the surfaces.

**Said:** battens of 30 on rafters more than 800 apart, and of 40 on more than 1000 [WD]. It is no proof.

### By hand

**Gable**, 10 000 by 8000, 30 degrees, overhang 500, verge 400, layers `tiles`. Up the slope 4500 / cos 30 = 5196.15, along the eaves 10 800: 56.118 m² of
boards on each side. Rafters stand 10 720 / 14 = 765.7 apart, so 15 counter battens; their underside is 25 above the rafters, and they are
5196.15 + 25 tan 30 = 5210.59 long. The battens begin 55 above: 5196.15 + 31.75 = 5227.91 up to the ridge, less 350 and 40 are 4837.91, by 335 that is 14.4:
15 gaps of 322.53. 16 rows on each side, 32 × 10.8 = 345.6 m.

**Hip**, the same at 45 degrees: 4500 √2 = 6363.96 up the slope, 11 000 by 9000 / cos 45 = 140.007 m² of boards. For battens 6363.96 + 55 - 390 = 6028.96, by 345
that is 17.5: 18 gaps of 334.94, 19 rows. On the long side a line across at *u* up the slope is 11 000 - √2 (*u* - 55) long. The first batten is there
10 653.5 long at its lower edge and 10 582.8 at the upper one; all 19 lower edges are 121.42 m. On the short side the last batten would be 57 long at its
upper edge and is not made; the other 18 are 83.29 m. The hint, the list and the drawing all count rows that are there: 19 and 18.

**Lining**, 10 000 by 6000 with a pitch of 3 in 4 on walls whose inside lies 175 behind the outline, ridge purlin 140 wide, `insulated`: the sheets of
12.5 lie between 31 and 43.5 below the rafters, from 175 to 2930 across the house. At both heights there is room for (2755 - 12.5 · 0.6) / 0.8 = 3434.4 up
the slope, over 9650 along the house: 33.14 m² on each side.

**Valley**, the house and the wing of section 7, boards of 24. Between two surfaces of 45 degrees at a right angle the plane in which they meet is plumb over the
valley, so the boards end 24 / √2 = 16.97 before it along the eaves. The main surface loses (5000 + 2 · 16.97) (2500 + 16.97) √2 / 2 = 8.959 m², and
each surface of the wing has 2500 √2 (4150 - 16.97) = 14.612 m². A lining of 12.5 in the wing reaches from the wall at 160 to the purlin at 1930 and is 2840
long, up to the wall of the house: 2840 (1770 √2 - 12.5) = 7.073 m² on each side. With its front over the wall of the house and eaves 1000 higher the space
between its rafters ends on the main roof, at *t* behind its own wall 1000 + *t* - 100 √2 behind that of the house.

**Dormer** of `dormers.md`, section 5, on 45 degrees, 2400 wide, 1200 high, 15 degrees, cladding 15: 1639.23 deep. The angle between both roofs is 30 degrees,
so both lose 24 tan 15 = 6.43. The hole in the main boards is 2430 (1654.23 √2 + 6.43) = 5.700 m², the dormer gets
2430 (1939.23 / cos 15 - 6.43) = 4.863 m².

### Not made

Counter battens along the hips and valleys of a roof (the hint counts what ends free there), layers on the cheeks of a dormer other than its own build-up, insulation over its cheeks, ridge and hip battens, an eaves board or wedge, tiles, a second line of battens beside a window, joints of battens in
walls and floors, how something is nailed. Unless §11 is chosen, lining continues between the ties to the ridge.

Sources: [WD] <https://de.wikipedia.org/wiki/Dachlatte> (sections for 0.70, 0.80 and 1.00 m, the gauge from upper edge to upper edge, first and last batten
fixed and the rest divided); [BR] [laying instructions for concrete tiles](https://d25az829w54h6m.cloudfront.net/Dachziegel_Dachsteine/BRAAS-Verlegeanleitungen/BRAAS-Verlegeanleitungen-Dachsteine/BRAAS-Dachsteine-10er-Format-Verlegeanleitung.pdf)
(gauge by pitch, 320 to 400 at the eaves, 40 at the ridge, counter battens of 24 at least, and how much longer a slope gets by counter battens: 17 for 30 at 30
degrees); <https://www.bauprofessor.de/dachschalung/> (boards 24 thick and 120 to 200 wide).

## 9. Paired ties and ties between rafters (ties1)

`roof.frame` currently trims a single tie between rafters. For a board on each side use
`sparren kehlart=paar jedes=2 kehlbalkenhöhe=pfette` / `rafters tie=pair every=2 collar_height=purlin`.
Typing `zange` / `paired ties` opens the pair settings for the selected or sole roof. If ambiguous ask which; without a roof
keep `beam.create name=Zange`. No new shortcut or script dialog.

| English / German | Defaults on enabling or switching kind; otherwise omitted values stay |
|---|---|
| `collar_ties` / `kehlbalken` | Off; `yes/ja` or a kind enables, `no/nein` removes |
| `tie` / `kehlart` | `between/zwischen` (collar tie / Kehlbalken) or `pair/paar` (paired tie / Zange) |
| `every` / `jedes` | Positive integer n: 1 between, 2 paired |
| `collar_width`, `collar_depth` / `kehlbalkenbreite`, `kehlbalkendicke` | b × h: 80 × 160 between, 60 × 160 each paired |
| `collar_height` / `kehlbalkenhöhe` | Underside H: absolute Z or `purlin/pfette`. Required for singles; pairs default to purlins. |
| `setback` / `rücksprung`, `bolts` / `bolzen`, `diameter` / `durchmesser` | Paired: 20 mm, 1 per end (0, 1 or 2), d = 12 mm |
| `tie_joint` / `kehlanschluss` | Between: `none/ohne`, `screws/schrauben`, `tenon/zapfen`. Copy the roof’s trimmer joint on creation; for a hanger use screws and say so. |

Old inputs alone still create single ties at every pair without fasteners. Report unfastened ends once.
Refuse incompatible values without change. Do not offer `hanger/schuh`: explain if typed that
a level tie never meets a square face. For screws note in the answer and hardware list that
they require approval for end grain. Name each paired board Paired tie / Zange in plans and lists.

**Which pairs.** At each level ridge count common stations from 1 in section 4 order, including verges, before
openings and dormers. Take n, 2n, …, never extra trimmers or substitutes. Use the actual pieces spanning the joint.
For `purlin` use the lowest common middle purlin level (tops within 0.01 mm; take the higher). Require bearing
on both sides. Without common middle purlins require a numeric height. Numeric H stays fixed through pitch changes and rises with a lifted roof.

For a pair at purlin height check both seat places again after the timbers have followed the roof.
At each place the finished level tops of supporting timbers together must cover more than 1 mm² of
the finished underside (the same contact limit as in plan). A notch, lap, packing or split purlin may
carry it. Section, length, direction and owner do not decide. The roof's rafters and ties cannot carry themselves.
Use the proposed board only where a station may return. Never test a board deleted by hand.
On a board moved, resized or shortened by hand, report missing bearing or a collision (including
the other timber's number) rather than deleting the pair for it.
Free heights and ties between rafters need no such check.

For an unaltered or proposed board skip the whole station if a partner, support or room is missing, it projects beyond a verge or hits
a post, dormer, timber or opening including chimney clearance. Check finished shapes; contact alone is harmless.
Other constructions' timbers count just like loose ones, including wall heads, joists, stairs and other roofs.
An attached gable that follows this roof gives way to a parallel tie, not the reverse: its framing ends
under the tie. A masonry panel is not a timber obstacle. An independent wall still blocks the tie.
An abutting roof cutting either board removes both boards and all their bolts.
Report totals even if none fit; name sides, station, reason and obstacle number for each omission.
Count complete stations after hand edits. Roof edit and framing replies give the same non-zero counts under
`tie_stations`: `fitted`, `omitted`, `removed_by_hand` (one or both boards deleted) and `not_held`.
Count a retained pair as `not_held` if both boards lie on the same side of a rafter, a gap exceeds 1 mm
without pins or the board's width with pins, or a required bolt, threaded rod or dowel is too short or
lacks its own hole through both boards and the correct rafter.
A station left out for lack of room or bearing counts only once, as omitted.
Repeat the station and reason with the totals, not at every unrelated edit.

**Geometry.** Measure u horizontally inwards from each wall. For pitch p and rafter top E there, a plane t
below the slope, measured square to it, meets height z at `u(t,z) = ((z − E) cos p + t) / sin p`.
Between: centre on station, trim to t = rafter depth D (tenon shoulder replaces trim). Paired: centres
±(rafter width + b)/2 from station; cut parallel at t = setback, 0 ≤ t < D/2. At H and H+h subtract both
u's from wall span. Bottom gives blank length before tenons; top must be at least h.

Bolt along the ridge in counting order at u(D/2,z), z = H+h/2; for two use z = H+h/2 ± 2.5d, recomputing u.
One [fastener](fasteners.md) per bolt, limited to three touching layers, board–rafter–board. Bore d+1; leave
length open for actual grip plus both washers, nut and one turn, rounded up to stock. Require full washer seats
and axis distances in each timber ≥ 4d to edges including notches and ≥ max(7d,80 mm) along grain to ends.
Otherwise skip the station, naming actual and required clearance; never silently reduce the count.

**Changes.** Recalculate ties, cuts and bolts with pitch, spacing, length, width, sections, supports and openings
in one undo step. Keep [hand edits](constructions.md) by key and field: a resized board keeps its section but
follows the roof; a moved one keeps the edited coordinate. Neither overrides its mate. Report bad fits and lost
work. Deletions survive until reset; no bolt through a missing board.
Never adopt free ties, move recipe bolts again as rows or copy fasteners from neighbours.

**File.** In `recipe.rules.collar_ties` store `section`, `height` (number or `"purlin"`), `kind`, `every`
and either `setback`, `bolts`, `diameter` or `joint`. Keep exclusions for posts and missing supports as relative row keys in
`recipe.blocked_ties`; refresh after posts follow the roof, not on file open. Keep `r1/s1-3/tie/1.4` between;
append `/left`, `/right` in counting order for boards, `/bolt/start/1` etc. for bolts (start/end, then bottom up).
Write version 8 while new data remains, even if all stations are skipped; older readers refuse it.
Without new fields keep legacy behaviour, bytes and version selection.

**Output.** Finished lengths in lists, cuts and holes on part sheets, hardware counted once,
BTLx finished blanks, slope cuts and three drillings per bolt, IFC roof parts plus one `IfcMechanicalFastener`
per bolt with hardware on. Rafter plans show both boards, sections the underside; mark affected plans stale.
Leave spacing rules, areas, lining, ceilings, free fasteners and export conventions alone.

**Code:** `frato-roof` (rules, timbers::lay_ties, framing, joints, roof_ends), `frato-session` (roof_rules,
params (text height: purlin or finite signed coordinate; zero setback and zero bolts allowed),
roof_plan::build/moved, constructions/rework, braces::go_along, Doc::format, plan_sheets/input,
sheets, exchange), `frato-timber` (fastener),
`frato-command` (names), `frato-ui` (input/words, prompt for roof choice, lists/walls for fields).

### Acceptance by hand (mm; round only results)

Trial: span 8500, plate top 940, rafters 80 × 200, 160 above seat, middle purlins at 50%, paired defaults.
E = 940 + 160/cos p, H = 940 + 2125 tan p, bottom u = 2125 − 140/sin p; bolt u = 2125 + (80 cos p − 60)/sin p.

| Case | Working and expected result |
|---|---|
| 42°, 10 000 | H = 2853.4; u = 1915.77, blank = 8500 − 2u = 4668.45. Bolt at H+80 = 2933.36, u = 2124.18 from either wall. |
| Change to 38° | H = 2600.2; u = 1897.60, blank = 4704.80. Bolt at 2680.23, u = 2129.94; end distance 80/sin p = 129.94 > 84. |
| Length 10 000 → 10 500 | With 400 verges, gaps = ceil((length + 720)/800) = 14 → 15. Axis x = −360 + i × (10720/14 → 11220/15), i = 1,3,…,13 (zero based). At 10 500 also select i=15 (station 16, x=10860), omitted and reported: 60 past right verge. Last kept 9594.29 → 9364; boards 9264–9324 and 9404–9464. |
| Interruptions | Dormer centred at 3700, width 2400 → 3000, blocks i=5; ridge post 4860–5000 blocks i=7 (5000 → 4876), also in the widened dormer and already in the 2400 dormer at 10 500 (left board 4776–4836). Chimney 7000–7600 with clearance hits i=10, not selected; with `every=1` report it. Both keep 1,3,9,11,13: five pairs on a fixed grid. |
| Hardware | 5 × 2 boards, 10 bolts, 30 bores, 20 washers, 10 nuts. M12: 60+80+60+8+10.8+1.75 = 220.55 → 240. Widen rafters to 100: 240.55 → 260. Now 14 gaps of 800: i=3 at 2050 also fouls the dormer trimmer (board to 2160); i=9 at 6850 reaches 6960, inside chimney clearance from 6950. Three pairs remain. Undo, save, reopen: five pairs, 240. |
| Unequal sides | Span 7000, E = 1000 both sides, slopes 3:4 and 1:1: runs 4000+3000, ridge 4000. H = 2500. Bottom offsets 2000+20/0.6 and 1500+20√2 leave 3438.38; between (no joint), substitute 200: 2883.82. |
| Two M12 per end on that pair | z = 2580 ± 30 = 2550, 2610; left u = (z−1000) × 4/3 + 100/0.6 = 2233.33, 2313.33. Edge 80−30 = 50 ≥ 48; h = 150 leaves 45, skip. |
| Flush at 55° | Span 6000, E=1200, D=220, H=3600, setback 0: bottom u=1680.50, blank 2639.00, top 2414.94, bolt u=1870.80. |
| Near ridge at 45° | Span 6000, E=1000, H=3750 / 3730: top 123.43 / 163.43; skip / fit. |
| Along grain at 60° | Setback 45 leaves 55/sin p=63.51, too little for M16 and M12. Setback 20 gives 92.38, enough for M12. M16 stock: 200+10+14.8+2=226.8 → 240. |
| Two M16 | h=200 / 220 leaves 60 / 70 to edge vs 64 required. D=120 leaves only 60 in rafter. |
| Length 9000 | 13 gaps, every third at 1135.38, 3378.46, 5621.54, 7864.62; every station keeps 12 and reports both verges. |
| Common tops | 2800 and 2800.005 → 2800.005; 2800 and 2800.020 → refuse. |

**Choices and sources**

- Count before gaps so one window cannot shift the rest. Use common tops so both ends bear.
- Separate boards allow independent edits; normal setback gives equal cover. Trade forms: BauNetz Wissen,
  [Zange](https://www.baunetzwissen.de/glossar/z/zange-5200726) and [Kehlbalkendach](https://www.baunetzwissen.de/geneigtes-dach/fachwissen/dachtragwerke/kehlbalkendach-158387).
- Use fixed clearance checks because loads are unknown. See [Swedish Wood, Design of timber structures 2, table 10.4](https://www.swedishwood.com/siteassets/5-publikationer/pdfer/design-of-timber-structures-2-2016.pdf#page=50).
  These defaults and checks are our layout rules, not a proof of strength.

## 10. Joints around openings (trim2)

**Joint of the trimmers / Wechselverbindung**: `rafters trimmer_joint=screws` / `sparren wechselverbindung=schrauben`.
`none/ohne`, `tenon/zapfen`, `screws/schrauben`, `hanger/schuh`. Beside the usual timbers in `settings.roofs`,
initially screws, and [`settings.floors`](floor.md#joints-around-openings-trim2), initially hangers as today. Each `.create`
copies its [setting](settings.md#what-new-constructions-are-made-of) unless overridden. Show it in `.frame`,
`.opening` and `roof.dormer`; a value given there changes the **whole** construction, omission keeps it.
New single ties copy the roof value once (§9); existing ties keep theirs. For hanger use screws and say so; old legacy ties stay bare.

**One joint per end.** At windows, chimneys and dormers join each header (*Wechsel*, second ones too) to
the through rafters it touches, each cut rafter and both ends of each short side rafter to their headers.
The innermost rafter under each cheek carries the headers. Include the plumb front header and shed rafters
ending on the upper one. Exclude rafters running out on cheeks, wall parts, packing, valley boards, parallel
faces, gaps and omitted pieces.

With `none`, keep the cuts. Count newly bare ends once in the command's first answer, not on every rebuild:
“Trimmers without joints: 4. `sparren wechselverbindung=…` sets them.” / “Wechsel ohne Verbindung: 4.
`sparren wechselverbindung=…` setzt die Verbindungen.” Use `rafters trimmer_joint=…` for English command words.

**Layout (mm).** Guest b × h ends on the host. Measure up the guest's centre line on the host face
(project guest Z onto that face). Unit vectors g along the guest towards the host, n normal into the host;
c = g·n > 0. T is host thickness along n.

| Kind | Size and place |
|---|---|
| Tenon | Square to face, no play, b across by 10 floor(h/30) high (h/3 below 30), depth D = min(40, floor(0.45 T)). Centre on face at guest axis plus (g/c − n) D/2. Require positive sizes, height ≤ h/c − D √(1−c²)/c and full mortise in wood. Shoulder replaces end cut; restore cut when tenon goes. |
| Screws | One [field](fasteners.md) of ceil(h/100) screws Ø8 from the back along −n. Include contiguous parallel carrier plies in T and the field, no other parts. No washer, recess Ø20 × 6, bores 8 through and 5.5 blind. Next stock length L ≥ T−6+48; leave 8 beyond tip. Keep axes 24 from side edges of both sections throughout, including L+6−T in the guest. Space evenly between the two extreme allowed centres, at least 40 apart (one: middle). |
| Hanger | Seat under guest, inside b, cheeks min(h, max(90, 10 floor(0.75 h / 10))) high, depth 80, sheet 2, flanges 40. Apply [floor fit rules](floor.md#what-hangs) in the guest frame; no guessed nails. Require c = 1: a pitched assembly turns as one, but no square shoe at a rafter's plumb cut or between different pitches. |

Refuse unknown values without change. If a joint cannot fit, keep the cut and report opening, end, reason
and shortfall; never substitute or thin a row. Check finished wood, notches, other joints, steel and chimney
clearance; retain [fastener warnings](fasteners.md). Say once in the command answer and in the hardware remark that screws need approval for end grain.
Check the full mortise and guest room before fitting (do not let the tenon shrink). Give the stock
length explicitly and check L+6−T+8 in the guest; never fall back to a shorter screw.
On hand deletion restore the corresponding oblique plane cut immediately and on later rebuilds.

**Hand work wins.** A tenon, dovetail, bracket, hanger or screw field made by hand and holding both timbers
already occupies the end. Changing the opening rule neither adds a second joint nor changes the sawn length.
While the rule stays the same, a joint that it already put at this end stays too: a screw or bracket by hand
beside it only secures it. An end that the rule leaves to hand work is counted in the answer, also on a floor
without a rule of its own for openings.
Count the occupied ends once in the answer, for instance “20 ends keep their joints made by hand.”
They do not count as bare, even when replacing a deleted field. When the rule changes kind, identify screw
rows edited by hand that keep their kind. At a chimney with four side ends tenoned by hand, only six of
the ten ends take the new rule. On changing to none only those six are newly bare.

**Neighbouring fields.** Compare finite axes from the back face through the tip. Use the same clearance as
the screw check: both radii plus one diameter, 4 + 4 + 8 = 16 mm. Offset the later row across its guest
first; if necessary move the two extremes inwards, preserving equal spacing, edge margins and screw count.
The Ø20 head must be accessible after the earlier timber is in place. If there is no room, leave that end
bare, name the obstruction or missing separation and say when the first row must go in before the second
timber. This also applies to a side rafter next to a through rafter and to doubled carriers.

**Hanger checks before fitting.** Check the seat in its own frame and in that of the other timber, not
against the enclosing box of the far slope alone. A header rolled more than 45° cannot carry on the bottom
of a shoe. The pitch of an unrolled tail is not its roll. Refuse a shoe entering a side rafter or without
a sound bearing. Name the opening, end and reason immediately and suggest tenons or screws instead.

**Changes and file.** Recalculate with pitch, spacing, outline, sections and openings in one undo step.
Roof key `r1/<guest key>/hold/start/o2` (start/end,
o2 for opening 2, d1 for dormer 1). Replace untouched joints, fill new ends. Keep [hand edits and deletions](constructions.md)
until reset; never double a hand joint. Report lost partners. Exclude these joints from row movement and crossing
inheritance. Store `recipe.rules.trimmer_joint` in English, including `none`: version 9 even without openings;
older readers refuse. Missing on old roofs means none until explicitly set: no rebuild on open, new field or version bump.

**Output and code.** Count actual screws and shoes once in hardware; finished lengths including tenons in lists
and BTLx, with cuts, mortises, recesses and drillings, not metal. IFC with hardware: `IfcMechanicalFastener` per
screw, `IfcDiscreteAccessory` per shoe. Show machining on part sheets, refresh marks on framing plans when redrawn;
mark affected sheets and plans stale. Leave grids, openings, layers, areas, purlin joints and free fasteners alone.
Pass end and face from `frato-roof` (openings, dormers, framing, joints, even for square ends without cuts) to
`frato-session` (roof_plan::build, roof_rules, roof_openings, dormers, usual_buildings, rework, Doc::format).
Include roofs, hardware, sheets and plan_sheets/input, exchange and the exclusions in passed_by,
refastening and braces in the review. Use `frato-timber` tenon, fastener and steel; names in `frato-command`, fields in `frato-ui`, settings in `fratocad`.

### Acceptance by hand

Trial roof as in §9, without ties, eaves overhang 600. South side, x from left, y from wall towards ridge.

| Case | Working and expected result (mm) |
|---|---|
| 42°, 10 000, chimney 500 square at (7300,3250), clear 50 | x = −360 + i × 10720/14. Only i=10 cut; faces of 9 and 11 at 6571.43 and 8022.86 leave room for both side pieces beside 7000–7600. 4 header + 2 cut + 4 side ends = 10. Screws at 24 and 176 from bottom: 20 × Ø8, 80−6+48 → 130. Tenons 80 × 60 × 36: header 1451.43+72 = 1523.43; side (600+200 sin 42°)/cos 42°+72 = 1059.46. |
| 42°, shed front (3700,600), 2400 wide, studs 120, rise 1300, pitch 10° | Clear 2160, i=4–6 cut. 4+6+2 inner shed ends = 12. Front header (200−120 sin 42°)/cos 42° rounded down to tens = 160. Lower rafter tenon centre (100−20 sin 42°)/cos 42° = 116.56 below top; shed h=160, centre (80+18 sin 32°)/cos 32° = 105.58. Screws through both cheek rafters: 160−6+48 → 220; through front 120−6+48 → 180, axes (24+66 sin 42°)/cos 42° = 91.72 and 160−24 = 136 below top. Shoes: report 3+2 oblique ends. |
| Then 38°, length 10 500; widen 2400 → 3000 | Grid −360+748i. First only 5,6 cut (4,7 displaced by cheeks); then 4–7. Inner shed ends ceil((width−80)/800)−1 = 2 → 3. Thus 10 → 15 tenons: four new main ends plus one shed end. Headers 2232 → 2832. Delete one retained joint and edit another before widening: 14, edit kept; undo: 9. Save/open preserves both exceptions. |
| Stairs, joists 80 × 240, grid 625, no walls (floor: hangers unless chosen) | Clear x=1375–2375, along joists 1000–4000 of 5000. Only x=1875 cut. 4+2 ends: six shoes 80 × 180 or 18 screws Ø8 × 130 at 24,120,216. Tenons 80 × 80 × 36: headers 1072, tails 1000−80+36 = 956. |

Additional checks: at 50°, h=140, front T=100, the 40 high mortise reaches 105.07 below
the top. A 90 high host would break out by 15.07. The actual dormer keeps 140 when
rounding gives less than 100, so check the 90 high case separately. Shed difference 20°, h=180, T=60 gives D=27,
centre 100.69 below top. Double 80, h=210: three 220 screws at 24,105,186. Front T=120,
45°, h=200: 99.94 to 136 leaves 36.06, refuse both. Hanger heights for 80,110,195: 80,90,140.

**Choices and sources**

- Count ends, not cuts: a square blank may need no saw cut. For the framing and simple tenon see
  [Zimmerer-Innung Forchheim, 2019 examination, task 3](https://www.zimmerer-forchheim.de/files/content/documents/4.0_Beruf/4.8%20Pruefungswesen/5-Gesellenpruefung-2019-Theorie.pdf#page=74).
- Use the floor's shallow tenon so opposite ends fit. Recess heads to leave the opening clear.
- Counts and margins are drawing rules, not a strength check. End grain needs its own assessment
  (example: [ETA-11/0190, p. 29](https://www.wuerth-ag.ch/media/downloads/zulassungen/holzbau_neu/1_assy_holzschrauben/1.0.2ETA11-0190EuropischTechnischeBewertungHolzbauschrauben_22.01.2026.pdf#page=29)).

## 11. Ceiling at the collar ties

`roof.layers ceiling=collar` / `dachaufbau kehldecke=kehlbalken` (Ceiling / Kehldecke). No new shortcut.

- `ridge/first`: §8, default on new build-ups including `insulated`. When applying that preset to the ridge
  with ties over a room, suggest the command above once. Edits without a preset keep the choice.
- `collar/kehlbalken`: H is the common design underside in §9, including pairs on purlins, even at skipped
  stations. Finished Z **C = H − B**, B = total `below` (43.5 mm for the preset).
- Without ties give **C** in absolute mm, e.g. `ceiling=5020`; H = C + B. No invented joists.
  Accept decimal comma; require finite Z within ±MAX_COORDINATE. With ties refuse a number:
  use collar or remove the ties first. Do not remove linked ties or turn off framing.
  Refuse a pitch break through the bend (from finish to top of insulation).
  For either ceiling require `between` or `below` and positive level area. Refuse missing or conflicting
  heights without change; switch to ridge before removing linked ties. `build_up=none` clears both layers and choice.

**The bend.** Without framing measure from the roof down by between plus below. Framing and `above` continue to the ridge. Turn `below` and `between` level, respectively
down and up from H. Excess insulation covers shallow ties; only framing and outer layers continue over
the cold loft. For finished height k at the inner wall and pitch p, x horizontal inwards from there,
room face z = min(k + x tan p, C). At each layer boundary d
square outwards from that face, intersect k + x tan p + d/cos p with C + d:

**x(d) = (C − k)/tan p − d tan(p/2)**. Mitre insulation, boards and sheets through both boundary lines;
fold the vapour membrane without a gap. Use each pitch separately. Intersect offset planes at hips;
unite level patches before laying. Substitute dormer faces inside their opening **first**: low slopes stay,
higher ones share the ceiling. Keep §8 front, cheeks, header and depth limits; stop inner layers of the
gable over the header at the ceiling. Keep §8 cuts at inner gable faces, partitions and projecting purlins.
Cut chimney clearance plumb even below cold roof; roof windows cut only intersected slopes.

**Laying.** Use §8 sizes and [floor §4](floor.md#4-layers) on the level. Counter battens follow actual ties
(both boards of a pair); cross rows run parallel to the longest ridge, else longest eaves (lowest side
number first). Start rows at the warm edge and mitre the edge piece to the cold boundary.
Stagger sheets anew across bearings. Keep the `below` [fixing rule](sheathing-fasteners.md) and overrides
by sheet id; recalculate on real backing only. Without ties use stock lengths where joints lack support.
Report unsupported spans, including missing ties.

**Results.** Give [rooms](rooms.md) the capped faces; integrate the lowest clear height by piece
(area × height at centroid). A stair opening reduces net floor, never ceiling. Keep height lines on
ground plans; show both runs and C in section. Mark affected plans and part sheets stale.

- Split `list.roof` layer totals and command answer by slope work and ceiling: mid-layer area including wood,
  less openings, actual batten lengths. Keep exterior areas and gauge. For `list.insulation` deduct timber
  once from cut volumes; rolls by face as in [lists](lists.md). Reweigh roof elements with trimmed slopes;
  level work belongs to none. IFC: level panels `IfcPlate`, battens `IfcBeam` under the same `IfcRoof`;
  envelope instead: one `IfcSlab.FLOOR` for the ceiling.
- `list.u_value roof=…`: separate `part=ceiling`, heat up, Rsi twice (0.10 each),
  note the unheated loft; no new direction choice. Reverse `below`, then
  `between`; no open air above or roof covering. Timber share within ties b/(n·s), twice for pairs
  (n = §9 every, s = [rafter spacing for heat](u-value.md)); zero beyond or without ties.
  For the envelope intersect outer thermal faces at **top of insulation** (H if bare), not C;
  exclude cold roof and gable tips. The loft factor belongs to energy, not U.

**Changes.** Recut with pitch, outline, walls, openings, dormers, layers and ties in one undo step.
Numeric Z follows lifts and copies, not pitch. Keep edits by key, report losses. Level keys `r1/ceiling/u2/m1/r1c1`
etc.; resolve the ceiling as a below face for retained work and fixing overrides; keep slope keys.
Shared Doc::format gate: version 9 while `recipe.layers.ceiling` is `"collar"` or a number; older readers
refuse. At ridge omit it: no rebuild on open, change of bytes or version rule.

**Code:** `frato-roof` layers (RoofLayers, LaidOn, cover, Laying), dormer_roofs; `frato-session` roof_layers,
roof_plan, roof_elements, layer_slots, sheathing_rows, insulation_rooms, attics::Attic::of, rooms::measure,
Session::measured, u_value, Doc::format, constructions::kept, roofs, roof_rules, roof_list,
insulation_list, ifc_wholes, exchange, permit::views, ground_plan::input, sheets, plan_sheets::input,
envelope and borders; `frato-command` names, `frato-ui` input.

**Choices and sources**

- One roof, not another floor: no duplicate ties or storey. The fold follows the
  [Knauf D61 detail](https://knauf.com/api/download-center/v1/assets/27f14125-b3b0-4417-b631-8f31350d9aa7?download=true#page=20);
  the mitre is our measuring rule. [IFC4 slab types](https://standards.buildingsmart.org/IFC/RELEASE/IFC4/ADD2_TC1/HTML/schema/ifcsharedbldgelements/lexical/ifcslabtypeenum.htm).
- Use finished height for surveys and [height bands](https://www.gesetze-im-internet.de/woflv/__4.html).
  No trapped air credit for an open top: the survey's substitute floor counted 60 mm still air (U 0.37).
- **Later:** stepped ceilings, loft hatches, separate ceiling build-ups and automatic backing.

### Acceptance by hand

Finished faces in metres above the floor except absolute Z; sections and layers in mm.
A₂ = floor area at least 2 m high, V in m³. Dormers replace the stated patch of the room cover.

| Case | Working and expected result |
|---|---|
| Survey, 9.31 × 7.81, k = 0.80, 45°, no stair hole | Floor Z 2.72, H 5.0565, B 0.0365: clear 0.80–2.30. Each slope 1.50√2 = 2.1213, level 4.81 × 9.31 = 44.78 m². V = (7.81 × 2.30 − 1.50²) × 9.31 = 15.713 × 9.31 = 146.29. A₂ unchanged: 5.41 × 9.31 = 50.37. |
| Same, outside 9.99 × 8.49, wool 100 at λ 0.040; ties 80 × 160 every 830, battens 50 × 24 every 500, timber 0.13, gypsum 12.5 at 0.25 | Level wool width at middle 4.81 + 2 × 0.0865 tan 22.5° = 4.8817; outer ceiling (4.81 + 2 × 0.1365 tan 22.5°) × 9.99 = 49.18 m². R′ 2.552, R″ 2.467, U = 2/5.019 = 0.40. |
| §9 pairs, `insulated`, 42° → 38° | C = H − 43.5 mm: 2809.9 → 2556.7 mm; undo restores both runs. Share 120/(2 × 800) = 7.5%. |
| 10 × 8, same k, no ties, C = 2.3, pitches 3:4 and 1:1 | Runs 2 and 1.5, level 4.5. V = 10(8 × 2.3 − 3.5 × 0.75) = 157.75; A₂ = 10(8 − 1.6 − 1.2) = 52. |
| Survey, replace a 2 wide strip from x = 0.4 by a shed rising 2.0 → 2.8 over 1.6 | Level starts at x = 1: gain 2 × 0.5 = 1 m². ΔV = 1.1² − 0.6 × 0.3 = 1.03; ΔA₂ = 2 × 0.8 = 1.6. |
| Instead 1.7 → 2.2 over 1 | No level gain. ΔV = 2 × 0.5/2 = 0.50; ΔA₂ = 2(0.8 − 0.6) = 0.40. |
| Hip 10 × 8, all 45°, k = 1, C = 2 | At 1 + t area (10 − 2t)(8 − 2t); V = 80 + 80 − 18 + 4/3 = 143.33. Level = A₂ = 8 × 6 = 48. Lower C to 1.99: A₂ = 0; undo: 48. |
