# Part sheets and plans

A part sheet shows one part with all its sides, the dimensions and a title block. You need it for the joinery and for cutting to length. There is one sheet for each part number, not for each timber. So eight equal rafters have one sheet.

The button “partsheet” is on the tab “Evaluate”, group “Hand out”.

![A part sheet](../bilder/einzelteilblatt.png)

## Writing sheets

First the timbers need part numbers (see [Lists](listen.md)). If they have none, the program does not give them by itself. Type `number` first.

1. Select the timbers, or select nothing if all three parts of the truss are to get a sheet.
2. Button “partsheet”. The program asks for the file. Or type:

   <!-- frato: given @binder | nummern purpose=production -->
   ```
   partsheet sheets.pdf paper=a3
   ```

   If you only want some of the parts, name them first: `partsheet #2,#4 sheets.pdf`<!-- frato: pattern -->.

The truss gives three sheets: rafter (no. 1), king post (no. 2), tie beam (no. 3). The scale depends on part and paper. On A4 the tie beam is 1:10 and the king post 1:5, on A3 all three are 1:5.

| Value | Meaning | Default |
|---|---|---|
| `elements` | which timbers | the selection, all if nothing is selected |
| `path` | file: `.pdf`, `.svg` or `.dxf` | needed |
| `paper` | `a4`, `a3`, `a2`, `a1` or `a0` | `a4` |
| `orientation` | how the paper lies: `landscape`, `upright` or `auto` | `auto`: upright if the part gets larger that way and fits on the sheet as a whole, otherwise landscape |
| `language` | `de` or `en`, language of the sheets | language of the program |
| `only_worked` | `yes`: only parts with joints, holes or angled cuts | `no` |
| `only_stale` | `yes`: only reprint out-of-date sheets | `no` |

**Only parts that need work.** In a whole house most parts are just cut square to length: studs, noggings, whole sheets. For them the [part list](listen.md) is enough. After the button “partsheet” click “Only parts with joints, holes or angled cuts” and type `y`, and they get no sheet. Typed in one line:

```
partsheet joinery.pdf only_worked=yes
```

The message says how many sheets were left out. With the truss all three stay, because every timber there has a joint. A part with a comment keeps its sheet, whether you wrote the comment or the program did, about a faulty joint for example. Among equal parts one comment on one of them is enough. A panel keeps its sheet if it is no rectangle or has a cut-out.

The kind of file decides what you get:

- **PDF:** one file, one page for each part number.
- **SVG** and **DXF:** one file for each sheet. The name is made from yours and the number: `part.svg` becomes `part-1.svg`, `part-2.svg`, `part-3.svg`.
- The DXF has the layers `VISIBLE`, `HIDDEN`, `CENTRE`, `DIMENSION`, `FRAME`, `ARROWS` and `TEXT`.
- The SVG file names the font IBM Plex Sans but does not contain it. If the computer does not have the font, the viewer takes another one.

## What is on the sheet

- The four long sides, numbered: 1 front, 2 top, 3 back, 4 underside.
- The two ends.
- A small overview of the part in space.
- Dimensions for length, section, tenons, birdsmouths, bores and notches.
- Angles of the end cuts, measured between the cut and the long edge, not from the square cut. So a plumb cut on a rafter with a pitch of 38° is on the sheet with 52°. On a saw whose zero is the square cut you set 90° minus this angle, here 38°. A square cut has no angle beside it. The slanting shoulder beside a tenon, as on a brace, has its angle in the same way.
- Mortises with a slanting bottom have the angle of each face of it to the side of the timber behind the greatest depth, such as “max. 53 deep, bottom left 45°, right 45°”. Without room for that the sheet has the least and the greatest depth: “0 to 53 deep”. If the bottom is level and only an end slants, as for `flat` tenons, it says: “50 deep, ends 45° and 90°, 77.3 long at the bottom”.
- Birdsmouths that are deeper inside than at the side, as on a hip rafter over the corner of a house: at the side you find the depth for marking out. A note such as “greatest depth 62.3, wood left 177.7” comes with it. That is where the hip rafter is weakest.
- Long parts are shortened in the middle. Break lines show it, and in the title block “shortened” stands beside the scale.
- Problems with joints are on the sheet as a remark, for example a birdsmouth that is deeper than allowed.
- A body from another program gets views, outer dimensions and the dimensions of its round holes. If it has very many small faces, a remark on the sheet says so. Then not every bore and every cut-out has dimensions there, and you take them from the model.

The title block contains: no., part, quantity, material, section, length of the finished part with tenons, group, volume each, weight each, remark, project, file, date, scale and state. “State” is a code of twelve characters. It changes when something about the part changes. Project, client, changes and your firm with its logo are added as soon as you enter them, see “Project, firm and title block”.

## Project, firm and title block

The four buttons “project”, “revision”, “firm” and “titleblock” are on the tab “Evaluate”, group “Sheets”. They open the same window, each on its own page. What you change counts at once. You can also type everything.

What is empty is not on the sheet, and its row disappears. If you enter nothing, the sheets look as they did before. Only on plans for a building permit do empty fields stay, so that you can fill them in by hand.

The drawing goes first. No dimension is dropped because there is much in the title block, and the scale gets smaller by one step at most. If that is not enough room, FratoCAD leaves something out of the title block: first empty rows, then older changes, then rows such as your own lines, the address or the client. Number, part, quantity, material, section, length, project, scale and date always stay. A message names the sheets. On A3 there is mostly room for everything.

### The project

What you say about the project belongs to the drawing and is saved with it. `undo` takes an entry back. If you begin a new drawing with a template, the project, number, client, building site, parcel, north and changes of the template are not taken over. Of your own lines the headings stay.

```
project name="Carport Lime Avenue" number=2026-114 client="Sample family" site="Lime Avenue 12, 99999 Sampletown" drawn_by="A. Sample"
project checked_by="B. Model" remark="Check the sizes on site" lines="Structural design: Model Engineers; Wind zone: 2"
project parcel="District 3, parcel 120/4" designer="C. Design" north=15
```

Parcel (`parcel`) and author of the design (`designer`) are mainly needed for a building permit. `north` says where north is: in degrees clockwise, 0 is up on the plan, 90 to the right.

With `lines` you have up to six lines of your own, each with a heading and a text. Name and number of the project also stand above the [lists](listen.md). The name goes into STEP, IFC and BTLx files, the building site into IFC files.

### Changes

If a sheet has left the workshop and you still change something, write it down:

```
revision "First issue for the workshop"
revision "Posts 10 cm longer"
```

The first change gets the index A, the next one B. If you would rather have numbers, give the first one `index=1`<!-- frato: pattern -->, and it goes on with 2. The date is today's; with `date=24.12.2026`<!-- frato: pattern --> it is another one. If you name an index that is there already, you correct that change. On the plan there is a small table with the five latest changes, the latest at the top. How many older ones there are stands above it. The part sheet shows only the latest.

`revisiondrop B`<!-- frato: run --> takes a change away again.

The index says what you want to tell others. Whether a printed sheet still fits the part is still for `sheetcheck` to say.

### The firm

Name, address and logo are for all drawings on this computer. They go onto the sheet only when it is written. If you pass a drawing on, they are not in it, but they are on your sheets.

```
firm "Woodworm Carpentry Ltd" address="Sawmill Road 7; 99999 Sampletown; Tel. 0000 56789"
logo logo.svg
```

The logo is a PNG, JPEG or SVG file. FratoCAD keeps a copy, so you can delete the file afterwards. An SVG file may contain shapes, lines and gradients. Text has to be turned into paths, which the usual drawing programs can do. If there are pictures, patterns, masks or dashed lines in it, FratoCAD refuses it and says why. Then save the logo as PNG. In a DXF there is a frame with the name of the firm instead of the logo. `logodrop`<!-- frato: run --> takes the logo away.

### The foot for a building permit

Plans for a building permit have a title block of their own. It shows the building project, the client, the building site with its parcel, the content of the plan, sheet number, scale, date, the author of the design and your firm with its logo. Two fields stay free for the signatures of the client and the author.

FratoCAD only fills in what the plan itself knows: content of the plan, sheet number, scale and date. The date is that of the latest change in the index, otherwise today's. Everything else comes from what you say about project and firm. What you do not enter stays free, with only its heading.

Under the plans of the command `permit` it is there without your doing anything. This is how you get it under all other plans too:

```
sheetsetup plans=permit
plansheet permit.pdf
```

There are two forms: “Delivered” has several rows with signatures, “Delivered strip” is one low, wide row without signatures and without a sheet number. You can copy both as a title block of your own and rebuild them, see “A title block of your own”. Fields of the workshop such as remark, dimensions and state are not available here.

```
sheetsetup "Delivered strip"
plansheet strip.pdf
```

With `sheetsetup title="" plans=plan`<!-- frato: run --> everything is as before. In the window you find the same on the page “Title block” under “Building permit”. Before you hand the plans in, check what your building authority wants to see on them.

### Margin for holes

```
sheetsetup punch=left
```

This leaves 20 mm free on the left. With `top`, the 20 mm margin runs along the long edge: at the top in landscape, on the left in portrait. With `none`, all margins are 10 mm. This applies to all sheets.

### A title block of your own

If you do not like the title block that came with the program, make your own. The easiest way is in the window on the page “Title block”:

![The page “Title block” with picture and rows](../bilder/schriftfeld.png)

1. Enter a name beside “Make a copy” and click the button. If the name is there already, nothing is overwritten until you choose “Replace that one”.
2. Choose “Sheets of parts”, “Plans” or “Building permit”. The picture shows the title block as it will be printed. What is still empty shows an example.
3. Click a field on the right. Below that you exchange it, change its share of the width, move it left, right, up or down, put it below the field on its left with “↙” or remove it. The logo is a field like the others.
4. With “+ Field” and “+ Row” you add something.
5. For the building permit the two forms that came with the program stand above the rows. A click takes one of them, even if you have already changed something. Your changes to this form are gone then.

The same as a command, here with the logo on the right:

```
titleblock Workshop part="Number 20, Name 60, Quantity 20 @ 11 large; Material, Size, Length; Firm 70, Logo 30 @ 16; Date, Scale, State"
sheetsetup Workshop
partsheet workshop.pdf
titleblock Workshop permit="Project 60, Content of the plan 40 @ 13 large; Building site/Parcel 70, Scale/Date 30 @ 20; Signature of the client, Signature of the author @ 20"
```

`part` is the title block for part sheets, `plan` the one for plans and `permit` the one for the building permit.

A semicolon separates rows, a comma separates fields. Behind a field stands its share of the width in per cent. Fields without a share divide the rest among them. Behind `@` stands the height of the row in millimetres. `large` means large letters. With `/` up to four fields stand one below the other in one place. A row with `beside` stands to the left of the others if the space inside the frame is at least twice the title block width plus 110 mm. For a 138 mm block, A3 landscape is wide enough, A3 portrait is not. `titleblocks`<!-- frato: run --> names all fields.

A long name is broken into lines and gets smaller until it fits into its field. Only if that is not enough does it end in “…”.

For a colleague you write your title blocks to a file, and they read it in. Firm and logo are not in it. If they read the same file again, nothing changes.

```
titleblocksout titleblocks.json
titleblocksin titleblocks.json
```

With `sheetsetup title=""`<!-- frato: run --> you go back to the title block that came with the program. `titleblockdrop Workshop`<!-- frato: run --> deletes yours. That cannot be undone.

An AI agent may change what is said about the project, but not firm, logo and title blocks. No command tells it the name or address of your firm. But the sheets it writes carry the firm like all others; if it may read files, it can see them there.

## Are the sheets still up to date?

If you go on drawing after printing, the sheets may no longer be right. The button “sheetcheck” finds out, tab “Evaluate”, group “Sheets”. For this the drawing notes at printing what the numbered sheets looked like. That is why it counts as changed, and the program asks about saving when you close it. If you print the same sheets again, nothing changes.

```
sheetcheck
```

Examples with the truss:

<!-- frato: pattern -->
| Situation | Message |
|---|---|
| never printed | “No sheets have been printed yet.” |
| printed, nothing changed | “All 3 printed sheets are up to date.” |
| after `move #1 @0;0;5` | “2 sheets are out of date: 1, 2” |

You only moved the tie beam, but rafter and king post are out of date: their joints follow the tie beam. The tie beam itself still has the same shape, so its sheet is still right. With `undo` everything is up to date again. If you print sheets again that are still right, the program notes nothing new. What is counted are the sheets: if a number has two because its parts differ, both count.

**Printing only what is out of date.** You need not print every plan that is out of date by itself:

```
plansheet truss.pdf
move #1 @0;0;5
renewplans new.pdf
```

`renewplans` redraws out-of-date plans with the same views as in the last print and leaves out what is still right. The program chooses the paper anew, or you give it with `paper`. The drawing names and forgets plans whose timbers or load numbers no longer exist. The sentences on the sheet count as well: if a new hint stands there after an update, older prints are out of date. The plans for the building permit belong together, you print them again with `permit`.

**Load sheets:** When you remove a load, the following loads move up by one number. Check the load plan and print changed sheets again with `loadsheets`, even if only the weight has changed.

For the part sheets there is the same as a value: with `only_stale=yes`, `partsheet` reprints only the numbers that `sheetcheck` lists as out of date. Even if nothing is printed, the answer counts production parts without a sheet, lists the first ten numbers and counts sheets of unknown state. After a print the details list all missing numbers. Leave the switch off for first prints and sheets of unknown state.

**Is a sheet missing?** `sheetcheck` says that too: if an element from the [element list](kran.md) has no sheet of its own yet, the message names it with number and name. A plan of the whole storey does not count as the sheet of the element.

**All drawings at a glance:** Choose the drawing list in the lists (F4), tab “Part lists”. It has every printed plan, every plan that stays in the drawing, every element without a plan and every part number with its state: up to date, out of date, not printed yet or not drawn yet. A click on a row selects the parts. As a file you get it like this:

```
list drawings drawings.csv
```

## Plans of trusses, walls and houses

A plan shows many timbers together to scale, with part numbers, dimensions, sections and a part list. It helps with putting together and checking. Here too the timbers should have their numbers already.

<!-- frato: table 2 pattern=2 -->
| Button | Command | Effect |
|---|---|---|
| “plansheet” | `plansheet truss.pdf` | one plan of the selected timbers, of all if nothing is selected |
| “allplans” | `allplans group walls.pdf` | one plan for each group in one PDF. Every wall and every roof is a group. A wall with sheets gets several pages: the framing and each sheathed side. With `storey` one plan for each storey, and what is in no storey, the roof for example, gets a sheet of its own; with `assembly` one for each element and each assembly; with `construction` one for each construction, that is walls that belong together |
| “viewsheet” | `viewsheet view.pdf` | what the window shows now, to scale: the same direction, the same section, the visible timbers |

The program chooses by itself which views go on the sheet, depending on whether it has a truss, a wall, a floor or a house in front of it. With `views` you decide. `paper` is the paper (`a4` to `a0`). With `orientation=upright` or `orientation=landscape` you set how it lies. If you say nothing, it lies landscape, and upright only if the plan gets a larger scale that way. `hidden=yes` also draws hidden edges, `bores=yes` dimensions the bores, `name` goes into the title block and is only for `plansheet`. With `allplans` each plan is called like its group. If a part of a [window](fenster.md) is selected, `plansheet` shows how this window is fitted: from inside and in two sections. With `storey=Ground`, `allplans` draws only what is in this storey. If something is selected, `allplans` draws only its plans: with one wall selected and `assembly`, these are the elements of that wall. If there will be more than 20 plans, the program first asks whether to draw them when you click the button. A typed line draws at once, and the answer begins with the number.

The title block shows the total weight. If the plan does not show everything, for example only the framing without sheets and battens, the field is called “Weight drawn / in all” and gives both. Windows from the joiner do not count in the total weight. On the overview of a house the timbers have numbers only where there is room; all numbers are on the plans of the walls.

**Sections.** What is cut has a pattern for each material on the plan: you can tell timber, board, insulation, concrete and steel apart without colour. Which pattern means what is in the table under “Section view” in [Assemblies and views](baugruppen-ansichten.md).

**The view on a sheet.** Turn the model as you want to show it, hide what is in the way, and if you need it put a section plane into it or a [section box](baugruppen-ansichten.md) around it. `viewsheet` draws that on a sheet. With a section box the timbers are cut off at its sides, and the part list names only what lies in it, with the sizes of the whole timbers. The lines of dimensions run from side to side of the box: where it cuts off a timber, the dimension ends at the cut. The selection does not matter. On the sheet the view is always parallel, and what goes beyond the edge of the window is on it too. If you look straight at a side of a timber, the sheet gets dimensions and part numbers. An askew view has neither, because lengths are shortened in it.

**Elements.** With `assembly`, “allplans” draws one sheet for each row of the [element list](kran.md), also for walls and floors that are not split, and after that one for every other assembly that is not inside another. Elements to be demolished get none. The number in the title block is that of the element list. If a plan shows several elements, their numbers stand in the title block, and below them which number is which element. In front of the number of a plan without an element there is a letter: A for assembly, G for group, C for construction, S for storey. If a plan shows exactly one element, the size in the title block is that of the element itself, also when the house stands at an angle: length of the wall × thickness × height, for floors across the joists × along them × thickness, for roofs along the eaves × up the slope × thickness. On all other plans, for example of several elements or a whole house, these are the outer measures along the axes of the drawing.

**Single timbers beside walls.** What you put beside walls or a roof of the program yourself has its dimensions on the overview: axes of the posts, heights and, from three on, the distance of equal rafters or joists. If the plan needed a smaller scale for them, these dimensions are left out of the view concerned, and the sheet names the timbers without a dimension; a larger sheet helps. If they stand askew to the house, the sheet says that distances are shortened there; then select only these timbers and draw them by themselves with `plansheet`. Four or more boards that you laid close together on other timbers count as a layer and are left out of the plan of the framing. The program gives their number, and `layers=all` draws them as well.

**Dimensions of bores.** If you bore the timbers when they already lie together, take `plansheet truss.pdf bores=yes`<!-- frato: run -->. Every round bore that one looks straight into in a view gets a cross, and its middle stands in the lines of dimensions. For each diameter there is the number, such as “4× Ø14”, or “4× Ø50/14” with a counterbore for the washer. Hidden bores do not count: look from the other side or take a section. The isometric view and the plan of a house with walls do not dimension bores; a single view such as `views=front` helps there. If no view looks straight at a bore, the program says so. How deep a bore is stands on the part sheet.

**Lifting points stay clear.** No dimension and no text stands on the ring of a lifting point. If there is no room beside it, a thin line leads to the load.

**The part list** has a column “Remark” as soon as a timber on the plan has one, for example “exposed timber”. If the list does not fit beside the title block as a whole, as on A4 upright, it follows complete on a sheet of its own.

## Plans that stay in the drawing

`plansheet` writes a file, and with that the plan is done. If a line of dimensions should stand elsewhere, a number should go or the scale should be fixed, make the plan in the drawing. There it stays under its name and follows the timbers: when you move a post, the dimensions are right again. What you changed by hand stays as you wanted it. Example with the truss:

```
drawplan #1-4 name=Truss paper=a2
plancontents find=chain
shiftinplan front/chain/below up=-10
hideinplan front/overall/width
plansetup scale=25
printplan truss-plan.pdf
```

This makes a plan of the timbers 1 to 4, the first truss, and shows which dimensions stand in the lines of dimensions. Then the lower line of dimensions of the front view moves down by 10 mm, the dimension over the whole width disappears, the plan gets the scale 1:25 and is printed. Things always move in millimetres on the paper.

**Keys.** Everything on the plan has a key. The view stands in front, then what it is: `front/chain/below` is the lower line of dimensions of the view `front`, `front/name` its heading. `plancontents` names the keys, with `find` only some. Several are separated by blanks. With `front` alone you move the whole view together with its dimensions.

<!-- frato: table 1 -->
| Command | Effect |
|---|---|
| `plansetup view=section scale=10` | gives only this view a scale of its own |
| `plancopy name=Workshop` | makes a second plan, with all changes by hand |
| `showinplan front/overall/width drawing=2` | shows again what was hidden; without keys all of it |
| `resetinplan drawing=2 all=yes` | takes back all changes by hand on this plan; with keys instead of `all=yes` only those |
| `arrangeplan drawing=2` | lays the views out anew, at the largest scale that has room, or at the one you chose with `plansetup` |
| `plansetup drawing=2 scale=0` | leaves the scale to the program again |
| `planlist` | names all plans with number, paper, scale and changes |
| `printplan all.pdf all=yes` | prints all plans of the drawing into one PDF |
| `dropplan 2` | takes the plan out of the drawing again; the timbers stay |

If the drawing has only one plan, that one is always meant. With several you name the number from the list of plans with `drawing`. Everything can be taken back with `undo` and is saved with the drawing.

**Bolts, screws and steel parts.** A plan in the drawing shows fasteners as signs, also where they sit inside the wood. From the front a bolt is a circle with a cross, from the side an axis with one stroke for the head and two for the nut. From the front a screw is a cross alone, and from the side it has the tip of an arrow. A dowel is a filled circle, an empty hole an open one. Joist hangers, brackets and plates keep their shape, and plates in slots are dashed inside the wood. Beside it stands what it is: `6× M12×240`. If another timber lies before some of them, it says so: `5× M12×240, 2 covered`. Equal ones in a row on one timber share a label. A section only counts what it shows. Chains and overall sizes are those of the timber: heads, nuts and plates that stand out do not count.

On the right, among the properties of the plan, “Fasteners” has the way they are shown (symbols, true shape, not shown) and the distances (none, groups, each one). If you have chosen a bolt or its label on the plan, the way counts for all fasteners of its joint, so also for the other bolts and plates in it; the answer names them. If you type just “fasteners” or “bolts” while a plan is open, the program asks for the way first. “fasteners none” works in one line too. With points behind it “bolt” makes a bolt as always. With all values it goes like this:

```
plansetup fasteners=shape
plansetup view=section fasteners=none
plansetup fasteners=symbol fasteners_measured=groups
```

`shape` draws head and nut as they are, `symbol` the sign, `none` nothing. With `view` this counts for that view alone, with `things=front/fastener/j3` only for the whole of joint 3 in the front view. `plancontents find=fastener`<!-- frato: run --> shows which there are. With `fasteners_measured=groups` the first and the last fastener of each joint stand in a line of dimensions up to the ends of the timber, with `each` every single one. They are measured where you mark them: at the point where the axis goes into the timber, also for slanting screws. The line begins at an end that you can put a rule against, so with a tenon at the shoulder. Where you look along the fasteners, the distances to both edges are there too. If a distance is missing because something lies before it or the timber is at a slant to the view, the plan says so. The program does not check whether the distances are large enough. You move and hide the label like any other text. That goes for the whole row, also if screws are added there or go later. If something finds no room, the plan names it below the views and says what helps. For views of houses only the sum stands there: “Fasteners without a label: 133”. `plansheet` and `allplans` still draw fasteners true to shape and without text.

**Taking over a printed plan.** If you have printed a plan before with `plansheet`, `allplans` or `groundplan`, you need not make it again. `keepplan` takes it into the drawing with the same views:

```
plansheet rooftruss.pdf name=Rooftruss
keepplan Rooftruss
```

**Keeping a part sheet.** You can keep the sheet of a single timber as a plan too, and arrange it. Select the timber and click “Keep the sheet as a plan” in the properties at the right. To type it, name the timber or, if the sheet is printed already, its part number:

<!-- frato: given nummern purpose=production -->
```
drawplan parts=#1
partsheet #2 rafter.pdf
keepplan 1
```

The plan looks like the printed sheet. You can move chains, hide dimensions, place dimensions of your own and write remarks. If a long timber is drawn shortened, a dimension may go across the break: it says the true length. Which views there are, and what the program dimensions by itself, is given.

- **The sheet belongs to this timber**, not to its number. It is also for all timbers that look just the same, and says how many there are. If you change one of them, the sheet stays with the timber it was made for. Quantity and number follow, and a message says which one is no longer equal.
- **If you delete the timber**, the sheet goes over to an equal one, and the answer names it. What you had moved or hidden at the joints of the old timber then rests, and the plan says so. If there is no equal one left, the sheet waits until you undo the deletion.
- **What you move or hide hangs on its face of the wood.** It stays there when the notch gets deeper or moves, or when you turn the timber round. If the face is gone, the change rests, and the plan says so.
- **Scale and breaks stay**, even if the timber changes. If a notch comes into a break, that piece is drawn again, and the plan says so. If the timber gets longer than the sheet has room for, a message says so. `arrangeplan` lays the sheet out anew; your dimensions and texts stay.
- **Your own dimensions at birdsmouths and notches.** Pick a visible corner. If the answer names the cut, the dimension follows it when you move the notch or deepen it. This works at a slanting end cut too. The end cut follows a change of roof pitch. If the corner is gone or a turn leaves two possible corners, the dimension rests and the plan names the cut. Pick the intended corner again if it is visible. Old points and points without a clear corner do not follow the cut. Pick them again if needed.

**Keeping many part sheets at once.** If you keep several sheets in one step, they lie together in a plan set “Single parts”, ordered by part number. Each is called after number and name of the part, for example “12 Rafter”, and the name follows when you number anew. A name that you give yourself stays. In the window, “Keep as a plan” stands beside “Print …” for the part sheets too: it takes the chosen parts, or all of them if none is chosen. If you have printed the sheets already, `keepplan` keeps them all when you write “parts” behind it.

<!-- frato: given nummern purpose=production -->
```
partsheet parts.pdf
keepplan parts
planset set="Single parts" by_number=yes
planset set="Single parts" update=yes
```

When the house changes, the last line brings the set in line. In the window a right click on the set in the list of plans does it. New part numbers get a sheet in their place. Sheets whose part is gone go away, but only if you have done nothing on them by hand. The others stay, and the answer names them. Orientation alone does not keep a sheet when its timber is gone. Copies stay when timbers become equal. Portrait and landscape sheets stay apart if one differs from the automatic choice at the same scale. If different timbers share a number, number them again first, even if all have sheets. An order that you made by hand stays. If a set with most of the parts lacks sheets, the list of plans says so, and “Add” brings it in line. If new or changed parts have no number of their own yet, number them first: only then do they get a sheet. A drawing keeps 2000 plans at most; from 501 on FratoCAD 0.7.0 no longer opens it. If there are more parts, choose a storey or a group, or print the sheets with `partsheet`.

**The scale stays.** A plan in the drawing changes neither its scale nor its paper by itself, even if the part grows. If a view does not fit on the sheet any more, it is still drawn, and a message says which one runs over the edge.

**A wall stays a wall.** When the plan is made it is settled whether it shows a wall, a truss, a floor or a house. If nothing was selected, every timber that you draw later is on the plan too, and the views of the wall stay. Only when the wall itself is gone does the plan go by what is still there, and says so. If the wall has become a house, make a new plan for that. Without `name` the plan of a single wall is called like the wall.

**When a timber disappears.** If you delete a timber whose number you had moved, the plan says that a change finds nothing any more. It is kept and works again when you undo the deletion. If you do not need it any more, `resetinplan` with `lost=yes` drops just such changes and leaves the others. If you draw the timber anew, it is another one for the plan.

**Plans for a building permit** stay in the drawing together, as a plan set. How that works is written under [Plans for a building permit](#pläne-für-den-bauantrag). You can also put a set together yourself: `planset` joins plans, which are then numbered in their order and printed with one command. The sheet of a single part can be among them: its title block keeps the number of the part, and it is counted in the “2 / 4” of the other sheets.

**Not possible yet:** load plans cannot be kept in the drawing.

## Fastening the sheathing

Look squarely at the face you staple. In the plan properties beside **Fasteners**, set **Sheathing** to **Rows**. Include the sheets in the plan, not just the framing. For example:

<!-- frato: new -->
```
wall 0;0;0 1250;0;0 height=2500 side=left layers="panel 15 OSB; studs 160"
framing 1 top_plates=1
sheathing Wall 1 kind=staples size=1.8x65
drawplan views=front layers=all sheathing=rows
plansetup scale=20
plancontents find=fixing
```

The four edge rows and the one on the middle stud are thin dash-dot lines. A cross means a single place. Wider gaps mean work on site. Read the edge spacing first, then the field spacing. These are presets, not a proof. Each rule is written once per layer of an element. If the text mentions site work, the dot points to a site row. Hiding the last row hides the label too. Move it or hide it like a part number. You can hide a row but not move it. From the back or behind other parts the rows are not seen.

To switch them off again: `plansetup sheathing=none`<!-- frato: run -->. A new plan starts without rows unless you ask for them. Only a plan with rows needs file version 8 for them.

## Bringing views onto the plan

A plan is not bound to the views it was made with. You can add others, lay a section, show a place larger or keep only a piece of a view. In the window the buttons above the sheet do that, see below. By typing, with a wall as the example:

<!-- frato: new -->
```
wall 0;0 6000;0
window opening 1 1500 1200 1200
drawplan name=Wall paper=a2 views=front
planview top
planview section at=900;0;1000 of=front name=Crosscut
planview detail of=front from=500;0;-50 to=900;0;250 scale=5
planviewsetup Crosscut scale=10
arrangeplan paper=a1
```

The plan begins with the wall from the front. Then come the wall from above, a section at the place 900 and a detail of the foot at the scale 1:5. The section gets the scale 1:10, and everything is laid out anew on an A1 sheet.

**The place.** A new view goes to the first free place, never on top of another. If nothing is free, it lies to the right of the sheet and is not printed; the message names the next larger paper. `arrangeplan` lays everything out anew, with `paper` on a larger sheet too. Dimensions and numbers that you moved stay moved, and what stood in line stays in line.

**In line.** The top view stands below the front view, and each stud is exactly at the same place across in both. That stays so when the wall gets longer. If you move one of them to the right, the other goes along. `shiftinplan front right=20 in_line=no`<!-- frato: run --> moves only this one and unties it, `planviewsetup front in_line=yes`<!-- frato: run --> brings it back into line.

**Sections and details** get letters from one common row, and each keeps its own. If you take section A away, section B stays section B. In the view that a detail comes from there is a ring with its letter. Both hang on a timber: when you move the stud, the detail still shows its foot. When you move or turn the whole wall, the section goes along and stays square to it.

**When the wall stands askew.** A view from the front stays a view from the front, also when you turn the wall afterwards. The lengths are then drawn shorter than they are. The sheet says so, and so does the line above it. With `planview front`<!-- frato: run --> you add the wall as seen square to it. Notices also tell you when a view or a detail now shows the timber from another direction, or when no view can show the line of a section any more.

**When there is nothing left to see.** If all parts of a view are deleted, it vanishes from the sheet, and a notice names it. The plan stays. Undoing the deletion brings the view back. `parts=all` does not restore deleted parts.

<!-- frato: table 1 -->
| Command | Effect |
|---|---|
| `planviewsetup front from=1000;0;-200 to=3000;0;3000` | shows only this piece of the view; the line of dimensions then has only what lies in it. Its values still count from the end of the whole view, and a remark on the sheet says so |
| `planviewsetup front whole=yes` | shows the whole view again |
| `planviewsetup front dimensions=overall` | leaves only the overall dimensions; `none` leaves all out, `all` shows them again |
| `planviewsetup front hidden=yes numbers=no` | draws hidden edges and leaves the numbers out |
| `planviewsetup front parts=hide elements=#1` | hides part #1 in this view only |
| `planviewsetup front parts=all` | shows the parts hidden in this view with `hide` or `only` again. If none are hidden, the program refuses the line because nothing would change |
| `planviewsetup front name="Yard side"` | writes something else over the view; an empty name brings the usual one back |
| `dropplanview Crosscut` | takes the view off the plan |
| `planview isometric` | shows the wall slanting from above, without dimensions |

With `selected=yes` a new view shows the selected parts instead of those of the plan. So two walls stand on one sheet. The title block and the parts list still belong to the first. With `view=saved saved=Name`<!-- frato: pattern --> you bring a saved view of the model onto the plan. If a view leaves parts out, `planlist` says so. If two views have the same name, you type the key instead of the name; the message lists both.

## Working on a plan in the window

Plans that stay in the drawing are tabs below the model. A click on the tab shows the plan in the place of the model, white as on paper. The tab “Model” leads back. The `+` behind the plans makes a new one. A right click on the tab renames, copies, prints or deletes the plan. You find the same plans in the lists (F4), tab “Views”, “Plans” at the top. The sheets of a plan set get a tab only when you open them there.

By typing: `openplan`<!-- frato: window --> shows the next plan, with a name behind it that very one, and `model`<!-- frato: window --> leads back.

**Zooming and pushing.** The wheel zooms at the mouse. The middle or the right button pushes the sheet. The key for “show all” shows the whole sheet again.

**Choosing.** What lies under the mouse gets a frame. One click chooses the innermost thing, for example a dimension number. A second click at the same place chooses the chain it belongs to, a third one the whole view. With Ctrl you choose several. A frame from left to right takes what lies wholly inside; from right to left it also takes what it only touches. Esc lets go of everything.

**Moving.** Pull at what you have chosen. You need not choose a view first: just pull at its timbers. You draw a frame beside the timbers, or anywhere with Ctrl. A dimension chain takes its numbers along. A level chain goes only up and down, an upright one only to the right and left; numbers, texts and whole views go anywhere. When something comes into line with its like it catches, and a thin line shows at what. With Shift the way stays level or upright, with Alt nothing catches. The arrow keys move by 1 mm on the paper, with Shift by 10 mm. If you hold one down, that is a single step. The edges of timbers cannot be moved: they show the model.

**Hiding.** Del hides what is chosen. Dimensions you put there yourself are taken off the plan. The timber in the model stays. If nothing is chosen, the properties on the right list what is hidden on this plan. From there you bring it back, one by one or with “Bring all back”. If a whole view is hidden, only the view is in the list. If you have chosen something that was moved, a view too, you send it back to its own place there.

**Views.** The tools stand above the sheet on the right. In a narrow window you find all of them under “+ View”.

- “+ View” brings the parts onto the plan from another side. The new view is chosen at once, and you pull it where you want it. Your saved views are there too. If parts are selected in the model, the new view can show only those.
- “Section”: draw a line in a view, then click on the side that the section is to show. The line may begin above the timber and end below it.
- “Detail”: draw a rectangle around the place. It appears larger beside it, where there is room on the sheet; what you have put on the sheet yourself is not covered. If there is little, the program takes a smaller scale; if that is not enough either, it names the paper that has room. In a ground plan for a permit, a detail at 1:20 and larger shows the timbers and layers of the walls. It keeps them when the plan set is changed to closed walls, and a smaller one goes along. Under “+ View” there is a round one too.
- “Piece”: draw a rectangle around what is to be left of the view. If you have chosen a view, you can also pull at the eight handles of its frame. In the middle of a view you always move it.
- “Arrange anew” spreads all views over the sheet again. What stood in line stays in line.
- “Dimension” puts [heights and widths](#eine-ansicht-auf-einmal-bemaßen) into all elevations and sections. On a ground plan it measures along walls that stand askew. A right click on a view does it for that one only.

If you pull a view that stands in line with another, it keeps the line. If you pull harder, it comes loose. Name, scale, dimensions, numbers and hidden edges of the chosen view are set in the properties on the right. There you also take it off the plan. If you have chosen a timber, you leave it out of this view there.

**To the timber.** A double click on a part shows it in the model. On a dimension number or a chain it is no more than two clicks. If you change something there, the program draws the plan again, and what you moved or hid stays so. While it draws you see the old state and “being redrawn …” at the lower right.

Ctrl+Z takes the last step back on the plan too. Keys that work on the model do nothing here; the line at the bottom then says why. Like the Del key, `delete`<!-- frato: window --> acts on what you selected on the sheet. It removes your additions and hides generated views and dimensions. If nothing is selected, it asks you to click an item first. To change the timbers selected in the model, return to the model first or name the timbers with #. “All” and “selection” are not enough on a sheet. If something is selected on the sheet, `move`<!-- frato: window --> and `hide`<!-- frato: window --> tell you the word for the plan, for example `shiftinplan`<!-- frato: window -->. A new plan takes the parts that are chosen in the model, and says how many there were. If the program has something to say about the plan, it stands in one line above the sheet; a click on it shows everything.

## Dimensions of your own on the plan

The program dimensions a plan by itself. If you miss a dimension, you add it. Each point hangs on its timber, on a bore or where two edges cross: when you move a stud or the bore later, the number is right again.

### Dimension a view in one go

“Dimension” above the plan puts the heights from the ground to the ridge at the left and the widths with the openings below. In a section the widths measure the walls, on a carport the axes of the posts. Typed it is `measureview`, with `view=front` only for that view and with `what=heights` only for the heights. The dimensions are like those put there by hand: you pull, change and delete them. If a window moves, they go along. If you add a window, click “Dimension” again: it adds only what is missing. If you have taken a place out of a chain, it leaves that chain alone and tells you. If the sheet has no room, the answer names a paper size or scale with more room. Roof and dormer windows are counted but not dimensioned.

### Set single dimensions

**With the mouse.** Open the plan. While nothing is chosen, the properties on the right have the buttons “Dimension”, “Angle”, “Diameter” and “Height”.

1. Click “Dimension”, then one after the other the places you want to measure. The mouse catches at corners, middles and crossings, and at the middle of bores, where the sign is a circle with a cross. Beside the pointer stands what it caught: “Opening” or the name of the timber. At a window on a ground plan the opening goes before the frame; for the frame, zoom in and point exactly at it. With Alt nothing catches.
2. Press Enter.
3. Click where the dimension line should lie. Until then you see the line and the numbers as a preview.

If the line lies above or below the points, the program measures level, beside them upright. For “Diameter” and “Height” two clicks are enough: the place, and where the number stands. For “Angle” the line at the bottom says what the next point is and what Enter gives right now.

All points of a dimension lie in one view; only the dimension line may lie anywhere. A hollow diamond means that there is no timber here. Such a point stays where it is when the model changes. Esc first takes the points back, Esc once more ends it. If you change to another plan or undo something, you begin anew with the points.

Enter then puts the next dimension.

You can type as well: while a plan is open, “dimension”, “chain”, “angle” and “height” mean the plan and not the model.

**Changing.** Click the dimension or one of its numbers. White squares stand at its points. Pull one to another corner, and the dimension measures from there. You pull the dimension line like any other. On the right stand the values: text before and after the number, rounding, unit, and whether a chain shows single values or the running sum. Del takes the dimension off the plan. If only one of its numbers is chosen, Del hides that number.

**Changing a chain of the program.** Click the chain, then “Take out places …” on the right (or type `dropplaces`), and on the plan each place that should go. The white squares on the chain are the surest to hit. Two dimensions become one. “Add places …”, or `chaininplan` when you type, works the same way and does both: a click on a white square takes the place out. What you took out is marked with a circle there and comes back at the very same place. Esc ends it. This still holds when the wall gets longer.

**By typing.** Four studs on a sill, with a brace and a bore:

<!-- frato: new -->
```
beam 0;0;60 z2500 60x160 name=Stud
copy #1 @625;0;0 3
beam 0;0;0 x1935 160x60 name=Sill
beam 60;0;1200 625;0;2500 60x60 name=Brace
bore #1 30;0;1000 y 14
drawplan #1-6 name=Wall views=front paper=a2 bores=yes
dimensioninplan 0;0;60 625;0;60 1250;0;60 1875;0;60 through=900;0;-400 show=both
angleinplan 60;0;1200 625;0;2500 through=600;0;1400 against=level
diameterinplan 30;0;1000 through=-300;0;1200 before=Bolt
heightinplan 0;0;2560 through=-500;0;2560 before=Top
setinplan own/1 round=5
chaininplan own/1 drop=1250;0;60
plancontents find=own/1
removeinplan own/2 own/3
```

The points are those of the model. The first dimension shows 625 three times and above it the sum from the left: 0, 625, 1250, 1875. Then come the angle of the brace against the level, the diameter of the bore and the height above zero. After that the dimension is rounded to 5 mm and its third place is taken out. At last angle and diameter go off the plan again. `own/1` is the key of the first dimension of your own. If the plan shows several views, `view` says which one the dimension belongs to.

| Command | Values |
|---|---|
| `dimensioninplan` | `along`: `level`, `upright`, `straight` (from the first to the last point) or `square` (square to the edge through the first two points). `show`: `each` (single values), `running` (running sum) or `both`. `kind=overall` measures only from end to end |
| `angleinplan` | two points: an edge against the level (`against=level`) or the plumb line (`against=plumb`); three: the tip in the middle; four: two edges |
| `diameterinplan` | `kind=radius` writes the radius |
| `chaininplan` | `add` adds places, `drop` takes them out, also with a chain of the program: `front/chain/below` |
| `setinplan` | all values above; `point=2 to=625;0;0` puts the second point elsewhere |

**The number always comes from the model.** You cannot write over it. You can put a text before or after it, for example “approx.” or “top”.

**Rounding.** Rounding and unit count for one dimension or for the whole plan. Those of the plan stand on the right while nothing is chosen, or you type `plansetup round=1`<!-- frato: run -->. If a dimension has another unit than the plan, it stands behind the number: “300 cm”. Every value is rounded by itself. So the sum of a chain can differ from the whole by a few millimetres: rounded to 5 mm, 623 and 624 become 625 and 625, together 1250. The whole of 1247 becomes 1245. Both numbers are right by themselves, and the program adjusts neither to fit the other.

**What moves.** A corner or end of the timber follows a stretch or cut. Other points on the timber go along when you move or turn it, but stay in place when you cut it anew. If you change only the section, the point follows the nearer side and a point in the middle stays in the middle. If a joint takes away that side at the measured point, the point stays put. On a grid line a real corner or end of timber or steel comes first. Otherwise the point stays put, even if you move the grid.

**When a timber disappears.** A dimension point on the timber stays in place. The answer names the plan and the dimension. It gives the numbers before and after if they can be read without drawing the page again. If a point loses its hold but the number stays the same, you see it just once. If another point moves later and changes the number, the answer tells you then too. The dimension goes only if you delete all the parts its points hang on and no point is free. It rests if the bore or the edge it hangs on is gone, or is hidden in this view. If only its own bolt lies in front of it, the dimension stays, and just the diameter of the bore disappears. It never jumps to another bore. The plan says all of this. When you undo the deletion, everything is back.

**In elevations and sections** a point hangs on the sill or the head of an opening, on the foot or the top of a wall and on the faces of floor and roof, a single layer as well. If you measure a window from sill to head, the dimension stays at the window when that is moved or sits higher. A dimension from floor to floor grows when the floor gets thicker. If the edge of a floor recedes, its height still counts up to a metre past the edge. If the floor is out of sight, farther away or replaced by another one there, the point rests and the plan names the missing floor. On a slope, such as a roof or the top of a gable wall, a section measures the height where it cuts it. If it does not cut it any more, the dimension rests and the plan says so. The answer says what each point hangs on: “1 foot of wall 1; 2 sill of opening 1 in wall 1”. If you delete the window, the plan names what is missing. If you mirror the house, its walls become single timbers, and such dimensions rest.

With a point like this the drawing is saved as file version 8. FratoCAD 0.7.0 cannot open it: it could give the number of a deleted window to another one.

**Height marks on permit plans** count from the ±0.00 of the plan, which is the finished floor of the ground storey. On all other plans they count from height 0 of the drawing. On plans made with 0.7.0 the number changes if ±0.00 is not at height 0.

**Askew to the view.** A dimension shows what you see in the view. If a wall lies askew to it, that is shorter than the timber. The plan tells you and gives both numbers, for example “Dimension 3682, on the timber 4000”. The length on the timber also stands in the values of the dimension. Cut to that one.

**Not possible yet:** arc lengths and coordinates.

## Drawing and writing on the plan

To the left of the plan stands a bar with everything you can put on it: line, arrow, rectangle, circle, arc, cloud, face, text, note, height, north, scale bar, bolt, picture and symbol.

**In the view or on the sheet.** If you begin in a view, what you draw belongs to it. It then lies at its place on the building, goes along with the view and gets larger or smaller at another scale. Pens and letters stay the same. If you begin beside the views, it belongs to the sheet and stays there. When you take another paper, it keeps the distance to its corner. If something lies beside the paper, the plan says so.

**On the timber.** What you draw in a view holds on the timber below or beside it. When you move the stud, the bolt on it goes along. When you move the window, the cloud around it goes along. Form and size stay the same. A group goes along together. When you delete the timber, the drawing stays there and holds on the next one. On a ground plan it holds on the nearest wall, and in front of a window or a door on that opening.

**With the mouse.** Click “Line”, then the points. Enter or a double click ends it. A click on the first point closes the outline and ends it. Rectangle, circle and cloud are done after two clicks, the arc after three. You can also pull them open with the button pressed. Points catch at edges of the building, at lines of your own and otherwise at whole millimetres of the paper; with Alt nothing catches. Instead of clicking you type a length, and the line goes that far towards the mouse. Esc cancels.

**Text.** Click “Text”, then the place, and write. Shift+Enter begins a new line, Enter ends. A double click on a text opens it again.

**Note.** The first click says what the arrow points at, the second one where the text stands. The arrow hangs on the part: when you move the stud, arrow and text go along. When you delete it, the note disappears, and the plan says so. When you undo the deletion, it is back.

**Fields.** In texts and notes the program fills in what stands in braces and keeps it up to date:

| Field | Value |
|---|---|
| `{name}`, `{number}` | name and number of the plan |
| `{scale}` | the scale of the view, on the sheet that of the plan |
| `{date}`, `{project}` | as in the title block |
| `{part}`, `{size}`, `{length}`, `{material}` | only in a note: the part it points at |

A part without a name shows its number, such as `#5`. If the program does not know a field or it is empty, it stays as you typed it, and the plan says so.

**Changing.** What you have drawn is chosen at once. On the right you set the kind of line, pen, arrows, filling, letter height, alignment and frame. Pull a white square to put a point elsewhere. Del takes it off the plan. Everything is drawn black, faces also grey. Texts interrupt the lines below them.

**Groups.** Choose several things with Ctrl and click “Group” on the right. From then on one click takes all of them. A second click at the same place takes the one thing in it. “Take the group apart” separates them again.

**Copying.** Ctrl+C keeps what is chosen, Ctrl+V puts it in, beside it or on another plan at the same place of the building. If a point hung on a part, it hangs on it there too, if the other plan shows it. Otherwise it stands free at the same place, and the program says so. If you delete the original, the copy can no longer be put in.

**Symbols.** Choose what you need again and again and click “Keep as a symbol …”. The symbol is there for all drawings. You put it with “Symbol” in the bar. `deletesymbol` and its name delete it again. A bolt in a symbol still goes by the scale of the view: its diameter is the real one.

**Bolts that are not in the model.** “Bolt” in the bar only draws a fastener on the plan. The first click is its head, the second its other end. With Enter instead of the second click you look at its head and get an open circle. On the right you change it to a screw, dowel, nail or hole and set its diameter and text. The sign is thinner than that of a real fastener and counts in no list. If the bolt is to be on the parts list and the part sheets, put it into the model.

**By typing,** on the plan from above:

```
noteinplan 30;0;1000 through=-700;0;1500 "Stud {size}" end=dot
lineinplan 0;0;1250 1935;0;1250 like=centre arrows=both
shapeinplan 625;0;60 1250;0;1200 form=cloud
areainplan 60;0;60 625;0;60 625;0;400 60;0;400 fill=hatch spacing=2
textinplan 400;60 "Scale {scale}" on=sheet height=3.5 frame=yes
signinplan 400;45 kind=scale on=sheet
signinplan 1250;0;300 to=1400;0;300 kind=bolt diameter=16 text=M16
pictureinplan detail.png 400;80 on=sheet width=40
setinplan own/6 pen=0.5 dash=dashed
groupinplan own/9 own/10
orderinplan own/8 to=back
symbolsave "Scale with bar" group/1
symbolinplan "Scale with bar" 400;150 on=sheet
copyinplan own/5 right=0 up=30
```

What you draw goes on counting with your own dimensions: `own/5` is the note, `own/6` the line, `own/9` and `own/10` are text and bar. `group/1` means everything in the first group.

| Command | Values |
|---|---|
| all | `on`: `view` (points as in the model) or `sheet` (millimetres from the lower left corner of the sheet) |
| `lineinplan` | `closed=yes` closes the outline, `arrows`: `none`, `end`, `start` or `both` |
| `lineinplan`, `shapeinplan` | `like`: `cut`, `visible`, `edge`, `hidden`, `centre` or `dimension`, as the program itself draws; or `pen` (0.13, 0.18, 0.25, 0.35, 0.5, 0.7) and `dash` (`full`, `dashed`, `dash_dotted`, `dotted`) |
| `shapeinplan` | `form`: `rectangle`, `circle` (middle and a point on it), `arc` (three points) or `cloud` |
| `areainplan` | `fill`: `hatch`, `cross`, `grey` or `none`; `grey` from 0 (white) to 100 (black), `spacing`, `slope`, `border`. `into=own/8` cuts the outline out of that face |
| `textinplan`, `noteinplan` | `height` from 1.8 to 20 mm, `bold`, `frame`; for a text also `side` (`left`, `middle`, `right`) and `upright` |
| `signinplan` | `kind`: `north`, `scale`, `bolt`, `screw`, `dowel`, `nail` or `hole`. North comes from the project and needs a view from above. A fastener has `to` (its other end), `diameter` and `text`, the others have `size` |
| `pictureinplan` | PNG or JPEG up to 5 MB and 20 megapixels, together up to 50 MB |
| `copyinplan` | `to` is the number of the other plan from the `planlist` |

**Pictures** lie in the drawing; you do not need the file any more. PDF and SVG show them. In a DXF a frame stands in the place of each picture, and the program says so.

## Ground plans of the storeys

A ground plan is a level cut through a storey, 1000 above the floor. You put up the walls by it and check rooms, doors and windows. The button “groundplan” is on the tab “Evaluate”, group “Sheets”. An example in a new drawing:

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
wall 0;2500 8000;2500 build_up=inner
window opening 1 3000 2000 1200
door 5 3700
window opening=1
window opening=2
floor all
groundplan groundplan.pdf
```

Each storey gets a sheet. If the storeys have no names, every height on which walls stand counts as one. If only some parts have a storey, a message says what is on no ground plan because of that, for example a wall or the roof. If above a named storey there are only walls without one, the gables perhaps, this height gets a sheet too. The sheet shows:

- the walls in section with their layers. Timber that is cut is black, so you see every stud;
- walls that are lower than the cut, a knee wall for example, seen from above and without filling;
- doors standing open, with the arc of their swing. It is only on the plan if there is a door in the opening (`window opening=2`<!-- frato: pattern -->);
- at each opening width / height between the timbers, for example `2000 / 1200`<!-- frato: pattern -->, and at windows the height of the sill, `"sill 900"`<!-- frato: pattern -->;
- stairs with walking line, number of risers, rise and going. Two slanting strokes show where the cut meets them, the steps above it are dashed;
- openings in the floor on which the storey stands: the edge and, if you look through it, a cross and the size. If the stair comes up in it or a chimney stands in it, you see only the edge;
- the joists of the floor above, dashed. The program names loose horizontal beams between the cut and the underside of the floor instead of drawing them. This note is omitted when joists are turned off and on permit plans;
- each room with name and area. Under a roof thin dashed lines show where the clear height is 2 m and 1 m;
- dimensions outside on all four sides: on the inside the openings, then projections and recesses, outermost the whole length. They go to the outermost layer;
- dimensions inside: across the rooms with the place of each inner wall, and along each inner wall the place of its doors. If a wall ends freely in the room, its length stands beside it.

| Value | Meaning | Default |
|---|---|---|
| `path` | file: `.pdf`, `.svg` or `.dxf` | needed |
| `storey` | only this storey | all |
| `cut` | height of the cut above the floor, 200 to 3000 | 1000 |
| `beams` | draw the joists of the floor above | `yes` |
| `paper` | `a4` to `a0` | A3, or larger up to A1 so that the plan is 1:50 |
| `orientation` | how the paper lies: `landscape`, `upright` or `auto` | `auto`: upright if the scale gets larger that way, otherwise landscape |
| `units` | `mm` or `m`: metres, below 1 m centimetres | `mm` |
| `language` | `de` or `en` | language of the program |

**Metres and centimetres.** Plans for houses often do not have their dimensions in millimetres. With `units=m`, lengths from 1 m up stand in metres, shorter ones in centimetres, and millimetres that remain are raised: 2135 is “2.13⁵”, 885 is “88⁵”. The bottom of the sheet says how to read the dimensions. `permit` can do this too; the heights then have their millimetres as well. Lists, part sheets and the plans of `plansheet` and `allplans` stay in millimetres.

**Keeping the ground plan as a plan.** `groundplan` only prints. If you want to go on working on it, `keepgroundplan` puts it into the drawing, one for each storey. If something is chosen, only its storey is taken. In the window the command also comes up when you search for “groundplan”, and the list “Views” has the button “Ground plan”; “Keep as a plan” also stands beside the values of `groundplan` and always takes every storey. These ground plans stay single plans by intention and make up no set; if you want one, `planset` puts them together. With the house from above:

```
keepgroundplan
dimensioninplan 0;0;1000 3000;0;1000 5000;0;1000 through=2500;900;1000 along=level
window opening opening=1 position=3200
plancontents find=own/1
```

The dimension goes from the corner to the left and to the right jamb of the window: 3000 and 2000. Then the window moves by 200, and the plan says 3200 and 2000. Dimensions of your own hang on the wall here: on corners, faces and layers, on the jambs and the middle of an opening and on the axis of the wall. Middle and axis are not drawn, but the pointer catches there all the same. If the wall gets thicker on the outside, a dimension to its inner face stays as it was.

If you delete the window, a layer goes away or the wall now ends before that place, the point drops out of the dimension, and the plan says what is missing. If two points are left, it measures between them, otherwise the dimension rests. It never jumps to the next opening or layer. When the window comes back, so does the point. The message calls the dimension by its last numbers, for example “Dimension 3200 / 2000”.

If you turn the house, your own dimensions and the dimension lines you moved go along with their wall. After a quarter turn a level dimension is an upright one.

Texts you moved stay with their room, also when it gets another name. Their distance counts in the house and not on the paper: 18 mm at 1:50 are 9 mm at 1:100, so the text stays in its room. Everything else you move keeps its millimetres on the paper. If you take out the wall between two rooms, the change of the room that makes up more than half of the new one goes on. That of the other one waits, and the plan names the room.

If your storeys have no names, the plan stays with its walls all the same. If you draw a storey under it later, “Storey 1” in the title becomes “Storey 2”. If you named the plan yourself, your name stays.

If the floors of a storey lie at different heights, each wall is cut at the same height above its own foot. The sheet says so then.

**Walls at an angle.** A difference of just a millimetre in a diagonal can put a wall at an angle to the others. The ground plan names the wall and leaves out its dimension chain. Open the plan and click “Dimension” or type `measureview`. This works on permit plans too. The chain runs along the wall from outside corner to outside corner through the jambs. Between two rooms it goes inside a room. If a point cannot follow a corner closely enough, the chain measures from wall end to wall end instead. The answer tells you.

Move the door and the dimensions follow it. After adding a window, click “Dimension” again. A point you took out stays out. To get the whole chain back, delete it and dimension again.

### Plans for a building permit

The button “permit” beside it writes all plans of the house into one PDF file (with SVG and DXF one per sheet): four elevations, a long section, a cross-section and a ground plan of each storey. Several elevations go together on one sheet if there is room for them at the scale, and so do the sections and the ground plans. The elevations then follow a walk around the house: front, right, back, left. If each plan is to have its own sheet, add `sheets=single`. With the house from above:

```
permit permit.pdf ground=-300
permit elevations.pdf views=elevations scale=50
permit metres.pdf units=m
permit as-built.pdf views=sections,ground_plans walls=built
permit single.pdf sheets=single paper=a4 orientation=landscape
```

- **Elevations** show the finished house from outside: faces, windows, doors and roof, without numbers and hidden edges. The outermost battens are drawn as a closed face, because the boarding or the tiles go on them. On the right are the heights from ±0.00, the finished floor of the ground storey: floors (FFL), eaves, ridge and ground, without a roof the top. The pitch is there too. What is below the ground is dashed.
- **Sections** run along and across the ridge, through the stair if there is one, otherwise through the middle. They show clear heights and the thickness of floors and roof.
- **Walls, floors and roof** are closed areas with crossed lines in sections and ground plans, the sign for parts that are planned. For a roof without timbers a line in the section shows the roof surface. You see studs, sheets and layers with `walls=built`.
- **Ground plans** have three lines of dimensions outside: outermost the whole length, then all walls, inner ones too, then the openings. At each opening stands the height of the sill if it is not zero, in each room name and area. Roof windows and the windows of dormers are in the storey below them with size and lower edge, dashed if they are above the cut, and with them the walls of the dormer. Around the top storey runs the outline of the roof, dashed. The letters A and B show where the sections are.

**A hall or carport of single timbers:** even without walls and a roof made by the program, `permit` draws four elevations, a long section and a cross-section, with the heights of underside, top and ground. Here ±0.00 is height 0 of the drawing. The ground plan is cut 1000 above the lowest point and measures the posts: inside from axis to axis, outside over the outer faces. Slanting timbers are drawn but have no dimensions. How many there are, and how many posts begin only above the cut, stands at the bottom of the sheet. If the building stands at an angle, the elevations still look straight at its sides. If no post is cut there, there is no ground plan; `plansheet top.pdf views=top`<!-- frato: run --> draws the building from above.

At the bottom right is the foot for the building permit with content and sheet number. If there are several plans on one sheet, it says “Elevations”, “Sections” or “Ground plans”. The rest comes from `project`. If `north` says there where north is, the elevations are named by the points of the compass (“South elevation”), and the ground plans get a north arrow.

| Value | Meaning | Default |
|---|---|---|
| `path` | file: `.pdf`, `.svg` or `.dxf` | needed |
| `views` | only `elevations`, `sections` or `ground_plans` | all |
| `scale` | scale 1 to 20, 25, 50, 100 or 200 | 100 |
| `paper` | `a4` to `a0` | the smallest from A3 on that holds every plan; with `sheets=single` from A4 on |
| `orientation` | how the paper lies: `landscape`, `upright` or `auto` | `auto`: the way more fits on it, otherwise landscape |
| `sheets` | views on each sheet: `together` (as many as fit) or `single` (one) | `together` |
| `text` | height of the letters in mm, 1.8 to 5 | 2 |
| `ground` | height of the ground from ±0.00, negative below it | ±0.00 |
| `walls` | `closed`: walls, floors and roof as closed areas; `built`: with timbers and layers | `closed` |
| `units` | `mm` or `m`: metres, below 1 m centimetres | `mm` |
| `language` | `de` or `en` | language of the program |

**Working on the sheets.** Step by step this is under [The building permit as plans](bauantrag-plan.md). `permit` writes a file, and with that it is done. If you want to move a line of dimensions, hide something or write something on a sheet, make the plans in the drawing with “Keep as a plan” or with `permitplan`. It knows the same values and makes the same sheets:

```
permitplan name=Permit ground=-300
planlist
measureview drawing=2
printplan set.pdf set=Permit
permitplan set=Permit ground=-500
```

This makes a plan set, names its sheets with their numbers, puts [heights and widths](#eine-ansicht-auf-einmal-bemaßen) on the sheet with the elevations (here plan 2), prints all of them into one file and then puts the ground lower on all elevations and sections. Dimension the elevations only after the last change to the ground: the height mark follows the ground, but the chain does not. Each sheet is a plan like any other: you move, hide and dimension on it as described above, and it follows the house. When you move a window, elevation, section and ground plan are right again, and your changes stay. If you have printed the permit already, `keepplan` with the name of one of its plans takes the whole set into the drawing.

- **The division into sheets, paper and scale** stay as they were when the set was made. `arrangeplan` lays one sheet out anew.
- **The number of a sheet** is its place in the set, for example `2 / 4`. If a sheet comes or goes, all are counted anew. A number that you give yourself stays: `plansetup drawing=2 number=B-1`<!-- frato: run -->.
- **What is new in the house** never comes in by itself. If you build walls in the attic, the set says that its ground plan is missing. `permitplan set=Permit`<!-- frato: run --> adds it as a sheet of its own and leaves the others as they are.
- **What is gone** sleeps: if you delete a storey, its sheet says so, is not printed and does not count. If you bring the storey back with `undo`, the sheet is back too, with all changes.
- **On all sheets at once** `permitplan` with `set` changes the ground (`ground`), the height of the letters (`text`), the walls (`walls`) and the unit (`units`).

`planset` changes the set itself:

<!-- frato: table 1 -->
| Command | Effect |
|---|---|
| `planset set=Permit drawings=4,2,3` | orders its plans; name all of them, with their numbers from the list of plans |
| `planset set=Permit add=1` | takes another plan in, a workshop plan too |
| `planset set=Permit take=1` | takes it out again; the plan stays in the list of plans |
| `planset set=Permit name=Revision` | gives the set another name |
| `planset set=Revision delete=yes` | takes the set apart; with `plans=yes` its plans go as well |

### Naming rooms

You do not draw rooms: every area of at least 0.1 m² that walls close in is one. Without names they are called “Room 1”, “Room 2” and so on, from the lowest storey up, from front to back and from left to right.

```
room
room 1 Kitchen
room 2 name="Living and dining"
list rooms rooms.csv
groundplan groundplan.pdf
```

`room` alone lists all rooms with area and volume. Instead of the number you can also give a point in the room with `at=`. The name stays with its room, even if you move or rotate walls or the whole house. If you divide a room, the larger part keeps the name. If two rooms become one, the name of the larger stays, and a message gives the other one. An empty name takes it away.

**After replacing a partition**, check the names. Removing the wall gives a message naming the room that disappears. Putting the wall back can leave a room without a name. If the others have names, this room then counts as unheated by default. Name it again and check which rooms count as heated in the [envelope list](listen.md).

The area goes from wall to wall, with all layers. Stairs with more than three risers, openings in the floor, and chimneys and posts over 0.1 m² are taken off. Only free-standing upright posts starting at most 500 mm above the floor and reaching more than 1.50 m above it count. For a chimney the drawn one counts, otherwise its opening in the floor without the distance to the timber. The strip around it is floor. Under a roof the whole floor area counts; the room list divides it by height.

The volume is the clear space from the floor to the ceiling or to the underside of the rafters with their lining. Chimneys and thick posts are taken off, purlins, collar ties and girders are not. Over stairs and openings in the floor the space counts. It is measured from the top of the floor you have drawn in the room, otherwise from the foot of the walls. If a floor or roof is missing above more than a hundredth of the room, the volume stays empty. A message gives the open area and a place in it. It helps with planning and is no proof.

A timber-framed wall also closes a room, with or without infill. The room ends at the timber faces; door and window openings do not open it. If you ask for a room at a point and find none, the message names the gap, the wall in another storey, or the two ends of a missing side when it can. Gaps are named up to a metre, or under 60 cm where two rooms would be one. The model check reports the gaps and walls in another storey, not a missing whole side.

A roof space without knee walls is a room too: it reaches to where the roof meets the floor, at most to the eaves purlin. The gables may end up to 600 mm before that. If it stays open at the eaves, a message says so. Under a hipped roof you need no wall in the roof space at all, only a floor below it. The room ends where the floor ends. It is then called “Attic over EG” and is in the room list, but not in the ground plan.

A roof space that is nowhere higher than 1.50 m does not count as a room. If the greatest height exceeds 50 cm, a message shows it up to a maximum of 1.49 m.
