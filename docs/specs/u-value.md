# U-value and sd value of walls, floors and roofs

What `frato_materials::heat` and `list.u_value` work out from the layers of a construction. It is a **help for planning and no proof**: the answer, the
list (below its rows) and the window say so, once, and that a professional is to check it. Values of the materials: `materials.md`, section 5.

Sources (read on 2026-12-23). The standard itself, ISO 6946, is not public; its rules are taken from papers and conventions that state them, in our words.

1. K. Höttges, University of Kassel, *Bauphysik* 22 (2000) no. 2, on the U-value of layers with timbers, with a worked example:
   <https://www.uni-kassel.de/fb6/bpy/de/forschung/veroeffentlichungen/Publikationen00/Hoettges_UWert6946>
2. BR 443, *Conventions for U-value calculations* (2019): <https://www.cibse.org/media/wzrjrf3l/conventions-for-u-value-calculations.pdf>
3. Lignum, U. Ragonesi, on the U-value of timber constructions:
   <https://www.lignum.ch/files/_migrated/content_uploads/U-Wert-Berechnung_bei_inhomogenen_Holzbaukonstruktionen_01.pdf>
4. Still air layers: <https://www.haustechnikdialog.de/SHKwissen/1326> and the table of the calculator on fmtfacade.com, which agree
5. DIN 4108-4:2017-03, as in `materials.md`: which value of µ counts, and from which sd value on a layer is tight

## 1. The method

Resistance of a layer: `R = d / λ`, d in metres. From air to air come the two surfaces (2):

| heat goes | inside Rsi | outside Rse |
|---|---|---|
| up (floor and roof up to 60°) | 0.10 | 0.04 |
| level (walls, roofs steeper than 60°) | 0.13 | 0.04 |
| down | 0.17 | 0.04 |

Towards another room, and behind a ventilated air gap, Rsi counts on both sides.

A layer with timbers has two resistances side by side. The **combined method** (1, 2, 3) takes the mean of two limits:

- **Upper limit R'**: the heat goes straight through all layers. Every way through (stud or insulation, batten or air) has its share f of the area and its sum
  of resistances R_T; `1/R' = Σ f / R_T`.
- **Lower limit R''**: in every layer the heat spreads evenly. A layer with timbers has `1/R = Σ f / R_part`; then all layers are summed.
- `R = (R' + R'') / 2`, `U = 1 / R`.

Timbers of one direction and one spacing lie behind each other: a batten on a stud is one way through. All others are taken as crossing each other, so their
shares are multiplied. With `R' > 1.5 · R''` the method does not hold (3), as with steel studs; there is **no U-value** then, and it is said why.

The answer has two decimals, and three below 0.1. Not counted, and to be known: screws and other fixings, gaps in the insulation, rain on inverted roofs
(corrections ΔU of the standard), and what happens at corners, windows and floors.

## 2. Air

**Still air** has a resistance by its thickness (4), read in between in a straight line:

| mm | 0 | 5 | 7 | 10 | 15 | 25 | 50 | 100 | 300 |
|---|---|---|---|---|---|---|---|---|---|
| up | 0 | 0.11 | 0.13 | 0.15 | 0.16 | 0.16 | 0.16 | 0.16 | 0.16 |
| level | 0 | 0.11 | 0.13 | 0.15 | 0.17 | 0.18 | 0.18 | 0.18 | 0.18 |
| down | 0 | 0.11 | 0.13 | 0.15 | 0.17 | 0.19 | 0.21 | 0.22 | 0.23 |

Thicker than 300 mm it has no value, and that is said.

**A ventilated gap** and all layers outside of it do not count, and Rse is Rsi (2). A wall and a roof have one where, outside of what carries them, the
first layer of battens has nothing between them or the first layer called air stands. What carries a wall is the layer of studs; without studs it is the
thickest sheet or masonry, and without these the thickest layer that is neither battens nor air. So the battens behind a lining inside a wall of solid timber are still air. That it is open to the outside is an assumption; the answer names it. An
air gap that is closed is written `konterlattung 40 + Luft`. Inside, and in floors, air is always still.

## 3. What the layers mean

- **Between timbers.** `Layer::fill`, written behind a plus sign: `ständer 160 C24 + Mineralwolle 035`, `lattung 60 + Holzfaserdämmung`, `lattung 30 + Luft`.
  Only framing and battens can have it. It makes no part and is in no list of parts. Studs without it: nobody said, so there is no U-value, and the
  answer shows how to write it. The ready outer walls and the shipped groups 160 and 200 have mineral wool 035; inner walls have none.
- **Studs**: share of timber = width / spacing. If the studs are less deep than their layer, the rest of it is the fill without timber.
- **All timber as built.** Plates, lintels, corners and studs beside openings make the share larger; for BR 443 (2) 15 % is usual. The command therefore names a second
  U-value of walls: divide the timber volume by the volume of the same framing layer down to stud depth. Follow its own ends at corners and tees,
  its foot and its top, and take out the openings once. Neither the drawn length nor the outer length of the envelope need be the length of the plates.
  The first value is that of the build-up, as in tables of build-ups and in most
  programs; the second is nearer to the wall that stands there. Both are called what they are, in the answer and as two rows in the file: with the studs of the grid only, with all timber of the wall.
- **Floors**: `between` in `floor.frame`: insulation, foils and air between the joists, from their underside. What is left above it is still air. Share =
  width / spacing of the joists, twice with double joists; trimmers, rims and blocking are left out. With nothing between the joists and nothing below them one sees them, and they do not count. The answer and the row of the whole say so: without the layer of the joists, as nothing is said to be between or below them. Rafters are treated the same.
- **Roofs** (`roof.md`, section 8) have a U-value once they have layers. Share = width / spacing of the rafters, the greatest one if they stand evenly; hips, purlins and
  trimmers are left out. `between` is counted from the underside of the rafters. If less than their height is filled, the rest above the insulation counts as ventilated, with
  air that is named below it, and so all above it does not count. This is an assumption. `dämmung 160 Mineralwolle; luft 40 Luft` fills rafters of 200 and says that the gap is closed.
  Towards another room every gap is still air. Air on air is one layer. With nothing between them the rafters
  have still air behind a lining, and do not count where one sees them. The flattest side decides which way the heat goes.
- **[Ceiling at the ties](roof.md#11-ceiling-at-the-collar-ties)**: an additional construction
  under the same roof number (`part=ceiling`, no dormer). Use the tie share and upward flow to the cold loft,
  not the rafters or layers above them. The slope keeps its own value.
- **Dormers** have three values each: roof, cheeks (one value, both are built alike) and front. The roof has the layers of the roof below it, between
  rafters of the section and the pitch of the dormer: if they are lower, less insulation lies between them. Cheeks and front are walls with the layers of the
  dormer, always towards the outside unless `towards` says otherwise, and have the second value with all their timber too. The front counts
  without its window. If the roof has no layers, that is said, and cheeks and front are worked out all the same.
- **Which side is cold.** Walls go to the outside, unless their group says inner wall or they are the same from both sides; floors go up into another room.
  `towards=outside|room|ground` and `flow=up|down` say otherwise for one answer. A face that touches the ground has no surface resistance; a floor there has the room above it, and a roof never lies on it.
- **Foils** without a thermal conductivity have no resistance to heat up to 3 mm (our own limit); a thicker one is named as missing. Foam is no foil. A foil without a known sd value leaves the U-value and takes the sd value of the whole away.
- **Missing** thermal conductivities are named, and then there is no U-value. A missing value never counts as 0.
- **Sizes** that are no number above zero, more than 100 layers, or timbers in more than four directions and spacings are refused: no U-value, and it is said why.

## 4. Vapour

`sd = µ · d` in metres for every layer, a foil has its own sd value. Still air has µ = 1. µ has a lower and a higher value, so sd is a range. The whole is the sum
on the way between the timbers, up to the ventilated gap. From 1500 m on it is called tight to vapour (5). The program judges nothing: whether the
build-up dries out is a matter for a calculation of moisture (Glaser, DIN 4108-3), which this is not.

## 5. Where it is seen

- `list.u_value` (`uwert`, `uvalue`): `path` (CSV or XLSX), `wall`, `roof` (with its dormers), `floor` (without a number all), `towards`, `flow`, `language`. It changes nothing. The window asks for no file: without a name
  there is only the answer. The answer has for each
  construction `u_value`, `resistance`, `upper_limit`, `lower_limit`, `timber_share`, `as_built`, `sd_m`, `surfaces`, `layers` with λ, R and sd of each,
  `missing_lambda`, `missing_mu`, `left_out`, and one line in words; for a part of a dormer also `dormer` with its number and `part` (`roof`, `cheeks`, `front`). The list has one row for each layer and the limits.
- The values of a construction have the same under `heat`. The window shows the U-value as a column of the tab of constructions, and with the chosen one the
  line in words; the layers come up under the mouse. For a roof these are the values of the roof itself; those of its dormers are in the command and its list.

## 6. Worked out by hand

**A published wall** (1): 12.5 mm board 0.21; 16 mm chipboard 0.13; studs 80 at 800 (share 0.1), 140 deep, 0.13, wool 0.04; 35 mm wood wool board 0.093; 20 mm
render 0.87; Rsi 0.13, Rse 0.04. Without the studs: 0.13 + 0.0595 + 0.1231 + 0.3763 + 0.0230 + 0.04 = 0.7519.
Through the stud + 0.14/0.13 = 1.8288; beside it + 0.14/0.04 = 4.2519. R' = 1/(0.1/1.8288 + 0.9/4.2519) = 3.7545. The layer of studs:
1/(0.1/1.0769 + 0.9/3.5) = 2.8571, R'' = 3.6091. R = 3.6818, **U = 0.272**. The paper has 3.75, 3.61, 3.68 and 0.27.

**Our outer wall 160**: OSB 15 (0.13); studs 60 at 625 (share 0.096) with mineral wool 035; gypsum fibre board 15 (0.32); then a ventilated gap, so twice 0.13. Without the studs:
0.26 + 0.1154 + 0.0469 = 0.4223. Through the stud + 1.2308 = 1.6530; beside it + 4.5714 = 4.9937. R' = 1/(0.096/1.6530 + 0.904/4.9937) = 4.1823. The layer:
1/(0.096/1.2308 + 0.904/4.5714) = 3.6265, R'' = 4.0487. R = 4.1155, **U = 0.243**. sd: OSB 0.45 to 0.75, wool 0.16, board 0.195: 0.81 to 1.11 m.

**A floor**, heat goes up into another room: gypsum board 12.5 (0.25); battens 60 at 500 (0.12), 30 of still air 0.16; joists 80 at 625 (0.128), below 100 mm of wool 0.040, above
100 mm of air 0.16; OSB 22 (0.13); twice 0.10. Four ways through: joist and batten 0.12 · 0.128, and so on. R' = 3.0421, R'' = 2.7044, **U = 0.348**.

**A roof** as `dachaufbau insulated` makes it: gypsum board 12.5 (0.25); battens 50 at 500 (0.10), 30 of still air 0.16; rafters 80 at 800 (0.10) with 200 of mineral wool 0.040;
boards 24 (0.13); then the counter battens, so twice 0.10. Four ways through: R' = 4.8216, R'' = 4.6813, **U = 0.210**. With 160 of wool the gap above it is taken as
ventilated and the boards do not count: R' = 3.7814, R'' = 3.6804, **U = 0.268**.

Towards a room (`towards=room`) the gap is still air and nothing is left out, also not the counter battens 50 at 800 and the battens 50 at 335 with 30 of air:
R' = 4.6185, R'' = 4.3639, U = 0.223. With 120 of wool and 40 of named air, 40 are left and all 80 are open: R' = 2.9583, R'' = 2.8640, U = 0.344.

**A dormer** of 15° on a roof of 45° with the layers of `insulated`. The rafters of the roof are 80 x 200, so those of the dormer are 200 · cos 30° = 173, in steps of
20: 160 high, with 160 of the wool. Its roof without battens and rafters: 0.2 + 0.05 + 0.1846 = 0.4346. Rafter 1.2308 or wool 4.0, batten 0.2308 or air 0.16:
R' = 1/(0.01/1.8962 + 0.09/1.8254 + 0.09/4.6654 + 0.81/4.5946) = 3.9974, R'' = 0.4346 + 0.1651 + 3.2653 = 3.8650, **U = 0.254**. Cheeks and front of OSB 15, studs 60 at
625 of 120 with mineral wool 035 and gypsum fibre board 15, no gap: without the studs 0.13 + 0.1154 + 0.0469 + 0.04 = 0.3323.
R' = 1/(0.096/1.2553 + 0.904/3.7608) = 3.1561, R'' = 0.3323 + 1/(0.096/0.9231 + 0.904/3.4286) = 3.0521, **U = 0.322**.

**A wall of solid timber**: gypsum board 12.5 (0.25); battens 60 at 500 (0.12), 40 of still air 0.18; solid wood 120 (0.13); wood fibre board 140 (0.050); then a ventilated
gap, so twice 0.13. Without the battens 0.05 + 0.9231 + 2.8 + 0.26 = 4.0331. Through a batten + 0.3077 = 4.3408, beside it + 0.18 = 4.2131.
R' = 1/(0.12/4.3408 + 0.88/4.2131) = 4.2280. The layer: 1/(0.12/0.3077 + 0.88/0.18) = 0.1894, R'' = 4.2225. R = 4.2253, **U = 0.237**.

## 7. Limits

No corrections ΔU, no thermal bridges, no metal studs, no moisture calculation, no summer heat; the heat capacity of the materials is for `list.envelope` (`building-envelope.md`), whose U-value is this one with all the timber that is known.
