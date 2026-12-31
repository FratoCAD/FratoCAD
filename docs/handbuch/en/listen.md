# Names, numbers, lists

The buttons are on the tab “Evaluate” of the tools: groups “Hand out”, “Numbers”, “Check”, “Lists” and “Sheets”. Under “Hand out” is what you print or send most often: parts list, order list, part sheets, plans and the BTLx file. The lists themselves you show with the switch “Lists” in the title bar or with F4.

This chapter goes on with the truss from [Joints](verbindungen.md). You have four trusses, 16 timbers, in the group “Truss 1”.

## Giving part numbers

Equal parts get the same number. Parts are equal if name, material, blank and cuts are the same, measured along the part itself. One may be turned by half a turn against the other. The two rafters of a truss are equal, and so are all eight rafters of the four trusses.

1. Button “number”, or type:

   <!-- frato: given @binder -->
   ```
   number purpose=production
   ```

   If you type only `number`<!-- frato: pattern -->, the command line asks for the values that are listed below. Enter once more takes the default for all of them.

2. The program gives each kind of part a number. The truss has three:

   | No. | Count | Name | Section | Length |
   |---|---|---|---|---|
   | 1 | 8 | Rafter | 80 × 180 | 4000.0 |
   | 2 | 4 | King post | 100 × 100 | 1742.1 |
   | 3 | 4 | Tie beam | 120 × 200 | 6000.0 |

   The length is that of the finished part, measured along its axis from the first point to the last. You drew the king post 1750 long. At the bottom the tenon adds 60, at the top the two rafters cut it to a point and take 67.9 away. That leaves 1742.1. A beam that you drew 5000 long and cut off square at 4000 is in the list with 4000. If it ends at a slant, the longest line counts. Panels are listed as drawn.

3. The part numbers are in the properties and in the lists.

The values of the command:

| Value | Meaning | Default |
|---|---|---|
| `purpose` | `production` (sheets, cutting) or `order` (buying timber) | `production` |
| `start` | first number | 1 |
| `keep` | keep numbers that are still right | yes |
| `by` | the order in which new numbers are given: `group` group, then section and length, `name`, `material`, `section`, `position` (place in the drawing: X, then Y, then Z), `id` (the order you drew them in), `assembly` (assembly, and within it as `group`) | `group` |
| `block` | room for each assembly, only with `by=assembly` | none |
| `parts` | `all` all parts, `visible` only the visible ones, `selected` only the selected ones | all |
| `storey`, `view` | only this storey, only this saved view | none |
| `single` | a number of its own for every part, also for equal ones | no |
| `gapless` | new numbers in one row, in the first range where so many are free | no |

With `keep=yes` a number that is still right stays, even if `start` says something else. New parts get the lowest free number from `start` on. With `keep=no` all numbers are given anew, except those you set by hand. A new part can get the number of a deleted part, so after placing an order check those numbers against the order by hand.

**By assembly:** With `by=assembly` the parts of assembly 1 come first, then those of assembly 2 and so on, and at the end the parts without an assembly. With `block=100` each begins at a hundred of its own. So 101, 102 and 103 belong to the first truss and 201 to what is different in the second:

<!-- frato: drawing hunderter given @binder4 | baugruppe #1-4 name=Binder -->
```
number start=101 keep=no by=assembly block=100
```

<!-- frato: drawing main -->

Equal parts still have one number, that of the first assembly they are in. A part that comes later gets the next free number in the hundred of its assembly.

**Only some of the drawing:** With `parts`, `storey` or `view` only these parts get numbers. All others keep what they have, also with `keep=no`, and none of their numbers goes to a part that is different. An equal part without a number gets the same as they have. This is how you number only what is selected, in one row from 200 on. A message names the range:

<!-- frato: drawing auswahl given @binder4 | wählen mode=all -->
```
number start=200 keep=no parts=selected gapless=yes
```

<!-- frato: drawing main -->

With `single=yes` every part gets a number of its own. A row of the part list is one part then, and “check” reports the equal parts with different numbers. If you number with `keep=no` and without `single`, equal parts have one number again. So if an equal part that is not meant already has one, the chosen ones keep their old number or get that one, also if you give `start`. A message says how many.

The **order number** compares size as ordered, material and name and ignores the cuts. So left-hand and right-hand parts share an order number.

### Numbers by hand

Button “assign”. Command `assign elements`<!-- frato: pattern -->, and with it `mode`:

| `mode` | Effect |
|---|---|
| `count` | counts up in the order in which you click or name the timbers (default). What you select in one go with a frame is counted in the order you drew it. `number` is the first number, `step` the step (1), `along` a direction in which the timbers are put in order |
| `hold` | all get the same number. Only equal parts, unless you add `force=yes` |
| `take` | takes the number of the timber `from`. Only for equal parts, unless you add `force=yes` |
| `shift` | shifts the numbers of the selected timbers by `by`, down with a minus. `number` and `last` are the first and the last number that is shifted. Timbers with the same number go along, even if you did not select them. They land on a number that is taken only with `force=yes` |
| `clear` | takes the numbers away |

A line can also set the order when counting. `start` and `end` are its ends, seen from above. Of the selected timbers, those that it meets are counted, in the order in which it meets them. For a wall or a gable, give the direction of view with `seen`.

An example: raise the numbers 2 and 3 to 102 and 103. Then count the tie beams and rafters as a line from the front to the back meets them at x = 1000. Take both back again.

```
assign all mode=shift number=2 last=3 by=100
undo
assign all number=1 start=1000;-500 end=1000;4500
undo
```

A number set by hand is in the part list just as you gave it. `number` does not change it and gives it to no other part. An equal part without a number of its own gets the same one. With `mode=clear` you take it away. After that the program gives the number again.

### Checking the numbers

Button “check”. Command `check`. The program says which parts under one number are not equal, and which equal parts have different numbers. It names a reference part and says in words how the others differ: length, section, material, name, a bore is missing or wider or in another place, a notch is deeper, wider, longer or in another place, an end cut is turned or further in, the part is mirrored. It changes nothing. If nothing is selected, it checks all timbers.

An example: give rafter 6 the number 9 by hand.

```
assign #6 mode=hold number=9
check
```

The “Findings” tab says “The numbers are right.” A hint below says that identical parts carry numbers 1 and 9. The part list now has two rows for these parts, one with 1 and one with 9. If you do not want that, take the number away and number again:

```
assign #6 mode=clear
number production
```

The list “Findings” shows the result of the last check. Check the numbers before you write lists.

**Changed after numbering.** If you drill a hole into one of two parts with the number 1, they are no longer equal. The program does not change the numbers by itself. But each of the two gets its own row in the part list, its own part sheet and its own entry in the BTLx file, all with the number 1 and the right count. When you write them out, a message says which parts no longer belong together. `number production`<!-- frato: run --> gives them numbers of their own. Take numbers set by hand away first; the message names the line for that. A new part without a number is counted with those it is equal to.

## Names with settings

Among carpenters the name of a part says how it is treated. The program has a list of names. A row stands for one name or a pattern (`*` stands for any text, capitals make no difference). It sets:

| Value | Effect |
|---|---|
| `role` | `production` (goes into the lists) or `auxiliary` (auxiliary timber, goes into no list, no numbering and only with `auxiliary=yes` into the IFC file). What you set on a timber itself (“auxiliary” or “bought”) goes first. |
| `ifc` | IFC class: `auto` (by direction: level beam, upright column, otherwise member), `beam`, `column`, `member`, `plate`, `covering` |
| `lists` | appears only in these lists: `production`, `order`, `sheets`, `material`, `cutting` |
| `colour` | colour of all timbers of this name, for example `red` or `#a0522d`. A timber with a colour of its own keeps it. |
| `add_length`, `add_width`, `add_height` | oversize for the order list and the cutting plan |
| `round_to` | round the length up to a multiple of this |

Button “namerow”. You give the pattern with `pattern=`:

```
namerow pattern=Rafter add_length=50 round_to=100
```

A row for the same name replaces the old one. The timbers themselves are not touched. The program looks the row up only when a list, the view or an IFC file needs it. So a change works at once, and Ctrl+Z takes it back. `namedrop pattern=Rafter`<!-- frato: run --> deletes your own row. The program has a built-in list of words from timber construction, in German and English (rafter, purlin, sill, post, strut, boarding …). It sets only the IFC class and cannot be deleted. A row of your own goes first.

Which row counts if several fit: your own rows before the built-in ones. An exact name before a pattern. A pattern with more fixed letters before one with fewer. An earlier row before a later one.

### Oversize

Oversize is for the length you order, not for the length you build.

The sum: order length = length + oversize, rounded up to a multiple of `round_to`. Width and height only get the oversize.

An example with the rafter: the length is 4000, the oversize 50, so 4050. Rounded up to 100 that makes 4100. If it were 4650 + 50 = 4700, it would stay at 4700, because 4700 is a multiple of 100. With 4651 + 50 = 4701 it would be 4800.

The order list shows the order length, the production list always the finished size. The cutting plan cuts the order length. Neither is ever shorter than the finished part.

You give a single timber its own oversize with “oversize”. It goes before all rows of the names. `clear=yes` takes it away again.

```
oversize #1 add_length=20
```

## Fields of your own

With your own fields you keep track of things the program does not know, a supplier for example.

<!-- frato: table 2 -->
| Button | Command | Effect |
|---|---|---|
| “field” | `field key=Supplier title_de=Supplier values="Miller; Smith"` | makes the field: key, title in German (`title_de`) and English (`title_en`), kind (`text` or `number`), allowed values with semicolons |
| “fieldvalue” | `fieldvalue #1-4 Supplier Miller` | sets the value on the timbers. Without a value the field is taken away |
| “fielddrop” | `fielddrop key=Supplier` | deletes title and choices, the values on the timbers stay |

A field with a list of values takes only these, a number field only numbers. The production list and the order list get a column for each field, behind the usual ones.

**Fields that fill themselves.** With `fill` a field is put together from other data of the timber, for a label for example:

<!-- frato: run -->
```
field key=Label fill="{material} {width}x{height}"
```

The braces hold what is put in: `name`, `group`, `subgroup`, `storey`, `material`, `comment`, `width`, `height`, `number`, `order_number` or the key of a field of your own that you fill in yourself. The value is always up to date: if you change the material, the new one is in the field at once, in the list, in the IFC file and in the BTLx file. What is missing is left out. You cannot type into such a field, and in the properties it is only there to read. If you enter `field` without `fill`, you fill it in yourself again, and earlier values are still there. The rule does not go to another drawing with single parts.

**Into another drawing.** `namesout` writes your table of names and your own fields into a file, `namesin` reads them into another drawing:

<!-- frato: drawing namen given feld key=Lieferant title_de=Lieferant -->
```
namesout names.json
namesin names.json
```

<!-- frato: drawing main -->

A row for the same name and a field with the same key are replaced, and a message names them. Everything else stays, also the timbers with their values. Ctrl+Z takes the reading back. If every new drawing is to begin with them, save a [template](erste-schritte.md).

## The lists in the window

Open the lists (F4). The tab **Part lists** shows the parts, one row for each kind. At the top you choose the list:

| List | What is in it |
|---|---|
| Production list | one row for each part number: number, count, name, group, material, width, height, length, volume each and in all, weight each and in all, comment |
| Order list | one row for each material and order size. Timbers drawn flat and on edge count together (60 × 120 and 120 × 60 are one section): material, order width, order height, order length, count, order running metres, order volume. With [boards by the metre](#zuschnittplan) among them there is also a column “Area as rectangles” in m²: bought width times order length of each board, slanting ones count with the full rectangle. A narrower board stands here with the width you buy, and the price per m² goes by it too |
| Panel list | the panels. “Board area, gross” is width times length, without taking off cut-outs; volume and weight are net |
| Material summary | for each material: count, running metres of the beams (without boards), volume, weight, share of volume |
| Element list | for each element of a wall, a floor or a roof: size, weight, centre of gravity, lifting points, see [Elements and crane](kran.md) |
| Room list | for each room: storey, number, name, area, circumference, clear height and the area from 2 m, from 1 to 2 m and below 1 m of height, and the volume, see [Sheets](zeichnungen.md) |
| Drawing list | for each printed plan and each part number: number, name, how many parts, and whether the drawing is up to date, out of date or not drawn yet, see [Sheets](zeichnungen.md) |

If the list is low, the group, the storey, the view, the ticks for them and the own list are behind the button “Filters …”, so that there is room for the rows. If it is narrow too, the button is called “Filters, plans …” and also has “Cutting plan”, “Boards to order” and “Insulation”. If one of them is on, the button says so.

“All groups” can be narrowed down to one group. If the storeys have names, “All storeys” is beside it: choose one, and the rows, the list you write and the cutting plan are only for that storey. If you have [saved views](baugruppen-ansichten.md), “Without a view” is there too: choose one, and the lists are only for the parts that it shows. What is hidden at the moment does not matter, unless you set the tick “Only visible parts”. It is there as soon as something is hidden. So for a list of chosen parts, hide the others first. With the tick “By elements” the parts of each [element](kran.md) stand together, with its name and number in front and its sums below. So you see what is needed at one table. “By assemblies” does the same for [assemblies](baugruppen-ansichten.md), for instance for each truss. The tick is there as soon as the drawing has an assembly. If “One table” is beside it, you can choose “One per storey”, “One per group” or “One per saved view” there. That does not change the rows in the window, only the list you write. A click on a column heading sorts the rows. With the arrow keys, Page up and down, Home (Pos1 on German keyboards) and End you go through the rows, the space bar selects the row, Ctrl+A selects all.

If there is something to say about a list, it stands above the rows, for instance that parts with one number are no longer equal. The same messages come when you write the list.

**How to read the lists in the window.** “Length” is always the length of the finished part. In the list of all timbers there is also “Length as drawn” as soon as a timber is drawn other than it is sawn, for example because of a tenon. A number in brackets is only a suggestion: the part has none yet, “number” gives it. Volumes have three decimals here, weights one; the files have more.

If the columns are wider than the window, “Further right:” stands below the rows with the names of the columns you cannot see at the moment. A click takes you there. The bar beside it, the mouse wheel with Shift, and Shift with the arrow keys also move the rows sideways.

Lengths are always rounded up, never down: a timber of 4000.04 mm is 4000.1 in the lists, in the cutting plan and on the sheet.

The weight is density times exact volume. If the program does not know the density, the cell stays empty. Below the list it then says how many parts the total leaves out, and of which materials they are. A sum that leaves something out reads “at least 551.7” in the window and in the PDF; in CSV and Excel the column “Without weight” beside it counts these parts. The densities are in the list of materials (see [Materials](materialien.md)). Usual values come with the program: spruce and C24 420 kg/m³, larch 600, oak 710, glulam GL24h 420, laminated veneer lumber 510, OSB/3 600, gypsum fibreboard 1150. They depend on moisture and product. For a quote take the data sheet of the product.

**Prices.** If a material has a price in the list of materials, the production list, the order list and the material summary get a column “Price” (“Order price” in the order list, by the order sizes) and a sum. The price is per cubic metre, square metre, metre or piece, as you gave it in the list of materials. In an alteration the production list also counts existing and demolished parts; `state=new` takes only new work. If a part has no price, the column “Without price” beside the sum counts these parts, and the sum is not complete. If no material has a price, there is no price column.

The other tabs:

| Tab | What is in it |
|---|---|
| Elements | one row for each timber |
| Assemblies | the assemblies with their parts, see [Assemblies and views](baugruppen-ansichten.md), or the [structure](baugruppen-ansichten.md#gliederung): the storeys from the lowest up, in each the walls, roofs, floors and the other timbers by group |
| Constructions | walls with windows and doors, roofs, floors with their openings, stairs and fitted windows, to be changed here, see [Walls and roofs](waende.md) |
| Detail groups | how corners, windows, doors and element joints are built, with pictures, to be changed here, see [Detail groups](detailgruppen.md) |
| Catalogue | your parts for using again, see [Using parts again](wiederverwenden.md) |
| Views | the saved views, and the timbers by kind, storey, group, name or material to show and hide them, see [Drawing and changing](konstruieren.md#ausblenden-und-zeigen) |
| Aids | construction lines, grids and the plans under the model with their layers |
| Materials | density, sections, stock lengths, price and values for heat and moisture of each material, to be changed here, see [Materials](materialien.md) |
| Names | the list of names, see above. You delete rows of your own with “Delete row” |
| Findings | the result of the last check |
| Messages | everything the program has said, also with F7 |

With the arrow keys left and right you change the tab. Or you type its name into the command line, for example `constructions`<!-- frato: window -->. You fill in your own fields in the properties.

## Writing lists

Above the rows there is “Write list …”. Or the command `list kind file`<!-- frato: pattern -->, the kind being `production`, `order`, `sheets`, `material` or `elements`:

```
list production production.csv
list order order.xlsx
list layout=material path=material.csv language=en
list production colours.csv colour=yes
list production tables.xlsx by_element=yes
list sheets panels.csv by_element=yes
list production trusses.xlsx by_assembly=yes
list production groups.xlsx each=group
list production print.pdf
```

- If the file name ends in `.xlsx`, you get an Excel file, with `.pdf` you get pages to print, with `.csv` a CSV file. The program takes no other endings. That holds for all lists, also for the cutting plan.
- The pages are A4, upright or landscape, whatever the columns need. Only very wide lists become A3. The title, the project and your logo are at the top, the headings are on every page, the date and the number of the page are at the bottom.
- The language of the program decides how a CSV file looks. In English the comma separates the columns and numbers have a point. With `language=de` the semicolon separates, and numbers have a comma. The file is UTF-8 with a mark, so that Excel reads all letters correctly. The heading: `No.,Qty,Name,Group,…,Width [mm],…`.
- In the Excel file numbers are numbers. The heading is bold and stays when you scroll. Subtotals and totals are formulas (`SUBTOTAL`). Sums are made from the exact values, so the last digit can differ from the sum of the rounded rows. Text always stays text, even if it begins like a formula.
- `group="Truss*"` limits the list to groups whose name begins like this, `storey=Ground` to one storey, `view="North wall"` to what a saved view shows. The room list takes only the storey, the load plan none of these. If the storeys have names, the production list has a column for them. `language=de` or `en` sets the language of the list.
- `parts=visible` takes only what is not hidden at the moment, `parts=selected` only the selected parts. It also works with `cutting` and `boards`. Without it the list is about all parts, even if something is selected or hidden.
- `by_element=yes` orders the list by elements, like the tick “By elements”. It also works with a list of your own.
- `by_assembly=yes` orders it by assemblies. Assemblies with the same number and the same name stand together, and their parts are counted together. If an assembly is inside another one, the inner one counts. Parts that are only joined are under “without assembly”.
- `each=storey` writes a table for every storey in one go, `each=group` for every group, `each=view` for every saved view. In Excel each is a sheet of its own, in a PDF each begins on a new page. As CSV each is a file, such as `list-Ground.csv` and `list-Upper.csv`. If there is a file with this name already, it is replaced. Parts without a storey or a group are in a last table. Tables without parts are left out. With views, `view` says which ones are meant: `each=view view="Wall*;Roof"`. The room list, the load plan and the drawing list do not have this.
- `colour=yes` gives the production list and the order list a column with the colour that you gave the timber or its name. A usual colour stands there with its word, any other as a number such as `#a0522d`. If a timber only has the colour of its material, the field stays empty. Equal timbers of different colours then have rows of their own.

## Lists of your own

If none of the lists that come with the program will do, make one of your own. It begins as a copy of another one, then you choose the columns.

1. On the tab “Part lists” choose the list that comes closest to yours and tick “Set up own list”. The settings appear to the left of the rows.
2. Type a name and click “Make own list”.
3. Tick the columns you need. Click a column, and beside it you find “Up” and “Down”, its unit, the decimals and the heading. “Once more” puts it into the list a second time, for example the length in mm and in m.
4. Under “Sorting, sums” you choose the order of the rows and where there are subtotals, under “Which parts” what the list takes. You see the result beside it at once.
5. Under “Name, file” you rename the list, make a copy, pass it on or delete it. “Undo” does not bring a deleted list back, so the program asks first.

The list is there for all drawings and stands in the choice beside those that came with the program. All this works with commands too. A loading list with number, name, section, length in metres and weight, the heaviest first:

```
ownlist "Loading list" columns="No.; Qty; Name; Width; Height; Length:m:2; Weight each::1; Weight::1" sort="Weight each down"
list own="Loading list" path=loading.xlsx
```

A list for the price, with a subtotal for each group. Price columns appear as soon as there is a price in the [list of materials](materialien.md):

```
ownlist Quote from=order columns="Group; Material; Qty; Order volume::3; Order price; Without price" subtotals=Group sort=Material
list own=Quote path=quote.xlsx
```

| Value | Meaning |
|---|---|
| `name` | name of the list. If it is there already, it is changed, and what you do not name stays |
| `from` | the list it begins with: one that came with the program or one of yours |
| `columns` | the columns in their order, separated by `;`. Behind the field you can put unit, decimals and heading with `:`, as in `Length:m:2:Finished length` |
| `sort` | the order of the rows, `down` behind it means: the largest first |
| `subtotals` | subtotals for group, material and so on, four at most |
| `only_names`, `only_groups`, `only_materials` | only parts that fit one of the names, a `*` stands for any text |
| `only_sections` | only “Timbers”, “Round timbers” or “Panels” |
| `merge`, `total` | equal parts in one row, grand total |
| `new_name` | new name |

Fields are all the columns you know from the lists that come with the program, also your own fields and shares (`Share of Volume`). With `Element no.` and `Element` each part says which [element](kran.md) it belongs to; you can also sort by them and have subtotals for them. `ownlists` shows which there are. You cannot take the name of a list that came with the program. 100 lists of your own are the most.

**Working out columns.** A column can be worked out from others. It begins with `=` and is made of fields, numbers, `+ - * /` and brackets. In the window you select a column and press “Formula from it”, then you go on typing the formula. Here are the weight per metre and the running metres with a tenth for waste:

```
ownlist Costing columns="Name; Qty; Running metres; =Weight/Running metres::1:kg per metre; =Running metres*1.1::2:with waste" merge=yes
list own=Costing path=costing.xlsx
```

Each field counts in its usual unit: lengths and sections in mm, running metres in m, areas in m², volumes in m³, weight in kg. Your own fields count where they hold a number. In lists and formulas of your own, [boards by the metre](#zuschnittplan) now have running metres too. If a value is missing, the cell stays empty. There is a sum only where it is right: running metres with waste have one, the weight per metre has none.

For a colleague you write the lists to a file, and they read it in on their computer. If they have another list of that name, yours gets a number behind it; if they read the file again, nothing is there twice. The file ends in `.json`. The program does not overwrite a file with something else in it:

```
listformsout mylists.json
listformsin mylists.json
ownlists
ownlistdrop Quote
```

The drawing itself does not keep your lists. If one is missing on another computer, the program writes the one that came with it and says so. The element list, the room list and the window list have fixed columns. An AI agent can write your lists but not change them.

## Cutting plan

The cutting plan divides the beams among bars of the lengths you have, with as little waste as possible. On the tab “Part lists” tick “Cutting plan” and you see the plan at once: in each row equal bars with their pieces, the rest and the waste. Change stock lengths, saw kerf or the trim at the start and the end, and the plan is worked out anew. If the fields stay empty, the pale values count. “Write cutting plan …” writes the file. Or the command:

```
cutting path=cutting.csv
cutting stock="6000 13000" path=cutting2.csv
cutting 6000 13000 5x8000 kerf=4 cutting3.csv
```

Lengths and file need no name: all numbers behind the command are stock lengths, however many there are. Saw kerf and trims always go by their names.

| Value | Meaning | Default |
|---|---|---|
| `stock` | stock lengths in mm. `6000 13000` means: bars of 6000 and of 13000. `5x8000` means: five bars of 8000 of each section | see below |
| `kerf` | saw kerf | from the settings, otherwise 5 |
| `trim` | trim at the start | from the settings, otherwise 10 |
| `trim_end` | trim at the end | as `trim` |
| `group` | only this group | all |
| `path` | file | |

If you type no stock lengths, the program looks in this order: the stock lengths in your own [material row](materialien.md), then those in the settings (Ctrl+, “Lists and cutting”), then those that come with the program for this material, otherwise 13000. So what you have set yourself always goes before what comes with the program. A row of your own that still has the lengths it came with, perhaps because you only changed the price, counts like the one that came with the program. A message at the plan says for each material where the lengths are from, for example “C24 5000 7000 8000 9000 10000 11000 13000 (shipped)”. Your dealer may have other lengths: enter them in the settings.

Saw kerf and trims are in the settings too. They are the same values as in the fields above the plan. If the plan reckons with them, a message says so, for example “Taken for the saw: saw kerf 4 mm (settings)”. What you type with the command goes before. If you type only `trim`, it counts for both ends. A saw kerf above 30 mm and trims that leave nothing of the longest bar are refused, and the program names the usual value.

Timbers 60 × 120 and 120 × 60 of one material come from the same bars. The smaller side stands first. In the production list width and height stay as you drew them.

A part that has no solid, for example because its cuts leave nothing over, is not sawn. It stands at the bottom of the plan without a bar, and a message says why.

A piece needs its length plus the saw cuts. A bar of 13000 mm offers 13000 − 10 − 10 = 12980 mm for pieces and cuts. If you have not set any trim, a piece may also fill a bar completely: a purlin of 7000 comes from a bar of 7000, and the row and a message say that nothing is left there to trim. If it has to be trimmed, type `trim`, and the plan takes the next length.

**Boards by the metre.** Facade boards, roof boarding and other boards of wood are in the same plan as the beams, by material and section, for example 24 × 160. Every layer of boards in a wall, roof or floor counts. A panel drawn on its own counts as a board if it is at most 300 wide and at least four times as long as wide, and if its material has no sizes of boards. Slanting ends do not matter. A narrower board at the edge comes from a whole one, and the row says so behind the length: “4 × 2346.7 (4 ripped to 106.2)”. Without stock lengths of your own, boards up to 40 thick and at least 80 wide come from bars of 3000, 4000 and 5000. For a longer piece the shortest stock length of the material that fits is added.

A wall of 5000 × 2500 with upright boards 24 × 160 has 31 whole boards and one ripped to 40, each 2500 long, 80 m in all. Two of them come from each bar of 5000 if you set saw kerf and trims to 0: 16 bars.

**What is missing is named.** A message says which parts are not in this plan and where you find them, for example “Not in this plan: 23 panels (plan for whole boards)”. The plan for whole boards does the same. The plans name the parts of bought windows and doors as bought in. The windows and doors themselves are in the window list.

The result for the four trusses with bars of 13000 (`cutting 13000 path=trusses.csv`<!-- frato: run -->):

| Material | Section | Bars | Pieces | Rest of each bar | Waste |
|---|---|---|---|---|---|
| C24 | 100 × 100 | 1 | 4 × 1742.1 | 5996.6 | 46.4 % |
| C24 | 120 × 200 | 2 | 2 × 6000.0 each bar | 975.0 | 7.7 % |
| C24 | 80 × 180 | 3 | 3 × 4000.0 on two bars and 2 × 4000.0 on the third | 970.0 and 4975.0 | 7.7 % and 38.5 % |
| | | 6 | | | 19.3 % in all |

To check, the tie beams: 13000 − 10 − 10 − 6000 − 5 − 6000 = 975. The waste counts saw kerf, trim and rest. Steel stands below the timber and has a sum of its own: its waste does not count with the timber.

If you have several stock lengths, the program takes those with which you buy the least timber: first the total length of the bars counts, then how many there are, then that there are few different ones. For example, 36 rafters of 5275 come from 36 bars of 6000 (216 m) and not in pairs from 18 bars of 13000 (234 m).

The program solves small lists exactly. For large ones with many different lengths it searches only for a limited time, so that you do not have to wait. A message then says that the plan is the best one found, but not proven to be the best. Among such plans it takes the one with the fewest bars, as long as it is at most half a per cent longer than the shortest. Apart from that you never need more timber with several stock lengths than with one of them alone. Pieces that fit into no bar are listed as “not placed”, those of one length in one row with their count. A message says how many there are and how long the longest is. If there is no bar at all, no waste is named either.

In the CSV file of the cutting plan the lengths stand in the column “Pieces” with one decimal, as in the other lists, for example `3 × 4000.0`. This is text, not a number.

## Ordering whole boards

How many boards do you need for the sheathing? On the tab “Part lists” tick “Boards to order”. The plan lays the pieces of each material and each thickness on whole boards. On the left you see how many to order in which size, on the right, row by row, which pieces come from one board and what is left over. In a narrow window one stands below the other. “Write boards …” writes the file. Or the command:

<!-- frato: drawing platten given platte 0;0;0 2500 600 22 material=OSB/3 | platte 0;1000;0 2500 600 22 material=OSB/3 | platte 0;2000;0 2500 600 22 material=OSB/3 -->
```
boards path=boards-to-order.csv
boards stock="2500x1250 5x2800x1250" kerf=4 path=boards-to-order.xlsx
boards 2500x1250 2800x1250 boards-to-order2.csv
```

| Value | Meaning | Default |
|---|---|---|
| `stock` | board sizes in mm. `2500x1250` means: as many as needed. `5x2800x1250` means: five boards of each material and each thickness. Spaces around the x do no harm | see below |
| `kerf` | saw kerf | from the settings, otherwise 5 |
| `group`, `storey`, `view` | only this group, only this storey, only this saved view | all |
| `path` | file | |

An example: three pieces 2500 × 600 of OSB need two boards 2500 × 1250. Two come from the first, and 1250 − 600 − 5 − 600 − 5 = 40 mm are left. One comes from the second, and a rest of 2500 × 645 stays.

If you type no size, the sizes in the settings count (Ctrl+, “Lists and cutting”), the same as in the field above the plan. If there are none, the one in the [material row](materialien.md) counts (`sheets`), otherwise 2500 × 1250. A message says for each material where the size is from. What to mind:

- **Exact halves.** Two pieces of 1250 do not come from a board of 2500, because the saw takes something away between them. If that costs whole boards, a message says so. If the pieces may be that much narrower, set the saw kerf to 0.
- **Direction of the grain.** Pieces may lie across the board. For boards that carry in one direction only, check the plan.
- **Slanting pieces and cut-outs** count with the full rectangle around them.
- **Strips as beams.** A strip of board material that you drew as a beam is not in this plan. It is in the cutting plan. A message says how many there are.
- **Many pieces.** From about 250 in the whole plan the program uses a simpler way, so that you do not wait long, and says so. That mostly costs a few boards at most. The plan gets closer if you make it by storey or group.
- **A reserve** for breakage and wrong cuts is not included.

Materials that do not come in boards, such as foils, stay out, and a message names them. Boards by the metre are in the [cutting plan](#zuschnittplan).

## Ordering insulation and membranes

How much insulation and membrane do you need? On the tab “Part lists” tick “Insulation”. What is between the timbers of walls, floors and roofs counts, and so does every layer of insulation or membrane, also in gables and dormers. Timbers and openings are taken off. “Write insulation …” writes the file. Or the command:

<!-- frato: drawing daemmung given material.set name=Klemmfilz density=50 kind=insulation | wand 0;0;0 4000;0;0 height=2700 layers="folie 0,2 PE-Folie; ständer 200 C24 + Klemmfilz; platte 15 OSB/3" -->
```
insulationlist path=insulation.csv
insulationlist by=bay oversize=10 path=pieces.csv
insulationlist roll=1500 waste=10 path=membrane.csv
```

| Value | Meaning | Default |
|---|---|---|
| `by` | one row for each material and thickness (`material`), the same for each element (`element`), or each piece between the timbers (`bay`). Behind a lintel or thin studs the insulation is thinner and has a row of its own | `material` |
| `roll` | width of the roll of membrane, where the material does not say it | |
| `overlap` | overlap of the strips of membrane | 100 |
| `oversize` | so much larger the pieces are cut, in width and height. The net quantity stays | 0 |
| `waste` | waste in per cent, in columns of its own beside the net quantity | 0 |
| `group`, `storey`, `view` | only this group, only this storey, only this saved view | all |
| `path` | file | |

An example: a wall of 4000 × 2700 with studs 60 × 200 at 625, a sill and two plates of 60 each. Between sill and plate 2700 − 60 − 60 − 60 = 2520 are left, between two studs 625 − 60 = 565.

- **Pieces:** Five bays are 565 × 2520, and with an oversize of 10 you cut 575 × 2530. The first bay is 535 wide and the last one 160.
- **Insulation:** Together that is 3520 × 2520 = 8.87 m², with a thickness of 200 it is 1.774 m³, and at 50 kg/m³ 88.7 kg.
- **Membrane:** 10.8 m² net. One strip of 1500 is not enough, two cover 1500 + 1500 − 100 = 2900. You need 8 m of the roll, that is 12 m². With 10 % waste it is 8.8 m.

What to mind:

- **How it is ordered.** You order mats and boards by area, and loose insulation such as cellulose by weight or volume. The program tells that from the name of the material. If the name does not say it, all three quantities are there.
- **Rolls.** If the material has a size under `sheets`, its smaller side is the width of the roll. Without a width there is only the area. The strips lie along the wall, the floor or the eaves and run on over openings and gaps up to 2 m wide. Behind a larger gap the strip begins anew.
- **Oblique bays** in a gable and at a hip are listed with the rectangle around them, their real area and the angle. Where a side leans, as at a hip rafter, the size is that in the middle of the thickness.
- **Notched pieces** have a remark. Pieces of the same size are in one row, even if their notches differ.
- **Behind a lintel** there is less room. There is a piece of its own, as thick as what is left.
- **Small corners** narrower than 10 mm or below 100 cm² are no piece. They stand together in a last row, so that the sum is right.
- **Weight.** The weight is the same that counts in the element list, also between battens and over the rafters. Only here, and not in the weights of the elements, is insulation on the outside of the elements. A message says so. Dormers have rows of their own here, as long as they do not [belong to an element](kran.md). The weight needs the density of the material.
- **Names of your own.** A layer that begins with the word `insulation` is insulation, whatever its material is called. For other layers without parts the material decides.
- **Insulation as boards.** If you drew insulation boards as parts, they are in the panel list, and a message says so.

A line below the list says for which walls, floors, roofs and dormers nobody stated what is between their timbers. A click on a row chooses the parts that it belongs to.

## Building parts for energy advice

For energy advice you need the area, the direction, the U-value and the heat capacity of every part around the heated rooms. Draw the existing house with walls, floors and roof for that. Every layer gets its material, and `envelopelist` works out the rest:

<!-- frato: drawing huelle given wand 0;0;0 8000;0;0 height=2700 storey=EG | wand 8000;0;0 8000;6000;0 height=2700 storey=EG | wand 8000;6000;0 0;6000;0 height=2700 storey=EG | wand 0;6000;0 0;0;0 height=2700 storey=EG | projekt north=0 -->
```
envelopelist envelope.xlsx
```

Without a file the result is only in the answer, and with `storey=EG`<!-- frato: pattern --> you get one storey only. The file may be Excel, CSV or PDF and has three parts: the building parts, the sums and the rooms.

- **Heated** are all rooms as long as none has a name, a converted attic too. Once you give names with `room`, only the rooms with a name count. That is how you leave out a cellar, a garage or a loft: you name the others. The last part of the list says for each room whether it counts.
- **One row for each part** and side. If a wall borders on a cold room in one stretch and on the open air in another, it has two rows. A window before that place is divided the same way. If a wall is only partly in the list, a message names it with the area that is missing. Parts that border on no heated room are missing, and a message says how many they are.
- **If a second wall stands right against it**, such as that of a garage or of the house next door, the room behind counts, as long and high as that wall is. Above it the open air begins. So two heated houses wall against wall border on a heated neighbour. The U-value counts the layers of the wall itself only, and the joint may be 5 mm wide at the most.
- **The areas** are those outside, as you have drawn them: gross with windows and doors, net without them. Roofs count along the slope, without the overhang. Strips at the edges of floors are missing, so the sum is not the area of the building envelope.
- **Directions** come only when the project says where north is, for example `project north=15`<!-- frato: run -->.
- **The U-value** counts all the timber of the wall, with plates and lintels, and has three decimals. Windows have the value that you give the window as `uw`. If it is missing, or the program does not know a material, the field stays empty and a message names the part.
- **Heat capacity** is there twice: for the whole build-up, and inside, that is for the first 10 cm from the room and at most up to the insulation. For a wall between two heated rooms both sides count.
- **On the ground** lies a floor with nothing below it whose underside is at most 50 cm above the lowest wall foot in the house.

What the drawing does not say you enter with `envelopedata`. The command stands with the lists under “More”:

```
envelopedata room=1 heated=yes
envelopedata storey=EG heated=no
envelopedata wall=1 u_value=1.4 mass=500
envelopedata wall=2 neighbour=ground
```

- **Heated** goes for one room or for all rooms of a storey, and before the name. With `heated=preset`<!-- frato: pattern --> the name decides again.
- **U-value and mass** of old parts are often known from tables only. You give them for a `wall`, `floor` or `roof`, and the U-value for an `opening` too. An opening in a roof needs its `roof` as well. Without a number the chosen parts are meant, which works for a single body too. The list then says “typed”, with the U-value from the layers beside it.
- **Dormer window:** The roof and opening numbers identify a roof window, not the window drawn automatically in the dormer front. There is no way to enter a U-value for that window. If it is part of the heated envelope, the list gives only a subtotal and no heating load.
- **Neighbour** says what stands against the wall outside: a heated building (`heated`), the ground (`ground`) or nothing (`none`). For a floor, `ground` puts the free underside against the ground and `none` lets the drawing decide again.
- **Taking away:** an empty text such as `mass=""`<!-- frato: pattern --> takes a U-value or a mass away again.

FratoCAD 0.7.0 and older no longer open a drawing with such values. Once you take all of them away, they do again.

The list helps with planning and is no proof.

## Estimate heat loss and heating load

Under **Evaluate → Lists → More**, **Building heat loss** opens **Energy**.
Grey values are presets. For ventilation loss, enter the heated **gross volume**;
for the heating load, also enter the outdoor design temperature. **Apply** saves these
inputs with the drawing. Clear a field to remove its value.

In the same drawing, you can also use the command line:

```
envelopedata room=1 heated=yes
energydata volume=240 outside=-12
energylist heat.csv
```

With no file, only the answer is shown. Use an `.xlsx` or `.pdf` filename for the same
calculation as an Excel workbook or PDF. If a part that loses heat has no U-value, the total is blank;
the list names the missing part and gives the known subtotal.
If a heated room lacks a floor below or a ceiling or roof above, you get
only a subtotal and no heating load even when all U-values are known.
Areas are measured as drawn.
This is a planning aid, not proof of compliance or a heating system design.

**How the program calculates heat loss.** For each part multiply net area by U-value and by a factor. The factor depends on what lies on the other side: 1.0 for outside air, 0.6 for ground, 0.5 for a wall facing an unheated room on the same level, 0.8 for a ceiling below a cold loft and 0 for a heated neighbour.

Example with a heated gross volume of 40 m³ and half an air change per hour:

- Walls facing outside air: 38.20 × 1 × 1.0 = 38.20 W/K. Floor on the ground: 12 × 0.5 × 0.6 = 3.60 W/K. Ceiling facing outside air: 12 × 0.25 × 1.0 = 3.00 W/K.
- Thermal bridges: allowance × area counted, here 0.05 × 62.20 = 3.11 W/K. Together with the parts this gives 47.91 W/K.
- Ventilation: ventilation factor × heated gross volume. At 0.6, 0.7 and 1.0 air changes per hour the factor is 0.163, 0.190 and 0.270 respectively. Otherwise it is 0.272 × air changes per hour. Here 0.272 × 0.5 × 40 = 5.44 W/K. Do not use the clear volume from the room list.
- At 20 °C inside and −10 °C outside the difference is 30 K. Estimated heating load: (47.91 + 5.44) × 30 = 1600.5 W, about **1.60 kW**.

## The project above the list

If the drawing has a project name or number, both stand above every list, in Excel, CSV and on paper. How to enter them is in [Sheets](zeichnungen.md) under “Project, firm and title block”. Without a project the list begins with the headings. If another program reads your CSV files, mind the extra lines at the beginning.

## Other lists

- The U-values of walls, roofs with their dormers and floors with all layers (`uvalue`): see [Walls and roofs](waende.md).
- The parts around the heated rooms (`envelopelist`): see [above](#bauteile-für-die-energieberatung).
- The order for the joiner (`windowlist`): see [Windows](fenster.md).
- The hardware list (`hardware`): see [Joints](verbindungen.md).
- The staples, nails and screws of the sheathing (`sheathinglist`): see [Walls and roofs](waende.md).
- The site list with the screws between elements (`sitelist`): see [Detail groups](detailgruppen.md#elemente-verschrauben).
- The list of the assemblies (`assemblylist`): see [Assemblies and views](baugruppen-ansichten.md).
- Part sheets: see [Sheets](zeichnungen.md).
