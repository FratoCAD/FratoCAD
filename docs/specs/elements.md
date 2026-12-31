# Elements that can be carried

What is built in the workshop and carried by lorry and crane: walls, floors and roofs in pieces, how much each weighs and where it hangs in balance. Our own
words; sources in section 7. Code: `cutting.rs` in `frato-wall` (the arithmetic of joints, for all three), `division.rs` in `frato-floor` and in `frato-roof`, there with `dividing.rs`,
`elements.rs`, `floor_elements.rs` and `roof_elements.rs` in `frato-session`; balance: `hang.rs`, `balance.rs`, `slings.rs`, `lifting_points.rs`, `insulation.rs`, `element_list.rs`.

| German | English | Meaning |
|---|---|---|
| Element | element | a piece of a wall, floor or roof that is built and put up as one |
| Elementstoß | element joint | the line between two elements |
| Schwerpunkt | centre of gravity | |
| Anschlagpunkt | lifting point | where a sling is fixed |
| Senkrechte Last | vertical load | what a point carries while the element is level |
| Zug in der Schlinge | pull in the sling | more than that, as the sling slants |
| Schieflage | tilt | how far the element hangs out of level |

An element is an assembly (`assemblies-and-views.md`) called after its wall or floor, `Wand 1 / 2`, `Decke 1 / 2`, counted from its start or first edge.
So it has its number, its sheet (`sheet.plans by=assembly`) and its weight in `list.assemblies`. The assembly follows its element: parts come and go, and the
name follows until somebody gives it another one. The crane, the list, the load plan and the sheets use the current assembly name and element number, even when the balance has not changed. One that was taken apart by hand does not come back, and parts in an assembly of the user's own stay there.

### The number of an element

Every element has one number, and it is the same in the element list, on its sheet, on the plans of a group, a storey or a construction, on the ground plan, in the
window, in the 3D view and in the assembly of the element. It is given in one place, `element_numbers.rs` in `frato-session`, by the key of the element, at the end of every step that changes the drawing. What
counts as an element here is what has a row in the element list: a wall or floor that nobody took apart is one, a roof that nobody took apart is none, and neither are the front and the cheeks of a dormer (section 5 says when they count with the element of the roof under them).

1. **No two elements share a number**, equal ones neither. Who loads the lorry ticks off pieces.
2. New elements get the next number that was never given, in the order of assembly (section 5). That order is only the beginning: later the list can have 1, 5, 2.
3. A number stays with its element whatever is added, changed or divided beside it, and is kept in the file.
4. When an element goes and another one comes in the same wall, floor or roof in the same step, that takes the free number, the lowest first. So the piece behind a joint keeps its number when a joint by hand takes the place of one that came by itself. The first piece of a wall that is divided has the number of the wall.
   Any other number that became free does not come back, because it may stand on paper for another piece. Undo brings back the state before, with its numbers.
5. `assembly.edit number=` on the assembly of an element changes the number of the element, and one that another element has is refused with its name. `assembly.number` leaves the elements alone and gives other assemblies numbers that no element has; with `renumber` it numbers the elements anew in the order of assembly from `start`.
6. An assembly is that of an element if it holds more than half of its parts and none of another one, or more than half and has its name: a drawing that was divided by the rules of an older version keeps its assemblies until the wall changes. If somebody renamed it, list, sheets and plans have that name.

**A drawing of an older version** has the numbers only in its assemblies. On opening, each element takes that of its assembly, whether it was put in by hand or given by `assembly.number`. If several elements have the same, that of the oldest assembly (the lowest id) keeps it, and each other one gets the next number
after the highest in the drawing; so does another assembly that has the number of an element. One note names each with the old and the new number and who keeps the old one. `sheet.check` then names every sheet whose number is another one today.

A file may bring anything: a number that is not from 1 to 999 999, one that two elements have (the first by key keeps it), and a key over 200 characters are dropped, and what has none then gets a new one.

**On plans of several elements** the number of the plan is that of the elements on it, `3, 5–8`, and a line below names them: `Elemente mit den Nummern der Elementliste: 3 Wand 1 / 1, …`. The line is missing if none of them
is built to be carried. The ground plan has `Nr. 3` at each. A plan without a whole element has a letter before its number, so that it is taken for none: `B` (`A` in English) for an assembly, `G` for a group, `K` (`C`) for a construction, `S` for a storey.

**Every element has a sheet.** `sheet.plans by=assembly` draws one for each row of the element list, in the order of the list, then one for each outermost assembly that is no element. If parts are chosen, only the plans that contain one of them are drawn. Of more than 20 plans the answer names the number first; after a click the window asks before it draws them, after a typed line it does not. `sheet.check` names each element that no printed sheet shows by itself, `7 Wand 4`, and has the numbers in `elements_without_sheet`. A line names dormers and roofs that are not divided, which are no elements. As long as no element has a sheet it names only those that are built to be carried. The house, a storey or the layers alone do not count as its sheet.

## 1. Where joints lie

There are joints that somebody put (up to 60 in a wall or floor) and further ones wherever the piece between two of them is larger or heavier than allowed. A
piece of length *L* that has to be *n* parts gets joints near *L*/*n*, 2*L*/*n* …, each on the line of the grid of studs or joists nearest to that where nothing is in the way;
*n* is the least number with which all parts can keep to the limits, and the lines are those with which they do and which are nearest to these places.
Where two free lines lie further apart than the limits allow, beside a wide opening or a dormer, what is between them stays larger and has its joints right at these lines. A note names it, and that no joint has room in it. What lies between such pieces is divided by itself, evenly and
with the fewest joints. The limits give a stretch between two joints by hand at most 200 joints; if they need more, there are 200 evenly, and a note says that and nothing else. A joint that was put by hand stays
where it is as long as there is room, or else goes to the nearest free line, also with a note. An element is at least 300 long or wide.

Where neither the command nor a group of details has a limit, the first division takes those of the settings (`settings.md`, "What new constructions are made of").

**`heaviest` is the weight that list and sheet show** (section 5), with insulation, foils and windows and with the densities of the drawing. It is worked out before there are solids, from the timbers before most of their cuts, so it is the same or a little more. Division and joint commands round these weights up to whole kilograms, as the list does. A part of unknown
density counts 420 kg/m³ here and only here, so that joints lie where they always did, and a note says once for which materials; an insulation or foil without a density counts nothing. The joints are found by timbers, boards and windows; what comes on top is weighed when the elements are there. If one is over the limit and has room for a joint, all is divided again by a limit that is smaller by the share
that was missing, at most four times; the division with the fewest elements over the limit counts. What still is over is named with its weight, and the list says `mehr als die erlaubten 2000 kg` / `more than the 2000 kg allowed` of an element whose exact weight is over.
The densities are those from the last time the wall, floor or roof was worked out: another one in the table of materials changes the list at once and the joints with the next change of the construction.

## 2. Walls

`JointRules` of the detail group (`details.md`, section 2): `longest` 12 000, `heaviest` 2000 kg, `studs`, `gap`, `sheet_lap`, `sheet_lap_inside`, `plate_lap`, `windows`. A wall that is drawn with a group is
divided by itself, one without a group after `wall.divide`. In the way of a joint are openings with their studs, corners, tees and nailing bases.

At a joint plates, sheets, battens and noggings end, and the studs of the detail stand on both sides, instead of the grid stud there. Sheets begin anew at every
element. The gable above a level plate is divided for itself. Parts keep their keys as far as they have one place in the wall (studs, openings, corners); the others are
counted within their element.

## 3. Floors

A floor is divided when somebody says so. **Joints run with the joists**, from edge to edge of the floor.

| Rule | Default |
|---|---|
| `widest`, across the joists | 2550, the width of a lorry on the road |
| `longest`, along the joists | 12 000 |
| `heaviest` | 2000 kg |
| `widths` | `even`: as in section 1. `full`: as wide as allowed from the first edge on, and the last two share what is left, so that no narrow strip remains |
| `joists` at a joint | `own`: each element has its edge joist, and the joint lies between the two. `shared`: one joist in the middle of the joint, which belongs to the element before it |
| `sheet_lap` | 0: the sheets on the joists end at the joint. Otherwise those of the element before the joint reach over it by this, and the next ones begin there |

- **In the way:** openings with their trimmers and headers, joists along an edge inside the outline (a joint exactly at such an edge is fine), posts, and
  girders level with the joists. Over a wall that runs with the joists there is room: the joists of the joint lie on it, and it needs no other.
- **Longer than `longest`:** the floor also ends along the middle of a wall or girder under it that carries it over the whole width. The same where the joists would be in
  pieces (`split`, or longer than a timber), because joists that only meet cannot be lifted as one. A girder level with the joists over the whole width
  parts the floor as well; like girders below and posts it belongs to no element. Elements are counted row by row, and a note names the wall or girder.
- Rim, battens and the layers below end at the joint too; sheets begin anew at every element. An element that a recess in the outline cuts in two is two elements.
- Joists of the grid, trimmers and headers keep their keys. New: `j1/joist-left`, `-right` beside joint 1 that somebody put, `e1/…` beside the first one by limits, `j1/joist` if it is
  shared; behind a joint `s1/rim` is `s1/rim/j1`, `a0/r1c2` is `a0/j1/r1c2`, `u0/m1/…` is `u0/j1/m1/…`; in a further row `w3-` (the wall it begins at) or `g1-` stands before that,
  and the second of two elements between the same joints has `.1` behind it.
- What is said of the elements of a floor is said once, like everything about walls.

### Roofs

**An element** is a piece of one slope from the eaves to the ridge: rafters, jack rafters, headers and the rafters beside openings, with all layers. Above and below a break are two. **Not in it**, as they stand before:
plates, purlins, ridge board, hip and valley rafters, collar ties, valley boards, and dormers with their rafters. A roof is divided when somebody says so, or by the group of details it is made with, and only if it has timbers.
Without layers its elements are frames of rafters.

**Joints run up the slope**, square to the eaves. The slopes above each other have the same joints. Those on both sides of a level ridge have them at the same places as long as that keeps to the limits, because their rafters stand
opposite each other (`roof.md`, section 3). Where an opening or a dormer is in the way on one side, each side finds its own joints, and as many as can be stay opposite. A roof without openings has the same ones on both, unless somebody puts a joint on one side alone.

| Rule | Default |
|---|---|
| `widest`, along the eaves | 2550 |
| `longest`, up the slope | 12 000. A slope is not divided across: if it is longer, a note says so |
| `heaviest` | 2000 kg; the heavier of the two slopes counts |
| `widths` | `even` or `full`, as for floors |
| `rafters` at a joint | `own` (default): each element has its edge rafter, and the joint lies between the two. `shared`: one in the middle of the joint, which belongs to the element before it. `between`: the joint lies in the middle between two rafters, which stay as they are |

- **All three** can be chosen for the whole roof and for each joint. A joint with a choice of its own is one that somebody put; whoever gives a choice to one that is there by limits keeps it at its place with that. The others go
  by the roof.
- **Lines** for joints are the places of the rafters, or with `between` the middles between them. With `own` two rafters take the place of the one there; all others keep theirs, so no gap gets wider. A joint that gets another
  choice goes to the nearest free line for it, and the room it needs is that of its own choice.
- **In the way**, each on its own side: openings and dormers with the rafters and headers around them, the rafter at the end of a hipped ridge or under the point of a hipped end, verges and walls. Beside a hip an element ends
  at the side of the hip rafter; one without a rafter of 300 is none, and its layers belong to the next one.
- **Beside an opening.** If the lines leave an element too large in which there is an opening or a dormer, the joint may lie right beside that: with `own` at the outer face of the rafter that carries the headers, which is then the
  last one of its element; with `shared`, beside a dormer or outside of a second trimmer the rafter of the joint stands next to what is there; with `between` the joint lies in the middle of what is left up to the next rafter.
- **What may not be parted.** A joint with a rafter at it puts that in or takes one away on its side. A ridge purlin or a ridge board carries a rafter that has none opposite, so there the sides may differ, and its plumb cut at the
  ridge is the same. Without a timber under the ridge each rafter holds the one opposite, and a collar tie needs one at each end: in such a roof joints with `own` or `shared` lie on both sides at the same places, and a window on one
  side is in the way on the other. Joints with `between` leave all rafters where they are and may differ in every roof. Collar ties belong to no element, so a tie may join rafters of elements that do not lie opposite.
  Purlins, plates and ridge boards stand before and are not changed by any joint.
- **If an element stays too large**, the note names the openings and dormers in it with their sides, says if it is because the rafters stand in pairs, and what would help. That is the window that has to move least along the eaves, by
  whole 10 mm and at most 1000, and where a joint has room then; or, if none helps, the limits with which it could stay. Both are worked out by dividing the roof once more, and only when the note is told. It is said for the first three such elements; chimneys and dormers are not proposed to move.
- **Layers** end at the joint, above and below, and boards and sheets begin anew. With `between` they stand out over the last rafter by half a gap, held by nothing. The gauge of the battens is worked out **once for the whole
  slope**, so rows meet at the joint. Every rafter has its counter batten, also the two at a joint.
- **Two roofs that meet:** each is divided by itself. Where the valley boards lie, the layers of the main roof end as they do without elements.
- **Names** `Dach 1 / 3`, counted side by side and from the left as seen from outside, the lower slope before the upper one. A note says once how many there are on which side.
- **Keys:** `r1/s1/rafter/j1-left`, `-right`, or `j1` if it is shared, with `e1` for the first joint by limits. In the layers the joint stands before the rest: `r1/s1/a0/r1c2` is `r1/s1/a0/j1/r1c2`, `r1/s1/u1/m2/batten3` is
  `r1/s1/u1/j1/m2/batten3`. Before the first joint nothing changes.
- **Sheet:** one view square to the slope, eaves below, and one section up the slope as it is built. The overall size is width × length up the slope × thickness, as the element lies on the lorry, at any pitch.

| Command | Word de / en | Parameters |
|---|---|---|
| `roof.create`, `roof.edit` | | `details`: name of a group, or `ohne` / `none`, as for walls |
| `roof.divide` | dachelemente / roofelements | `elements` or `roof` (default: all roofs); the rules above, among them `rafters` for the whole roof; `detail`: name of another detail for `roof_joint` in the group, `ohne`: the usual one; `remove`: no joints any more, by hand or by limits |
| `roof.joint` | dachstoß / roofjoint | `at`: a click goes to the nearest free line; or `side` and `position` from its left end as seen from outside, as for `roof.opening`; `joint`: the number of one that is moved or changed; `rafters` for this joint, `ohne`: that of the roof; `alone`: only on this side of the ridge; `remove` |
| `detail.rule` | detailregel / detailrule | `situation=roof_joint` with the rules above |

`elemente` with parts of roofs chosen divides those. A joint by hand is kept by its place in the house, so it stays there with another pitch or overhang and goes along when the roof is moved, turned or copied. An opening that is
put on it moves it, with a note.

A drawing of version 0.2.0 or before keeps the elements that its timbers stand in: list, weight, points and assemblies are those of that version (`constructions.md`, section 5). When the roof is worked out anew it is divided as described here, and a note says so.

A joint by hand lies on its side and at the same place on the other one, if it has room there. If not, it is on its own side only, and a note says what is in the way opposite: an opening, a dormer, or another joint. A joint of a side never gives way to one from the other side. `alone` keeps it off the other side in any case, and is refused
where the rafters stand in pairs, but for joints between two rafters. A place without room is refused with what is there: which opening or dormer on which side, the verge, the end of the ridge, a rafter, the end of the slope, or another joint.

**From a group of details** (`details.md`), as the joints of walls:

- A group has one more situation, `roof_joint`, with the values `widest`, `longest`, `heaviest`, `widths` and `rafters` and the defaults above. It is a situation of its own beside `joint`, as a wall has studs there and other limits.
  There may be several details for it; the first is the usual one.
- `details` in `roof.create` and `roof.edit` names the group. A new roof takes the group that is chosen in the drawing if nothing is given. If that has a detail for `roof_joint`, the roof is divided by itself, as a wall is; if not, it
  stays in one piece. A note says so only if the group was named in the command. The groups that ship have none, so nothing changes for whoever does not ask.
- **Which value counts:** the one given in `roof.joint` for this joint, then the one given in `roof.divide`, then the detail chosen with `detail`, then the first detail of the group, then the defaults.
- The roof keeps a copy of the values with id, name and state of the group. If the group changes, the roof stays as it is, the list of constructions says that it has an older state, and `roof.edit` with `details` takes the new one.
  Values given in a command are then replaced and named in a note; joints that somebody put stay, with their own choice.

**Balance.** Four points on two rafters, chosen as on the joists of a floor, in a frame that lies in the slope. A rafter takes a sling if no opening cuts it: it has 0.9 of what the slope is long at its place, so beside a hip or a
valley a short one counts too. An element is lifted in two ways, and both are worked out by the rule of section 5:

- *Lying*, from the lorry: as a floor, on slings of one length.
- *In the pitch*, as it is put down: the two upper slings are shorter. The hook is over the centre of gravity up the slope and over the middle of the points along the eaves, and so high that the flattest sling stands at 60 degrees.
  By how much the upper slings are shorter is said, in whole millimetres. If somebody put the points and the lengths differ in another way, it is said for each point.
  That difference is what the slings are *meant to differ* by, and the longest is at least as long as there. On longer ones that differ by the same the element hangs flatter, up to about 3 degrees at 30 degrees of pitch; the numbers
  hold for all of them, and how far it leans out of the pitch at most is said.

Points hold an element if they do so in both ways. A proposal takes points whose loads are known in both, or if there are none, any that hold it. If the loads of one way are not known, none stands at the points, and the lines say why.
A window in the roof is not in the weight, as nobody knows what it weighs, and that is said.

**Both are shown**, each with its name, `in der Dachneigung` / `in the pitch` and `liegend` / `lying`. That way comes first in which a sling has to pull most, and the pitch if both are equal:

- *Window and sheet*, in the lines below: for each way the vertical loads, the pulls and the tilt, and in the pitch by how much the upper slings are shorter.
- *At the point* in the 3D view and on the sheet there is room for one number: the greater pull of this point and which way it is, `1: Zug 202 kg geneigt`, `2: Zug 179 kg liegend`.
- *Loading list*: the columns for loads, pull and tilt have the first way, with a column before them that names it, and the same four columns again have the other one. The column with the name
  and the last four are empty for walls and floors, and a list without any roof does not have them. Roof elements lie, like floors, and stand after the walls and floors, roof by roof.
- `element.lift` works on rafters as on joists. It is refused if the points do not hold the element in both ways. Who points at a floor does not mean the roof over it.

**By hand.** Gable of 10 000 × 8000, 30 degrees, overhang 500, verge 400, `tiles`, all timber at 420 kg/m³: 10 800 along the eaves, 5196.15 up the slope, rafters at 40 and every 765.71 (`roof.md`, section 8).

- 10 800 / 2550 gives 5 elements. Near 2160, 4320, 6480 and 8640 lie the rafters 2337.1, 4634.3, 6165.7 and 8462.9: widths 2337.1, 2297.1, 1531.4, 2297.1, 2337.1. 15 - 4 + 8 = 19 rafters on each side.
  With `between` the joints are at 1954.3, 4251.4, 6548.6 and 8845.7: 1954.3, three of 2297.1, 1954.3.
- 16 rows of battens at 322.53 as without joints, 345.6 m on both sides.
- The second element has rafters at 2377.1, 3102.9, 3868.6 and 4594.3: 4 × 5196.15 × 200 × 80 = 139.7 kg before the birdsmouths, less than 0.1 kg each; boards 2297.1 × 5196.15 × 24 = 120.3; a membrane of 1 mm at 960 kg/m³ 11.5;
  counter battens 4 × 5210.59 × 50 × 30 = 13.1; battens 16 × 2297.1 × 50 × 30 = 23.2. Together 307.7 kg, centre 2583 up the slope and 32.5 below the upper edge of the rafters.
- Its points are on 3102.9 and 3868.6, a quarter of 5311.6 below and above the centre, 1327.9; the rafter is longer than the slope by its plumb cut. Lying: the hook is √(382.9² + 1327.9²) × tan 60° = 2393.7 over the points. Held level two across
  from each other carry 153.9 kg each and pull 177.7. With slings that differ by 10 mm it is 154.2 and 178.1 as it hangs, and it leans by 0.9° across the rafters and 0.2° along them.
- In the pitch: seen from above the lower points are 1166.3 before the hook and the upper ones 1133.7 behind it, 382.9 to both sides. The hook is 2072.6 over the upper points and 3400.5 over the lower ones: slings of 2393.2 and
  3615.2, the upper ones 1222 shorter, the lower ones at 70.2 degrees. At most 189.5 kg straight down and 201.4 kg of pull below, 154.0 and 177.7 above, over all lengths from there and 10 mm between them. On endless slings the points are 1222 apart in
  height and not 1327.9: arcsin (1222 / 2655.8) = 27.4°, and with 10 mm between them 27.1°, 2.9° flatter. Another program that looks for the highest place of the hook with a solver gives the same, 201.41 and 178.09.
  So the window says: `In der Dachneigung, obere Schlingen 1222 mm kürzer: senkrecht höchstens 1: 190 kg, 2: 155 kg, 3: 190 kg, 4: 155 kg; Zug höchstens 1: 202 kg, 2: 178 kg, 3: 202 kg, 4: 178 kg; Abweichung von der Neigung bis 0,7° längs der Traufe
  und 2,9° die Schräge hinauf`, and then `Liegend: senkrecht höchstens 155 kg je Punkt; Zug höchstens 179 kg je Punkt; Schieflage bis 0,9° quer zu den Sparren und 0,2° längs`. At the points stand 202 below and 179 above.
- With 200 of wool of 30 kg/m³ between the rafters: 4000 - 120 inside of the plate are 4480.2 up the slope, × (2297.1 - 4 × 80) × 200 = 1.7716 m³ or 53.1 kg more.
- Hipped, the same at 45 degrees with an overhang of 500: 11 000 along the long eaves, the ridge from 4500 to 6500, rafters every 750 outside of that and every 666.7 between. Four joints would leave 3500 between 3750 and 7250, as 4500 and
  6500 are not free. Five lie at 1500, 3750, 5166.7 (or 5833.3, which is as near), 7250 and 9500: no element is wider than 2250.

- A window behind from 3000 to 3800, measured from the verge, cuts the rafter at 3102.9 and hangs in 2337.1 and 3868.6. Without lines beside it nothing is free between 1571.4 and 4634.3, 3062.9. The joint goes to 2297.1, the outer face of
  2337.1, and as that does as well in front, both sides have 2297.1, 4634.3, 6165.7 and 8462.9.
- With elements of 2000 and a second window in front from 4300 to 5100, which hangs in 3868.6 and 5400, each side has its own joints. Without a ridge purlin nothing is free on both from 2297.1 to 5440, and 3142.9 stay.

**Not made:** joints across the slope; elements of dormers by themselves; layers that lap over a joint; a group made from a roof with
`detail.save`; strips that close the joint and the ridge on the site; how elements are held to each other and to the purlins.

**Decided:**

1. *At a joint* `own` is the default: every element is stiff by itself, its sheets and battens end on timber, and nothing hangs free on the lorry. It costs one more rafter at every joint. `shared` saves it, but the next element has an
   open edge until it lies; `between` needs no timber and leaves the layers without support at both edges. All three can be chosen, for a roof and for a joint. No public source was found that names the usual way.
2. *A group of details* can carry the choice.
3. *Both ways of lifting* are worked out and shown, the greater one first.
4. *The same joints on both sides of a level ridge* where both can have them, as every rafter keeps its pair and the elements of both sides are alike. If one side cannot, being small enough counts more, unless the rafters need each other.

## 4. Commands

| Id | Word de / en | Parameters |
|---|---|---|
| `wall.divide`, `wall.joint` | elemente, elementstoß / elements, elementjoint | `details.md`, section 3. `elemente` with parts of floors chosen divides those, and all floors if there is no wall |
| `floor.divide` | deckenelemente / floorelements | `elements` or `floor` (default: all floors); the rules of section 3; `remove`: in one piece again. Answers with the elements |
| `floor.joint` | deckenstoß / floorjoint | `at`: a click goes to the nearest free line of the joists; or `floor` and `position`, measured from the first edge and kept as it is or refused; `joint`: the number of one that is moved; `remove` |
| `element.lift` | anschlagpunkt / liftingpoint | `at`: the nearest lifting point of the element there goes to the stud or joist at this place; `point`: another one than the nearest; `remove`: back to the proposal, for the element at `at` or for all |
| `list.export` | elementliste / elementlist | `layout=elements`, `path`, `group`, `storey`, `language`. The window shows the same list |

**On change** everything is worked out again. Joints by hand stay where they are in the house when the edge of a floor moves, and go along when the floor is moved. The list of
constructions shows the elements below their wall or floor; a joint is moved there by typing where its element begins. Undo takes back joints, parts and assemblies in one step.

## 5. Balance

A wall or floor that is not taken apart is one element here; a roof has none then. The window and the sheet show the balance of what is carried: elements, a wall or floor with rules for them that is small enough
to stay one, and one whose points somebody put, also when these gave way to the proposal. Any other wall or floor in one piece has its points where it is delivered as an element: in the list, on the load plan and on its sheet of `by=assembly`, all from the same balance. Its plan as a construction has only its weight and what that leaves out.

**Weight and centre of gravity:** for each part the volume and the middle of its exact solid, with cuts, times the density that the lists weigh with. A part without a solid counts with its closed surface or its raw timber and is named (`file-interop.md`, volume without a solid). If the density of a part, a sheet, a timber or a window put in in the workshop is not known,
the element has **no weight, no centre and no proposal**. `element.lift` is refused; it names one of the parts by its number, the material and the line that enters the density, and window, list and sheet say the same in place of the weight. Points by hand stay in the drawing without loads, and the sheet says that they were put by hand and are not checked. It has the experimental line there too. A part without a material gets the line that gives it one. The weight never stands without what it leaves out: window, sheet, list and the answer of the command take both from one place (`Balance::lines`, `Balance::remarks`). The plans and sheets of loads name the same gaps from the same data (`Gaps`). A command that changes the weight of an element with points by hand by 1 kg or 1 % says the old and the new weight and the greatest load and pull now, once for all elements (`Session::say_new_weights`); opening a file does not. All loads are rounded **up**, to whole
kilograms and in data to a tenth. Also:

| What | Counts |
|---|---|
| Insulation as a layer without parts (`Membrane`) between two layers that have parts in the element | if its material is in the table: the room that the layer has in the element, which is that of the list to order (`lists.md`) |
| Any other such layer between them, a foil or plaster | if its material is in the table: over the area of the sheets or boards of the nearest layer that has some, with its own thickness, or the room it has if the element is without any |
| Such a layer outside of them or without a known material | not; the list, the window and the sheet name it. Air is not named |
| What a drawn detail has across a joint, and an upper plate with joints of its own | not: it is put on when both elements stand, and belongs to none |
| Girders of a floor | between the joists: with the element they end in, or with a floor in one piece. One that parts the floor, and girders and posts under it, belong to no element |
| Insulation between studs, joists, rafters or battens | if the layer names it with a material in the table (`ständer 160 C24 + Mineralwolle`, `lattung 40 + Mineralwolle`, `between` of a floor or roof): the room between the outer lines of the element that the finished timbers leave, openings taken away, also those timbers that belong to no element. What it weighs is said. A material that is not in the table is named, and air is nothing. If nobody said what lies there, it is said that it is missing |
| Windows and doors in the openings of the element, every one where timbers divide an opening | yes, as they are usually put in in the workshop. How many they are and what they weigh is said, and that it is an estimate: frames by their volume (a frame that is only called wood as softwood, C24; one of another material without a density leaves the element without a weight), a pane as 12 mm of glass, handles not, and the box of a roller shutter only if its material is known; the note names both. With `windows=site` they do not count, which is said too. The greatest weight of an element holds for the same |
| A loose part put into an assembly | The innermost assembly containing the entire element is its own. If none contains it all, use the assembly that gives it its name and number (section 1). Loose parts in that assembly or its subassemblies go along, including an otherwise unassigned ridge purlin. Parts already carried by another element stay there. A girder and posts left out of a whole floor do not go along. Neither do parts in an outer delivery assembly or loose parts shared by several elements. In a shared element assembly a dormer goes with the element under it; in an outer delivery it stays out. |
| A dormer | with all that is in it if all its parts are in the assembly of the element. If only some are, these count. An element that has all of it need not be the one under it: then it says over which one the dormer stands, and no other element names it as missing. When the roof is divided anew or the dormer moves, what of it is in the assembly of the element under it goes into that of the element under it then; what somebody put to another element stays there. If that element is gone, a note says that the dormer belongs to none. Otherwise not: nothing says whether it is lifted along. The element under it, the one with most of the rafters that its opening touches, names it with its weight, or with that of the rest that is in no element: parts, insulation and layers inside. Its window is never in it, which is said, and so is whatever has no density |
| Screws, nails, plates and other fittings | not, and that is always said |

**Proposal.** A wall gets two points on its top plates, each over a stud that stands through from the foot: not on a lintel, and with a plate on its very head. The point is on the uppermost of the plates
that lie on that head one on the other. So there is none over a post under a purlin, and none on the higher plate beside a step. A floor gets four on the top of its joists, two each on two joists that run from end to end (at least 0.9
of the length). Of all pairs of studs or joists on both sides of the centre the one counts whose middle is nearest to it; the distance is a share of the length (width) of the element, and half of what the pair is less than 0.35 or more than 0.7
of it apart is added. Of equal ones the pair is taken that is nearest to half the length apart. Along the joists the points lie a quarter of the shorter one's length before and behind the centre of gravity, nearer if one of them ends before that. So
they are the corners of a rectangle.

*If no rectangle holds,* as at a hip, where one rafter ends far below the other, the two on each timber are looked for by themselves: at every twelfth of its length, at least 200 apart, the centre of gravity between the line through the lower ones and the line through the upper ones. Those that have it in their middle come first, and of
these the ones furthest apart: the best 12 on each of the five best pairs of timbers.

*If nothing holds,* the reason is named: fewer than two timbers take a sling; all of them lie on one side of the centre of gravity; or there are timbers on both sides, but no four places that hold the element in every way it is lifted. Points by hand are taken wherever they hold it, also where the program found none.

**Solid timber.** A point, proposed or by hand, needs timber under it in the finished solid. The stud or joist is one piece and still has 0.9 of its length, and a column half as thick as the timber is filled to 95 %: from 5 under the point to 100 into
the joist (at most half its height) or 100 below the head of the stud, with the plates between. Otherwise the next pair counts. A timber without any cut is not looked at.

**Distance.** Two points are at least 200 apart. A point belongs to a timber whose middle is up to 100 from it (*By hand* below), so nearer than twice that two points may be one, and each would show a part of what that one carries.

**What is assumed.** One hook, a sling of its own for each point, and slings of one length that stand at 60 degrees to the horizontal **or steeper** at every point while the element lies level. Slings of one length still differ: **each of them may be up to 10 mm longer than any other**, whether it is taut or slack.
Which length somebody takes and which sling is the longer one is not known, and longer ones do not always pull less. So every number at a point is **the most** over all of that, from the shortest slings that fit up to endlessly long ones (10 km is as good). The centre of gravity has to lie between the points in plan, or they are refused. That goes for a centre right at their edge or over one of them too, though it may hang steadily there: with the element level one point would have no load. The message says so and tells to move the points outwards.

*The shortest length* counts for the longest of the slings: no set is looked at in which the longest is shorter than this, but the others may be up to 10 mm shorter still. It is twice the radius of the smallest circle around the points in plan, as one of them is at least that far beside the hook. For two points at different heights it is also at least their distance in plan + the difference in height / tan 60°.

**How it hangs.** The element turns until its centre of gravity is as far below the hook as the slings let it. Seen from the element the hook *h* goes as far from the centre as it can inside the balls around the points, each as large as its sling is long. One, two or three slings are taut then, or more, and the others reach.

- One, two or three taut slings are in balance if the line from the hook to the centre goes through their point, the line between their points or the triangle. The pulls are the parts into which the weight along that line falls along the slings. None may be negative.
- If that line meets the points **above** the centre, no other place is as far from the centre, so there is no other such position on these slings.
- If it meets them **below** the centre, the element stays up only on three taut slings. On two it turns over. Then other positions can be beside this one.

**All slings at once.** Let each be between *l* and *l* + 10 long. The first *l* is the shortest length less 10. That all of them are so short is looked at as well, though the longest may not be; it is on the safe side by 0.2 % at most. All places of the hook together are a small patch for each *l*, and a pull is greatest at a corner of it. At a corner two limits count: a sling is *l* or *l* + 10 long while it is taut, or one of three is just going slack.
On such a corner everything about the hook is linear but one root: it is *a* + *b* *l* ± *c* √(*q*(*l*)), with *q* a square of *l*. Whether another sling reaches, and whether one goes slack, is a sum of the same kind, so the lengths at which this changes are the roots of a square: they are worked out and not searched for.
Every corner is looked at at each of these lengths and at 25 more between the shortest and the longest, with every set of slings that can be taut there. That the most is at a corner is not proved but counted: over more than 1200 random layouts, with the slings in steps of 3.3 mm, no pull between the corners was more than 0.03 % higher.

**One position, or no numbers.** On all these slings the element must have exactly one upright position. The number of positions changes only where the element turns over: it hangs from three slings with the centre above their points, and one of them goes slack; or where it comes to hang on its side. Neither may be possible with any of the slings, and with one length the positions are counted.
A position that is only just held does not count: all this has to be so with the centre of gravity **1 mm higher** too. Right in the plane of the points nothing brings the element back, and a millimetre above it can turn over; so it is unsteady from 1 mm below that plane on, if it is so above. The weights are not known better than that.
**Upright** means for all that hangs level that the hook is higher than the centre of gravity. An element of a roof in its pitch is upright if the hook is on the outer side of the plane of its points, where the slings leave it. On the other side the slings would run through the wood. From a pitch of 45° on that is what counts: the position mirrored at the plane of the points has its hook above the centre too, though nothing can hang like that.
So the pitch alone never makes an element turn over. What does is where the centre lies square to the plane of the points. Below that plane it has one position at any pitch that a roof can have. From 1 mm below to 1 mm above it can turn over at 30° and more, and without numbers it stays from a height above the plane on that gets smaller with the pitch. For points 800 apart and 2600 up the slope, with the centre at 0.55 and 0.6 of these: 178 mm at 30°, 127 at 40°, 108 at 45°, 91 at 50°, 62 at 60°, 37 at 70°. Lower than that but above the plane there are numbers with the warning below. With the points on the rafters and usual layers the centre is some 30 mm below the plane.
Otherwise the points are shown **without any load or tilt**, with the sentence that the centre of gravity lies above them or hardly below, that the element can turn over, and what to do. A centre above the points alone is no reason. But over the crossing of the diagonals of four points it always is: the element tips from one side of a diagonal to the other. A proposal takes such points only if there are no others.

**Centre above the points.** If it has one position but the centre lies above the plane of the three points that carry it in one of the positions that were looked at, the loads are shown with a warning in the window, on the sheet and in the list: it hangs steadily only as long as nobody pushes it. The lean always stands beside, also above 5°.

**Meant to differ.** The calculation takes a length for each sling as it is meant to be; the 10 mm come on top, and all may be longer by the same. For walls and floors all are equal. An element of a roof in its pitch hangs on different ones (section 3). Nobody
can enter them yet.

**How exact.** 21 000 random layouts of an independent recalculation, walls and floors, usual ones, narrow ones and ones with the centre above the points, each on seven sets of slings, four of them with the longest as short as it may be: no pull and no load is more than 0.02 % above what is shown, and none of the layouts with numbers has two upright positions or none.

**Vertical load** of a point, **at most**: what its sling carries straight down as the element hangs, or what comes to the point while the element is held level and any three of four points (or two) carry it. These loads do not come all at once, so together they are more than the weight.

**Pull.** What the sling of a point has to hold **at most**: as the element hangs, or the level load / sin 60°, that is 1.155 of it. Both are rounded up.

**Out of level**, at most: along and across. Points at different heights hang askew on slings of one length, the more the longer these are; then the window says that slings of different length would hang it more level. Across a wall it turns about the line through its two points, so layers on
one side let it lean.

**One for all.** If the points lie at very different heights, or close together over a deep centre, one of them can come to carry the whole weight with the other slings slack. Then they are shown **without any load or tilt**, with the sentence why, and that whoever lifts has to work out the forces. A proposal takes such points only if there are no others.
Between two points at one height that takes a distance × the way of the centre from the point / its depth of less than 10 mm. Unequal distances from the hook are no reason to say nothing: which slings are slack then is worked out.

**By hand.** All points of an element are kept as places in the house. They count as long as each is within 100 of the middle of a timber that takes a sling and all of them hold the element. They go along when the wall or floor is moved.
When a change takes a timber away, or moves the centre of gravity beside the points, or cuts the timber away under a point, they are dropped in the same step and the proposal counts again; a note names the element and the places. A wall or floor in one piece keeps a mark that it is carried, so window and sheet show that proposal, until `remove`. For that a command waits for the solids if there are points by hand in the
drawing. A file with another number of points than two for a wall and four for a floor (or none, which is that mark), or with an element twice, is not read as a wall or floor.
It is experimental, a planning aid and no proof of strength, to be checked by a professional; the window, the sheet of the element and the manual say so, with one hook, slings that are equal to 10 mm and 60 degrees or steeper as what it assumes.

**Where distances begin.** Every distance in an element is counted from the timber that the tape is put on, not from the drawn line, a joint or a layer that stands out: the list, the window, the sheet and the answer of `element.lift` take it from one place (`Session::measured_from`, `Balance::distances`).
In a floor and a roof each of the two distances begins at **a corner of a finished timber**: the solids are asked for their corners, so a cut at a valley or by hand, a joint or a notch counts like the end that was drawn. A wall begins where its plate or sill was worked out to end; a cut by hand there does not move the `0`.

| Element | Start | Counted |
|---|---|---|
| Wall | the end of its uppermost plate, which carries the slings. If a plate of them slopes, the end of the sill; without both, the first timber | along the wall as it was drawn; up from its foot |
| Floor | the first corner of all its timbers without the layers. A rim in front of the joists counts | across the joists × along them |
| Roof | the lower left corner of its rafters at their upper edge, seen from outside | along the eaves × up the slope |

Beside a valley or a slanting edge the first timber may end further back than another one, and no timber has a corner at the left and at the foremost end at once. Then the two distances begin at two corners, and the text says so: along the eaves from the left edge of the first rafter, up the slope from the foot of the lowest one; in a floor
across the joists from the first timber, along them from the foremost end.

The sheet marks the start with `0`, a line across it and an arrow the way it is counted, in each view that does not look along that way; the 3D view has a `0` there. Where there are two starts each has its own `0`, on the sheet with one arrow each. Points are kept as places in the house, so no point ever moved because of this.

**Kept.** What an element weighs, its box and its points are kept until something they are worked out from is another one: a part of it, a timber beside its insulation, a density, a layer, a window, the points by hand or the greatest weight. The room that timbers leave in the insulation is worked out from their planes
if a timber is cut by planes only, which is what the kernel gives too, and by the kernel otherwise.

An element stays behind if it has built parts of its own and all of them are existing or demolished. The load plan and list name new parts of its kit left behind, even if nothing travels. An auxiliary frame alone does not keep a new bar off the lorry. A cut through a timber keeps both pieces in its assembly. Without an assembly, a loose piece is not attributed to an element by saw history or by shape. Both before and after reopening, the list and the load plan name unassigned timbers outside constructions with the same nonempty group and name as an element part. Existing and demolished parts already omitted are not named again.

Each element knows which loose parts in its assembly or the enclosing delivery are not carried, even if it holds only part of the element. The list and the load plan name them once by part number, even for a selection or if an element has no weight. Warnings come before these names. Give the first five with their weights, then the remaining count and their total weight, saying if any weights are unknown. This holds on paper too.

**The list** says under its last line what the loads and pulls hold for: one hook, a sling of its own for each point, one length to 10 mm, 60 degrees or steeper. It has a line for each element in the order of assembly: by the height of its foot, walls before floors, then by wall or floor, and roofs last. It begins with the number of the element. Where there are no lifting points the cell says why, as the sheet does: `keine: weniger als zwei Ständer von unten bis zum Rähm`. Length, height or width and thickness are those of the box around its solids, layers included, and the headings say so, `Länge mit allen Schichten`; the sheet of the frame says that its sizes are those of the timbers. It marks what a usual lorry does not
take: longer than 13 600, lying wider than 2550, standing higher than 2800 (4.00 m less 1.20 m under the load). For this check the longer side of a lying element runs along the platform, as in the load plan. The size columns keep the axes of the element.

## 6. Values by hand

- Floor 8000 × 5000, joists 80 × 240 at 625 along the 5000, OSB 22. *n* = 4 (8000 / 2550). Near 2000, 4000, 6000 lie 1875, 3750 and 6250: elements 1875, 1875, 2500, 1750.
  The first has joists with their middles at 40, 625, 1250 and 1835: 4 × 0.08 × 0.24 × 5 = 0.384 m³ × 420 = 161.3 kg; sheets 1.875 × 5 × 0.022 × 600 = 123.8 kg; together 285.0 kg.
- An opening from 2600 to 3600 with trimmers takes 2520 to 3680, and a joint 80 on each side: 2500, 3125 and 3750 are not free, 1875 and 4375 are.
- The same floor 16 000 long over a wall at 8000: two rows of 8000.
- Its last element: joists at 6290, 6875, 7500, 7960, mean 7156.25, 161.28 kg; sheets 115.5 kg at 7125: centre at 7143.2 and (161.28 × 120 + 115.5 × 251) / 276.78 = 174.7 above the underside.
  Points on the joists 6875 and 7500 (middle 7187.5, 44.3 beside it), 1250 before and behind the middle. Shares 57.1 % and 42.9 %, and with four equal slings half of each per point.
  With one sling of the joist 7500 slack the other has all of its side, 42.9 %, 118.8 kg and / sin 60° = 137.1; across from it on the joist 6875 is a half, 138.4 kg and / sin 60° = 159.8, and 7.1 % on the third. As it hangs it is 119.0 and 137.8 kg, and 138.7. With slings that differ by 10 mm it is 119.5 and 138.6 kg, and 139.1 and 160.2.
  Hook √(312.5² + 1250²) × tan 60° = 2231.7 over the points, these 240 above the underside: atan(44.3 / 2297.0) = 1.1°. A sling 10 longer on one joist turns it by 10 / 625 = 0.9° more, 2.1° in all, and one before or behind by 10 / 2500 = 0.2°.
- 1000 kg on points at (0, 0), (0, 2000), (1000, 0), (1000, 3000), centre at (200, 1400) and 300 below them. Slings of 4472.1 from the first, second and fourth meet at (2000, 1000, 3873), only 4123.1 from the third,
  which is slack. They pull 506.0, 202.3 and 347.9 kg.
- 1000 kg on points on rafters 800 apart, 2600 up a slope of 45°, centre at 420 and 1400 and 33 below their plane. The upper slings are 1762 shorter. The lower points have at most 639.2 kg straight down and 669.9 pull, the upper ones 525.7 and 606.2, and it hangs up to 2.9° out of the pitch. At 60° it is
  693.9, 713.1, 525.9, 606.2 and 4.3°, at 70° 728.6, 741.1, 526.2, 606.2 and 5.6°.
- 1000 kg on two points of which the second is 2000 beside the first and 250 above it, centre 660 beside the first and 1000 below it: level 670 and 330 kg. On long slings the line between them turns level, by atan 0.125 = 7.1°, and the second has
  (660 × 2000 − 1000 × 250) / (2000² + 250²) = 26.3 %. So the first carries up to 736.6 kg. If the second sling is 10 longer the line turns by 0.3° more, the centre goes 5 aside, and it is 739.3 kg and 7.4°.
- 1000 kg on (0, 0) and (900, −350), centre 100 beside the first and 2800 below it. On slings of 4000 they pull 107.5 and 895.4 kg. On long ones the second would have (100 × 900 + 2800 × 350) / (900² + 350²) = 1.15 of it: it carries everything, and no load is shown.
- 1000 kg on two points 2000 apart at one height, centre 1200 below their middle: 500 kg each. If one sling is 10 longer, the line between them turns by 10 / 2000, the centre goes 6 aside, and the other point has 500 + 1000 × 6 / 2000 = 503 kg.
- 500 kg on (0, 0), (248.7, 0), (248.7, 5398) and (0, 5398), centre at (77.8, 3950.8) and 722.7 below them: a floor only 25 cm wide. With slings of 5406.4 of which the last is 10 longer the third pulls 255.8 kg, on equal ones at most 190.
- A floor 1250 × 4000 of joists 80 × 240 at 40, 625 and 1210 with slabs 60 of 2000 kg/m³ on top: 150 kg at 270 and 24.2 kg at 120 per metre, centre 249.2 up, 9.2 above the points and over the crossing of their diagonals: it can turn over, and no load is shown.
- A wall 4000 × 2500 of studs 60 × 160, one plate below and two above, mineral wool 100 and OSB 15 outside: 74.8 + 48.4 + 30 + 90 = 243.2 kg, centre at 2043.3, 1317.7 high, 85.4 beside the middle of the
  studs. Studs 1250 and 3125: 57.7 % and 42.3 %, 140.3 and 102.9 kg; atan(144.2 / 2806.1) = 2.9° along and atan(85.4 / 1182.3) = 4.1° across. Pull level 162.0 and 118.8, as it hangs 152.7 and 127.8: 162.0 and 127.8 kg.
  The second sling is 30° + 2.9° out of plumb then: 127.8 × cos 32.9° = 107.2 kg straight down, and 107.3 on slings that are a little longer.
  If a sling is 10 longer, it turns by 10 / 1875 = 0.3° more, 3.2° in all on slings of 1875 and 1865, and the centre goes 10 × 1182.3 / 1875 = 6.3 aside: 243.2 × 6.3 / 1875 = 0.8 kg more at the other point, 141.2 kg. The second one has 107.7 kg and pulls 128.2.
- The same wall with mineral wool of 30 kg/m³ between the studs: 1.6 m³ less 0.2934 m³ of timber leaves 1.3066 m³ or 39.2 kg, together 282.4 kg, centre at 2034.6, 1304.1 high and 73.6 beside the middle of the studs.
- 500 kg on (0, 0) and (200, 8.66), centre 50 beside the first and 300 below it. The shortest length is 200 + 8.66 / tan 60° = 205. Slings of 205 and 195 both stand at 60°, with the hook at (102.5, 177.5), and the second pulls 232.3 kg.
- A square with its corners 1000 from the middle and the centre in the middle at the height of the points: two slings across from each other hold it in any position, and no load is shown. 5 mm lower it is steady.

## 7. Sources

- Width 2.55 m, height 4.00 m, single vehicle 12.00 m, articulated vehicle 15.50 or 16.50 m: [§ 32 StVZO](https://www.gesetze-im-internet.de/stvzo_2012/__32.html). Curtain trailer 13.62 × 2.48 × 2.67 m inside:
  [DSV](https://www.dsv.com/de-de/unsere-loesungen/transportarten/landtransport/anhaengergroessen/planenauflieger).
- The instructions for assembly have to name weight and lifting points of timber elements: [BG BAU, C 362](https://www.bgbau.de/fileadmin/Medien-Objekte/Medien/Bausteine/c_362/c_362.pdf).
- Lifting points symmetric to the centre of gravity; slings at 60 degrees or steeper: [Stora Enso](https://storaenso.com/-/media/documents/download-center/documents/product-brochures/wood-products/clt-lifting-guideline_de.pdf),
  [Mayr-Melnhof](https://www.mm-holz.com/fileadmin/Bilder/Service/Broschueren/MM_crosslam_Betriebsanleitung_f%C3%BCr_Lastaufnahmemittel_20250428.pdf).
- 2000 kg: as for walls, `details.md`, section 5. A quarter of the length, 0.35 and 0.7, 200 between two points, 10 mm between slings of one length, 1.20 m under the load and 12 mm of glass are our own choice.

## 8. Limits and open points

- **Drawings of older versions** keep the elements that their timbers stand in, with weight and points, until the wall, floor or roof is worked out anew (`constructions.md`, section 5). A divided wall or floor from a file that does not say what its elements are gets no weight and no points if the rules have changed since: a missing number is safer than one that is not certain.
- To be closed before the rules for dividing roofs change again: a divided roof whose file has no list of its elements that can be used gets the elements of today without a word, and their numbers would then not fit its timbers.
- A material that is changed in such a wall or floor may leave it uncertain too, if nobody can say which of its layers it means.
- A floor cannot be divided along the joists between two girders level with them that end inside the floor. No joints by hand across the joists.
- Elements of a floor lie side by side without a gap. Whoever wants room for assembly makes the floor narrower.
- 60 joints by hand in a floor, 200 by limits between two of them, 1000 assemblies in a drawing.
- Two points for a wall and four for a floor or a roof; no spreader beam, no flatter slings, none that somebody means to be of different length and none that even out. Whether timbers, plates and fixings hold the load is not worked out.
