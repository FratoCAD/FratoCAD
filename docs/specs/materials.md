# List of materials

Our own words. Public sources: the standards named per row in section 4, the trade's published stock programmes
(KVH quality guideline, sawmill and board makers' public size lists), the tables for heat and moisture named in section 5, and what every office program does with a
table that the user can change. Nothing comes from another CAD product (`docs/independence.md`, catalogues). Code: the
data and its rules in a new crate `frato-materials` (no egui, no wgpu, no solid kernel); commands in
`frato-session/src/materials.rs`; the profile in `crates/fratocad/src/settings.rs`.

## 1. Data

One row per material. Names are matched like all names here: case and surrounding spaces do not matter.

| Field | Meaning |
|---|---|
| `name` / `name_de` | English and German name; both are looked up, the one of the window's language is shown |
| `aliases` | other spellings that find the row (`KVH`, `Fichte`, `BSH`); at most 20 |
| `kind` | `solid` (solid timber), `glued` (glued timber), `sheet` (wood-based sheet), `gypsum`, `insulation`, `mineral` (concrete, masonry, mortar), `covering`, `membrane`, `steel` (all metal), `glass`, `other`. It decides what a cut face looks like (`viewport.md`, "Cut faces") |
| `class` | strength class, text (`C24`, `GL24h`), may be empty |
| `density` | kg/m3, finite and positive; the weight is `density * net volume` |
| `sections` | usual sections `w x h` in mm (bars) |
| `thicknesses` | usual thicknesses in mm (sheets, insulation, coverings) |
| `sheets` | usual sheet sizes `length x width` in mm |
| `stock` | stock lengths in mm, as the cutting plan takes them (`lists.md`, section 3: those that somebody set go before the settings, shipped ones behind them) |
| `price` | a number and a unit `m3`, `m2`, `m`, `piece`; empty as shipped |
| `colour` | `#rrggbb` of the 3D view and the plans |
| `grain` | what the view shows: `timber`, `glued`, `planks`, `strands`, `board`, `plain`; for known materials that are `board` or `plain` it shows a finer pattern (`viewport.md`, "What things are made of"); a new row of `material.set` that says its kind and no grain begins with `timber` for solid, `glued` for glued, `plain` for steel, glass, covering and membrane, `board` for all others; the window shows a small picture of each, made by the view itself, in the colour of the row |
| `lambda` | design value of the thermal conductivity, W/(mK), above 0 and at most 1000 |
| `mu` | resistance to water vapour, how many times that of still air, 1 to 1e7: a lower and a higher value, for the moist and the dry material; one number is both |
| `capacity` | specific heat capacity, J/(kgK), at most 10 000 (`heat_capacity` in the command) |
| `sd` | for foils, which are sold by it: the air layer in metres that lets as much vapour through as the whole sheet, 0.001 to 100 000, one number or from and to. It counts before `mu` |
| `source` | where the values come from, one line of at most 240 characters; kept in files |

**What is not known is missing**, never zero: a row, a file or a drawing without these values is read as before, and what is worked out with them
names the material that lacks one (`u-value.md`). Asked for is `Materials::physics(name)`. It takes them from the row that the name finds, and the list, the file and the U-value
show and use the same ones. Rows of older drawings and of imported files have a name and a density only; when they enter the table, what they lack is taken from the shipped row of
exactly their name, not from one that only a pattern finds. A row that somebody set, or that came from a file with one of these columns, is marked (`heat_said`): what is missing in it is
not known, also if the shipped row has it. A row that has one of `mu` and `sd` means that one.

**A name that says otherwise.** Where only a word or a pattern finds the row, the name may contradict it: a group or a thermal conductivity in the name of insulation or masonry (`PUR 030`,
`EPS WLG040`, `0,030`), or a number behind `sd` or `µ` (`Dampfbremse sd 10`). Then this value is not known. Whoever needs it adds a row.

Limits: 1000 rows, texts 80 characters (`source` 240), 200 entries per list, numbers up to 1e9. Anything beyond is dropped when
a file is read, and a command that would go beyond is refused.

**Three layers, one reading.** The program's own rows (section 4), the user's rows in the profile, the rows of the
drawing. A name is looked up drawing first, then profile, then own rows; the first row that has it decides all
fields (rows are not mixed field by field). Within one layer a row that somebody wrote goes before a shipped row that lies there unchanged (from a file with
the whole list), whichever of its names fits; then a row's own name before its aliases; then the later row. `Materials::find(name)` is the only way anything asks; the lists, `check`,
the sheets, IFC, oversize, cutting plan, display and suggestions all call it. The old `Densities`, `USUAL_DENSITIES`,
the density map of the cadwork import and the colour table of `fratocad/src/scene.rs` go away.

**What a cut face shows** (`Materials::look`, field `filling`) comes from the kind. A row of the kind `other`, which rows
of old drawings and of imported files have, takes the kind that the program's own rows have for its name, else the name says it (foil,
membrane, vapour barrier), else its grain: `timber`, `planks` and `glued` are wood, `strands` a sheet. A name in no layer is wood unless
it says otherwise. `gypsum`, `mineral` and `membrane` are newer than the others; the rows for gypsum, plaster, screed, concrete and masonry
had `covering` or `other` in older drawings.

**Unknown names work, but have no weight.** A name that no layer has is never refused. Its display is wood in one of a few tones by the letters of the
name, and it has no usual sections. `Materials::weigh` gives no density for it, nor for the empty name: nobody knows what it weighs. Lists leave the cell empty
and say what the total lacks (`lists.md`, section 2), an element with such a part does not hang on the crane (`elements.md`, section 5) and goes on no lorry by itself (`loads.md`, section 2).
Entering the density with `material.set` brings all of it back, undo takes it away.

## 2. Profile and drawing

- Profile: `settings.json` key `materials`, the user's rows (array of objects with the fields of section 1). Bad rows
  are dropped one by one; the key stays as written for versions that do not know it. `--profile-folder` and
  tests build their own folder; the command line, MCP and tests never touch the real profile.
- Drawing: `model.json` key `materials`, as `names`: undone with the model, saved in the file, left out when empty,
  a row that cannot be read is dropped. `material.set` and `material.delete` change this table. When a drawing is
  saved, every name used by a part and found only in the profile is copied into it with every field except the
  price (frozen), so the weights are the same on another machine. A price is a workshop's purchase price and a
  drawing goes to customers: it is in the drawing only if someone set it there with `material.set`; otherwise it is
  looked up in the profile when the drawing is open. Old files: the density map of an older drawing (cadwork import)
  is read as rows with `kind other`, nothing else set; it is no longer written.
- New drawings start with an empty table of their own and read the profile below it. The window has "Use for new
  drawings" on a row: it writes the row to the profile (`Session` only reports it; the window does the writing).

## 3. Commands

| Id | Word de / en | Parameters |
|---|---|---|
| `material.set` | materialzeile / materialrow | `name`, `name_de`, `aliases`, `kind`, `class`, `density`, `lambda`, `mu` (`50` or `20/50`), `heat_capacity`, `sd` (`2` or `0.25/25`), `sections`, `thicknesses`, `sheets`, `stock_lengths`, `price`, `unit`, `colour`, `grain`, `source`; `lambda` and `heat_capacity` 0, or an empty `mu` or `sd`, take the value away; replaces the row of the same name in the drawing; a field left out keeps the value of the row that is found now (a new row starts from nothing but name and density) |
| `material.delete` | materialzeilelöschen / materialdrop | `name`; the drawing's row; own rows cannot be deleted, a row of the drawing hides them |
| `material.list` | materialien / materials | `all` (default: the rows the drawing and profile know; `all` adds the own rows); a view, no undo step; answer has `rows` and for each `layer` (`drawing`, `profile`, `own`) |
| `file.export_materials` | materialaus / materialout | `path`, `language`: `de`, `en`; each name once, with the row that counts: profile, drawing, shipped rows. A name or alias of one's own stands only in the row that wins it in this drawing, since the file has one layer and not three; a row that wins none of its names is left out, and a note names it. Up to 1000 rows besides the shipped ones |
| `file.import_materials` | materialein / materialin | `path`; rows that exist are replaced in the drawing, others added; a row that is known just so (in the drawing, else in the profile, or as shipped) is left out, so that a file read in unchanged changes nothing; of several lines of one name the last one counts, whatever was known before; notes name lines about one material and which of them counts, columns that say nothing here, and numbers that could mean two things; a bad row is refused with its line number and nothing is changed |

Programmatic calls never open dialogs. A failing command leaves the model unchanged; a good one is one undo step.
`edit.attributes`, `beam.create`, `panel.create` keep taking the name as text; nothing there is refused.

**CSV.** UTF-8 with a byte order mark, lines ending in CR LF, one heading line. A German file has the separator `;`,
the decimal comma and German headings (`Name (englisch);Name (deutsch);Aliase;Art;Klasse;Rohdichte;Wärmeleitfähigkeit;Diffusionswiderstand;Wärmekapazität;sd-Wert;Querschnitte;Dicken;
Plattenformate;Lagerlängen;Preis;Einheit;Farbe;Maserung;Quelle`), an English one `,`, the decimal point and English
headings (the same file as Excel of that country opens it). Reading takes either: the separator is the one that is
more frequent in the heading line (a first line `sep=;` is skipped), the headings of both languages are known, the
words of kind, unit and grain too (`Vollholz` or `solid`), and a number may have a comma or a point; the decimal sign of the
other language with two or more groups of three digits behind it (`1.250.000` in a file with `;`) is a mark of thousands. A number with both signs (`1.250,50`, `1,250.50`) has the last one for its decimals. With one group (`7.850`) the number can be
read in two ways: it follows the decimal sign that the other numbers of the file show, and the separator if they show none or both, and a note says how it was read.
No note where the sign is the decimal one of the separator and other numbers show it. What begins with a zero (`0.035`) is no thousand. Text is read as UTF-8, else as the old
Windows code page. Lists in a cell are separated by a space (`60x120 80x160`, `2500x1250`), aliases by `|` (one that belongs to a name is `\|`, and a backslash is `\\`). The sources of the shipped rows are German in a German file and are English again when it is read. The two values of µ and
sd have a space between them too: a spreadsheet takes `5/10` for a day in October. Text
that starts with `= + - @` is written with a leading `'` (spreadsheet formulas) and read back without it. At most
1 MiB and 2000 rows; the first bad line (no name, no positive density, a word that is no kind, a price without a unit
and so on) refuses the file with its number, and so does a quoted cell that has no end. Two things are gentler and one is stricter:

- A line whose price is for something unknown (`Sack`) is left out and named with its line; the others come in. Units are read as price lists write
  them: `cbm`, `fm`, `€/m³`; `qm`; `lfm`, `lfd. m`; `Stk.`.
- A column whose heading nobody knows is named in a note. A file without a column for prices takes none away.
- A heading that is about money but not understood (`Preis €/m³`), while there is no `Preis`, refuses the file: reading on would take prices away.

**Typed numbers.** The command line still uses the marks of its language: `1.250` is 1250 in German and 1.25 in English, with a note where the mark was taken for thousands.
The German material fields for price, density and heat capacity refuse an ambiguous point: write 1250 or 1,25. Conductivity and the moisture values µ and Sd accept a single point
as the decimal mark, including three decimal places. JSON numbers mean exactly what they say.
A price per unit is shown as it was typed, with all its decimals; amounts of money in the lists have two.

## 4. Own rows

Densities are mean values (EN 338, EN 14080: `rho_mean`) at the moisture the source states. Each value was read on a
public page (checked 2026-12-23); the shipped `source` text names a standard only where the page named for that
standard. *Confirmed* means the page shows the number; *indirect* means a second page that quotes the standard;
*unconfirmed* means no page was read and the value is a plausible round figure that someone must check.

| Material | kg/m3 | Page read | Status |
|---|---|---|---|
| Solid timber C16 | 370 | engineeringtoolbox.com/structural-softwood-strength-classes-d_1804.html (cites EN 338); blueprints.readthedocs.io, EN 338:2016 table 1 | indirect |
| Solid structural timber C24, KVH | 420 | same pages | indirect |
| Solid timber C30 | 460 | same pages | indirect |
| Glulam GL24h | 420 | hasslacher.com HNT-Brettschichtholz brochure (EN 14080, rho_g,k 385, mean 420); framedrawings.co.uk/timber/glulam | confirmed |
| Glulam GL28c | 420 | the same two pages (mean 420; characteristic 390) | confirmed |
| Glulam GL30c | 430 | the same two pages | confirmed |
| Solid wood panel (3-layer spruce) | 450 | producer data sheets: about 450 (zeg-holz.de listings, a 3-layer spruce data sheet); Mayr-Melnhof K1multiplan: above 410. EN 13353 gives no density | confirmed (data sheets) |
| LVL (Kerto-S type) | 510 | metsagroup.com Kerto-S declaration of performance, EN 14374:2004: mean 510, fifth percentile 480 | confirmed |
| Larch | 600 | LWF Wissen 69 (lfl.bayern.de das_holz_der_laerche_w69.pdf): 0.60 g/cm3 at 12 to 15 % | confirmed by search extract, not opened |
| Oak | 710 | same LWF page, table: 0.71 | confirmed by search extract, not opened |
| Pine | 520 | same table: 0.52 | same |
| Douglas fir | 510 | same table: 0.51 | same |
| OSB/3 | 600 | Agepan OSB 3 data sheet (sonaearauco.com), EN 300: at least 600. ISO 10456 may say 650; no page seen | confirmed as minimum |
| OSB/4 | 610 | Agepan OSB 4 data sheet: at least 610 | confirmed as minimum |
| Plywood (spruce) | 460 | Metsa Wood Spruce data sheet: mean 460 | confirmed (one maker) |
| Wood fibre board (sheathing) | 270 | STEICOuniversal data sheet: about 270 (wet process, EN 13171 / EN 14964) | confirmed (one maker) |
| Chipboard | 700 | dataholz.eu, component awropi01a; table of materials of the IWU energy tool (2011) | confirmed |
| MDF sheathing board (DWD, DHF) | 600 | dataholz.eu, component awrohi02a; Egger DHF data sheet: at least 600. These names were found as wood fibre board of 270 before | confirmed |
| Gypsum board | 700 | producer data sheets of plasterboard type A (Knauf 12.5 mm: 8.6 kg/m2, 688 kg/m3; BayWa: about 700); EN 520 minimum 680 | confirmed (data sheets) |
| Gypsum fibre board | 1150 | Habisreutinger data sheet, EN 15283-2: 1150 +- 50 | confirmed |
| Wood fibre insulation | 55 | STEICOflex 038 about 50, 036 about 60 (steico.com data sheets, EN 13171) | confirmed, between two products |
| Mineral wool, and the groups 032 and 035 | 30 | Isover Klemmfilz 035 data sheet: 30 or more (EN 13162) | confirmed as minimum |
| Impact sound insulation (mineral wool) | 130 | dataholz.eu, components gdhbvtxa01a and fdmnti01a | confirmed |
| Wood wool board | 370 | dataholz.eu, component awropi13a; IWU table: 360 | confirmed |
| EPS 035 | 20 | IWU table: 15, 20 and 30 | confirmed, middle |
| XPS 035 | 30 | IWU table: 25; tzb-info.cz table (CSN 73 0540-3): 30 | confirmed |
| PUR 025 | 30 | IWU table: 30; tzb-info.cz: 35 | confirmed |
| Cellulose insulation (blown, wall) | 50 | IBU declaration of loose cellulose (isocell): wall 35 to 65 | confirmed, middle of the range |
| Steel S235 | 7850 | design aids quoting EN 1993-1-1 clause 3.2.6; ArcelorMittal Orange Book | confirmed |
| Aluminium | 2700 | steel-buildings-in-Europe page quoting EN 1991-1-1 annex A: 27.0 kN/m3 | indirect |
| Concrete | 2400 | EN 1991-1-1 annex A: 24 kN/m3 plain, 25 reinforced (New Steel Construction page) | indirect |
| Brick masonry | 1800 | only a forum page: clay brick 1800 to 2000; EN 1991-1-1 and its national annex give values that no page showed | unconfirmed |
| Calcium silicate masonry | 1800 | DIN 4108-4:2017-03, table 1, row 4.2: a class of density | confirmed |
| Aerated concrete masonry | 500 | the same, row 4.3 | confirmed |
| Clay plaster | 1600 | the same, row 8.5 | confirmed |
| Loose fill (sand, gravel, chippings) | 1800 | the same, row 8.1.3 | confirmed |
| Roof tiles | 2100 | dataholz.eu, component sdrhzi01a: tiles of concrete or clay | one page |
| Vapour brake, underlay membrane | 1000 | dataholz.eu, components awrhhi01a and fdrhbi02a | one source |
| PE foil | 940 | de.wikipedia.org, Wasserdampfdiffusionswiderstand: polyethylene 920 to 980 | one page, middle |
| Bitumen sheet | 1200 | DIN 4108-4:2017-03, row 7.3.1 | confirmed |
| Float glass | 2500 | a product information sheet of soda lime float glass: 2500 at 18 degrees C | indirect |

Aluminium, concrete, brick masonry, pine and Douglas fir are rows so that the colours of steel, concrete grey and
softwood stay. Air has no row: a name for it is in no layer and has no weight, as every unknown name. The user's own rows
(and files from other programs, step 2) replace that.

**Order.** The rows of the drawing and of the profile come first, then the shipped ones by kind: solid timber, glued timber, wood-based sheets, insulation,
membranes, gypsum, mineral, coverings, steel, glass, other (`Kind::ALL`); within a kind by name. In the window the name is that of its language, and the
list can be narrowed to one kind. In `own.rs` the order is another one: the most specific pattern stands first.

Usual sections and sizes. KVH (Ueberwachungsgemeinschaft KVH agreement, March 2026, table 2, holzbau-deutschland.de):
widths 60, 80, 100, 120, 140, heights 100 to 240 in steps of 20; the marks of the table cannot be read from the file's
text, so every pair with height not less than width is taken (unconfirmed which pairs exist); stock lengths 5000 and
13000 (table 3), and between them 7000, 8000, 9000, 10000 and 11000, which dealers keep in stock (Weyland, KVH spruce NSI C24, shop.weyland.at: 5, 7 to 10 in
steps of 0.5, 11 and 13 m; Holz Henkel, stock programme: 5, 7.5, 8, 8.5, 13 m; read December 2026). No dealer with 6000 or 12000 in stock was found, so these are not
shipped. Boards of spruce up to 40 thick: 3000, 4000, 5000 (Rettenmeier, rough sawn boards, 3 to 5 m, rettenmeier.com). A row of one's own with the former
5000 and 13000 counts as shipped for the order of precedence, but keeps its lengths: nothing tells whether somebody meant them. The note of the plan names them as shipped earlier. Glulam (Hasslacher: widths 80 to 280 in steps of 20, heights 80 to 1280 in steps of 40; Baunetz:
standard 60/120 to 200/400): widths 80 to 240, heights 120 to 600 in steps of 40; no stock length shipped (the
sources give only maxima). Sheets: gypsum fibre 2500 x 1250, thicknesses 10, 12.5, 15, 18 (Habisreutinger, EN
15283-2); OSB 2500 x 1250 (dealer lists, ZEG data sheet 12 to 25) and 5000 x 2500 (Egger delivery programme), thicknesses 15, 18, 22, 25;
solid wood panel 5000 x 2050, thicknesses 13, 15, 19, 27 (Baunetzwissen); plywood 2500 x 1250, thicknesses 9, 12, 15,
18, 21, 24 (ZEG, WISA); wood fibre insulation 1220 x 575, 40 to 240 (STEICO); gypsum board 2000 or 2500 x 1250, 12.5 and 15 (Knauf, BayWa); mineral wool 40 to 240 is unconfirmed. Colours and grain: the values of the present display table, moved over
unchanged; the old name matching (parts of names, `*` wildcards in aliases) moves into the aliases.

## 5. Heat and moisture of the own rows

Design values, facts of public tables. A number stands for the page it was read on (2026-12-23). **Twice** means that two of them show the value or
the group of values it lies in; **once** that only one does; **not confirmed** that no page shows it for this material.

1. DIN 4108-4:2017-03, tables 1 and 2, in the state gazette of Lower Saxony, Nds. MBl. 3 f/2019, where it is published as a technical building rule:
   <https://www.niedersachsen.de/download/140014/Nds._MBl._Nr._3_2019_vom_24.01.2019_AB_6.pdf>. A newer edition is of 2020-11; it was not read.
2. BR 443, *Conventions for U-value calculations* (2019), section 3: <https://www.cibse.org/media/wzrjrf3l/conventions-for-u-value-calculations.pdf>
3. The table of µ after DIN EN ISO 10456:2010 on <https://de.wikipedia.org/wiki/Wasserdampfdiffusionswiderstand>. The standard itself is not public.
4. dataholz.eu (Holzforschung Austria), layers of the components awrhhi01a, awrohi02a, awropi01a, awropi13a, sdrhzi01a, gdhbvtxa01a, fdmnti01a
5. Kassel, Bauphysik 22 (2000), and Lignum, both in `u-value.md`; table of materials of the IWU energy tool (2011)
6. <https://www.tzb-info.cz/docu/tabulky/0000/000068_katalog.html> (CSN 73 0540-3)
7. Data sheets of makers: fermacell gypsum fibre board, STEICOflex 036 and 038, STEICOuniversal, Egger DHF, Metsä Kerto-S and -Q, isofloc (approval
   Z-23.11-280) and isocell. No row names a maker.
8. Wikipedia: Wärmeleitfähigkeit; Table of specific heat capacities

| Material | λ | µ | c | Read in | Status |
|---|---|---|---|---|---|
| Softwood: C16, C24, C30, glulam, pine, Douglas fir, boarding | 0.13 | 20/50 | 1600 | λ 2, 5; µ 3 at 500 kg/m3, 4: 50; c 4 | twice; c once. 4 has 0.12 for 450 kg/m3 |
| Larch | 0.155 | 35/125 | 1600 | halfway between 500 and 700 kg/m3 of 2 and 3 | not confirmed |
| Oak | 0.18 | 50/200 | 1600 | λ 2, 5: 0.20 at 800; µ 3 at 700; c 4 | λ twice, µ and c once |
| Solid wood panel, cross-laminated timber | 0.13 | 20/50 | 1600 | 4: 0.13, 50 | λ twice, as softwood |
| LVL | 0.13 | 60/80 | 1600 | λ, µ 7 | λ, µ twice; c not confirmed, as timber |
| Plywood | 0.13 | 70/200 | 1600 | λ 2; µ 3 at 700 | once; c not confirmed, as timber |
| OSB/3, OSB/4 | 0.13 | 30/50 | 1700 | λ 2, 4; µ 3; c 4 | λ twice, else once. Makers and 4 state µ 150 to 300; whoever counts on a sheet as vapour brake sets the value of its maker |
| Chipboard | 0.13 | 20/50 | 1700 | λ 4, 5; µ 3 at 900; c 4 | λ twice. 4 has µ 50 to 100 |
| MDF sheathing board | 0.14 | 11 | 1700 | λ 2, 4; µ, c 4, 7 | twice |
| Wood fibre board | 0.050 | 5 | 2100 | λ 1 (0.048 declared), 7; µ 3, 7; c 4 | λ, µ twice, c once |
| Wood fibre insulation | 0.040 | 1/2 | 2100 | λ 1 (0.038 declared); µ, c 7 | twice |
| Cellulose insulation | 0.040 | 3 | 2110 | 7: up to 50 kg/m3 | λ twice (0.039, 0.040); µ, c once |
| Mineral wool | 0.040 | 1 | 1030 | λ 4; µ 1, 3; c 4 | twice; c once |
| Mineral wool 032, 035; EPS 035, XPS 035, PUR 025 | the group | 1; 20/100; 80/250; 40/200 | 1030; 1270; 2060; 1500 | the group is the design value times 1000 (baunetzwissen.de, Wärmeleitgruppe); µ 1; c 4, for foams 6 | λ, µ twice; c once |
| Impact sound insulation | 0.036 | 1 | 1030 | 4 | once |
| Wood wool board | 0.090 | 2/5 | 2000 | λ 4, 5: 0.093; µ 1, 4; c 4 | twice; c once |
| Gypsum board | 0.25 | 4/10 | 1050 | λ, µ 1, 2, 3; c 4 | twice; c once |
| Gypsum fibre board | 0.32 | 13 | 1100 | 7 (two sheets); 4: 0.32, 21, 1100 | twice |
| Gypsum plaster | 0.70 | 10 | 1000 | 1 | once; c not confirmed |
| Lime and lime-cement plaster | 1.0 | 15/35 | 1000 | 1, λ 8 | twice; c not confirmed |
| Cement screed | 1.4 | 15/35 | 1000 | 1, λ 5 (schweizer-fn.de) | twice; c not confirmed |
| Clay plaster | 0.73 | 5/10 | 1000 | 1 | once; c not confirmed |
| Concrete | 2.0 | 80/130 | 1000 | 4; µ 3 | λ, c once, µ twice |
| Brick masonry | 0.81 | 5/10 | 1000 | 1 | λ, µ once; c not confirmed |
| Calcium silicate masonry | 0.99 | 15/25 | 1000 | 1; µ 3: 15/20 | λ once; c not confirmed |
| Aerated concrete masonry | 0.16 | 5/10 | 1000 | 1; µ 3: 6/10 | λ once; c not confirmed |
| Loose fill | 0.70 | 3 | 1000 | 1, 4 | twice; 4 has µ 1 |
| Steel | 50 | tight | 470 | λ 2, 6; c 6: 490, 8: 466 | twice, c between |
| Aluminium | 160 | tight | 880 | λ 2; c 6: 870, 8: 897 | λ once, c between |
| Float glass | 0.76 | tight | 840 | λ 6, 8; c 6, 8 | twice |
| Bitumen sheet | 0.17 | 20 000 | 1470 | 1; c 6 | once |

Looked at again after a review (2026-12-23) and left, because these sources do not settle more: the heat capacity of XPS (2060) and EPS (1270) is what 6 prints, though one would expect
the same for both; `building-envelope.md` uses it. For plywood 3 has 50/150 at 300 kg/m3 and 70/200 at 700, and nothing near 460. For glass 6 and 8 have 0.76; standards for windows are said to use 1.0,
which no page here shows.

*Tight* is 1e7, more than any layer needs to count as tight (`u-value.md`, section 4). Mineral materials without a page for c have that of concrete. Foils
have an sd value and no λ: they are too thin to count for heat. *Vapour brake sd 2 m*: a producer sheet of that value, usual in new houses according to
enbw.com; *PE foil sd 100 m*: 0.2 mm thick, two producers, a third states 110; *underlay membrane* 0.02 m: two producers, dataholz.eu allows up to 0.3.
Roof tiles have none: they lie outside of the air gap.

## 6. Price and lists

A row with a price shows it in the part list, order list and material summary (`docs/specs/lists.md`): the column
`price` (`order_price` in the order list, by the ordered sizes) holds what the row costs, the last row the sum. The
quantity is by unit: `m3` the volume, `m2` the area of a sheet part (length x width, else the surface that the
caller gives), `m` the length, `piece` the count. A part whose material has no price, or a price for a measure the
part has none of, shows an empty cell and is left out of the sum. Then the column `unpriced` ("Ohne Preis") stands
beside the sum and counts those parts, so that a sum never looks complete when it is not. When every part has a
price that column is left out; when no part has one, neither column is there.
Prices are numbers in the user's currency; no currency sign is stored.

## 7. Tests by hand

- Weight: 60 x 160 x 3000 C24 = 0.06 * 0.16 * 3.0 = 0.0288 m3, times 420 = 12.096 kg. The same part named "Eibe"
  (in no layer): no weight, the total of both 12.096 kg with a remark on 1 part. With a row of 640: 18.432 kg, together 30.528 kg, no remark.
- Layers: row "C24" 450 in the drawing, 430 in the profile: 450 wins, 0.0288 * 450 = 12.96 kg; deleted: 430, 12.384 kg.
- Frozen at save: part "Larch" found only in the profile (610, price 80); file written and read with an empty profile: 610, and the text of the file contains no price.
- CSV round trip: density 420.5 is `420,5` in a German file, `420.5` in an English one; both read back as 420.5.
  `=1+1` in a name survives as text.
- Price: 0.0288 m3 at 450 per m3 = 12.96; 3 m at 5 per m = 15; 4 pieces at 2 = 8.
- Heat: an old row "C24" with a density only has λ 0.13 of the shipped C24; "Bergwolle", which no row has, has none, though a pattern for wool exists.
- Hostile: 1001 rows, a density of -1 or NaN, a 2 MiB file, a name of 10 000 characters: refused or dropped, nothing
  changes, no panic.

## 8. Decisions

1. Three layers, drawing first, copy at save without price (2026-12-23).
2. Unknown names have no weight (2026-12-26; before, 420 was assumed and said).
3. Oversizes stay in the table of names; a material carries stock lengths only. Stock is used by the cutting plan only
   where the command and the settings give none.
4. OSB/3 and OSB/4 are two rows.
5. The U-value is no value of a material but of a build-up (`u-value.md`); a material has λ.
6. Insulation by its group, no brands (2026-12-23).
