# Groups of construction details

Our own words. Sources: `workflows.md` 3.11 (points 6 and 7), `wall.md`, trade practice, and for the three groups that ship
those in section 5. A user keeps groups of details and says with which group a wall is built.

## 1. Words and data

- **Detail group** ("Detailgruppe"): a name, an **id of its own** (made once, kept through renaming, export and copies), a number of its
  state (1, 2, 3 …, one more with every change), a remark, build-ups if wanted (one for outer and one for inner walls), rules for the
  whole wall (those of `wall.frame`, but not where a grid begins), and details for situations.
- **Situation** ("Stelle"): `end` free wall end, `corner`, `inner_corner` (the bodies overlap), `tee`, `window`, `door`, `joint`
  between elements, `foot`, `head`.
- **Detail**: a name and either values (**by rules**, section 2) or parts (**drawn**, section 4). A situation may have several; the
  first is the usual one, another one can be chosen for one place.

**A wall keeps what it was built with:** a copy of the values, and id, name and state of its group. So a drawing
is the same wherever it is opened, and nothing changes because a group did. `Wall` gets `details` (values by situation, each may
be missing), `group` (id, name, state, the names of the rules that were changed since, and which of the two build-ups it has) and
`start_detail`, `end_detail`; `Opening` gets `detail`. Drawn details are kept once per set of walls, by the
fingerprint of their content, and walls name them by it.

Which value counts: the one given in the command, then the detail chosen for this place, then the first detail of the group, then
the rules of the wall as in `wall.md`. A wall without a group is built exactly as today.

**Outer or inner wall.** A new wall gets the build-up that `build_up` names, `outer` or `inner`, from its group. If nothing is said, a wall
that ends at the side of another one from the room, or at an inner wall, is an inner wall, and a note says so the first time. When a wall
gets another group, a build-up that came from a group follows; layers of its own stay, and a note says how to change them. So a house
is drawn with one group, and `walldata` with another name changes all of it.

**Where groups live.** In the drawing (`detail_groups` in `model.json` with `groups` and the id of the `chosen` one, left out when empty; an entry that cannot be used is
dropped) and in the profile of the user (folder `details`, one file `NAME.fratodetails` each). A group is copied into the drawing as
soon as a wall uses it. The folder is handed to the session (`Session::set_detail_folder`); without one, as in tests, on the
command line and for agents, there is no profile. Agents that work in the open window can use what is kept there but not change it
(`Session::allow_keeping_details`).

- A group that is made here goes into the drawing, as a step of undo, and into the profile. A change goes into the profile too if the
  group is there already, by its id, or if it changes one that ships. The file before it stays as `.bak`. Undo does not touch the
  profile, but a state that was undone in this drawing does not count here any more, and the next change gets a number above it.
- A group that came with a drawing or a file of somebody else stays in the drawing until the user keeps it: `detail.save` with
  its name alone. Opening a drawing never writes to the profile.
- **The same id** in both places: the higher state counts, with equal states the drawing. **The same name with another id** is another
  group: the drawing keeps its own, the profile is not touched, and the list says of each where it is; the one of the profile is
  then called `NAME (Profil)`, and taken into the drawing it is `NAME (2)` there.
- The groups that ship have fixed ids and state 0, so a user's own state of one always goes before it.

## 2. Details by rules

| Situation | Values (default: as today) |
|---|---|
| `end` | `studs` 1 (0 to 3), `gap` 0 between them |
| `corner` | `runs`: `first` drawn (default), `longer`, `shorter`; of the wall that runs through: `studs`, `gap` as at an end; `base`, the nailing base for the lining in the corner: `upright` (default), `flat` (a stud with its wide side along the wall, against the face of the room), `none`; `reach` 30: how far it reaches past the corner into the room |
| `inner_corner` | `base`: `pair` (default; `none` if the wall has `corner_nailing` off), `flat`, `noggings`; `reach` 30; both as at a tee |
| `tee` | behind the wall that ends here `base`: `pair` (default: two studs behind the edges of its framing), `flat` (one, on the face where it ends), `noggings` (flat ones between the next studs, every `every` 600), `none`; `reach` 30 on each side: so much the sheets in both corners have to nail on |
| `window`, `door` | `kings` 1 (0 to 3) and `jacks` 1 (0 to 3) on each side, `lintel`: `on_edge` (default), `flat`; `lintel_width`, `lintel_height`, `lintel_pieces`, `sill_thickness`, `cripples`, and for doors `plate_through` no (the bottom plate stays until the wall stands) |
| `foot`, `head` | `pieces` 1 and 2 (0 to 3, at the head at least 1), `thickness` 60, `material` |
| `joint` | `longest` 12 000, `heaviest` 2000 kg (0: no limit), `studs` 1 (1 to 3) on each side, `gap` 0 between them; `sheet_lap` 0: the layers outside of the framing reach over the joint by this on one side and stay back on the other; `sheet_lap_inside` 0: the same for the layers inside of it (section 2a); `plate_lap` 0: the upper top plate has its joints this far beside the others and is put on when the walls stand; `windows` `workshop`: windows and doors count in the weight of an element, or `site`: they are put in when the wall stands |

| `roof_joint` | `widest` 2550, `longest` 12 000, `heaviest` 2000 kg (0: no limit), `widths` `even`, `full`; `rafters` `own`, `shared`, `between`: how a roof is taken apart (`elements.md`, section 3). None of the groups that ship has it |

How the window sits in the opening (gap, place in the depth of the wall, ends of the layers, reveal boards, sills) is the matter of
`window.md`. The group keeps those rules for its details for `window` and `door` in the list `built_in`: `situation`, `detail` (the
name) and `rules`, a `frato_window::Installation` as it is. Section 5 there says when windows take them.

A nailing base that would run into the end stud lies against it. What finds no room beside an opening is left out, as in `wall.md`.
At a corner the wall that runs through decides, at a tee the wall that is hit. If two walls give different answers to `runs`, that of
the wall first in the list counts; `runs_through` given for a wall goes before both.

**Elements.** How a wall is divided by the rules for `joint`, what stands at a joint and how the elements are named is in `elements.md`. The limits come from the detail of
the group, so a wall that is drawn with a group is divided by itself. A wall without a group is not, until `wall.divide` gives it the limits.

### 2a. Sheets that lap over the joint of two elements

What is done (a carpenter's answer, December 2026): two elements are held together by the OSB on the **inside** of the framing. At the joint it stands over
by 27 on one element and stays back by the same on the other. On the site it is fastened there every 70, with staples or with ring nails of 2.1
(`sheathing-fasteners.md`, section 2). Nothing here proves that the joint holds.

- **Two values, one for each side:** `sheet_lap` for the layers outside of the framing, as ever, and `sheet_lap_inside` for those inside of it; 0 to 300 each. A drawing without the second
  one has it at 0, and every part stays as it was. "Inside" is the side on which the build-up begins, the room.
- **Who stands over:** the element before the joint, in the direction in which the wall was drawn, on both sides of the framing. The next one stays back by the same, so together
  the sheets cover the wall once. Whoever wants it the other way round draws the wall from the other end; a wall that is mirrored keeps which of its elements it is.
- **All layers of the side move,** not only the sheet on the framing: an installation layer with its battens, the boards on it, and what fills it. If they kept the joint, those of the
  next element would lie over the strip that has to go behind them, and the elements could not be put side by side. A membrane is no part and has no edge to move. What lies before the
  sheet there hides the row of the site: such a layer is left off at the joint, or put on, when the row is driven.
- **On wood.** The edge has to lie on a stud of the next element with 10 or more on each side, for the row of the one sheet and for that of the other. With 27 on a stud of 60 it does: the strip
  is 27 wide and its row lies in the middle, 13.5 from the edge of the sheet and as much from that of the stud, and 33 are left for the next sheet, whose row has 16.5 on both sides. If no
  stud lies there, or the lap is as wide as the stud, a note says it with the wall, the place of the joint, the side and the lap. The sheets are made all the same.
- **At the ends of a wall** nothing laps: the first and the last element end there as the corner or the free end has it. No element laps by more than half of the next one.
- **Corners, tees, openings:** a joint keeps clear of them by its studs (`elements.md`, section 1). A lap that is wider than these can reach into an opening beside the joint; the
  sheet is cut out around it like any other, and the note above says that its edge lies on no stud.
- **A gap between elements** does not exist in the model: they touch. The lap is measured from the joint.
- **Length:** the larger lap of the two counts in `longest` and in the length that is told, that of the inside only if the wall has layers there. The sheet belongs to the element that carries it, with its weight.
- **Floors** have their own `sheet_lap` for the sheets on the joists, and roofs have none (`elements.md`). Both stay as they are.

**Screws between elements.** The details for `joint`, `corner`, `inner_corner`, `tee`, `foot` and `head` also take the values `screw`, `screw_head`, `screw_spacing`, `screw_ends`, `screw_rows`, `screw_staggered`, `screw_from`, `screw_bore` and
`screw_made`, and there is a situation `on_wall` (a wall that stands on a wall) that has nothing else: `element-screws.md`, section 2. None of the groups that ship has a rule for screws.

**Roofs** take nothing else from a group. A new roof takes the one that is chosen in the drawing, but only if that has a detail for `roof_joint`; which value counts is in `elements.md`, section 3. A detail for it has no picture and cannot be
drawn, walls never get it, and `detail.save` leaves it as it is.

## 3. Commands and what happens on change

| Id | Word de / en | Parameters |
|---|---|---|
| `wall.create`, `wall.edit` | | `details`: name of a group, or `ohne` / `none` (the rules by situation go, those of `wall.frame` stay). New walls take the group that is chosen in the drawing if nothing is given, and one of its build-ups if `layers` is not given |
| `wall.edit` | | `start_detail`, `end_detail`: name of the detail at this end |
| `wall.opening` | | `detail`: name of the detail for this window or door |
| `wall.divide` | elemente / elements | `elements` or `wall` (default: all walls); the values of `joint`; `detail`: name of another detail for joints in the group, `ohne`: the usual one; `remove`: no joints any more, by hand or by limits |
| `roof.create`, `roof.edit` | | `details`: name of a group, or `ohne` / `none`: the limits go too, and joints that somebody put stay |
| `roof.divide` | dachelemente / roofelements | the values of `roof_joint`; `detail`: name of another detail for it in the group, `ohne`: the usual one |
| `wall.joint` | elementstoß / elementjoint | `at` (a point goes to the nearest free line of the grid) or `wall` and `position` (kept as it is, or refused); `joint`: the number of one that is moved; `remove` |
| `detail.choose` | detailgruppe / detailgroup | `name`: new walls are built with it |
| `detail.save` | detailsmerken / keepdetails | `name` alone: a group of the drawing goes into the profile. With `wall` or `elements` of one wall: its rules and layers become a group, or the next state of that group. `new_name`, `note`, `layers`, `inner_layers` |
| `detail.rule` | detailregel / detailrule | `name`, `situation`, `detail` (default: the first; a new name adds one), the values of section 2; `usual` (puts it first), `remove` |
| `wall.screws` | elementschrauben / elementscrews | the rules for screws of these walls, changed or read back, see `element-screws.md` |
| `detail.delete` | detailgruppeweg / dropdetails | `name` |
| `file.export_details`, `file.import_details` | detailsausgeben / writedetails, detailseinlesen / readdetails | `path`, `names` |
| `detail.sample`, `detail.part`, `detail.draw` | detailmuster, teilregel, detailzeichnen / detailsample, partrule, drawdetail | see section 4 |

- **A group is changed:** walls stay as they are. The answer says how many walls still have an older state; the list of constructions shows it
  at each. `wall.edit` with `details=NAME` takes the new state, by the mechanism of `constructions.md`: parts keep element and number, handwork stays.
- **`wall.frame` on a wall with a group** changes this wall in all its details that have the value, and the list says "changed" beside the group. Taking the
  group again takes its values again, and a note says which rules of the wall it replaced.
- **What the group does not say.** Its detail for joints with nothing but the limits that every group begins with, a missing rule for screws and a detail that it no longer has say nothing. One rule decides then about division, joint values and screws, by where the value of the wall came from:

  | the wall has it | the same group is given again | another group is given |
  |---|---|---|
  | by hand, for this wall or place | stays | stays |
  | from its group | follows: it goes | stays |
  | from an earlier group | stays | stays |

  What goes is told with wall and number, and which walls are in one piece now. What stays is told with the lines that take it away; the same group in the same state changes and says nothing. A value of its own in the group, or its own rule for the screws of that situation, always replaces the one of the wall, and a note names what was by hand. A detail chosen for one place counts as by hand.
  The mark of the group at the wall keeps where it came from (`changed`): the name of the value by hand, `screws/corner` and `no_screws/corner` for screws given or taken off by hand, `kept/` before a name for what came from an earlier group; only that last kind is not "changed" in the lists. Drawings of 0.7.0 do not have it for screws, and not for a division by nothing but the usual limits: there it counts as by hand.
  `details=ohne` takes all of it, the division too, and tells all of it. Joints that somebody put stay. Screws taken off on purpose (`screw=none`) stay off.
- **Roofs** do the same with their joints: `roof.edit` with `details=NAME` takes the new state, a value given with `roof.divide` is by hand, and a note names what was replaced, what goes and what stays. A group that is named and says nothing about roofs
  leaves a roof in one piece that was not taken apart before, with a note.
- **A group is renamed:** its walls call it by the new name when they take it again. **Deleted:** they keep their values and the old name.
- **Nothing for a situation:** the usual rules do it; one note names group and situations, when a wall first comes into one.
- **A file from a colleague** is read into the drawing. With an id that is there the higher state counts, and a note says which that is.

**In the window.** Drawing a wall offers the chosen group in the command line, and the names of all groups when the question is open. The
list of constructions says at every wall which group it has and whether it is of an older state or changed, and its fields give it
another one. Below a wall stand its elements with place, length and weight; a joint is moved by typing where its element begins. The list "Detailgruppen" shows the groups on the left and, of the one that is picked, a small picture of every detail
and the values of the detail that is clicked. The pictures come from walls that are really built with the detail
(`CommandHost::detail_pictures`): corners, tees and ends cut level at 1300 and seen from above, openings from the room, foot and head
cut across the wall.

## 4. Drawn details

For a corner, a window, a door and a joint between elements. `detail.sample` puts up a short wall that is built with a detail (or the user takes a wall that is there). There he draws, moves
and deletes ordinary timbers and boards. `detail.draw` takes what the framing has at that place, and everything of the user's own within 600 mm of it, and keeps
it as a detail of the group, by default as the usual one. Which place is meant: the number that is given, the place of the chosen timbers, the last sample.

**Every part has six sides, and each side is held by a line of the place at a distance.** Along the wall: the edges of the opening and its middle, or at a corner the faces
of the other wall and of its framing, or the joint; up: foot, top of the bottom plate, sill, lintel (upper edge of the opening), underside of the top plates, top; across: the faces
of the wall, of its framing and of every layer. The program finds them itself:

1. A part that has both sides of a direction on lines (1 mm) **stretches** between them.
2. In the direction in which it can grow, a timber in its length and a sheet in its two long sides, it stretches between the lines nearest to its two sides if
   they are not the same: a lintel that lies on studs beside the opening is held by both edges.
3. Otherwise it keeps its size and **shifts** with one line: the one a side lies on, the middle if the part is there, or the nearest.

`detail.part` says it differently: `stretch`, `shift` (the nearest line), `near` and `far` (the lower or left, the upper or right one), `middle`; `repeat` with `every` or
`pieces` repeats a part as far as the opposite line, at the same distance from it, with the last gap smaller or all equal.

**The answer says of every part how it is held,** in one sentence: "stretches between the lower edge of the opening and …", "stays 40 left of the left edge". So a wrong
guess is seen at once and not at the tenth wall. The detail keeps the lines as they were in the drawing, so this can be said and changed without the sample.

**Left and right** are as seen from the room, whichever way a wall was drawn. A corner has the parts of both walls, each held in its own; `along` begins where the base
lines cross.

**Fitting.** The parts by rules of the framing layer give way: at an opening kings, jacks, lintel and sill, at a corner the end and corner studs of both walls. Plates are
made as always; what is drawn into a plate cuts it through, on a slope too and also if it only dips into it, and an upright that is held by the foot or the top of the wall goes through it. What is drawn into the depth of a layer, at an opening, a corner or a
joint, takes its own room out of the layer and nothing more, but through the whole depth of the layer, also if it is thinner: a patch on a post leaves the rest of the post covered. Studs of the grid keep clear of the drawn ones, and short ones fill what is left above and below
(`cripples`). An untouched sample builds what the rules build. Where two parts overlap both stay, and a note names them. A part without any height left is not made, as with
a high window; one without length or depth is refused with place and name. At a corner that is not square the rules build, with a note.

**The place itself** is built with the detail at once if its walls have the group: what the user added belongs to the wall then, and nothing done by hand to the timbers there
counts any more, as the detail has it. So nothing is there twice, and the sample is the place to go on drawing. Taken again under the same name, a part that is as the detail
made it keeps its number, how it is held and how it is repeated; one that was moved or resized keeps its number and is held anew; what was deleted is gone.
A sample, a wall whose name begins with "Sample" or "Muster", follows every change of its group at once: other walls wait until they are told.

**Windows** (`window.md`) stand in an opening with a drawn detail as in any other, one in every field that drawn timbers leave: their parts are theirs and never become parts of the detail. A detail that is taken at an
opening with a window in it keeps how that window is built in (`built_in`).

**At a joint** a part belongs to the element on whose side it lies. One that lies across the joint is put on when both stand: it belongs to no element, is in no assembly and
has no part in their weights. Both elements leave its room free, in the plates and in every layer. Under an edge that slopes the height of each part is the lowest over its whole length along the wall, and an upright
timber between the plates is cut to them, also across the joint. A group without a detail for joints gets one with the usual limits when one is drawn. The room that a joint needs on each side is what the drawn parts take up on the wider one.

Left out so far, and said when the detail is taken: parts that slant, round timbers, bodies, joints and cuts. Not in the first version: which of two parts cuts the other, and
parts that are missing at the start or the end.

## 5. The groups that ship

Sizes are usual ones and no structural proof. The manual says that they have to be checked.

| Name | Build-up | Details |
|---|---|---|
| Holzrahmen 160 / Timber frame 160 | as `outer`; inner walls as Innenwand 120 | corner `flat`, tee `pair` reaching 30, one king and one jack, lintel 2 × 60/160 on edge |
| Holzrahmen 200 / Timber frame 200 | OSB 18, studs 200, wood fibre board 35, counter battens 40; inner walls as Innenwand 120 | saves timber: corner `flat`, tee `noggings` 600, lintel 2 × 60/200, door plate through |
| Innenwand 120 / Inner wall 120 | gypsum 12.5, studs 120, gypsum 12.5 | corner and tee `pair`, one top plate, lintel 1 × 60/120 flat |

All three divide walls at 12 000 mm and 2000 kg, with one stud on each side of the joint and everything in one line: the elements are screwed together stud to stud, and
no part has to be put on afterwards. All three lay a timber of 60 x 60 beside the bottom plate where the wall stands on a floor of timber (`element-screws.md`, section 11). The two for outer walls have a second detail, "Elementstoß versetzt" / "Lapped joint": the sheets inside reach over the joint by
27 and are fastened to the neighbour's stud on the site (section 2a), the layers outside end at the joint; the upper top plate has its joints 600 beside the others and ties the elements together. Both have their
stiffening sheet inside. One that has it outside would have the 27 there. Until version 0.6.0 this detail had 30 outside and nothing inside; drawings that hold it so keep it.

Sources: the lap of 27 on the inside: a carpenter's answer, December 2026; grid 62.5 cm, outer studs 60/200 and 60/240, inner 60/120, OSB 20 inside, wood fibre 20 to 60 outside:
<https://www.baunetzwissen.de/holz/fachwissen/holzbausysteme/tafelbau-rahmenbau-6983558>; OSB 18, C24, wood fibre 25:
<https://www.bauprofessor.de/holzrahmenbauwand/>; corner with a stud lying flat as backing, noggings behind a tee:
<https://www.greenbuildingadvisor.com/articles/dept/building-science/three-easy-and-essential-advanced-framing-techniques>; what may be carried on the
road without a permit: § 32 StVZO.
Joints: end studs of neighbouring panels nailed to each other, sheathing that overlaps the neighbour, the second top plate put on across the joint:
<https://www.finehomebuilding.com/membership/pdf/17022/021169068.pdf>; joints of the two top plates at least 24 in. (about 600 mm) apart:
<https://www.jlconline.com/how-to/framing/wall-framing/wall-framing-field-guide>. `reach`, the size of lintels, 12 000 mm and 2000 kg are our own choice: the
length is that of a single vehicle there, and the weight stays below the 2500 kg that a small fast-erecting crane lifts at most, close to its mast
(<https://www.liebherr.com/de-de/p/657152-3815557>). A crane carries less further out, so whoever builds sets both by his own truck and crane.

## 6. Limits

100 groups in a drawing and in the profile, 20 details per situation, 200 parts in a drawn detail, 60 joints in a wall, names of 1 to 80 characters in one line without
`/ \ : * ? " < > |`, files up to 8 MiB. Everything read from a file or the profile is checked like the parameters of a command.

## 7. Values by hand for the tests

Wall 1 from 0;0 to 6000;0, wall 2 from 6000;0 to 6000;4000, height 2500, only framing 160, bodies outside; wall 1 runs through.

- Its framing reaches to 6160, the end stud is at 6100 to 6160. `base=flat` with `reach` 40: a stud 160 along the wall from 5960 would end at 6120, in
  the end stud. So it lies against it, from 5940 to 6100, 60 deep on the side of the room. Length 2500 - 60 - 2 × 60 = 2320.
- Window 1200 wide at 1500, `jacks` 2, `kings` 1: jacks at 1380 to 1440 and 1440 to 1500, lintel from 1380 to 2820 = 1440 long, king at 1320 to 1380.
- Tee: wall 3 (framing only, 100) ends at wall 1 with its framing at 3000 to 3100. `pair` with `reach` 30: studs at 2970 to 3030 and 3070 to 3130.
- `head` with one piece: studs 2380 long. `foot` with 2 pieces of 40: studs start at 80.
- Wall of 14 000 with `longest` 6000: 3 parts, 4666.7 each. Nearest grid lines 4375 and 9375 (15 × 625); elements 4375, 5000, 4625. With `longest` 12 000: 2 parts, joint near 7000 at 6875.
- Wall of 8000 x 2700, OSB 15 inside, studs of 60, joint at 4375, `sheet_lap_inside` 27. The edge lies at 4402. The sheets of 1250 begin at the start and anew at the joint: the one before the joint from 3750 to
  4402 is 652 wide, the one behind it from 4402 to 5625 is 1223. Without the lap they are 625 and 1250. The edge has 27 of the stud from 4375 to 4435 on one side and 33 on the other. With 55 it has 5 on one side,
  and that is told.
- Drawn window, sample 1200 × 1200 in framing 160, a board 24 × 160 lining the left edge, full height of the opening. In a window 900 × 1400 in
  framing 200: 24 thick, at the left edge, 1400 long, 200 deep; a stud drawn 60 wide 40 beside the edge stays 60 wide and 40 beside it.

## 8. A user's details from a `.3dc`, later

`cadwork-file.md` section 8 says what such a catalogue is: ordinary parts around an origin. It would take: reading the attributes that hold the rules of a part (not known yet
where they are; they are among those passed on with number and name), a map from them to section 4, and the user saying which situation it is.
Only on the user's machine, nothing of it in the repository.
