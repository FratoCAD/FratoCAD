# Carport, terrace roof and porch roof

A small roof on posts as one construction that stays changeable: what the commands `canopy.*` make and what follows from which
value, in our own words. The geometry of the single timbers is that of [frames.md](frames.md) (braces, bolts at crossings) and
of the joints a user sets by hand (tenon, birdsmouth, end cut); the canopy only says where they go. Our own source is the
chapter "carport" of the manual, which draws the same thing from single timbers. Trade knowledge behind it: a purlin lies on its
posts and is braced towards them, the rafter sits on the purlin with a birdsmouth and is held by a bolt or a screw. **Every section
is a usual value and no proof of strength**; the texts say so.

## 1. The two kinds

| Kind | Stands on | German |
|---|---|---|
| `free` | two rows of posts, each with a purlin | Carport, freistehend |
| `wall` | one row of posts with a purlin; on the other side a ledger flat against the house | Terrassendach, Vordach (Streichbalken) |

Both are lean-to roofs that rise from the front to the back. The front is the low side; on the `wall` kind the back is the house.

## 2. What is given

Its own axes: `u` along the purlins, `v` level from the front to the back, `z` up. The origin is the outer front corner of the
first post, on the floor. `u × v` is up, so whoever looks from the front to the back has `u` to the right.

| Value | Meaning | Usual |
|---|---|---|
| place | two corners (the first one at the front; the way to the other says to which side it goes), or a point with length, depth and a direction in degrees | – |
| length `L` | along the purlins, over the outer faces of the end posts | 6000 |
| depth `D` | over the outer faces of the posts; on a wall from the outer face of the posts to the wall | 5000, on a wall 3500 |
| height | clear under the front purlin, **or** upper edge of that purlin | 2250 clear |
| pitch `p` | in degrees, 1 to 45, **or** on a wall the height of the upper edge of the rafters there | 5° |

On a wall the line is the outer face of a wall of the drawing (clicked or by number), or two points from left to right as seen by
somebody who looks at the house. Without a length the ledger is as long as the wall, so the posts stand in from its ends by the
overhang of the purlins. Points beside the face of a wall are taken square onto it, and the floor is the foot of the wall.

What was given stays given: with a height at the house the pitch changes when the depth changes, with a pitch the height does.

| Section or rule | Usual | | Section or rule | Usual |
|---|---|---|---|---|
| post | 140 × 140 | | greatest distance of posts | 3500 |
| purlin | 140 × 240 | | greatest distance of rafters | 800 |
| ledger | 80 × 200 | | purlin beyond the end posts | 650 |
| rafter | 80 × 200 | | rafter beyond the purlin, front and back | 400 |
| brace | 100 × 100 | | first rafter from the end of the purlin | 40 |
| leg of the braces, 0 for none | 600 | | depth of the birdsmouth | 20 |
| tenon of posts, 0 for none; of braces 55 as long as nobody names a length ([tenon-end.md](tenon-end.md), section 11) | 80, 40 thick | | gap between post and floor | 0 |
| material | C24 | | bolts or screws at the crossings | none |

All of these can be typed, and the usual ones changed in the settings.

## 3. What follows

With post `a`, purlin `b × h`, rafter `c × s`, birdsmouth `k`:

- **Posts**: `ceil((L − a) / 3500)` equal fields, or as many posts as given, at least two in a row. From the floor and the gap
  up to the underside of their purlin; the tenon goes on from there.
- **Front purlin**: upper edge `T` = clear height + `h`; its middle over that of the posts; from `−o` to `L + o`.
- **Underside of the rafters**: `k` below the front upper edge of the front purlin, measured square to the rafter:
  `T − k / cos p` there, and `tan p` higher for every millimetre towards the back.
- **Back purlin or ledger**: its front upper edge meets the same line, so it lies `(v₂ − v₁) · tan p` higher, `v₁` and `v₂` being
  the front faces of both. Both birdsmouths are equally deep.
- **Height at the house** `H` is that of the upper edge of the rafters at the wall:
  `H = T − k / cos p + (D − v₁) · tan p + s / cos p`. Solved for `p` if `H` is given.
- **Rafters**: `ceil((L + 2o − 2·40 − c) / 800)` equal fields. Plumb ends, at the front `400` before the front face of the
  purlin; at the back as far behind the purlin, on a wall at the wall.
- **Braces**: on both sides of each post where the purlin has room for the leg, under 45°. Beyond the end posts the tenon must not
  come out at the end of the purlin. `joint.brace` knows that limit (see [frames.md](frames.md)); with the usual values it is
  the leg, 600, and with tenons along the brace 610.6. Two in one field need twice the leg
  between the posts. Where one does not fit it is left out, and the answer says how long the leg may be. Tenons that would meet
  in a post get shorter, as with `joint.brace`. `tenon_direction` is that of the braces, with the three values of `joint.tenon`, `flat` if nobody chooses
  ([tenon-end.md](tenon-end.md)); posts stand square, so it changes nothing for them. A file without the value means `axis`,
  whatever is usual now, and it is written only if it is another one. It is no row in the settings.
- **Bolts or screws** on request: one per crossing of rafter and purlin, square to the purlin, with a sink for the head that is
  deep enough for the washer to lie flat on the sloping rafter.

The carport of the manual (`L` 6140, `D` 5640, clear 2250, 5°, purlin 530 over, rafters 430 and 412.6 over, three posts, bolts M12)
gives its 28 timbers and 24 bolts.

**Refused**, with the reason: no room under the front purlin, posts that touch each other, fewer than two rafters, a pitch outside of
1 to 45° that follows from the height at the house, a birdsmouth deeper than half of the rafter, a tenon that
leaves less than 20 of the purlin above it, more than 1,000 timbers.
**Told and made all the same**: braces left out, a crossing without room for a bolt, a purlin longer than the longest bar in stock.

## 4. What survives a change

Keys: `c1/post/front/start`, `c1/post/front/2`, `c1/post/front/end`, `c1/purlin/front`, `c1/ledger`, `c1/brace/front/2/right`,
`c1/rafter/start`, `c1/rafter/7`, `c1/rafter/end`; joints are named by the timber and what it is joined to. The first and the last of a
row have names of their own, so work by hand on a corner post stays on the corner when there are more posts. The rest is what
[constructions.md](constructions.md) says of every construction: handwork stays while the timber is there and is named when the
timber goes; moving and turning in plan move the canopy, tilting or mirroring turn it into plain timbers.

Each timber has a place of its own to which handwork is held: a post its place in the row and the row, a purlin its row and height,
a rafter its place along the purlins, the pitch and the height, a brace its post and purlin, the ledger the face of the house.
That place is the middle of the section. So a timber with another section goes along about its middle, and one that was moved
keeps its distance: it makes no difference whether handwork comes before or after a change of the values.

A canopy on a wall remembers the wall by its number. It does not go with the wall. When the wall no longer lies behind it
the answer says so, once, and also when it stands behind less of the ledger than before, in height or in length.
With the floor under its posts it goes up and down, as a wall does (`floor.md`, section 7).

## 5. Commands

- `canopy.create` (`carport`; `vordach`, `terrassendach`): everything of section 2.
- `canopy.edit` (`carportdaten`): the same values, whatever is not given stays. One undo step.
- `canopy.delete` (`carportweg`).

## 6. Left out

Gable roofs on posts, layers on top (boards, battens, roofing), hipped corners, a slope along the purlins, steel feet, joints in
purlins longer than the stock. A roof with layers goes on posts with `roof.create` (manual, "Dach ohne Wände").
