# As measured: rooms from lengths, floors out of level, walls out of plumb

For recording old buildings with tape and laser. Three stages, each built, landed and useful alone, in this order: **A** outline from
lengths, **B** floor out of level, **C** wall out of plumb. Section 3 comes before them. Public sources, read on
28.12.2026: <https://en.04.cadwork.com/survey-reverse-engineering/>, <https://de.04.cadwork.com/pointcloud/>, <https://en.04.cadwork.com/element-module-cadwork/>. They say nothing about
leaning walls, floors out of level or the misfit of a survey; the rules here are our own geometry.
Not here: walls with a belly, twisted walls (two leans), joists that sag one by one, point clouds.

Words: *k* = lean = millimetres outwards at the top / height, outwards = away from the inside face; *q* = √(1 + k²); *foot* = height at
which the wall stands; *t* = depth from the inside face; all lengths in mm. "Command" names are written id, `english`/`deutsch`.

## 1. What a carpenter does

1. **Ground plan, upright.** Measures four sides and both diagonals, types them (`tapeoutline`, `aufmass`) and gets four walls that close.
2. **Floor.** Puts a floor on them, types the clear heights in the four corners. The floor lies in the plane that fits best, the walls end at it.
3. **Walls out of plumb.** Chooses a wall, `drehen` by its angle, or types the millimetres of the plumb line. Neighbours, floor and room follow.
4. **Reads** the room list, the ground plan ("Decke 2421 bis 2496") and the check, and puts new upright walls and level floors into the old room as always.

Example, used all through section 6:

| He types | He gets |
|---|---|
| `aufmass seiten="5200; 4071; 5177; 3981" diagonalen="1-3: 6555; 2-4: 6590" höhe=2480` | 4 walls, 20.9 m². The second diagonal is 10.8 longer than the others make it; spread evenly no length is off by more than 2.7 |
| `decke`, then `deckendaten höhen="2480; 2415; 2450; 2490" raum=1` | plane with a slope of 1.2 %, off by 6.1 at most; clear height 2421 to 2496 |
| wall 2 chosen, `drehen achse=y winkel=0.7` | wall 2 leans outwards by 30.3 over 2480; walls 1 and 3 are cut to it; one `zurück` undoes it |

The values of the second and third row in section 6 are those of a room with the corners (0;0) (5200;60) (5090;4130) (-85;3980), so that they
do not depend on stage A.

**A joist that hangs lower than its neighbours** is entered by hand, today and afterwards: choose it, `modify.move` down by the measured millimetres. It is
a change by hand and stays when the floor is made anew. `heights` is for the floor as a whole.

## 2. The stages

German short names (`names.rs`) stand in brackets. Every change is one undo step; a refusal changes nothing. Notes and refusals are word for word;
numbers in them are examples.

### 2A. Outline from lengths and diagonals

**Command** `survey.outline`, `tapeoutline`/`aufmass`, title "Outline from measured lengths" / "Umriss aus Maßen".

| Parameter | Label en / de | Meaning |
|---|---|---|
| `sides` (`seiten`) | Lengths of the sides, in order / Längen der Seiten, der Reihe nach | n numbers, 3 to 24; side 1 runs from corner 1 to corner 2; counter-clockwise seen from above |
| `diagonals` (`diagonalen`) | Diagonals / Diagonalen | `1-3: 6555; 2-4: 6590`; a comma with a space or a space separates as well, the colon may be missing |
| `inward` (`innenecken`) | Corners that point into the room / Ecken, die in den Raum springen | `4; 5`, or `0` for none; only needed if the lengths fit more than one outline |
| `measured` (`gemessen`) | Measured / Gemessen | `inside` innen (default), `outside` außen |
| `thickness` (`dicke`) | Thickness of the walls / Wanddicke | needed once with `outside`, unless `build_up` says it |
| `misfit` (`abweichung`) | What does not fit / Abweichung | `spread` gleichmäßig verteilen (default), `keep` an einer Ecke lassen |
| `at`, `direction` (`stelle`, `richtung`) | Corner 1, direction of side 1 / Ecke 1, Richtung der Seite 1 | default 0;0 and X |
| `height`, `build_up` (`höhe`, `aufbau`) | as in `wall.create` | with a height the walls are drawn, else lines of the outline (aid lines) |

**Rules.** n − 3 diagonals that cut the outline into triangles without crossing each other settle it, every other one is a check. Which ones settle is
chosen, not typed: of all sets that can be had the one that the checks fit best (least squares of what they are off). A flat triangle moves its corner by
centimetres for a millimetre, so it settles only if there is nothing else. If the set that was typed first gives the same outline (corners within 5)
and fits as well (within 5), it counts. A triangle may lie on either side of its diagonal, so a diagonal may run outside; what counts is that the sides do not cross
and that the corners named in `inward`, and no others, point into the room. `keep`: the outline of the settling
measures stays, the misfit is told at the corner that the checking diagonal ends at and that was laid last. `spread`: least squares over all sides and
diagonals with equal weight, corner 1 and the direction of side 1 fixed. With `outside` each side is moved inwards by the thickness and the
corners are met anew. Walls: one for each side, inside face on the outline, all in one step, corners and names as from `wall.create`.
The answer has `corners`, `outline` (as `floor.create` takes it), `area`, `misfit` for each checking diagonal and `left` for each length, and
`walls` if there are any. Nothing new is stored. A later change of a length is a new outline.

**Built** (`survey.rs`, the geometry in `taped.rs`). What the rules above leave open:
- `corners` belong to the measured lengths, so with `outside` they are the outer ones, and so is corner 1 at `at`; `outline` and `area` are those of the inside faces.
  `off` in `misfit` and `left` is measured less worked out. Without walls the answer has `aids`.
- **Search.** The shapes of a stretch of the outline between two corners with a known distance come from those of the shorter stretches on the triangle over it, on both sides. Of each
  stretch the 16 that fit best are followed, those within 1 of each other once. That is every set for a room of up to about 8 corners, and bounds 24 corners with
  all 252 diagonals. Nothing in it depends on the order of typing.
- **More than one outline.** All shapes that are left are spread; those with corners within 5 are one. If another fits as well as the best (its largest rest at most 5 more), the command refuses,
  names the corners that are open and the diagonal that tells the outlines apart best, inside all of them if there is one. This is judged after spreading: before, the two sets of
  the example lie more than 5 apart themselves. If a shape that fits as well was left out of the search, and a diagonal of the outline is crossed by no other, it refuses too.
  An outline that is somewhere narrower than 100 does not count beside a wider one. A corner less than 30 off the line of its neighbours may stand on either side of it, unless another
  outline agrees with `inward` in full.
- **Too much for a tape.** Spreading hides an error: of 200 in a diagonal of four corners about 50 are left in each length. So a length is held against the outline of all others:
  what it is off after spreading, divided by the share s of its own error that is left there (1 − leverage of the least squares). Suspect is the length with the most
  off / √s; if several have the same within a millionth, as with a single check, the one with the largest s. A length nothing checks (s under a millionth) is never suspect. It is refused if off / s is too much. Judging each length by off / s alone refuses sound surveys: in a corridor of
  10000 x 2400 whose diagonals differ by 7 a short side is off by 30.3, because its share is 0.014. Which length is wrong nobody can tell with few checks, so it is named as the first to measure again.
- **What to measure next.** If `inward` names one corner, all proposed diagonals start there, and those run inside. With several such corners the numbers alone do not say what runs
  inside; the proposals start from these corners where they can and never cut off nothing but such corners.
- The proposed further one runs inside and crosses the most of them; an outline
  where none does gets no proposal. A diagonal that is off by less than 0.05 gets no note.
- Three corners in one line (within 0.05 of the lengths) settle nothing. If nothing else is there, the refusal names a diagonal that helps. Sides that come within 1 of each other count as crossing.
- `thickness` that differs from the build-up that is drawn gets a note. No `build_up`: the walls of the settings or of the chosen group, as `wall.create` without one.
- A room measured clockwise comes out as its mirror image. The lengths do not show it; help, label and manual say how the corners count.

| Note | Notiz |
|---|---|
| Diagonal 2-4 is 10.8 longer than the other lengths make it. This is spread over all lengths; none is off by more than 2.7. | Diagonale 2-4 ist 10,8 länger, als die anderen Maße ergeben. Das ist auf alle Maße verteilt, keines weicht mehr als 2,7 ab. |
| Diagonal 2-4 is 10.8 longer than the other lengths make it. This is left at corner 4. | Diagonale 2-4 ist 10,8 länger, als die anderen Maße ergeben. Das bleibt an Ecke 4. |
| No length checks this outline. Another diagonal, 2-4, would. | Kein Maß prüft diesen Umriss. Eine weitere Diagonale, 2-4, würde es tun. |

| Refused | Abgelehnt |
|---|---|
| 5 corners need 2 diagonals that do not cross, 1 is given. Measure 1-4 as well. Each has to run inside the room; if a corner points into it, measure from that corner. | 5 Ecken brauchen 2 Diagonalen, die sich nicht kreuzen, angegeben ist 1. Miss noch 1-4. Jede muss im Raum verlaufen; springt eine Ecke in den Raum, miss von dieser Ecke aus. |
| These lengths fit two outlines: corner 3 points into the room or not. Measure 1-3 as well, or name the corners that point into the room: inward=3, or inward=0 for none. | Diese Maße passen auf zwei Umrisse: Ecke 3 springt in den Raum oder nicht. Miss noch 1-3, oder nenne die Ecken, die in den Raum springen: innenecken=3, oder innenecken=0 für keine. Sind mehrere Ecken offen, steht „zum Beispiel“ davor (in English "for example"), denn die Lösung ist es dann nicht sicher. |
| 5200, 4071 and 9500 make no triangle: 5200 and 4071 together are only 9271. Check side 1, side 2 and diagonal 1-3. | 5200, 4071 und 9500 ergeben kein Dreieck: 5200 und 4071 sind zusammen nur 9271. Prüfe Seite 1, Seite 2 und Diagonale 1-3. |
| Diagonal 2-4 is measured as 6950, the other lengths make it 6579. That is too much for a tape. Which length is wrong does not follow for certain: measure this diagonal again first, then the other diagonal, then the sides. | Diagonale 2-4 ist mit 6950 gemessen, die anderen Maße ergeben 6579. Das ist zu viel für ein Maßband. Welches Maß falsch ist, steht damit nicht fest: Miss zuerst diese Diagonale nach, dann die andere Diagonale, dann die Seiten. |
| Side 3 crosses side 1. Diagonals have to run inside the room, and the corners count counter-clockwise. | Seite 3 kreuzt Seite 1. Die Diagonalen müssen im Raum verlaufen, und die Ecken zählen gegen den Uhrzeigersinn. |
| Lengths measured outside need the thickness of the walls. | Außen gemessene Längen brauchen die Wanddicke. |

**Limits.** Lengths 100 to 100,000. "Too much for a tape": over 1 % of the length and over 30, against all other lengths.

### 2B. Floor out of level

**First delivery (B1).** A measured joist floor in one piece, with ordinary layers and upright walls
against both faces. Heights follow the supplied outline order (on edit without an outline, the stored order).
The level at the first measurement and the gradient define the plane; layer thicknesses are normal to it.
A level result needs no slope. The comparison at a junction uses the actual foot, not the height at the start of the wall.
On a change back to level remove the automatic ties only. A hand-set tie remains. Name both wall and floor once
for each lost tie. Settling a floor left behind by a moved wall restores the contact. Say that a level result
is level, not that it slopes by zero. A later delivery adds turning about a horizontal axis and production views.

**Stage B1: readings and contacts.**
- Evaluate the plane at the point in question, including the raw joist top, finished top, joist underside and
  finished ceiling. The permit section follows both faces at the ends of each cut interval. If a slab cannot
  be shown, name it. Plans and sections show the lowest and highest finished corner. For an IFC elevation,
  storey title or list use the lowest finished corner in the outline, irrespective of reading order.
- Report each upper wall’s signed change at its own start. With `wall.above height=…`, measure from the floor
  there. Name unequal tops and give the command to make them level. Refuse or report an uneven bearing
  when adding a floor or roof above them.
- Lead the outer layers along the sloping edge. Where not supported, name the open edge in the answer and
  in `model.check`, and resume coverage on levelling. A timber-framed wall needs a level sill: refuse it on a slope.
- If rotation out of plumb dissolves a wall into parts and a room disappears, name the lost room in the answer.

**Parameters**, new in `floor.create` and `floor.edit` (`decke`, `deckendaten`):

| Parameter | Label en / de | Meaning |
|---|---|---|
| `heights` (`höhen`) | Heights at the corners / Höhen an den Ecken | one for each corner in the order of the outline; with `room` one for each corner of the room. One number for all: level again |
| `room` (`raum`) | Measured in room / Gemessen im Raum | number of a room below: the heights count from its floor and at the corners of its outline, the first where its lowest numbered wall begins |
| `points` (`punkte`) | Measured points / Gemessene Punkte | three or more points in space, typed or clicked, instead of `heights` |
| `measure` (`bezug`) | there already: underside, top of the joists | new choice `ceiling` "Finished ceiling" / "Fertige Decke": below the layers under the joists. Default with `room` |

**Turning.** `modify.rotate` of all parts of a floor about a level axis changes its slope; the height under the axis stays, without `centre` that in the middle of
the outline. Its answer gives the four heights.

**Rules.**
- Three heights are a plane. More: least squares of the heights over the plan. The answer gives `heights`, `off` for each and `slope` in %.
- The note names the face that was measured: "its underside" for the joists, with `measure=ceiling` "its finished ceiling" / "die fertige Decke", which lies lower by the layers under the joists.
- **Built** as today, level, and laid into the slope as a whole by `Place` (section 5). Lengths of joists are measured along the slope, sections and openings are square to
  the floor. The outline is the plan of the underside of the joists; ends are square to the joist and set back by slope × depth, so that nothing stands past the
  outline (2.8 at 1.2 % and 240). Rim joists are set back in the same way.
- **Layers** of a sloping floor end in the same way, each for itself: sheets, boards, battens, membranes and filled fields above and below are set back so far that the outer face
  of the layer reaches the outline and nothing stands past it. Where a side was made straight for the joists, both faces clear the side as it was drawn. They are not cut plumb: a sheet is sawn square on the site, and its length and width in lists and drawings are those of the
  solid. At 2 %, joists of 240 and sheets of 22 the sheets end 0.44 behind the joists; a level floor
  on the same line has a gap of that size to them at the lower face and touches them at the upper one. Where both floors slope on in one direction, the higher one reaches the line with its upper edge
  and the lower one stays behind it with its upper edge: the gap is slope × depth to the top of the layer at both faces, 5.24 at 2 % and 13.08 at 5 %.
- Girders lie in the slope. Posts stay upright and get their length at their own place; their top is cut to the girder where the wedge is over 1 mm (8.0 at 5 % and 160).
- **Walls below** that end at the floor within 50 are linked to it: their upper edge is the underside of the floor over them, along the wall and across it.
  They follow later changes of the floor. `wall.edit top=floor` (`oben=decke`, "At the floor" / "An der Decke") links a wall by hand, `top=level` or `heights` ends the link.
- **Level cut.** Where a floor slopes across a wall by more than 1 over the thickness of a layer, uppermost plate, sheets and battens get a cut in the plane of the floor; the plate
  keeps its full height at the thinner side. Up to 1 the layer ends at the lower side and the wedge stays. The same rule serves the foot.
- **Walls above** with `on_floor` stand upright on the slope: `foot` follows it along the wall, the level cut across it. `base` is the height where the wall starts.
- Stairs reach the floor at the place of their last step. Rooms: section 4, group *room*.
- **New into old.** A level floor above or below a sloping one within 300, or an upright wall along a leaning one within 300 (stage C), gets a note with the smallest and largest gap. No parts are made for it.

| Note | Notiz |
|---|---|
| Floor 1 slopes by 1.2 %. Its underside lies between 2421 and 2496. The measured heights are off this plane by 6.1 at most, at corner 4. | Decke 1 hat 1,2 % Gefälle. Ihre Unterkante liegt zwischen 2421 und 2496. Die gemessenen Höhen weichen höchstens 6,1 von dieser Ebene ab, an Ecke 4. |
| Walls 1, 2, 3 and 4 end at floor 1 and follow it. | Wand 1, 2, 3 und 4 enden an Decke 1 und gehen mit ihr mit. |
| Between floor 2 and floor 1 there is a gap of 12 to 87. | Zwischen Decke 2 und Decke 1 ist eine Fuge von 12 bis 87. |

| Refused | Abgelehnt |
|---|---|
| The floor has 4 corners, 3 heights are given. Give one for each corner, or three points. | Die Decke hat 4 Ecken, angegeben sind 3 Höhen. Gib für jede Ecke eine an oder drei Punkte. |
| These points lie in one line, they do not say how the floor slopes. | Diese Punkte liegen auf einer Linie, daraus ergibt sich kein Gefälle. |
| The floor would slope by 7.1 %. Up to 5 % it counts as a floor out of level; more is a roof or a wrong measure. | Die Decke hätte 7,1 % Gefälle. Bis 5 % gilt sie als schiefe Decke; mehr ist ein Dach oder ein falsches Maß. |

The refusals of other commands stand in section 4. **Limit:** slope 5 %.

### 2C. Wall out of plumb

**Parameters**, new in `wall.create` and `wall.edit` (`wand`, `wanddaten`), fields "Out of plumb" / "Aus dem Lot":

| Parameter | Label en / de | Meaning |
|---|---|---|
| `lean` (`schiefstand`) | Top stands out by / Oben nach außen um | mm, minus inwards, 0 upright |
| `lean_over` (`auf_höhe`) | Measured over a height of / Gemessen auf Höhe | default: height of the wall |
| `points` (`punkte`) | Measured points of the inside face / Gemessene Punkte der Innenseite | three or more: best plane; gives lean and line, the ends stay where they are along the wall; the largest distance is told |

**Turning, the usual way.** `modify.rotate` with all parts of a wall, about a level axis within 5° of its line: the wall leans by that angle, k = tan of it. More exactness would refuse
the usual case: wall 2 of the example runs 1.5° off Y. The axis is taken along the wall. Without `centre` it is the foot line of the inside face, so the foot stays; with `centre` the face turns
about that height, and its line moves to where the turned face meets the foot. Several walls: each about its own foot line. A second turn adds its angle.
Another axis, or beyond the limit: plain parts as today, only the note says why. About Z: as today.
The field shows the angle beside the millimetres, `drehen` shows the millimetres in its answer.

**Rules.**
- Stored is k as `out` over `over`; a wall made higher keeps its angle.
- **The height that was given holds**, measured upright; studs get longer by q. Lengths along the wall stay. Sills, heads, noggings and openings are measured
  along the face from the foot, as somebody measures who holds the tape against the wall.
- All layers, openings, windows, battens and the facade lean. Foot and top get the level cut of 2B.
- **Ends.** Each layer ends in the plane of the neighbour's face, leaning or not. Square corner of a leaning and an upright wall: the ends of the leaning one stay as they are, the
  upright one is cut to it. Mitres and corners of two leaning walls lie in the plane through both corner lines. The existing rule for end studs holds: slanting side up to 2.5 times
  the width, beyond that a timber of its own in the tip. Backing studs of a tee or corner stand upright in their own wall, at the neighbour's place at half height.
- **What lies on top goes along** by as much as the top moves: outline of a floor, eaves of a roof, walls above, by the rules by which they follow a wall that is moved today. Whether a wall went aside is asked of
  its foot and of its top. `wall.above` takes neither the lean nor the sloping foot of the wall below: the new wall stands upright at its top.
- A gable and the wall under it lean as one.
- Back to 0: the same house as before, byte for byte.

| Note | Notiz |
|---|---|
| Wall 2 leans outwards by 30.3 over 2480 (0.7°). Its foot stays where it is. | Wand 2 steht auf 2480 um 30,3 nach außen (0,7°). Ihr Fuß bleibt, wo er ist. |
| Walls 2 and 4 lean by 0.7°, each about its own foot. | Wand 2 und 4 neigen sich um 0,7°, jede um ihren eigenen Fuß. |
| Wall 2 leans about the height 2480. Its line at the floor moves inwards by 30.3. | Wand 2 neigt sich um die Höhe 2480. Ihre Linie am Boden wandert um 30,3 nach innen. |
| The measured points are off this plane by 4 at most. | Die gemessenen Punkte weichen höchstens 4 von dieser Ebene ab. |
| At the corner of walls 1 and 2 the sheet has no wood behind it at the top. | An der Ecke von Wand 1 und 2 hat die Platte oben kein Holz hinter sich. |
| Between wall 6 and wall 2 there is a gap of 12 to 42. | Zwischen Wand 6 und Wand 2 ist eine Fuge von 12 bis 42. |
| Only 3 of the 21 parts of wall 2 were turned. The wall itself stays upright. | Nur 3 der 21 Teile von Wand 2 sind gedreht. Die Wand selbst bleibt im Lot. |
| Wall 2 was turned about an axis across it. Its parts are plain parts now. | Wand 2 ist um eine Achse quer zu ihr gedreht. Ihre Teile sind jetzt einfache Hölzer. |
| Turned by 3.5°, wall 2 is more than out of plumb (up to 2.9°). Its parts are plain parts now. | Um 3,5° gedreht ist Wand 2 mehr als schief (bis 2,9°). Ihre Teile sind jetzt einfache Hölzer. |

| Refused | Abgelehnt |
|---|---|
| Wall 2 would lean by 6.1 %. Up to 5 % (124 over 2480) it counts as a wall out of plumb; more would not stand, or the measure is wrong. | Wand 2 stünde um 6,1 % schief. Bis 5 % (124 auf 2480) gilt sie als schiefe Wand; mehr bliebe nicht stehen, oder das Maß stimmt nicht. |

**Limit:** 5 %, for the whole wall. The refusals of other commands stand in section 4.

## 3. Stage 0: the silent case

A floor stays level when a wall under it is lowered, and its joists hang in the air: 0.7.0 says nothing in the answer nor in the check (tried with 65 at one end, 65 and 180 along the whole wall).
Nothing new is stored, the file version stays. The pattern is `aloft.rs`, which does the same for roofs.

- **When, as a note of the change:** a wall that carried the floor before the change ends more than 3 below it afterwards, anywhere along the joists that lie over it.
- **When, in the check:** joists that **end** over the wall: gap over 3 and up to 300, and another wall still carries the floor. Joists that **run on** over it: up to 20 nothing, because partitions stand 10 to 20 lower on
  purpose; over 20 and up to 300 a remark that names the gap and does not say that a bearing is missing. A wall lower than that is one of half height and meant so.
- **Where:** as a note of every command that changes walls (`edit_plans_with`, beside the remarks for roofs), and as a warning of the kind `above` in `model.check` (its label becomes "Roofs and floors above walls that no longer carry them" / "Dächer und Decken über Wänden, die sie nicht mehr tragen"), at the joist with the largest gap,
  with the uppermost plates of the wall as its parts. Once for each wall. What was there before a change is not told again.

| Text | |
|---|---|
| en | Floor 1 lies up to 65 above wall 1: its joists have no bearing there. `wall.edit wall=1 height=2480` brings the wall up to it again. |
| de | Decke 1 liegt bis zu 65 über Wand 1: Dort haben die Balken kein Auflager. `wanddaten wand=1 höhe=2480` bringt die Wand wieder darunter. |

After stage B the second sentence offers `top=floor` instead.

## 4. What refuses a leaning wall or a sloping floor

**One place refuses.** A validator at the end of `settled` (`recipe.rs`), which returns a `Result`, knows every row below. So nothing gets around it: no other command, detail group, `modify.move`, `modify.copy`, `modify.rotate`, paste, insert or `wall.above`. What runs after it, `element_screws::follow` and
`settle_lifts`, asks the same validator. **Opening a file never fails because of it:** the drawing opens, `model.check` names the combination, and only the command that would need it is refused.

`…` is "Wall 2 is out of plumb." / "Wand 2 steht nicht im Lot." or "Floor 1 is out of level." / "Decke 1 liegt nicht waagerecht.". The same sentence, turned round, comes when a wall or floor that has such a thing is to lean or slope:
"Wall 2 is divided into elements. Take the division away first, then it can lean." / "Wand 2 ist in Elemente geteilt. Nimm erst die Teilung weg, dann kann sie sich neigen."

| What | Sentence en | Satz de |
|---|---|---|
| `wall.divide`, `wall.joint`, `floor.divide`, `floor.joint` | … It cannot be divided into elements yet. | … Das lässt sich noch nicht in Elemente teilen. |
| `load.plan`, lifting points, slings | … It cannot be hung from the crane or loaded yet; its weight is in the lists. | … Das lässt sich noch nicht am Kran anschlagen oder verladen; das Gewicht steht in den Listen. |
| storey lap | … The sheathing cannot lap over the storey joint here yet. | … Die Beplankung kann hier noch nicht über den Geschossstoß laufen. |
| skirt over the floor edge | … The facade cannot be led over the floor edge here yet. | … Die Fassade kann hier noch nicht über den Deckenrand laufen. |
| canopy at the wall | … A canopy cannot be fixed to it yet. Draw one that stands free. | … Ein Vordach lässt sich daran noch nicht befestigen. Zeichne eines, das frei steht. |
| batten at the foot | … It gets no batten at its foot yet. | … Sie bekommt noch keine Fußlatte. |
| railing on a sloping floor or against a leaning wall | … A railing cannot stand here yet. | … Hier kann noch kein Geländer stehen. |
| timber-framed wall up to a sloping floor | … A timber-framed wall has one height. Give it with `height`. | … Eine Fachwerkwand hat eine Höhe. Gib sie mit `höhe` an. |

**The weight is not refused**: `list.elements` gets it from `weighed_or_why` in `lifting_points.rs`, so weight and lifting points become two questions, and only the second is refused.
**Dormers and stairs are not refused**: a dormer stands on the roof and makes upright walls of its own, a stair reads floors and no wall. Both fall out.
A timber-framed wall has a recipe of its own; turned about a level axis it becomes plain parts as today, with today's note.

## 5. The one place

`frato-wall/src/lean.rs`, new:

```rust
impl Wall {
    /// How far the face at depth `t` stands off the line of the wall in plan, `h` above the foot, measured upright.
    /// Outwards is plus. Upright: `t`.
    pub fn face_at(&self, t: f64, h: f64) -> f64   // t * q + k * h
    /// Along the wall for an upright height: h * q.
    pub fn along_face(&self, h: f64) -> f64
}
```

`frato-session/src/wall_plan.rs`: `pub(crate) fn line_at(wall: &Wall, t: f64, h: f64) -> [DVec2; 2]`, start and end of that face in plan. Nobody else reads `lean`. `lifting::ring` and `wall_outline::studs`
get the height as a new parameter without a default, so that the compiler shows every caller; so do `storeys`, `along`, `gables`, `roof_walls`, `floor_walls` through them. `frato_wall::covered(set)` stays (at the foot) and gets a sister
`covered_at(set, height)` for rooms, sections and what lies on top.

Floors: `FloorPlan::height_at(Surface, DVec2) -> f64` and `heights(Surface) -> [f64; 2]`, `Surface` = `Bottom | Joists | Top | Ceiling`. `bottom()` and `top()` **go away**; the compiler then lists the readers.

**The foot in plan** is `face_at(t, 0)` = t · q. `WallGeo::world(u, t, 0)` below gives t / q there, the point of the body square to the face; `on_the_ground`, and with it `covered` and `footprint`, ask `face_at`.

**Where a wall is leant.** `WallGeo` in `frato-wall/src/place.rs` turns wall coordinates (u along, t depth, h up) into space for every part. It gets a third direction. With b₀ the level way outwards and Z up:
`up = (Z + k·b₀)/q`, `b = (b₀ − k·Z)/q`. `dir(H)`, `world`, `place_box`, `place_shape` use them, and so do the places in the crate that name Z themselves: `panel_frame`, `Fit::local` in `drawn.rs`, `laps_beside`, `Slant::stretch`, the three
projections in `junction.rs`. So the wall is built upright as today and leant as it is put into space. For k = 0 both directions are taken unchanged, not computed.

**What is new in the build**, all in wall coordinates: the upper edge and a sloping foot are lengthened by q (`edge_of`, `foot_of`); `Slant` gets a rise for each height (`ends_in`); the level cut at foot and top (stage B builds it, C uses it with k), keys `<part>/level/foot` and `<part>/level/top`.
A plane z = z₀ + g_u·u + g_s·s (s = outwards in plan) lies at h = (z₀ + g_u·u) / (cos a − g_s·sin a) + t·tan(a + atan g_s), with a = atan k; for the foot z₀ = 0.

**Floors:** `Place` in `frato-floor/src/area.rs` has the level directions `across`, `along`; they become those of the slope. Supports and openings, given in plan, are laid onto the plane there and nowhere else.

**Two questions about height** stand apart, so that stage B changes the answers in one place. Callers that compare with the height of a floor change as well: `bottom()` and `top()` go away, and the compiler shows them.
- *Do two walls that meet stand at one height?* `is_one_level(a, b, at, tolerance)` in `frato-wall/src/level.rs` compares `foot_at(wall, at)` of both at the place where they meet. Today that is `base` everywhere; on a sloping floor it is the height of the foot there.
  `wall_over` in `storeys.rs` asks the same place question of one wall: its foot in the middle of the stretch on which the two walls lie over each other, against the height asked for. Stage B has to hand in the height of the floor at that same place.
- *To which storey does a wall belong?* `storey_height(wall)` and `is_in_storey` in `frato-session/src/one_level.rs`. That is `base`, and it stays the height, not the floor under the wall (decided 29.12.2026): walls on one level floor whose feet differ by more than the tolerance stay apart.
  The lowest finished corner sets the storey datum, not the height at the start of one wall. `at_level` in `storey_names.rs` needs the height of the floor at the place; today `wall.above` hands in the top of the floor.

The tolerances of both differ. They are named in `one_level.rs`, that of corners and tees in `level.rs`.

## 6. Values by hand

Each was worked out by the formula given and a second time by a script that shares nothing with it (Newton's method, bodies cut by planes, sums over slices); both agree within 0.01.

**A.** Sides 5200, 4071, 5177, 3981, diagonal 1-3 = 6555. x₃ = (5200² + 6555² − 4071²) / (2 · 5200), y₃ = √(6555² − x₃²); corner 4 likewise over the diagonal.

| | Corner 2 | Corner 3 | Corner 4 | Off |
|---|---|---|---|---|
| `keep` | 5200; 0 | 5138.0; 4070.5 | −38.2; 3980.8 | 2-4 worked out 6579.2, measured 6590: 10.8 |
| `spread` | 5202.1; 0 | 5133.3; 4072.1 | −45.0; 3982.4 | sides −2.1, −1.6, −2.1, −1.7; diagonals +2.7, +2.7 |

Area with `keep` 20.888 m².

**B.** Room (0;0) (5200;60) (5090;4130) (-85;3980), heights 2480, 2415, 2450, 2490. Plane z = 2473.880 − 0.0102344 x + 0.0053760 y, slope 1.156 %.

| | Corner 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| plane | 2473.88 | 2420.98 | 2443.99 | 2496.15 |
| measured less plane | +6.12 | −5.98 | +6.01 | −6.15 |

- Volume = area × height at the balance point = 20.8899 m² × 2458.64 (at 2561.0; 2041.2) = **51.361 m³**.
- Wall 1 under it (studs 160 × 60, plates 60 + 2 × 60): its edge falls 0.0101717 along and 0.0054937 outwards across it, 0.88 over 160, so no cut. Stud = higher side of its place, less 0.88, less 120 · √(1 + 0.0101717²), less 60: **shortest 2240.71, longest 2292.99**.

**C.** Height 2500, one layer of 160, plates 60 + 2 × 60. Stud = 2500 q − 180 − 160 |k|; face at depth 160 at the top = 160 q + 2500 k.

| Out over 2500 | 0 | +10 | +30 | +120 | −10 | −30 | −120 |
|---|---|---|---|---|---|---|---|
| angle | 0 | 0.229° | 0.688° | 2.748° | −0.229° | −0.688° | −2.748° |
| stud | 2320 | 2319.38 | 2318.26 | 2315.20 | 2319.38 | 2318.26 | 2315.20 |
| outer face at the top | 160 | 170.00 | 190.01 | 280.18 | 150.00 | 130.01 | 40.18 |
| area of the face per m, m² | 2.5 | 2.50002 | 2.50018 | 2.50288 | as + | as + | as + |

- 0.7° is 30.30 over 2480. End stud of the upright neighbour, 2320 high between its plates: 60 + 2320 |k| = 69.28, 87.84, 171.36 for 10, 30 and 120 over 2500; the last is over 2.5 × 60 = 150 and becomes a timber of its own.
- Upright wall, 5000 inside, square against the leaning one:

| Out over 2500 | bottom plate, longest edge | upper top plate, longest edge | end cut off square | inner face |
|---|---|---|---|---|
| +30 | 5000.72 | 5030.00 | 0.688° | 12.5375 m² |
| −30 | 5000.00 | 4970.72 | −0.688° | 12.4625 m² |

- Room of B, level ceiling 2480, wall 2 out by 30 over 2480. Volume = area · H + length · k · H²/2 + (cot α + cot β) · k² · H³/6, α and β the corners at its ends: upright 51.807, **+30: 51.958, −30: 51.656 m³**. Area at the floor 20.890 in all three, under the ceiling 21.012 and 20.768 m². With the sloping ceiling of B and +30: 51.507 m³.

**Tests of each stage** beyond this table: 0 and equal heights give `model.json`, lists, BTLx, IFC and plans byte for byte as before; the table turned by 23° and mirrored; the corner with a leaning wall, a tee; the example of section 1 by `drehen`: no overlap, room closed, one `zurück`. The 200
random houses and the order of steps are checks before landing, not tests in the repository.

## 7. The file

Version 9, by the one gate in `Doc::format`: any of these fields present makes the header 9, otherwise the smallest version that sufficed before. All are left out when they say nothing.

| Where | Key | Value | Stage |
|---|---|---|---|
| floor | `slope` | `{"at": [x, y], "by": [gx, gy]}`: `level` holds at `at`, `by` is the rise per mm along X and Y | B |
| walls | `under_floor` | `[{"wall": 2, "floor": 1}]`, beside `under`, which links walls to roofs | B |
| wall | `cross` | `{"foot": s, "top": s}`: slope across at foot and top; worked out, stored as `notches` are | B |
| wall | `lean` | `{"out": 30, "over": 2480}` | C |

An outline by tape stores nothing. A reader through version 8 refuses a file with header 9 with its usual message (`NewerVersion`) and changes nothing in it.
Hostile values: numbers that are not finite, `over` ≤ 0 or more than 5 % are refused in `validate_wall` and its counterpart for floors, as other bad values are.

## 8. Decisions

Taken on 28.12.2026, all as proposed.

| | Question | Decision | Why |
|---|---|---|---|
| 1 | What does turning keep, the height or the stud? | the given clear height; studs get longer by q | the height was measured upright, and at 5 % it is only 3 mm |
| 2 | Where does the ground plan show a leaning wall? | at the floor, with the lean as text | measures and living area are taken there |
| 3 | Misfit of a survey by default? | spread evenly | no corner is known to be the wrong one |
| 4 | From which wedge on is a plate cut? | over 1 mm across the layer | nobody planes less, and the check allows 1 mm |
| 5 | Do walls below follow a floor that gets heights? | yes, by themselves, told in the answer | otherwise every survey needs a second command for each wall |
| 6 | How exactly must the axis of `drehen` run along the wall? | within 5° | walls out of square never run along X or Y |
| 7 | Railings, foot battens, skirts and canopies on crooked walls and floors? | refused at first, like division and crane | they read face and height in 39 functions, and old houses rarely need them |
| 8 | IFC class of leaning studs and sloping joists? | by their role, column and beam | by angle they turn into members from 1° on |
