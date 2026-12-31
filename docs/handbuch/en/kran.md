# Elements on the crane

If you bring a wall, a floor or a roof out of the workshop in finished elements, you need to know what each one weighs and where it hangs in balance. The program works out both from the solids of the parts: with all cuts, with sheets, battens and windows. If a part has no solid, it counts with what its surface encloses, or with its blank, and is mentioned by name. It also proposes lifting points.

> **Experimental: a planning aid and no proof of strength.** Have the points and loads checked by a professional before anything is lifted. Whether the stud, the plate, the screw or the sling holds the load is not worked out by the program. That remains your job.

How to divide is described with the [detail groups](detailgruppen.md), the [floors](decken.md) and the [roofs](waende.md). A wall or floor that is not divided counts as one element here. A roof only hangs on the crane if it is divided.

## Seeing weight, centre of gravity and proposal

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
floor all
floorelements all
```

In the list “Constructions” click an element, “Floor 1 / 2” for example. The 3D view then shows the lifting points, each with its load straight down and the pull in its sling, and “CG” with the weight at the centre of gravity. Below the list the same is said in words, with how far the element hangs out of level.

![A floor element with centre of gravity and four lifting points](../bilder/kran.png)

**You measure from “0”.** That is where the timber begins on which you hold the tape measure, not the drawn line of the wall and not the sheathing:

- Wall: the end of the uppermost top plate. If the top plate slopes as in a gable, the end of the bottom plate.
- Floor: the first corner of the timbers. The first value goes across the joists, the second along them. If a rim joist lies in front of the joist ends, its outer face counts.
- Roof element: the corner at the bottom left, seen from outside, on the upper edge of the rafters. The first value goes along the eaves, the second up the slope.

**At a valley or a slanting edge** the left timber often begins further back than the others. Then there are two places with “0”: you measure the first value from the left edge of the first timber, the second from the lowest or foremost end. The text below says so.

On the sheet there is a “0” in this place with a line and an arrow in the direction in which you count. In the 3D view there is a “0” as well. The distances are below the list, on the sheet and in the element list, the same everywhere.

The sheet of the element also shows the points and names the assumptions: `allplans assembly`<!-- frato: pattern -->, see [Sheets](zeichnungen.md).

- **A wall** hangs on two points on the top plate, each above a stud that goes through from the bottom to the top plate. None is above a lintel or a post under a purlin. The program looks for two studs a suitable distance apart whose middle is as near as possible to the centre of gravity.
- **A level floor** hangs on four points, two each on two continuous joists, in front of and behind the centre of gravity.
- **A roof element** hangs on four points on two rafters that no opening interrupts. There are two calculations for it, see [below](#dachelemente-liegend-und-geneigt).
- **Timber** is under every point, even after all cuts. The check begins 5 mm below the point, and up to 5 % may be missing there. So a shallow notch can lie under a point. Whether the timber holds the load is not checked. If a joist is cut off or the top plate is notched deeply there, the program takes other timbers.
- **Out of level** is the angle at which the element hangs askew. If the layers of a wall lie on one side, it leans across, even if the points are exactly right along it.

The calculation assumes **one hook, a sling of its own for each point, and slings of equal length that stand at an angle of 60° to the horizontal or steeper at every point** as long as the element is level. How long they are then makes no difference: each point has two numbers that are not exceeded for any length. Both are rounded up.

**Equal length means: to within 10 mm.** Each sling may be longer or shorter than the others by that much, this is allowed for. Measure them, above all with chains and used slings. If they differ more, the numbers do not hold. Nor do they if one sling runs through the hook and holds two points. On narrow elements even 1 cm makes a big difference: over a width of 25 cm it tilts the element by more than 2°.

<!-- frato: pattern -->
| Number | What it says |
|---|---|
| Load straight down | the most that the point carries |
| Pull in the sling | the most that the sling has to hold. It stands at a slant, so it is more: at 60° 1.155 times the load straight down |

**Choose sling, hook and fixing by the pull, not by the load straight down.** If the slings stand flatter than 60°, the pull is even greater.

**With four slings one or two are often slack**, even if they are equally long. The others then carry more than a quarter. This is allowed for in both numbers, and so is hanging out of level. That is why the loads together come to more than the weight.

**Under a sloping top plate**, in a gable for example, the points can lie at different heights. On slings of equal length the wall then hangs askew, the more so the longer the slings are. The lower point carries more. With slings of different length it hangs straighter, but the numbers do not hold for that. If the points lie at such different heights or so close together that one alone can carry everything, there are no numbers. Put them at the same height or further apart. Otherwise you or your crane operator have to work out the forces yourselves.

**If the centre of gravity lies above the lifting points** or hardly below them, the element can turn over on the hook or suddenly tip into another position. This happens for example when heavy sheets already lie on the joists. The program checks this for all lengths and for a difference of 10 mm. If it is possible, there are no numbers but a warning, and in the list “it may turn over”. **Do not lift it like that.** Put the points higher, or lay the heavy layers only when the element is in its place.

**If there are numbers and with them “The centre of gravity lies above the lifting points”**, the element only hangs still if nobody pushes it: put the points higher or guide it while lifting, and mind how far it hangs out of level, which is given beside it.

## Roof elements: lying and in the pitch

You lift a roof element twice: lying from the lorry and in the pitch when it goes onto the roof. The program works out both and names first the way in which a sling has to hold the most.

<!-- frato: pattern -->
| Way | Slings |
|---|---|
| Lying | all equally long, as with a floor |
| In the pitch | the two upper ones are shorter. By how much is given with it, for example “upper slings 1222 mm shorter” |

**Keep to this measure to within 10 mm.** It holds for the shortest slings that still have 60°. If you take longer ones with the same difference, the element hangs a little flatter than the roof. This is allowed for in the numbers, and the most it can come to is given with them as “out of the pitch by up to”. In the pitch the lower slings carry more than the upper ones.

In the 3D view and on the sheet each point has only the greater pull and the way in which it occurs: “1: pull 202 kg in the pitch”, “2: pull 179 kg lying”. Below the list and on the sheet both ways are given in full. In the element list this adds columns: how the element is lifted, and load, pull and out of level for the other way.

**Roof windows do not count in the weight**, because nobody knows what they weigh. The list says how many are in an element. If you fit them in the workshop, add them: all loads are then greater.

**A loose part goes with its element** if it is in the smallest assembly containing that whole element, including any groups inside it. A part in an outer delivery or shared by several elements stays off the crane, as do the girder and posts under a floor in one piece. Each element keeps its own parts.

The list and load plan name loose parts once, even for a selection or if a weight is missing. After the warnings come up to five names and weights, then the count and total weight of the rest. Unknown weights are marked. A dormer in a shared element assembly goes with the element under it, but not if it is only in the outer delivery.

**Dormers only count if you assign them.** The program does not know whether you lift a dormer together with the roof element or put it up later on the roof. Left to itself it leaves them out. The element on which one stands names it with its weight among what is missing: “dormer 1 (about 325 kg without window)”. This is given wherever its weight is. If you lift it along, take all its timbers and sheets into the [assembly](baugruppen-ansichten.md) of the element with `include`. Then it counts with everything in it, in the weight, in the centre of gravity and in the loads. If you divide the roof anew, it goes along into the assembly of the element on which it stands then. If you assigned it to another element, it stays there and counts only there. The list then says over which one it stands: “including dormer 1 (about 325 kg without window, stands over roof 1 / 3)”. If that element is gone, the program says so, and you assign it anew. If you take in only some of them, the list gives the weight of the rest. Its window never counts, because nobody knows what it weighs.

## Moving a point

<!-- frato: table 2 -->
| Task | Input |
|---|---|
| Onto the joist at 1915, 1250 from the front edge. The nearest point of the element goes there | `liftingpoint 1915;1250` |
| Point 2 goes onto the same joist | `liftingpoint at=1915;3750 point=2` |
| Back to the proposal, for the element at this place | `liftingpoint at=1915;1250 remove=yes` |

A point always sits on a joist or rafter or above a stud that reaches up to the top plate. The centre of gravity has to lie between the points, for a roof element both lying and in the pitch, and two points are at least 200 mm apart, otherwise the program refuses. Beside a hip the rafters differ in length. The four points may be staggered there. If the program finds none at all, the reason is given: too few rafters, all on one side of the centre of gravity, or no place that holds the element. A point set by hand stays in its place in the house, even if the wall changes. If its timber then lies up to 100 mm beside it, the point moves onto the timber. On an auxiliary timber it stays without loads and is not checked. If there is too little timber there or the centre of gravity no longer lies between the points, the proposal holds again. A message names the element and the places where the points were. The 3D view and the sheet then show the proposal. If an element with points set by hand gets 1 kg or 1 % heavier or lighter, the points stay. A message names the old and the new weight and the greatest load that hangs from a point now.

## The number of an element

Every element has a number of its own. It is the same everywhere: in the element list, on its sheet, on the plans of the storeys and groups, in the ground plan, in the list “Constructions” and at the centre of gravity in the 3D view. Even two equal elements have different numbers, so that you can tick off each one while loading.

The number stays when you add something to the drawing or divide another part of the building. If you divide a wall, the first piece keeps the number of the wall, and the others get the next free ones. A number whose element is gone does not come back, because it may already be on a sheet.

If everything is to be numbered in the order in which it is built, renumber it before the first print:

```
assemblynumbers start=1 renumber=yes
```

The crane, list and load plan give the same number and name as the sheet. Rename the assembly and the next answer uses its new name.

You change a single number with `assemblydata` on the assembly of the element, see [Assemblies](baugruppen-ansichten.md). If another element already has it, the program says which.

## The list of elements

```
element list elements.csv
element list elements.xlsx
```

The same list is on the tab “Part lists” if you choose “Element list” at the top. Each element has a row, in the order in which you build: what stands lower comes first, roofs last. Below the list is what the loads and pulls hold for. The columns are number, name, length, height or width, thickness (all three with all layers, the sheet of the framing has the sizes of the timbers), weight, centre of gravity, lifting points with load straight down and pull, and out of level. If the program finds no lifting points, the reason is in the column.

**“Weight is”** says what is missing or estimated in the weight:

<!-- frato: pattern -->
| What | How it counts |
|---|---|
| Timbers, sheets, battens | exactly, with the densities of the [list of materials](materialien.md) |
| Insulation between two layers with parts, also over the rafters | exactly, if the layer has a material from the list of materials, for example `insulation 100 Mineral wool`. Otherwise the list names it |
| Foils between two layers with parts | like the sheets or boards beside them, if their material is in the list. Otherwise the list names them |
| Girders between the joists | exactly, unless a row of elements ends there: then the girder is put up before and does not count. The same goes for girders and posts under the floor |
| What goes across an element joint, a cover strip for example | not included. It is put on when both elements stand |
| Layers on the outside of the element, such as plaster or screed | not included. They are only added on site. The list names them |
| Insulation between the studs, joists, rafters or battens | exactly, if the layer names it with a material from the list of materials: `stud 160 C24 + Mineral wool`, `below="battens 40 + Mineral wool"`, between joists and rafters the value `between`. The space that the timbers leave free counts. How much that is, is given with it. If you have entered nothing, it says there that it is missing. If it is only put in on site, subtract it |
| Timbers and sheets of a material that is not in the list | not at all. The element then has no weight and no lifting points, [see below](#wenn-ein-gewicht-nicht-bekannt-ist) |
| Dormers | only if their parts are in the assembly of the element. Otherwise the list names them with their weight |
| Windows and doors | estimated: timber by size, glass with 30 kg/m². Handles do not count, a roller shutter box only if its material is known. The list says how many there are and what they weigh. If they are only put into the wall on site, they do not count: `elements windows=site` |
| Screws, staples and fittings | not included. This is always said with the weight |

**“Usual lorry”** is empty if the element fits on an ordinary trailer: 13.60 m long, lying 2.55 m wide, standing 2.80 m high. For a floor or roof the longer side goes along the trailer, even if it runs across the joists or rafters. With a loading height of 1.20 m that makes the 4.00 m that are allowed. Otherwise it says what is too large.

**The same weight is used to divide.** With `heaviest=1500` the program places the joints so that no element in the list weighs more than 1500 kg, also with insulation, foils and windows and with your densities. Where a density is not known it divides with 420 kg/m³, and says so. If that does not work, because there is no room for another joint for example, a message names the weight, and the list says “more than the 1500 kg that are allowed”. In the list “Constructions” the weight before the cuts is beside the name. It is the same or a little greater. If you only change a density in the list of materials, the joints stay where they are until you change the construction or divide it anew.

## Loading the lorries

`loadplan` proposes which element goes on which lorry. **What is put up first comes off first**: storey by storey the outer walls, then the inner walls, then the floor above, the roof last, and within that by number.

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
floor all
floorelements all
loadplan
```

A message names the number of loads and all that does not fit. If you put up in another order, say what comes first. The others follow as usual:

<!-- frato: table 2 -->
| Task | Input |
|---|---|
| Element 3 first, then 1 and 2 | `loadplan order=3 1-2` |
| Only the elements 1 to 3 | `loadplan 1-3` |
| With the short lorry as the usual one | `loadplan vehicle=short` |
| Frame 600 wide, battens between the layers 100 high | `loadplan frame=600 battens=100` |
| Say it if left and right differ by more than 500 kg | `loadplan difference=500` |

**This is how it loads.** The program takes the elements in their order and puts each on the open load as long as everything fits. Otherwise a new load begins. It does not search for the best answer, but you can follow every step.

- **Walls stand** to the left and right of a frame in the middle of the platform. Each goes to the lighter side if it fits there, otherwise to the other. A side is filled from the outside inwards: the first one stands outside and is free first.
- **Floors and roof elements lie** on each other with battens between them. What is put up first lies on top. Only if a large element would lie on a much smaller one that way, the larger ones go below. Then a small piece sometimes lies on one that is needed earlier. A message names it.
- **What fits on no lorry** gets a load of its own with the words “Special transport” and the measure that is too large. A message says when this lorry has to be there together with another one.

It reckons with a width of 2.55 m and a height of 4.00 m with the platform. What lies may stick out over each side of the platform by 50 mm, what stands not at all. Two assumed lorries are delivered: a trailer of 13600 x 2480 mm, 1200 mm high and with 24000 kg of payload, and a short one of 7000 mm and 10000 kg. **Enter those of your haulier**, in the settings under “Lorries for the load plan” or with `lorries Trailer 13600x2480x1150 25000; Drawbar 8000x2450x900 9000`, the usual one first. `lorries` without a value takes the delivered ones again.

> **The plan is a planning aid and no proof that the load is secured.** Have it checked before anything is loaded. It only reckons with the usual limits. Axle loads, permits and lashing are up to the haulier.

### Changing the plan

<!-- frato: table 2 -->
| Task | Input |
|---|---|
| Element 3 to the right side, first to come off there | `loadmove 3 side=right place=1` |
| Element 4 on a new load at the end | `loadmove 4 load=3` |
| Take load 3 out of the plan | `loaddelete 3` |
| Have it proposed anew | `loadplan` |

The program puts the element where you say, even if it does not fit then, and says what is too large or too heavy and what is put up earlier than something on a load before it. The plan is kept in the drawing, and undo takes back every step.

**If you change the house afterwards, every element stays on its load.** The list, the sheets and every command of the plan say which elements are larger or heavier now, have another number, are missing or have come in, and what no longer fits. `loadplan keep=yes`<!-- frato: run --> takes over the new sizes and weights and moves nothing; it takes no other values. `loadplan` alone plans everything anew.

### List and sheets

```
list loads loads.csv
list loads loads.xlsx
loadsheets loads.pdf
```

The list has a row for each element, with side, place, sizes and weight. Below each load stand the sum, the centre of gravity from the headboard, by how much one side is heavier, and the remarks. What the weights leave out or estimate stands beside it. The sheets show each load from the side, from the rear and from above, with the numbers of the elements. **Left and right are in the direction of travel.**

On the tab with the part lists you choose “Load plan” at the top. Beside this list and the element list there are buttons for the plan and the sheets.

## When a weight is not known

Here the studs are of a timber that is not in the [list of materials](materialien.md). So the element has no weight, no centre of gravity and no lifting points. Where the weight stands otherwise, the program names one of the parts, the material and the line that helps. Type it as it stands with a number behind it, and the crane works:

<!-- frato: new -->
```
wall 0;0 4000;0 layers="stud 160 Eibe; sheet 15"
materialrow Eibe density=640
liftingpoint 1250;0
```

Points that you set by hand stay in the drawing without a weight too, only without loads. The sheet of the element then says that they are not checked.

`loadplan` puts such an element on no lorry and names it. With `loadmove` you put it there yourself. The lorry then shows “At least … kg”, and whether the payload is enough cannot be checked. Insulation and layers without parts of their own whose density is missing block nothing: they do not count, and the list names them.

`loadplan` does not take a floor that is out of level yet, nor the walls that meet it. Everything else goes on the lorries, and the message, the list and the load sheets name what is missing. For a plan of chosen numbers only the message at planning says so, nothing later.
