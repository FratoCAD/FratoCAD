# Steel beams

`docs/specs/workflows.md`, 3.1: among the kinds of beams there is the steel profile. A house has them where timber would be
too high: a ridge purlin over an open room, a girder over a wide opening, a round post. Joists end at them, bolts go
through them, and somebody orders them by name and length.

Sources: nominal sizes of EN 10365 (IPE, HE, UPE), EN 10056-1 (angles), EN 10219-2 (hollow sections), as every
manufacturer of steel publishes them. The sizes are facts and stand in a table of our own. Each row was checked against the
published area of its section, which follows from the same sizes.

## 1. The profile

| Typed | What it is | Sizes from |
|---|---|---|
| `IPE 200` | I-beam with narrow flanges, 80 to 600 | table |
| `HEA 160`, `HEB 160` | I-beam with wide flanges, 100 to 600; `HE 160 A` and `HE 160 B` say the same | table |
| `UPE 200` | channel with parallel flanges, 80 to 400 | table |
| `L 100x65x8`, `L 80x8` | angle: long leg, short leg, thickness; equal legs with two numbers | typed |
| `RHS 120x80x5`, `SHS 100x5` | hollow section: height, width, wall; square with two numbers | typed |
| `CHS 114.3x5` | pipe: outer diameter, wall | typed |

Capitals, blanks, `×` for `x` and a comma in a number do not matter. The German words `QRO`, `RRO` and `RO` are taken too.
An unknown profile is refused and the message names the nearest ones of the series. With typed sizes the wall has to leave
a hollow, and an angle two legs.

The roundings at the root of a flange are modelled, so volume and weight are those of the tables. The corners of hollow
sections are round outside by twice the wall and inside by the wall up to 6 mm, by 2.5 and 1.5 times the wall up to 10 mm and by
3 and 2 times beyond (EN 10219-2); those of an angle are sharp: the
root of an angle adds less than the toes take away.

## 2. In the model

A steel beam is a body (`Kind::Body`) that knows its profile. So everything that works with a body works with it: joints
take material away, bolts go through, it stands on sheets, in the lists and in IFC and STEP files. BTLx leaves it out as it does with every
body, for it is a file for timber machines.

- The box around the profile is its section. Timbers are trimmed to that box; what reaches between the flanges is a notch or
  a cut of the timber.
- The profile stands in the box as in the tables: the web upright, a channel opens to the right as seen from the start, the
  legs of an angle lie at the bottom and at the left.
- Unlike a body from another program it can be made longer or shorter and get another profile. The body is made
  anew from the profile then. Its joints stay as with a timber.
- A file keeps the body as well as the profile. An older version shows the body and cannot change its length.

## 3. Commands

| Id | Word de / en | What |
|---|---|---|
| `beam.steel` | stahlträger / steelbeam | `start`, `end`, `profile` (`HEB 160`), `up`, `name`, `material` (`S235`), `colour`; start and end are the corner of the box, as with `beam.create` |
| `modify.profile` | stahlprofil / steelprofile | `elements`, `profile`, `keep` as in `modify.section` (default `axis`) |

`modify.length`, `modify.stretch` and the ends in the window treat a steel beam like a timber.

## 4. Lists

In the part list, the order list and the summary of materials the profile stands behind the material: `S235, IPE 200`. Width and
height are those of the box. The order list reckons the volume of the steel, not of the box. In the cutting plan each profile
has bars of its own: an `IPE 200` is not sawn from what is left of a timber of 100/200. Steel stands behind the timber and
has its own sum of bars and waste, which does not count with the timber. A beam without a profile counts as steel there if its
material is a metal.

## 5. Hand-derived values

- `IPE 200`, 5000 long: area 2 · 100 · 8.5 + 183 · 5.6 + (4 − π) · 12² = 2848.41 mm², volume 14 242 053 mm³, 111.8 kg.
- `UPE 200`: 2 · 80 · 11 + 178 · 6 + (2 − π/2) · 13² = 2900.54 mm².
- `L 80x8`: 80 · 8 + 72 · 8 = 1216 mm².
- `CHS 114.3x5`: π · (57.15² − 52.15²) = 1716.88 mm².
- `SHS 100x5`: 100² − (4 − π) · 10² − (90² − (4 − π) · 5²) = 1835.62 mm².
