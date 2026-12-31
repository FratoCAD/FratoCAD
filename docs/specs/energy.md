# Heat loss, heat for a year, before and after

What the house in the model loses, what it needs in a year, and what a change to it brings.
**A help for planning and comparing.** No energy certificate, no proof under the law, no application for subsidies, no sizing of a heating plant; list, answer and window say so once.

It stands on `list.envelope` (`building-envelope.md`, below: *envelope*): its parts, areas, borders and U-values are taken as they are. Numbers in brackets are the sources at the end.
Order: envelope stage 1, then **A** heat loss, **C** before and after, **B** heat for a year, then envelope stage 2, **D**, **E**.

## 1. A: heat loss

| | Formula | Unit |
|---|---|---|
| Transmission | `H_T = Σ A · U · F + ΔU · A_sum` | W/K |
| … per m² | `H'_T = H_T / A_sum` | W/(m²K) |
| Ventilation | `H_V = k · Ve`, or `0.34 · n · V` with the air volume V of the rooms if no Ve is known | W/K |
| Heat load | `P = (H_T + H_V) · (inside - outside)`; an estimate, not EN 12831 | W |
| Shares | walls, windows, doors, roof, ceilings, floor, thermal bridges, air: each in W/K and per cent of `H_T + H_V` | |

`A` is the net area of a part, for an opening the area of its rough opening; `A_sum` is the sum of all these areas except those that border on `heated` or `neighbour`.

**Factor F** by `borders` [1, annex 1, table 3]:

| | F |
|---|---|
| `outside`: wall, window, door, roof | 1.0 |
| `unheated`: ceiling, collar ties or knee wall towards the loft | 0.8 |
| `unheated`: other walls and floors, such as those to a garage or porch | 0.5 |
| `unheated`: floor or wall to a cellar; `ground` | 0.6 |
| `heated`, `neighbour` | 0, and not in `A_sum` |

A cold space above a ceiling counts as a loft, one below a floor as a cellar.
For a **wall** to a cold room on the same level, use the loft factor only if **more than
half** its clear plan area lies directly under a roof and **more than half** lies directly
over heated rooms. Measure the two shares separately. A tie on either side is not a
majority (allow 1 mm² for rounding after a turn). A small platform or a narrow strip
missing at the roof edge therefore need not change the factor. Take the nearest space
under each part, not the name, number or order of storeys. A lower cold room screens
a heated one.

| Cold room beside a heated room | F | Why |
|---|---|---|
| Garage, with or without a cellar under the house alone | 0.5 | Nothing heated below the garage |
| Garage over its own cold cellar | 0.5 | Cold below |
| Garage over a heated cellar, only a roof above | 0.8 | No terrain level is recorded; indistinguishable from a loft. Neither drawing zero nor the lowest wall is a ground datum |
| Loft over heated rooms, with or without a cellar, even if the lowest storey is called 1 | 0.8 | Heated below and only the roof above |
| Cold room beside a heated one under the same roof, heated storey below | 0.8 | Its neighbour does not change what is below it |
| Loft over a cold upper storey, heated ground floor | 0.5 | The heated floor is not directly below |
| Cold room with another storey or ceiling between it and the roof over at least half the area | 0.5 | At most half is directly under the roof |

These are our rules for recognising the spaces. The factors are means over a heating season; using them for the coldest day too is our simplification, and the list says so.
With `ground` the outer surface resistance is 0 [1, footnote 1 of table 2], as in *envelope*, section 2.

**k** is 0.270, 0.190 or 0.163 W/(m³K) for an air change of 1.0, 0.7 or 0.6 per hour [1, annex 3 no. 8]. For any other n it is `0.272 · n`, that is 0.34 Wh/(m³K) for air and 0.80 m³ of air in each m³ of Ve; both are our reading, and give the three values of the text when rounded (0.272, 0.190, 0.163).
The same text has 0.76 Ve as the air volume of dwellings up to three full storeys [1, annex 1 no. 2.4], but not in this formula.

### Before the closed envelope (stage 2)

- **Areas** are "as drawn". The strips at the edges of floors are missing, so H_T is too small: in the house of 1962 the edge of the floor above the ground storey alone has 0.22 · 36.96 = 8.1 m², or 11 W/K, 3 % of H_T.
- **Volume**: Ve is typed (`volume`). Without it the air volume of the rooms is used as soon as the program has one. Without either there is no H_V, no heat load, no shares and no B; H_T is there all the same.
- The result always says which it was: `areas`: `as_drawn` | `closed`; `volume_from`: `typed` | `closed` | `rooms` | `null`. The list has it in words in its first lines.
- Once the envelope is closed, its own Ve counts. A typed one is then left out with a note that gives both, for it could be an old one.

### If something is missing

A part without a U-value has a row with area and empty heat loss. Then H_T, everything that rests on it and the shares are empty (`null`), and `missing` names the parts. The sum of what is known is given as `h_t_known` and is called incomplete. **Nothing is guessed**, no U-value is taken by age of the house.

## 2. B: heat for a year

**Which text.** The simplified procedure for dwellings of the Energieeinsparverordnung (EnEV). It was there in 2002, 2004 and 2007; EnEV 2009 has none for dwellings any more. We take **EnEV 2007, annex 3 no. 8.2, table 2** [1], because it alone knows existing houses. For a good house (first class) it has the numbers of the older versions.

`Q_h = F_GT · (H_T + H_V) - η · (Q_s + Q_i)` in kWh/a, with `A_N = 0.32 · Ve`, `Q_i = q_i · A_N`, `Q_s = Σ I_s · 0.567 · g · A_window`

| `(H_T + H_V) / A_N` in W/(m²K) | F_GT kKh/a | η | q_i kWh/(m²a) | I_s SE to SW | E, W | NW to NE | roof window under 30° |
|---|---|---|---|---|---|---|---|
| under 2 | 66 | 0.95 | 22 | 270 | 155 | 100 | 225 |
| 2 to 4 | 75 | 0.90 | 29 | 410 | 300 | 215 | 455 |
| over 4 | 82 | 0.85 | 36 | 584 | 480 | 400 | 745 |

- **Direction** is the `compass` of the opening: SE, S, SW; E, W; NW, N, NE. A roof window of 30° or more counts as an upright one. Without `north` there is no Q_s and no Q_h.
- **0.567** is a fixed number of the text for shading, frame and slanting sun together. So there is no value for shading to type: it would count twice.
- **g** belongs to the glass. A door without glass has none and gets no sun: every opening with a door in it, unless a g is typed.
- `Q_h` is heat for the rooms. Hot water, losses of boiler and pipes and electricity are not in it; the bill has more.
- **Limits**, always in the answer: dwellings only; one climate for all Germany; windows at most 30 % of windows and outer walls, slopes included where the attic is heated [1, § 3 (2) and annex 1 no. 2.8]. Above that Q_h is given with a warning. No winter gardens. A building with cooling or mechanical ventilation does not fit.
- By the law this way has long been no proof; the older standards behind it are gone from it as well [4].

**Reference sizes.** A and Ve are "outer dimensions" by annex B of EN ISO 13789, around at least all heated rooms [1, annex 1 no. 1.4]; that standard is not public. *Envelope*, section 8, has outer dimensions too, but its lower bound (top of the raw slab) and upper bound (no ventilated layers) come from a later standard.
The old text does not say where they lay. Had it been the underside of the ground slab, the house of 1962 would have A 339.3 in place of 335.2, Ve 420.0 in place of 410.7 and Q_h 28 527 in place of 28 026 kWh/a: 2 % more, and nearly the same before and after.
Windows count there by the clear opening in the facade, here by the rough opening; that is a little more sun, and the same area as in H_T.

A balance month by month with weather of the DWD comes only when A to C are in use; the terms for its data are to be read then.

## 3. Values that are typed

| Key | Value | Preset | Source of the preset | Limits | Kept in |
|---|---|---|---|---|---|
| `thermal_bridges` | ΔU, W/(m²K) | 0.10 | [1] annex 3 no. 8.1.1 a, the usual case of an existing house; 0.05 with details after DIN 4108 Beiblatt 2, 0.15 if more than half of the outer wall is insulated inside and solid floors run into it | 0 to 0.30 | project |
| `air_change` | n per hour | 0.7 | [1] annex 3 no. 8.1.2: 0.7 untested, 0.6 tested tight, 1.0 plainly leaky, as an attic without an airtight layer | 0.1 to 3 | project |
| `inside` | °C | 20 | Umweltbundesamt, advice for living rooms [5]; no norm value | 12 to 26 | project |
| `outside` | °C | **none** | the table by place is in a standard that is not public; without it there is no heat load | -30 to 5 | project |
| `volume` | Ve, m³ | none | only before stage 2 | 10 to 100 000 | project |
| `price` | euro per kWh of **heat** | none | the price of the fuel divided by the efficiency of the plant; no euro without it | 0.01 to 2 | project |
| `g_value` | of the glass | by U_w: over 4.5: 0.87; over 1.9 to 4.5: 0.78; over 1.5 to 1.9: 0.67; 1.3 to 1.5: 0.60; **below 1.3 none** | [3] table 3, by its U-values of wooden and plastic windows; it has no triple glazing | 0.05 to 0.95 | opening |

Nothing is kept for a storey or room; whether a room is heated is in *envelope*. F, k, A_N and all results are reckoned and have no key.
In the file: `model.json` gets the key `energy` with the project values above and `variants` (section 4); an opening gets `g_value`. Version 8, written only when set, as in *envelope*, section 5. What cannot be read is dropped with a note.

## 4. C: before and after

**A variant** is a name and a list of changes: other build-ups or values for chosen parts. The house is drawn once.

```json
"energy": {"outside": -12, "variants": [{"name": "wall 160 and windows", "changes": [
  {"walls": [1, 2, 3, 4], "layers": "platte 15 Gipsputz; mauerwerk 300 …; platte 160 Holzfaserdämmung; platte 10 Kalkzementputz"},
  {"openings": [1, 2, 3], "u_value": 1.3, "g_value": 0.6}]}]}
```

- A change has one of `walls`, `floors`, `roofs`, `openings`, `elements` (loose bodies), and either the text of the build-up in the words of the command that builds it (`wall.edit`, `floor.frame`, `roof.layers`) or a typed `u_value`; openings also `g_value`. The project values `thermal_bridges` and `air_change` may differ in a variant.
- A part may be changed once in a variant. Up to 20 variants. If a part is deleted, it falls out of the changes with a note.
- **The areas and Ve stay those of the model**, before and after. So the difference is that of the build-up alone. Insulation outside makes the house larger: 170 mm more all round the house of 1962 make A 351, Ve 436 and the heat for a year about 6 % more than the variant says; per m² of A_N it is the same. A note says it.
- **Taking over**: `apply` calls the commands that the changes stand for, as one undo step; typed values become typed values of the parts. If one is refused, nothing changes. The variant stays in the list.

**What is shown**, for "as it is" and each variant: H_T, H'_T, heat load, kWh/a, kWh and per cent saved, euro if there is a price. Below it each change **by itself**: U before and after, area, and what it would save alone.
In A these add up to the whole. In B they need not (sun and classes); the rest has a line of its own, `Zusammenwirken` / `Together`.

**A step in the table.** At 2 and 4 W/(m²K) the numbers of B jump. The insulated house of 1962 lies at 2.02 and needs 15 244 kWh; with the numbers of the class below it would be 13 988, 8 % less without any work done.
So if before and after lie in different classes, a note says so and gives the saving with the class of "before" as well (`saved_same_class_kwh`).

**Annex 7** of the Gebäudemodernisierungsgesetz (GModG, until July 2026 GEG), greatest U-values when parts of existing houses are changed [2]. Column for 19 °C and more:

| No. | Change | U at most |
|---|---|---|
| 1a, 1b | outer wall new; or cladding, facing or insulation outside, or new outer render | 0.24 |
| 2a, 2b, 2c, 2f | window or glazed door 1.3; roof window 1.4; only the glass U_g 1.1; folding, sliding or lifting door 1.6 | see left |
| 4 | outer door | 1.8 |
| 5a, 5b | roof new or newly covered; top ceiling and walls to the loft, new or worked on from the cold side | 0.24 |
| 5c | flat roof, new sealing | 0.20 |
| 6a, 6b | walls and floors to ground or unheated rooms, new or worked on from the outer or cold side | 0.30 |
| 6c | floors to ground, outside air or unheated rooms, new build-up on the warm side | 0.50 |
| 6d, 6e | floors over outside air, new or worked on from below | 0.24 |

- The program finds the number from kind, border and the side on which the layers differ. A typed U-value counts as a new part. **Work that only touches the inside of an outer wall or slope is not in the annex**: then `limit` is empty and the list says `nicht in der Anlage` / `not in the annex`. What the layers do not show (new render of the same kind, new tiles, glass only, sealing) is said with `measure`, a number of the annex.
- Wording: `hält den Wert ein` / `keeps the value` or `hält ihn nicht ein` / `does not`, with number, value and `Stand: Fassung vom 29.07.2026`. Compared before rounding; three decimals where two would look equal. Never "allowed", "required" or "fulfilled".
- One note names what the text itself excepts, without deciding it: up to 10 % of the area of a group of parts (§ 36; the share is given), too little room for insulation (λ 0.035, or 0.045 blown in or from plants), parts built or renewed after 1983 by the rules of their time, frames that cannot take the glass, special glass; and that monuments and whole-house reckonings have rules of their own.
- The values are the same as in 2020. The law of 23 July 2026 gave the annex a new heading and made § 48 into § 36; its later stages (1 January 2027, 2028, 2030) leave the values. From 1 January 2027 § 36 loses its sentences 3 and 4 on advice, which we do not use. The table lies in one place in the code with its date.

## 5. Commands

| Command | Words | Parameters |
|---|---|---|
| `list.energy` | energieliste / energylist | `path` (CSV, XLSX, PDF), `variants` (names; default all), `language`. Changes nothing |
| `energy.set` | energiewerte / energydata | the values of section 3; `opening` with `g_value`. An empty text gives the preset back. One undo step; without values it answers what counts |
| `energy.variant` | variante / variant | `name`; `changes`; `rename`; `copy` (of another); `remove`; `apply`. One undo step |

```json
{"areas": "as_drawn", "volume_m3": 410.7, "volume_from": "typed",
 "values": {"thermal_bridges": 0.10, "air_change": 0.7, "inside": 20, "outside": -12, "price": null, "preset": ["thermal_bridges", "air_change", "inside"]},
 "states": [{"name": null,
   "parts": [{"part": "wall 1", "net_m2": 27.95, "u_value": 1.363, "factor": 1.0, "w_per_k": 38.1}],
   "bridges_w_per_k": 33.5, "h_t": 362.7, "h_t_per_m2": 1.082, "h_v": 78.0, "load_kw": 14.1, "shares": [{"of": "walls", "w_per_k": 186.6, "percent": 42.3}],
   "year": {"class": "2-4", "f_gt": 75, "eta": 0.90, "a_n_m2": 131.4, "sun_kwh": 1780, "inner_kwh": 3811, "heat_kwh": 28026, "per_m2": 213.3, "window_share": 0.059}},
  {"name": "wall 160 and windows", "…": "…", "saved": {"w_per_k": 175.4, "load_kw": 5.6, "kwh": 12782, "percent": 45.6, "euro": null},
   "changes": [{"part": "wall 1", "u_before": 1.363, "u_after": 0.211, "alone_kwh": 2415, "annex7": {"number": "1b", "limit": 0.24, "keeps": true}}]}],
 "missing": {"u_value": [], "g_value": [], "values": []}}
```

**Refused:** a value outside its limits or on the wrong target; an unknown part; a part twice in one variant; a build-up that its command refuses, with that command's message; `apply` together with `changes`; a name that is taken. No room is refused as in `list.envelope`.
**Notes:** no proof; areas as drawn or closed; where Ve is from; each preset that was used; windows over 30 %; what is missing and which result it takes away; larger house, change of class, exceptions (section 4).

**The list** can be followed with a pocket calculator, in this order: what counts (values, source, typed or preset); parts with area · U · F = W/K; thermal bridges; air; H_T, H'_T, H_V, heat load; the year, line by line with its formula; shares; variants side by side; each change with annex 7; exceptions, sources, the note that this is no proof.

**The window** `Energie` / `Energy`, beside the model: on top the typed values, presets in grey; below them one column for "as it is" and one for each variant, with a bar of the shares, heat load, kWh/a and saving; below that the changes with their mark for annex 7. A click on a row selects the parts. What is missing stands where the number would be, and a click leads to it. `Selection as variant` starts one from the chosen parts.

### Contract in stage A

`list.energy` takes only `path` and `language`. `energy.set` takes five decimal texts
(`thermal_bridges`, `air_change`, `inside`, `outside` and `volume`); an empty text clears its value,
and without parameters it answers `{"values": ...}`. Only those five values can be written.
The list's `states` contains only the current reckoning, with no variant name or annual result.
It reports `area_m2` (as drawn), `h_t_known` (including the thermal bridges) and `missing.u_value`
and `missing.values`. `missing.parts` gives the corresponding English and German display names
and the element IDs the window can select. Heated or neighbouring parts have F = 0 and do not
require a U-value for this calculation. In `missing.boundaries` (as in `list.envelope`), only a
gap larger than the room volume tolerance on one side (`holds_back=true`) withholds H_T and its
dependent results even with all U-values known. Smaller joints from 0.05 m² and explicit openings
towards the cold are notices only. The energy window shows the reason for a withheld total and
the known transmission loss. The drawn area and `h_t_known` remain subtotals. Ventilation is independent of missing boundaries and U-values. No room air volume
is reported in stage 1.

## 6. By hand

Constructions, 20 °C inside, -12 °C outside and all presets of section 3 are set here for the test.

**Box 10 x 8 x 3 m**, north 0: A 268.00, Ve 240.00 (*envelope*, section 11). Wall of *envelope*, section 6; ceiling to a cold loft: gypsum board 12.5 (λ 0.25), 200 insulation (0.040); on the raw slab 200 (2.0) 100 insulation (0.040) and 60 screed (1.4). Front: two windows U_w 1.3, g 0.60, a door 1.8.

| Part | Area | U | F | W/K |
|---|---|---|---|---|
| Walls: S 23.10, E and W 48.00, N 30.00 | 101.10 | 1 / 3.9330 = 0.254 | 1.0 | 25.71 |
| Windows S 4.80; door S 2.10 | 6.90 | 1.3; 1.8 | 1.0 | 6.24 + 3.78 |
| Ceiling | 80.00 | 1 / (0.10 + 0.05 + 5.0 + 0.10) = 0.190 | 0.8 | 12.19 |
| Floor | 80.00 | 1 / (0.17 + 0.0429 + 2.5 + 0.10) = 0.356 | 0.6 | 17.06 |
| Thermal bridges | 268.00 | 0.10 | | 26.80 |
| **H_T**; H'_T | | | | **91.78**; 0.342 |

H_V = 0.190 · 240 = 45.60. Heat load 137.38 · 32 = **4.40 kW**. A_N = 76.80; 137.38 / 76.80 = 1.79, first class.
Q_s = 270 · 0.567 · 0.60 · 4.80 = 441; Q_i = 22 · 76.80 = 1690; Q_h = 66 · 137.38 - 0.95 · 2131 = 9067 - 2024 = **7043 kWh/a**, 91.7 per m² of A_N.
**Variant** "ceiling 300": U = 1 / 7.75 = 0.129, H_T 87.85, 4.27 kW, 6784 kWh/a. Saved: 3.93 W/K, 0.13 kW, **260 kWh, 3.7 %**; 0.129 keeps 0.24 (5b).

**House of 1962**, the survey behind *envelope*, sections 6 and 11. The ground floor has 40 screed, 20 insulation (0.040), 110 concrete, so the raw slab lies 60 below the finished floor: **A 335.20, Ve 410.66**.
Windows: S 2.01 x 1.38, 1.26 x 1.13 and a glazed door 1.01 x 2.13; N 1.38 x 1.26 and 0.63 x 0.76; E and W 1.25 x 1.26 each; all U 2.8, g 0.78 by preset. Front door N 1.01 x 2.13, 3.5. Slopes 0.40 and collar ties 0.37 as the program gave them for this house.

| Part | Area | U | F | W/K before | W/K after |
|---|---|---|---|---|---|
| Walls: S 27.95, N 29.93, E and W 79.06 | 136.94 | 1 / 0.7337 = 1.363; after 1 / 4.7437 = 0.211 | 1.0 | 186.65 | 28.87 |
| Windows: S 6.35, N 2.22, E and W 3.15 | 11.72 | 2.8; after 1.3 | 1.0 | 32.81 | 15.23 |
| Front door | 2.15 | 3.5 | 1.0 | 7.53 | 7.53 |
| Slopes | 50.39 | 0.40 | 1.0 | 20.16 | 20.16 |
| Ceiling at the collar ties | 49.18 | 0.37 | 0.8 | 14.56 | 14.56 |
| Floor on the ground | 84.82 | 1 / (0.17 + 0.0286 + 0.5 + 0.055) = 1.327 | 0.6 | 67.53 | 67.53 |
| Thermal bridges | 335.20 | 0.10 | | 33.52 | 33.52 |
| **H_T**; H'_T | | | | **362.75**; 1.082 | **187.39**; 0.559 |

After: 160 wood fibre (0.040) and render 10 (1.0) on the old render, and windows with U_w 1.3, g 0.60. H_V = 0.190 · 410.66 = 78.03; A_N = 131.41.

| | Before | After | Saved |
|---|---|---|---|
| H_T + H_V | 440.78 | 265.42 | 175.36 |
| Heat load, · 32 | 14.10 kW | 8.49 kW | 5.61 kW |
| Class | 3.35: second | 2.02: second | |
| Q_s = 0.567 · g · (410 · S + 300 · EW + 215 · N) | 1780 | 1369 | |
| Q_i = 29 · 131.41 | 3811 | 3811 | |
| Q_h = 75 · (H_T + H_V) - 0.90 · (Q_s + Q_i) | **28 026** (213 per m²) | **15 244** (116 per m²) | **12 782 kWh, 45.6 %** |
| Walls alone; windows alone | | 16 193; 27 078 | 11 834; 948 (sum 12 782) |
| Annex 7 | | wall 0.211 keeps 0.24 (1b); windows 1.3 keep 1.3 (2a) | |

With the first class alone, the form in which the procedure is mostly quoted, "before" would be 25 326, 10 % too low. With 1.0 air changes, which an attic without an airtight layer calls for: 30 490 kWh and 15.2 kW.

## 7. Reuse, and what works today

**Crates.** `cteepbd` [6] (Spanish CTE): MIT, 0.23.0 on crates.io from October 2020, its repository worked on until December 2026. It weighs final energy into primary energy by EN ISO 52000-1; it reckons neither H_T nor heat demand. **Not taken**, nothing in A to C would use it.
Of the other crates of these tools, `bemodel` and `hulc` are not on crates.io, and no public repository was found under the names we tried, so their licence is open. A search there for "building energy" gave only types for a US file format (`hpxml`). A to C are some thirty lines of sums and need no crate.

**Today** (command mode, build n23): `list.u_value` gives the U-values of walls, floors and roofs with layers (0.254 for the box), `wall.opening` and `list.windows` the openings and their `uw`, `room.name` floor areas. Net areas, direction, border, F, Ve, H_T and H_V are done by hand; no command knows energy.

## 8. Later

**D. Moisture and summer**, outline. *Moisture*: condensate in a build-up by the steady method (Glaser), with sd-values that are there, over a winter and a summer period; needs a public source for the conditions, else they are typed. Not for green roofs and the like. *Summer*: phase shift and damping by the matrix method (thermal admittance of layers, public mathematics) for one day, and the heat capacity inside from *envelope* per m² of A_N. No proof of protection against heat in summer.

**E. Files** for other programs (IFC, gbXML): last; `building-envelope.md`, section 10.

## 9. Decisions

The proposals below hold.

1. **One heat load without `outside`?** Proposal: none, and the window asks for the temperature; no map or list of places until a public source for it is found.
2. **Class step in B.** Proposal: each state in its own class, as the text has it, and the saving in the class of "before" beside it if they differ.
3. **Areas in a variant.** Proposal: those of the model; the larger house only after `apply`.
4. **Air change of an old attic.** Proposal: preset 0.7 for all, and a note that names 1.0 if an attic is heated.
5. **g below U_w 1.3.** Proposal: typed, no preset for triple glazing until an official value is found.

## Sources

Read on 2026-12-27.

1. Energieeinsparverordnung of 24 July 2007 (BGBl. I p. 1519), in force 1 October 2007 to 30 September 2009: § 3 (2), annex 1 nos. 1.4, 2.4, 2.8 and 3 (tables 2, 3), annex 3 no. 8 (table 2). Read in the unofficial reading copy of the federal information portal, <https://www.gmodg.bund.de/GModG/DE/Archiv/EnEV/EnEV2007/2007_node.html>, together with those of the versions valid from February 2002 (BGBl. 2001 I p. 3085) and December 2004 (BGBl. 2004 I p. 3146), annex 1 no. 3, which have 66, 0.95, 0.19, 0.163, 22, 0.32, 270, 155, 100 and 0.05 for thermal bridges, and no table for existing houses. Stage A was checked against the Gazette facsimile: [p. 1535, annex 1 table 3](https://www.delta-q.de/wp-content/uploads/EnEV-2007-Bundesanzeiger.pdf#page=17) and [pp. 1546–47, annex 3 no. 8](https://www.delta-q.de/wp-content/uploads/EnEV-2007-Bundesanzeiger.pdf#page=28).
2. GModG, annex 7 (to § 36; values from BGBl. 2020 I pp. 1783-1786): <https://www.gesetze-im-internet.de/geg/anlage_7.html>, § 36 in the same place; law of 23 July 2026, BGBl. 2026 I no. 226, issued 28 July 2026, article 1 nos. 16 and 53, article 2 nos. 19 and 52, article 9.
3. Federal ministries, rules for data of existing dwellings, 5 October 2026, BAnz AT 20.11.2026 B1, table 3; valid from 1 January 2027: <https://www.bundesanzeiger.de/pub/publication/KPhjZ2GLWyFwfbfna7a>
4. GModG, § 24, on DIN V 4108-6 until the end of 2023: <https://www.gesetze-im-internet.de/geg/__24.html>
5. Umweltbundesamt, on heating: <https://www.umweltbundesamt.de/umwelttipps-fuer-den-alltag/richtiges-heizen-schuetzt-das-klima-den-geldbeutel>
6. <https://crates.io/crates/cteepbd>, <https://github.com/energiacte/cteepbd>

## Alterations

Use the same after document as [rooms](rooms.md) for boundaries, heated volume and heat losses.
A new opening in an existing wall reduces its net area only after the change. Demolished walls
are not envelope faces, even when a new one occupies the same place.
