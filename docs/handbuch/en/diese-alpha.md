# This alpha

Check dimensions and quantities before cutting. The limits below include errors that can occur without warning.

## New since 0.9.0

FratoCAD 0.9.1 is an alpha release for Windows 10 and 11 (64-bit). The file format remains at version 9. Drawings saved in 0.9.0 or 0.9.1 open in either version.

- Roof openings stay on the selected slope and storey. Changing sides preserves the dormer rise. Dormer windows and roof lights are counted separately.
- Timber frame lines are preserved. Picking an opening selects the nearest face.
- A warning identifies any work by hand lost in an edit. Joints that cannot be read back are rejected.
- Countersinks clear the corners of the screw head and survive BTLx export. Two pockets forming a single seat on a hip rafter are read back together.
- Only outdated part sheets are reprinted. A note lists loose beams omitted above the cutting plane.
- Actual bearing determines whether walls and girders meet a floor edge.
- Room lists and loading plans reject unsupported filters instead of listing everything. Roof openings accept one positioning method at a time.
- Material weights stay with each drawing across multiple windows. Installer help links lead to the public project page.
- Order totals account for purchased sizes and flag missing prices.
- Heat loss calculations use active layers and the wall framing actually present.
- Clear height accounts for shortened beams. Notes and levels stay in their own views.
- Parts with different holes get separate positions. Hardware and cuts remain distinct in exports.
- A note reports the gap at the end of a partition after a move.
- Security: program libraries are loaded only from Windows and the program folder. Drawing files that claim implausible sizes are refused before they are read, and text in CSV tables is not taken for a formula by spreadsheet programs. The update is recommended for every installation.

## New since 0.8.0

FratoCAD 0.9.0 is an alpha version for Windows 10 and 11 (64-bit). The version is shown in the window title. If it is missing there, an older version is running.

**Installation:** The manual is included as `Handbuch.html` and `Manual.html`. The program is not signed for Windows. If SmartScreen says “Windows protected your PC”, choose “More info”, then “Run anyway”. If Smart App Control in Windows 11 blocks the unsigned program, it cannot be started. Smart App Control allows no exception for individual programs.

**Alterations and existing buildings**

- **Existing work, demolition and new work:** `existing` and `demolish` mark whole walls, floors, roofs, stairs or single parts. Only the alteration floor plan shows existing work in grey, demolition in dashed yellow and new work in red. Permit plans can show the building before or after the work, or the alterations ([bauantrag-plan.md](bauantrag-plan.md#bestand-abbruch-und-neubau)).
- **Lists for alterations:** Orders, material costs, cutting and loading count only new work. Select existing timbers explicitly for BTLx. Messages summarise omissions.
- **Solid walls** of masonry or concrete, with plaster and insulation. Net area and volume are in the production list ([waende.md](waende.md)).
- **Sloping floors:** `floor` and `floordata` take the measured heights of the corners with `heights`. The answer gives slope and deviations.
- **Ceiling at the collar ties:** With `ceiling=collar` in `rooflayers` the room ends at the level lining. The section also shows the roof above.

**Work by hand on the timber**

- **New bores, screws and notches** on plates, joists, rafters and battens keep their position in the building when the timber changes length. Bores in studs follow the nearer end.
- **Reference:** The properties of a piece of work show what it belongs to, for example “free”, “timber end” or “opening 1”. Where available, changing the reference to or from a timber end leaves the work in place. Open-ended steps stay at the end.
- **Changes to spacing or dimensions:** Work by hand stays with its rafter, joist, stud or batten when the spacing or starting side changes. The same applies to changes in overhang, roof pitch or wall height. If a timber disappears, the program names the work. Run `clash` afterwards: work that no longer fits a much shorter timber is not always reported immediately.
- **Changing several joints at once,** if they are of the same kind. If one of them cannot be changed, all stay as they are ([verbindungen.md](verbindungen.md)).
- **Sheets on all walls** can be fastened at once. The program names walls without that layer.
- **Headers in new roofs** at roof windows, chimneys and dormers get screws where possible. The program reports missing connections. Screws into end grain need approval for that use.

**Program and workshop**

- **New versions:** Once a day the program checks on GitHub whether FratoCAD/FratoCAD holds a new version, and reports it with number, date and “What is new”. No installer is downloaded or started without consent. With the installer: “Load”, then “Install now”; the program checks the project’s signature first. The version without installation only leads to the download page. The request sends only the name “FratoCAD”, nothing about the user or drawings; as with any request, GitHub sees the IP address. As long as no version is published there, the check finds nothing.
- **Switch off the check:** In settings (Ctrl+,), under “About FratoCAD”, turn off “Look for new versions” or enter `versioncheck no`. `newversion` checks immediately ([erste-schritte.md](erste-schritte.md#neue-versionen)).
- **Shared folder:** Materials, details, presets and drawing templates can be shared in the workshop ([wiederverwenden.md](wiederverwenden.md#was-die-werkstatt-gemeinsam-nutzt)). Prices are shared only on explicit request.
- **The top right** holds search, help, lists, properties and settings. An indicator appears when AI access is enabled. Manual, lessons, example, AI access and new versions are under Help.
- **The first start** follows Windows for light or dark colours and uses German on a German system, English otherwise. Existing settings stay. Under “Background and colours” there is “as Windows” ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **New program icon** and new start picture. More room for the labels of the tool bar on small screens.

**What works differently from 0.8.0**

- **Files:** Drawings from 0.2.0 to 0.8.0 can be opened. Keep a copy before editing in 0.9.0 if work is to continue in 0.8.0. Even a new roof, floor, bore or part marked as existing can require file version 9, which 0.8.0 cannot open.
- **When a timber changed length** in 0.8.0, the work described above could move with the end. When the whole wall, floor or roof is moved or turned, the work still moves with it in 0.9.0.
- **Chamfers and notches over the whole length** keep both ends.
- **Angled cuts and steps** stay at their end of the timber or at their opening, even if the timber is divided. Cuts that are lost in the process are named.
- **Plans from older drawings:** Once after opening, nearly all element and section plans from 0.8.0 and older count as out of date, even if nothing in the drawing was changed. For prints, the program may say that it is unknown whether they still match. `renewplans` draws them again; for the building permit and the load sheets use `permit` and `loadsheets`.
- **Headers in older roofs** remain unconnected. For new openings the program gives the number of headers without joints and the command to connect them.
- **U-value of walls:** The timber share follows the wall ends as built. For walls that run through a corner the U-value changes slightly.
- **Lists and BTLx** say by kind and number what they leave out, with examples. BTLx counts only parts that are in the file.
- **Element plans** show lifting points, weight and centre of gravity for undivided walls and floors too.

**Check older drawings**

Reopening a drawing repairs nothing. First check the affected timbers and correct them where necessary. Then export the lists (including roof and insulation lists), plans and BTLx files again.

- **Bores in rafters** could slip if a chimney or roof window was added there later. Bores set in 0.9.0 keep their place.
- **Removed openings:** Cuts and steps on the divided timbers could then shorten the whole timber.
- **Counter battens on roof slopes over 5 m long** could lose up to 85 cm if they had been shortened at the joint and the rafters at the eaves, and the roof was recalculated after opening the drawing again.
- **Roof list:** Loose pieces outside the slope are named with their length but not counted. Only the part of a purlin that lies within the slope is deducted from the membrane.
- **Hip rafters at a very short ridge** could be too short, by up to 9 cm in the roofs checked. Opening the drawing does not change the length, only an edit of the roof does.
- **Timbers of which nothing is left after the cuts** were in the BTLx file at full length. BTLx, STEP and IFC now leave them out and name them with number and reason.

**Other fixes in 0.9.0**

- **Rafters and joists sawn apart:** If the piece with the original number is deleted, the rest takes its place and keeps its joints. If the drawing is opened again between sawing and deleting, the rest stays a loose timber.
- **Work by hand beside openings and at wall ends:** When the sill height, the place of the opening, the bottom plate or the top plate changes, steps, cuts and bores on short studs and battens keep their size and place. If the timber goes, they are named.
- **Wall plate without bearing:** `clash` also checks walls slightly out of line and walls built after the roof. For partial bearing it gives the length without support, for a difference in height the gap.
- **Sloping floors:** Sheets and layers end at the outline. For floors drawn on a slope from the start, check the junctions with the walls with `clash`.
- **Walls at different base heights:** The program reports uncut walls that overlap and suggests a remedy.
- **Load sheets** for the full load plan list elements not assigned to a load.
- **Building permit:** After a preset section is replaced, the floor plan shows the current sections and their letters. Even for closely spaced sections, each letter sits on its own line.
- **Sections and details:** If a section or detail loses its last reference timber, the program reports that the view has been dropped.
- **New rafters:** Check for missing screws and birdsmouths. The program reports gaps it detects from the pattern of nearby joints.
- **Moving a wall:** If the floor above stays where it is or there is no floor below, the program names the part.
- **Dividing:** If a division is skipped because no piece would be left, its position is named as well.
- **Bolts and screws in the list of joints:** After a change it names the timbers they really pass through.
- **Rectangular sheets drawn at an angle** count as a standard size in the panel list if their width fits. After mirroring or dissolving a wall, the note counts workshop and site separately.
- **Slotted holes:** `clash` also names slotted holes that leave too little timber at their ends.
- **Staples at very steep sheet edges** no longer stand too close together; list, plan and BTLx agree.
- **Imported steel** without a catalogue profile counts in the order with its measured volume and price, provided its material is set up as steel; otherwise the part is named with its number.
- **Insulation list:** The number of pieces stays the same when the house is turned.
- **Weights and loads:** Sawn timbers and parts that belong only partly to an assembly count once. What is on no load is named with number and weight.
- **Envelope:** Overlapping ceiling and floor areas count once and are named with size and place. Strips under framed partitions, missing before, are counted.
- **List of rooms:** If loose panels form the ceiling of a room, they are named with their numbers; volume and clear height then stay empty. Walls with a sloping upper edge no longer get a nominal height.
- **Assemblies:** Parts that belong to no assembly are named with number and weight.
- **Elevations:** A dimension square to the roof slope keeps its reference when the section or the pitch changes. Part sheets say so if the face of a manual change is gone.
- **Paired ties:** If a change costs them their bolts or their bearing, the side, station, bolt and gap are named.
- **Older drawings:** Floors with more insulation than fits between the joists are named on opening.
- **Element sheets:** For houses turned at an angle, the title block now gives the size of the element, not its extent in plan.
- **Custom materials** from the shared folder also apply after opening the drawing again. Entries in the drawing and the profile take precedence.
- **Performance:** Running `clash` on many joined timbers and exporting individual storey plans are faster.

## New since 0.7.0

**Measuring, turning and selecting**

- **Measure an angle:** Type `protractor` and click two edges or faces. The angle appears on the model. To rotate a part, click an edge as the axis instead of choosing X, Y or Z.
- **Tip or turn over:** `tip` turns the timber through 90°, `turn over` through 180°. In the preview, O turns it another 90°. Press Enter to accept the position. A timber can also be tipped over an edge.
- **Stretching up to a point,** in length, width and height ([konstruieren.md](konstruieren.md#strecken-länger-breiter-höher)).
- **Views:** Right-click the tab of a saved view to rename or delete it. Selected parts can remain visible when the view changes, even if they do not belong to the new view. Choose the colours under “Colours of the axes”. A selected timber also shows its own axes.
- **Select matching parts:** Under “View” → “Select” → “by attribute”, narrow the choice by material, section, length range or storey. Check the hatched parts, then press Enter.
- **After a cut** stretching and `trim` now go by the visible end. Before, stretching went by the end as drawn.
- **Search:** Press Ctrl+Space to find a command by its word on the command line. To draw another partition wall, for example, press Enter on the empty line and give the new points.

**From site measurements to plans**

- **Existing buildings:** Draw the [outline of a room](waende.md#einen-raum-nach-aufmaß-zeichnen) from wall lengths and diagonals. Half-timbered walls can now enclose rooms too; in older drawings such rooms therefore appear in the room list for the first time.
- **Energy:** Mark the heated rooms. The list of building parts gives the area, orientation and U-value of each part. Enter any known U-values. If substantial areas of floor or ceiling are missing, the program lists the gaps instead of giving a total. [Heat loss and heating load](listen.md#wärmeverlust-und-heizlast-schätzen) are estimates, not proof of compliance.
- **Heat loss:** Platforms, doubled floors and half-timbered inner walls that go round a corner count only once. If an area or a U-value is missing, the program names the part and gives no total. This also applies to half-timbered walls between warm and cold: no U-value can be entered for them yet. Compare the areas with the section.
- **Lower annexe against a house wall:** Only what the annexe really covers counts as wall to the annexe. The rest counts as outside wall, with the windows and doors in it.
- **Plans:** Dimension a whole elevation or section in one go. Even a full chain of dimensions survives saving and reopening after a post is replaced. Attach manual dimensions to birdsmouths, notches and end cuts. To show rows of fasteners, include the sheets in the plan and set “Sheathing” to “Rows”. Part sheets come as a set, and the sheets of a building permit can be dragged into order ([zeichnungen.md](zeichnungen.md)).

- **Slanting walls on the ground plan:** “Dimension” now puts a line of dimensions along walls that stand at an angle to the others too ([zeichnungen.md](zeichnungen.md)).

**Walls and roofs**

- **The first timber:** `beam` asks for length and direction. Press Enter at the first point to start at the origin. Open a stud’s properties to go to its wall.
- **“copy (Ctrl+C)” and “paste (Ctrl+V)”** are now the names of the clipboard buttons. The button for a whole file is called “insert drawing” ([wiederverwenden.md](wiederverwenden.md)).
- **`trim`:** The clicked piece stays. “to visible length” in the properties shortens a timber that was cut off only as far as its joints allow ([konstruieren.md](konstruieren.md#durchschneiden-verschweißen-kappen)).
- **Middle purlins and the ridge board** can be given with `roof` straight away ([waende.md](waende.md)).
- **Collar ties and paired ties** can go on every other pair of rafters, for example ([waende.md](waende.md)).
- **Usual sizes** are set once: stairs, railings, panel thickness and the diameters of bolts, dowels and screws ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **Walls made higher, lower or moved:** If the roof or the floor does not follow, the program says how large the gap or the overlap is. Where the remedy is clear, it names the line that puts it right.
- **Moving the stair opening:** If it keeps its size, the stair and the guardrail go along, if there is room ([treppen.md](treppen.md)). If the stair is moved, the opening stays, and the program gives the line that moves it too. To put the guardrail around the opening again after that, enter `guardraildata`, the number of the guardrail and `from_stair=yes` on one line.
- **Wooden pegs** stay if their joint survives a change to the roof or the timber-framed wall. They are in the hardware list ([verbindungen.md](verbindungen.md#holznägel)).
- **Opening a drawing:** The house appears sooner. Some timbers may appear without their cuts until the program finishes calculating them.

**What works differently from 0.7.0**

- **Files:** Keep a copy for 0.7.0. Even marking a room as unheated, a U-value typed by hand, a new wooden peg, certain dimensions on plans or a 501st plan can require file version 8. Then 0.7.0 no longer opens the file and says so.

<!-- frato: drawing kippen -->
<!-- frato: given balken 0;0;0 x3000 80x200 -->

- **Quarter turn:** Without an angle, `turn over` used to turn by 90°. For that use `tip` or Shift+O now ([konstruieren.md](konstruieren.md#hölzer-kippen-und-wenden)).
- **Up to 0.7.0 the German word for `tip` meant `rotate`.** Now it tips a timber about its long axis. To turn a timber by 30° about the X axis, do not type `tip #1 x 30`<!-- frato: refused --> but `rotate #1 x 30`<!-- frato: run -->.
- **Wall:** If only a length follows the starting point, the program now asks for the direction.
- **Lengths such as “2.400”:** In the English window this means 2.4 mm. For 2400 mm type 2400. Only the German window asks which is meant, and not everywhere.
- **Values without a name mean something else behind the height of `roof`.** Middle purlins, width, height and spacing of the rafters come there now. Up to 0.7.0 it was the rafter depth above the plate, and only then the rafters. In an old line with “… 2600 160 80 200 800”, 160 was the depth above the plate. The program now reads the 160 as the top level of a middle purlin. With the wall plate at 2600 mm this lies below the roof, so the purlin is left out with a message. Add the name: `roof 0;0 8000;0 8000;6000 0;6000 gable 38 500 400 2600 above_plate=160 rafter_width=80 rafter_height=200 spacing=800`<!-- frato: run -->.
- **Weights on element plans** are rounded up to whole kilograms. The element list shows transport dimensions in whole millimetres, rounded up.
- **Area of a room:** If no chimney is drawn, its opening in the floor of the room is taken off only if it is larger than 0.10 m² without the safety distance.
- **“Hand out”** comes first on the tab “Evaluate”: parts list, order list, sheets, plans and BTLx ([listen.md](listen.md)).
- **Levels on permit plans** now refer to ±0.00 on the plan instead of elevation 0 in the drawing. The numbers change if the finished ground floor is higher or lower.
- **Part numbers:** If two parts become identical after an edit, `number` keeps their different numbers and says so. Use `keep=no` to combine them, except for numbers assigned by hand.
- **Order list:** Sheets with an allowance count at the area ordered. The price may go up. IFC now gives volumes in m³ instead of mm³.
- **The length in the BTLx file** is now that of the part list, for timbers that are drawn longer as well. Up to 0.7.0 it was the length as drawn ([austausch.md](austausch.md#btlx-ausgeben)).
- **100 more materials.** S355 now has its own steel row instead of S235 (both 7850 kg/m³). Edited entries stay as they are. A name typed freely can now match a specific row instead of a general one. Check weights and U-values in older drawings. [What changes](#baustoffe-und-alte-zeichnungen).

<!-- frato: drawing main -->

**What to check again from 0.7.0**

- **Blind holes:** If the start lay inside the timber, the hole could begin up to 10 mm before that point. Check the wood that should remain in front of the hole. Export the BTLx file again.
- **Walls made longer:** The sill could be too short in BTLx. Check the ends, cuts made by hand and screws. Export this file again too.
- **Half-timbered walls with posts placed by hand** became loose timbers when the drawing was saved and opened again. They now stay walls that can be edited. In a drawing from 0.7.0 the wall is back if the drawing has not been saved again after opening. Otherwise use an older copy.
- **Rotated houses:** A rafter could be missing on each side of the roof. Check the number of rafters on each side. If the program restores missing rafters when it recalculates the roof, it says so.
- **Rafters changed by hand:** With a new roof pitch they left the plane of the roof, and their birdsmouths were too deep or missing. In such a roof, check these rafters and export the BTLx file again.
- **Rafters and joists sawn apart:** If a piece of one had been deleted and the house changed after that, ties, birdsmouths, joist hangers and tenons at the rest could vanish without a message. Headers could become too short by the length of the tenon. Check such places and export the BTLx file again.
- **Doors, stairs and a new division into elements after work by hand:** If a sill, a top plate or a joist had been shortened or sawn before, two timbers could lie on top of each other there, both in the list and in the BTLx file. `clash` shows them. The program now refuses such a change, names the timber and says how to go on.
- **Screws at timbers sawn apart:** A screw with automatic length could grow into the next piece, to more than a metre. Check the hardware list.
- **Hipped roof:** A steep hip rafter could project below the wall plate. Check this on old hipped roofs.
- **Purlins and ties that were deleted or left out** could leave empty pockets in the brick gable, hold inner walls too low and shorten the inner lining. That is mended. Opening a drawing alone does not change old walls, though. Check them.
- **Sheets:** Pressing Delete on a plan could remove selected timbers from the model. It no longer does. If timber is missing, compare the drawing with an older copy.
- **Plans after edits:** When a timber was split, the new piece could be missing from a plan of selected parts. Both pieces now stay on the plan. Adding a cellar no longer shifts the ground plan to the wrong storey.
- **Levels in a section:** After a floor was moved, a dimension could still give its height although the floor was no longer there. The section now stops showing a level there and names the missing floor. Check sections from 0.7.0.
- **Building permit:** Eaves height, ridge height and pitch could be wrong when the sides of a roof differ. Print such plans again.
- **New section of a timber:** If only the section changes, dimensions on the side faces follow. On plans from 0.7.0 check the dimensions on chamfered timbers and rectangular hollow sections. Set them again if the program points them out.
- **Chimney at the edge of its opening:** The area of the room stays the same when the house is turned by 180°.
- **Longitudinal and cross section:** In a building made only of single timbers the longitudinal section now follows the ridge if the rafters show its direction. Otherwise the longer side of the building counts. If the ridge runs parallel to the short side, old sections can turn when they are redrawn. Check manual dimensions on them. Set changed and missing ones again.
- **Crane weights:** With several walls in one assembly, each counted the weight of the others as well. With one assembly inside another, timbers could be missing, and the element was heavier than stated. Auxiliary timbers no longer count and no longer get a lifting point. Print the crane list and the loading plan again.
- **Stairs after raising the floor above:** The run of the stair changed without a message. Check whether the stair still ends at the edge of the floor. The program now states the old and the new run.
- **Recovery:** If the graphics card stops responding, the program tries to save the work. If it says that the drawing is safe, open the copy with “Restart” or at the next start.

## New since 0.6.0

**What works differently from before:**

- **Drawings with plans, rules for sheets or screws, new tenons on slanting timbers, or sheets that lap over the joint on the inside** cannot be opened in 0.6.0 any more. That goes for new braces, carports and timber-framed walls too. 0.7.0 still opens older drawings, and what is in them keeps its shape.
- **Tenons on slanting timbers** now end parallel to the other timber, and the mortise is equally deep everywhere. At a mortise the part sheet names depth, angles and length ([verbindungen.md](verbindungen.md#zapfen)).
- **No weight without a density.** If a material is not in the list of materials, or a part has none, its weight stays empty instead of being guessed with 420 kg/m³. Below the list stands what the total leaves out. An element with such a part has no lifting points until the density is entered ([kran.md](kran.md#wenn-ein-gewicht-nicht-bekannt-ist)).
- **Elements weigh more than before** if there is insulation between the battens of floors and roofs. It was missing. Dormers are not counted and are named.
- **Reinforced concrete counts as concrete.** Before, the program took the density of steel for it. Parts of this material weigh about a third in lists now.
- **New single timbers are C24 in the window** unless something else is given. `material=none` leaves it out.
- **U-value of a floor:** if it is not said what lies between the joists, their layer does not count, and the answer says so.
- **Rooms with a floor higher than the foot of the walls** are measured from its top now. Clear height, areas by height and the lines at 1 m and 2 m on the ground plan change there.
- **`cutting` takes loose numbers as stock lengths:** `cutting 4000 5000 6000`<!-- frato: pattern -->. Give the saw cut and the trims by name ([listen.md](listen.md#zuschnittplan)).
- **More nails and staples at slanting sheet edges and hip rafters:** the program now sets a row of its own there, in old drawings too. Numbers, lists and BTLx files change. If the roof is divided, the nails into the hip rafters count for the building site ([waende.md](waende.md#platten-befestigen)).
- **Commands that join timbers no longer remember values** from the last time, such as depth, offset or diameter. Say them each time, or set usual values. Sizes of beams, walls and roofs are still remembered.
- **Running metres** in the order list and in custom lists now count boards too ([listen.md](listen.md)).
- **Some values mean something else when they are typed with their German names;** with the English ones nothing changes. Meant are `batten_width` and `batten_length` (the battens, not the sheets), `window=2` with `windowoutside` and `windowinside` (window 2), `joint=1`, `opening=1`, `dormer=1` and `girder=1` (number 1, and nothing is removed; `yes` does that), `roof=2` with `roofdata` (the roof, not the pitch), and `height` of a carport (the clear height from 1000 on).

**What is new:**

- **Plans belong to the drawing.** They stand as tabs beside the model and are saved with it. When the timber changes, the plan is right again, and what was changed by hand stays ([zeichnungen.md](zeichnungen.md#pläne-die-in-der-zeichnung-bleiben)).
- **Working on the plan:** move or hide lines of dimensions, numbers, texts and whole views with the mouse, set manual dimensions that hang on the timber, fetch sections and details, draw and write ([zeichnungen.md](zeichnungen.md#einen-plan-im-fenster-bearbeiten)).
- **Screws, bolts and plates on plans** with signs and labels, and with their spacings if wanted.
- **A ground plan for each storey** that can be worked on further. Dimensions hang on the wall, the layer or the opening, texts stay with their room ([zeichnungen.md](zeichnungen.md#grundrisse-der-geschosse)).
- **The plans for a permit as a set:** `permitplan` makes the sheets of a permit in the drawing. They stay together, follow the house, count their own numbers and can be worked on by hand. If something is added to the house, the set says which sheet is missing. “Keep as a plan” stands beside “Print …”, and in the list of plans the sheets can be put in order with the mouse ([bauantrag-plan.md](bauantrag-plan.md)).
- **Keeping sheets of single parts:** choose a timber and click “Keep the sheet as a plan” on the right. On the sheet, lines of dimensions can be moved, values hidden and notes written. It holds for all equal timbers, and the changes stay with their face ([zeichnungen.md](zeichnungen.md#pläne-die-in-der-zeichnung-bleiben)).
- **Fastening sheets:** say once with what and at what spacing, and the program lays staples, nails or screws on the timbers behind and counts them ([waende.md](waende.md#platten-befestigen)).
- **Screwing elements together.** Here too, say once how. The program sets the screws at corners, joints and tees, and they follow the wall. The sheets can lap over the joint on the inside ([detail groups](detailgruppen.md#elemente-verschrauben)).
- **Fixing batten beside the bottom plate:** where a new wall stands on a timber floor, a timber of 60 x 60 lies beside it on the raw floor on the inside, screwed to the floor and to the plate ([detail groups](detailgruppen.md#das-anschlagholz-neben-der-schwelle)).
- **Practise in the program:** three lessons lead step by step through a frame, a carport and a small house ([erste-schritte.md](erste-schritte.md)).
- **Setting usual values once:** walls, floors, roofs, the largest element, material, tenons, wooden pegs and braces. New things begin with them, what is drawn does not change ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **Insulation and membranes** as a list to order ([listen.md](listen.md#dämmung-und-folien-bestellen)).
- **Volume of rooms:** `room` and the list of rooms also give the clear volume of each room up to the floor or roof above it ([zeichnungen.md](zeichnungen.md)).
- **A pattern for each material:** masonry shows courses and joints, and insulation, concrete, gypsum board and plywood look like what they are. `picture grain=20` sets how strong it is ([baugruppen-ansichten.md](baugruppen-ansichten.md#schön-oder-einfach)).
- **Boards of facade and roof** stand in the cutting plan and in the order list, by the metre, with running metres and area ([listen.md](listen.md#zuschnittplan)).
- **Release several joints at once** (`release 97-104;110`<!-- frato: pattern -->), select timbers by name (`select name="Ridge purlin"`<!-- frato: pattern -->) and close all messages with Esc. If a screw does not fit, the program names the usual length that does.
- **Drawing with an AI assistant:** an instruction ready to copy, so that it builds houses of walls, floors and roofs instead of loose timbers ([ki-zugang.md](ki-zugang.md)).
- **Preview while drawing:** a beam shows already while typing and clicking where it will lie and on which side.
- **Bores and screws stay** when a wall, a floor or a roof changes. Before, some of them went with the old timber.
- **Messages in the window stand still,** and none gets lost when several come at once.
- **At the first start** it is said once what the program is for.

## New since 0.5.0

**What works differently from before:**

- **Drawings with some of the new joints** cannot be opened in 0.5.0 any more: bridle joint, head, edge profile, rounded tenons, slotted holes, slanting hooked scarf, splices with `step`, `wedge` or `face_clearance`, mitre with a gap, and laps with `back_cut` or a clearance of their own at the sides. The same goes for drawings with dimensions in the model, a text before the numbers of assemblies, or custom fields that fill themselves. If 0.6.0 saved them, 0.5.0 still opens them but leaves these out; after saving there, they are lost. 0.6.0 still opens older drawings.
- **In the tool bars** more buttons than before stand under “more”: those that are used less often.
- **In the cutting plan** steel stands apart, with its own sum and its own waste ([listen.md](listen.md#zuschnittplan)).
- **In a low list drawer** storey, group, view and the other filters are behind the button “Filter …”. It names what is chosen.
- **Equal assemblies** get one number, also when they stand turned. Numbers that are there already stay. `check` with `assemblies` names those that no longer fit.

**What is new:**

- **New joints:** bridle joint, loose tongue and rebate between panels, mitre, corner and T as a flush lap, hooked scarf with wedges, rounded tenons and slotted holes. `pegs` puts wooden pegs through the tenons ([verbindungen.md](verbindungen.md#holznägel)).
- **Chamfers, edge profiles and heads** on beams, purlins and rafters ([verbindungen.md](verbindungen.md#fase)).
- **Steel beams** of the usual sections, with their weight in the lists ([konstruieren.md](konstruieren.md#stahlträger)).
- **Changing timbers faster:** align them flush, lengthen them up to a face, tip them from edge to flat, cut them up into equal parts, copy them together with their joints to other timbers ([konstruieren.md](konstruieren.md#ausrichten-bündig-oder-dagegen)).
- **Panel and work plane through three points,** snapping to the middle of a face, timbers along construction lines and measuring an angle ([konstruieren.md](konstruieren.md#punkte-und-fangen)).
- **Dimensions in the model** that go along when the timbers change ([konstruieren.md](konstruieren.md#hilfen)).
- **View:** a section box around the selection, the section at a grid axis, the structure of the drawing as a tree, labels at the timbers, walking through the model. Saved views lie as tabs below the model and can be made for each storey, group or material in one go ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
- **Assemblies** made in one go, by group, storey or contact, with numbers of their own and letters in front. When one has been changed, `makealike` brings the others into line ([baugruppen-ansichten.md](baugruppen-ansichten.md#mehrere-gleiche-baugruppen-ändern)).
- **Lists** for each storey, group, view or assembly, only for the chosen or the visible parts, also as PDF. Custom lists reckon with formulas, and custom fields fill themselves from other data ([listen.md](listen.md#listen-ausgeben)).
- **Numbers:** numbering only some of the timbers, shifting a range of numbers, numbering by assembly ([listen.md](listen.md#positionsnummern-vergeben)).
- **Plans:** what the window shows, to scale on a sheet, dimensions for bores, dimensions in metres and centimetres. A list says which sheets are out of date, and `renewplans` writes them anew ([zeichnungen.md](zeichnungen.md#pläne-von-bindern-wänden-und-häusern)).
- **Exchange:** reading STEP and BTLx files, writing the model for viewers and 3D printers, writing only the chosen parts, assemblies in IFC ([austausch.md](austausch.md)).

## New since 0.4.0

**What works differently from before:**

- **Joist hangers and angle brackets** are now parts of steel with sizes and weight, in the view, in the list of steel parts and in IFC and STEP. In older drawings a comment on the joist stands for them until the floor changes ([verbindungen.md](verbindungen.md#balkenschuhe-und-winkel)).
- **A steel plate** is always one single plate for all timbers that meet, also with a post on a sill and at the ridge. There `plate_depth` is the length of the whole plate ([verbindungen.md](verbindungen.md)).
- **Cuts and notches made by hand on a rafter** keep their place also when the pitch changes. If that is not possible, a message says so ([verbindungen.md](verbindungen.md#aussparung)).

**What is new:**

- **Timber-framed walls** with one command, changeable afterwards like a wall: posts, rails, braces, openings and infill, with tenons and holes for wooden pins ([fachwerk.md](fachwerk.md)).
- **Carport, terrace roof and porch roof** with one command, and changeable afterwards like a wall: height, pitch, posts, braces, rafters ([carport.md](carport.md)).
- **Guardrails:** railings around a stairwell, on a gallery, a balcony and a terrace ([umwehrung.md](umwehrung.md)).
- **Windows:** sliding windows and terrace doors with a flat threshold, glazing bars, and glass, U-values and colours for the order. Drawing, sheet and elevations show how a window opens ([fenster.md](fenster.md#schieben-schwelle-und-sprossen)).
- **Making the house longer or wider:** if an outer wall is moved, the walls above it, floors and roof go along in one step if wanted. `settle` brings them along if the wall went alone ([waende.md](waende.md#länger-und-breiter)).
- **Long joists** lie side by side over a wall or are spliced there if wanted, instead of only butting ([decken.md](decken.md#wände-unter-und-auf-der-decke)).
- **Load plan:** `loadplan` proposes which element goes on which lorry, so that the crane takes them off in the order in which they are put up. There is a list and a sheet for each load ([kran.md](kran.md#auf-den-lkw-laden)).
- **Buttons in messages:** if a message knows the way on, a button does it in one step. “Show” brings the parts that it names into view ([erste-schritte.md](erste-schritte.md)).

## New since 0.3.0

**What works differently from before:**

- **The settings (Ctrl+,)** have groups at the left and a search over everything at the top. A blue dot shows what has been changed ([erste-schritte.md](erste-schritte.md#einstellungen)). Custom keys can now be written to a file on the page “Keys” and fetched back there ([tasten.md](tasten.md)).
- **Saw kerf, trims and board sizes** from the settings also count when `cutting` or `boards` is typed. A message says what the plan reckons with. What is typed with the command goes before ([listen.md](listen.md#zuschnittplan)).
- **Cuts and notches made by hand at the end of a rafter** stay at that end when the overhang changes, except on hip and valley rafters. If a window or a side roof gives the rafter a new end, they stay at their old place in the house. The program says if they no longer touch the timber there.

**What is new:**

- **The whole manual in English.** It lies beside the program as `Manual.html`, and with the English installer it is in the start menu. F1 opens the manual in the language that the program is running in.
- **The roof space of a house in the middle of a terrace** is now among the rooms, with its area ([zeichnungen.md](zeichnungen.md)).

## New since 0.2.0

**What works differently from before:**

- **Ctrl+K** checks for clashes. The search for a command is on **Ctrl+Space** ([tasten.md](tasten.md)). All keys can be changed.
- **New words:** `lists` instead of `tables`, `assemblydata`, `assemblylist`, `wholeassembly` and `assemblynumbers` instead of the words with `group`. “Part number” is now the word everywhere, also where it said “production number”. The old words still work.
- **`picture`** is the command for fine or plain pictures. `display` still works.
- **`overhang=`** with `roofdata` sets the overhang at the eaves. Only `break_height=` makes a break ([waende.md](waende.md#dächer)).
- **Windows and openings count together:** “Window 2” stands in opening 2 of its wall. In older drawings the program asks if a number can mean two things.
- **A roof space without knee walls counts as a room.** Room numbers can shift because of that. The names stay with their rooms.
- **Openings in the roof up to 2.5 m²** are not taken off in the roof list, larger ones are.
- **Lengths in the lists** are always those of the finished timber, rounded up to a tenth.
- **Sheets choose their direction themselves.** Parts that get larger that way stand upright. With `orientation=landscape` the sheets come as before ([zeichnungen.md](zeichnungen.md)).

**What is new:**

- **Fitting windows and front doors,** with gaps, reveal boards, sills and the list for the joiner ([fenster.md](fenster.md)).
- **Elements:** splitting walls, floors and roofs into pieces that the crane lifts, with weight, centre of gravity and lifting points ([kran.md](kran.md)).
- **Drawing custom details,** drawn once and built in every wall ([detailgruppen.md](detailgruppen.md)).
- **Layers on and under the rafters,** dormers with a gable or hipped roof, roofs with two pitches and corners that are not square ([waende.md](waende.md)).
- **The next storey** set on the floor with one command, with the same walls ([waende.md](waende.md)).
- **Girders, blocking and the rim board** at floors ([decken.md](decken.md)).
- **U-values** of wall, roof and floor ([waende.md](waende.md), [materialien.md](materialien.md)).
- **Ground plans, rooms with names and areas and all plans for a building permit** in one file ([zeichnungen.md](zeichnungen.md)).
- **Sheets from A4 to A0,** upright or landscape. For a building permit several views stand on one sheet ([zeichnungen.md](zeichnungen.md)).
- **A title block with firm and logo,** and with it an index of the changes ([zeichnungen.md](zeichnungen.md)).
- **Custom lists and prices** ([listen.md](listen.md), [materialien.md](materialien.md)).
- **Lists by elements and whole boards to order** ([listen.md](listen.md)).
- **Part sheets and BTLx only for the parts needed** ([zeichnungen.md](zeichnungen.md), [austausch.md](austausch.md)).
- **A cutting plan with several stock lengths,** mixed so that the least timber has to be bought ([listen.md](listen.md)).
- **Joints that no longer fit after a change** are named by the program at once and in the check for clashes ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
- **Large houses turn more smoothly,** and the check for clashes runs on beside the work. **Esc** breaks it off.
- **Plans for a building permit** also for halls and carports made of single timbers ([zeichnungen.md](zeichnungen.md)).
- **Catalogue and clipboard:** taking parts into other drawings ([wiederverwenden.md](wiederverwenden.md)).
- **Changing measures without working them out:** length and section right in the properties, moving and copying with direction and distance, cutting through along the length ([konstruieren.md](konstruieren.md)).
- **Colours for single timbers** and four ways to show the model ([konstruieren.md](konstruieren.md), [baugruppen-ansichten.md](baugruppen-ansichten.md#darstellung)).
- **A double click on a drawing** opens the program ([erste-schritte.md](erste-schritte.md)).

## What can be done in an afternoon

The examples in this manual produce in one afternoon what a carpenter needs for a small job:

1. **Begin a drawing** and save it. The first ten minutes are in [erste-schritte.md](erste-schritte.md), and “Practise” leads through the first three drawings.
2. **Draw a truss**: tie beam, two rafters, king post ([konstruieren.md](konstruieren.md)).
3. **Join it**: birdsmouths, ridge, tenons, bore. The program says when a joint no longer fits ([verbindungen.md](verbindungen.md)).
4. **Draw a carport**: with one command or timber by timber in 14 lines, with all lists ([carport.md](carport.md)).
5. **Set it several times**: copy the truss four times, group timbers, make assemblies and saved views ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
6. **Number and list**: part numbers, part list, order list, cutting plan, Excel ([listen.md](listen.md)).
7. **Write out drawings**: part sheets and plans of trusses, walls and houses as PDF, or plans that stay in the drawing and go along ([zeichnungen.md](zeichnungen.md)).
8. **Build walls, a floor, a stair and a roof**, with openings ([waende.md](waende.md), [decken.md](decken.md), [treppen.md](treppen.md)), and fit windows ([fenster.md](fenster.md)).
9. **Write out ground plans and the plans for a building permit** ([zeichnungen.md](zeichnungen.md)).
10. **Exchange**: write IFC, STEP and BTLx, read cadwork files, IFC files, STEP files, BTLx files and DXF plans ([austausch.md](austausch.md)).

## What is missing or not reliable yet

<!-- frato: drawing prüfen -->
<!-- frato: given balken 0;0;0 x3000 80x200 -->

**These numbers can be wrong without a warning:**

- **House turned at an angle with gabled or hipped dormers:** Rebuilding the roof layers can change the counter batten count and slightly alter the total length of tile battens. Areas stay the same. Compare both with the figures before turning.
- **Under the roof:** If there is a ceiling at the collar ties, the room may count up to the ridge unless it is given as `ceiling=collar` in the roof layers. Compare the room height, areas and boundary of the heated space with the section.
- **Dropped ceiling** drawn as a floor of its own below the floor above: the ceiling area in the envelope and in the heat loss may be too small, by 15 % in one house checked, less often slightly too large. Check the area by hand or enter the lining as a layer of the floor above.
- Roof window set from one side of the roof and taller than the ridge allows: It cuts the opposite side instead of being refused. Check its position after placing it.
- Girder with joist splices just beside the bearing walls: Single pieces of joist can get two splices without support. Check splices and bearings.
- Order: Insulation priced per cubic metre is missing from the order total without a remark; the net total includes it.
- Order: Timbers of the same finished length with different allowances can carry the same order number. The quantities are right.
- Timber frame wall with automatic height under a sloping floor: If both ends of the wall lie outside the floor, the top plate can sit too low. Give the height by hand.
- Roof window above a low partition: The building envelope counts the window area too small and the roof area too large by the same amount, 0.80 instead of 1.00 m² in the case checked.
- Alterations, elevation of the state before: Height marks set by hand refer to the ±0.00 of the whole drawing, the automatic ones to that of the existing building. Check marks set by hand there.
- Height mark on a sloping floor: If the floor is shortened so that the mark lies just beside it, the mark stays and shows a wrong value.
- A beam with an end sawn off by hand can still count with its old length in the section of the building permit and make the clear room height appear too small.
- Axis dimensions in a section can include a timber that lies behind the depth of the section and is not drawn.
- A row of screws or bores set with one command waits as a whole when a door, a shorter wall or a division into elements leaves one of them without wood. Until then the whole row is missing from the hardware and timber lists. Set the row again after such changes.
- **Bores and slotted holes:** The program may accept them without asking even with only 1 mm of wood to the edge. `clash` shows the narrow edge. Check bores and slotted holes by hand.
- **Timbers sawn and welded together again by hand:** A screw in the second piece can move with the end of the timber when its length changes. Check such screws.
- **Chamfer on a rafter beside a valley:** If the spacing is changed so that the rafter is too short for a while and then set back, the chamfer may run to the end of the timber. Check the length of the chamfer.
- **Making an opening wider or narrower:** Cuts and steps set by hand on its lintel, sill rail and headers may become longer or shorter. Check such places after the change.
- **Drawings from 0.8.0 and older:** A bore near the upper end of a jack rafter or of a rafter at a dormer can move with that end when a new spacing changes the length of the timber. Reopening alone gives older bores and notches no reference.
- **House turned at an angle with a dormer:** After a new roof pitch, work by hand on the battens beside the dormer may end up on its other side. After changes, check bore and notch positions.
- **Window moved within a wall:** Work on the counter battens behind it may be suspended without warning. Run `clash all`<!-- frato: run --> after the move to find it. Moving the window back restores the work.
- **Notch on a counter batten right at the edge of an opening:** The notch may be out of place when the opening is changed and then set back. Check its place afterwards.
- **Paired ties beside rafters moved by hand** may lack bearing. Bolts may be missing or span the gap. Check bearing, bolt count and bolt lengths.
- **A single timber in place of a deleted rafter:** If a separately drawn timber stands in place of a deleted rafter, the counter battens on it can be too short or missing. Compare their number and length. The roof list gives no warning. Rebuilding the layers may give one.
- **Tile battens and counter battens shortened or sawn by hand:** After a change to the roof or a new roof window, two battens can lie on top of each other in that row. `clash all`<!-- frato: run --> shows them. Put shortened battens back with `resetparts` and delete loose pieces.
- **Dimensions set by hand on half-timbered walls:** If a square half-timbered frame is turned by 90° on its own, a dimension to a part that stays in place may then show the distance in the other direction. The same goes when the corners are entered again from a different first corner. Also check dimensions on lengthened sides, and dimensions in old plans with walls at an angle to the half-timbering. Set wrong dimensions again.

**Other limits:**

- **Alterations:** The order list omits timbers for new openings in existing walls. It identifies the wall and opening, not the individual timbers. Order them separately. Demolishing a single layer or only bricking up an opening is not possible. Elevations and sections show no alteration colours.
- **Sloping floor marked for demolition:** If a storey is added above it, the upper and lower walls may overlap by a few millimetres; `clash all`<!-- frato: run --> shows the place.
- **Sloping floors** take a slope of 5 % at most, no openings or girders and no division into elements. They cannot be planned for crane and lorry; `loadplan` leaves them and walls linked to them out and names them. Check that all adjoining walls are accounted for.
- **Solid walls** are not in the cutting plan, not in the crane weight and not in the BTLx file. There are no solid floors and roofs.
- **Blind holes** starting before the surface may disappear into the wood when the timber is lengthened. BTLx export reports this.
- **Plans in the drawing** exist for parts of the building, as ground plans, as part sheets and as a set for a building permit. Load sheets are not among them: the load arrangement can be changed, and `loadsheets` writes the sheets as PDF, SVG or DXF. The many part numbers can make sections and elevations of the whole house hard to read. The dimensions of details have to be set by hand. Arcs and coordinates cannot be dimensioned. Printing plans on paper has not yet been tested.
- **Dimensions in plans from 0.7.0:** If a chamfered timber or a rectangular hollow section gets a new section, an old dimension on it keeps its number. The program says so. Then set the dimension again.
- **The rest of a timber sawn apart:** If a rafter or joist is sawn through and the piece with the old number deleted, the rest takes its place, keeps its joints and goes along with changes. If the drawing was closed and opened again between sawing and deleting, the rest stays a loose timber. If the roof or the floor then changes, the rest can lose birdsmouths, joist hangers or tenons. The program names the timber. Then join it by hand before writing lists and BTLx files. When moving the floor or the roof, select the rest as well, otherwise the timbers joined to it become too long. The program gives the new length.
- **Turned posts on the permit plan:** If they have chamfers or rounded edges, check the chains of dimensions. If the program cannot work out the finished section of a post at the height of the cut, it says so and leaves out the post dimensions.
- **Longitudinal section below single rafters:** If a house has drawn walls and rafters set one by one, the longitudinal section runs along the longer side, even if the ridge runs the other way.
- **High windows in half-timbered walls:** If they sit at or above the cut, the program does not name them on the ground plan. The cut height cannot be set for the building permit, only in a ground plan of its own.
- **Roof without timbers in a section:** Where the section crosses it, a line shows the roof surface. It also runs through dormers and roof windows.
- **At an angle to the view:** A slanting wall appears shorter on the plan. For cutting, use the value “on the timber”, not the projected dimension.
- **When a house is mirrored,** its walls become single timbers. The ground plan is empty then.
- **Rows of sheathing fasteners** appear on plans only when “Sheathing” is set to “Rows”. Count slanting edges and very tight places by hand.
- **Heat loss and heating load** have been compared with sums by hand, not with approved software. Use them for advice, not as proof.
- **Timber sizes and the spacings of staples, nails and screws** are presets, not a structural proof. The program does not check whether they are enough.
- **Dormers** come with a shed roof, a gable roof or a hipped roof. Triangular dormers, half hips and dormers across a ridge, hip or valley are missing. Dormers with a ridge and side roofs always end at the main roof on valley boards; valley rafters over an open roof space come only in a roof with one common outline.
- **Roof layers:** tiles, hip battens, eaves boards and counter battens along hip and valley are missing. A note counts the battens and boards that end there without timber under them.
- **Roofs and floors on changed walls:** When the height of a wall changes, the roofs and floors resting on it follow. Check the bearings if the program reports a gap or an overlap. The outline follows a wall moved sideways only on request, with `take_along=yes` or the setting for it ([waende.md](waende.md#länger-und-breiter)), but not when the wall turns. It can also be taken from the walls anew (`roofdata from_walls=yes`<!-- frato: pattern -->, `floordata from_walls=yes`<!-- frato: pattern -->).
- **Floors:** joists made of several pieces butt over the wall unless something else is chosen. The nails, screws and bolts of their joint have to be set by hand. Girders end before the walls, they do not go into the wall.
- **Carports and terrace roofs** have a mono-pitch roof. There is no gable roof on posts there, and no boards and battens; `roof` makes those. Steel feet and what holds it to the house have to be added by hand ([carport.md](carport.md)).
- **Stairs** can be straight, with a landing or winding, with or without a railing. The program compares with usual measures. It does not say what the regulations ask of a stair ([treppen.md](treppen.md)).
- **Timber-framed walls** only have right-angled corners. Openings for windows and doors, with posts and rails, are possible. The program does not fit the windows and doors themselves. Floors and roofs do not stand on these walls by themselves ([fachwerk.md](fachwerk.md)).
- **BTLx** holds the cuts and bores in the timber, not the joint as a whole. Work that cannot be described exactly and bodies read from other files may be missing. Read the messages. The files have only been checked with FratoCAD, with no other program yet and on no machine. Check the parts there before anything is sawn. So far only files from FratoCAD have been read. With files of other programs compare a few parts with the original.
- **Writing STEP and IFC:** Bolts, screws, dowels, steel plates, joist hangers and angle brackets are included, but without threads and without holes for nails. How the hardware looks in other programs has not been checked yet.
- **Reading IFC:** Straight timbers and panels that the program recognises can be worked on further. Other readable parts may arrive as bodies. Single cuts in them can no longer be changed. Cones and spheres do not always come through: it depends on how the other program wrote them. The message counts what is missing. Compare shapes and cuts with the original.
- **cadwork files:** Here too, straight timbers and panels that the program recognises can be worked on further, and other readable parts may arrive as bodies. Walls, roofs and floors come as single timbers and panels, not as a wall that can be made higher. Of anchors with a nut in the middle of the joint only the holes remain. The program cannot write such files. The messages after reading list what is missing in a file ([austausch.md](austausch.md)). Do not rely on every cut having arrived: compare with the original here too.
- **Half-timbered walls with infill in an IFC file:** When a file that FratoCAD wrote itself is read back, the infill stands in the hardware list. Weight and volume are right.
- **The elements on the crane** are experimental. Weight, centre of gravity, lifting points and the load plan help with planning. Have them checked by a professional before anything is lifted or loaded ([kran.md](kran.md)).
- **Machines** and **CNC post-processing** are not there and are not planned.
- **The installer** has been tried on one computer only, and not yet on a freshly set up Windows. The ZIP file can help if installation fails. The program in it is not signed for Windows either. If a version up to 0.6.0 was upgraded with the installer, the program can be missing afterwards. Reinstall the current version. Drawings and settings stay.
- **The program is new.** Expect mistakes. Files from other programs above all can hold things that the program does not know yet.

## What to check by hand before anything is sawn

The program works out the measures from the body, not from the picture. Even so:

1. **Check every measure that is sawn to on the part sheet.** Length, section, tenon, notch, bore. Compare with the sketch or the measurements from the site.
2. **Quantities:** Count the timbers of the part list against the plan. Is the number for each part right?
3. **Read the messages.** After `clash`, `check`, `btlx` and when files are read there are messages. Each names something that must not be missed. F7 opens them again.
4. **Joints with problems** are shown by the lists under “Findings”. A birdsmouth that is deeper than allowed is a real fault, not a matter of looks.
5. **Sheets up to date?** Before printing, `sheetcheck`. It says which sheets are out of date after a change.
6. **Material and length to order:** Allowance and rest in the cutting plan are only right if the material and the stock length entered are right.
7. **Compare files from other programs** with the original: number of parts, main measures, a few samples of the joints.
8. **Everything that has to carry a load** has to be worked out and checked by a responsible professional. The program does no structural design.

## How to report a mistake

On GitHub, in English or German: [report a mistake or a wish](https://github.com/FratoCAD/FratoCAD/issues/new/choose). A free account is needed for it.

**Everything written and attached there is public.** No drawings, pictures or files with names, addresses or other data of customers, and nothing that may not be passed on.

The more exact the report, the sooner the mistake is gone:

1. **What was expected and what happened.** One sentence each.
2. **The steps** that make it happen, in their order. The up arrow in the command line brings back the typed lines for copying. After work with the mouse, the names of the buttons.
3. **The version and the graphics card.** The command `about` shows both, “Copy” puts it into the clipboard.
4. **The message word for word.** The program shows it in the status bar; F7 opens the list of messages. A screenshot will do too.
5. **The drawing** in which it happens, saved under a new name before the next change. Best is a small one that shows only the mistake. GitHub takes `.frato` files only as ZIP: right click, “Compress to ZIP file”. If it may not become public, the measures of the timbers concerned are enough.
6. **After a crash:** the note that the program offers at the next start; later it also stands in `about`. Read it before pasting. At “Take up the work again?” do not choose “Delete” before the mistake is cleared up. The saved work lies in the folder `%LOCALAPPDATA%\FratoCAD\recovery`; make a copy of it before going on.
7. **With a file from another program:** which program and which version it comes from. Such files often hold names and paths that are not visible. Attach one only if it may be public.

**Security problems** do not belong in a public report but in a [private one](https://github.com/FratoCAD/FratoCAD/security/advisories/new), for example if a file runs something or writes outside the allowed folders. A wrong measure is an ordinary mistake and belongs in a public one.

## Materials in older drawings

The table gives one example per change. It compares the weight of 1 m³ and thermal conductivity λ in W/(m·K). A single number applies to both. A dash means unknown.

U* in W/(m²·K) is for comparison only: 100 mm of the same material between inside and outside, 1 / (0.13 + 0.1 / λ + 0.04). The U-value of a wall depends on the entire build-up. Beyond a ventilated gap the covering counts only towards weight. For coverings and profiles draw the actual solid, not the void or an assumed lap. Figures are estimates, not product ratings.

Example | Before → now | kg/m³ | λ | U*
---|---|---:|---:|---:
Laminated solid timber C24 | Solid structural timber C24 → Laminated solid timber C24 | 420 → 450 | 0.13 | 1.065
BSH GL24c | Glulam GL24h → Glulam GL24c | 420 → 400 | 0.13 → 0.12 | 1.065 → 0.997
BSH GL28h | Glulam GL24h → Glulam GL28h | 420 → 460 | 0.13 → 0.12 | 1.065 → 0.997
BSH GL32h | Glulam GL24h → Glulam GL32h | 420 → 490 | 0.13 | 1.065
BSH GL32c | Glulam GL24h → Glulam GL32c | 420 → 440 | 0.13 → 0.12 | 1.065 → 0.997
European silver fir | Solid structural timber C24 → Silver fir | 420 → 455 | 0.13 → 0.125 | 1.065 → 1.031
Furnierschichtholz Buche | LVL → Beech LVL | 510 → 730 | 0.13 → — | 1.065 → —
Thermally modified spruce | Solid structural timber C24 → Thermally modified spruce | 420 → 409 | 0.13 → — | 1.065 → —
Altholz Eiche | Oak → Historic oak half-timbering | 710 | 0.18 → 0.19 | 1.378 → 1.436
3-Schicht-Platte | Solid wood panel → Three-layer solid wood panel | 450 → 500 | 0.13 | 1.065
Holzfaser-Unterdeckplatte | Wood fibre board → Vapour-open wood fibre sheathing | 270 → 190 | 0.05 → 0.045 | 0.461 → 0.418
Multiplex Birke | Plywood → Birch plywood | 460 → 680 | 0.13 → 0.17 | 1.065 → 1.319
Gipsplatte DF | Gypsum board → Fire-resistant gypsum board (Type DF) | 700 → 800 | 0.25 | 1.754
Gipsplatte imprägniert | Gypsum board → Moisture-resistant gypsum board (Type H2) | 700 → 800 | 0.25 | 1.754
Gipsplatte hart | Gypsum board → High-density gypsum board 15 mm | 700 → 893 | 0.25 | 1.754
Lehmbauplatte | Clay plaster → Light clay building board | 1600 → 500 | 0.73 → 0.14 | 3.257 → 1.131
Earth drywall panel | Gypsum board → Light clay building board | 700 → 500 | 0.25 → 0.14 | 1.754 → 1.131
Cement-bonded chipboard | Chipboard → Cement-bonded particleboard | 700 → 1200 | 0.13 → 0.23 | 1.065 → 1.653
Holzfaserhartplatte | Wood fibre board → Hardboard (HB) | 270 → 1000 | 0.05 → 0.22 | 0.461 → 1.601
Glass wool 040 | Float glass → Light glass wool 040 | 2500 → 20 | 0.76 → 0.04 | 3.316 → 0.375
Glaswolle 040 | Mineral wool → Light glass wool 040 | 30 → 20 | 0.04 | 0.375
Holzfaser-Aufsparrendämmung | Wood fibre board → Rigid wood fibre roof board | 270 → 190 | 0.05 → 0.045 | 0.461 → 0.418
Rigid wood fibre roof insulation | Mineral wool → Rigid wood fibre roof board | 30 → 190 | 0.04 → 0.045 | 0.375 → 0.418
Wood fibre render board | Lime-cement plaster → Wood fibre render carrier board | 1900 → 175 | 1 → 0.042 | 3.704 → 0.392
Holzfaser-Fassadendämmplatte | Wood fibre board → Wood fibre render carrier board | 270 → 175 | 0.05 → 0.042 | 0.461 → 0.392
Wood fibre floor insulation | Mineral wool → Wood fibre floor insulation board | 30 → 135 | 0.04 | 0.375
Holzfaser-Trittschalldämmung | Wood fibre board → Wood fibre floor insulation board | 270 → 135 | 0.05 → 0.04 | 0.461 → 0.375
Loose-fill wood fibre insulation | Mineral wool → Blown-in wood fibre insulation | 30 → 37.5 | 0.04 | 0.375
Holzfaser lose | Wood fibre board → Blown-in wood fibre insulation | 270 → 37.5 | 0.05 → 0.04 | 0.461 → 0.375
EPS 032 | EPS 035 → EPS 032 (graphite-enhanced) | 20 → 17 | — → 0.032 | — → 0.303
Graues EPS | EPS 035 → EPS 032 (graphite-enhanced) | 20 → 17 | 0.035 → 0.032 | 0.33 → 0.303
EPS WLG 040 | EPS 035 → EPS 040 | 20 | — → 0.04 | — → 0.375
PIR-Dämmplatte | PUR 025 → PIR insulation core | 30 | 0.025 → 0.026 | 0.24 → 0.249
Phenolic insulation | Mineral wool → Phenolic foam insulation board (PF 022) | 30 → 40 | 0.04 → 0.022 | 0.375 → 0.212
Calcium silicate insulation | Mineral wool → Calcium silicate insulation board | 30 → 245 | 0.04 → 0.065 | 0.375 → 0.585
Calcium silicate board | Calcium silicate masonry → Calcium silicate insulation board | 1800 → 245 | 0.99 → 0.065 | 3.69 → 0.585
Glasschaumplatte | Float glass → Cellular glass board | 2500 → 132.5 | 0.76 → 0.036 | 3.316 → 0.339
Glasschaumschotter | Float glass → Cellular glass gravel | 2500 → 187.5 | 0.76 → 0.0975 | 3.316 → 0.836
Dämmperlit | Mineral wool → Expanded perlite loose fill | 30 → 95 | 0.04 → 0.051 | 0.375 → 0.469
Dämmhanf | Mineral wool → Hemp fibre insulation | 30 → 40 | 0.04 → 0.042 | 0.375 → 0.392
Flax insulation | Mineral wool → Flax fibre insulation | 30 → 35 | 0.04 → 0.038 | 0.375 → 0.357
Jute insulation | Mineral wool → Jute fibre insulation | 30 → 35 | 0.04 → 0.0385 | 0.375 → 0.361
Schafwolle | Mineral wool → Sheep's wool insulation | 30 → 55 | 0.04 → 0.0395 | 0.375 → 0.37
Cork insulation board | Mineral wool → Expanded cork insulation board | 30 → 120 | 0.04 | 0.375
Reed insulation panel | Mineral wool → Reed insulation board | 30 → 150 | 0.04 → 0.06 | 0.375 → 0.544
Dämmstroh | Mineral wool → Straw bales (heat across stalks) | 30 → 100 | 0.04 → 0.049 | 0.375 → 0.452
Posidonia insulation | Mineral wool → Seaweed insulation | 30 → 70 | 0.04 → 0.0425 | 0.375 → 0.396
VIP insulation | Mineral wool → Vacuum insulation panel | 30 → 165 | 0.04 → — | 0.375 → —
Perforated clay brick 800 | Brick masonry → Vertically perforated brick (800 kg/m³) | 1800 → 800 | 0.81 → 0.25 | 3.408 → 1.754
Perforated clay brick 1200 | Brick masonry → Vertically perforated brick (1200 kg/m³) | 1800 → 1200 | 0.81 → 0.44 | 3.408 → 2.517
Vollziegel Altbau | Brick masonry → Historic solid clay brick masonry | 1800 → 1700 | 0.81 → 0.76 | 3.408 → 3.316
Clinker brick | Brick masonry → Clinker brick masonry | 1800 → 2000 | 0.81 → 1.045 | 3.408 → 3.764
Sand-lime brick 2000 | Brick masonry → Calcium silicate masonry 2000 | 1800 → 2000 | 0.81 → 1.1 | 3.408 → 3.833
Kalksandstein 2000 | Calcium silicate masonry → Calcium silicate masonry 2000 | 1800 → 2000 | 0.99 → 1.1 | 3.69 → 3.833
Sand-lime brick 1400 | Brick masonry → Calcium silicate masonry 1400 | 1800 → 1400 | 0.81 → 0.7 | 3.408 → 3.196
Kalksandstein 1400 | Calcium silicate masonry → Calcium silicate masonry 1400 | 1800 → 1400 | 0.99 → 0.7 | 3.69 → 3.196
Aerated concrete 350 | Concrete → Aerated concrete masonry (PP2 / 350) | 2400 → 350 | 2 → 0.09 | 4.545 → 0.781
Porenbeton 350 | Aerated concrete masonry → Aerated concrete masonry (PP2 / 350) | 500 → 350 | 0.16 → 0.09 | 1.258 → 0.781
Aerated concrete 600 | Concrete → Aerated concrete masonry (PP4 / 600) | 2400 → 600 | 2 → 0.16 | 4.545 → 1.258
Porenbeton 600 | Aerated concrete masonry → Aerated concrete masonry (PP4 / 600) | 500 → 600 | 0.16 | 1.258
Pumice masonry | Brick masonry → Solid pumice block masonry | 1800 → 800 | 0.81 → 0.31 | 3.408 → 2.03
Pumice concrete block | Concrete → Solid pumice block masonry | 2400 → 800 | 2 → 0.31 | 4.545 → 2.03
Lightweight concrete block | Concrete → Lightweight concrete block masonry | 2400 → 1000 | 2 → 0.49 | 4.545 → 2.673
Sandstone masonry | Brick masonry → Sandstone | 1800 → 2375 | 0.81 → 1.95 | 3.408 → 4.519
Limestone masonry | Brick masonry → Limestone | 1800 → 2250 | 0.81 → 2.5 | 3.408 → 4.762
Granite masonry | Brick masonry → Granite | 1800 → 2800 | 0.81 → 3.5 | 3.408 → 5.036
Natural slate masonry | Brick masonry → Slate stone | 1800 → 2750 | 0.81 → 2 | 3.408 → 4.545
Rubble masonry | Brick masonry → Heavy rubble stone masonry | 1800 → 2800 | 0.81 → — | 3.408 → —
Lehmflechtwerk | Clay plaster → Straw clay infill | 1600 → 1400 | 0.73 → 0.59 | 3.257 → 2.946
Dämmlehm | Mineral wool → Light clay | 30 → 800 | 0.04 → 0.25 | 0.375 → 1.754
Clay brick masonry | Brick masonry → Unfired clay brick masonry | 1800 | 0.81 → 0.91 | 3.408 → 3.573
Lehmstein | Clay plaster → Unfired clay brick masonry | 1600 → 1800 | 0.73 → 0.91 | 3.257 → 3.573
Anhydrite screed | Cement screed → Calcium sulphate screed (anhydrite) | 2100 → 1975 | 1.4 → 1.2 | 4.142 → 3.947
Asphalt screed | Cement screed → Mastic asphalt screed | 2100 → 2300 | 1.4 → 0.75 | 4.142 → 3.297
Eichenparkett | Oak → Solid hardwood parquet | 710 → 745 | 0.18 | 1.378
Dielenboden | Boarding → Softwood floorboards | 420 → 500 | 0.13 | 1.065
Steinplatten | Brick masonry → Natural stone floor slabs | 1800 → 2600 | 0.81 → 2.3 | 3.408 → 4.684
Betondachpfanne | Concrete → Concrete roof tiles | 2400 → 2100 | 2 → 1.4 | 4.545 → 4.142
Stehfalz Aluminium | Aluminium → Standing seam aluminium roofing | 2700 | 160 → 220 | 5.861 → 5.867
Lärchenschindeln | Larch → Larch roof shingles | 600 → 595 | 0.155 → 0.13 | 1.227 → 1.065
Acrylic render | Lime-cement plaster → Synthetic resin render | 1900 → 1100 | 1 → 0.7 | 3.704 → 3.196
Stainless steel | Steel S235 → Nickel-chromium stainless steel | 7850 → 7700 | 50 → 13 | 5.814 → 5.628
Acrylic glass | Float glass → Acrylic glass (PMMA) | 2500 → 1180 | 0.76 → 0.184 | 3.316 → 1.402
Dry screed board (gypsum fibre) | Cement screed → Gypsum fibre board | 2100 → 1150 | 1.4 → 0.32 | 4.142 → 2.073
