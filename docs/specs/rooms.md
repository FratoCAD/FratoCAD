# Rooms

Nobody draws a room. It is what the walls of a storey close in, and it follows them. Its name stands on the
[ground plan](ground-plan.md) with its area, and the room list has what else it measures. The rules for the area follow the
German ordinance on living space (Wohnflächenverordnung, sections 3 and 4), which is public law; no other product was looked at.

## 1. Which areas are rooms

- In each storey the walls are taken as built: every layer of every wall, with the ends it has at corners and tees. What they
  close in is a room, and its outline runs along their inner faces.
- Half-timber walls count even without infill. Their inside faces are the faces of the timbers, even with recessed infill.
- Openings do not open a room. All wall heights count, but two walls must overlap in height where they meet to close a room.
  A storey name alone never bridges a vertical gap. In a split-level house only neighbours need overlap, not opposite walls.
  A wall that runs through above or below another still closes at its own ends. Where sides are stacked,
  one pair that meets is enough; the other contacts at that corner are not gaps.
- A wall that ends free in a room does not divide it; what it covers is not part of the room.
- A room in a room is a hole in the outer one.
- What is smaller than 0.1 m² is a hollow between walls and no room.
- The storeys are those of the ground plans: the named ones or, without names, the levels on which walls stand. If walls without
  a name stand on a level over a named storey and no wall there has one, such as the gables over the `EG`, that level is a storey as
  well (`Levels::nameless`). It is called by its number as in a drawing without names; nothing is written into the drawing.

**Gaps.** Walls that end up to 5 mm short of each other are meant to meet. Wider gaps leave the area open: there is no room,
and a message names both walls and the distance if it is under a metre. It does so

- for a gap without which at least 1 m² more would be closed in;
- for a gap under 600 mm that lets two rooms of at least 1 m² be one. A wider one is a passage and is not reported;
- never between two groups of walls that are both closed themselves, such as a house and a garage: what lies between them is outside.

The limits of 600 and 1000 mm are widths in plan, not heights. The 60 narrowest gaps of a storey are looked at. A point in a missing room gets a reason when one can be found:
which ends leave a gap or an entire side open, or which wall would close it but belongs to another storey.
A suggested closure is not a room. Only gaps and walls of another storey are also findings of the model check.

**Attic without knee walls.** Along the eaves no wall stands there, and the roof closes the room. The ordinance measures between the
building parts and, where one is missing, up to where the building ends (section 3). So the room goes

- to the line in which the underside of the roof meets the floor. The underside is that of the rafters with the layers below them, as in section 3 below,
  and the floor lies on the lowest foot of the walls of the storey;
- at the furthest to the inner face of the wall plate, if the underside of that is no more than 500 over the floor. A roof without plates or
  timbers ends at its outline instead, if its underside is no more than 500 over the floor there;
- under a dormer that stands beyond that line, to the inner faces of its front and cheeks, which go down to the floor.

A wall that ends up to 600 before that line reaches it, in its own direction: there is no passage under the rafters. So a wall across the attic
divides it, and gables that are a little short close it. A side roof goes on over the cladding up to the main roof; both have rooms of their own.

An area that ends at a roof is a room only if it is under roofs all over, if these are more than 1.50 m over the floor somewhere, and if it
belongs to the storey:

- as soon as any floor is drawn on this height, the area ends where the floor ends, and what lies on it is the room. A part without a floor, as over a carport under the same roof, is cut off if it is
  wider than 500 on the average; a strip up to that stays in the room, as where two floors end over one wall. Openings in a floor count as floor;
- without any floor there, at least half of it lies within the outline of a roof under which a wall of this storey stands: a gable, a wall that divides the
  attic, a knee wall. A wall stands under a roof if the middle of its thickness lies within that outline for 500 or more. One of the house next door does
  not count: it only touches the roof from outside, or it closes in a room on its other side that is not under this roof, as where a garage uses the wall of the house.
  Between two of them that face each other there is an attic all the same if at least half of it lies over a room or a floor of the storey directly below, or, on the lowest level,
  if both walls reach down to it: that is the house in the middle of a terrace. A roof over a drive or a gap between two houses closes in no room.

So the hollow behind a low wall under the rafters is none, and neither is what lies under the roof of a lower building beside, such as the hipped roof of a
garage. What walls alone close in is the room it always was.

**Attic without walls.** Under a hipped roof nobody draws a wall in the attic. The room is there all the same if a floor lies there: on every height on which a
floor has its top, what the roofs close in there by themselves is a room by the rules above, so far as such a floor goes and if it is more than 1.50 m high somewhere.
Walls that go up through that floor or stand on it take their place away. A roof without a floor under it, as over a drive, a terrace or a garage, closes in nothing.

- Its storey is the one that somebody gave the roof, unless walls have it; else it is called `Dachraum über EG` / `Attic over EG` after the storey of the uppermost room below it,
  and only `Dachraum` / `Attic` if there is but one storey without a name.
- It is counted at its height among the storeys.
- By section 4 its name goes along with the walls around the rooms below it.

**Attic too low for a room.** If an attic is closed as above, by gables or by the roof alone, belongs to its storey and is higher than 500 but nowhere over 1.50 m, it is no room, but is said once for its storey with
the greatest height, in metres with two decimals: *Dachraum über EG: höchstens 1,36 m hoch, kein Raum.* What is hardly too low reads 1.49 and never 1.50.

**Joined roofs.** A roof is over a room only where it is built. The overhang of the main roof ends at a side roof that stands before its wall, so it is
not over the room in there; the strip of the main roof over its own wall line counts, its overhang does not. A side roof ends where it meets the main one.
So the overhang has no influence on the room.

If a storey has no room and a roof comes down to its floor between the walls, or up to 500 over it, a message says that it is open along the eaves, or that
no floor lies under the roof, or only where it is low, if that is the reason.

*By hand:* two gables 8000 apart, a house 6000 deep, rafters of 200 notched by 40 over plates of 120 × 120 that lie on the floor, 45 degrees. The room is
8000 × (6000 - 2 × 120) = 46.08 m². At *y* from the edge of the house the underside is 120 - 40 √2 + *y* over the floor: 1 m at 936.6, 2 m at 1936.6. So
2 × 816.6 × 8000 = 13.07 m² are below 1 m, 16.00 from 1 to 2 m, and 17.01 are higher. With the plates 920 lower the rafters meet the floor at 856.6,
and the room has 8000 × (6000 - 2 × 856.6) = 34.29 m².

*Hipped, by hand:* a house of 8 × 6 m, walls 175 thick to the outer face of the studs, a floor, plates of 120 × 120 on it, 38 degrees. The room is 8110 × 6110 = 49.55 m², 163 high at the plates and
163 + 3055 tan 38° = 2550 at the ridge, with 8.08 + 6.11² × tan 38° × (3 × 8.11 - 6.11) / 12 = 52.36 m³.

## 2. Area and circumference

The area is that of the outline without

- columns, piers and chimneys: upright timbers that belong to no construction, are over 0.1 m² in section, stand at most 500 mm
  over the floor and reach more than 1.50 m over it;
- stairs with more than three rises that begin in the room: all treads and landings, seen from above;
- openings in the floor the room stands on, but not those for a chimney;
- in an opening for a chimney, the chimney: the one that is drawn, by the first rule. If none is drawn there, it is the opening as it was given, without the distance that the timbers keep from it, if that is over
  0.1 m². Drawn is one if the middle of a loose upright timber lies in the opening and its section is more than a quarter of that, as on the ground plan (`ground-plan.md`). Never both are taken off; the strip between chimney and timbers is floor.

Areas are given in m² with two decimals. The circumference is the length of all wall faces around and in the room; openings are not taken
off. The height of a room, by which it belongs to its storey and its name to it, is the lowest foot of the walls around it.

## 3. Clear height

With level decks the floor of the room is the top of the floor construction in it, if that lies over the lowest foot of the walls around it and covers the room but for less than 0.1 m²; several
of the same height count together, and of two on each other the upper one counts. In it is a floor whose underside is no more than 500 mm over that foot; a higher one is above
the room. Without such a floor the room begins at the foot of the walls. It does too if the highest floor covers only a part of the room, so if two heights lie in it, and then a note under the list and in the
answer of `room.name` names the room.

If a deck in the room slopes, measure each part of the outline from the highest finished deck there, including level parts and platforms.
A joint up to 20 mm wide takes the adjoining plane nearest the middle of the joint. Where the floor leaves a wider gap, use the foot of
the nearest enclosing wall at that place and name the room under the list and in the answer of `room.name`. In an attic closed by the roof
alone, continue the adjoining deck over the strips retained under section 1: the walls of the storey below do not set its height.
Where a deck already closes the room below a platform, the platform is inside the room, not another face towards the cold.

At every place the clear height is the distance from the floor of the room up to the lowest of these: the underside of a floor with its layers below, and
the underside of a roof, which is that of the rafters with the layers below them. Dormers take the place of the roof they
stand in, between the inner faces of their front and cheeks. Under these walls the height is that of the roof they
stand on; for the least and the greatest height of the room they do not count. An opening in the floor above is left out of account. What is less than 500 mm over the floor is not above
the room. Where nothing is above, nothing is low.

With a [ceiling at the ties](roof.md#11-ceiling-at-the-collar-ties), cap that roof and its
dormers at the finished ceiling before comparing covers. Use the same faces for height bands, plan lines
and clear volume. Bare ties and purlins still do not count.

The area is divided as the ordinance does: 2 m and higher, from 1 to 2 m, and below 1 m. The area of a room under a roof is that of
its whole floor; nothing is weighted.

**Volume.** The space over the room, from its floor up to the same surfaces: at every place the clear height, summed over the area. Columns, piers and
chimneys are taken off as in the area, also one that is known only by its opening. Stairs and openings in the floor are not: the air over them belongs to the room, so its volume can be more than area times
height. The walls of a dormer are not space where they stand on the roof; below the rafters there the room goes on. If neither a floor nor a roof is over a part of the room, the volume
is that of the rest as long as the part is no more than 1 percent of the area. If it is more, the room has no volume. In both cases a note names the room, the open area and a place in the
largest open piece (X; Y in mm); less than 0.005 m² is not told. It is a help for planning and no proof, and not the heated volume of a building, which goes by outer dimensions.

*By hand:* 5.00 × 4.00 m under a floor 2.50 m up are 50.00 m³. An attic of 45 degrees, 10 m long and 8 m wide where the rafters meet the floor, is 4 m high: 10 × 8 × 4 / 2 = 160.00 m³.
A room of 10 × 8 m, 2.50 m high, with a floor of 60 mm between its walls has 80 × 2.44 = 195.20 m³.

## 4. Numbers and names

`room.name` (`raum` / `room`): `room` (number) or `at` (a point in the room), `name`.

- Rooms are numbered through the whole house, from the lowest storey up, in rows from the front to the back of the sheet and in a row from
  left to right. A room starts a new row if its front lies behind the middle of the first room of the row. Without a name a room is
  `Raum 1` / `Room 1`; one with a name keeps its number.
- A name is kept with a place: the middle of the room, with the height of the floor. It is that of the room that has
  the place in it, with its floor within 1.5 m of that height. If a wall stands there, it goes to a room within 300 mm.
- Of two names in one room, which only a file can hold, the one given last stands and the other is reported. Naming a room
  replaces all names it has; an empty name takes them away.
- A name whose place lies in no room is kept and reported. An empty name without a room takes such names away.
- A point without a height that lies in several rooms over each other is refused with their numbers.
- With X, Y and Z, choose the highest finished floor at or below the point among rooms whose
  air reaches it. Allow 0.1 mm at the floor so a level shown to one decimal place can be typed.
  The local underside of the first ceiling or roof is excluded. Where an intermediate floor
  ends, the upper room starts at its wall foot, even if both rooms reach the same roof.
- Only if no room contains the point, accept the space from the wall foot to the finish or
  platform in that room, never a slab that separates storeys. The returned `middle` uses the
  floor height at its position. Explain an unclosed storey only if no room matches. In a slab
  or above the last known lid, refuse with room numbers and levels. Nothing changes, including
  heating. Where neither floor nor lid is known, keep the nearest wall-foot level as the hint.
  This only chooses a room for the command, not for following a saved name.
- Without a name the command changes nothing and says which rooms there are. It answers
  `{rooms: [{room, name, storey, area, circumference, clear_height: [least, greatest] or null, volume or null, area_from_2_m,
  area_from_1_to_2_m, area_below_1_m, middle}], volume, gaps: [{storey, walls, gap, divides}], without_room}`, areas in m², volumes in m³,
  lengths in mm. The outer `volume` is the sum of those that are known, or null if none is.
  `divides` is true for a gap that lets two rooms be one; `without_room` has all names that no room shows.

**Names follow their rooms.** After every command that changes walls or anything else of the construction, and in the same step for undo,
each name is put where its room is now. The room is, in this order,

1. the one between the same walls, by their numbers. So names come along when the whole house is moved or turned. Where several are between
   the same walls, such as both halves of an attic, the one that shares the largest area with the old one; if all these walls were moved, turned or mirrored
   together, with the old one carried along. Those that are left belong together by their size;
2. the one that shares the largest area with the old one, at least half of either of them. Of a divided room the larger part has the name;
3. the one that has taken in at least half of the old one.

If several named rooms are one now, it has the name of the one that was largest, and a message says which names were dropped. If no room is
left, the name stays where it was and a message says so. The order in which the names were given has no influence. The place is set anew
only if the room has changed. A drawing without names is not looked at.

`file.insert` brings the names along, moved and turned like the parts.

**File.** The drawing has the optional key `rooms`: a list of `{"at": [x, y, z], "name": "…"}`. It is not written without names. An
older program keeps the key as it keeps every key it does not know. Entries that are no names (no point, outside the
coordinates of a drawing, longer than 80 characters or in several lines) are left out; at most 2000 are read.

In the gap list, an ordinary wall keeps its numeric ID. A half-timber side is `{kind: "timberwall", number, side}`.
Room names and heating keep their existing point anchors on disk; the wall identities are derived.

## 5. Room list

`list.export layout=rooms` (`liste raum`): storey, number, name, area, circumference, least and greatest clear height, the area by height, and the volume.
The heights are empty where nothing is above, the volume where something is missing above. Sums under the areas and the volume. Under the list
stand the rooms without a volume with the reason, that the sum leaves them out, and how the volume is meant. `storey` limits it.

## 6. On the ground plan

Name and area stand in the room, as near to its widest place as nothing is in the way: in two lines, else in one, else both ways
upright. If the room is too small, the text stands beside it with a line to it. A name that is too long is cut, the area never.
Where the clear height passes 2 m and 1 m there is a thin dashed line with that height. Where two roofs meet and it is lower on both sides
there is none.

## Limits

- Purlins, collar ties and girders do not lower the clear height and take nothing from the volume. So an attic without a floor at its collar ties
  goes up to the ridge.
- Where a floor leaves out a part of the storey without an opening being drawn in it, the room below goes up to the next floor or roof there. If
  the walls above close in that part as well, its space counts in both rooms. A message under the list and in the answer names both and the area, if both are in it and have a volume.
- What stands in a room and counts as a column takes the space up to the ceiling, even if it ends lower.
- A ground plan draws no line where a room ends at the roof. An attic without walls has no ground plan; it is in the lists and in the answers.
- An attic under a roof that needs both a wall of a lower storey and the roof to close it, without a wall on its own floor, is not found.
- A chimney takes from the rooms whose own floor has the opening. From the lowest room, where there is none, only a drawn one is taken off.
- An attic whose walls stand on different heights is measured with the lowest of their feet.
- Curved walls do not exist in the model, so no round rooms.

## Alterations

Use a read-only projection of the document, not a visibility flag or a change to the recipes being
edited. Filter units, openings and loose parts together at the Doc boundary. Use it at rooms_of
(including room following), Session::measured and Session::envelope, and at check_job for clashes.
With no marks borrow the original document unchanged. The normal projection omits demolition;
before omits new work. Editing and the ordinary model view still see all work, as do operations
such as assigning materials and manual transport arrangements. A room 7600 by 4600 clear measures
34.96 m² after removing a centred 100 partition (two times 17.25 m² before). Replacing it with
a partition 2500 from the inner face gives 11.50 and 23.00 m². See [permit plans](permit-plans.md).
