# Exchange with other programs

The buttons are on the tab “Exchange”, in the groups “Read in”, “Plan under the model” and “Write out”. All commands write or read a file. You give the path in the file dialog or type it. A path with spaces goes in quotation marks.

| Format | Write | Read |
|---|---|---|
| STEP | `step` | `readstep` |
| IFC | `ifc` | `import` |
| BTLx | `btlx` | `readbtlx` |
| 3D model (GLB, STL) | `glb` | no |
| DXF | only sheets and plans, for example with `printplan` | `dxf` (as a plan under the model) |
| cadwork files | no | `cadwork` (`.3d`, `.3dc`, `.2d`) |

The drawing itself you save as `.frato` (see [erste-schritte.md](erste-schritte.md)). With Ctrl+O or by dragging it onto the window you can also open a plan or a cadwork file. That then becomes a new drawing. The commands in the table, on the other hand, put everything into the drawing that is open.

## Only some of the drawing

`step`, `ifc` and `glb` write the whole drawing, also what is hidden at the moment. This is how you hand over only some of it, one truss for the metalworker for example. Select it, then:

<!-- frato: given @binder4 | wählen mode=all -->
```
step selected.step parts=selected
ifc visible.ifc parts=visible
```

`parts=visible` takes what is not hidden. With `storey=` and `view=` you take one storey or a [saved view](baugruppen-ansichten.md), as with the [lists](listen.md). A bolt goes along as soon as one of its timbers does.

## Writing STEP

```
step truss.step
```

Writes all timbers, cut as they are, to a STEP file. The sizes come from the solid, not from what the screen shows. Envelopes of walls and roofs, openings and auxiliary solids are left out, as in the lists; the messages say how many. With `auxiliary=yes` the program writes them too. It is the same with IFC.

In the file the drawing is an assembly, and each timber in it is a part with its name. If you have numbered with `number` before, it also carries its part number. Equal timbers are one part that is built in several times.

Bolts, screws, dowels, threaded rods and steel plates come along, each piece as a body of its own with its name: `Bolt M16 x 130`<!-- frato: pattern -->, “Nut M16”, “Washer 56 x 5”. Threads are not included, and screws have blunt ends. The holes in a steel plate are as wide as the pin, without play: tell your metalworker how much you need. If you only want the timbers, add `hardware=no`.

If the other program does not need the bores or makes them itself, leave them out. Then all round holes in the timbers are missing, also those for bolts and their washers, and the slotted holes of fasteners. Cuts and slots for plates stay, and the messages say how many holes there are:

```
step without-holes.step bores=no hardware=no
```

## Reading STEP

This brings parts into the drawing that somebody else has drawn: the post base from the locksmith, a connector from its maker, a steel stair.

```
readstep truss.step
```

Every solid of the file becomes a “Body” with its exact shape and its name. If a part is in the file several times, it stands at each of these places. Several parts together are an assembly with the name of the file. With `at` you say where the origin of the file is to lie:

```
readstep truss.step at=0;8000;0
```

Bodies can be moved, cut and joined, but not made longer. STEP knows no beams, cuts and bores: timbers come as bodies too. For timbers IFC is the better way. The program does not read material and colour. Set them with the attributes, or the weight will be wrong, and tick “Bought part” for parts that you buy, so that they are not in the timber list.

What cannot be read is missing. The message says how many bodies that is, and the tab “Messages” (F7) gives the reasons.

## Writing IFC

```
ifc truss.ifc
```

Writes all timbers with name, material, colour, numbers and attributes as an IFC4 file. A timber without a colour of its own has that of its material in it. Quantities are in it too: lengths in mm, areas in m², volumes in m³ and weights. The length is that of the finished timber, as in the part list. The timbers of a stair belong to a stair in it, with its flights, the landing and the railings. Walls and floors are in it as single timbers. If you have [named the storeys](waende.md), each storey is in the file with its height, and everything in its storey. Without names they are called “Storey 1”, “Storey 2” and so on, counted from below by the height on which the walls stand.

Your assemblies are in it as assemblies, with name, number and comment, also one inside the other. If a whole timber-framed wall is in the assembly, the wall goes into it. In IFC a timber belongs to one thing only. That is why a single timber of a timber-framed wall or a stair stays with that one, even if it is in your assembly. An assembly over several storeys is not in the file, or all its timbers would be in one storey. A message names both. If you read the file again, the assemblies are back.

Bolts, screws, dowels and steel plates are in it as fasteners, with diameter and length, not as timbers. A bolt is one piece with nut and washers. The file also says which timbers it connects. With `hardware=no` they are left out. What a [sheet is fastened with](waende.md) and with how many stands as text at the sheet.

## Reading IFC

1. Button “import” in the group “Read in”, or:

   ```
   import truss.ifc
   ```

2. The parts come into the drawing, beside the timbers that are already there. A short message says what has come, what is hidden and what is missing or uncertain. All the details are on the tab “Messages” (F7).
3. What is a straight timber or a panel you can go on editing: straight cuts become plane cuts, birdsmouths and cut-outs become recesses, round holes become bores. If a bar in the file is too long and cut off straight at the end, it comes in the right length at once.
4. Everything else comes as a “Body” with its exact shape: steel beams and angles, curved parts, parts of several pieces, timbers with cut-outs that the program cannot place for certain. Bodies can be moved, cut and joined, but not stretched.
5. Read the messages. “1 element has cuts, openings or pieces that could not be taken over” means: such a part is there, but has too much wood. “1 body has round faces that became narrow flat strips.” means: the curve is a polygon and is off by fractions of a millimetre. “1 element is only a flat face without a thickness.” means: the part is no timber, but a label for example. You can see it, but it is in no list.
6. If the file states how much wood a part is, the program compares. “The volume of 48 parts is the one that the file states.” means: the amount of wood is right for these parts, the shape can still differ. If a part differs by more than a hundredth and more than 0.1 litre, the message gives its name and its number, with many parts only the first five. Measure it before you order it.

**Length, width and height of a body.** With a body the program can only guess which way its length runs, and the part list and the part sheet go by that. If it is wrong, choose the bodies and take the “bodyaxes” button. It asks for the rule: `shape` lays the smallest box around the body, with the length along the longest edge. `wall`, `roof` and `floor` go by how the body lies in the house: for a wall the width goes up, for a roof the length runs along the eaves, for a floor the height goes up. `length` and `height` change places with the width. The body stays where it is, and so do its cuts and bores; the command leaves beams and panels alone.

```
bodyaxes all shape
```

**Walls with timbers.** If a wall in the file has studs and sheets of its own, it becomes an assembly with its name. Its envelope is hidden because it covers the timber. “Show everything” brings it back.

**Plans from the architect.** Walls, floors, roofs, stairs, windows and doors without timbers of their own are the building around your timber. Window and door openings are cut out. You see these parts, but they are in no list. Together they form the assembly “Building from …”, with one of its own for each storey inside. Each part has its storey with it: `show storey=Ground`<!-- frato: pattern --> shows one alone. This is how you hide the building: select its row on the tab “Assemblies” of the lists (F4), then “hide”. If such a part should be in the list after all, take away its tick “Auxiliary, not made” in the attributes. Type, layers and what else the architect has stated are in the attributes.

**Far from the origin.** Many files lie in the coordinates of the land survey, thousands of kilometres from the origin. If the house is more than a kilometre away, the program moves it to the origin. The first sentence of the message tells you how far. The old point is also in the comment of the assembly, together with the direction of north if the file states it. The drawing remembers the point: a second file of the same house, the one from the structural engineer for example, comes to the right place by itself.

Files that FratoCAD writes itself come back with the same volumes. Straight cuts are cuts again, birdsmouths and tenons become recesses, round holes become bores. Every part stays what it was: frames, sashes, glass and fittings of windows and doors are bought parts and are in no timber list, a frame that you build yourself stays your timber, and auxiliary timbers stay auxiliary timbers. A bore keeps its diameter and depth, an opening with many corners its corners. Two bores that cross, or one that a cut-out runs into, turn the timber into a body. The file does not know the joint itself: if you move the purlin, the birdsmouth stays where it is. The program does not read bolts, screws and plates back in; the message says how many there are. So to go on working, save as `.frato`.

## 3D model for viewers and 3D printers

```
glb truss.glb
glb truss.stl scale=20
```

The ending of the file says what it becomes:

- **`.glb`** shows the model with colours and names on a phone, in a browser, in a presentation or in a 3D viewer. This is how the client sees the house without having a CAD program.
- **`.stl`** is for 3D printers. There are no colours and names in it. With `scale=20` the model is written at a scale of 1:20, so a length of 5 m is 250 mm long.

What is built goes into the file, along with bolts, screws and plates. Without them it is `hardware=no`, with envelopes and auxiliary solids `auxiliary=yes`. Hidden timbers come along.

Round faces are made of small flat pieces in such a file. For measuring and for further work take STEP or IFC. If the model lies more than a kilometre from the origin, the program writes it around the middle of its base and tells you the point.

## Writing BTLx

BTLx is the exchange format for joinery machines. The program writes version 2.1.

```
btlx truss.btlx
```

If something is selected, only these timbers go into the file, else all new ones. [Existing and demolished timbers](bauantrag-plan.md) stay out, and the message names them with their number. To work on an existing timber again, select it. Demolition never goes in. With `language=en` the file gives English as its language. The names of your timbers stay as they are.

What the saw cuts goes into the file: timber, wood-based sheets and insulation boards that you drew as parts. Gypsum, sheet metal, steel, foils, glass and roof covering are left out, and a message names them with their number. What a material is, its kind in the [list of materials](materialien.md) says. A material that is not in it goes into the file. Steel profiles and bodies from other programs stay out even with all materials selected. Bought and auxiliary parts are left out, as in the lists, and the message names each kind with its number. If no part can be written, an existing file stays untouched. To include other materials:

```
btlx everything.btlx all=yes
```

Each machine gets a file of its own if you pick by material, name or element. After the button “btlx” the values are above the command line: click “Only this material”, “Only parts with this name” or “Only this element”, or go on with Tab. Enter finishes and asks for the file. Typed in one line:

<!-- frato: drawing maschinen given wand 0;0 6000;0 | elemente longest=4000 -->
```
btlx sheets.btlx material=OSB*
btlx studs.btlx material=C24 name=Stud
btlx timber.btlx material="C24; OSB*"
btlx table1.btlx element=1
btlx table2.btlx element="Wall 1 / 2"
```

The star stands for any text, the semicolon separates several. For the element the number or the name counts. If you give more than one, what fits all of them goes in. A message says how many parts were left out.

Each timber is in the file with its cuts: cuts, tenons and mortises (also slanting ones, of braces for example), birdsmouths (also on the hip rafter), step joints, dovetails, laps, splices and bores. Equal timbers with the same name are in it once, with their count, as in the part list. It makes no difference from which side or in which order you worked on them.

Number with `number` first. Then each part in the file carries the part number from the part list and the part sheet. Without numbers the number of the timber is there, and a message tells you. If you changed parts after numbering, they are in the file one by one, and a message names them, see [listen.md](listen.md).

The length in the file is that of the finished part, the same as in the part list: with tenons, and to the tip of slanting ends. All cuts count from where the finished timber begins. If you drew a timber longer than it is after its cuts, it stays that way in the drawing. The length has no allowance for sawing.

For squared timbers the smaller side is always the width in the file. A sill that lies 160 wide and 80 high is therefore called 80/160 there.

Three things you should know:

- The slanting tenon of a brace, `flat` or not, is in the file as laps and pockets all round the tenon, not as a tenon. BTLx only knows tenons that stand square on the shoulder. The shape is right, but your machine does not see a tenon in it. If it should, make the braces with `tenon_direction=square` ([verbindungen.md](verbindungen.md#kopfbänder)).
- **BTLx files of version 0.6.0 and older** are wrong at slanting tenons and at notches with a leaning wall. Write them anew before anybody saws from them. If you read such a file, the message tells you.
- A round timber is written as a squared timber around the round section.

**Fastened sheets.** Each row of staples, nails or screws is in the file as a line with its spacing, at the sheet. There is one at each end of the line. BTLx 2.1 does not say so expressly, and it does not know the diameter, length and crown of a staple. These sizes are there as attributes of their own, and `FratoCAD.Count` gives the number. What is fastened to the next element on the site only is not in the file, and a message gives the number. Compare it before your nailing bridge works from it for the first time.

What BTLx cannot express is named in the messages, each kind once with count and parts. This mostly concerns bodies from other programs. Read the messages after every writing. A file without a message is complete.

## Reading BTLx

This brings the timbers over from another timber program:

```
readbtlx truss.btlx
```

Every part of the file becomes a beam or a panel that you can go on editing. Cuts are cuts again, bores are bores again. Birdsmouths, laps, tenons and mortises become cuts and recesses. Names, material, groups, storeys, comments and attributes come along. The number of the other program is among the attributes as “Tag”. With `at` you say where the origin of the file is to lie.

Some files are made only for a machine and do not say where the parts are in the house. Then the parts lie beside each other, and the message tells you.

Read the messages. “Processings that this program does not read” means: the part is there, but in these places it still has all its wood. This mostly concerns free contours that do not go right through a sheet or are on a beam, and dovetails of other programs. Outlines and cut-outs that go right through the sheet come along. Marks and texts are not taken over. Round corners of mortises become square.

A BTLx file does not say which timbers belong together at a joint: if you move the purlin, the birdsmouth stays where it is. Bolts, screws and plates are not in it. The program does not read files in the old format BTL (`.btl`).

## Reading a cadwork file

<!-- frato: window -->
```
cadwork house.3d
```

Timbers with straight cuts, birdsmouths and shoulders become beams that you can go on editing: make them longer, cut a birdsmouth deeper. Straight panels become panels. Everything else keeps its exact shape as a “Body”. Names, groups, storeys, material and numbers come along. Screws and bolts become fasteners if the parts fit their holes. Of anchors with a nut in the middle of the joint only the holes are left; they are then missing in the hardware list. What did not fit is listed in the messages. With `at` you say where the origin of the file is to lie. A 2D plan (`.2d`) goes under the model like a DXF plan. If it has several views, only one is shown at first; `planedit` switches the others on.

What is hidden in the file arrives hidden. Also hidden are the envelopes of walls and roofs that have parts of their own, because they cover the timber, and openings and auxiliary solids. “Show everything” brings it all back.

After reading, a short message says what has come, what is hidden and what is missing or uncertain. All the details are on the tab “Messages” (F7).

## Putting a DXF plan underneath

A plan from a DXF file lies under the model. Beams, panels and sheets snap to its lines. The plan belongs to the drawing and is saved with it. A drawing that consists only of plans you see from above when you open it.

1. Button “dxf”, or:

   ```
   dxf plan.dxf height=3000
   ```

2. The plan lies level at a height of 3000 mm.

Important values:

| Value | Meaning | Default |
|---|---|---|
| `path` | the DXF file | needed |
| `unit` | unit of the numbers: `auto`, `mm`, `cm`, `dm`, `m`, `in`, `ft` | `auto` |
| `origin` | `auto` puts plans that lie far away beside the parts or at the origin, `keep` leaves them where the file has them | `auto` |
| `layers` | layers, separated by semicolons | all that are switched on |
| `hidden` | also layers that are switched off or frozen | no |
| `texts` | take over texts and dimensions | yes |
| `height` | height (Z) for a ground plan | 0 |
| `plane` | `ground` ground plan, `wall` plane of a wall | `ground` |
| `plane_origin`, `plane_x`, `plane_y` | place of the wall plane, only with `plane=wall` | |
| `name` | name of the plan | |
| `encoding` | code page, only if umlauts are wrong | `auto` |
| `curve_tolerance` | accuracy of the curves in mm | 0.5 |

When the program starts, `--plan FILE` puts a plan underneath, with `--plan-height MM` for the height.

**Where the plan lies.** If the plan fits the parts with the coordinates of its file, it stays there. If it lies more than 10 m away from them, the program puts it 2 m to the right beside them and says so. With `planmove` you bring it to its place: first give a point of the plan, a corner of the house for example, then the point on the model. In an empty drawing a plan from far away comes to the origin. A second plan from the same survey is moved like the first, so that the two fit together. Views from cadwork plans (`.2d`) always lie beside the parts, because their place on the sheet says nothing about the house.

With the unit `auto` the program takes what the file suggests. If the scale is wrong, give `unit`.

### Changing a plan

All four commands act on one plan. If you have several, you give the number (`plan=2`).

<!-- frato: pattern table 1 -->
| Command | Effect |
|---|---|
| `planmove` | brings the point `from` to `to` and turns around `to` by `turn` |
| `planedit` | shows or hides the plan or layers (`visible`, `layers`), changes height (`height`) and name |
| `plandelete` | takes the plan out of the drawing |
| `planoutline` | makes a panel from a closed outline |

```
planmove from=0;0;3000 to=500;500;3000
planedit name=Ground
planedit visible=no
planedit visible=yes
```

The buttons are on the tab “Exchange”, group “Plan under the model”. Without a plan you cannot use them: “There is no plan yet.”

It is quicker in the list “Aids” (F4). There you find every plan with its layers. A click on the switch in the row shows or hides the whole plan or one layer. Below the table you change name and height of the selected plan.

### Panel from the outline

1. Put a plan underneath.
2. Button “planoutline”, or:

   ```
   planoutline at=1000;1000;0 thickness=120 material=C24
   ```

3. This makes a panel along the closed outline around the point `at`. Outlines inside it become recesses. Without `at` the program takes the largest outline.

With `plandelete` you take the plan out of the drawing again:

```
plandelete 1
```

Without a value the thickness is the one from the settings, 18 mm as delivered. With `join_tolerance` you close gaps in the plan up to this size (default 1 mm), `layer` limits it to one layer. Closing gaps can move panel edges. Check the outline before ordering the cut.
