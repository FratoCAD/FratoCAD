# Assemblies, views, section and checks

This chapter goes on with the truss from [verbindungen.md](verbindungen.md). You have four trusses with 16 timbers. To try things out, one truss with four timbers and a copy of it are enough:

<!-- frato: given @binder4 -->
```
copy #1-4 @0;1250;0 1
```

## Structure

In the tab “Assemblies” you choose at the top between the assemblies and the structure (`structure`). The structure shows what the drawing is made up of: the storeys from the lowest up, in each its walls, roofs, floors and stairs, then the other timbers by their group. One level deeper stand the names of the parts, for example “Stud”. Every part counts only once. Storeys appear as soon as they have a name (`storey`). Until then the list begins with the constructions.

- The arrow before a row opens and closes it. On the keyboard, Ctrl+→ and Ctrl+← do that.
- A click on the row selects everything in it. With Ctrl it is added to the selection.
- The eye hides everything in it. If some of it is hidden already, the eye shows all of it again. The rest of the drawing stays as it is.
- Enter or a double click selects the parts and moves the view to them.

## Assemblies

An assembly holds together timbers that are built, delivered or counted together, a truss for example. It has a name, a number and a comment. The buttons are on the tab “Building”.

1. Select the four timbers of the first truss.
2. Button “assembly”, or type:

   ```
   assembly #1-4 name=Truss1
   ```

3. The program answers with the number of the assembly (here 1).
4. Make the second assembly:

   ```
   assembly #5-8 name=Truss2
   ```

You change name, comment and members with the commands from the table below:

```
assemblydata 1 comment=Proof
exclude #4
include 1 #4
wholeassembly 1
```

`assembliesby` makes many assemblies at once, one for each group, subgroup or storey and named after it. With `contact`, whatever touches or is joined belongs together. A row of loose trusses becomes as many assemblies as there are trusses:

<!-- frato: drawing zug given @binder4 | kopieren #1-4 @0;1250;0 1 -->
```
assembliesby contact all Truss
```

What is exactly one assembly already stays. The command leaves out timbers without a group or without a neighbour and says how many there are.

<!-- frato: drawing main -->

Assemblies can be nested. If you take finished assemblies into a new one, they become part of it.

<!-- frato: pattern -->
| Command | Effect |
|---|---|
| `assembly` | makes an assembly. Values: `name`, `comment`, `joined` (move together, default no) |
| `assembliesby` | makes many assemblies in one go, for each `group`, `subgroup`, `storey` or by `contact` |
| `include` | takes selected timbers into an assembly (`assembly`). If a timber already belongs to another one, it has to come out of there first. |
| `exclude` | takes selected timbers out of their assembly. An empty assembly disappears. |
| `disband` | disbands an assembly. The timbers stay and go to the one above it. Without a number it is the assembly of the selected timbers; with nothing selected the program asks for the number. |
| `assemblydata` | changes name, number, text before it (`prefix`), comment, joining: `assemblydata 1 comment=Proof` |
| `wholeassembly` | selects all timbers of an assembly. From selected timbers it takes their assembly, and the second time the next one up. |

### Changing several assemblies that are alike

If a truss stands in the roof five times, you change one of them and let the others follow. Button “makealike” behind “more”. First name a timber of the changed assembly that still lies as before, then the same timber in the others:

<!-- frato: drawing gleich given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
<!-- frato: expect 1 elements=8 -->
```
makealike #1 #5
```

The timbers and joints of the second assembly are replaced by copies of the first and get new numbers. The name, number and comment of each assembly stay, and so do the group and storey of its timbers. If you leave the other timbers out, all assemblies of the same name are meant; the timber you name may then be in each of them only once. If a joint to a timber outside is gone afterwards, a message says so. The program refuses an assembly in which nothing lies as in the changed one, and parts of walls, floors and roofs.

<!-- frato: drawing main -->

### Numbering assemblies

```
assemblynumbers start=1
```

Typed on its own, the command asks for the start, and Enter on the empty field takes the default for all questions. Assemblies of equal parts in equal places to each other get the same number, even if one of them is turned, like the same truss in the main house and in the wing. A mirror image gets another one. Numbers that are still right stay. With `start=10` the count begins at 10. In the example both trusses have the number 1.

**Elements of walls, floors and roofs** each have a number of their own and keep it. `assemblynumbers` leaves them alone and gives no other assembly a number that an element has. How to number elements anew is described under [Elements and crane](kran.md#die-nummer-eines-elements).

**Numbers of their own for trusses, walls and so on:** With `name` you number only assemblies of that name, `*` stands for any text. `prefix` puts a text before the number. This gives the two equal trusses the number B101; the next one built differently would get B102:

<!-- frato: drawing nummern given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
```
assemblynumbers 101 name=Truss* prefix=B
assemblydata 1 prefix=T-
assemblydata 1 prefix=""
```

<!-- frato: drawing main -->

Each text counts for itself, so there can be B1 and W1. It has at most ten characters and no digit at the end. What you do not number keeps its number. The number stands with the text before it in the assembly list, on the sheets and in the window. Elements get no text, because they are counted together.

**Does the number still fit?** If you change a truss, it keeps its number until you number again. `check` with `assemblies` shows which assemblies under one number are no longer equal, and which equal ones have different numbers:

<!-- frato: drawing passt given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
```
assemblynumbers start=1
delete #8
check assemblies
```

<!-- frato: drawing main -->

The tab “Findings” says what is different about the second truss: a timber is missing, is one too many, lies so many millimetres away or is another one, a longer one for example. A click selects these timbers. For a single assembly there is the button “Check number” on the tab “Assemblies”.

### Assembly list

```
assemblylist g.csv
```

The file is a CSV file. With the program in English it has commas and decimal points, with the program in German semicolons and decimal commas. It opens in Excel and any similar program. If the name ends in `.xlsx`, you get an Excel file. For the truss:

| Number | Name | Comment | Level | Parts | Contents | Volume [m3] | Weight [kg] |
|---|---|---|---|---|---|---|---|
| 1 | Truss1 | Proof | 0 | 4 | 1x King post; 2x Rafter; 1x Tie beam | 0.276697 | 116.2 |
| 1 | Truss2 | | 0 | 4 | 1x King post; 2x Rafter; 1x Tie beam | 0.276697 | 116.2 |
| | | | | 8 | | 0.553395 | 232.4 |

The total counts only the outermost assemblies. The volume comes from the solid after the cuts. The weight counts the parts whose density is known. “Without weight” says how many are missing.

### Joining

Joined timbers are moved, copied, rotated, mirrored, split and selected together. They are an assembly that has “Move together” switched on.

<!-- frato: pattern -->
| Command | Effect |
|---|---|
| `join` | joins the selected timbers. The program names the number of the assembly that this makes. |
| `separate` | undoes the joining of the outermost joined assembly. If it has neither name nor number nor comment, it disappears. |
| `joinmode on=no` | switches off that joined timbers count as one. Then you can take hold of a single timber. `on=yes` switches it on again. |

Example: join trusses 1 and 2, separate one of them again, disband the joining of the other. The joined assemblies get the numbers 3 and 4.

```
join #1-4
join #5-8
joinmode on=no
joinmode on=yes
separate #5
disband assembly=3
```

The join mode holds until you close the program. It is not in the file, and Ctrl+Z does not change it. Deleting, attributes, joints and changing the length always act only on the timbers you name.

If you join timbers that are already in an assembly, the program puts a new joined assembly around it. The old one stays inside.

## Saved views

A saved view keeps what is shown under a name. You bring it back later with one command.

1. Hide what you do not want to see, or choose a filter.
2. Button “keepview”. Enter a name to keep the current view. For a filter, choose “more”, or type:

   ```
   keepview Only1 by=assembly text=Truss1
   ```

3. Bring it back:

   ```
   recallview Only1
   ```

   Truss2 disappears and Truss1 stays. If any parts of Truss2 are still selected, recall “Only1” a second time.

4. Rename it and delete it:

   ```
   renameview Only1 Front
   dropview Front
   ```

   The timbers stay as they are. Ctrl+Z brings the view back.

You do not have to type the name: after `recallview` or `dropview` alone the saved views are offered. A click, or the arrow keys and Enter, take one. For deleting, the view shown now is suggested.

As soon as there are saved views, each has a tab below the model. One click brings it back, also the marked one if you have moved the camera since. What has no room is counted by the last tab, for example “+ 4”. It opens the list of the views. With a right click on the tab you rename the view, save it as it is now, or delete it. In the settings you switch the tabs off under “General”. If there are plans in the drawing, the row stays with them, see [zeichnungen.md](zeichnungen.md#einen-plan-im-fenster-bearbeiten).

**Chosen parts stay visible:** When you change the view in the window, the chosen parts are not hidden and stay chosen, even if the new view does not show them. The message says so: “3 chosen parts are not hidden.” If the view has a section, that can still cut them away.

A second click on the same view hides these parts, and it stands alone. That holds as long as you have not shown or hidden anything else. After “Show everything” or “Hide” the next click is a first one again, and the chosen parts stay. If you press Esc before you change the view, none stays.

The saved view does not change by this. Plans, sheets and lists of the visible parts leave the other parts out, also when they are no longer chosen, and the next time the file is opened they are hidden. To have them on the plan, choose everything that belongs on it before you make it. If you save the view again, the message says how many parts are new in it and how many fall out.

With `by` you decide what the view keeps:

| `by` | keeps | `text` |
|---|---|---|
| `hidden` (default) | what is hidden now | not needed |
| `name` | timbers with this name | the name |
| `group` | timbers of this group | the name of the group, e.g. `"Truss 1"` |
| `storey` | timbers of this storey | e.g. `Ground`, see [waende.md](waende.md) |
| `material` | timbers of this material | e.g. `C24` |
| `assembly` | timbers of this assembly and of the assemblies inside it | name or number |
| `all` | timbers that everything fits | e.g. `"storey=Ground; material=C24"` |
| `any` | timbers that one of these fits | the same |

**Several attributes:** Join them with `;`. You can use `name`, `group`, `storey`, `material` and `assembly`.

```
keepview Rafterwood by=all text="name=Rafter; material=C24"
```

If you name an attribute twice, one of the two values is enough with `all`: `"storey=Ground; storey=Upper; material=C24"` shows the C24 of both storeys.

Upper and lower case make no difference. A view of the same name is replaced. In the window the view also keeps the camera and the way of showing.

**Views by assembly, storey, group, name or material:** `viewsby` makes a view for every value that the timbers have, with assemblies for every name of the outermost ones. Views that are there already stay as they are.

```
viewsby assembly
recallview Truss1
recallview Truss2 mode=add
```

`mode=add` shows the view besides what can be seen already, and leaves the camera where it is. `mode=camera` takes the camera only. In the list “Views” these are the buttons “Add” and “Camera only”.

Ctrl+Z does not take back hiding and showing. If you have hidden everything, `show mode=all`<!-- frato: pattern --> or the button “reveal” helps.

The views are also on the tab “Views” of the lists (F4). A part list or a cutting plan can be narrowed down to a view, see [listen.md](listen.md).

## Direction of view

On the left in the group “View” are `front`, `right`, `top` and `space`, under “more” also `back`, `left` and `below`. From one side you see the model in parallel, as on a drawing. With `space` it is again as it was before. If you do not want that, choose the answer “as it is” under “Views from one side” in the settings. `parallel` (F5) switches by hand at any time: parallel for comparing directions, because timbers that run the same way do so in the picture too, perspective for looking.

The axes at the bottom left are quicker: a click on X shows the model from the right, on Y from behind, on Z from above, and a click in the middle in space again. What is selected stays selected. If a command is asking for a direction or a point, the axes answer that question and the view stays.

You can also turn and zoom with a line:

| Input | Effect |
|---|---|
| `viewpoint 30 20` | from the front, turned 30 degrees to the right and 20 degrees from above |
| `viewpoint 90 0` | exactly from the right, at eye level |
| `viewpoint zoom=2` | everything twice as large, `zoom=0.5` half as large |
| `viewpoint at=0;0;2500 zoom=4` | this point in the middle and four times as large |

### Walking through the model

`standpoint` puts you into the model: on a point of the floor, the eyes 1650 mm above it, looking level.

| Input | Key | Effect |
|---|---|---|
| `standpoint at=0;-5000;0 toward=0;0;0` | | you stand 5 m before the origin and look at it |
| `standpoint eye=1200` | | where you are now, with the eyes 1200 mm above the ground |
| `stepon` | Alt+Shift+↑ | one step of 500 mm the way you look |
| `stepback` | Alt+Shift+↓ | one step back, you still look the same way |
| `lookleft` | Alt+Shift+← | turns your head 15 degrees to the left |
| `lookright` | Alt+Shift+→ | turns your head 15 degrees to the right |

Hold one of the keys down to go or turn on. Without `at` the ground is at height 0; for an upper storey give a point on its floor or click it. You can only walk in perspective, `standpoint` switches it on. Walls do not stop you. With `whole` you see the whole model again.

## Section view

With the section view you take away what lies in front of a plane and look into the model. What is taken away can be neither clicked nor snapped to. The section view does not change the model.

On the cut face you see what is cut. Plans show the same in black and with fewer lines, timber cut across there with straight slanting lines:

| Material | Cut face |
|---|---|
| Solid timber, cut across | slanting lines, bent like growth rings |
| Solid timber, cut lengthways | lines along the grain, every second one broken |
| Glued timber | the same for each lamella, the slant changes from lamella to lamella |
| Wood-based sheet | short strokes across the sheet |
| Gypsum board | dots |
| Insulation | a wave |
| Concrete, masonry, screed, plaster | slanting lines, solid and broken in turn |
| Steel | slanting double lines, thin sheet metal filled dark |
| Glass | groups of three short strokes |
| Covering | crossed lines |
| Foil | filled dark |

Which pattern a material has is decided by its kind, see [Materials](materialien.md). If a face is too narrow for a pattern on the screen, only its colour is left.

The buttons are on the left in the group “Section”:

| Button | Command | Key | Effect |
|---|---|---|---|
| section view | `section` | F8 | takes away what lies in front of the work plane. Without a work plane the program takes an upright or level plane through the point clicked last. |
| sectionbox | `sectionbox` | | leaves only what lies in a box around the selected timbers |
| inwards | `inwards` | Alt+Page down | moves the section 50 mm away from you |
| outwards | `outwards` | Alt+Page up | moves the section 50 mm towards you |
| otherside | `otherside` | | shows what was gone and takes away the rest |
| gridsection | `gridsection B` | | cuts upright along the axis B of a building grid |
| slab | `slab 500` | | leaves only 500 mm behind the plane |
| uncut | `uncut` | Shift+F8 | shows everything again |

As long as the section is on, the view shows “Section view on” at the top left, with the key that ends it. The arrow in the view moves the plane with the mouse. The points where the plane passes through edges are snap points. Construction lines are cut as well.

**Section at an axis:** `gridsection B depth=500` makes section and slab in one. If several grids have the axis, say with `aid=4` which one is meant. How to draw a building grid is told under [Aids](konstruieren.md#hilfen).

**Slab:** If there is no section yet, `slab` makes one first. The arrow, `inwards` and `outwards` move the whole slab. `slab whole=yes` shows everything behind the plane again.

The section view changes only what you see. It changes nothing about the timbers or in lists. Only “viewsheet” puts the section on the sheet.

### Section box

With it you look at a joint or a room in the middle of the finished house. Select the timbers and type `sectionbox`. The box is 200 mm larger than the timbers on each side, with `sectionbox 500` it is 500 mm. A negative margin cuts into the timbers. Without a selection the box lies around everything that can be seen. The arrow, `inwards` and `outwards` move only the front, `otherside` makes the back the front. `uncut` takes the box away.

## Ways of showing

The model can be shown in four ways. On the left in the group “Show as” each has its button. The line under the button shows which one is on.

![A carport shown in the four ways, the timbers have colours of their own](../bilder/darstellung.png)

| Way | Command | What you see |
|---|---|---|
| Wireframe | `wireframe` | all edges, also those at the back |
| Wireframe without hidden lines | `visiblelines` | only the edges that nothing covers |
| Bodies in colour | `coloured` | closed bodies, each in its colour |
| Bodies with material | `textured` | closed bodies with grain or structure. This is how the program starts. |

Alt+W goes round all four. The four names then appear for a moment at the top left of the view, and the current one is yellow. The program remembers the last way until the next start.

If a part has no colour of its own and neither has its name, it gets a quiet colour for its material with “Bodies in colour” and in the wireframes: solid timber is straw yellow, glued timber apricot, OSB green, gypsum light blue, steel blue. So you see at a glance what is made of what. A colour that you wrote into the [list of materials](materialien.md) yourself stays.

In the wireframe the lines have the colour of the part. The program shows very light colours darker on a light background and very dark ones lighter on a dark background, so that you can read them.

There are two extras:

| Input | Effect |
|---|---|
| `picture edges=no` | bodies without lines on the edges. `edges=yes` brings them back. |
| `picture hidden=yes` | hidden edges dashed instead of not at all, in the wireframe without hidden lines and in the drawing |

For pictures `drawing` (Alt+Shift+D) shows dark lines on white paper. The same command once more goes back.

## Colours of the axes

Red, green and blue stand for X, Y and Z, as in most programs. If you find red and green hard to tell apart, take green, yellow and blue, or choose three colours of your own. You can also do that in the settings (Ctrl+,) under “Picture”.

| Input | Effect |
|---|---|
| `axiscolours green` | X green, Y yellow, Z blue |
| `axiscolours usual` | X red, Y green, Z blue. This is how the program starts. |
| `axiscolours x=orange y=white z=blue` | your own colours, by name or as `#ff8800` |

The program shows a colour that could hardly be seen on the background darker or lighter by itself. The letters X, Y and Z stand at the axis cross at the bottom left, at the origin, and beside the pointer while a point is held to an axis. The line to the point then has the colour of the axis, too. Where an axis at the origin leaves the picture, its letter stands at the edge.

**Axes of the chosen part.** When you select a timber, three dashed arrows at its start show which way its length (L, yellow), width (W, blue) and height (H, green) run. You type the same letters when [moving](konstruieren.md#schieben), stretching and mirroring. With several timbers you see the arrows once if all of them are aligned alike, even if one is turned by 180°. They then stand at the timber that `l`, `w` and `h` mean. `partaxes` switches the arrows off and on again.

## Labels at the timbers

`labels` writes a few words from its data at every visible timber, for example number and name:

<!-- frato: run -->
```
labels "{number} {name}"
labels "{name} {width}x{height}" selected=yes
labels ""
```

The braces hold the same words as in the [fields that fill themselves](listen.md): `name`, `group`, `subgroup`, `storey`, `material`, `comment`, `width`, `height`, `number`, `order_number` and your own fields. With `selected=yes` only the selected timbers have a label. With an empty text all of them go away again.

A label is always up to date and keeps its size when you go closer. If a timber looks shorter than its text, it stays without one until you are closer. What stands before a timber also hides its label. The setting is for the whole drawing and is saved with it.

## Fine or simple

The model gets darker corners where timbers meet, and a soft shadow on the ground. That makes it easier to see what is in front and what is behind. It also shows what a part is made of: beams have grain along their length and growth rings on the end grain, OSB has strands, mineral wool lies in soft layers, masonry has courses with joints, plywood shows its plies at the edge. Concrete is slightly clouded, gypsum boards are almost smooth, steel is completely smooth. So you also see which way a timber lies. For a slow computer this is too much. The command `picture` (group “View”, under “more”) sets it. Up to version 0.2.0 it was called `display`, and that word still works.

| Input | Effect |
|---|---|
| `picture fine` | darker corners, shadow on the ground and grain. This is how the program starts. |
| `picture simple` | all of it off. The model turns fastest this way. |
| `picture corners=no` | only the darker corners off. They take the most time. `corners=yes` brings them back. |
| `picture ground=no` | only the shadow on the ground off |
| `picture grain=20` | weaker grain. 0 means none, 50 is usual, 100 is the strongest. |

Without a value the command asks for the picture. With “one by one” it then asks for the corners, the shadow, the grain and the edges.

Pattern and colour follow the material of the part. The program knows for example KVH, glulam, larch, oak, OSB, gypsum, wood fibre, cross-laminated timber, concrete and steel. What it does not know it shows as wood. A part without a material looks like spruce.

If the program notices while you turn the model that your computer draws too slowly, it switches to “simple” once by itself and tells you. It never changes what you chose yourself. The choice holds for all drawings and stays for the next start. It changes nothing about the model, lists and plans, and you can only take it back with the same command.

You see the grain only with “Bodies with material”. In the wireframes and in the drawing there are no darker corners and no shadow either.

## Checks

### Clashes

The command `clash` looks for mistakes in the model. It changes nothing. With a large house this takes a few seconds; you can go on working meanwhile, and the findings appear by themselves. If you change the drawing in that time, the program checks it once more. With Esc or “Cancel” beside “Checking …” you stop it; the list then stays empty.

```
clash
```

For the finished truss the program says “Nothing found.” If you move the tie beam up by 50 mm (`move #1 @0;0;50`<!-- frato: pattern -->), it finds two warnings: “Joint #1: the cut is 86.7 mm deep, the limit is 60.0 mm” and the same for joint 2. Nothing overlaps, because the birdsmouths move along. With `undo` all is well again.

As long as the timbers are not joined yet, they stick into each other. If you check the four timbers of the truss before the first birdsmouth, a finding looks like this: “element #1 Tie beam and element #2 Rafter overlap: the common body is 173.6 cm³, about 87 x 80 x 50 mm.” Above it is the number of findings: “5 errors, 0 warnings, 0 hints.”

If something is selected, the command looks only at that. It then adds how much it has checked: “Only what is chosen was checked: 3 of 57 parts. The others were not.” With `clash all`<!-- frato: run --> you check everything.

| Value | Meaning | Default |
|---|---|---|
| `elements` | which timbers | selection, else all |
| `find` | what to look for | everything |
| `limit` | overlaps up to this size in mm³ do not count, nor do those less than 0.05 mm deep | 1 |
| `shortest` | shortest beam, shorter ones are a finding | 50 mm |
| `select` | select the timbers that were found | no |

`find` knows: `overlap` overlaps, `double` parts that are there twice, `inside` parts inside other parts, `unfit` joints that no longer fit, `joint` joints with problems, `element_screws` elements that the rule leaves without screws, `build` parts that cannot be made, `apart` timbers that their joints cut into pieces, `short` very short parts, `headroom` too little headroom above stairs, `opening` doors and windows in which another wall or a timber stands, or less than 100 before them, `through` walls that stick out of the roof, `above` roofs and floors that stand above a wall made lower, and wall plates that no wall carries any more, `storey_lap` joints of storeys at which the inner sheets cannot lap, `sheathing` remarks on how sheets are fastened, `room_gaps` gaps in rooms, `attributes` a missing name or material.

Joints move along when you move a timber. If a birdsmouth or notch gets so deep that less than half of the timber is left, the messages say so at once, with the depth and the thickness of the timber. `clash`<!-- frato: run --> names it until it fits again: “Joint #2: 104.0 mm deep in 180.0 mm of wood, less than half is left there.” The same goes for timbers that no longer touch. If you draw a birdsmouth that deep from the start, the program says it once and does not report it after that.

If a notch or another cut goes right through a timber, the finding reads: “element #1 Top plate is cut into 2 pieces, 1000 and 2900 mm long. Joint #3 (Notch) does it.” Then dissolve the joint or make the cut shallower.

The findings are on the tab “Findings” of the lists (F4). With `select=yes` you select the timbers concerned at once.

### Checking numbers

`check` checks the part numbers. It is described in [listen.md](listen.md).

### Checking sheets

`sheetcheck` tells you whether printed part sheets are still right. See [zeichnungen.md](zeichnungen.md).
