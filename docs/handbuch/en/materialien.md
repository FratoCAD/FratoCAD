# Materials

The list of materials is the one place from which the program takes weight, colour, usual sections, stock lengths, prices and the values for heat and moisture. It comes with rows for solid timber, glued timber, sheets, insulation, foils, gypsum boards, plaster and screed, masonry, steel and glass. You change it, add rows of your own and write it out as a CSV file that Excel opens.

![The tab Materials in the lists, with the values of the row beech](../bilder/materialien.png)

In the window it is on the tab “Materials” of the lists (F4). On the left you see the rows with name, class, density, λ, price and origin (drawing, profile or built in), on the right the values of the selected row to change. Your own rows are at the top, below them the ones that ship, by their kind: first solid timber, then glued timber, sheets, insulation, foils and the rest. With “Show” you see only one kind. At “Grain” you see each one as a small picture in the colour of the material. If it says “Board” or “Plain” there and the program knows the material by its name or kind, it shows a pattern of its own: insulation as layers or beads, masonry with joints, plaster grainy. “Timber”, “Glued timber”, “Boards” and “Strands” stay as you choose them. A change to a kept or built-in row makes a row for this drawing. “Keep for all drawings” stores it in your profile.

In the German window the program asks back at `1.250` in density, price or heat capacity and leaves the old value as it is. Write 1250 or `1,25` there. For conductivity, µ and Sd a single point is a decimal point, also with three decimals. On the command line the way of writing below still holds.

## Where the program knows a material from

The material of a timber is a name that you type in the properties or with `material=`. The program looks for it in four places, in this order:

1. the rows of the drawing,
2. the rows of your profile (they hold for every new drawing),
3. the rows in the catalogue folder,
4. the rows that ship.

When saving, the drawing remembers all rows that its parts need. So if somebody opens it on another computer, the weights are right there too. Prices do not go into the drawing, unless you set them in the drawing itself.

If a name is nowhere to be found, the program does not know the density and gives **no weight**. In the lists the cell stays empty, the total only adds up what is known, and below it stands “Without the weight of 3 parts” with the names of the materials. Enter the density as for “Beech” below, and all weights are there. Parts without any material have no weight either. The button “Select them” on the remark selects them, then you give them one in the properties. Or type the line that the remark gives, for example:

<!-- frato: drawing ohne given balken 0;0;0 x3000 80x200 | balken 0;500;0 x3000 80x200 | balken 0;1000;0 x3000 80x200 -->
```
attributes #1-3 material=C24
```

<!-- frato: drawing main -->

## Setting a row

A row needs a name and, the first time, a density in kg/m³. Everything else is optional.

```
materialrow Beech density=700 kind=solid grain=plain class=D30 sections="80x120 100x160" stock_lengths="4000 5000"
```

The name is the first word. For kind and grain you use the keys from the table or the words you know (`glulam`, `board`, `foil`, `masonry`, `concrete`, `metal`). The values are called:

| Value | Meaning |
|---|---|
| `name` | name of the material |
| `name_de` | German name if the first one is English |
| `aliases` | other names, separated by `;`, a `*` stands for any text |
| `kind` | kind: `solid`, `glued`, `sheet`, `gypsum`, `insulation`, `mineral`, `masonry`, `concrete`, `plaster`, `covering`, `membrane`, `steel`, `glass`, `other`. It also decides what a cut face looks like |
| `class` | strength class, for example C24 |
| `density` | density in kg/m³ |
| `lambda` | thermal conductivity λ in W/(mK), the design value |
| `mu` | resistance to water vapour µ, one number or two for moist and dry: `20/50` |
| `heat_capacity` | heat capacity in J/(kgK) |
| `sd` | sd value of a foil in m, one number or from and to: `0.25/25` |
| `sections` | usual sections, for example `60x120 80x160` |
| `thicknesses` | usual thicknesses in mm |
| `sheets` | usual sheet sizes, for example `2500x1250`. If you enter your own here, new walls choose the sheet length from them |
| `stock_lengths` | stock lengths in mm for the cutting plan. What you enter here goes before the settings; only what you type in the cutting plan itself goes before that. The lengths that ship only hold if there is nothing of yours either here or in the settings: 5000, 7000, 8000, 9000, 10000, 11000 and 13000 for beams of C24, and 3000, 4000 and 5000 for boards up to 40 thick and at least 80 wide |
| `price`, `unit` | price and what it is for: `m3`, `m2`, `m` or `piece`. `1,250` is 1250 with the program in English, `1.25` is one and a quarter; with a thousands sign the program says how it has read it |
| `clear_price` | takes the price of the drawing away again. Then the one of the profile applies, otherwise the one in the catalogue folder |
| `colour`, `grain` | colour and grain in the 3D view: `timber`, `glued`, `planks`, `strands`, `board`, `plain` |
| `source` | where the values come from |

The field “Material” at “New elements” and in the properties proposes names while you type, the field “Section” the usual sections of the material before it.

If you set a row that is already there, everything you do not name stays as it was. With a new density the weights change at once. Undo takes it back.

A row changes one that ships without deleting it: the row of the drawing stands before it. This includes a price:

```
materialrow Beech price=1200 unit=m3
```

## Heat and moisture

From λ, µ and the sd value the program works out how well a build-up insulates and how tight its layers are. The rows that ship have values from public tables. Insulation is listed by its group: “Mineral wool 035” has λ 0.035. If you have the data sheet of your insulation, enter the design value, not the declared value (λD) of the maker.

```
materialrow "Hemp insulation" density=38 kind=insulation lambda=0.043 mu=1/2 heat_capacity=2100
materialrow "Climate membrane" density=400 kind=membrane sd=0.25/25
```

What is missing stays empty. Empty means unknown, never zero. With `lambda=0`, `heat_capacity=0` or an empty `mu=""` and `sd=""` you take a value away again, in the window you empty the field. If a name states another value than its row, for example “PUR 030” or “Vapour brake sd 10”, the value counts as unknown. Then you make a row of your own. OSB is in the tables with µ 30 to 50, makers often state much more for their boards. If you count on the board as a vapour brake, enter the value of the maker.

## Looking at, keeping and deleting rows

```
materials shipped=no
keepmaterial Beech
materialdrop Beech
materialdrop Beech kept=yes
materials shipped=yes
```

`materials` opens the tab “Materials” in the lists. For scripts it names the rows of the drawing, profile and catalogue folder, with `shipped=yes` also those that ship. `keepmaterial` stores the row with its price for all drawings (in the window: “Keep for all drawings”). `materialdrop` deletes the row of the drawing, with `kept=yes` the kept row from the profile. Rows that ship stay, a row of your own for the name covers them.

## Materials in the catalogue

A material taken from the catalogue stays with this drawing from its first use. If the workshop changes it, the drawing keeps its values and shows both. Use `materialrow` to change the drawing deliberately. A missing folder does not change a beam’s weight.

Put includes all your own profile rows, even those hidden by drawing rows. Unchanged copies of shipped materials stay out. Unlike ordinary file exchange, Get adds rows to your profile, not to the drawing.

<!-- frato: new -->
```
catalogfolder C:\Carpentry\Catalogue
materialrow Shopboard density=610 price=80 unit=m3
keepmaterial Shopboard
putmaterials Boards
getmaterials Boards
```

**Prices are omitted in both directions.** Use `prices=yes` both when putting and when getting the file if you want to pass on prices. Getting rows without prices preserves a local price. Where there is none, a price in the catalogue folder applies even without getting it. If a row with the same name differs in other ways, nothing is imported. Ctrl+Z cannot undo a profile import.

The order above applies to equally good matches. An exact name beats a word, and a word beats a pattern. Prices are looked up separately. For duplicates in the folder, the first file in alphabetical order wins. The program names both files; you can explicitly get either one.

## As a file

```
materialout materials.csv language=de
materialin materials.csv
```

`materialout` writes all rows to a file that ends in `.csv`. With `language=de` it is in German, without it in the language of the program. It does not overwrite a file that contains something else. Each name is with the row that holds for it in this drawing. German separates with semicolons and has the decimal comma, English separates with commas and has the decimal point. The file is UTF-8 with a mark, so that Excel reads the umlauts correctly. Other names are in one cell separated by `|`, lists such as sections and the two values of µ by spaces.

`materialin` reads the file: rows of the same name are replaced, the others are added. What is in the file as the program already knows it changes nothing. So if you write the list and read it straight back in, everything stays as it was.

Your own row goes before one that ships, even if that one answers to the same name. If two rows of the file mean the same material, the program names both and says which one holds: with equal names the last.

A price list from Excel needs the columns “Name”, “Density”, “Price” and “Unit”. As a unit `cbm`, `fm`, `sq m`, `lm` and `pcs` work too. If the program does not know a unit, it leaves the row out and names it. It also names columns that it can do nothing with. If one of them looks like the price, such as “Price €/m³”, it does not read the file, so that no price is lost. If the file has no prices at all, yours stay.

The program recognises separators, language of the header and decimal sign by itself. `1.250,50` and `1,250.50` are clear. `1.250` can mean 1250 or 1.25. Then it goes by the other numbers in the file, else by their separator, and tells you what it has read. If a row is faulty, it gives its number, and nothing changes.

A cell that begins with `=`, `+`, `-` or `@` is written with a `'` in front, so that Excel does not take it for a formula. When reading, it is dropped again.

## Your own rows for every drawing

Rows in your profile hold in every drawing until the drawing has a row of its own with the same name. Only you change your profile, in the window; an AI agent cannot.
