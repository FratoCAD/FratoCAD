# Screws between elements, by rule

Walls, floors and gables that are built as elements are screwed to each other on the site. One rule for each situation says how; the rows follow from it
and from the timbers that are really there. **All values are presets that can be changed. They prove nothing**: loads and strength are not looked at, and every answer and list says so.

Marks: **P** published, **C** a carpenter's answer, December 2026, **O** our own choice. Words: the *first* timber is the one on the side of the head, the *second* the one that holds the thread. *d* is the diameter.

## 1. What was decided, and why

| Decision | Reason |
|---|---|
| A row is one ordinary `JointParams::Fastener` with `limited`, axes and number of places. No new kind of joint | bores, BTLx, IFC, hardware list, collision check and plans know it already |
| The rows are **not** joints of the recipe (`Built::joints`). A step of its own, `element_screws.rs` in `frato-session`, works them out at the end of every change, as `element_numbers.rs` does for numbers | a wall and the floor below it are two constructions, and a recipe names only its own parts; the length comes from the timbers in the drawing, also from those moved by hand; what opens and compares older drawings (`former.rs`, `partly.rs`, `by_hand`) stays untouched |
| The rule stands in `frato_wall::Details` | walls, detail groups, files of details and copies carry it by themselves |
| The rows of a wall on a floor belong to the rules of the upper wall, those of a floor on a wall to the lower wall | so floors need no rule and no group of their own |
| Length, tip and hold are those of `fasteners.md`, section "Length" | one rule for all screws of the drawing |
| "Changed by hand" is noted by the command that changes it, not found by comparing | a row also moves because its timbers do; a comparison cannot tell the two apart |

## 2. The rule

`Details::screws`: a map from situation to `ScrewRule`, left out of the file when empty. No entry means no rows. Situations that take one: `joint`, `corner`, `inner_corner`, `tee`, `foot`, `on_wall`, `head`.
A gable that stands on the level plate as a part of its own (`gable_apart`) goes by `foot`: it is a bottom plate that stands on timber, so it needs no situation of its own.
`foot` is a wall that stands on a floor. A wall that stands directly on another wall, with the floor hung in between, is `on_wall`: it is held in another way, so it has a rule of its own. Which of the two it is follows for each piece of the bottom plate from what is below it.

| Value | Word | Limits | Preset | Source |
|---|---|---|---|---|
| diameter, with length if wanted | `screw` | 4 to 12, 40 to 600; `usual`: size and head of the preset; `none` | see below; without a length the program finds it | |
| head | `screw_head` | `countersunk`, `flange` | see below | |
| largest spacing | `screw_spacing` | 50 to 2000 | see below | |
| distance from the ends of the common stretch | `screw_ends` | 30 to 1000 | 150 | O; at least 12d up to d = 12, the largest end distance of EN 1995-1-1, table 8.2 for bored holes (P) |
| rows | `screw_rows` | 1, 2 | 1 | O |
| second row between the places of the first | `screw_staggered` | yes, no | yes | O: less splitting along one fibre |
| side of the head | `screw_from` | `usual`, `other` | `usual`, see section 3 | O |
| bores | `screw_bore` | `none`, `first`, `both` | `first` above 6 mm, else `none` | O |
| where it is driven | `screw_made` | `site`, `workshop` | `site` | O |

**Presets by situation.** They stand in one table in the code.

| Situation | Screw | Head | Spacing | By itself | Source |
|---|---|---|---|---|---|
| `corner`, `inner_corner` | 10 | wide flange | 450 | yes | C |
| `foot` | 8 x 120 | wide flange | 350 | no | C: nobody screws down through the plate; a timber beside the wall holds it. Whoever names it gets these values |
| `tee`, `head` | 8 | countersunk | 500 | yes | O: no public source names one |
| `joint` | 8 | countersunk | 500 | no | C: no screws, the sheet that stands over and the floor above hold it; the values O |
| `on_wall` | 8 | countersunk | 500 | no | C: no screws, held like the joint; the values O |

- "By itself: no" means: who sets a rule without naming a situation gets none there, and the answer says so in one sentence: `Joints, walls on floors and walls on walls get no screws by preset: other things hold them. Whoever wants some names the situation.` Who names `joint`, `foot` or `on_wall` gets the values of the table.
- A timber of 60 x 60 inside beside the wall, level with the bottom plate, on the raw floor and screwed to both, is what holds a wall on its floor (C). It has values of its own: section 11.
- **A given length stays as it is.** 8 x 120 through a plate of 60 and a sheet of 22 leaves 38 in the rim: less than the usual 6d = 48, more than the least 4d = 32, so it is told. Where less than 4d is left, or the tip comes closer than 1d to the far side, there is no row, told with both numbers. It is never made longer without a word.
- **Head.** `countersunk` (Senkkopf) or `flange` (Tellerkopf, a wide flange). It is part of the article: a 10 x 120 with a wide flange is another one than without, in the hardware list, the site list and every name. A wide flange lies on the wood and needs no countersink. A fastener says its head only if somebody named it: `fastener.create` and `joint.edit` take `screw_head` too, and a screw
  without it stays as it was, in the file and in the lists.
- `first`: the first timber gets a hole of *d* (`thread_hole` 0). It marks the place, and only one element has to be bored exactly. `both` adds the hole for the thread, 0.7 d. EN 1995-1-1, 10.4.5 asks for `both` above 6 mm (P);
  many approvals of screws do without, so the answer says it once: `Above 6 mm the second timber needs a bore as well, unless the approval of the screw says otherwise.`
- Which value counts is the order of `details.md`, section 1. None of the groups that ship gets a rule for the situations above. So no drawing and no new wall has these rows until somebody asks; only the timber of section 11 comes by itself.
- A drawn detail for a joint or a corner takes the rule as well; the drawn timbers count like all others.

### Typed

    detailregel "Mein Haus" Elementstoß screw=8 screw_spacing=500 screw_ends=150
    elementschrauben Wand1 joint screw=8x110 screw_rows=2
    elementschrauben Wand1 corner screw=10x120 screw_head=flange

- `detail.rule` gets the values above for the seven situations. Walls take them as they take every state of a group, with `wall.edit details=NAME`.
- New command `wall.screws`, words `elementschrauben` / `elementscrews`, group of the walls, one undo step. `elements` or `wall` (default: all walls), `situation` (default: all that get screws by preset or have a rule), the values above. It changes the rule of these walls, as
  `wall.frame` does, and the group then says "changed". `screw=none` takes the rule off. `follow=yes` gives rows changed or deleted by hand back to the rule: all of these walls, those of one `situation`, or only the row with the number `joint`. Without a value it changes nothing and reads back rules, rows and remarks.
- Situation without rule and any value given: the others come from the presets of that situation. `screw=10` without a length means that the program finds it. Both commands refuse a value outside its limits with the limits.

Answer: `Joint, 2 places: 12 screws 8 x 110, spacing up to 444. On the site. Presets, not a proof.` /
`Elementstoß, 2 Stellen: 12 Schrauben 8 x 110, Abstand bis 444. Auf der Baustelle. Vorgaben, kein Nachweis.`

### In the window

In the list "Detailgruppen", below the values of the detail that is clicked: a switch "Verschrauben" / "Screw together" and, when on, the nine fields.
The fields of a wall have one line for each situation that has a rule, with the screw as it is typed (`8x110`, `ohne`), and a button that begins `wall.screws` in the command line, which asks for the rest. A row that is clicked says
`by the rule for the joint of Süd` or `changed by hand`, with a button "Follow the rule again". No button in the toolbar: it is full.

## 3. Which timbers, and where the axis runs

| Situation | First timber (`usual`) | Second timber | Axis | `other` |
|---|---|---|---|---|
| joint | stud at the end of the element before the joint | stud at the start of the next one | along the wall | from the next element |
| corner, inner corner | end stud of the wall that butts | upright of the wall that runs through | along the wall that butts | from outside through the wall that runs through |
| corner that is halved | end stud of the wall with the lower number | end stud of the other | along the first wall | the other way round |
| tee | end stud of the wall that ends there | upright or nogging of the wall that is hit | along the wall that ends | through the wall that is hit |
| foot | bottom plate | timber of the floor below: rim, joist, blocking | straight down | from below |
| on_wall | bottom plate | upper top plate of the wall below | straight down | from below |
| head | rim, joist or blocking of the floor above | upper top plate | straight down, from the top of the sheet | from below through the plates |

`usual` goes through the thinner timber (60), so screws stay short.

**Each row finds its pair by itself.** No step and no key takes for granted that a situation has one pair only: `foot` may ask for two rows with other timbers one day, and then neither the rule nor the file has to change its form.

**Step 1, candidates.** Junctions, elements and roles come from the plans (`WallOutput::junctions`, `segments`, keys of the parts); place and shape of each timber from the model as it is now, with its end cuts, without bores and notches. Only timbers of walls and floors
count, hidden or not; auxiliary ones do not. A timber that somebody added is never screwed, but it can be in the way.

**Step 2, the pair.** The axis has to run square to the side of the first timber where the head sits. The second timber is what the axis meets next. Of several at a corner or tee the one with the widest *run* (step 4) counts, also if the thread has only 4d there; with equal ones that nearest to the middle of the first timber, then the lower key.
- Studs of one joint that stand side by side (`studs` 2 or 3) are gone through as well and belong to the row. So do timbers that fill the tip of an oblique corner.
- Sheets, battens and air between, as the lining of the wall behind a tee or the sheet of a floor, are passed: they add to the length, are no element of the joint and get no bore, as on the site nothing there fits to the millimetre. The remark names the thickness. More than 100 between: no row, told.
- Air that no layer explains may be 5 at most; else the timbers do not touch: no row, told.
- Between the axis and the square to the second timber may be at most 45 degrees; else no row, told.

**Step 3, the stretch.** What both timbers have in common along the row, each only where it has its full section, less `screw_ends` at both ends. Walls of unlike height give the height of the lower one, a sloping top plate the lower side of the stud. At `foot` every piece of the bottom plate has its own stretch: elements, doors and
tips end it. Where the wall is longer than the floor, or than the wall below, the length of plate without a timber for the row is told, from stretches of `screw_spacing` on. Where a door has its plate through, there are no screws, as that piece is sawn out later. A stretch without any length after that gets one screw in its middle if it is at least 24 d long, else none, told.

**Step 4, the place across.** In whole millimetres from the middle of the timber that runs along the row: every line that keeps 3d to the edges of both timbers, 12d to an end where one of them lies across, and on which the program finds a length by `fasteners.md` (thread 6d, at least 4d, tip 1d inside). The longest unbroken run of such lines counts, first of those with 6d. One row stands in its middle, also on half a millimetre.
Two rows stand at a quarter and three quarters of it; if they come closer than 4d, there is one row, told. The 3d are the least distance to an unloaded edge in EN 1995-1-1, table 8.2 for bored holes (P). No run: no row, told, with the width that is there and the width that is needed. If the angle at which the timbers meet is the reason, the angle is told.

**Step 5, along the row.** `n = ceil(L / screw_spacing − 0.001)`, at least 1: *n* equal spacings, *n* + 1 places. A staggered second row has *n* places in the middle of these spacings, another one the same *n* + 1.
- **Timbers across** (a plate over joists, a stud before noggings): the middles of the timbers are the places. From the first on, always the furthest that is no further than the spacing, or else the next one. The end distance is 12d there. If something is in the way over a joist, the place goes aside on it, 3d from its edge at most.
  Each run of equal steps is one joint. A step larger than `screw_spacing` is told.

**Step 6, what is in the way** of a place, all O:
- another fastener or bore in one of the timbers, by rule or by hand, a hole for cables too: between the axes less than both radii and 1d;
- an upright, a nogging or another timber beside the head: closer than 20 to the axis, within the length of the screw and 150 for the driver;
- an opening: seen by its studs, sill and lintel, which are timbers beside the head.

If an end of the stretch is blocked, it moves inwards to the next free millimetre. Then *n* goes up by one, five times at most, until all places are free, but no closer than 12d. If that does not help, the stretch is parted at the first thing in the way, and each piece is a row by itself; one shorter than 12d gets a single screw in its middle. More than `screw_spacing` without a screw beside such a thing is told, between two pieces as well as at the ends. Rows are worked out in the order `head`, `joint`, `inner_corner`, `corner`, `tee`,
`foot`, `on_wall`, then by key; each keeps clear of those before it. Staples and nails of the sheathing are not looked at; the list says so once.

**Oblique corners.** The same steps. At a corner halved for a turn of *w* the axis meets the joint at *w*/2 off the square, at most 30.25 degrees. Where one wall runs through, it is |90 − *w*|, so below a turn of 45 and above one of 135 degrees there is no row, told.

**Too near an end** is a lack of its own (`AtEnd`), not one of width: `only 40 from the end of #12, 72 are needed`. Every lack that is told has less than it needs.

**Nothing is invented.** If a timber is missing, too narrow or too thin, there is no row, and the remark says which wall and situation, what is missing, and the line that helps, such as
`Tee of Wand 5 at Süd: the studs behind it cover its end stud by 30 only, 48 are needed. “detailregel … T-Stoß base=flat” puts one stud there.` With the rule of the groups that ship `pair` and `reach` 30 this is always so at a tee.
A wall on a slab of concrete has no timber below; that is said once for all such walls.

## 4. Order of work

- **Driven from the bay.** At `usual` the head sits in the bay beside the joint, and somebody has to reach it when the elements stand. If the layers next to the framing close that bay on both sides, the sheets in front of the row have to stay off until it is driven: those on the side of the room (O: outside the
  element is mostly finished). The answer says it once for each wall: `6 sheets of Süd have to stay open until the elements are screwed; the site list names them.` Nothing changes in the elements, their weight or the sheets; the layer "on the site" is another package.
- With `other` at a corner the head sits outside, on the framing. Then the outer layers in front of it are named.
- `foot` and `on_wall` need the bay above the plate, `head` is driven before the wall above stands. At `head` the axis begins on the sheet of the floor.
- **Bores belong to the element that has the timber**, and are made in the workshop, also for rows that are driven on the site: they are on the sheet of the part and in its BTLx data like all others. The screws are not.
- **`made`** stands at each row. The site list has the rows of both kinds in two blocks, "Auf der Baustelle" and "In der Werkstatt". Rows drawn by hand say nothing about it and are not in this list.
- The rows are in no element: they do not count in its weight, its centre or its assembly.

**Site list.** Command `list.element_screws`, words `montageliste` / `sitelist`, one of the lists of `list.export`, where the window shows it beside the others, and a sheet in the file with all lists if there is a row. One line for each row: joint number, situation, both elements by number and name, screw, number, spacing, first timber (`model.called(id)`), side of the head,
what is bored, what has to stay open, "by hand", remark. Below it the sum for each screw. Head: `Presets, not a proof. Without staples and nails of the sheathing.` `list.hardware` counts the screws like all others; without a rule it stays as it is to the last digit.
The two elements are those the rule was worked out for: that of the first timber, and that on the other side. At `head` these are the floor and the wall under it, whatever further sheets and joists the row goes through; where it goes through several elements of a divided floor, the first of them is named.

## 5. What is kept when

**Key of a row**: what it is, not where. Wall and floor numbers are those of the constructions.

| Situation | Key |
|---|---|
| joint | `joint/w1/j2`, `joint/w1/a1` (by limits), in a gable `joint/w1/g/a1` |
| corner, inner corner | `corner/w1-end/w2-start`, the lower wall first |
| tee | `tee/w5-start/w1` |
| foot, on_wall, head | `foot/w1/2`, `on_wall/w1/2`, `head/w1/2`: pieces counted from the start of the wall; `foot/w1/g/1` for a gable |

Behind it `/r2` for the second row, `/p2` for the second piece of a parted one.

`Doc::element_screws` keeps for each key: the joint (`JointId`), `made`, the situation, the place on the wall (of a joint by limits its distance from the start, of a piece of a plate from where to where it lies), and the state `rule`, `by_hand` or `deleted`. **The step at the end of a change** works out all rows, and by key: the same values, nothing happens; other values, `replace_joint` under the same id;
no row any more, the joint goes; a new row, a new joint. So a row keeps its number, and a label in a plan (`j<joint>`) stays at it, also if its joint moves or the spacing changes. It runs inside the same undo step, after `prune` and before `place_bores`.

| What happens | Rows |
|---|---|
| wall moved, turned, stretched, raised; joint, door or window moved; stud moved by hand; cable bore added | worked out anew, same joint numbers |
| `joint.edit` on a row | state `by_hand`: from then on it is a row like any drawn by hand and follows its timbers (`fasteners.md`, "Moving", "When a timber goes"). The rule makes none in its place, nor any other in the same two timbers on the same line beside it. Remarks about the rest of the place are told as ever |
| `joint.delete`, `edit.delete` on a row | state `deleted`: none comes back. If the situation itself goes, the mark goes too |
| a timber of a `by_hand` row goes | as `rows1` does it; if the joint goes, the mark goes and the rule sets its row again, told |
| rule changed, group taken again | rows of the rule anew; those by hand stay, and the answer names them with the line `elementschrauben … follow=yes`. A row that was left from before counts again |
| rule taken off | its rows go; those by hand stay, and the answer names them. They stay on the site list, so it has the same number of screws as `list.hardware`; `follow=yes` leaves them alone as long as there is no rule |
| row switched off (`joint.edit enabled=no`) | by hand, and counted nowhere |
| element divided anew | joints by hand keep theirs. Those by limits are counted, so `a2` may be another place: the row goes there, and a mark `deleted` for a place more than 300 from its old one is dropped, told. A changed row stays with its two timbers: if these are the joint now, it is the row there, told with its number |
| pieces of a plate numbered anew: a door comes, goes or moves | a mark at `foot`, `on_wall` or `head` hangs on the place: it goes to the piece that covers most of the old one, one mark for each piece. If there is none, it is dropped, told. A changed row stays where it is in the world and holds the piece that lies there now |
| whole walls copied, taken from another drawing, pasted | the rule goes along; keys get the new numbers, copied joints and marks go with them. A corner whose other wall was not copied has no row |
| mirrored, tipped, dissolved into parts | what is left are plain parts, and the rows are plain joints at them, as they are; said in the note that is there today |
| undo, redo | the state is part of the drawing |
| two walls part or meet | rows go or come with the corner |

**Numbers of parts.** A bore changes the part. So the studs at a joint are no longer equal to other end studs, and they get another production number by the rules of `list.number`. Printed sheets are named by `sheet.check` as after any change. The answer of a command that sets the first rows says how many parts got bores. With `screw_bore=none` no part changes.

**What is told, and when.** Remarks are compared before and after a change; only new ones are notes, gathered by situation, with every place by name. As long as they are true, `model.check` has them as kind `element_screws`: no row or too little hold a warning; thread between 4d and 6d, a wide step, or screws missing only in some places a hint. The sums (`6 screws 8 x 110`) are told for a new rule and also when a situation gets its first rows by another change.
Rows that go are told too: how many, when no rule wants them any more (also when a wall gets another detail group), and the place, when the rule is still there but nothing is left to screw together (a floor lifted off the wall). A row that somebody changed or deleted is not called gone. Where other timbers are in the way, the note says that the driver needs room behind the heads, and how to screw from the other side: at a corner or a tee with two lines for this end alone (`detail.rule` makes a detail like the one there, with the values of the row, but the other `screw_from` and no fixed length, since the timbers follow each other the other way round; `wall.edit` gives it to the end). They are named only if nothing else changes with them. Without a group, or when the wall was built otherwise than the detail of its group, the note says that `screw_from` turns the side at all such places of the wall.
**Advice is tried before it is given** (`screw_tries.rs`): the row is worked out with the other `screw_from`, among the same timbers and screws, and is named only if it finds its place there. If it does not, the note says at once why the other side does not work either, so nobody is sent from one side to the other and back.
Then a thinner usual screw of at least 5 is tried, and after it thinner ones from the other side; if one fits, the note names it and says that the load has to be checked.
**A stud lying flat** (`flat_studs.rs`) is for all tees of the group. So it is tried on a copy of the drawing with all its walls, and `base=flat` is named only if this place gains screws and no place has fewer. Else the same is tried with a detail for this one end; if that costs nothing either, its two lines are named, for at most eight places in one answer. If neither works, the ways above follow. It is tried when somebody is told, not at every change.
A rim is advised only where no timber runs along the plate already. If nothing helps, the note says that screws set by hand are left. At a corner whose timbers meet too far off the square from either side it says that no rule holds there, and names a corner post cut to the angle and screws by hand.
A place whose two timbers are held by screws, brackets or other steel parts that somebody set by hand is not named.
`passed_by.rs` and `unbored.rs` leave out rows in state `rule`, for what lies between was passed on purpose.

**Too little thread** is told once for each kind of place, screw and base, with all places: how long the thread is, how long it should be, which screw would have all of it, and that it is the preset if nobody chose it. The line for it is that of the wall; at an end with a detail of its own it is the one that changes this detail and gives it again. The check of single joints (thread too short) leaves out rows of the rule, so that nothing is told twice.

**Places without screws** (`screwless.rs`). A corner, inner corner, tee or joint between elements without a row, where others of its kind in the storey have one by rule, is a warning of `model.check` with both walls, whatever the reason: no rule asks for one, or somebody deleted it. It names the line that sets screws there as at the others, or that brings the deleted ones back.
`screw=none` says that none are wanted, and there is no warning. A place that has a remark of its own already is not named again.

**File.** Version 7 if a wall or a detail group has a rule, `element_screws` is not empty or a fastener says its head, in `Doc::format` before the condition for version 6, beside those of the plans and the sheathing; the same for a file of details. Without them every byte stays. Opening changes nothing; with the next change
the rows become what the program makes then. This version makes the same ones again; the first later one that reckons otherwise has to count them in a note. Read as hostile: at most 10 000 rows, keys up to 200 characters and of the form above, every joint there, a fastener, and named once; what fails is dropped, its joint stays plain. Values of a rule outside the limits: the rule is left out, told.

## 6. Cost

The step does nothing if no wall has a rule and there are no rows. Otherwise it gathers timbers once per wall, looks for obstacles only among timbers and joints near the pair, and keeps its result by pair as long as timbers, neighbours and rule are the same: with each result it keeps the shapes, bores and screws that it looked at, and compares them all before it takes the result again. This store is no part of the drawing. A changed wall costs its own rows and those of its neighbours.

To measure on the desktop, least of three, with and without rules: `gaps1/haus.frato` (13 elements) and `haus9/main31_6pergola.frato`, copies, rules in all situations.
1. The step alone, first time and after a window was moved. Goal (O): 20 ms for 200 screws, 5 ms after a change.
2. The whole command that moves a window, until `is_worked_out`: goal at most a tenth more than without rules. The new bores cost solids.
3. `model.check`, saving, and the frame time of the 3D view.

## 7. Acceptance cases

Preset values, at `joint` and `on_wall` those of a rule that names them. Studs and plates 60, two top plates, framing 160 unless said. A wall of 2700 has studs from 60 to 2580, one of 2500 to 2380. A hole of 8 through 60 takes 4² π x 60 = 3 016 mm³. For 8 mm: 3d = 24, thread 48, at least 32, tip 8. For 10 mm: 3d = 30, thread 60, at least 40, tip 10; a hole of 10 through 60 takes 5² π x 60 = 4 712 mm³.

1. **Joint of the report**, wall 2700. Stretch 210 to 2430 = 2220; 2220 / 500 = 4.44, so 5 spacings of 444, **6 screws** at 210, 654, 1098, 1542, 1986, 2430. Length 60 + 48 = 108, so 110; the tip stays 10 before the far side. Across: run 24 to 136, row at 80. First stud 6 x 3 016 = 18 096 mm³ less, second nothing.
2. **Two rows** there: at 52 and 108, 56 apart (4d = 32). Staggered 6 + 5 = **11**, not staggered **12**.
3. **Cable bore** of 30 along the wall at 650 through both studs, in their middle: 15 + 4 + 8 = 27, so 623 to 677 is blocked, and 654 lies in it. 6 spacings of 370: 210, 580, 950, 1320, 1690, 2060, 2430, all free: **7 screws**, same joint number.
4. **Corner 90°**, walls of `details.md`, section 7, but 2700 high; wall 2 butts with its end stud on 6000 to 6160.
   10 mm, stretch 2220; 2220 / 450 = 4.93, so 5 spacings of 444, 6 places as in case 1. With `base=upright`, `reach` 30, the end stud of wall 1 at 6100 to 6160 has the single line 6130, 30 from both of its edges; the corner stud at 5970 to 6030 would need 6030 to 6000, none. Length 60 + 60 = 120:
   row at 6130, **6 screws 10 x 120**, going 60 into a stud 160 deep. First stud 6 x 4 712 = 28 274 mm³ less.
   With `base=flat`, `reach` 40, the flat stud at 5940 to 6100 has the wider run, 6030 to 6070: row at 6050. It is 60 deep, so the tip may go to 60 + 60 - 10 = 110: **6 screws 10 x 110**, 50 in the stud, 5d: hint.
5. **Corner 60°** (turn 60, halved), framing 120, both walls 2700. The blank of the end stud is 60 + 120 tan 30° = 129.3, below 150, so it takes the tip itself. *s* is the distance from the inner faces, up to 120.
   First stud on the axis 60 + *s* tan 30°; behind it the second has (120 − *s*) / cos 30°. For 3d *s* is at least 30. At 51 the first has 89.4, + 60 = 149.4, so 150, limit 89.4 + 79.7 − 10 = 159.1. At 52 it is 90.02 + 60 = 150.02, so 160, limit 158.5: too long.
   Lines 30 to 51, row at 40.5: first stud 83.4, 83.4 + 60 = 143.4, so **6 screws 10 x 150**, 66.6 in the second stud, which is 91.8 deep there. Axis 30° off the square to the joint.
6. **Tee at a stud**: a wall with framing 100 ends at a wall without lining, `base=flat`: the stud covers it whole. Run 24 to 76, row at 50, **6 screws 8 x 110**.
   With battens 40, OSB 15 and gypsum 12.5 between: 60 + 67.5 + 48 = 175.5, so 180; the flat stud is 60 deep, and the tip may go to 60 + 67.5 + 60 − 8 = 179.5. So 160, with 32.5 in the stud, just above 4d: hint. With `base=pair`, `reach` 30: cover 30, needed 48, **no row**, told.
7. **Tee between studs**, `base=noggings`, `every` 600, wall 2700: (2580 − 60 − 80) / 600 = 4.07, so noggings with their middles at 660, 1260, 1860, 2460, each 160 high. 2580 − 2460 = 120, more than 12d = 96. **4 screws 8 x 110**, step 600, told as more than 500. `base=none` and no stud there: no row, told.
8. **Wall on floor with a door**: wall 4000 on a floor with sheet 22 and a rim 80 x 240 flush outside, door 1000 wide at 1500, studs every 625. The given length: 60 + 22 + 38 = 120, so **8 x 120** with 38 in the rim, 4.75d: hint. The plate lies 80 on the rim: run 24 to 56, row 40 from outside.
   Left piece 0 to 1500: 150 to 1350 = 1200; / 350 = 3.43, so 4 spacings of 300: 150, 450, 750, 1050, 1350. Blocked are 575 to 675, 1200 to 1300 and, by the king at 1380, 1360 on: all free. Right piece 2500 to 4000: 2650, 2950, 3250, 3550, 3850. Blocked are up to 2640 (king to 2620), 3075 to 3175, 3700 to 3800, 3920 on: all free.
   **10 screws in two rows**, none in the door. With a sheet of 30 only 30 would be left, below 32: no row, told. With `screw=8` the program finds 60 + 22 + 48 = 130.
   Without a rim, joists of 80 right below the studs: beside the stud the axis would be 50 from the middle, 16 is the most. No screw there, told, "a rim (Randbohle) gives the plate timber all along".
9. **Floor on wall**, the same floor with its rim on the top plates: 22 + 240 + 48 = 310, so 320, but the tip may go to 22 + 240 + 60 − 8 = 314. So **8 x 300**, 38 in the plate (4.75 d), hint.
   Places of it for a wall of 4000: 3700 / 500 = 7.4, so 8 spacings of 462.5 from 150 on. The wall of case 8 above comes afterwards on the same line. Its first place at 150 is blocked by that of the floor up to 166 (4 + 4 + 8) and moves to 166: 166, 462, 758, 1054, 1350, steps of 296; the nearest one of the floor is at 1075, 21 away. The last one, 3850, moves to 3834.
10. **Walls of 2700 and 2500 at one corner**: common 60 to 2380, stretch 210 to 2230 = 2020; / 450 = 4.49, so 5 spacings of 404, **6 screws**. Raise the lower one to 2700: 444 again, same joint number.
11. **Sample house** (2 joints, 4 corners, 2 tees), a rule without a situation: 4 x 6 = **24** of 10 mm at the corners; the joints get none, said once. The tees have `pair` and get none, told. `joint` named as well: 12 of 8 mm more, **36**. With `base=flat` at the tees 12 more, **48** as in the report, those with 160 length and a hint.
12. **By hand**: row of case 1 changed to 10 mm, then the wall raised to 2800: it stays 10 mm and has its old places, the list says "by hand". `follow=yes`: 8 mm; stretch 210 to 2530 = 2320, 5 spacings of 464. One row deleted, wall moved: it stays away. Undo brings each state back.
13. **File**: a drawing without a rule saves the same bytes; with one it is version 7; rule off and nothing by hand, the old version.

Cases 1, 4, 5 and 8 also turned by 23°, moved, copied and with a wall drawn from its other end: the same numbers. After every change: rows that are there = rows a new drawing of the same values gets, without those by hand.

## 8. Limits

Not made: anchors in concrete, steel angles, tie rods; slanting screws through both studs from the face of the wall, which would leave the bay closed; joints between elements of a floor or of a roof, roof on wall; walls of solid timber and timber-framed walls. One screw for each situation of a wall.
No check of the least spacing for the angle to the grain, of the load or of the approval. 500 places in a row (as for every fastener), 10 000 rows in a drawing; beyond that the rule is refused.

## 9. Steps for the builder

1. **Rule and geometry.** `frato-wall/src/detail.rs` (`ScrewRule` with the table of presets, `Details::screws`, `take`, `all_of`, `situations`, `is_empty`). The head in `FastenerParts`. New `frato-timber/src/screw_rows.rs`: pure, two timbers, what lies between, obstacles and rule give rows and remarks; it uses the run of an axis and the length from `fastener.rs`. Cases 1 to 10 as one table.
2. **Rows that follow.** New `frato-session/src/element_screws.rs` (pairs, step, keys, `wall.screws`); `commands.rs` (`bring`), `doc.rs`, `joints.rs` and `edit.delete` (marks), `constructions/copying.rs`, `details.rs`, `detail_words.rs`, `detail_groups.rs`, `params.rs`, `passed_by.rs`, `unbored.rs`, `checks.rs`. Cases 11 to 13, sweep, measurements of section 6.
   Planted faults: a mark `deleted` lost by a copy; bore in the wrong stud; row not worked out after a change of the neighbour only.
3. **Lists, window, manual.** New `frato-session/src/element_screws_list.rs`, `list.export`; `frato-ui/src/lists/details.rs`, `walls.rs`, `inspector.rs`, `input/words.rs`; `details.md`, `fasteners.md`, `checks.md`, `lists.md`, `commands.md`; the head in `hardware.rs`; manual in both languages with case 1 as the example.

**Changed by others now**, so touch late and little: `rows1` has `passed_by.rs`, `remains.rs`, `rework.rs`, `fastener.rs`: build on it. `silent3`: `checks.rs`, `fit.rs`, `commands.rs`, `fasteners.md`. `quant1`: `lists.rs`, `frato-ui/src/lists/mod.rs` and `parts.rs`, `lists.md`, `params.rs`, `words.rs`.
`nails1`: `details.rs`, `detail_groups.rs`, `doc.rs` (condition for version 7), `checks.rs`, a table below the hardware as well: whoever comes second puts his below. `plan1`: `doc.rs`, `params.rs`, `inspector.rs`. `lap1`: nothing in common; the bores go out as `Drilling`, as today.

## 10. Sources

- EN 1995-1-1:2004+A1:2008, 8.3, 8.7 and 10.4.5, table 8.2: named for its numbers only.
- [Colling, Verankerung von Wandtafeln](https://tha.de/Binaries/Binary23918/2012-Der-Bausachverstaendige.pdf): named by the report for the anchoring of panels; taken from its description there, not read for this.
- Neighbouring panels are fixed to each other through their end studs: [Fine Homebuilding](https://www.finehomebuilding.com/membership/pdf/17022/021169068.pdf), as in `details.md`, section 5.
- A carpenter's answer, December 2026: corners 10 mm with a wide flange at 450; 8 x 120 with a wide flange at 350 for a wall on a floor, but through a timber of 60 x 60 beside it and not down through its plate; no screws at the joint of two elements nor between a wall and the wall below it.
- For the size and spacing of screws between elements no public source was found (two searches, 26.12.2026). 8 mm and 500 where the carpenter gave no answer, and 150 from the ends everywhere, come from the order and the report and are our own choice.

## 11. The timber beside the bottom plate

Where a wall stands on a floor, nobody screws down through its plate. A timber of 60 x 60 is laid on the raw floor inside, beside the wall and level with the bottom plate, and screwed to the floor and to the plate: 8 x 120 with a wide flange, every 350 (C).
German "Anschlagholz", English "fixing batten". It is a part of the wall's construction that belongs to no element. All values are presets, and nothing here proves that they hold the wall.

### 11.1 The rule

It stands in `Details` as `foot_batten`, beside the plates of `foot`, and goes with that situation: groups, copies, files of details. No entry means no timber.

| Value | Word | Limits | Preset | Source |
|---|---|---|---|---|
| width beside the wall x height, or none | `foot_batten` | 40 to 200 each; `none`, `ohne` or 0 | 60 x 60 | C |
| longest piece | `foot_batten_longest` | 1000 to 20 000 | 13 000 | O: the bar the cutting plan takes when nothing else is said |
| where | `foot_batten_on` | `any`, `floor` | `any` | O, see below |
| screw, head, spacing, ends | `foot_batten_screw`, `foot_batten_head`, `foot_batten_spacing`, `foot_batten_ends` | as in section 2 | 8 x 120, `flange`, 350, 150 | C, the ends O |

- These screws are values of the timber and have nothing to do with a rule for `foot`: that one screws through the plate and stays without a preset. Who names both gets both.
- `any`: beside every wall that stands on no other wall, also on concrete or where no floor is drawn. `floor`: only where a floor of timber is below. Who names the timber wants it, so `any` is what a typed rule means; all three groups that ship have the presets with `floor`, so a drawing without a floor stays without it until there is one. The tick “With fixing batten” brings the presets back with `floor`, as the groups have them. A wall keeps the values it was built with: one that stands already gets it when it is given its group again, and a drawing with such a wall is of version 7 from then on.
- The length of a bar is a value of the rule and is not read from the settings of the computer: a drawing has to have the same parts wherever it is opened.
- A wall that stands directly on another wall gets none (`floor.md`, section 7): there the sheet holds it. The same for a wall whose foot is not level, and for a gable that is a part of its own.
- The material is that of the bottom plate.

### 11.2 Where it lies

- **Side:** the inside, where the build-up of the wall begins, also at an inner wall. One side only.
- **Beside what:** the first sheet or boarding on the inner side of the framing, if its lower edge lies below the top of the timber, with the membranes behind it. Else the framing itself. Whatever is further inside is not asked: the timber is laid before it.
- **Underside:** the raw floor. That is the top of the last sheet or boarding that lies without a gap on the one before it, or the top of the joists if none lies on them: 22 and 18 make 40. A foil or felt of up to 5 between two of them is no gap. Insulation, air, battens, screed (also dry screed of gypsum) and covering end it, whatever sheets come above.
  If the foot of the wall stands higher, on the screed say, the timber still lies on the raw floor. That is told once for all such walls with both heights, and the screws into the plate say what is left.
- **The floor counts where it lies.** Of the floors at one place the highest one that is no more than 105 above or below the foot of the wall counts. Where the height changes the timber is parted, and each piece has its own height. A piece lies only where one height carries all of its width, so none lies in a floor or hangs above one.
  Where no floor lies: with `floor` there is no timber, told with the length at every such place that is longer than the timber is wide (what is shorter is the edge of the floor), without what doors and other walls take of it: 300 and 250 at the ends of a wall are 550 in all. `model.check` has one finding for the drawing; with `any` one at the foot of the wall, without its row down.
- **Along the wall** it runs beside the bottom plate and only where there is one. Joints between elements do not end it. The following do:

| Stop | From where to where |
|---|---|
| a door, or any opening whose sill is lower than the top of the timber | the opening of the framing, also if the plate goes through |
| any other wall of the drawing, joined to it or not, at any base and also without touching | from the first to the last of its framing, sheets, boardings and battens, with their slanting ends, as far as they lie in the room of the timber: its length, width and height |
| the timber of another wall, at a corner of the room or anywhere else | see below |
| an opening in the floor below, and in every other one of the same height under the timber | the rectangle without joists and sheets |
| a stair that begins on this floor, arrives at it or goes through it | the outline of its posts, strings, steps and railing, as far as they are lower than the top of the timber and higher than its underside |

- **At a corner of the room** the timber of the wall whose framing runs through goes through as well, and the other one butts against it. At a halved corner that of the lower wall number goes through, and so it does where the walls are not joined.
- **At a corner that is not square** both ends stay square, cut where the last corner still has room, so that nothing overlaps.
- **Longer than the longest piece:** as many equal pieces as needed.
- **Shorter than two screws need** (2 x `foot_batten_ends` + 12 d, so 396): left out and named. Gaps of less than 1 are none.
- Posts and other loose timbers drawn by hand do not end it: the check for collisions names them. O: only what is a construction is known when a wall is worked out.

### 11.3 What it is called, and what follows

- **Key** `w1/foot-batten/start`, `w1/foot-batten/o3`, `w1/foot-batten/w5`: what ends the piece *before* it. `start` is the first piece of the wall, `o3` that behind opening 3, `w5` that behind wall 5, `f2` and `s2` those behind a floor opening of floor 2 and behind stair 2, `e2` that behind the edge of floor 2, where the height changes or the floor ends; with `-2`, `-3` for the next one that would have the same name, and `/2`, `/3` for the pieces of a long one.
  So no key is a count along the wall. A new door parts one timber: the piece before it keeps its element, number and handwork, and the other doors keep theirs.
- A copy has the rows that its own rule sets, and none is copied beside them. The same holds for the rows of every other situation. What was changed by hand is copied.
- What somebody changed, moved or deleted stays as at every part of a wall (`constructions.md`).
- The place in the drawing is worked out with the wall, from all floors, stairs and walls, whenever a construction changes, as for the lap of two storeys. What was found (`Wall::stand`) is kept with the wall, so that the same recipe always gives the same parts.
- **Not in the element:** not in its weight, centre, slings, transport length or sheets, as the upper top plate that is put on later. In all lists of timber, the cutting plan, prices, IFC and BTLx it is a timber like any other.
- **File:** version 7 if a wall or a detail group has the rule. Without it every byte stays.

### 11.4 Two rows of screws

Through sections 3 to 5, as two situations of their own, `batten_floor` and `batten_plate`. They are not named in a rule; the values are those of 11.1.

| | First timber | Second | Axis | Between |
|---|---|---|---|---|
| `batten_floor` | the timber | joist, rim or blocking of the floor | straight down, in the middle of the width | the sheets on the joists |
| `batten_plate` | the timber | bottom plate | level, square to the wall | the sheet beside the framing |

- **Places.** *n* and the spacing are those of step 5 in section 3 for the length of the piece. `batten_floor` has *n* + 1 places, `batten_plate` *n* in the middle of these, so no two screws meet in the timber. Places that are blocked go aside as in step 6.
- **What holds in the floor.** 8 x 120 goes through 60 of timber and a sheet of 22, and 38 are left. The places stay as they are and do not look for joists; how many of them have only the sheet below is counted and told in one sentence: `At 9 of 14 screws there is only the sheet below.` The length is not changed for it. A joist, rim or blocking counts where the axis of the screw is at least 3 d from its edge, so 24, over all of the length in it, also at a slant. How wide the timber is does not matter. Rows of several walls are one sentence with the sum of both numbers.
- **Where neither is below.** A place whose screw meets no joist by that measure and no sheet is not set: no joint, no bore, and no list counts it. The other places stay where they are, and none is moved to a joist. Each place is asked for itself, so where a sheet lies on part of the piece only, that part keeps its screws; up to 20 between two sheets of one layer are a seam and no gap, wherever in it the axis lies, also where seams cross. The edge of a single sheet is no seam, and a wider gap holds nothing. Told once for the drawing, with both numbers and what helps: `1 of 18 screws down set; at the other 17 there is no timber below.` `model.check` has one finding with the sum.
  What is left can be several rows, each of places next to each other; the first one keeps the key and the others are counted from it (`/p2`). When a floor changes, the places are looked for again. Where somebody changed or deleted every row that was there, no further ones come because the sheet went. Where it was one of several and a sheet makes them one row, that row goes on around the changed one, whichever of them it was, and has the place of the deleted one again: which place that was is not kept. The same where the sheet lies on a part only, but there a deleted one stays away. Each screw of a changed row takes the place that is nearest to it, within 12 d and half the spacing, and the places between two of them keep theirs. That holds as well where only changed pieces were left. If the first piece alone was left, it counts as the whole row.
- **Drawings of an earlier version** can hold screws at places that hold nothing: 0.7.0 counted a single edge and wider gaps, and set a second screw beside a changed one. They stay when the drawing is opened and go at the first change, whatever it is about. That change tells it once, with wall, number and reason: `18 screws down … are taken away: Wall 1: 18 (over a gap of 25 mm).`
- **At a joint between elements** the plate has two ends, and no level screw goes in within 12 d = 96 of either.
- **In the plate** 120 - 60 - 15 = 45 are left with OSB of 15, more than 4d = 32 and less than 6d = 48: less than is usual. As this is so with the preset, it is not told at every change: `model.check` has one hint for all these rows with both numbers. Below 4d the row is left out and told as ever. What there is is rounded down and what is needed up, so 47.5 never reads as 48.
- **No timber below** the whole piece, as on concrete: the row down is left out and told once for all such walls, the row into the plate stays. Where joists are below but none at a place of a screw, or they only end there and the screws would be too close to the end, the row stays in the sheet and is counted as above, also beside a joist that runs along the wall, for every offset. Without a sheet it is left out, and that is told as `there is no timber behind the first one`; if only some places have timber, these are set, see above. `On concrete` is said only where there is no floor of timber below.
- **Few notes.** That screws sit in the sheet alone is told at the first such row of a drawing, not again at every wall. In `model.check` the timbers of all walls that have the same are one finding, with the sum of the counts and the largest gap. A wall is named once in a sentence.
- **Keys** `batten_floor/w1/start` and `batten_plate/w1/start`, with the last step from 11.3. What somebody changed or deleted by hand stays where it was along the wall, as at the pieces of a plate (section 5). `wall.screws` lists these rows and gives them back to the rule, but does not change their values: those stand in 11.1.
- They are driven on the site and stand in the list for it. The batten belongs to no element, so that column stays empty; `other_element` is the floor, or its element where it is divided, also for a row that holds in the sheet alone or in a seam. Of several, by joists or sheets, the first by number.
- The heads are in the room before the wall. So no sheet of the wall has to stay off for them but those further inside, of an installation layer.
- Where somebody deleted the timber there are no rows either, and nothing is said.

### 11.5 Layers further inside

The timber takes 60 of the room side. What is in an installation layer there gives way:
- boards and sheets further in than the timber go over it, down to the floor as before;
- upright battens of a layer that reaches into the timber end on its top, and level ones that would lie in it are left out: with a layer of 60 the timber is the lowest batten;
- a layer that is thinner than the timber, so that boards on it would run into it, is told with both measures and not cut.
- stretches of battens that would be left shorter than the smallest piece of the wall are left out;
- the area and weight of what is filled in between the battens do not change for it.

### 11.6 Acceptance cases

Wall 6000 long, framing 160, OSB 15 inside, plate 60, on a floor with joists 240 from height 0 and a sheet of 22; a door 1010 wide at 2000. The raw floor is at 240 + 22 = 262, and so is the foot of the wall.

1. **Two timbers**, 0 to 2000 and 3010 to 6000: **2000** and **2990** long, underside at **262**, top at 322, from the inner face of the OSB 60 into the room. Volume 60 x 60 x 4990 = **17 964 000 mm³**.
2. **Screws.** 2000: 1700 / 350 = 4.86, so 5 spacings of 340: 6 down, 5 level. 2990: 2690 / 350 = 7.69, so 8 of 336.25: 9 down, 8 level. **15 down, 13 level.**
3. Mirrored, drawn from the other end and turned by 23 degrees: the same numbers.
4. **An inner wall** of 100 without lining that ends at the inner side from 4500 to 4600: 2000, 1490 (3010 to 4500) and 1400 (4600 to 6000). 1190 / 350 = 3.4 and 1100 / 350 = 3.14, 4 spacings each: 6 + 5 + 5 = 16 down, 5 + 4 + 4 = 13 level.
5. **Corner of a room**, walls 6000 and 4000 along their inner faces, the first runs through: 6000 and 4000 - 60 = **3940**.
6. **Short piece:** a second door that leaves 390 of plate: left out and named; with 400 there is one.
7. **Screed:** layers of 22 sheet, 40 insulation and 50 screed on the joists, wall on the sheet: underside 262. On top of the screed (352): underside still 262. Sheets of 22 and 18: 280; boarding 24 and a sheet of 18: 282; 22, insulation 30 and 25: 262.
8. **On another wall:** none. **Without a floor:** at the foot of the wall with `any`, none with `floor`.
9. **Floor made thicker** by 40, the wall goes along: underside 302, same element. **Door moved** by 300: same elements, 2300 and 2690.
10. **A door added** at 4000: the piece behind the first door keeps its element and what was done to it by hand; the one behind the new door is new.
11. **File:** without the rule the same bytes as before; with it version 7.
12. **Walls beside it:** a lining 100 thick, 20 in front of the wall from 3500 to 5500, not joined: the timber ends at 3500 and goes on at 5500; with its foot at the top of the timber it is in nobody's way. An inner wall of 125 that begins 30 in front of the wall at 3000: 0 to 3000 and 3125 to 6000.
13. **At a slant:** an inner wall of 25 + 100 + 25 from 4500 at 45 degrees: the timber goes on at 4500 + 150 / sin 45 + 60 / tan 45 = **4772.1**, at 30 degrees at **4903.9**. With battens of 60 and framing of 100 at 45 degrees it ends at 4500, where the battens begin, and goes on at **4786.3**. A corner of 60 degrees, walls 6000 and 1200: 6000 - 60 / tan 60 = **5965.4** and 1200 - (60 + 60 cos 60) / sin 60 = **1096.1**; of 135 degrees: **6000** and 1200 - 30 / sin 45 = **1157.6**.
14. **Two floors** that meet at 3000, the second one 60 lower: 0 to 3000 at 262 and 3000 to 6000 at 202. Only the first one: 0 to 3000, and 3000 are told; with `any` a second piece at 262 without a row down. If they meet along a line at 45 degrees through 3000 at the wall and the second one is 60 higher: 0 to 3000 and 3060 to 6000.
15. **Copy** of the wall with rows for the foot and the timber: twice the rows and no more.
16. **A storey of six walls** drawn one by one with the groups that ship: at most five notes and five findings about the timber.
