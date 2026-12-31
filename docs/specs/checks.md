# Checks before cutting

Workflows rows 34, 35, 36 and 43. Four commands in `crates/frato-session`: `model.check`, `list.check`,
`list.assign` and the options of `list.number`. Words and parameters are in `commands.md`. The checks answer in
`Outcome.value` and change nothing in the drawing; `list.assign` and `list.number` are one undo step.

Sources: public descriptions of collision and number checks in timber CAD (workflows.md 3.8, 5, rows 34 to 36 and 43);
the form of the findings and all texts are our own.

## model.check

Looks at the chosen parts, or at the whole drawing if nothing is chosen. A pair counts if one of its parts is chosen,
so one selected beam is compared with everything. `checked` counts the parts that were looked at and `left_out` the others; if
there are any, a second note says that they were not checked. Auxiliary elements are left out. Findings, in this order:

| kind | severity | meaning |
|---|---|---|
| `overlap` | error | exact common volume of the finished solids above `limit` (mm3, default 1), at least 0.05 mm deep; volume, place and size of the common body |
| `double` | error | the same body at the same place: same shape in the same frame, or common volume equal to both volumes |
| `inside` | warning | the common volume is (nearly) the whole of the smaller part |
| `build` | error | the solid could not be made; names the joint if the kernel can |
| `apart` | error | the finished solid of a timber or panel is in two or more pieces; how long each is and which joint does it |
| `unfit` | warning | a joint that does not fit its timbers any more: a later change made it leave less than half of a timber, or the timbers do not touch, or a fastener has air between timbers that lay against each other (see below) |
| `joint` | warning, or hint | a joint reports another issue (a tenon does not fit, ...); a hint if it can be built as it is, such as a bolt whose head needs a countersink. Also a timber that a bolt or peg goes through without a hole, a hole too close to a side, and crossings that were left out (see below) |
| `headroom` | warning | something stands in the room that people need over a stair (`stair.md`, section 9); one finding for each stair, with the least headroom, its place and all parts in the way |
| `opening` | error | another wall, or a timber that is no part of the wall, stands in the clear opening of a door or window or nearer than 100 before it, on either side; one finding for each opening and wall or timber (see below) |
| `through` | warning | parts of a wall without a link to a roof come out on top of that roof (`roof.md`, section 5), also between two rafters without touching one; one finding for each wall and roof, with the line that lets it end there |
| `above` | warning, hint | a roof with heights taken from walls lies on walls across its eaves and stands above the wall along them, which was made lower (`floor.md`, section 7); one finding for each roof and height, with the parts of the lower walls. Also a plate at the eaves that lies free at an end or over a long stretch, although a wall that ends level at this roof runs along there (`roof.md`, section 5); one finding for each side, with the plate. Also a wall that ends 3 to 300 below a floor which others carry, one finding for each wall: a warning where joists end over it, a hint from 20 on where they only pass on; and a floor that no wall carries any more, one finding for each floor (`floor.md`, section 7); both with the uppermost plates |
| `storey_lap` | warning | a wall is to lap its inner sheets over the joint with the wall below, and that cannot be (`floor.md`, section 7): no wall directly below, not in one line, no inner sheet at one of the two, or a plate too low; one finding for each joint, with the parts of the walls |
| `element_screws` | warning, or hint | screws between elements that go by a rule (`element-screws.md`): no row, or too little hold, is a warning; a thread between 4 and 6 diameters, a step wider than the rule says, or a row that is only left out in some places, is a hint. As long as the drawing is so |
| `room_gaps` | warning | a gap that keeps a room open or lets two be one, or a wall that would close it but belongs to another storey; a missing whole side alone is not a finding |
| `short` | warning | a beam shorter than `shortest` (mm, default 50) |
| `no_name`, `no_material` | hint | one finding listing all parts without name or material |
| `sheathing` | hint | a remark on how a layer of sheets, or a sheet with a rule of its own, is fastened: no timber behind, too little room beside a row, no room for the distance or the second row, too short, too long, too many; edges without a timber behind for walls only (`sheathing-fasteners.md`, section 5). One finding for each layer and remark, with its sheets |
| `unchecked`, `incomplete` | hint | a pair or all pairs could not be compared (kernel refused, geometry cannot place solids, more than 400 000 pairs of close boxes) |

Touching faces, edges and points are not an overlap. "Nearly" means within 1e-4 of the volume.

An overlap less than 0.05 mm deep is no finding, one of just that is: no saw works to so little, and lengths that were typed rounded make dozens of
them. `shallow` counts them, and one note says so. Deep is the least extent of the common body across one of its flat faces or along an axis
of the first part, so a strip of 0.2 x 0.2 mm along a whole timber stays a finding, and so does a sheet with a deeper place in it.
`find` limits the kinds (`overlap`, `double`, `inside`, `unfit`, `joint`, `build`, `apart`, `headroom`, `opening`, `through`, `above`, `storey_lap`, `element_screws`, `room_gaps`, `short`, `sheathing`, `attributes`). `select: true`
selects every element named in a finding (not undoable, like any selection).

Answer, `Outcome.value`:

```json
{"checked": 5, "left_out": 0, "compared": 2, "complete": true,
 "shallow": 0, "counts": {"error": 1, "warning": 0, "hint": 0},
 "findings": [{"kind": "overlap", "severity": "error", "elements": [1, 2], "joint": null,
               "place": [x, y, z], "size": [dx, dy, dz], "volume": 1000000.0,
               "text": {"en": "...", "de": "..."}}]}
```

`place` is the middle of the common body in the world (for joints and short parts the middle of the elements); `size` is the extent of the common body along the axes of the first element of the pair (the one with the lower number).
Findings are sorted by severity, kind and element ids. `complete` is false if some pairs could not be compared.
`compared` counts pairs that passed the box tests, including those settled by a volume bound or a reused answer.
`kernel_calls` counts only calls for a common body in this check.

How: boxes of the display meshes, a little larger, are swept along the axis on which they spread most. Then every
part gets the exact box of its finished solid, in the frame of the part, which holds every corner, edge and curved face. A
pair goes on to the next test if these two boxes share more than 1e-4 mm along the three edges of
both. If they do not, all that the solids could share is a sheet that thin. Those that are left are asked once more with
the exact boxes in the world, which are tighter for some timbers that are cut askew. A cut that makes the solid smaller
than its boxes only costs a call. Pairs of equal parts in equal positions to each other (the same two bodies, the same relative frame, to 0.01 micrometre) share one call, as in a hall of equal frames. What a check asked is known in the next one for the same two bodies in exactly the same relative frame, so that it asks only about what has changed; a check of the whole drawing forgets what it did not need, checks of a few parts keep the newest 50,000 answers, and another drawing starts anew. Equal blank and cuts in equal frames are doubles without the kernel.

**Joined timbers.** A mortise and tenon can touch on five faces. There is no need to build the common body if
the finished solids prove that they share no more than the requested volume limit. A joint name, its planned
cuts or a display mesh are not such a proof. Another cut, a bore or a change of position counts just as it does
for any other pair. A bound that settles one limit need not settle a smaller one, even on the same drawing.
If there is any doubt the ordinary intersection decides, including the place, depth and volume of a finding.

**Beside the window.** The window asks `CommandHost::prepare` until the check is through and runs the command then, which
answers at once. The check reads a copy of the drawing and its solids as they were. A change of the drawing stops it and
starts it anew; what the kernel has said by then stays known. An answer counts only for the state and the question it was
made for, so nobody sees findings of an older drawing. The window keeps to the parts that were chosen when the check
began. Esc with nothing else to leave, or the button beside the words, ends it (`CommandHost::stop_preparing`): the kernel stops
inside the pair it is at, the list is empty then and says why. If no body gets ready for 60 s, the check goes on without those that
are left and names them (`incomplete`, a warning). The command by itself, as scripts and agents use it, waits and gives the same answer.

**A timber in pieces** (`severed.rs`). The kernel says of how many separate bodies the solid consists; two that only touch
along an edge or at a point are two, a hollow is none. Chips below 1 cm3 do not count. The joint is found by building the timber
again: with the cuts of one joint alone. If none does it alone, those are named without any of which the timber would hold
together. `joint` in the answer is the first of them, `place` lies in the gap. Equal parts are looked at once, each names its own joints.

**A door that nobody gets through** (`doorways.rs`). The room of an opening is its clear width and height, through the wall and 100 before it on both
sides. The finished bodies of all parts nearby are cut to that room, so a wall counts as it is built, with all its layers. The finding
says how much of the width is covered and from where to where, counted from the start of the wall, and the ways that make the opening free: sideways to the nearer
end, away from the wall, or both if both are short. By hand: door from 3500 to 4510, wall 235 thick across from 4000 to 4235, that is 235 of 1010; 735 to the start
of the wall or 510 to its end. One move by the stated length frees the opening. So the way of a wall away from another one counts from its line where that reaches further than its body: drawn up to the inner face of a wall 235 thick, it
is built up to the outer face as long as its line comes to that wall, and has to go 235 + 100 = 335. Of the timbers of one roof, floor or carport the one that covers most is named, and how many more there are.
Not looked at: windows and doors with their frames and blinds, also after they were taken apart, other bought parts, stairs and railings; up to 15 of the width, which is the joint around the frame; what ends less than 100 above the lower edge of the opening or begins less than 100 below the upper one. Left out too are a timber along an edge
that reaches no more than 100 into the opening and a board up to 40 thick, if they reach no more than 60 out of the wall (lining, casing, threshold), a floor
that ends less than 400 above the foot of the wall, and a second shell with openings of its own, a timber-framed wall too, as long as it reaches no more than 50 into this one.
Loose sheets are not looked at, nor the openings of timber-framed walls.

**Wood that came after the bolt** (`unbored.rs`). Shank, head, nuts and washers of every fastener are compared with the finished wood of
the timbers near it that it does not hold. If they share more than `limit`, the finding names the fastener and the timber. If looking for the
timbers again has this very fastener go through this one, it says that the hole is missing and gives the line that bores it: `joint.edit` with the same `kind`, or with
`only_selected=no` for a fastener that was meant for chosen timbers only. If not, because only the head or the edge of the shank stands in
the wood, one of the two has to be moved. Fasteners that go in without any hole, as the screws of boards and battens, are left out, and so are
bores; those made by hand are looked at by themselves (`passed_by.rs`): a row that runs through a timber of its own wall, floor, roof or stair without
belonging to it is a finding, one for each row, with the line that takes the timber in. A row that takes every timber on its line had all that were
there, so each one is new: a warning. Of a row whose timbers were chosen by hand (`only_selected`, `joint.drill`) nothing is told here, as one may
be left out on purpose; the command that made a new timber on its line has said so. A steel plate that runs through a timber of another joint or of none is told in the same way: it has no slot, and one of the two has to be moved. So is a joist hanger or an angle bracket that stands in a timber it does not hold. Parts of a stair at the hangers of a floor are left out: the stair is fitted into its opening afterwards and gives way by the 2 mm of the sheet. So are walls beside a hanger of a floor whose flanges are turned in, as an edge joist lies flat against the lining. `elements` begins with the timber without a hole; `place` is where the steel meets it.

**A hole too close to a side** (`edge_check.rs`, `frato-timber/src/beside.rs`). Every hole of a fastener or a bore is measured against the four long sides
of the squared timbers it goes through, along the stretch that lies in their finished wood. If the hole or a countersink is open at the side, or less wood is left
beside the hole than its own diameter, it is a warning, one for each joint and timber at the worst place. The axis of a screw, bolt or rod closer than 3 diameters is
a hint, one for each kind and size with the number of joints; 3 diameters is the distance to an unloaded edge in EN 1995-1-1, tables 8.2, 8.4 and 8.5, the same as for the rows between
elements. The countersink may be as close as it likes as long as it stays closed. At ends and plane cuts only an actual breakout counts, not a short distance;
screws keep the check of the four long sides as they can run down the joint at a ridge. Left out are sides that the hole goes in or out of (more than 30 degrees
to them, or less if its head sits on that side or the next timber of the joint lies there, up to 5 mm away: toe screws, steps on a steep string), round timbers, steel and panels.
In a timber with a slotted hole, both round ends count too, including for the hint about three diameters. Their axes lie half the difference
between slot length and hole width to either side of the shank. An end that runs outside the timber counts as a breakout even when its axis is already outside.
At a steel plate and for bolts, dowels, pegs and bores made by a construction only the hole breaking out counts. Other joints made by a rule have distances of their own.

**A fastener that does not hold its timbers.** One that misses a timber of its own is an error (`joint`). One with air between timbers that lay
against each other is a warning (`unfit`) with the size of the gap, see [fasteners.md](fasteners.md), "What stays behind".

**Crossings left out** (`refastening.rs`). If at least four crossings of one timber with those of another name have the same fastener and others have none,
one finding for each pair of names in a construction counts them and gives the `fastener.crossings` line that sets them. Both timbers belong to the same wall, floor, roof or the like, or one of them to none. A supporting timber may also belong to a different construction, such as a wall plate below a roof.
A crossing is what [fasteners.md](fasteners.md), "New crossings", calls one: on a ridge purlin each rafter counts. Four that have the same fastener twice, or aside from the middle, count
as well, and the finding says so. A crossing at which a fastener holds only some of the timbers is not found.
The line only counts and names what the program sets when it is given. Crossings at which a timber has no wood for that fastener ([frames.md](frames.md), "Beside a cut") are a finding of their own: which
timbers have none on which other, and what helps. For rafters at the ridge that is a plate across both or a ridge purlin of the width that gives both sides a seat; rafters that are held to one of the other side already are not told.
If something else is in the way, such as a post where the nut would be, the finding gives the reason instead of the line.

**A joint that does not fit any more** (`frato-timber/src/strain.rs`). Joints follow their timbers after every change, so a
birdsmouth gets as deep as its purlin asks for. Every command compares the joints before and after it. One that leaves less than half
of a timber, where it stood with more before, is marked (`strained` in the file, only written if it is so) and said with its depth and the
thickness of the timber. It is a finding as long as it leaves less than half, also after the drawing was saved and opened; the mark goes when half is
left again or when the joint itself is changed. A joint that is drawn so deep is remarked upon once and is no finding, unless a birdsmouth
leaves nothing at all. The groove of a tongue in a panel is measured by the wood beside it, square to the panel: less than half of the
thickness of the tongue is told, and a panel of which nothing is left on one side, where wood was before. More clearance of the joint counts like a thicker tongue. If the same notch goes into a beam as well, the depth in the beam counts. Otherwise measured are the kinds that lay one timber into the side of another: birdsmouths (square to the side that sits)
and notches with or without a partner (across the side they are open to; one that takes a whole end off is not measured). Mortises, half
laps, steps, dovetails, splices and cuts at an end are as deep as their kind asks for and have limits of their own.
The timbers do not touch if the cut cannot be made for that reason, or if the purlin of a birdsmouth ends before the rafter or where
it begins.
A tenon or a dovetail stands in the open if one of its edges leaves the wood of the host beside the shoulder (`in_the_open.rs`): the
finding says how many of its millimetres do, along the host if it is beyond an end of that, also a slanting one, and a command that makes it so says it once, also if it moves or deletes the timber that went on there. What
counts is the host as it is cut off, with the timbers that lie in line with it, so a tenon may go into the joint of two plates. A
tenon that ends flush with the end of its host is an open mortise and meant; a bridle joint is a kind of its own and never looked at. A dovetail
is measured along the host only, as it is let in from one side, at its foot and at its top. Less than 0.1 mm is nothing.
If a saw takes the guest clear of its seat, neither timber gets the matching cuts. On a divided
timber the work stays wherever a piece still bears. The joint stays in the drawing for editing.
The change names it, the check finds it and the export says what it left out, also when only the host
is sent. Undoing the cut or moving it back restores the work.
A lost tongue leaves its shoulder wherever the guest would otherwise run into the host. A cut into
the tip alone leaves the mortise and the remaining tenon, with a warning only for what is missing
inside the host. A notch needs wood in its pocket, allowing for clearance, unless the guest is fitted
to that very face. A pocket drawn on one timber alone needs no guest.
A notch with or without a partner that took wood from a timber before a change and takes none after it gets the same mark, though its cut can
still be made: it is said and is a finding until it takes wood again, also if its own values are changed. What the cuts at the ends of the timber take off is no wood here; what
other notches take is not looked at.

## list.check

Groups of parts whose numbers do not fit, for the chosen parts (default all), by `purpose`:

- `number_differs`: parts with one number that are not the same workpiece. The reference part is the lowest part of
  the group of equal parts that has most members under that number. For each other part: the differences in words; if some
  of the others were chosen, only for these.
- `equal_numbers_differ`: equal parts with two or more numbers. The reference is the part with the lowest number.

Equality is `frato_lists::identical_groups` with names compared, from the same facts as `list.number` has (sizes and cuts,
no volumes), so that fresh numbers never have a fault. A notch that lies square in a timber counts as far as it is in the
wood, not how far the timber that made it goes on. What lies within the tolerances (0.1 mm, 0.01 degrees) is not told as a
difference either; sizes are told with one decimal, angles with two, so two sizes that differ never read the same. The
difference is told by `diffs.rs`: length by
3 mm, section, material, name, bore missing or extra or wider or moved, notch deeper, wider, longer or moved, end cut
turned or further in, and mirrored (fits the reference only in a mirror). Parts are compared in the frame of the part,
turned by half a turn about an axis if that fits better. Round timbers are compared without turning; a difference
that cannot be put in words is said to be "in the cuts". Answer: `{"purpose", "checked", "ok", "groups": [...]}`; `checked` is
the number of chosen parts. The same groups of `number_differs` are named by `list.export`, `sheet.part` and
`file.export_btlx` when they write such parts (`lists.md`, Numbers). Refused if none of the chosen elements appears in the lists.

**`purpose=assembly`** asks the same of assemblies (`assemblies-and-views.md`, section 1, says when two are equal). Those of
elements are left out, as each element has a number of its own. Assemblies without a number are no fault.

- `number_differs`: assemblies with one number (and one text before it) that are not equal. The reference is the first
  assembly of the kind that has the number most often. To tell what is different the two are laid on each other: one part
  of the reference on each of its equals in the other, for up to 24 parts, and the way that leaves the fewest over counts.
  What is left is paired: parts at the same place, then the same part elsewhere (`5 mm away from the place of element 2`, or
  turned), then parts of one name; pairs of the first and third kind are told as above, a different group too. What has no pair is
  missing or one too many. Five differences of each assembly are written out.
- `equal_numbers_differ`: equal assemblies with the same text before different numbers.
- In a group `reference` is the number of the assembly, `number` and `numbers` are texts (`B101`), and `elements` are the
  parts to look at: those that differ, and those of the reference that have no counterpart. `checked` counts assemblies.
- Refused if no assembly has a number, or none of the chosen elements is in one that has.

## list.assign

Chosen parts (in the order chosen: of the list, or without one, or with the word `auswahl`, in that of the clicks, where a box chosen at once
counts in the order of the drawing; `along` sorts them by the middle of their blank along a direction), `mode`:

- `hold`: all get `number` (default: the number one of them has, else the lowest free). Refused if the parts are not
  equal, or if the number sits on other parts, unless `force`.
- `count`: `number` (default: one above the highest number on other parts), `number + step`, ... up to 1 000 000.
  No check; a number that is also on another part is named in the notes.
- `take`: the number of `from`; refused if the parts are not equal to it, unless `force`.
- `shift`: the numbers that the chosen parts have go up by `by`, a whole number, or down with a minus; with `number` and
  `last` only those from the one to the other. A number stays one, so parts that carry it and were not chosen go along,
  and a note tells how many. Refused if a new number is on a part that does not go along, unless `force` (the message
  names the `by` that leads behind all others), and if one would be below 1 or above 1 000 000. A number by hand stays one
  by hand, an automatic one automatic.
- `clear`: takes the numbers away.

`count` can follow a line across the model instead of the order chosen: from `start` to `end`, seen in the direction
`seen`, from above without one. It counts the chosen parts that it meets, by where it first meets the wood of their blank
as it is seen; what begins at the same place, to 0.01 mm, counts in the order chosen. A part that it does not meet
stays as it is, and a note tells how many. Refused if it meets none. `along` and a line together are an error.

All but those shifted are **numbers by hand** (`Doc::by_hand`, in the file `numbers_by_hand`). They stand in the part list as they were given, also if
the same number was forced onto parts that differ or if equal parts got different ones; `list.check` tells both. Automatic numbering, that of
the list and that of `list.number`, does not change them, with `keep` or without, and gives none of them to another part. Only an equal part
that has no number of its own takes the number of its equals. `clear` hands the part back to automatic numbering. Numbers that came with
a file from another program do not count as given by hand.

## list.number

`start` (default 1), `keep` (default true), `by` (`group` default, `name`, `material`, `section`, `position`, `id`, `assembly`), `block`, `parts`, `storey`, `view`, `single`, `gapless`.
Equal parts share a number, also a new part and an old one. With `keep`, a number that is still right stays, whatever
`start` says; the strongest group of equal parts chooses first. New numbers go to the lowest free number from `start`
on, in the order of `by`: `position` is the middle of the blank, X, then Y, then Z, rounded to 0.1 mm. Without
`keep`, every number but those by hand is given anew. A note says how many of these there are. With none of these parameters the old numbering runs unchanged.

`by=assembly`: the outermost assemblies in the order of their numbers, those without one after them in the order in which they
were made, then the parts in none; within each as by `group`. Equal parts of several assemblies belong to the first. With
`block=100` each assembly begins at a hundred of its own, `start`, `start + 100` and so on: the first in which nobody has a
number, or the one in which the assembly has its lowest number already. If an assembly needs more numbers
than its room has, the command is refused and names the assembly and what it needs; the parts in none come last and may need more. `block` alone means `by=assembly`; with another `by` it is
refused.

**Some of the parts** (`parts`, `storey`, `view`, as in the lists; what several of them say holds together): only these get
numbers. The others are treated like parts with a number by hand: they keep theirs, also without `keep`, those without one get
none, and only an equal part takes a number of theirs. If a meant part has the number of another that differs from it, the meant
one gets a new one. With `keep`, a meant part whose equals outside have another number stays apart from them, as with numbers by
hand; without `keep` it joins them. Refused if none of the parts is in the lists.

`single` takes no two parts as equal, so each gets a number of its own; `list.check` tells such parts then as
`equal_numbers_differ`. `gapless` looks for the first numbers from `start` on of which as many are free in a row as new ones are
needed, and a note names them. With `block` it is refused.
