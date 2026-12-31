# Load plan

Which elements go on which lorry, and where, so that the crane takes them off in the order in which they are put up. It is a proposal that somebody changes, and no proof that the load is secured.

## 1. Limits and where they come from

| What | Value | Source |
|---|---|---|
| Width of vehicle and load | 2550 mm | § 32 (1) StVZO, § 22 (2) StVO |
| Height of vehicle and load | 4000 mm | § 32 (2) StVZO, § 22 (2) StVO |
| Platform of a usual trailer | 13600 × 2480 mm | inner size of flat and curtain-sided trailers as dealers give it (13.6 × 2.48 m) |
| Height of the platform, payload | 1200 mm, 24000 kg | usual values of the trade, assumed; typed for each lorry |
| Securing | not checked | § 22 (1) StVO, VDI 2700, DIN EN 12195 |

Axle loads (§ 34 StVZO), permits for special transports and lashing are up to the haulier. Every note, list and sheet says so. The laws are at gesetze-im-internet.de.

## 2. Order of putting up

Storey by storey from below: the floor that the walls stand on, outer walls, inner walls, then the floor above. Roofs come last. Within that by element number. An inner wall is one that the U-value takes for one: its group says so, or its layers are the same from both sides. `order=3 5 1-2` puts these numbers first, in this order. A number that is no element of the plan is an error. `numbers=3 5 1-2`, or the bare numbers behind the word, plans only these, whatever is selected. If the plan before had more elements than the new one, a note says how many.

## 3. Packing

Elements are taken in that order. Each goes on the open load as long as everything fits, otherwise a new load begins. A load holds what stands (walls) or what lies (floors, roofs), never both. The first lorry of the list is the usual one. If an element does not fit on it even alone, the first other lorry that takes it begins a new load. If none does, it is a load of its own, marked as a special transport with the measure that is too large, and the open load stays open. There is no search for a better answer.

An element whose weight is not known is put on no lorry; the answer names it and why. If that holds for all of them the plan is refused.

**Standing.** An A-frame (`frame`, 400) stands along the middle of the platform. An element goes to the lighter side, to the left if both are equal, and to the other side if it does not fit there. A side is filled in rows from the outside inwards; a row is filled along the platform until its length is used up, and stands in the middle of it. A row is as thick as its thickest element. All rows of a side have to fit between the frame and the edge of the platform (at most 2550 in all). What was put on first is outermost and comes off first. If one side is heavier by more than `difference` (1000 kg), a note says so. There is no gap between elements; a wider frame leaves room for wedges.

**Lying.** What is put up later is further down. Only if a limit would be broken that way, the larger element is further down instead. Areas are rounded to 2 m² for that, as elements that differ by a few centimetres lie well on each other in any order; of equal ones the one that is put up later is further down. Within a layer the one that is put up first comes off first, as long as every element stays in its layer that way. Layers are filled from below along the platform, with battens (`battens`, 80) between them. A layer is at most 300 longer than the one below, and never longer than the platform. An element is at most 300 wider than the narrowest one that lies under it by more than 300 of its length. The longer side of an element lies along the platform. An element may be as wide as the road allows (2550), but stick out over each side of the platform by no more than 50, because floors and roofs are divided into widths of 2550 by default. Stacked by size, a narrow strip that is left over may lie on elements of its storey that are put up before it, and a note says so. An element that would cover one of another storey begins a new load, so no roof lies on a floor.

## 4. What is stored

For each load the lorry with its values and the keys of the elements on each side, in the order in which they come off; for each element its number, name, size, weight and its turn. Places are never stored: they are worked out from the elements as they are. So the plan follows the elements, and nothing changes its load by itself.

The list, the sheets and every command of the plan say: which elements have another size (more than 1 mm) or weight (more than 1 kg), another number, are gone, or are on no load; what does not fit any more; what is put up earlier than something that comes off before it; what is put up earlier than something on an earlier load, with both loads, as the lorries come one after the other, and with a special transport among the two that both lorries are needed at once; whose weight is not known: the load then has the weight of the others, as "at least", no centre of gravity and no difference between the sides, and it is said that the payload cannot be checked. `load.plan keep=yes` takes over the present values, forgets what is gone, and moves nothing. Any other value beside it is refused by its name, unless the plan has it already.

`load.move` obeys even if something does not fit then, and says it. Only a wall on a load that lies, or the reverse, is refused. An element that is there already stays, a note says so, and there is no undo step. An element that the plan does not know yet gets the turn that a new plan would give it.

A file is hostile: a load whose lorry makes no sense is dropped, an element counts on the first load that names it, at most 10000 loads and elements are read, and a turn is at most 10000.

## 5. Output

`list.export layout=loads`: a row for each element with load, side, place, row or layer, number, name, sizes, weight and its distance from the headboard. Below each load a sum with weight, centre of gravity from the headboard, the difference between the sides, the height with the platform, the lorry and all remarks. The window shows the same rows; above them stands only what has changed since planning.

`load.sheets`: a sheet for each load by the ways of the plan sheets: from the left, from the rear, from the right (standing loads) and from above, elements as boxes with their numbers, platform and frame, the height of the load from the top of the platform, a list with sizes, weight and place, sums, and the centre of gravity. `sheet.check` names those that are out of date. Each sheet names the elements that a plan for all has on no load, so it is out of date too when these change.

Weights are those of the element list, rounded up to whole kilograms. The answers, the list and the sheets say in one sentence what they leave out (screws, fittings, battens, frame, and what the remarks of the element list name) and what in them is estimated. Another one says that the plan is a planning aid, no proof that the load is secured, and to be checked by a professional.

A delivered lorry whose name and values nobody has changed is called as in the language of the list or sheet.
