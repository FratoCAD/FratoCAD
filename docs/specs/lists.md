# Lists: layouts, oversize, cutting plans, output

Our own words. Public sources: the list chapters named in `workflows.md` section 3.9 (columns, sort keys,
sums, units, bar optimisation with stock length, saw kerf, front and end cut), the standards named in
section 4 for densities, and the textbook problem of one-dimensional cutting stock. The code is in
`crates/frato-lists`, which knows neither session nor kernel; the caller hands over rows.

## 1. Layouts

A **layout** is data (serde, JSON in the user profile). It has a name in German and English, a list of
**columns**, **sort keys**, **group keys** with subtotals, a **filter**, the switch **merge equal rows**
and the switch **grand total**. Keys that this version does not know are kept when a file is read and
written back (`extra` maps on the layout and on each column). Unknown column fields are kept too, with whatever
unit and decimals a newer version gave them, and show as empty columns.

A column has a field, optionally a unit, decimals, a heading of its own and a width. Fields: number, name,
group, subgroup, storey, element number, element, assembly, material, colour, role, count, width, height, length, order width, order height, order length,
volume, volume each, order volume, weight, weight each, how many parts have no weight, surface, board area, running metres, order running
metres, comment, an attribute by key, and the share of another column in its total (in percent). Units by
kind: lengths mm, cm, m; areas m2; volumes m3; weights kg. A unit of the wrong kind is refused.

- **Merge equal rows:** rows are equal if all their non-summing cells are equal as shown. Counts, volumes,
  weights, surfaces, running metres and shares add up. Without merging every element is a row. The group keys belong
  to what is compared, whether a column shows them or not, so a row never carries the sum of two groups.
- **Sorting:** group keys first, then the sort keys, each up or down. Text compares without case and with
  digit runs as numbers ("S2" before "S10"). Numbers go before texts and empty values last, in the file as in the window.
- **Numbers of own fields:** one reading for typing, sorting and writing (`typed_number`): digits with a comma or a point, at most 15 of them
  and 9 behind the sign, no exponent and no mark of thousands. Such a cell is a number with the decimals that were typed; what an old drawing has otherwise stays text.
- **Two columns of one field** are allowed, for example the length in mm and in m. Each has a key of its own in the table
  (`column_keys`: `length`, `length#2`), by which the window shows, sorts and sets it.
- **Grouping:** after each group a subtotal row for all summing columns, one per level. A grand total row
  closes the list. The subtotal of a group without a name says so ("Σ ohne Gruppe"). In xlsx both are `SUBTOTAL(9, ...)` formulas, so nested subtotals are not counted twice.
- **Filter:** patterns (`*` matches anything) for name, group, material and role, and a choice of
  section kinds. Several patterns of one kind are alternatives; the kinds all have to match.
- **Built in:** production list, order list, sheet list, material summary (columns in the code,
  `builtin_layouts`). The filter narrows each of them to a group, `storey` to a storey. The production list has a column for the
  storey as soon as one has a name.
- **A saved view** (`view`) narrows a list and the plans for bars and boards to what the view shows. Whether something is hidden at the moment
  does not count, and the view on the screen does not change. Together with a group or a storey, a part has to fit all of them. An element is in the
  element list if the view shows any part of it, and stands there with its whole weight. Rooms and loads are in no view:
  `list.export` refuses `view` for them, and the window does not offer it. Numbers are the same with a view and without.

**Only the visible or the chosen parts** (`parts` in `list.export`, `list.cutting`, `list.boards` and `list.insulation`; `docs/specs/workflows.md`, 3.9). `visible` leaves out
what is hidden at the moment, `selected` everything but the chosen parts. A group, a storey and a saved view narrow it further. The default is `all`: that
something is chosen or hidden never changes a list by itself. With nothing chosen, `selected` is refused. Numbers stay as they are, so a number
says fewer pieces than the drawing has. Rooms and loads refuse it, and the element list takes an element whole, as with a view.
With `selected` a part list says which of the chosen parts it does not hold: bought parts, auxiliary parts and those excluded by name are all named, three in the note and the rest in the
details. What a group, a storey, a view or the filter of the list leaves out is wanted: one note with the number is enough.
The window has the tick "Only visible parts" as soon as something is hidden, and as long as it is on; it holds for the rows, the written list and the plans for bars and boards.
There is no tick for the chosen parts: a click on a row chooses its parts, and the list would shrink to that row. Whoever wants them hides the others first.

**One table for each** (`list.export` with `each`; `docs/specs/workflows.md`, 3.9 and 3.14). One run writes a table for every `storey`, every `group` or
every saved `view`, in any list but those of the rooms and the loads, which refuse it.

- **Files:** `.xlsx` gives one file with a sheet for each table, `.pdf` one with pages for each. `.csv` gives a CSV file for each, `<stem>-<name>.<ending>`, and the name that was
  given is not written itself. A file with such a name is replaced, as the chosen one is. Signs that a file or a sheet cannot have in its name are replaced or left out, and of
  two equal names the second gets ` (2)`; case does not count. A message names the files; the answer has `files` and `tables`.
- **Above the headings,** below the project, each table says what it is about: `Storey: EG`.
- **Which:** storeys and groups that differ only in case are one. Storeys are in their order from the bottom, groups in that of people, views in the order in which they were saved. Parts
  without a storey or a group have a last table, `Without storey`, so that none is missing. A table without rows is left out; if all are, the command is refused.
- **Together with the filters:** `storey`, `group` and `view` narrow each table. With `each=view`, `view` says which views are meant, as patterns with `*`
  separated by `;`. A part that several views show is in the table of each.
- **Numbers** are those of the drawing, the same in every table. A message is said once, with the tables before it that it is about (`Each table`, or up to five names).
- Everything is worked out before the first file is written. 200 tables at most.
- The window offers it beside the filters ("Tables"), for the written list only. A kind that is narrowed down to one is not offered.
- *Decision:* which views have lists of their own is said by a pattern, not by a mark that is kept in the view, so the file of a drawing stays as it is.

**Lists of one's own.** A user keeps up to 100 layouts, each with a name that no other has (case does not matter). They
lie in the profile (`settings.json`, key `own_lists`, an array of layouts; `lists` is what the window remembers of the part lists), not in the drawing, and stand beside the delivered ones: in the window,
in `list.export` (`own`) and for agents, who may use them but not change them, as with materials. That holds for an agent beside the window and
for `--mcp` without one, which reads the settings and writes none.

The profile is **no part of the undo** of a drawing: making, changing and deleting such a list is no step of undo, `edit.undo` never
brings one back, and the window asks before it deletes one.

| Id | Word de / en | What it does |
|---|---|---|
| `list.layout` | eigeneliste / ownlist | makes the list `name` or changes it. `from`: the list it begins with, a delivered or another one of one's own; without, the list of this name, else the production list. A copy of a delivered one has the columns that it shows for this drawing, own fields and storeys included. `new_name` renames. What is left out stays |
| `list.layout_delete` | eigenelistelöschen / ownlistdrop | takes `name` away |
| `list.layouts` | eigenelisten / ownlists | the lists with everything that is set in them, and the fields that there are; notes name both for people; changes nothing |
| `file.export_layouts` | listenvorlagenaus / listformsout | writes one (`name`) or all to `path` |
| `file.import_layouts` | listenvorlagenein / listformsin | reads them from `path` |

The values of `list.layout` are texts whose entries are separated by `;`. `columns`: `field:unit:decimals:heading`, where everything behind the field may be missing
(`length:m:2:Länge fertig`). `sort`: a field, with `down` behind it for falling. `subtotals`: up to 4 fields. `only_names`, `only_groups`, `only_materials`: patterns;
`only_sections`: `rect`, `round`, `panel`. `merge` and `total` are switches. An empty text takes everything away, except the columns. A field is written with its key or its heading in either language, an own field
with its key or title or as `attr:KEY`, a share as `share:FIELD`, a formula as `=FORMULA`. A field that nobody knows is refused, unless the list has it already (from a newer version). A column that stays keeps
what this version does not know of it; of two columns of a field the one is meant that is more like the entry. `role` is read and not offered: a list has the production parts only.

- **Formulas.** A column can be worked out from others: `=weight/running_metres`, `=count*length/1000`, `=2*(width+height)`. A formula has numbers (a comma or a
  point, no mark of thousands), fields that are numbers, own fields where they hold one, `+ - * /` and brackets, and at most 199 characters. Shares, texts and other formulas
  are refused. A field counts in its usual unit, whatever its column shows: mm, m for running metres, m2, m3, kg. In a list it is typed with keys or headings; of
  several headings that fit the longest counts. A name in square brackets is a field whatever signs are in it. A file has the keys, own fields as `[attr:KEY]`.
  The result has no unit and two decimals unless others are set, and without a heading of its own it is called as the formula reads. It is empty where a value is missing or something is divided by 0.
  - It is worked out for the row as it stands in the list. With equal rows merged, parts stay apart if they differ in a field of the formula that does not add up, such as the length.
  - It is summed only where the sum of the rows is that of the formula: a field that adds up (count, volume, weight, price, ...) times or divided by what does not,
    and sums and differences of such. A weight by the metre has no sum. Money in it is added up as it is written.
  - It can be sorted by, but no groups are made by it. A version that does not know formulas keeps the column and shows it empty.
- A name whose settings keep it out of a delivered list is kept out of the lists that began with that one (`base`).
- `by_element` puts the parts of each element of a wall, a floor or a roof together, in the order of the numbers of the elements, in every list of parts,
  delivered or one's own: the name and the number of the element are the first columns, unless the list has them, and its sums stand below its
  rows. Groups that the list has stay, within each element; four levels at most. Parts without an element come together too.
- `by_assembly` does the same for assemblies. The column "Assembly" says the number and the name, `3 Truss`, and the groups are in the order in which
  people count. A part belongs to the innermost assembly around it that has a number or a name; parts that are only joined are in none. Assemblies with
  the same number and the same name, as equal trusses have, are one group with the parts of all of them. With `by_element` as well, the
  assemblies stand within the elements. The tick is there as soon as the drawing has an assembly.
- No list has the name of a delivered one in either language, that of the element list included.
- **How many:** 100 layouts, 64 KiB each and 512 KiB together. A command that would go beyond is refused and says the number: the settings, which hold them, are read up to 1 MiB.
- **File:** JSON, `{"fratocad_lists": 1, "lists": [layout, ...]}`, at most 1 MiB and 100 layouts; another number than 1 is refused. Every layout is checked as a whole: number of columns, units, decimals, length and
  characters of all texts. One that fails refuses the file, and nothing is read. A list that is there already with the same content is left out, also if it came in with a number behind its name; another one of the same name comes in as `NAME (2)`.
- **Files that are handed on** (lists, presets, materials) follow one rule. The name has the right ending (`.json`, `.csv`). A file that is there is written over only if it is one of the same
  kind. What could not be read again is refused before anything is written, with the number that is allowed. Reading takes no more than the limit, also if the file grows meanwhile.
- The drawing does not name them. If a list that is asked for is not on this machine, the delivered one named in `layout` is made instead, and a note says so. The window does the same for the list that was
  shown last.
- The **element list**, the **site list** of the screws between elements ([element-screws](element-screws.md)), the **room list** ([rooms](rooms.md)) and the **window list** are tables of their own and no layouts; they have no lists of one's own.
- The **drawing list** (`drawings`) is one of them too: every plan that was printed, every plan that is kept in the drawing (`drawings.md`), every element that has none yet, and every part number, each with
  its state `up to date`, `out of date`, `not printed yet` (kept plans only) or `not drawn yet`. It is worked out from the model as it is and compares like `sheet.check`. A number that is left on auxiliary timbers only stays in it, out of date and with 0 parts; one that no timber carries is not in it. With a storey or a group it has the drawings that show something of it. Source: `workflows.md`
  3.12, "drawing manager"; that it is a list like the others is ours.
- **In the window:** "Own list" beside the choice of the list opens the settings at the left of the rows, on four pages whose names always stand above them: columns; sorting and sums; which parts; name and file. The columns are a list with ticks, and beside it stands what is set for the chosen one: its place, once more, unit, decimals, heading. Every change is made by `list.layout` at once, so the rows
  beside it are the result, and a list made in the window is the same as one made by commands.

**Surface.** The area of all faces of the finished part, from its solid (`Geometry::area`), measured only for a list that shows it. It plays no part in prices: a price per
square metre is for panels.

**Length.** The length of a beam, a round timber or a body is that of the finished part: along its axis from the first to
the last point of its solid, tenons included. It comes from the kernel (`Geometry::bounds` in the frame of the part). An end that
is within 0.001 mm of the drawn one counts as drawn. Production list, order list, cutting plan, order number, part sheet
and the inspector use it; the inspector shows the drawn length before it if the two differ.
Written it is never shorter than the timber: the digits shown are rounded up, in lists, order sizes, cutting plan, sheet
and inspector (4000.04 is 4000.1). Less than 0.001 mm is the rounding of the kernel and does not count. The row and the
sheet of parts that are equal within the tolerance have the longest of them.
A panel has no axis and keeps the extent of its outline. A part without a solid is listed with the raw timber, and
a note names it. The cutting plan leaves it out: a row and a note name it, the note with the reason. BTLx has the same length for every part with a solid and leaves out and names a part without one (`btlx.md`); the comparison of equal parts has the length of the raw part.

**Numbers.** Lists, part sheets and BTLx files take their numbers from one place (`Session::numbering_now`). A stored
number stays, also if the part was changed since. A part without one shares that of its equals. Parts that differ
under one number are kept apart: a row, a sheet, an entry and a count for each kind, and a note that names them and the line
that numbers them anew. Which parts are equal is always told from the whole drawing, also when only some of them are
written. What then has no number gets the next free one in the list only, with a note if others have one.
The window shows the notes of a list above its rows (`ListView.notes`), the same ones as `list.export` gives.

**In the window** the lists are read at a glance, the files have every digit:
- "Length" is that of the finished part in every list, also in that of all timbers. The drawn one is a column of its own, "Length as drawn", as soon as one of them differs by
  more than 0.05 mm. While the solids are being built the drawn length stands in its place.
- A number that the part does not have yet stands in brackets (`ListRow.is_number_proposed`). If no part has one, a line says how to give them. The files are as before.
- Volumes have three decimals, weights one, and a side is 80 or 80.5. A column whose decimals somebody chose keeps them (`ListColumn.has_own_decimals`).
- No column is left out. If they are wider than the place, a line below the rows names those out of sight; a click on it goes there. The bar beside it, the wheel with Shift and
  Shift with the arrows move the columns.
- The tick "Cutting plan" shows the plan in the place of the list, the one that `list.cutting` writes with the same stock, saw kerf, trims, group, storey and saved view
  (`CommandHost::cutting_plan`). The fields show the usual values as hints. `trim_end` without a value is as `trim`.

**Money** is written with two decimals, and a sum is the sum of the lines as they are written, in the window, csv and xlsx alike.
Volumes and weights are summed as they are.

**Own fields** of the kind number are numbers in the table, each with the decimals that were typed; what cannot be read as a number stays text.

## 2. Oversize, rounding, weight

An **oversize rule** has a match (material, section size, name pattern; empty means any) and per
direction an oversize and a rounding step. The first rule that matches wins. Order length is
`length + oversize`, rounded up to a multiple of the step (a step of 0 does not round). A value that
exceeds a multiple by less than 1e-6 mm does not tip over. The same for width and height. A rectangular timber is
ordered and cut with its smaller side first, so that 60 x 120 and 120 x 60 are one size; rules look at the sides as drawn. The list
shows finished and order length side by side; their difference is one more column choice
(order length minus length is the allowance).

**Weight** is density times exact volume. Densities are changeable; the table of usual values carries
its source per entry (`USUAL_DENSITIES`). It is a starting point: values vary with moisture and
product, and the user is meant to replace them with the data sheet of the product bought.

A part whose material no layer knows, or that has none, has **no weight**: the cell is empty and the part is no row with others that have one. The total and every sum adds up what is known; with nothing known it is empty,
never 0. One remark goes with every such sum, in the window, in the answer and below the table in the file (CSV, Excel, PDF) and on the plan sheets: how many parts are left out, how many of them have no material, up to 10 names of the others, and lines that work as they stand: one for each of the first three materials, with the number to put behind it, and one that gives all parts without a material one (`attributes #1-3,#7 material=C24`). The ranges have no other part in them; of more than ten the first are named. The button chooses these parts, whose properties have the material, or else opens the list of materials.

**A sum that leaves parts out says so itself.** If some parts have a weight and some have none, every list with the column `weight` gets the column `unweighed` ("Ohne Gewicht") beside it, which counts the parts without one in rows, subtotals and total. In CSV and Excel the weight stays a number. In the window and in a PDF that column is not there, and the weight reads `mind. 551,7` / `at least 551.7`. The list of assemblies has the same. In the element list and the load list the total has "mindestens, ohne Nr. 2" in the column for remarks.

## 3. Cutting plan for bars

Pieces of one material and one section are cut from stock lengths. Input: pieces (length, count), stock
lengths (each with an optional number in stock), saw kerf, trim at the start and at the end. A bar of
length `L` offers `U = L - trimStart - trimEnd` for pieces; `n` pieces need `sum(length) + (n - 1) * kerf <= U`.
The kerf of the cut that frees the last piece lies in the trim or the offcut.

- **What is best:** the fewest pieces left over, then the least total length of bars, then the fewest bars, then the fewest different
  lengths. The same length given twice is one with both numbers.
- **Exact search** (`sawing.rs`), if the list is small enough by its different lengths, not by its pieces: every rest that the list can
  have gets its best plan, from the smallest on, with the lengths that never run out; the longest piece of a rest is sawn next. Then each numbered bar
  is offered to every rest, one after the other. 36 equal rafters are 37 rests. `optimal` says that no plan has fewer pieces left, less length or fewer bars of that length.
- **Larger lists:** each stock length alone gets a plan, all together, and of up to 8 lengths the combinations, the most promising first. Such a plan is the better
  one of best fit decreasing and of filling bar after bar with the least waste; then a few bars are taken again and again and divided anew by the exact search.
  Among these plans, those within 0.5 % of the shortest count as equal, and the one with the fewest bars is taken. But for that a plan is never longer
  than with one of the lengths alone. A note says when a plan is not proven to be the best.
- **Limit** (`effort.rs`): one number of steps for all sections of a plan and all combinations together, never a time, so a plan is the same on every machine.
  Sections that need little get it, the others share the rest. The steps for each length alone do not depend on the other lengths. When they are used up, the best plan so far stands.
  Beyond each length alone there are 8 million steps, so that seven lengths stay quick; with many sections of a dozen different pieces a plan is about half a percent longer than with 100 million.
- **Lower bound:** `ceil(sum(length + kerf) / (U_max + kerf))` bars. Tests compare against it.
- Pieces longer than every usable stock, and pieces after the stock counts are used up, are listed as
  not placed, equal lengths in one line with their count. Nothing fails.
- **Stock lengths:** those given to the command, else those in a material row of one's own, else those of the settings, else the shipped ones of the
  material, else 13000. What somebody set never loses to shipped data; a row of one's own whose lengths are still the shipped ones (made for a price, say) counts as shipped here.
  Boards up to 40 thick of wood take 3000, 4000, 5000 instead of the shipped ones; for a longer piece the shortest shipped length of the timbers that it fits with the trims comes with them.
  If they were not typed, a note of the plan says for each material which lengths it took and where they are from. The window offers
  the setting as a hint only, so that it is not taken for something typed.
- **Saw kerf and trims:** those given to the command, else those of the settings, else 5 and 10. A trim at the start that is typed alone counts for both ends.
  If nobody typed or set trims, the usual ones give way for a piece that is as long as a bar or shorter by less than them: it takes that bar whole, if this
  makes the plan better, and a note, the row and `without_trims` of the bar say that nothing is left to trim there.
  A kerf above 30 mm, and trims that leave nothing of the longest bar, are refused with the value and the usual one, whoever asks.
  On a typed line all loose lengths belong to the stock and a loose path is the file; kerf and trims go by name only. A loose number below 100 is refused with that hint.
- **Pieces without a bar:** a note says how many and the longest. Without any bar the waste is left empty, not 0.
  What is from the settings is named in a note.
- The section is written as in the order list: one decimal, never less than the timber, the decimal sign of the language.
- **Result per section and material:** bars with their pieces, offcut per bar, waste in percent
  (`(stock - pieces) / stock`, so kerf, trims and offcuts all count), totals. As a table for output. Timber and steel have
  a sum each if the plan has both (`steel-beams.md`), and no waste of both together.
  In the answer `bars` counts the bars of both; `waste_percent` is that of the timber, or that of the steel if the plan has
  nothing else; `steel_waste_percent` is there only if the plan has both, else it is null.

**Boards by the metre** are planned like timbers, by material and section.

- **What is one:** a panel of a wood material that has no sizes of boards (no `sheets` in its row, no kind sheet or gypsum). In a layer of boards
  the layer says so and gives the width; a panel on its own is one if it is at most 300 wide and at least 4 times as long as wide, both measured on the
  rectangle around it. So boards with slanting ends stay boards when their wall is taken apart or comes from an IFC file.
- The length of a board is the one along it. Upright boards of a wall therefore stand in the lists with their length and width, not those of the outline.
- One narrower than its layer has them comes from a whole one: the plan counts the whole width, and the row, behind the length, and `ripped_to` of the piece say to what it is ripped.
  The order list asks for the whole width too. Oversize goes to the width and the thickness as in the order list.
- Joints are those of the model. The answer has `boards` (pieces) and `board_metres`, and a note says both.
- **Order list:** running metres as for timbers and, only if there are such boards, their area beside them in m2: the width that is bought times the order length, so a slanting one counts with the rectangle around it. A price per m2 is for that area.
  Volume, weight and price keep their meaning, and the order volume is that of what is bought: a price per metre is still not used for a panel, for its rows were priced by volume or area before.
- **Other lists:** the running metres of the material summary stay those of the timbers alone. In lists of one's own the field, and formulas with it, take in the boards.
- **Nothing left out in silence:** each of the two plans has a note and `not_in_plan` with what it does not contain and where that is: the parts of the other
  plan, the panels that neither has (their material has no sizes, or they are of wood and too wide or too short for a board), and the parts whose name keeps them out. Both plans and these add up to all
  parts of the lists. Bought windows and doors are no parts there; they have their own list.

### Whole boards

`list.boards` answers how many boards of which size to order for the panels of the drawing. The tick "Whole boards" shows the same plan in the window.

- Pieces are the panels with their order sizes, per material and thickness. A piece that is no rectangle counts as the rectangle around it, with a note.
- **Sizes:** those typed (`2500x1250`, `5x2800x1250` for five of them), spaces around the sign do not matter, else those of the settings, which are the same value as the field above the plan, else `sheets` of the material row, else 2500x1250 for the kinds sheet and gypsum. Other
  materials are left out and named. At most 10 sizes. A note says where the sizes are from.
- **Cuts** go through from edge to edge (guillotine), each takes the kerf; a piece may be turned by 90 degrees. No regard for the grain, which a note says.
- Of several sizes the plan with the least area of boards is taken: each size is tried as the first, and what does not fit or finds none left goes to
  the others, the smallest first. This is a heuristic (`bin-packing`), not the proven minimum. Pieces are planned in lots of 200, dealt out evenly, so the time grows with their number and not with its square.
- One number of steps for all materials and thicknesses limits the search. Up to about 250 pieces in all, eight unfinished plans are followed side by side in each of seven ways to
  lay the pieces, beyond that four, two or one; beyond about 2000 the way that is best for the first lot is taken for the others. A note says so. The steps do not depend on the sizes, so
  that several sizes are never worse than the best one alone.
- A size that the saw leaves nothing of is refused and named. Timbers of a material that comes in boards are in the plan for bars, and a note counts them.
- Names of materials that differ in capital letters are different materials, as in the other lists.
- In the window the settings, sums and notes stand beside the rows where there is room, so that six rows are in sight at the usual height. The plan for bars has them there too.
- If less board would do without the kerf (two halves of 1250 from 2500), a note says what would be enough. It goes by area, for
  without a kerf another size may be the best.
- **Table:** per board what is cut from it and the largest rest, equal boards in one row, and a subtotal per material, thickness and size with the boards to order.
  Pieces without a place are named as in the plan for bars. No reserve for breakage is added.

### Insulation and membranes

`list.insulation` (`dämmliste`) says how much insulation and membrane to order. The tick "Insulation" shows the same in the window, and `list.export` writes it with
`layout=insulation` and everything as usual. No other list has any of this, and none changes by it.

- **What counts:** what fills the room between studs, joists, rafters and battens of walls, floors and roofs, with gables and dormers, and every layer that makes no parts if it is
  insulation or a membrane. The word `insulation` that somebody typed for the layer goes before its material; then the material decides, and last the word `membrane`. Air counts for nothing. Other layers without parts, such as a screed or plaster, are named in a note. So is insulation that is drawn as boards: it has parts,
  numbers and a place in the panel list already.
- **Net quantity:** without openings and without what the timbers take. Between the timbers the volume is the one in the weight of the element (`elements.md`, section 5), from the same code, so both give the
  same kilograms, element by element, also between battens and for a layer over the timbers. The area is the volume divided by the thickness. Bays that a lintel or a thin stud makes thinner have a row of their own thickness. The weight needs a density that a material row knows; without one the cell is empty and a note names the material. Insulation
  on the outside of an element counts here and not in its weight, and a note says so.
- **Rows** (`by`): `material` has one for each material and thickness, `element` the same within each element, and `bay` one for each size of piece between the timbers. A wall, floor or roof that is not taken
  apart is a place of its own, and so is a dormer, unless all its parts are in the assembly of an element.
- **Pieces:** a bay is what is left between the timbers that go all through the layer, in the middle of its thickness. Where a side leans, as at a hip rafter, whose sides are upright and not square to the slope, the piece is as
  long there as at any other height, only shifted. Its width and height are those of the box around it, its area is the net one, and the angle is that of its longest oblique edge to the
  width. What prints the same is one row, whatever notches it has; a remark says that a piece is notched if more than 10 cm² of the rectangle are missing. Where timbers take a quarter of the thickness or more but not all, such as a lintel, there is a piece of its own, as thick as what is left; less, such as a purlin in the notches of the rafters, is pressed into the
  piece and only its volume goes. What is narrower than 10 mm or smaller than 100 cm² is no piece; a last row has the sum of it, so that volume and weight of `bay` add up to those of `material`. A
  layer that no timber divides is one row without a size.
- `oversize` makes the pieces larger, once in width and once in height, and never the net quantity. Loose material is not cut and gets none.
- `waste` in per cent has columns of its own beside the net quantity.
- **Ordered by:** loose material (cellulose, what is blown or poured) by weight or volume, mats and boards by area. That goes by the names of the material: the word somebody wrote, then those of its row. If
  neither says it, all three stand there and the column says so. *Decision:* no new value in the material rows, for the file format stays as it is.
- **Membranes:** the net area, and from rolls the length: strips lie along the wall, along the eaves or along the longer side of a floor, the first at the lower edge, each `overlap` over the one before (100). Each
  is as long as the face is there. Over a gap up to 2 m, such as a door, a window or a small recess, it runs on; behind a longer one it begins anew, so a courtyard is saved. *Decision:* nobody cuts a roll for a door, and 2 m is
  the widest usual one. The strips of a divided wall run over the joints of its elements, unless the rows are by element: then each
  element has its own. The width is the smaller side in `sheets` of the material row, else `roll`. Without either there is only the area.
- **Example:** a wall of 4000 × 2700 with a roll of 1500 and an overlap of 100: two strips cover 2900, so 8.0 m of roll or 12.0 m² for 10.8 m².
- **Above the headings** the list says the overlap, the oversize, the waste, and which membranes have no width of a roll. None of these values is kept in the file.
- **Prices** as in the other lists: only if some material has one. A price per piece counts only for pieces, one per metre only for rolls. The order price is that of the roll and the waste.
- One note names the walls, floors, roofs and dormers of which nobody said what is between their timbers. That is no fault.
- A click on a row chooses the parts of the elements that it comes from.

## 4. Densities (usual values, kg/m3)

| Material | Value | Source |
|---|---|---|
| Spruce / C24 | 420 | EN 338, mean density of strength class C24 |
| Larch | 600 | [LWF](https://lfl.bayern.de/mam/cms04/waldschutz/dateien/das_holz_der_laerche_w69.pdf), mean density at 12 to 15 % moisture |
| Oak | 710 | [LWF](https://lfl.bayern.de/mam/cms04/forsttechnik-holz/dateien/w75_das_holz_der_eiche-eigenschaften_und_verwendung_bf_gesch.pdf), mean density at 12 to 15 % moisture |
| Glulam GL24h | 420 | EN 14080, mean density of GL24h |
| LVL | 510 | Producer data sheets for LVL-S (EN 14374 gives the characteristic value 480) |
| OSB/3 | 600 | EN 12369-1 and producer data, 550 to 650 |
| Gypsum fibre board | 1150 | EN 15283-2 and producer data, 1000 to 1300 |

Larch and oak are checked against the linked publications; the others are from the standards and data sheets
named and were not looked up again. The user can change every value.

## 5. Output

One plain table (`ListTable`: columns with heading in both languages, unit, alignment and whether they
add up; rows of kind data or subtotal; a totals row) feeds the writers. The old `frato_command::Table`
converts into it.

- **CSV:** as before (separator, decimal sign, BOM). Text that could be taken for a formula gets an
  apostrophe, also behind `,` `;` a tab or a line break inside it (there `+` and `-` only if the piece holds `(`, `|` or `!`, so `EG, +2,80 m` stays). Text with one of these or a quote stands in quotes.
- **xlsx:** numbers are numbers with a number format of their decimals, one header row (bold, bottom
  line), frozen below it, column widths from heading and content, subtotal and total rows as formulas
  with the computed value stored. Text is always a string cell, so `=1+1`, `+x`, `-x` and `@x` stay
  text. No macros, no links, no external references. Headings in the language asked for. A sheet name
  and the document title carry the list title.
- If the drawing has a project name or number (`part-sheets.md`, "Title block"), they stand in lines of their own above the headings,
  in xlsx with an empty line below them. Without them nothing stands there, and a CSV begins with its headings as before.
- **On paper** (`docs/specs/workflows.md`, 3.9, step 5): a name that ends in `.pdf` gives pages to print, in every command that writes a table.
  - The first page has the title, the project, and what the table is about, at the right the logo of the firm or its name. The others repeat it in one line.
    The headings stand on every page; at the foot are the name of the drawing, the date, and `Page 2 of 5` through the whole file.
  - The paper is chosen by the columns: A4 upright if everything has room, else A4 landscape, and A3 landscape for what is still too wide. Letters are 2.2, 2.0 or
    1.8 mm high. Texts wider than 60 mm have several lines, and in landscape the widest give way first. Numbers are never broken, cut or rounded. If they have no room on
    A3, the command is refused and names `.xlsx`.
  - Sums are bold with a line above, and never begin a page: the row before them goes along. What a sum is of reaches over the empty cells after it and has several lines, so
    that the long name of a group widens no column of numbers. A cell has 500 characters at most, then an ellipsis.
  - The edge for the punch from the settings of the sheets is kept free. 5000 pages at most.
  - *Decision:* no parameters for paper and size of the letters; the columns decide. The pages are no drawings, so `sheet.check` does not know them.
- Limits: at most 1,000,000 rows, 200 columns, text cut to 32,767 characters.

## Alterations

Ordering (`order`), panels to buy (`sheets`), the priced material summary (`material`) and both
cutting plans include only new work and report existing and demolished omissions in one line.
Order, material and both cutting files and answers also identify bought parts, auxiliary
parts, solid courses and timber wall infill in scope. In the material summary report new infill
separately by material (clear face and net volume), outside the priced totals.
The same new-work rule applies to insulation, hardware, sheathing fasteners, element screws, windows and
load plans. The order, material and cutting answers name later openings in existing walls:
the framing for each still belongs to the old wall and must be ordered separately.
IFC, STEP, STL, GLB, part sheets, element and drawing lists include all stages. Report the
counts of existing and demolished parts included. The number on a part sheet and in the tables of
a plan counts only what is to be made; a small line below it names the rest ("Also 1 existing, 1 demolished"; on a plan
also "1 bought in", whether new or old). That line stays with its row at the end of a column or page. Where
all is old, the state stands in place of the number ("3 existing"). The element list has the state column of the
production list, as its last one and only in a marked drawing. Demolished elements are listed with their weight, but
they are not in the total and have no lifting points; the counts stand in the file too.
`sheet.plans` by element draws none for elements that go. Its answer and the drawing list name them ("Without a plan:
1 demolished (Wall 7)"); so does the refusal if nothing else is left. BTLx is for the saw: like the order it leaves out existing and
demolished parts and names each. Existing parts go in only if they are chosen one by one (`elements`, a selection), not
by `material`, `name` or `element`; demolished parts never do.
The production parts list includes all three states, with a state column only in a marked
drawing. Keep different states in separate rows even for identical parts. On this list
`list.export state=existing|demolished|new|after` limits both parts and solid wall summaries.
After means existing and new. Count omitted parts and give example names within the scope. Assembly counts, volumes and weights use
the after state, omitting assemblies that become empty. BTLx, crane and weights of the building
exclude demolition; say so once in the command answer. Ten existing posts of which three are
to go give ten posts in the production list, three in the demolition list, seven in the finished
building and nothing to order.
