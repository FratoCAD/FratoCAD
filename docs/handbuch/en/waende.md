# Walls and roofs

The buttons are on the tab “Building” of the tools, in the groups “Wall”, “Roof” and “Floor”. “makeplain” and “resetparts” are for all three and stand below them.

You draw a wall with two points. The program makes all the timbers from them: bottom plate, top plates, studs, lintel, sill, noggings, sheets and battens. The wall stays a wall. If you change the height, the openings or the rules, the timbers follow. They are ordinary timbers: you can move them, number them, join them and have them in lists.

A wall of visible timber framing is made by `timberframe`, see [fachwerk.md](fachwerk.md).

![A wall with a window and a door](../bilder/wand.png)

## Drawing a wall

Button “wall”, command `wall start-point end-point`<!-- frato: pattern -->. The line is the **inside face** of the wall. The body of the wall lies to the right of the line when you look from start to end (the default, value `side=right`). If you draw the walls of a room anticlockwise, all of them lie outside, and the lines are the inner edges of the room. With `side=left` the body lies on the left.

Press Enter to start the first wall in an empty model at the origin. If you type only a length for the end, choose X or Y and confirm. You can also click an endpoint or explicitly use “To pointer” for that length. A snapped point or locked axis gives the direction directly.

An example: an outer wall 6000 long.

<!-- frato: expect 1 elements=35 -->
```
wall 0;0;0 6000;0;0
```

That gives 35 timbers and sheets in the group “Wall 1”: 11 studs 60 × 160, 2320 long, one bottom plate and two top plates 160 × 60, 6000 long, 11 counter battens 60 × 40, 2500 long, and sheathing inside and outside. The sheathing is made of sheets 1250 × 2500, with a narrower strip at the end.

The values:

| Value | Meaning | Default |
|---|---|---|
| `height` | height | 2500 |
| `build_up` | build-up: `outer` outer wall 160 with sheathing and battens, `inner` inner wall 100 with sheets on both sides, `frame` framing 160 only, `masonry_plastered` plastered masonry | `outer` |
| `side` | `right` or `left` of the line | `right` |
| `layers` | layers of your own instead of the build-up, see below | |
| `base` | height of the foot | the height of the start point |
| `name` | name of the wall, which is also the group of its timbers | “Wall 1”, “Wall 2” … |
| `runs_through` | runs through at corners | the wall drawn first |
| `language` | language of the part names in the whole drawing: `de` or `en` | language of the window |

The build-ups, from the inside to the outside:

| Build-up | Layers |
|---|---|
| `outer` | OSB 15, studs 160 with mineral wool 035, gypsum fibre board 15, counter battens 40 |
| `inner` | gypsum fibre board 12.5, studs 100, gypsum fibre board 12.5 |
| `frame` | studs 160 |
| `masonry_plastered` | lime-cement plaster 15, brick masonry 240, lime-cement plaster 15 |

**Solid walls.** For a continuous layer without sheet joints, use `solid` and give its material. With `auto`, masonry, concrete, plaster and screed run through; other materials form sheets. An explicit `panel` stays a sheet. The bearing layer is the framing, or the first masonry or concrete course if there are no studs. With `core` you can choose another bearing layer, counting from 1 on the inside. After a change the wall keeps its bearing layer if it can still be identified. Otherwise the program names the only possible replacement or asks you to choose with `core`. When dividing or framing a selection it lists the solid walls it skips.

The production list shows one line per wall with net core area and the volume of all solid layers after cuts. Only selected layers count when listing a selection. Without the core its area stays blank. After dissolving a wall each solid body has its own volume row. Choose `omit` for `solid` when exporting the list to leave those lines out. Solid layers never go into the cutting plan, crane weight or BTLx, even with all parts selected.

**Layers of your own.** `layers` is a text, from the inside to the outside, with semicolons between the layers. Each layer is a word, the thickness and, if it is not to be the usual one, the material (usual are C24 for timber and OSB/3 for sheets):

```
wall 0;3000;0 3000;3000;0 layers="panel 15 OSB; studs 160 + Cellulose; counterbattens 40"
```

The words are `panel`, `studs`, `battens` (lying), `counterbattens` (upright), `insulation`, `membrane` and `air`. Insulation, membranes and air take up room but make no timbers. What lies between studs or battens goes behind a plus sign: `stud 160 + Cellulose`<!-- frato: pattern -->. The insulation needs no extra space there. It counts towards the U-value and appears in the insulation list. The German words work as well.

**U-value.** From the layers the program works out how much heat goes through the wall and how tight each layer is against vapour:

```
uvalue wall=1
uvalue uvalues.csv
```

For the outer wall above the answer is 0.24 W/(m²K). The share of timber is taken as the width of a stud divided by the spacing. Behind it stands the value with all the timber that the wall has, so with plates and lintel as well. It is a little worse. If you name a file, it gets each layer with λ, resistance and sd-value. Both U-values stand below: “with the studs of the grid only” and “with all timber of the wall”. In the list “Constructions” the U-value has a column of its own, and you see the layers when you hold the mouse over it.

| Value | Meaning |
|---|---|
| `path` | file, CSV or XLSX |
| `wall`, `roof`, `floor` | only this wall, roof or floor, otherwise all |
| `towards` | `outside` to the open air, `room` to another room. If you say nothing, walls go to the open air, except inner walls and walls that are the same from both sides. Walls with a solid core count as inside if there is a named room on both sides |
| `flow` | for floors: `up` or `down` |
| `language` | language of the file |

**Ventilation is an assumption.** Battens outside with nothing between them count as ventilated. They and everything in front of them are left out. Outside means in front of the studs, and in a wall without studs in front of the thickest panel or solid layer. If the air there is enclosed, write `counterbattens 40 + Air`<!-- frato: pattern -->. If a value is missing, the program names it and gives no U-value. λ and µ are in the [materials](materialien.md). Screws, gaps and the edges at corners and windows are not included. The result helps you plan and is no proof.

**Corners and tees.** If a wall ends at another one (to within 5 mm), the program joins them by itself. Where two wall ends meet, it is a corner. Where a wall ends at or in another one, it is a tee. It then reaches up to the face that it meets, even if you draw it up to the line of the other wall. `runs_through` says which wall runs through at the corner. Otherwise it is the one drawn first. If it is not clear what is meant, a message says what the program has assumed. Only walls with their feet at the same height meet. If a wall stands uncut in another one because its foot is at another height, a message says how deep, and gives the line that ends it at the face.

An example: draw a second wall from `6000;0;0` to `6000;4000;0` as an inner wall.

```
wall 6000;0;0 6000;4000;0 build_up=inner name="Inner wall"
```

The top plate of the first wall gets longer, from 6000 to 6112.5, because it runs through at the corner.

**Oblique corners,** at a bay window for example. Three walls with corners of 135°:

<!-- frato: drawing erker -->
```
wall 0;0 1500;-1500
wall 1500;-1500 4500;-1500
wall 4500;-1500 6000;0
```

At flat corners, 120° and more inside the room, both walls share the corner: plates, battens and sheets are mitred, and the last stud gets the slanting side. At sharper corners one wall runs through and the other butts against it at a slant, and so it is at an oblique tee. If that would make the last stud too wide, a second timber fills the tip. If you push a wall between two oblique corners straight forwards or back, such as the front of a bay, its length adapts. If you say with `runs_through` which wall runs through, that holds up to 150°. Above that it is always a mitre. The program refuses a corner under 20°.

<!-- frato: drawing main -->
The timbers of a wall get names: Bottom plate, Top plate, Stud (the short ones too), Nogging, Lintel, Packing (a board beside a thin lintel, which carries nothing), Sill, Batten, Counter batten. The sheets are called “Inner sheathing” and “Outer sheathing” after their layer. The group is the name of the wall, the subgroup is the layer.

## Drawing a room from measured lengths

In an old house hardly any room is square. Measure the sides one after the other, and the diagonals as well. The program works out the rest. Button “tapeoutline” in the group “Wall”, command `tapeoutline`:

<!-- frato: drawing aufmass -->
```
tapeoutline sides="5200; 4071; 5177; 3981" diagonals="1-3: 6555; 2-4: 6590" height=2480
```

That gives four walls that close at the corners, and a room of 20.9 m². They are walls like any others: openings, floor, room list and ground plan go on as always.

**How the corners count.** Think of the room from above and go anticlockwise. Side 1 runs from corner 1 to corner 2, side 2 from corner 2 to corner 3. If you stand in the room and look at the walls, you go from right to left. If you count the other way, the room becomes its mirror image. The program cannot tell that from the lengths alone.

**Which diagonals.** `1-3: 6555` is the diagonal from corner 1 to corner 3. Four corners need one, each further corner one more that does not cross the others. The order in which you name them does not matter. If one is missing, the program says which one you still have to measure.

**If a corner points into the room,** as in an L, measure all diagonals from that corner: only then are they sure to run inside the room. It is easiest to make this corner number 1. The program then names the right diagonals by itself:

<!-- frato: new -->
```
tapeoutline sides="3000; 2500; 5000; 6000; 2000; 3500" diagonals="1-3: 3905; 1-4: 3202; 1-5: 4031" inward=1
```

The L has 19.5 m². `inward` says which corners point into the room, with several `inward="4; 5"`, with none `inward=0`. You only need it if the lengths fit more than one outline. The program does not guess then, but asks for it or for one more diagonal.

**Measure one diagonal more than you need.** It checks the other lengths. If it does not fit exactly, the answer says by how many millimetres. With `spread`, all sides and diagonals carry equal weight. The corrections can differ in size. With `misfit=keep`, the error stays at one corner. If a length is off by more than 1 % and more than 30 mm from what all the others make it, the program refuses and says what to measure again first. A long wall with a slight kink needs a diagonal from the corner at the kink, because a length measured across the kink says next to nothing.

| Value | Meaning | Default |
|---|---|---|
| `sides` | lengths of the sides, 3 to 24, with semicolons between them, each between 100 and 100000 mm | |
| `diagonals` | each with its two corners: `1-3: 6555; 2-4: 6590`. A comma with a space does as well as the semicolon | |
| `inward` | corners that point into the room: `4; 5`, or `0` for none | |
| `height` | height of the walls. Without it you only get construction lines to draw on | |
| `build_up` | build-up of the walls as for `wall` | as for `wall` |
| `measured` | `inside` or `outside` | `inside` |
| `thickness` | thickness of the walls. Needed if you measured outside and name no build-up | |
| `misfit` | `spread` over all lengths or `keep` at one corner | `spread` |
| `at` | corner 1. With lengths from outside it is the outer corner | 0;0;0 |
| `direction` | direction of side 1 | X |

Measured outside, with walls 365 thick, and only as lines:

<!-- frato: new -->
```
tapeoutline sides="9730; 7730; 9730; 7730" diagonals="1-3: 12427; 2-4: 12427" measured=outside thickness=365
```

The lines lie on the inside faces of the walls. Even with finished walls the program does not save the measured sides and diagonals. Check them before drawing further. To correct a measurement, undo the survey and enter it again. Anything drawn since the survey has to be drawn again.

<!-- frato: drawing main -->
## Openings for windows and doors

This is about the opening in the framing. A window with its frame, reveal and sills is put in by the command `window`, see [Windows](fenster.md). It makes the opening as well.

Button “opening”, command `opening place`<!-- frato: pattern -->. Give a point on the wall or beside it (up to 500 mm away). From it follow the wall and the distance from its start.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Opening for a window at 1500 | `window opening 1500;0` |
| Opening in wall 1, 5000 from the start of the wall, 800 wide and 1000 high | `window opening 1 5000 800 1000` |
| Door opening in wall 1, 3500 from the start of the wall | `door 1 3500` |
| Make opening 1 wider | `opening opening=1 width=1000` |
| Remove opening 2 | `opening opening=2 remove=yes` |

The measures:

| Value | Window | Door |
|---|---|---|
| Width (`width`) | 1200 | 885 |
| Height (`height`) | 1200 | 2005 |
| Height of the sill (`sill`) | 900 | 0 |

The place (`at` or `position`) is the distance from the start of the wall to the near edge. With `measure=middle` it means the middle, with `measure=end` the far edge.

Give the number of an opening, and the command changes or removes that one. You write `opening=number` and only the values that change. The program counts walls and openings through the whole drawing. If the start or the end of the wall changes, the openings stay where they are.

The program refuses openings that overlap or touch, an opening outside the wall, too near its end or a corner, or too high for the lintel, and a sill height that neither reaches the floor nor leaves room for the sill timber.

Short studs above the lintel and below the sill are at least 100 mm long. If there is less room, the lintel gets so much deeper that it reaches the top plate, and the sill so much thicker that it lies on the bottom plate.

The picture above shows the wall 6000 mm long with the window at 1500 and the door at 3500. The table goes line by line for wall 1 from the example above: the windows have the numbers 1 and 2, the door has the number 3. When you fit a window or a door, it keeps the number of its opening: “Window 2” stands in opening 2. Drawings up to Alpha 0.2.0 counted windows and openings separately. If a number can mean two things there, the program asks, and you name the window with `window=2`<!-- frato: pattern -->.

## Changing a wall

Button “walldata”. You can change the height, build-up, side, layers, height of the foot, name, start and end point, `runs_through` and `language`. What you do not give stays. The timbers follow. The studs stay the same ones even with another build-up, with their numbers, their joints and what you have changed by hand.

**The neighbours go along.** Walls that end at the changed wall get longer or shorter, at a corner as at a tee. Their windows and doors stay where they are in the house. It is the same when you move all timbers of a wall. The front wall 300 further in:

```
walldata 1 start=0;300 end=6000;300
```

The message names the neighbours with their old and new lengths. If a wall cannot go along, because a window no longer fits for example, it stays, and the message gives the reason. Floors, roofs and walls that stand on the changed wall stay where they are. The message names them and the line that brings them along. Or they go along at once, see [Longer and wider](#länger-und-breiter).

You name the wall by its number. Or by one of its timbers: select one, or type its number with `#`.

```
walldata 1 height=2700
walldata #1 height=2600
```

So `walldata 3`<!-- frato: pattern --> is wall 3, and `walldata #3`<!-- frato: pattern --> is the wall that timber 3 belongs to. `name`, `start`, `end` and `runs_through` work for one wall at a time only.

**Several at once.** Write the numbers with commas: `walldata 1,2,3,4 height=2700`<!-- frato: pattern -->. `1-4` works too. All of them change in one step, and one Ctrl+Z takes it back as a whole. If one wall refuses, none changes, and the message names it. The same works with `framing`, `wallabove`, `removewall`, `opening` and the commands for floors and roofs. Commas only separate where numbers of things belong: `height=2500.5` stays a height.

If you choose the walls of a storey (`select storey=Ground`<!-- frato: pattern -->) and give only a height, walls stay as they are that are more than 1000 higher or lower than most, such as the high ones of a wing, and those that end at a roof. The message names them and the line that changes them too. If no height is that of most, all of them change, and the message names the old heights and the line that gives the highest theirs back.

**A sloping top.** A wall can end under a roof or at heights of its own. Studs, sheets, noggings and battens are cut to the slope, and the top plate lies in the slope.

<!-- frato: pattern -->
| Task | Entry |
|---|---|
| Wall 5 up to the roof above it | `walldata 5 top=roof` |
| A gable with its heights evenly spread | `walldata 5 heights="2500; 5300; 2500"` |
| Heights at distances from the start of the wall | `walldata 5 heights="0: 2500; 3000: 5300; 6000: 2500"` |
| Top plate level at wall height, the gable stands on it as a part of its own | `walldata 5 level_plate=yes` |
| level again | `walldata 5 top=level` |

A wall that ends at the roof follows it: with another pitch its studs change too. Purlins lie on the wall, with a post under each. If you delete the roof, the wall keeps its shape.

If a [floor](decken.md) lies on the gable wall, the wall ends below the floor. “wallabove” closes the gable above it.

## Putting walls on a floor

Button “wallabove”. The command puts walls on a floor, exactly over the walls that carry it: with the same line, the same build-up and the same corners. You need no points and no height. If the wall below has a name of its own, the new one gets the same name with the storey behind it: over “South” stands “South Upper”.

<!-- frato: pattern -->
| Task | Entry |
|---|---|
| Close the gables between floor and roof | `wallabove` |
| Put the next storey on the floor, as long as no roof lies on it | `wallabove` |
| The next storey with the same windows and doors | `wallabove openings=yes` |
| Knee wall, 1000 high, all round | `wallabove height=1000` |
| Only over wall 2 | `wallabove wall=2` |
| Over the walls 1 to 4 | `wallabove wall=1,2,3,4` |

With `openings=yes`<!-- frato: pattern --> each new wall gets the windows and doors of the wall below, with their names and the way they are fitted, and with numbers of their own. If one does not fit, in a low knee wall for example, it is left out there, and a message names it with the reason.

Gable walls reach up to the roof and follow it. Outside, their sheets and battens end at the corner of the house in one line with those below. If an extension on the same wall stands beside the gable, the new wall ends with the gable. All other walls are as high as the wall below. If the roof already lies on the floor when you make the knee wall, `roofdata from_walls=yes`<!-- frato: pattern --> puts it on the new walls afterwards. The gables then go up to the roof by themselves.

This is how four walls become a house of two storeys. The walls are the four from the section “Naming storeys”, drawn anticlockwise:

<!-- frato: drawing haus given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 -->
```
floor all
wallabove
floor all
roof all
wallabove
```

![A house with two storeys. The gables reach up to the roof.](../bilder/haus.png)

After that they are walls like all others. If the wall below gets other layers, the upper one keeps its own. With the height it goes along, and sideways too if you want it, see below.

**In the list.** Open the lists (F4), tab “Constructions”. Each wall is there with its number, and indented below it are its windows and doors. A click on a wall selects all its timbers. The other way round, if you select a timber in the model, the list shows its wall. Below the rows you change the name, height and build-up of the wall, or the place, width, height and sill of the opening: write into the field and confirm. “Delete wall” and “Remove opening” stand beside it.

## Higher and lower

If you make the ground floor higher, everything that stands on it goes along: the floor, the walls on it, the next floor and the roof. It is the same when a floor gets thicker, or when you put a floor between walls and roof.

```
walldata all height=2600
```

`all` means the walls upstairs too. If only the ground floor is to get higher, select its walls and type `walldata height=2600`<!-- frato: pattern -->.

- The message says in one sentence what lies how much higher or lower. It is one step, and `undo` takes everything back.
- A floor lies on the highest of its walls. A wall that gets higher lifts the floor, and if it gets lower again, the floor comes down with it. If the floor still lies on other walls then, it stays, and the message names the lower wall.
- If you delete the wall that lifted a floor, nothing comes down. The message says how far the floor lies above the other walls now, and one click puts it back on them. That happens too as soon as a wall below it gets another height.
- A stair between two floors gets the new storey height and divides its steps afresh. A fixed number of steps stays.
- Single timbers go along if they stand only on what is lifted. All others stay, and the message names them: a girder that meets the floor from below, for example.
- With `lift_above=no` only what you name changes.
- If you move walls or a floor upwards by hand, nothing is lifted with them. The message names what stays behind: walls, floors, the roof, single timbers and a stair that no longer fits.

`on_floor` puts a wall on a floor without your working out the height: `wall 0;0 5000;0 on_floor=1`<!-- frato: pattern -->.

## Longer and wider

If you move an outer wall 500 outwards, the whole house above it can go along. Say so with `take_along=yes`. The house here has two storeys and a roof, and wall 2 is the one at the right:

<!-- frato: drawing länger given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle | wandauf | dach alle -->
```
walldata 2 start=8500;0 end=8500;5000 take_along=yes
```

- What goes along: the ends of the neighbouring walls, the floors whose edge ran along the wall, the walls that stood exactly above it, and the roof. It is one step, and `undo` takes everything back.
- Each part keeps the distance to the wall that it had. A floor that juts out by 1000 juts out just as far afterwards. A wall upstairs that stands further in stays where it is. A floor that lies higher than the wall, with air between, stays too, and the message names it.
- Stairs, chimneys, dormers, windows, rooms and girders keep their place in the house. What no longer fits afterwards is named once in the message.
- If something cannot go along, because a stair is in the way or a side roof would no longer meet the main roof for example, nothing changes at all. The message says what is in the way. With `take_along=no` the wall goes alone.
- When you turn a wall, nothing goes along. If the wall runs another way afterwards, you fetch floor and roof with `from_walls=yes`.

**Thicker studs** are the same as a wall that was moved. Here the outer faces of the studs lie 40 further out afterwards, and floor and roof go along:

<!-- frato: drawing dicker given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle | wandauf | dach alle -->
```
walldata all layers="panel 15; studs 200; panel 60" take_along=yes
```

A thicker panel outside changes nothing in this, a thicker layer inside does: it pushes the studs out, because the line of the wall is its inside face. Change the walls of both storeys in one step, then they stay in one plane.

A floor goes by the side of the wall at which its edge lies. If it lies between the walls, it stays when the studs get thicker outwards. If two floors meet on a wall inside the house, both stay when that wall gets thicker.

`take_along` is also there for moving and for “stretch”: `move y -500 take_along=yes`<!-- frato: pattern --> moves the selected wall with everything that lies on it. If it is always to be so, switch on **Moving a wall takes floor and roof along** in the settings (Ctrl+,) under “Drawing”. That counts for the mouse and the properties too.

**Afterwards.** If the wall went alone, a message names what stayed behind. `settle` brings it along, `settle wall=2`<!-- frato: pattern --> only for wall 2:

<!-- frato: drawing länger -->
```
undo
walldata 2 start=8500;0 end=8500;5000
settle
```

That works later too, and after saving. The drawing remembers the old distance until you bring floor, roof or wall there yourself.

## Naming storeys

Select walls and type what their storey is called, such as `storey Ground`<!-- frato: pattern -->. One timber of each wall is enough, the name counts for the whole wall. This names everything at once:

```
storey all Ground
```

Button “storey”, tab “Building”, group “Constructions”. Or write the name into the field “Storey” in the properties. The command also works for floors, roofs, stairs and single timbers. Give the name before you build on: new walls and stairs take it from the walls at their height, a floor takes it from the walls that carry it. So the example above becomes a house with two named storeys:

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
storey all Ground
floor all
wallabove storey=Upper
roof all
```

After that the floor belongs to the ground storey. If it is to belong to the one above, select it and type `storey Upper`<!-- frato: pattern -->.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Show one storey alone | `show storey=Ground` |
| Show everything again | `show mode=all` |
| Select all timbers of a storey | `select storey=Upper` |
| Select everything that is called so | `select name=stud` |
| A parts list for one storey | `list production ground.xlsx storey=Ground` |
| One plan for each storey | `allplans storey storeys.pdf` |
| The plans of all walls on the ground floor | `allplans group walls-ground.pdf storey=Ground` |
| Rename | `select storey=Ground`, then `storey "Ground floor"` |

A copy stays in the same storey. If it stands a metre or more higher or lower, it gets the storey of the walls at its height, or none. In [IFC files](austausch.md) each storey stands with its height.

## Framing and rules

Button “framing”. Here are the rules by which the timbers are made. If you name no walls, the command counts for all walls.

<!-- frato: drawing main -->
```
framing 1 spacing=500
framing spacing=500 noggings="800; 1600"
```

The second example sets the stud spacing of all walls to 500 and puts noggings at heights of 800 and 1600 mm.

The most important values with their defaults (millimetres):

| Value | Meaning | Default |
|---|---|---|
| `spacing` | spacing of studs, centre to centre | 625 |
| `stud_width` | width of studs | 60 |
| `stud_depth` | depth of studs | thickness of the layer |
| `grid_from` | the stud grid begins at the `start`, the `end` or at a line `line` (`grid_line`) | `start` |
| `plate_height` | thickness of bottom and top plates | 60 |
| `bottom_plate` | bottom plate | yes |
| `top_plates` | number of top plates | 2 |
| `end_studs`, `king_studs`, `jack_studs` | studs at the ends, beside openings, under lintels | yes |
| `cripples` | short studs above and below openings | yes |
| `lintel_width`, `lintel_height`, `lintel_pieces`, `lintel_flat` | lintel: width 60, height 160, 2 timbers, on edge. If two do not fit side by side into the depth of the studs, as in the inner wall 100, there is one in the middle. | |
| `sill_thickness` | thickness of the sill timber | 60 |
| `noggings` | heights of noggings, with semicolons between them | none |
| `noggings_at_joints` | noggings behind joints of sheets | yes |
| `corner_studs` | corner studs as a nailing base | yes |
| `min_clear` | least clear distance between studs | 50 |
| `too_close` | studs that are too close: `move` or `drop` | |
| `sheet_width` | width of sheets | 1250 |
| `sheet_length` | length of sheets | by itself: the shortest that covers the wall |
| `sheets_stand` | sheets stand upright | |
| `row_offset`, `smallest_strip` | offset of the rows (625), narrowest strip (100) | |
| `joints_on_studs` | joints of sheets on studs | yes |
| `batten_width`, `batten_spacing`, `counter_spacing` | battens: width, greatest spacing, greatest spacing of the counter battens | |
| `over_floor` | the outer layers go down over the edge of the floor to the wall below | by itself: yes at the edge of a floor |
| `outer_below` | how far the outer layers go below the foot, with `over_floor` that much further. A negative number leaves a gap | 0 |
| `storey_lap` | how far the inner sheets lap over the joint of the storeys if the wall stands directly on the wall below | 0 |
| `storey_lap_on` | which wall carries the sheets that stand over: `lower` or `upper` | `lower` |

**The edge of the floor between two storeys** is covered by itself. If you put a wall at the edge of a floor with “wallabove” or “wall”, its outer layers go down over the edge of the floor to the wall below. Inner walls end on the floor. This is how you switch it off, for all walls or with its number for one:

```
framing over_floor=no
```

“wallabove” takes over what you have set by hand for the wall below, the no as well. In drawings that already exist nothing changes by itself; there `framing over_floor=yes`<!-- frato: run --> switches it on.

A message names floor, side and wall if the edge stays open:

- The floor stands out in front of the framing, or the wall stands further in.
- The wall has no layer outside.

If only a piece of it stays open, the piece is named too, such as “from 1000 to 4000 from its start”.

If an extension joins the wall, the outer layers go down to the left and right of it. If the floor of the extension lies in front of the edge, sheets and battens are notched only there.

**The joint of two storeys with no floor in between:** if the floor hangs between the walls, the upper wall stands directly on the lower one. With `storey_lap=27` at the upper wall the inner sheets of the lower one stand over by 27, and those of the upper one stay back by 27. The lap lies on the bottom plate of the upper wall and is fastened on site, see [Groups of details](detailgruppen.md). With `storey_lap_on=upper` it is the other way round. At doors the way stays clear. You can also change both values in the list “Constructions” beside the height of the wall. A message comes if the walls are not in one line, if one of them has no sheet inside, if the timber is too low for the lap, or if the floor lies in front of the joint: then the sheets can only be fastened there before the floor is hung.

**How long the sheets are** depends on the wall. Each layer of upright sheets takes the shortest length that covers it from bottom to top: 2500, 2800 or 3000. If you have given the material sheet sizes of its own in the drawing (`sheets` in [Materials](materialien.md)), these count, as far as they are as wide as `sheet_width`. If no length is enough, there is a joint with a nogging behind it, and the piece at the top is at least 400 high. Only in the tip of a gable is it as high as it works out there, but never narrower or lower than the narrowest strip (100). For that the program moves joints beside the ridge purlin and at the slope of the roof to another stud or a little lower. A length that you name with `sheet_length` stays.

The program sees to it that no timbers overlap within a layer, that studs stand between the plates and that joints of sheets lie on studs.

## Fastening sheets

You say once what holds a layer and how far apart. The program looks for the timbers behind each sheet, lays the rows on them and counts.

<!-- frato: drawing platten -->
```
wall 0;0;0 2500;0;0 height=2700 layers="panel 15 OSB; studs 160"
framing 1 top_plates=1
sheathing Wall 1 kind=staples size=1.8x65
```

With `all` the command skips and names walls, floors and roofs without the requested sheet layer. If you name them yourself, the command stops instead.

Two sheets of 1250 × 2700 with 62 staples each: 19 at each long edge, 8 between them at the bottom, 8 at the top and 8 on the stud in the middle. At the edges they are at most 150 apart, on the timbers inside at most 300. So that it works out at both ends, it is 146.7 at the long edge.

**The spacings are presets, not a proof.** What the structural design asks for, you enter yourself. Every list says so too.

In the list “Constructions” it goes without typing: click the wall, the floor or the roof. Below the list there are “Sheets” with the layers of sheets and “Held by” with staples, nails, screws or “Not fastened”, and the sizes behind them.

| Value | Meaning | Default |
|---|---|---|
| `kind` | staples, nails, screws or “not fastened” | staples, screws on floors |
| `size` | diameter x length | staple 1.8x50, nail 2.8x65, screw 4.5x60 |
| `crown` | width of the back of a staple | 11 |
| `edge`, `field` | greatest spacing at the edges and inside | 150 and 300 |
| `distance` | from the edge of the sheet to the row | middle of the timber, at a joint the middle of half its width |
| `rows` | rows at each edge, 1 or 2 | 1 |
| `site` | greatest spacing where a sheet is fastened to the next element on the site; `none`: as at the edges | 70 in walls |
| `site_kind`, `site_size` | what is used there: `same` as in the workshop, staples, ring nails or screws, and its size | as in the workshop; ring nail 2.1x50 |
| `layer` | which layer if several are of sheets: its place in the build-up, in floors and roofs “above 1” or “below 1” | |

```
sheathing Wall 1 edge=75
sheathing Wall 1
```

What you do not name stays. The second line changes nothing and says how the wall is fastened. If you move a window, divide the wall or take another spacing of studs, the program reckons the rows anew. With another build-up a layer keeps its rule if there are sheets of its material on the same side of the studs again. A message tells you if the rule goes or now holds sheets of another thickness.

**Single sheets.** Select them and name `only=yes`. With `kind=layer` they follow their layer again. Sheets that you have drawn yourself are fastened the same way; there the rule always counts for the sheet only. It is held by all timbers on which it lies flat.

**At a hip.** The sheets of both roof surfaces lie on a hip rafter that is backed, and each gets its edge row there. With `backed_hips=no` at the roof they touch an arris only, which holds nothing: the edges at the hip are then told as free. If the roof is divided into elements, the rows in the hip rafter count to the site, as it stands before the elements come. In steep roofs, narrow hip rafters or with long nails, the nails of both sheets can hit each other in the timber. A message tells it; a shorter fastener or a wider hip rafter helps.

**The upper top plate** with joints of its own, as in the detail “Lapped joint”, is put on when the walls stand. The sheet then gets two rows at the top: one in the workshop into the lower plate and one on the site into the upper one, both spaced as at the edges.

**On the site.** If a sheet reaches over the [joint between elements](detailgruppen.md) onto the stud of the next one, it is fastened there only when both stand. This row has a spacing of its own and, if you like, a fastener of its own:

```
sheathing Wall 1 site=70 site_kind=nail site_size=2.1x50
```

In the list it has a line of its own. It is not in the BTLx file, because the machine in the workshop cannot set it; a message names the number. Rules of older drawings have no spacing of their own and stay as they are.

**Messages** name what you should look at: sheets without a timber behind them, free edges, too little room beside the row, and fasteners that are too short or come out at the back. For walls the [check](konstruieren.md) finds them too.

**In the view** you see the rows on what you have selected. This shows them on all sheets:

```
showsheathing on
```

With `off` you see none, with `auto` again only those on the selection.

**The list** counts by element, layer and size, with the sum below:

```
sheathinglist staples.xlsx
```

Waste and pack sizes are not in it. If your [list of materials](materialien.md) has a price for “Staple 1.8x65” or “Staple”, it reckons that too. The rows go into the [BTLx file](austausch.md) and are named at the sheet in IFC.

## Detail groups

Every workshop builds corners, tees, windows and doors in its own way. A detail group keeps that: the build-up of the outer and the inner walls, the grid and a detail for each place. You choose a group and draw, and that is all:

<!-- frato: new -->
```
detailgroup "Timber frame 160"
wall 0;0;0 8000;0;0
wall 8000;0;0 8000;6000;0
```

What your workshop always takes, you set once in the settings (Ctrl+,) on the page “Walls, floors, roofs”: the group of details, or without a group the build-up, the stud width and the stud spacing. `usualwall spacing=600` does it too. It counts for every new wall in every drawing. What is there already stays.

How you change details and draw your own, divide long walls into elements and pass groups on is in [Detail groups](detailgruppen.md).

<!-- frato: drawing main -->

## Changed by hand

If you move a stud, shorten it or give it another name, that is kept when the wall changes. The program remembers what you changed by hand for each timber by itself: place, section, length, outline and thickness of a sheet, name, material, group, colour, number and comment. The rest follows the wall. A message names up to ten of these timbers.

If the wall no longer needs a timber that you have written something on, the message says so and repeats your words, for example “#2 Stud (remark “knot hole”)”. So no note is lost without a word. The same goes for floors, roofs and stairs.

A timber that you have deleted stays deleted.

<!-- frato: pattern table 3 -->
| Task | Button | Command |
|---|---|---|
| Take back changes by hand on selected timbers | “resetparts” | `resetparts` |
| Turn the wall into plain timbers | “makeplain” | `makeplain` |
| Delete a wall with everything in it | “removewall” | `removewall 3` |

With the numbers of the timbers it looks like this. First `resetparts` takes back changes by hand on timber 1, then the inner wall goes with everything in it, then `makeplain` turns the first wall into plain timbers:

```
resetparts #1
removewall 3
makeplain #1
```

For the first two, select a timber of the wall. “resetparts” gives the selected timbers the shape again that the wall has for them. “makeplain” leaves all timbers where they are. But they no longer follow the wall. Walls that touch form one construction and are turned into plain timbers together. The message says how many walls there were and what they are called. It also names the gap or the overlap if only one of the two walls at a joint of storeys has values after that.

Moving, rotating and mirroring:

- If you move all timbers of a wall, the wall moves. The same goes for rotating about an upright axis. The neighbouring walls go along, see [Changing a wall](#wand-ändern). If you move it up or down, what stands on it stays at its height, and a message names it.
- If you tilt or mirror all timbers of a wall, plain timbers are left, and a message says so.
- If you copy all timbers of a wall, the copy is a wall too, with its openings and what you changed by hand. If you copy only some, you get plain timbers. A mirrored copy gives plain timbers too, and a message says so.
- If you delete all timbers of a wall, the wall is deleted.

## Drawings from earlier

With a new version of the program the rules by which it builds walls, floors and roofs can change. Your old drawings stay as they are all the same:

- **Opening changes nothing.** Nor does a new name, a storey, a material, a comment or a value that was the same before.
- **If you really change a wall,** the program builds it anew by the rules of today, and with it the walls that meet it. If a further wall no longer fits at the corner, it goes along too. All other walls stay. A floor or a roof is built anew as a whole when you change something on it, or on a wall that it goes by.
- **A note** then names each wall, floor and roof with new parts and says how many there are. It also names parts that were not there before. With `undo` everything is as it was.
- **Elements** keep their weight, centre of gravity and lifting points as long as their timbers stay as they are.
- **If you are told on opening that elements are not certain,** the drawing comes from a version that did not yet save what belongs to which element. The program then shows no weight and no lifting points. If you click such a part, its properties say so too. Select a timber of the wall or floor and type `resetparts rules=yes`<!-- frato: pattern -->. The program then works them out anew by the rules of today, and the numbers are back. What you changed by hand stays. Without `rules` the program asks about such parts instead of taking back changes by hand.

If the timbers have already been cut, look at this note before you go on.

## Limits

Walls stand upright. Openings are rectangles in the plane of the wall. There are no round openings, no openings one above the other and no rules for a single timber. At most 500 walls, 200 openings in a wall and 16 layers.

## Roofs

A roof is made in one step: roof surfaces, purlins, rafters, hips, valleys and the birdsmouths between them. Like the wall, it stays a roof. If you change the pitch, the timbers follow.

![A hipped roof on four walls, with the list “Constructions” below](../bilder/dach.png)

Button “roof”. The roof stands on walls or on an outline:

<!-- frato: pattern -->
| Task | Entry |
|---|---|
| Gable roof on all walls, 38° | `roof` and then Enter once more |
| Gable roof of 35° on all walls | `roof all 35` |
| Hipped roof of 30° on all walls | `roof all 30 shape=hip` |
| Roof on four corners, top of the wall plate at 2500 | `roof 0;0;0 8000;0;0 8000;6000;0 0;6000;0 height=2500` |

The walls have to form a closed outline. If there is no wall yet, the command asks for the corners of the outline straight away. If a [floor](decken.md) lies on the walls, the roof stands on the floor. If there are several storeys, it lies on the topmost one, even if walls from below are selected at the moment. The message says so. If it really is to go on the lower walls, select timbers of them and type `roof selection`<!-- frato: pattern -->. The outline is the outer edge of the wall plates, the timbers that carry the rafters at the eaves; on walls it is the outside of the framing. The overhang counts from there.

In an L-shaped house the ends of the two wings get gables. At the outer corner between them two eaves meet, and a hip is made there. The message says where that is and which commands make a gable of it.

| Value | Meaning | Default |
|---|---|---|
| `shape` | `gable` gable roof, `hip` hipped roof, `shed` mono-pitch roof | `gable` |
| `pitch` | pitch | 38° |
| `overhang` | overhang at the eaves | 500 |
| `verge` | overhang at the gable | 400 |
| `height`, `measure` | height, measured at the top of the wall plate (`plate`) or of the rafters (`rafter`) | the plate lies on the walls |
| `spacing` | spacing of rafters | 800 |
| `gable_walls` | walls at the gables: `roof` up to the roof, `plate` the same above a level top plate, `level` level | `roof` |

**Changing.** If there is only one roof, you name only what changes. Otherwise its number comes first, or you select one of its timbers.

<!-- frato: drawing haus -->
```
roofdata pitch=40
roofdata 1 overhang=600
rafters spacing=700
```

Rafters, birdsmouth, purlins and overhangs that you always take you set once in the settings (Ctrl+,) on the page “Walls, floors, roofs”, or with `usualroof rafter_width=100 rafter_height=220`. They count for every new roof, not for those that are there.

`roofdata` changes pitch, height, overhangs, outline and name. With `side` or `at` you mean one side only: it can become a gable (`kind=gable`) or get a break (`break_height`, `break_pitch`). `overhang` is the overhang at the eaves; only `break_height` makes the break.

`rafters` changes the rules for the timbers. With `rafters timbers=no`<!-- frato: run --> only the roof surfaces remain. Click an edge to select the roof. Use `rafters timbers=yes`<!-- frato: run --> to bring the timbers back.

**A longer house.** If the outline is a rectangle, the roof has a length and a width: `roofdata length=10500`<!-- frato: pattern --> or the fields below the list “Constructions” (F4). They are those of the outline without the overhangs; the length runs along the ridge, with a hipped roof along the first side of the outline. The start stays, which is the left or the front end. With `end=start` that one moves, with `end=both` both move equally far. Only the roof changes: walls and floors stay, and the message names the lines that let them follow. To make the whole house longer in one step, move the gable wall instead, with [`take_along=yes`](#länger-und-breiter). Any other outline you give with its corners, in quotation marks if you like: `roofdata outline="0;0 10500;0 10500;8000 0;8000"`<!-- frato: pattern -->.

**What is measured from where.** Everything counts from the outer edge of the wall plate. You measure overhangs level, at eaves and gable. You measure the birdsmouth and the depth above the plate square to the rafter, not plumb. The depth above the plate (`above_plate`) is what is left of the rafter over the wall plate. Together with the birdsmouth it makes up the depth of the rafter, so you give only one of the two: `above_plate` with `roof`, `birdsmouth` with `rafters`.

![Section through the eaves: overhang level, birdsmouth and depth above the plate square to the rafter](../bilder/dach-masse.png)

**Half hip.** Draw a gable roof and turn the gable side into eaves that lie higher than the others. There `height` is the top of the upper wall plate, here 1300 above the lower one:

<!-- frato: new -->
<!-- frato: expect 2 elements=37 -->
```
roof 0;0;0 8000;0;0 8000;6000;0 0;6000;0 height=2500 pitch=40
roofdata side=2 kind=eaves height=3800 pitch=45
```

**Two pitches.** If the two sides are not equally steep, the rafters are still cut plumb at the ridge on both sides. The ridge purlin lies like this:

1. It stays centred under the ridge as long as the rafters of both sides have at least 30 mm of bearing there. The birdsmouths may differ in depth, but none may be deeper than set.
2. Otherwise it moves towards the flatter side, only as far as it takes for both to have 30 mm.
3. If that does not work either, it carries only the flatter rafters, with a full birdsmouth over its whole width. The steeper ones get no birdsmouth on it and have to be held at the ridge.

A note then names the side without bearing and the smallest width of the ridge purlin (`ridge_width`) at which both would have 30 mm, if there is one up to 300 mm. **How the steeper rafters are held is for a structural engineer to say.**

Between 2 and 3 the purlin jumps. An example: 30° on one side, ridge purlin 140, rafters 200. Up to 43° on the other side both have their bearing, from 44° on only the flatter ones. At 45° the note names 160:

<!-- frato: new -->
```
roof 0;0;0 8000;0;0 8000;6000;0 0;6000;0 height=2500 pitch=30
roofdata side=3 pitch=45
rafters ridge_width=160
```

If you want a mitre instead of the plumb cuts, select two rafters and take the button “ridge” from the [joints](verbindungen.md). The steeper rafter gets longer at the bottom and can run into the ridge purlin. `clash` shows it, and a birdsmouth on the purlin mends it.

**Walls that do not end at the roof.** The outline belongs on the outside of the studs. If it lies on the lines of the walls instead, the gables stay open. The program moves nothing by itself, but the message names the walls, their sides of the roof and the line that mends it:

<!-- frato: new given wand 0;0 8000;0 | wand 8000;0 8000;6000 | wand 8000;6000 0;6000 | wand 0;6000 0;0 -->
```
roof 0;0;0 8000;0;0 8000;6000;0 0;6000;0 height=2620
roofdata roof=1 from_walls=yes
```

An inner wall stays as high as you draw it. If it runs into the rafters or out above them, the message says so. The second line lets it end below the roof:

```
wall 3000;0 3000;6000 height=4000 build_up=inner
walldata 5 top=roof roof=1
```

`clash` finds walls that come out of the top of the roof too, even if they stand between two rafters and touch none.

**A roof without walls.** For a roof on posts, such as a carport, you give the outline and the height yourself. The outline is the outer edge of the purlins, `height` is their top. Side 1 is the first edge of the outline. In a mono-pitch roof the eaves are there, and the high side is opposite.

<!-- frato: new -->
<!-- frato: expect 1 elements=15 -->
```
roof -600;-70;0 6600;-70;0 6600;5570;0 -600;5570;0 shape=shed pitch=5 height=2490 verge=0 high_overhang=500 spacing=640 plate_width=140 plate_height=240 ridge_width=140 ridge_height=240
```

That is 13 rafters 80 × 200 × 6682.9 on two purlins 140 × 240 × 7200. `high_overhang` is the overhang at the high side. Without it `verge`, the overhang at the gables, counts there. These are the values for the timbers. `roof` knows those with a star as well, and `rafters` changes all of them later:

| Value | Meaning | Default |
|---|---|---|
| `plate_width`, `plate_height` * | wall plate | 120 × 120 |
| `ridge_width`, `ridge_height` * | ridge purlin; in a mono-pitch roof the purlin at the high side | 140 × 240 |
| `plate` | with a wall plate (`yes`, `no`) | `yes` |
| `ridge` * | at the ridge: `purlin`, `board` (40 × 240), `none` | `purlin` |
| `middle_purlins` * | middle purlins, by their share of the way from the wall to the ridge or by the height of their tops, such as `50%` or `3700; 4400`. In a mono-pitch roof the way from wall to wall counts, without the overhangs | none |
| `purlin_width`, `purlin_height` | middle purlins | 140 × 240 |
| `birdsmouth` | depth of the birdsmouth, at most so deep that the seat gets no wider than the purlin | 40 |
| `rafter_width`, `rafter_height` * | rafters | 80 × 200 |
| `spacing` * | spacing of rafters, centre to centre | at most 800 |
| `spacing_from` | `even` divided evenly, `left` or `right` always the full spacing from the left or the right, seen from outside | `even` |
| `eaves_cut` | cut at the eaves: `plumb`, `square`, `level`, `plumb_level` plumb and level | `plumb` |
| `eaves_face` | height of the plumb part with `plumb_level` | 100 |
| `hip_width`, `hip_height` | hip rafters | 120 × 240 |
| `backed_hips` | hip rafters are backed; with `no` they lie lower and stay rectangular | `yes` |
| `valley_width`, `valley_height` | valley rafters | 120 × 220 |
| `collar_ties`, `collar_height` | collar ties and the height of their underside | `no` |
| `collar_width`, `collar_depth` | collar ties, width and depth | 80 × 160 |
| `double` | two side by side: `trimmers` rafters beside openings, `headers` headers | none |
| `shortest` | leave out rafters that are shorter | 300 |
| `material` | material of the timbers | C24 |

**Paired ties.** Type “paired ties” for the selected roof. If there are several roofs, select a rafter first or enter the roof number. Without a roof the German word “zange” still draws a single beam.

<!-- frato: new -->
```
roof 0;0;0 10000;0;0 10000;8500;0 0;8500;0 height=940 pitch=42 middle_purlins=50%
rafters tie=pair every=2 collar_height=purlin
```

A 60 × 160 board on each side of the rafter rests on the lowest pair of middle purlins with level tops. Without those purlins, give the height in millimetres. Count from 1 at the verge and keep counting across dormers and openings. With `every=2`, rafter pairs 2, 4, 6, 8, 10, 12 and 14 get ties here. Where a post stands in the way or there is too little room, both boards are left out. A message tells you where. The ties follow changes of pitch or rafter spacing.

The ends are set back 20 mm from the roof surface. At each end one M12 bolt passes through all three timbers. In the constructions list you can change the setback, diameter and number of bolts (zero to two). With “tie=between” a single collar tie between the rafters can have a tenon, screws or no fastening. Screws need approval for end grain. The clearances are layout rules, not a proof of strength.

A lean-to roof with posts and braces is made by `carport` in one go ([A carport](carport.md)). Under a roof of `roof` you draw the posts yourself, as in the second part there. If they are tenoned into the purlins, they get longer or shorter with the roof when the pitch changes. Braces then go up or down with the purlin and keep the length of their legs. The program tells you which.

**Roof windows and chimney.** Button “roofopening”, or type `roof window`. The command cuts off the rafters in the way and puts headers between the rafters beside them.

<!-- frato: drawing haus table 2 pattern=1 -->
| Task | Entry |
|---|---|
| Window 800 × 1200 from corner to corner | `roof window` and two points |
| Window on side 1, 3000 from the left end, 2000 above the eaves | `roof window side=1 position=3000 up=2000` |
| Chimney 400 × 400, middle at 6000;1200 | `roofopening at=6000;1200 kind=chimney` |
| Move window 1 | `roofopening opening=1 up=1800` |
| Remove window 1 again | `roofopening opening=1 remove=yes` |
| Double the rafters beside openings and the headers | `rafters double=trimmers,headers` |

`position` counts from the left end of the side, seen from outside. `up` counts from the eaves, up the slope. You measure the length of a window up the slope, that of a chimney level. 50 mm stay clear of the chimney; `clear` sets this. **How much is needed is for the maker and the chimney sweep to say.**

The rafters stay where they are. If there is a lot of room beside the opening up to the next rafter, a side rafter closes that side. If the opening catches only the edge of a rafter, a note says how far you would have to move it. If a purlin runs through the opening, it is not cut, and a note names it. In the lists the openings stand under their roof. You change place and size there.

**Dormer.** Button “dormer”. You say where the front stands. The program does the rest: a front with a window, two cheeks, the roof of the dormer and the headers in the main roof. If you say no more, it is a **shed dormer**.

![A shed dormer on a roof whose rafters can be seen](../bilder/gaube.png)

<!-- frato: table 2 pattern=2 -->
| Task | Entry |
|---|---|
| In the middle of side 1, with usual measures | `dormer side=1` |
| From one end of the front to the other | `dormer` and two points |
| On side 3, 2400 wide, 3000 from the left end, 1000 from the eaves | `dormer side=3 position=3000 up=1000 width=2400` |
| Make dormer 1 higher | `dormer dormer=1 height=1300` |
| Window 1200 × 700 | `dormer dormer=1 window_width=1200 window_height=700` |
| Remove dormer 1 | `dormer dormer=1 remove=yes` |

`position` and `up` count as for an opening, so `position` goes to the left corner of the dormer. The width counts over the studs of the cheeks, the height at the front from the main roof up to the roof of the dormer. You do not give the depth: it follows from the height and the pitches. If the dormer reaches over the ridge, the program tells you by how much. Then a lower front, a flatter dormer roof or a place further down helps. If it stands too near the verge, the program names the smallest distance. If the front stands before the wall of the house, over the overhang, a note says that too.

**Moving a dormer to the other slope:** The distance up the slope from the eaves stays the same. If the dormer does not fit, give a different distance with `up`. A roof window moved to another side without this distance is centred up the slope.

Two rafters run through under each cheek, with `double=no` only one. If the roof has layers, a **packing** lies outside beside them when the rafters do not reach under the counter batten at the cheek. With thick cladding it is another rafter. So no batten and no board ends in the air beside the dormer. The clear width stays. A rafter that stands in their way is left out. A rafter close beside them is left out too if the bay does not get too wide without it. Otherwise it moves to the middle of the bay. The front stands on a header that is level on top. If you say nothing, the window gets as large as the front allows. `layers` sets the layers of front and cheeks, as for a wall. The parts belong to the roof group. The dormer name is in the subgroup, not in the “Group” column of the parts list. The dormer itself stands under the roof there, with its measures to change. If the roof changes or you move it, the dormer goes along. Its pitch follows the roof too, as long as you give none of its own. With a pitch of its own it keeps that, and a note names it. If you give its rafters only a width or only a height, the other one goes on following the rafters of the roof. The roof of a shed dormer ends with the cheeks.

**Dormer with a gable roof or a hip.** You choose it with `kind`: `shed`, `gable` or `hip`. With the button you click the place first, and the program asks about the roof of the dormer at the end. A dormer that is already there gets another roof this way and keeps its place, its width and its height.

![A house with a shed dormer, a gable dormer and a hipped one](../bilder/gauben.png)

<!-- frato: drawing gauben table 2 given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=45 | gaube side=1 -->
| Task | Entry |
|---|---|
| One with a gable roof in the middle of side 3, 1800 wide | `dormer side=3 kind=gable width=1800` |
| Turn dormer 1 into one with a gable roof | `dormer dormer=1 kind=gable` |
| Turn dormer 1 into one with a hip | `dormer dormer=1 kind=hip` |
| Change the overhang at the cheeks | `dormer dormer=1 side_overhang=200` |

Here the height of the front counts up to the roof over the outside of the cheeks, so the ridge lies higher. If you say nothing, the dormer roof gets as steep as the main roof, but at most 45°. It stands 300 over at the front and at the cheeks. `side_overhang` gives the cheeks an overhang of their own.

Wall plates lie on the cheeks and a ridge board at the top, and with a hip there are two hip rafters as well. The opening in the main roof ends where the cheeks end. Behind it the rafters of the main roof run through under the dormer. On them lie two **valley boards**, and the rafters of the dormer stand on those. If the roof has layers, those of both roofs end at the valley. Under the overhang at the cheeks the boarding of the main roof runs on up to there. If the roof is insulated or lined inside, a small **gable** of bottom plate, top plate and studs stands on the header behind the dormer: it closes the triangle between header and dormer roof, carries the lining and is insulated with the rest. At the ridge, hip and valley of the dormer its boards and sheets are cut at a slant, so that no slit stays open at the tip or at the corner of the eaves.

If the hipped dormer is so low or so wide that its hips do not meet before the main roof, the program names the smallest height. It does so too for a front that is too low for rafters and cheeks. If two dormers stand too close together, it names the smallest distance from middle to middle. The roof layers count here: if you add them later, dormers with a ridge need a little more room. It leaves out rafters under 300 long at the tip and says so. At the hip the jack rafters in front of the front and beside the cheeks hang from the hip rafter only, with no plate below them. A note gives their number: screw them on there and tie them together at the eaves with a fascia board. The program does not work out whether headers, rafters and valley boards carry the load: **that is for the structural engineer to say.**

**Joining two roofs.** Button “joinroofs”. A wing, a porch or a cross gable gets a roof of its own. With this command it runs on until it meets the main roof.

![A side roof ends with two valley boards on the rafters of the main roof](../bilder/nebendach.png)

<!-- frato: drawing nebendach table 2 pattern=1 given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=42 | dach 3000;-5000;0 7000;-5000;0 7000;0;0 3000;0;0 height=2500 pitch=42 -->
| Task | Entry |
|---|---|
| Point at both roofs in the model | `joinroofs`, click a timber of each roof, Enter |
| Roof 2 ends at roof 1 | `joinroofs roof=2 main=1` |
| Valley boards 50 thick and 200 wide | `joinroofs roof=2 main=1 thickness=50 width=200` |
| Without valley boards | `joinroofs roof=2 main=1 thickness=0` |
| Part them again | `joinroofs roof=2 main=1 remove=yes` |

First draw both roofs with `roof`, the side roof up to the wall of the main house. The lower one ends at the higher one. The rafters of the main roof run through below it. Only where the house of the side roof stands before the wall do they end at the wall. Boards lie on the rafters along the valleys, and the jack rafters of the side roof stand on them. The boards belong to the side roof. If you say nothing, they are 40 mm thick and as wide as the jack rafters need.

You can go on changing both roofs. If you move or lift one, or change its pitch or outline, the program works out the junction anew. If the roofs no longer meet, the side roof ends at its own side, and a note gives the reason. As soon as they meet again, the junction is back. In the lists it stands under the side roof as “Ends at roof”. There you change the boards or part the roofs.

The main roof has to be at least as high as the side roof. The side roof has to meet one single roof surface and not go beyond a hip or ridge. The program leaves out jack rafters under 300 mm long and gives their number. **A purlin that ends on the main roof needs a support there.** You draw that yourself, and a note reminds you. Whether the rafters of the main roof carry the load is for the structural engineer to say.

**Roof layers.** Button “rooflayers”, then Enter. One word puts everything on the rafters that a tiled roof needs below the tiles: boarding, membrane, counter battens and battens.

![A roof with boarding, counter battens and battens, the battens spaced to the gauge](../bilder/dachaufbau.png)

<!-- frato: drawing haus table 2 -->
| Task | Entry |
|---|---|
| Layers for a tiled roof | `rooflayers tiles` |
| With insulation between the rafters and gypsum boards inside as well | `rooflayers insulated` |
| Batten gauge as the maker of the tile says | `rooflayers gauge=340 first_batten=320 last_batten=30` |
| Layers of your own on the rafters | `rooflayers above="panel 22; counterbattens 40; battens 40"` |
| Boarding of narrower boards | `rooflayers above="boards 24; counterbattens 30; battens 30" board_width=120` |
| Only battens below the rafters | `rooflayers below="battens 30"` |
| Insulation 160 in rafters of 200, with the air above it enclosed | `rooflayers between="insulation 160 Mineral wool; air 40 Air"` |
| U-value of the roof | `uvalue roof=1` |
| Remove all layers | `rooflayers none` |

The layers always begin at the rafters: `above` counts upwards, `below` downwards, and `between` lies between them. The words are those of the wall: `boards`, `panel`, `battens`, `counterbattens`, `insulation`, `membrane` and `air`. Insulation, membranes and air need room and stand in the roof list with their area, but they are no parts. The area of insulation counts across the rafters, so with rafters 80 wide every 770 it is about a tenth more than what lies between them. For layers every opening is taken off there, even a small one.

**U-value of the roof.** As soon as a roof has layers, `uvalue` works it out for the roof too. Each dormer gets values of its own for its roof, its cheeks and its front without the window. You give the dormer insulation in the cheeks, for example `dormer dormer=1 layers="panel 15 OSB; studs 120 C24 + Mineral wool 035; panel 15"`<!-- frato: pattern -->. If the insulation does not fill the rafters, the program assumes that the air above it is ventilated: that air and everything above it is then left out. If it is enclosed, you write the air as a layer as well until the rafters are full, as in the table.

**Batten gauge.** The program measures up the slope from the upper edge of one batten to the upper edge of the next. If you say nothing, the first batten lies with its upper edge 350 above the eaves, the last one 40 below the ridge. Between them it divides evenly, and no bay gets larger than `gauge`. If you say nothing, the greatest gauge goes by the pitch. A note gives you the rows and the gauge of each side. **What counts is what the maker of the tile says.**

Boards and battens are at most 5000 long unless you say otherwise (`board_length`, `batten_length`), and butt on rafters, in the next row on other ones. At eaves and verge the layers end flush. At ridge, hip and valley the layers of both sides meet. At hip and valley, boards and battens are cut at a slant. Beside a dormer a counter batten of its own runs along cheek and valley, and the battens end on it. If a board or a batten stands more than 100 beyond the last timber, a note gives the number and the place. That is mostly at hips and valleys: put a timber under the ends there. Roof windows and chimney stay clear. **Dormers** get the same layers on their roof, with a gauge of their own for their pitch. If the rafters of the dormer are lower than the insulation is thick, a note says so. It also names layers that are left out there altogether. Where a **side roof** ends at the main roof, the layers of both roofs end at the valley. Each of the two roofs has layers of its own, so enter them twice. Inside, the lining of the side roof ends at the wall of the main house.

![A house with a dormer and a wing, the boarding and the battens end at the valleys and at the dormer](../bilder/dachaufbau-gaube.png)

The lining inside ends at the walls, at purlins and at collar ties. The layers belong to the roof: a new pitch, a new opening, and they fit again.

Not included are counter battens along the hips and valleys of the roof, hip battens, eaves boards and the tiles themselves. The sizes of the battens are usual ones. If the rafters are far apart for the battens, a note says so.

### Roofs in elements

Button “roofelements”. It divides roofs into elements that are built in the workshop and laid with the crane. An element is a piece of one side of the roof from the eaves to the ridge: rafters with all their layers. If the roof has no layers, they are frames of rafters. **Not included are** purlins, hip and valley rafters, collar ties, valley boards and the dormers with their rafters. They already stand when the elements arrive.

The joints run up the slope and lie on the centre lines of rafters. They never go through a roof window, a chimney or a dormer, nor through the headers around them. At a hip the element ends at the hip rafter.

On both sides of the ridge the joints lie at the same places, as long as the elements stay small enough that way. If a window or a dormer is in the way on one side, each side gets joints of its own. If the centre lines of the rafters are not enough, a joint also lies right beside the opening: the rafter that the header hangs from is then the last one of its element.

**Without a ridge timber and with collar ties** the rafters stand in pairs, and none may be missing opposite. There, joints with rafters always lie the same on both sides, and a window is in the way of the opposite side too. With `rafters=between` all rafters stay, and the sides may differ.

**If an element stays too large**, the message names the opening or dormer that is in the way, on which side, and what helps: how far a window would have to move to the side and where there is then room for a joint, or with which width and which weight the element could stay like that.

![A roof in eight elements, one of them lifted to show it](../bilder/dachelemente.png)

<!-- frato: drawing dachelemente table 2 given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=30 | dachaufbau tiles -->
| Task | Entry |
|---|---|
| Divide all roofs into elements | `roofelements all` |
| Elements up to 2 m wide and 250 kg | `roofelements all widest=2000 heaviest=250` |
| Full widths from the first edge on, the last two share the rest | `roofelements all widest=2550 heaviest=2000 widths=full` |
| The joint lies between two rafters | `roofelements all rafters=between` |
| One shared rafter at the joint | `roofelements all rafters=shared` |
| One for each element again | `roofelements all rafters=own` |
| A joint by hand, at the nearest free rafter | `roofjoint 3100;1000` |
| A joint exactly 6500 from the left end of side 1 | `roofjoint side=1 position=6500` |
| Move joint 1 | `roofjoint joint=1 side=1 position=3300` |
| Joint 1 gets only one rafter | `roofjoint joint=1 rafters=shared` |
| Joint 1 only on its side of the ridge | `roofjoint joint=1 alone=yes` |
| Remove joint 1 | `roofjoint joint=1 remove=yes` |
| Everything in one piece again | `roofelements all remove=yes` |

| Value | Meaning | Default |
|---|---|---|
| `widest` | greatest width along the eaves | 2550, as wide as a lorry |
| `longest` | greatest length up the slope. There are no joints across the rafters: if the side of the roof is longer, a message says so | 12 000 |
| `heaviest` | greatest weight in kg, with insulation and membranes as in the [element list](kran.md) | 2000 |
| `widths` | `even`: all as equal in width as possible; `full`: full widths from the first edge on | `even` |
| `rafters` | rafters at the joint: `own` one for each element, `shared` one for both, `between` none | `own` |

With 0 there is no limit. The width includes the overhang at the verge. If all roofs of a workshop are to be divided the same way, put the values into a [detail group](detailgruppen.md) once.

**Which rafters at the joint?** With `own` each element is stiff by itself, and every sheet and every batten ends on timber. That costs one more rafter at each joint. `shared` saves it, but the next element has an open edge until it is laid. With `between` all rafters stay as they are. Boarding and battens then stand half a bay beyond the last rafter, without a bearing. For a single joint you choose something else by pointing at it: `roofjoint 3100;1000 rafters=shared`<!-- frato: pattern -->. With `rafters=none` it goes by the whole roof again.

**As with walls and floors** each element is an assembly: “Roof 1 / 3” with a parts list and a sheet of its own. The sheet shows it square to the roof surface and in section, and the overall measure is that of the element lying down. The count goes side by side, seen from outside from the left. In the list “Constructions” the elements stand under their roof. There you move a joint by changing the place where the element begins. If the roof changes, it is divided anew. A joint by hand stays where it is, with another pitch and another overhang too. If a window lies there later, it moves to the side, and a message says so. If the window lies opposite, the joint stays where it is and is missing only there. If timbers of a roof are selected, `elements`<!-- frato: pattern --> divides the roof too.

You see the weight, centre of gravity and lifting points of an element when you click it in the list: lying down from the lorry and tilted for putting up, see [Elements and crane](kran.md).

The rows of battens run on alike over all elements, and each rafter has its counter batten. You divide two joined roofs each by itself.

On the tab “Constructions” of the lists each roof stands with its pitch, its area and the lengths of ridge, hips, valleys, verges and eaves. Below the rows you change the name, pitch and overhangs and delete the roof. `rooflist areas.xlsx`<!-- frato: run --> writes the areas and lengths into a file, with the roof, cheeks and front of each dormer, and for each layer the area and the length of the battens. The roof under a dormer does not count. Openings up to 2.5 m² are measured over: roof windows and chimneys stand there with their area but are not taken off. Larger ones are taken off. `removeroof 2`<!-- frato: pattern --> deletes roof 2 with all its timbers.

If the walls get higher or lower, the roof goes along. If they move, it stays unless you say otherwise: see [Longer and wider](#länger-und-breiter). `roofdata from_walls=yes`<!-- frato: pattern --> takes outline and heights from them anew. The other way round, the gable walls follow the roof. An inner wall follows it with `walldata 5 top=roof`<!-- frato: pattern -->. A wall that ends below the roof like this never lifts it. If you give a gable wall heights of its own (`heights`), what counts for the roof is how high it ends at the eaves, not its peak. The sizes of the timbers are usual ones and no structural proof. `removeroof 1`<!-- frato: run --> deletes the roof with all its timbers.

## Floors

Floors too are made in one step, lie on walls or an outline and can be changed as a whole later: see [Floors](decken.md).
