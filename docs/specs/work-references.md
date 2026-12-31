# Work by hand keeps its reference

## Ends

A line is a wall plate, joist, rafter or batten as the recipe makes it
whole. A stop is a piece end. It can belong to the outside of the line
or to one side of an opening, dormer, flush girder or element joint.

A step (a recess open towards just one end), a plane cut across the
timber and an end cut belong to the first stop met along the line going
from the closed side towards the waste. This is already in the planes
or the end direction, including in older files. No new file key.

* When the line changes, look first for the owner, then the station.
  When only features change, prefer a unique same-sided station. Work at
  the outside end stays there even when a division changes its piece.
* Follow the feature that made the stop, keeping the distance
  along the timber. If the feature goes or misses the row, report the
  work by name. Close a step at the old stop and leave it in place as
  a groove. Drop an end cut, not the rest of the line.
* Do not guess between candidates. Keep the existing rules where the
  line cannot be identified, and for changes of pitch at the same end.

Examples (mm): a 150 step at the end of a 4000 joist still cuts
3850–4000 after a stair divides it at 1520 and 2480. A step just before
the first header follows the stair 300 to 1670–1820. Removing the
stair leaves this groove there; a plane cut at that header goes instead.
With two stairs, a step just after the first header at 740 + 300 + 80
stays at 1120–1270 when that stair goes, not at the second stair.

When a roof opening alone renumbers a counter batten, the first piece
of each physical row keeps its timber and work. A displaced number
does not delete the timber on a neighbouring split row. A different spacing or overhang
is not a renumbering; see "A change of spacing".
A stair can leave too little wood for the first or last piece. The
remaining end at the header still belongs to the stair. A step at the
missing outer end waits there by name.
Two openings can leave no rafter between them. The lower neighbour
then ends at the first opening, not at the one named by the upper
neighbour. A closed step can wait outside a surviving blank.

## Both ends

A chamfer or a notch open at both ends has two references, even at zero
distance. Each end follows its own stop. If the stop goes the end stays
in place and becomes free. A division can leave only part of the edge
on one piece. Say so; never cut a second piece without asking.

Version 9 stores these as `bound.to` and `bound.far`. Each is `free`,
`line_start`, `line_end` or a numbered opening, dormer, girder or named
joint with side `before` or `after`. The planes hold the distances.
Existing drawings without the pair retain the earlier rule.

## Work with one reference

A new bore, screw or screw row on a line has one free station. A closed
notch or a birdsmouth without a partner is free unless measured from a
named end. When the stop disappears, the work becomes free. A division
that leaves no single piece large enough suspends the whole work.
It returns when there is room again. Until then the note and the check say
how many screws or bores it has, which of them lie outside its timber, and
that all of them are missing from hardware and lists.

Unlike 0.8.0, changing the length of the line alone does not move free
work. The position is measured in plan on the timber as built. A move
or turn of the whole construction carries the work with it. Changing
depth or diameter does not choose a new reference.

Version 9 stores just `bound.to` for this work, never a second distance.
An undivided rafter can still use the earlier roof words for notches.
Reading a drawing does not add references. A detached timber loses
the line reference.

## A change of spacing

Hand work follows the same numbered row, including work in drawings
without a stored reference. A counter batten follows the rafter under
it: extra short battens beside an opening do not change the count.
Along that row the same stops and free stations apply. If the row
itself disappears, report the work and its timber rather than moving
it to a neighbour. Undo restores both.

Whatever renews the timbers asks which old row a new timber continues.
A number alone answers that only while the rows are counted from the same
line:

- **Counted from another side or line** (rafters, joists, studs, wall
  counter battens): a row goes on in the nearest new one, at most half a
  spacing away and one in one; the counter batten goes with its rafter. A
  row without such a successor is gone and named. Setting the side back
  finds the same rows. Only the grid that begins elsewhere is matched so:
  where the studs change their side and the counter battens have a grid of
  their own, these go on by number. The distance counts across the rows
  alone, not a deeper timber or another pitch.
- **Overhang, pitch or sides of a roof:** its battens go by their course,
  counted from the eaves. Free work keeps its place along the house.
- **Height of a wall, or its plates:** studs and upright counter battens
  end at the head, so a step or cut open to it goes with the head, also
  when the foot moves at the same time. The other work goes with the foot.
- **Openings and dormers:** the counter batten on a trimmer belongs to
  that opening. It goes with it and its work is named. An upright counter
  batten that comes to lie before a window at another spacing keeps its
  work waiting, by name.
- **A step at a splice of battens** has no stop to go with. When the
  splice moves, the step stays closed where it is, or waits there. The same
  holds at the valley of a dormer, where battens end slanted, when the
  dormer goes; with the dormer back it is a step again.
- **What waits takes nothing off.** Work that no single piece holds as a
  whole is not cut in part. It waits by name, also after saving, and is
  cut again where one piece holds all of it. If its own piece is gone,
  another of the same row keeps it; only with the whole row is it gone.

## Seeing and changing it

`joint.recess`, `joint.drill` and `fastener.create` take `tied`: `free`,
`start` or `end`. The last two mean the stop at which *this piece* begins
or ends; the program finds its owner. `joint.chamfer`, and `joint.recess`
for a notch open at both ends, take `tied_start` (`free`, `start`) and
`tied_end` (`free`, `end`). All are optional, and nobody is asked for them.
`joint.edit` takes them in `params`; `null` means `free`. Setting a
reference moves nothing. Said when the work is made, it goes before what
the measures alone would give.

So a bore or a screw in one timber can be tied to an end as well; without
`tied` it is free. Changing its place keeps the chosen reference.
Changing `from_start` or `from_end` of a chamfer counts from the end of
the piece and ties that end to it again. A closed notch that is drawn out
over the whole piece gets the two references of a new one, and a groove
that becomes a closed notch gets one.

A value that comes back as `params` showed it is no choice: the stop it
was tied to keeps it, even if another one ends the piece by now. A value
given alone always means the stop at which the piece ends now. Presets
do not take a reference.

The last rafter below a dormer runs on behind its front, so nothing above
it names the stop; its end belongs to the dormer all the same. A jack
rafter keeps the reference to its end at the hip or valley when pitch or
height change: the work then moves by what the timber grew.

`JointView::references` gives the parameter and one word: free, timber
end, opening 1, girder 2, dormer 1, joint. `params` has the value beside
it. On a rafter in one piece the older words of the roof read the same:
foot, ridge, high edge and break are the timber end, a place in the
building is free. Work without a stored reference shows nothing: what an
older drawing does with it is worked out only when the line changes. A
step, an end cut and a plane cut show nothing either; they always go
with the end they are open to. In the properties the row is then left
out; `joint.edit` can still give an older notch, chamfer or bore a
reference.

Refused, with the reason: work on a timber that is no piece of a line or
that somebody turned round, a joint, bolt or bore of several timbers, a
step, the wrong one of the three parameters, and a stop without an owner
such as a splice of battens. Where nothing can be chosen, no row is shown.
A reference alone never changes the body: if work reaches beyond its piece
and would be cut differently with the new one, now or when it waits, that
is refused too.

## Before the change goes into the drawing

After refitting and releasing stops, every joint, even one switched off,
must still be a record the reader can take without repair. Its measures,
partners, further pieces and stop must agree, and all the timbers it
names must still exist. A screw row on both sides of a saw cut may name
both timbers but cannot still count from an end of just one. Refuse a
bad record by joint and timber before committing the change. Do not
mend it here. Opening an old drawing can still release a bad stop and
tell the carpenter. This is a check of records, not of where the work
cuts the wood.

A successful change warns once about any unexplained disappearance of
work made by hand. Compare the old joint numbers, except those made by
the old construction or its screw rules, with all final numbers. A
waiting or disabled joint is still there. A different new joint does
not balance a loss. Count only the numbers explicitly released, replaced
by work still present or actually named in a surviving loss notice. A
shortened list does not explain the numbers it leaves out. Give the
remaining numbers with their old timbers and point to Undo. This check
belongs to the change alone, not to undo, redo or opening a drawing.
It does not detect work that moved under the same number.

When assemblies are made alike, pair the old timbers of each target
with the copies in their place. Count a joint as carried only once and
only for the same work on the corresponding timbers. An outward joint
without such a counterpart still counts as lost. Taking a drawn detail
already names the timbers taken without their work; do not warn twice
for those. Above ten losses, give ten and the number remaining, with
the whole list in the details.
