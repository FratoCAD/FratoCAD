# Design

The buttons for this work are on the tab “Design” of the tools. The buttons for view, section, work plane, hiding and selecting are in the area “View”.

One example runs through this chapter and through [Joints](verbindungen.md): a small roof truss made of a tie beam, two rafters and a king post. It has a span of 6000 mm and a pitch of 30°. In this chapter you draw the four timbers. In the next one you connect them.

Begin with a new, empty drawing. The timbers then get the numbers 1 to 4. The numbers below are only right if you take the steps in this order.

## Example: the timbers of the truss

**The corner that counts.** “Start” and “End” of a beam are not middle points but corners of the section. The program measures the width and the height from this corner. If you look from the start to the end, the width goes to the left of the corner. The height goes up. For a sloping timber, “up” is square to the axis of the timber, towards the upper side of the roof. So a beam from `-3000;-60;0` to `3000;-60;0` with a width of 120 lies from -60 to +60 in Y, evenly about the X axis. While you draw or type, the timber stands pale in the view as it will lie, also for `beam 0;0;0 y2800`<!-- frato: pattern --> before you press Enter. It should lie on the other side? Draw it from the other end.

![Looking from the start to the end: the width lies to the left of the typed line, the height above it](../bilder/bezugsecke.svg)

If a beam lies on the wrong side, swap start and end. A beam in the X direction has its width towards +Y, one in the Y direction towards -X.

1. **Tie beam.** Button “beam”. Or type:

   ```
   beam -3000;-60;0 3000;-60;0 120x200 name="Tie beam" material=C24
   ```

   That is a beam 6000 long, 120 wide, 200 high. Its underside lies at Z = 0. It gets the number 1.

2. **Rafter, left side.** The rafter begins at the bottom on the outside and rises to the right. At the end of the tie beam its underside is to meet it 50 mm below the top. The birdsmouth goes there later. Over a length of 3464 mm in X it rises by 2000 mm (that is 30°).

   ```
   beam -3374;-40;-66 @3464;0;2000 80x180 name=Rafter material=C24
   ```

   `@3464;0;2000` counts from the start of the rafter: the end lies at `90;-40;1934`. The rafter is about 4000 mm long. Measured level, its underside goes 374 mm beyond the end of the tie beam. It gets the number 2.

3. **Rafter, right side, by mirroring.** The right rafter is the mirror image of the left one in the upright plane through the middle (X = 0).

   ```
   mirror #2 0;0;0 x copy=yes
   ```

   The three values are the timber (`#2`), a point on the mirror plane (`0;0;0`) and the direction square to the plane (`x`). `copy=yes` keeps the original. The mirror image is timber number 3.

   With buttons: click the left rafter, choose “mirror”, take `x` as the direction and then enter the point. The preview shows both rafters. Press Enter to confirm “Keep the originals”.

4. **King post.** It stands on the tie beam in the middle, 100 × 100 mm, 1750 mm high.

   <!-- frato: expect 1 elements=4 -->
   ```
   beam -50;-50;200 @0;0;1750 100x100 name="King post" material=C24
   ```

   It begins on top of the tie beam (Z = 200) and ends at Z = 1950. It gets the number 4.

The status line now says “4 elements”. Click the tie beam: the properties show a length of 6000 mm and a section of 120 × 200 mm. The rafters show about 4000 mm. F4 opens the lists. All four are on the tab “Elements”.

The joints follow in the next chapter. First the tools one by one.

## Beams and round timbers

Button “beam”. Command `beam start end width height`<!-- frato: pattern -->. More values: `up` (the direction the height side faces, else up), `name`, `material`, `pitch` (turns a timber that you gave level up at its start, the length stays), `like` (a timber that gives section, name and material as far as you do not say them).

What you do not say comes from the area “New elements”, else from the default: 80 wide, 200 high.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Beam 3000 long in the X direction, with the default measures | `beam 0;0;0 x3000` |
| Purlin 120 × 240 | `purlin 0;500;0 x2500 120x240 material=C24` |
| Post 100 × 100, 2000 high | `beam 0;1000;0 @0;0;2000 100x100` |
| only the height 300, the width as usual | `beam 0;500;0 x1000 _ 300` |
| Rafter at a pitch of 30°, 3000 measured level | `beam 0;0;2400 @0;3000;30° 80x200` |
| Rafter at a pitch of 30°, the timber itself 3500 long | `beam 0;0;2400 y3500 80x200 pitch=30` |

**Step by step.** If you type only `beam` and Enter, the command line asks for one value after the other. For a post 2400 high in an empty drawing you type `post` and then:

1. **Start.** Enter takes the origin `0;0;0`, including for the next timber. If the active point sits at a chosen timber, Enter takes that instead. Click a different point or type its coordinates; a length alone is not a start point.
2. **End or length.** Click the end or type the length, here `2400`.
3. **Direction.** After a length the program asks where the timber goes. Click X, Y or Z, type the letter or go there with the arrow keys. In the view the timber stands pale in the direction that is yellow at the moment. A minus turns it round: `-x`, or only `-` for the yellow one. Enter takes it. For a post, a stud or a column it is Z, for all others X. Esc goes back to the length.
4. **Width and height.** The timber is complete now: Enter draws it with the section that stands in the field. If you want another one, type the width, Enter, the height, Enter. You can also click both, the height in the open too. They are measured from the start on a line in the direction of the width or the height. The yellow label shows the measure. A click into the open gives whole millimetres, a caught corner its exact measure. If a number stands in the field already, the number counts. If the view looks exactly along the height, as from above, the program tells you to turn the view or to type a number.

   Neither a click nor a negative number takes them to the wrong side. The program says where the width goes and asks again. If it is to go to the other side, start at another corner or draw from the other end. For the height only another corner helps.

The question for the direction is left out when it is clear already: if you type `z2400`, the timber goes along Z. If the pointer has caught a point, such as a corner, it goes there. The strip says beforehand what Enter does, for example “2400 along Z”. `round` and `steelbeam` ask in the same way.

If you draw a beam exactly where one like it lies already, you get it all the same. A message then says that there are two there now. If you did not mean that, take Ctrl+Z.

Button “round”, command `round start end diameter`<!-- frato: pattern -->. Start and end are the corners of the square around the section, not its middle. Default: diameter 160.

```
round 0;2000;0 @4000;0;0 220
```

## Steel beams

Button “steelbeam”, command `steelbeam start end profile`<!-- frato: pattern -->. You type the name of the profile, the program knows its measures. Start and end are the corners of the box around the section, as with a beam. The material is `S235` if you say nothing else.

<!-- frato: drawing stahl -->
<!-- frato: table 2 -->
| Profile | Entry |
|---|---|
| I-beam: `IPE` 80 to 600, `HEA` and `HEB` 100 to 600 | `steelbeam 0;0;0 x5000 "HEB 160"` |
| Channel: `UPE` 80 to 400 | `steelbeam 0;500;0 x3000 "UPE 200"` |
| Angle: legs and thickness | `steelbeam 0;1000;0 x2000 "L 100x65x8"` |
| Hollow section: height, width, wall | `steelbeam 0;1500;0 x2000 "RHS 120x80x5"` |
| Pipe: diameter, wall | `steelbeam 0;2000;0 @0;0;2500 "CHS 114.3x5"` |

Square hollow sections and angles with equal legs have one number less: `SHS 100x5`, `L 80x8`. If there is no such size, the program names the nearest ones. Seen from its start a channel opens to the right, and the upright leg of an angle is at the left. “mirror” turns that round.

Joints take steel away as they take wood, bores and bolts go through. You change the length as with a timber. Another profile you type in the properties, or you take the button “steelprofile”. The axis stays where it is then, or the side that you name with `keep`:

```
steelprofile #1 "HEB 180" keep=top
length #1 end 500
```

In the lists the profile stands behind the material, such as “S235, HEB 180”. The cutting plan has bars of its own for each profile. BTLx files leave steel beams out, as they are for timber machines.

<!-- frato: drawing main -->

## Panels

Button “panel”, command `panel corner length width`<!-- frato: pattern -->. And `thickness` (18), `name`, `material`. The panel lies flat and grows upwards by its thickness. With `like` you take length, width and thickness from another panel.

```
panel 0;3000;0 4000 1200 thickness=24 name=Subfloor
```

If it is to stand or to slope, take the button “rectpanel” and click three points: two corners with the length between them, and a point on the side across. Where on that side it lies makes no difference; the panel stays square. It grows to the side that faces up. This one is 2000 long and 1000 wide and rises towards the back:

```
rectpanel 0;4500;0 2000;4500;0 0;5100;800 thickness=22 name=Boarding
```

Button “outline”, command `outline point point point …`<!-- frato: pattern -->. You give the corner points of the outline. They must lie in one plane. The panel grows to the side that faces up. You cannot type holes. You get them when you make a panel from a plan (see [Exchange](austausch.md)).

```
outline 0;6000;0 2000;6000;0 2000;7000;0 0;7000;0 thickness=24 name=Cover
```

## Points and snapping

If a command asks for a point, you can type it (see [First steps](erste-schritte.md)) or click it in the model. When you click, the pointer snaps to a point. A small sign shows where. If several points are near, this order counts and the highest one wins:

1. crossing point of two edges (not where they share an end)
2. end of an edge
3. corner of a cut, where the section view meets an edge
4. corner of the section in the frame of the timber. This helps where a sloping end has lost its corner.
5. the origin `0;0;0`. If the corner of a timber lies there, the corner counts.
6. middle of an edge
7. middle of the flat face that the pointer is on. At the end of a timber that is the middle of its section.
8. the point square on to a construction line
9. a point on the edge
10. the axes X, Y, Z through the origin, and the lines parallel to them through the point you started from
11. the face under the pointer

Between points of the same kind the nearer one wins. Points hidden by another timber do not count. Construction lines and points count like edges, and so do the lines of a plan laid under the model.

**The active point.** If you click a timber, the active point sits at the corner of this timber that is nearest to the pointer. On a round timber it is the middle or the rim of an end. A double click puts it exactly where the pointer meets the timber. Its coordinates in millimetres stand at the top of the properties. You can mark and copy them.

If a command asks for the point it starts from, Enter takes the active point. The strip shows it beforehand. That is so for moving, copying, dividing, stretching, rotating, mirroring, cutting through, cutting, boring and for the start of a new beam. With Enter “cut” takes the end where it sits. “mirror” asks for the direction first. Press Enter there, and the question for the point on the plane comes. The point must lie on one of the timbers that the command works on. Otherwise the program does not offer it.

The active point belongs to its timber and goes with it, even if you type the values. If you move the timber by 500 in X, the point sits 500 further on at the same corner. If you make it longer or higher, the point stays at its end and its edge. After copying it sits on the first copy, after mirroring still on the original. If you undo the command, the point goes back too. If you cut off its whole end, it sits at the nearest corner. If a sloping cut takes away only its corner, it stays where that was; click a new one then. If you delete its timber, there is none until you click one again.

This is how you move a timber with one corner to another:

1. Click the timber near the corner.
2. Type `move` and Enter, then `points` and Enter.
3. Press Enter. That makes the corner the point you start from.
4. Click the corner it is to go to.

If a kind of snapping is in your way, switch it off. On the right of the status line there is a switch for each, with the sign that also appears in the model. The origin belongs to the main axes, its sign is a circle with a cross. If a kind is off, the next kind in the order counts.

<!-- frato: window table 2 -->
| Switch | Command | snaps to |
|---|---|---|
| Corners and ends | `corners` | ends of edges and lines, corners of timbers and of a cut |
| Middles | `middles` | the middle of an edge, a line or a flat face |
| Crossings | `crossings` | where two edges or lines cross |
| Square on | `squareon` | the point of a construction line that lies at a right angle to the last point |
| Edges | `edges` | every place on an edge or line |
| Main axes | `axes` | the origin, the X, Y and Z axes and the lines parallel to them through the last point |

The point on the face under the pointer cannot be switched off. The program remembers the switches, for the next start too.

### Measuring

Button “measure” (O or Alt+M). The command line at the bottom now says “Measure”, and the button is yellow. Click two points or type them: `0;0;0`, `@0;0;500` or `x500` from the first point. The program shows the distance and how far it is in the x, y and z directions (dx, dy, dz). Then it goes on with the next pair. The last result stays until the next one is there. Esc or Alt+M once more ends measuring. The result then stands in the status line.

What is measured depends on what you click. What the second click will give stands at the pointer before it:

| You click | You get |
|---|---|
| two parallel edges or faces | “Square distance”: straight across between both, wherever you clicked |
| a corner or middle and an edge or face | “Square distance”: from the point square to the edge or face |
| two corners or middles | “Distance”: from point to point |
| into the open, or you type a point | “Distance”: from point to point, so 500 with `@0;0;500` |

What is off by at most half a millimetre over 5 m counts as parallel. If two edges or faces are not parallel, the result says so, and it is measured from click to click. When the model changes, the result goes away.

Clicked the wrong one? Esc or Backspace takes the first click back. Only the next Esc ends measuring. It is the same with angles.

If a command was open, it waits and then goes on where you were.

**Angles:** Button “protractor” (Alt+Shift+M), right beside “measure”. With the switch “Distance | Angle” in the command line you change over while you measure, too.

![The angle between rafter and beam: arc and number in the model, the values in the strip below](../bilder/winkelmessen.png)

1. Move over the model. What a click means lights up, and at the pointer stands “edge”, “face”, “axis” or “corner”.
2. Click the first edge. Its slope, its length and its direction in plan to the X axis stand in the strip at once. That is how you read the pitch of a roof at a rafter with a single click.
3. Click the second edge. In the model stands the arc with the angle, in the strip also what is missing to 180° and both slopes.

You can click a face instead of an edge. Two faces give the angle in which they stand to each other, for example two roof slopes at a hip. What is measured is the angle on the side where you clicked. If both are parallel, their distance stands there instead of the angle. On narrow faces the middle takes the face and the rim the edge; the word at the pointer says which. A click on a number in the strip copies it.

**Plane:** Beside it you choose how the angle is looked at, also after the clicks. “true” is the angle in space. “as seen” measures what you see at the moment, and the number goes along when you turn the view. With “face” you click the face in whose plane is measured. “square to Z” is the plan, “square to X” and “to Y” are the views from the side. If an edge is exactly square to the plane, it is only a point in it. The program then says so instead of giving a number. “Parallel in this plane” means: seen from there both run alike, in space perhaps not.

**At a corner:** First click a corner, then a point on each of the two legs. If you want the distance of the corner from a face, switch to “Distance”. You can also type that on one line:

```
protractor 0;0;0 4000;0;3000 5000;0;0
```

The program says: “The angle is 36.87°, 143.13° are missing to 180°.” It also names how steep both legs are against the level.

## Work plane

Without a work plane the points you click lie on the timbers. Where there is no timber, they lie in the main plane that you look at. With a work plane every point you click lies in this plane. That is how you draw on a wall or a roof slope.

| Button | Key | Effect |
|---|---|---|
| “plane” | . (full stop) | the work plane is the face you clicked last |
| “sheet” | Alt+H | the work plane is a plane you look straight at |
| “pointplane” | | the work plane is the plane through three points that you click or type |
| “free” | Alt+. | no work plane |
| “lookat” | | the view turns so that you look straight at the face you clicked last |
| `lengthways` | Alt+S | you look along the length of the part you clicked last |
| `widthways` | Alt+A | you look along its width |
| `heightways` | Alt+D | you look along its height |

Example: you want to lay battens on a roof slope. Click the face of a rafter, choose “plane” and “lookat”. The view now looks straight at the face, and every further point lies in it.

**Through three points.** “pointplane” asks for three points. A work plane that is already on does not count meanwhile: you can click any point of the model. After that Enter takes the plane as the points lie. If you type `plumb` instead, it stands upright, with `level` it lies flat, both through the first point. That helps with a survey whose points are off by a few millimetres. If the three lie on one line, everything stays as it was, and the program says so.

**Out of the plane.** `n` means: square to the work plane. This is how you place a timber by its section on a slope: “beam” button, click the start in the plane, then type `n1200`. The timber stands square on the face and is 1200 long. Minus goes to the other side. If you type `n` alone, the end follows the pointer along this line. `n` also works for moving, for boring and as the axis for turning. The front is the outside of a face that you clicked, and with “sheet” the side you looked from. If no work plane is on, the program tells you.

## Moving

Select the timbers, type `move` and say the direction and the distance: `x`, `625`. You need no point to start from. Minus goes back.

**Directions.** `x`, `y` and `z` are the axes of the drawing. `l`, `w` and `h` are length, width and height of a timber, even if it lies at a slant. What is meant is the timber you clicked last, else the one you selected first. The question and the message give its number. The number may stand right behind the letter: `l-625` is the same as `l -625`. A point works instead of the number, too. Then it counts how far it is from the point you clicked last in this direction. If you have clicked nothing, you first give the point to count from, then the second one. That is so for moving, copying, dividing, stretching and mirroring.

In one line it goes in one go:

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| timber 1 up by 100 | `move #1 z 100` |
| and down again | `move #1 z -100` |
| back by 50 along its own length | `move #1 l-50` |
| as far in X as from one point to the other | `move #1 x 0;0;0 50;0;300` |
| in several directions at once | `move #1 @0;0;50` |
| from one point to another | `move #1 0;0;0 0;0;50` |
| the same, but stop 20 before the target | `move #1 0;0;0 0;0;50 stop_short=20` |

With the mouse: button “move”, then click X, Y or Z on the axes at the bottom left and type the distance. Or click two points in the model right away, from where and to where. In the bar, “How” shows what counts at the moment. A click on it changes it.

**Distance to the target.** If the timber is not to go all the way to the target point but stop before it, click “Distance left before the target point” in the bar before the second point and type it. On one line it is called `stop_short`. It is measured on the way from the first point to the second, with a direction along that direction. This works for copying too. With a typed distance instead of a target point the program refuses it.

Joints follow the timber. Pegs and bolts that connect it with another one go with the place where the two are connected: if you move a post along under the purlin, mortise and peg go with it. A plain bore (`bore`), however, belongs to the timber it begins in and stays with it. If the program sets out the rafters of a roof anew, the screws at the crossings go along too, and new rafters get the same ones: [At every crossing](verbindungen.md#an-jeder-kreuzung). If a joint no longer fits at the new place, a message says so.

## Copying

You can copy in three ways: on by a distance (the usual one), turned about an axis or from point to point. What you type says which is meant. The number at the end is how many; without it you get one copy. Each further copy sits once more by the same amount further on. These lines are for selected timbers. Nothing selected? Then name them first: `copy #1 x 625`<!-- frato: pattern -->.

<!-- frato: drawing kopieren -->
<!-- frato: given balken 0;0;0 x3000 | wählen #1 -->
<!-- frato: table 2 expect 2 elements=6 -->
| Task | Entry |
|---|---|
| one copy, 625 further in X | `copy x 625` |
| four copies, each 300 further back in Y | `copy y -300 4` |
| two copies, each 100 further in the width of the timber | `copy w100 2` |
| in several directions at once, two copies | `copy @1000;0;200 2` |
| from point to point | `copy 0;0;0 0;0;500` |
| turned by 90° about the upright axis through the middle | `copy turn z 90` |
| three copies about the point 0;0;0, at 90°, 180° and 270° | `copy turn z 0;0;0 90 3` |
| turned about the line through two points | `copy turn points 0;5000;0 1000;5000;0 45` |

With the mouse: select timbers, button “copy”, click X, Y or Z on the axes at the bottom left, type the distance and press Enter twice. To turn, click “Turn” first.

Joints between the copied timbers are copied too. A joint with a timber that you do not copy is also made at the copy if something lies there as it does at the original: if you copy a rafter along the purlin, every copy has its birdsmouth. A message counts these joints and also those that are missing, for example because the purlin is too short. The program refuses copies that would lie exactly on the originals, for example the fourth at 90°.

A whole wall, roof or floor is a wall, a roof or a floor with values of its own as a copy, too. If you tip it over by turning, the copy consists of plain timbers.

### Copying to other timbers

Button “transfer”. What sits on one timber, such as cleats, braces or plates with their bolts, comes to the same place on other timbers. Select what is copied, then name the timber on which it sits, and after that the timbers that get the same.

<!-- frato: drawing uebertragen -->
<!-- frato: given balken 0;0;0 1000;0;0 80 200 | balken 5000;1000;0 5000;3000;0 80 200 | balken 0;5000;1000 2000;5000;1000 80 200 | balken 300;80;50 500;80;50 40 60 | wählen #4 -->
<!-- frato: table 2 expect 1 elements=6 expect 2 elements=8 -->
| Task | Entry |
|---|---|
| cleat #4 from beam #1 to #2 and #3 | `transfer selection #1 #2,#3` |
| the same, measured from the end of the beams | `transfer selection #1 #2,#3 end` |

The place counts from the start of the timber at its lower left edge, and the copy is turned as the other timber lies. If the timbers are not equally long, `middle` or `end` says from where it is measured. Joints go along as with copying: the bolt between cleat and beam is also made at the other beam. Joined timbers go as a whole.

<!-- frato: drawing main -->

## Dividing

Button “divide”. The timber is copied at equal steps along a stretch, by the number of parts or by the spacing. The questions: the direction, the whole stretch, the number of parts and “Make the end element?”. Enter takes no for the last one; type `yes` for yes.

```
divide #2 z 1200 4
divide #2 0;0;0 0;0;1200 spacing=400
```

Both times the stretch is 1200 long and goes up: once with direction and measure, once from the first point to the second. With `4` you divide it into four parts of 300 and get three copies, 300, 600 and 900 mm further on. With `spacing=400` you get two copies, 400 and 800 mm further on. A copy by the whole stretch (1200 here) is the end element. You get it with a `yes` at the end: `divide #2 z 1200 4 yes`<!-- frato: pattern -->.

From point to point with the mouse: when it asks for the direction, click the first point right away, then the second. If you press Enter there, the stretch begins at the point you clicked last. Joints work as they do for copying.

## Rotating

Say the axis and the angle in degrees. The axis goes through the middle of the selected timbers if you name no point. Seen from above, a positive angle about Z turns anticlockwise.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| timber 2 by 90° on plan, about its middle | `rotate #2 z 90` |
| about the upright axis through a point | `rotate #2 z 0;0;0 90` |
| about the line through two points | `rotate #2 points 0;0;0 0;0;1000 -90` |
| about a slanting axis through a point | `rotate #2 0;0;0 1;1;0 180` |
| about 0;0;0 until what points to 400;300;0 lies along the X axis | `rotate #2 z 0;0;0 400;300;0 x` |
| about 0;0;0 until what points to 400;300;0 points to 0;900;0 | `rotate #2 z 0;0;0 400;300;0 0;900;0` |

With the mouse: button “rotate”, click the axis on the axes at the bottom left or in the list, type the angle and press Enter. Or click an edge in the model: it lights up under the pointer, and one click takes it as the axis, with its direction and its place. Of a round timber it is the axis through its middle. An upright edge turns anticlockwise as seen from above, with a minus the other way. For a level or sloping edge it counts whether it goes furthest along X, Y or Z: look from the end that is further on in that direction, and it turns anticlockwise. Even before the click the model shows in pale how everything would lie after 90° about the edge. If you click two corners instead, everything turns about the line through both. The letters L, W and H take the length, width or height of the timber as the axis.

At the question for the angle 90° is ready, and Enter takes it. Each `O` turns by another 90°, and the model shows in pale colours how everything will lie.

Where the question is “Angle, or from point”, you can click two points instead of typing the number, first “from point”, then “to point”. The strip says so with “or: from … to …”, and a click on that leads there. After the first point the timber turns with the pointer in pale colours, and the angle stands beside it.

**Lining up an edge:** you need not know the angle. After the axis, click a corner to turn about, and at the question for the angle a second point on the edge. Then say where the edge is to go: with a third point that it is to point to, or with the letter X, Y or Z or a click on the axes, so that it lies along that axis. Laid along an axis it goes the shorter way, so never by more than 90°. Only what is seen along the axis of the turn counts: with Z it does not matter how high the points are. Copying with “Turning” works in the same way.

## Aligning: flush or against

Button “align”. Select the timbers, say the side and click the part they go by. Every timber goes by itself until its side lies flush with the same side of that part. Instead of the part you can click a point.

<!-- frato: drawing ausrichten -->
<!-- frato: given balken 0;0;0 x5000 120x200 | balken 0;1000;500 x3000 80x100 | balken 0;2000;800 x3000 80x100 | wählen #2,#3 -->
<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| top sides to the height of the top of beam 1 | `align top with=#1` |
| lay them on beam 1 | `align top with=#1 place=against` |
| against beam 1 from behind, with 20 clearance | `align back with=#1 place=against distance=20` |
| centred on beam 1 across its width | `align middle_y with=#1` |
| undersides to a height of 2500 | `align bottom at=0;0;2500` |

<!-- frato: drawing main -->

Left is −X, right +X, front −Y and back +Y. What is measured is the finished timber with its cuts and tenons; of a slanting one the outermost corner counts. The distance goes outwards, with minus inwards. Joined timbers go together, and so does a wall of which all parts are selected.

## Changing the length

Click the timber near the end that is to change. Then button “length” and type the change: `length 500`<!-- frato: pattern -->. If you have clicked nothing, the program asks for the end. Then one click on the timber near this end is enough. If several timbers are selected, each changes at its own end, the one nearest to the click. The bar names the end; a click on it asks for it again. `length` moves the end you clicked; the length in the properties holds it and moves the other one.

In one line you can also name the end: `length elements end change`<!-- frato: pattern -->. The end is `start` or `end`, the way the timber was drawn. A positive number makes it longer, a negative one shorter. With 0 nothing changes: the program says so and makes no step to undo. The joints follow.

```
length #2 end 500
length #2 end -200
```

Instead of the change you can name the point the end is to reach. Each timber then gets as long as it has to be for itself, with a straight end level with the point:

```
length #2,#4 start to=0;0;0
```

That way posts of different lengths all reach down to the ground.

Or you name the new length. It means the finished part, with its tenons and without what cuts take away. If a timber stops at a joint at this end, the program names the joint and changes nothing. Several timbers all get the same length in one step, even if they were different before:

```
length #2,#4 end length=2600
```

If a timber is drawn longer than it can be seen to be after its cuts, `visible=yes` makes both the same, see “Cutting off” further below.

## Up to a face

Choose the beams, then the “toface” button, and click the flat face in the model where they are to end, for example the underside of a rafter or a panel. Each beam gets as long or as short as it has to be, at the end that is nearer to the face, and is cut along the face. The face counts beyond its edge too.

On one line, give the direction square to the face and a point on it instead of the face. Here it falls by 1 in 2:

```
toface #2,#4 0;1;2 0;0;2700
```

The new cut replaces the end cuts that were at this end, and the program names them. So you can change to another face as well. The cut is an end cut: it stays at the end of the beam but does not follow the face when that moves later. If a beam is to follow another one, take “trim”. If a joint holds a beam at this end, or the face runs almost along it, the program names it and changes nothing.

## Changing the section

Button “resize”. Command `resize elements width height`<!-- frato: pattern -->. Round timbers have `diameter` instead of width and height, panels have `thickness`. What you do not give stays.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| beams 1 to 4 to 14 × 14 | `resize #1-4 140x140` |
| beam 40 higher, the top stays | `resize #5 height=240 keep=top` |
| round timber to 18 cm | `resize #11 diameter=180` |
| panel to 22 mm | `resize #12 thickness=22` |
| panel to 22 mm, the top stays | `resize #12 thickness=22 keep=top` |

If you say nothing else, the axis stays where it is and the timber grows evenly on all sides. A panel grows only to one side: away from the face you drew it on. So with `thickness=22`<!-- frato: pattern --> 18 at height 0 becomes 0 to 22. If the other face is to stay, take `keep=top`<!-- frato: pattern --> for a panel lying flat; then it reaches from −4 to 18. With `keep` you hold a side (`top`, `bottom`, `left`, `right`) or an edge (`top_left`, `top_right`, `bottom_left`, `bottom_right`). Left and right are as seen from the start of the timber. You can also give a point (`at=0;0;500`): then the side that faces it stays.

The joints stay and are worked out anew. A strut that ends at the post gets shorter when the post gets thicker. The peg in its tenon goes along. The messages say which timbers have another length now, which joint no longer fits (such as a tenon wider than the timber) and which timbers only lay against it and so have not gone along.

The same goes through the attributes: `attributes #1-4 section=140x140`<!-- frato: pattern -->, for round timber `section=d180`, for panels `section=22`.

## Tipping timbers and turning them over

Button “tip” or Shift+O turns every selected timber about its own length axis where it lies, from edge to flat. The model shows in pale colours how it will lie, and Enter does it.

- **Another 90°:** key `O` or a click on the turning arrow in the command line. After three times everything lies as before, after four Enter tips by 90° again.
- **Another angle:** type it and press Enter twice.
- **Over an edge:** click a point. The timber then turns about the line that runs lengthwise through this point. Several timbers all turn together about this one line.
- **What stays:** at the question “About” there are the buttons “Own axis”, “Bottom stays” and “Top stays”. With these each timber turns by itself. Enter takes the own axis if you choose nothing else.

`turn over` turns by 180°, the top comes to the bottom. **New since 0.7.0:** without an angle `turn over` used to turn by 90°, which is called `tip` now. The word `roll` goes on working.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| lay beams 1 to 4 flat, the axis stays | `tip #1-4` |
| the same, the underside keeps its height | `tip #1-4 keep=bottom` |
| tip a beam over the edge through a point | `tip #1 0;0;0` |
| a beam by 45° | `tip #1 45` |
| turn a beam over, top to bottom | `turn over #1` |

With `rotate`, on the other hand, all selected timbers always turn together about one common axis that you choose. A post has neither underside nor top and always turns about its axis. The joints stay in their place and are worked out anew: the tenon from below is in the underside again afterwards. Bores, notches and cuts that only this one timber has turn with it.

## Converting: beam, panel, bore

Command `convert`: a squared timber becomes a panel (`panel`), a rectangular panel without openings a beam (`beam`), and a round timber a bore (`bore`). The wood stays where it is and keeps its number, name and material. That puts a wide board into the list of panels, or lets you join a panel like a beam.

```
convert #12 beam
convert #12 panel
```

Cuts, notches, bores and fasteners stay in the wood. Tenons, laps, end cuts and other joints that only a beam can have go; the messages name them.

A round timber bores all parts that its axis runs through, as deep as it is in them, and is gone after that. If it is like a dowel, with each end in another part, each of them gets a bore of its own.

## Stretching: longer, wider, higher

Stretching changes the selected timbers in their length, width or height, each by itself. Length is the usual one: `stretch`, then the measure. Minus makes it shorter. With an equals sign in front it is the new measure.

<!-- frato: drawing strecken -->
<!-- frato: given balken 0;0;0 x3000 80x200 | platte 0;1000;0 2000 1000 18 | wählen #1 -->
<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| 500 longer, at the end | `stretch 500` |
| 250 longer, with the letter | `stretch l 250` |
| to a length of 2400 | `stretch =2400` |
| 100 shorter at the start | `stretch -100 start` |
| 20 wider, the same on both sides | `stretch w 20` or `stretch width 20` |
| to a height of 240, the bottom stays | `stretch height =240 bottom` |
| panel 2 narrower by 250 and to a thickness of 22 | `stretch #2 width -250` and `stretch #2 thickness=22` |
| as long as up to a point | `stretch l 5000;700;0` |

The letters `l`, `w` and `h` mean length, width and height of the timber, like the whole words.

**Up to a point:** choose “Length”, “Width” or “Height” first. A click before that moves a side. Then, at the question “By”, click a point or type it. The end nearer to the point goes as far as the point, seen along the timber, and the other one stays. With width and height the nearer side goes there in the same way. If several timbers are selected, each reaches as far as this point by itself.

With the mouse: click the timber near the end that is to move, then button “stretch”, type the measure and press Enter twice. For width, height or thickness click it in the list first.

If you say nothing, the end nearest to the last click moves on every timber. If the click was on none of the selected timbers, the program asks for the end. If you have clicked nothing, it is the far one. For width and height the axis stays where it is. A panel gets thicker away from the face it was drawn on; `stretch #2 thickness =22 top`<!-- frato: pattern --> holds its top instead. With `top`, `bottom`, `left` or `right` you hold a side. On a panel with steps or slopes, whatever lies beyond its middle moves along. The joints follow. If you have selected a whole wall, roof or floor, change its own values or take the side.

<!-- frato: drawing main -->

### Moving one side

This makes a hall wider without connecting anything anew: one side moves, the other stays, and what lies between gets longer. As soon as you name a direction, the side is meant.

Select the timbers that are to move, such as the posts and the eaves purlin of the right side. What only hangs on them (struts, rafters) goes along by itself. The tie beam that reaches from the moved to the fixed side gets longer. If it goes up or down, free-standing posts get longer or shorter and their feet stay. If all rafters that lie on a middle purlin go along with their eaves purlin, the middle purlin goes too. Its posts stand on a beam that goes along, or get longer at the top.

<!-- frato: pattern table 2 -->
| Task | Entry |
|---|---|
| the selected timbers 500 to the right, the rest follows | `stretch x 500` |
| post 4 and purlin 22 to the right by 500 | `stretch #4,#22 x 500` |
| everything from X = 5000 on to the right by 500 | `stretch box 5000;0;0 20000;0;0 x 500` |
| 300 higher: select tie beams and eaves purlins | `stretch z 300` |

A roof with an outline of its own that lies only partly in the box stays. The message then names the finished line that brings it along: `roofdata … outline=…`<!-- frato: pattern --> with the new corners. A click on it is enough.

With the mouse: select timbers, button “stretch”, click X, Y or Z on the axes at the bottom left and type the distance.

If the side is to go along the length, width or height of a timber, say the word as well: `stretch side h 200`<!-- frato: pattern --> moves the side by 200, `stretch h 200`<!-- frato: pattern --> makes each timber 200 higher.

A small example: two posts under a beam. The right post moves 500 to the right, and the beam gets 500 longer.

<!-- frato: new -->

```
beam 0;0;0 @0;0;2500 100x100 name=Post
beam 5900;0;0 @0;0;2500 100x100 name=Post
beam 0;0;2500 x6000 100x200 name="Cross beam"
tenon #1 #3
tenon #2 #3
stretch #2 x 500
```

Instead of the timbers you can give a box between two corners (`box`). Everything in it moves, and timbers with one end in it get longer. If both corners are equally far along in one direction, as in Y and Z above, the box has no limit there.

**On a roof** the ridge moves along if only one side moves. A roof with equal sides keeps them equal: with 500 more width the ridge goes 250 to the side. You say with `keep` what is to stay:

| Entry | What happens |
|---|---|
| `keep=pitch` (default) | Both rafters keep their pitch and get longer. The ridge gets higher, at 45° by 250. |
| `keep=height` | The ridge stays at its height. Both sides get flatter. |
| `keep=ridge` | The ridge stays where it is. Only the side that moves gets flatter; after that the roof has two different pitches. |

The message gives the measures and the new pitch. The birdsmouths stay as deep as they were. If middle purlins and their posts go along, the message names them. Ridge purlin, posts below it, collar ties and battens go along: the ridge post moves along the tie beam and gets longer at the top. If a ridge purlin lies under the rafters, the height is that of the purlin.

What cannot follow stays as it was, and a message names it with the reason. One example is a strut from the ridge post to the rafter. Put it in again by hand. Walls, roofs and floors go along as a whole or not at all. You change their measures on them.

**Rows.** If only the last few of twelve loose rafters move, one bay ends up wider than the others. The program notices that in rows of five or more equal timbers. The message names the two rafters, the new and the old spacing and the finished line that divides the bay again, for example `divide #24 0;0;0 940;0;0 2`<!-- frato: pattern --> for the [carport](carport.md#länger-machen). The new timber gets birdsmouths and bolts as with copying. The program sets out the rafters of a roof anew by itself.

## Mirroring

Button “mirror”, then the direction and the distance. The distance is the clear one between original and mirror image. With 0 they touch, with minus the image lies on the other side. Instead of the distance you can click a point: the mirror plane then goes through it. The preview at the last question shows whether the originals stay. Use the button in the result to change that immediately after mirroring.

<!-- frato: drawing spiegeln -->
<!-- frato: given balken 0;0;0 x3000 80x200 | wählen #1 -->
<!-- frato: table 2 expect 1 elements=2 -->
| Task | Entry |
|---|---|
| mirror image in X, 500 clear between | `mirror x 500` |
| in the width of the timber, the two touch | `mirror w0` |
| in the plane through a point | `mirror y 0;1000;0` |
| the same, but without the original | `mirror y 0;1000;0 no` |

<!-- frato: drawing main -->

You can also name the plane by a point and the direction square to it: `mirror elements point normal`<!-- frato: pattern -->. Then give `copy=yes` if the original is to stay. In the bar you press Enter for this when it asks for the direction.

Joints between the mirrored timbers are mirrored with their values. A joint with a timber that you do not mirror is made with whatever lies there as it does at the original. If nothing lies there, a message says so.

For an example see the truss above.

## Cutting through, welding, cutting off

**Cutting through** (button “cutthrough”) makes two pieces of a beam or a panel at a plane, across or along. Give a point on the plane and the direction square to it. With `gap=50` a slice 50 mm thick is cut out. If the plane is at a slant to the beam, both pieces get a plane cut. Joints go to the piece they sit on. If one works on both pieces, such as a bevel along the timber or a notch for two timbers, both keep their cut. If you cut in the middle of a mortise or close beside it, the joint belongs to both pieces: if you move the rail, the mortise goes along, even from one piece to the other. The messages say where the joints go. If one cannot be divided, a message names it and the piece that lacks the cut. A bore that changes is named, too. What was cut off already does not come back: if nothing of the timber is left on one side of the plane, you get no piece there. If nothing at all would change, the program refuses.

<!-- frato: new -->
```
beam 0;0;0 x3000 120x200
cutthrough #1 1500;0;0 x gap=50
```

A beam 3000 mm long, cut at the plane X = 1500 with a gap of 50 mm, becomes two pieces of 1475 mm each. They are two timbers now, each with its own number; the message names both. If only one side is to be left, use “cutoff”.

**Cutting along the timber** works with the same command; the direction then points across the timber:

<!-- frato: new -->
```
beam 0;0;0 x4000 100x200
cutthrough #1 0;40;0 y gap=4
```

A beam 100x200 becomes two timbers of 38x200 and 58x200, both 4000 mm long; the saw takes 4 mm. If the plane runs at a slant through the section or the timber gets narrower towards its end, each piece gets the smallest section it fits into, and a plane cut along its length. So the lists show the measures that you saw.

Bores, recesses and cuts go to the piece they sit in, or to both. A joint stays one if it takes exactly the same from the piece as it did from the whole timber, such as a mortise. Otherwise it is dissolved, and the pieces keep their cuts as their own. The messages say so.

You cut a **panel** through the same way, in any direction and also through an opening. If it falls into more than two parts, each becomes a panel of its own. With the direction square to the face, one thick panel becomes two thinner ones.

<!-- frato: new -->
```
panel 0;0;0 2000 1000 20
cutthrough #1 500;0;0 x
cutthrough #1 0;0;8 z
```

Round timbers and bodies from other programs cannot be cut along: copy them and take one side off each with “cutoff”. If a recess went right through one of the pieces so that it fell apart, the program refuses. Cut the timber across there first. A bore whose axis lies exactly in the cut cannot be divided either: move the cut or the bore.

**Cutting into parts** (button “cutup”) cuts timbers into several parts at once. `parts` is the number of equal parts, `spacing` the length of one part; the rest is left at the end. Without anything else each beam is cut along its own axis:

<!-- frato: new -->
```
beam 0;0;0 x6000 120x200
cutup #1 parts=3 kind=half_lap length=400
```

This makes three beams out of one of 6000 mm, spliced with half laps. `kind` says what sits at every division: `cut` = a plain cut (default, with `gap` as a gap between the parts if you like), `half_lap`, `scarf`, `hooked` = a hooked lap. `length` is the length of the splice, twice the height if left out, `clearance` the room in front of its ends. Each splice is a joint of its own and can be changed with “change”.

With `gap` you allow for the saw blade. Every part gets as long as you ask for, and the gaps are taken from the rest: 6000 mm with `spacing=2500 gap=5` give 2500, 2500 and 990.

With two points `from` and `to` you cut several timbers at the same places, square to the stretch between the points. With `ends=yes` both ends of the stretch are cut as well, there always without a splice:

<!-- frato: new -->
```
beam 0;0;0 x6000 120x200
beam 0;800;0 x6000 120x200
cutup #1,#2 parts=2 from=1000;0;0 to=5000;0;0 ends=yes
```

Joints go to the parts they sit on, as with cutting through. All cuts together are one step to undo. If a splice does not fit because the parts are too short for it, everything stays as it was.

**Welding** (button “weld”) joins beams of the same section that lie end to end in one line into one beam. The program refuses anything else and gives the reason. Joints at the places that move inside are dropped, and a message names them. A cut along only one of the beams ends where this beam ended. For that it becomes a recess. A bore along the timber stays as long as it was. If another joint now takes wood away in the neighbour as well, such as a slanting bore, a message says so. If one of the beams has a colour of its own, the new one keeps it. If the colours differ, that of the front one stays, and a message says so.

<!-- frato: new -->
```
beam 0;0;0 x2000 120x200
beam 2000;0;0 x1000 120x200
weld #1,#2
```

**Cutting off** (button “cutoff”) cuts each timber off at a plane. You give a point on the plane, the normal and a point on the side that stays. The cut remains a joint and follows the timber. Other cuts (end cut, notching, trimming) are in [Joints](verbindungen.md). Their buttons are here in the group “Cut”. “trim” is also on the tab “Connect” with the joints.

<!-- frato: drawing main -->
```
cutoff #1 1000;0;0 x 0;0;0
```

A timber that is cut off stays drawn as long as it was: if you take the cut away again, it is long again. The message says so, for example “stays drawn 8000.0 long”, and in the properties the drawn length stands small below the length. Beside it you then see “to visible length”. A click on it puts both drawn ends where the timber ends. The timber looks exactly the same afterwards. Cuts that cut nothing any more go, and a message names them. In one line, `visible=yes` does it:

<!-- frato: new -->
```
beam 0;0;0 x8000 80x180
cutoff #1 6700;0;0 x 0;0;0
length #1 visible=yes
```

The beam is drawn 6700 long then, and the cut is gone. If a joint is counted from the drawn end and still takes wood there, such as a slanting end cut, the program changes nothing and names it. The same holds if another timber would lose a cut, such as a half lap beyond the cut. If a bore still cuts into the wood at the new end, the timber stays drawn as far as the edge of the bore, and a message says so.

## Selecting

Most commands work on the selection. Selected timbers have a blue outline in the view. The status line counts them; the properties show what they have in common.

- With the mouse: see [First steps](erste-schritte.md).
- Button “select”, command `select elements`<!-- frato: pattern -->. With `mode=add` you add, with `mode=remove` you take out, with `mode=all` you select everything, with `mode=none` nothing. `mode=last` brings back the selection before, even if nothing was selected in between, and the next time the other one again (key 9 or Shift+Esc). `name=purlin` selects what is called so: a part of the name is enough, in capitals or not, and the message says how many there are. `storey=Ground` selects what belongs to this storey.
- Button “alike”, command `alike`: adds all timbers to the selection that are like the selected ones. If you say nothing else, alike means kind, material, section and length. You can also select by colour, name, group, subgroup, comment, storey, part number or the same cuts (“Equal part”), by width, height or length alone, by the same kinds of joints, by the assembly or by touching the selected ones. With `field=` and the key of an [own field](listen.md) you add what has the same value there.
- When typing: `#12`, `#1,#4`, `#1-4`, `all`, `selection`.

<!-- frato: drawing main -->
```
select #1,#2
alike by=kind,material
alike by=width,joints
select mode=none
select mode=last
select mode=none
```

**Select by attribute.** Choose yellow timbers on the ground floor (EG), 60 or 160 mm wide, plus the IPE 200 steel beams on the first floor (1. OG). Of the timbers keep only those 160 mm high:

1. In “View” scroll down to the “Select” group and click **by attribute** there. Choose “Kind” on the left and tick “Timber” on the right. Then choose “Colour” → “Yellow”, “Width” → “60 mm” and “160 mm”, “Storey” → “EG”. Either width counts. The number beside a value tells you how many visible parts fit it with the other attributes of this round held fixed.
2. **Next round** (Tab): leave “Add” on. Choose “Kind” → “Steel”, “Section” → “IPE 200”, “Storey” → “1. OG”.
3. Tab again, then **Only these**. Choose “Kind” → “Timber” and “Height” → “160 mm”. Without “Timber” the height would apply to **all kinds**. “Take out” removes the matches instead.
4. Check the striped parts and the total. **Apply** (Enter) sets the whole selection at once. In an empty round Shift+Tab goes back to the previous round.

Typing a command takes you to the command line. From there F6 returns to the open panel. Switching to a sheet also keeps the rounds. While the preview is visible, commands will not silently use the previous selection. Apply, close the panel or name the parts with #.

By keyboard: Ctrl+Space, search for “by attribute”, Enter. Move with ↑ and ↓, go right to the values, left to the attributes and left again to the operation. Space toggles a tick. Search only hides rows. For a range fill in “From” and “To”; clear both to remove it. Right or Space edits a field, Tab goes to the next one, Enter accepts. Esc discards the edit, backs out of the values and finally closes without applying.

The same on the command line:

<!-- frato: drawing auswahl given beam 0;0;0 x3000 60 160 colour=yellow | beam 0;300;0 x3000 160 160 colour=yellow | beam 0;600;0 x3000 60 120 colour=yellow | steelbeam 0;900;0 x3000 "IPE 200" | select #1-3 | storey EG | select #4 | storey "1. OG" -->
```
select filter="kind=timber; colour=yellow; width=60,160; storey=EG"
select filter="kind=steel; profile=IPE 200; storey=1. OG" mode=add
select filter="kind=timber; height=160" mode=narrow
```

A comma separates alternatives. Conditions separated by semicolons must all hold. Without a kind in the last line, narrowing applies to **all kinds**: the steel beam is 200 mm high and would drop out. Use `mode=remove` to take matches out of the selection. Without a mode you replace the selection.

The filter searches visible parts. Joined parts come along even when hidden. Names here must match in full. Put single quotes around a name or measure containing a comma: `width='60,5'`. Give a range with two dots: `width=6cm..160mm`. An empty value such as `group=''` finds parts without a group.

You call whole walls, windows, doors, roofs, floors and stairs by their name. That works in every command that takes timbers:

<!-- frato: drawing namen given wand 0;0 6000;0 | fenster 1 1500 | wand 0;5000 6000;5000 -->
```
select Window 1
select Wall 2, Window 1, #1
copy Window 1 x 2000
delete Wall 2
```

The name in the list “Constructions” counts (“Wall 1 / 2” for an element of the wall), also one that you gave yourself, and always the word with the number, English or German. Type the beginning, for example “select win”, and Tab completes the rest. You separate several with commas and write single timbers behind them with `#`. “Wall 2” means the timbers and panels of the wall. Its windows still go along when you copy it.

<!-- frato: drawing main -->

Joined timbers and assemblies are selected together, see [Assemblies and views](baugruppen-ansichten.md).

## Hiding and showing

In the area “View”, group “Show and hide”:

| Button | Effect |
|---|---|
| “hide” | hides the selected timbers |
| “isolate” | shows only the selected timbers and hides everything else |
| “reveal” | shows everything again |
| “previous” | goes back to what could be seen before the last hiding or showing |
| “next” | goes forward again after “previous” |

The program remembers the last ten states. The status line counts hidden timbers as well. If everything is hidden, it says so and names the way back.

Hiding belongs to the view, and Ctrl+Z does not take it back. When you save, what is hidden goes into the file, and it is hidden again when you open it. But hiding alone does not count as a change: the program does not ask about it when you close. If it is to stay, save with Ctrl+S. You keep several views side by side under a name (see [Assemblies and views](baugruppen-ansichten.md)).

**By value.** The tab “Views” of the lists (F4) also counts how many timbers there are of each kind, in each storey, in each group, with each name or of each material. You choose which of these in the row above; “Saved” leads back to the saved views. A click on the eye hides all timbers of this row or shows them again. A click on the row selects them, a double click shows only them. Timbers without a value stand at the end under “without”.

One single command does this in the command line, too:

<!-- frato: table 1 pattern=4 -->
| Entry | Effect |
|---|---|
| `show mode=all` | shows everything again |
| `show isolate #3` | shows only timber 3 |
| `show #3` | hides timber 3 |
| `show storey=Ground` | shows only this storey, see [Walls and roofs](waende.md) |
| `show hide by=kind value=beam` | hides all beams; the same with `storey`, `group`, `name`, `material` and `assembly` |
| `show again by=kind value=beam` | shows them again and leaves the rest as it is |
| `show by=kind value=beam` | shows only them |
| `show back`, `show forward` | goes back and forward again |

## Changing properties

At the top of the properties are the active point, name, length, width, height, material and colour. The **length** is that of the finished timber, with tenons and without what cuts take away. The lists and the part sheet show the same one. Small below it is the length you drew: “(drawn 2000)”. If that is longer, cuts have shortened the timber; “to visible length” beside it makes both the same.

You can change length, width and height there. The active point stays where it is: if you clicked the timber at the end, the start moves. If the point lies in the middle, both sides move. `length` moves the end you clicked; the length in the properties holds it and moves the other one. If several timbers are selected, each holds its own face on the same side: if you click a beam at the top and make them all higher, all top edges stay where they are.

- **Length:** write the new length into the field and press Enter. Beside it stands which end moves. If you want the other, choose start or end. That counts until you next click a timber. If the timber stops at a joint there, for example at the ridge, the joint sets the length. The program then says so and changes nothing.
- **Width × height:** each measure has its field. You can also write both into the first one, such as `80x240`. The small picture beside it shows what stays in place: the active point, the axis, a side or an edge. A click on it changes it. Round timbers have the diameter here, panels width and thickness.

Tab takes you to the next field. The old value is marked there, and you simply type the new one over it. The program makes no timbers over 100 m long or over 5 m wide or high. Panels can be up to 100 m wide.

Without an active point the answers you chose last count, also after the next start. If several timbers are selected, the new value counts for all, and `undo` takes it back in one step. If they have different values, the field says “different”.

Select one or more timbers. The properties also have group, subgroup, storey, comment, “Auxiliary, not made” and “Bought part”. Write into the field and confirm. To the left of the field stand values that other timbers of the drawing already have, the most frequent first; a click takes one of them. This also goes for the name and for your own fields. The command does the same:

```
attributes #1 name=Sill group=Truss1 material=C24 comment=Trial
attributes #1,#2 auxiliary=yes
attributes #1 bought=yes
attributes #1 length=2500 width=100 height=180
```

Auxiliary timbers appear in no list, in no numbering and only with `auxiliary=yes` in an IFC file.

**Bought parts** come finished. They appear in the hardware list with their name, size and element number, not in the timber list. Frames and panes still belonging to a window are covered by the window list instead. The material summary gives the face area and volume of timber wall infill separately by material, outside the total. Bought parts still appear on plans, in the weight and in IFC files. You can mark one or more parts like this and take the mark away again: `bought=no` turns a bought part into a timber that goes into the lists. An auxiliary timber stays hidden from them. This helps with windows from an IFC file that an older version has read. If you build a frame yourself, take the tick away. Then it stays your timber in the IFC file, too.

**Colour.** The field “Colour” shows the colour of the timber. A click opens 14 usual colours and below them the free choice. When you type, it takes a name or a number such as `#a0522d`:

```
attributes #1 colour=red
attributes #1 colour=none
```

Without a colour of its own a timber gets the colour of its name from the [list of names](listen.md#namen-mit-einstellungen), else that of its material. You see the colours in the wireframes and in “Bodies in colour”, see [Display](baugruppen-ansichten.md#darstellung). With “Bodies with material” the wood stays as it is. The colour of a stud also stays when you change the wall. `alike #1 by=colour`<!-- frato: run --> selects all timbers that have the same colour in “Bodies in colour”, whether it comes from the timber itself, from its name or from its material. The colour goes into the IFC file, but not into the STEP file yet.

**Taking over from another timber.** Select the timbers, type `inherit` and click the timber that has everything already. Name, group, subgroup, material and colour go along as far as it has them; what it does not have stays with the others as it was. With `by` you say exactly what goes along, for example also comment, section, own fields or oversize. Then what is empty there becomes empty, too:

```
inherit #1 #2
inherit #1 #2 by=material,section
```

What you need again and again you can keep as a preset, see [wiederverwenden.md](wiederverwenden.md).

## Deleting

Button “delete”, key Del, command `delete elements`<!-- frato: pattern -->. Joints that need the timbers go too. Ctrl+Z brings everything back.

```
delete #13
```

## Aids

Aids are lines, points, rectangles and building grids that you can snap to. They are in no list and in no file for other programs. The buttons are in the group “Aids”. The tab “Aids” in the lists shows them with their number.

<!-- frato: pattern -->
| Button | Command | Effect |
|---|---|---|
| “aidline” | `aidline from to` | line through two points. Endless with `endless=yes` |
| “aidpoint” | `aidpoint 500;500;0` | a point |
| “aidrect” | `aidrect corner next-corner width` | rectangle: one corner, the next corner along the first side, the width across it |
| “buildinggrid” | `buildinggrid x-distances y-distances` | axes A, B, C … across X and 1, 2, 3 … across Y |
| “axisbeam” | `axisbeam aid width height` | makes timbers from the aid with this number |
| “dimension” | `dimension point point … through=point` | dimension between two or more points that stays, see below |
| “aidremove” | `aidremove 3` | deletes the aid with this number |
| “clearaids” | `clearaids` | deletes all aids, not the dimensions |

```
aidline 0;0;0 5000;0;0
aidpoint 500;500;0
aidrect 0;0;0 3000;0;0 2000
aidremove 1
```

For the building grid you separate the distances with semicolons. `3*4500` means three times 4500. The grid begins at `origin` (default: the origin of the drawing). The axes go 1000 mm beyond the outer ones (`overhang`).

```
buildinggrid 3*4500 3*6000
buildinggrid "6000; 2*4500" 3*5000 origin=0;0;0
```

The first example makes axes A to D at a spacing of 4500 and 1 to 4 at a spacing of 6000. With `clearaids` you delete all aids again:

```
clearaids
```

### Timbers from aids

`axisbeam` makes timbers where an aid lies: one on a line, four on the sides of a rectangle. The line runs in the middle of the section. With `line=top` it runs in the middle of the upper side, with `line=bottom` in the middle of the lower side. `delete_aid=yes` deletes the aid afterwards. You can also click the aid in the model instead of typing its number.

For a building grid you say with `axes` which axes become timbers. `A-C` means A to C. The timber reaches from the first axis across it to the last, without the overhang of the drawn axes.

```
aidline 0;0;0 5000;0;0
axisbeam 1 80 200 line=top
buildinggrid 2*4500 6000
axisbeam 2 120 240 axes="A-C 1"
clearaids
```

Timbers that cross or meet at a corner go through each other until you join them ([Joints](verbindungen.md)).

**Dimensions that stay:** button “dimension”. Click the points, press Enter and then click the place that the line of the dimension goes through. When you type, `through` says the place. More than two points make a chain, their order does not matter.

```
dimension 0;0;0 2000;0;0 5000;0;0 through=0;-800;0
dimension 0;0;0 5000;0;2500 through=0;-1200;0 along=x
dimension 0;0;0 2000;0;0 5000;0;0 through=0;-1600;0 show=both
```

- `along` says in which direction is measured: `x`, `y` or `z`. Without it, from the first to the last point.
- `show` says what is written: each distance (default), the `running` sum from the first point on, or `both`.

A point at a corner or end of a timber or steel member follows it, even when you shorten or lengthen it. If the point also lies on a grid line, a message tells you which part it follows. Otherwise a point on a grid line stays put, even with a sheet underneath.

Away from the grid a sheet corner follows the sheet. A point in the middle of a face or edge follows a move or turn but stays put when you cut the part anew. If only the section changes, the point keeps its distance from the nearer side or stays in the middle. If a joint takes away that side at the measured point, the point stays put. A point in a hole or beside the timber is free.

The program allows 1 mm when finding the part but measures to the exact point you gave. If you hide a part, the dimension disappears with it.

When you split or merge timbers the measured points stay in place. The same applies when you delete a part or lay out the members or sheets of a wall, floor or roof anew. Where possible the points attach to a visible part there. A message tells you about it. The dimension goes only if every point belonged to a deleted part. For example, a chain of 7000 and 4000 between two free points stays when you delete the middle post.

To delete a dimension, click it and press Del. For a quick measurement that does not stay, use `measure` (Alt+M).

Plans that you lay under the model from DXF files are also in the list “Aids”, with a switch for each layer. Their buttons are on the tab “Exchange” (see [Exchange](austausch.md)).
