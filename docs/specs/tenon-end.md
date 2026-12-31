# The end of a tenon on a slanting timber

Status: built; a carpenter has answered the questions of section 10. `commands.md` (`joint.tenon`, `joint.brace`), `frames.md` section 1, `fasteners.md`, `btlx.md` and `part-sheets.md` say in short what holds. "Today" below means version 0.6.0. **[own]** marks a rule
of ours without a public source.

The tenon of a brace runs along its axis and ends square to it. So the floor of the mortise in the post is not level: with a brace at 45 degrees and a tenon of 40 x 70 it is 3.5 to 53 mm deep. Nobody chisels that. This
adds a tenon whose mortise is equally deep everywhere.

Words: *a* is the angle between the axis of the guest and the face of the host (90: square), *c* the size of the tenon square to that axis in the plane in which the guest leans (`width`, or `thickness` if it leans to its
other side), *t* the other size, *d* the depth, *p* the play. The **toe** is the side towards which the guest runs on along the host, the **heel** the other one. Places are given as (along the host towards the toe,
depth), from where the axis meets the face.

## 1. What the trade does

- Brace tenons in timber-framed walls are described as 80 mm long and "abgestirnt": the forces along the sill go over those cut faces. <https://de.wikipedia.org/wiki/Holzfachwerk> That such a face stands square to the
  sill is our conclusion; the article does not say it.
- Old barn frames: one edge of the brace tenon follows the grain, the other is cut back. The mortise has one end at 45 degrees, one square to the post and a short floor parallel to the post, and the tenon has no pointed
  corner that breaks off. <https://permies.com/t/157428/Bore-Joint-Windbrace-Questions>
- The mortise of an oblique tenon may be a rectangle or a trapezium; the pointed end of the tenon is taken off, and the depth of the mortise is what it is marked by.
  <https://holzbau.bilp.de/anleitung-holzbau/grundtechnike/konstruktion/montage-zapfen-zapfenloch-schrag>
- A chain mortiser hardly cuts the slanting end, so many take that wood out as well. <https://timberframehq.com/timber-frame-knee-brace-with-centered-tenon/> (comments below the drawing)

These are an encyclopedia, a teaching page and two forums, no standard. They agree on the shape, and none shows today's end, square to the brace.
- A carpenter's answer, December 2026: the end of the tenon of a brace is parallel to the timber it joins, the long side is cut square to that timber, the short side stays in line with the brace. That is section 3.

## 2. The choice

**One choice with three values**, the `tenon_direction` that is there. With two choices (direction, end) a fourth combination would mean the same as `square` and would have to be refused or explained.

| value | German | English | shape |
|---|---|---|---|
| `axis` (as today) | Längs (in der Achse seines Holzes) | Along (the axis of its beam) | sides along the guest, end square to it |
| `flat` (new, default) | Abgestirnt (in der Achse, das Zapfenloch ist überall gleich tief) | Flat (along its beam, the mortise is equally deep) | section 3 |
| `square` | Rechtwinklig (zum anderen Holz) | Square (to the other beam) | a box square to the host |

- Typed: `zapfen #3 #1 zapfenlänge=50`, `kopfband #1-3 600`, and with another shape `kopfband #1-3 600 zapfenrichtung=längs`. The word before the bracket is what is typed and stands in the window, as with every choice. Window,
  properties and saved presets need nothing of their own.
- The remark of `length` becomes "abgestirnt und rechtwinklig: Tiefe im anderen Holz" / "flat and square: depth in the other beam".
- **The default is one constant** in `frato-timber`, which new tenons, braces, carports and timber-framed walls read. Changing it is one line and touches no joint that is there.
- **If nobody chooses** and the guest leans to both of its sides, the tenon is `axis`, because `flat` is refused there. A command that names `flat` is refused.
- **At 90 degrees** a tenon of `joint.tenon` keeps the choice too, so it is right when the timber leans later, and the drawing is version 7. Tenons that constructions set on timbers that always stand square (posts of carports and
  floors, posts and rails of timber-framed walls) are `axis`.
- **In the file** `square` stays as it is, and a new `flat` is written only if it is true. Both true is refused as invalid. A tenon without either is `axis` forever, whatever the default becomes. In the code one enum
  with three values is better than two flags.
- **Version 7** is needed if a tenon has `flat`, also a switched-off one, or a construction holds it as a value (section 7). The condition stands before that for version 6 in `Doc::format`. A preset with the value does
  not count: 0.6.0 keeps it and refuses it when it is used. A construction counts even if it makes no such tenon at the moment (`leg=0`, `braces=none`): 0.6.0 would open it, lose the value without a word and make
  other braces at the next edit. For the same reason a carport with `square` and a wall with thinner pins (section 5) count.

## 3. The tenon

- **Sides** along the axis of the guest, as with `axis`: `width`, `thickness`, `offset_y`, `offset_z` mean the same and are square to that axis.
- **End** parallel to the shoulder. **`length` is the depth *d*, square to the face of the host.** Reasons: the floor is what a carpenter marks and what a machine is set to; `square` measures so already; two braces from
  both sides of a post are compared without a calculation. Along the axis it would be *d* / sin *a*.
- **Toe side** square to the shoulder, from where the tenon leaves it. So the pointed corner is **always cut off, at every angle below 90**. [own] There is no angle from which on it is cut, because then a brace turned
  from 59 to 61 degrees would jump to another shape. At 90 nothing is left to cut. This face carries the force along the host. And without it the mortise would be undercut at the toe, as today's is.
- **Heel side** stays along the axis: the fibres there run through from the brace to the end of the tenon.

In the plane of the lean this is a trapezium:

| | |
|---|---|
| length at the shoulder | *B* = *c* / sin *a* |
| length at the end | *B* - *s*, where *s* = *d* / tan *a* is what the heel comes in over the depth |
| corners | (-*B*/2, 0), (*B*/2, 0), (*B*/2, *d*), (-*B*/2 + *s*, *d*); with `offset_z` moved along the host by `offset_z` / sin *a* |
| volume beyond the shoulder | *t* *d* (*B* - *s* / 2) |
| the blank goes on beyond the point where the axis meets the shoulder by | the larger one of *h* / (2 tan *a*), the toe of the shoulder, and *c* / (2 tan *a*) + *d* sin *a*, the lower corner at the toe (with an offset the corners count, as today) |

- **Width**: usual 70 % of the height, as with `axis`. It needs no narrowing as `square` does, because all of the shape lies in the wood of the guest.
- **Too deep**: at least 10 mm of the end have to stay [own], so *d* is at most (*B* - 10) tan *a*, named in whole mm. Beyond that `joint.tenon` refuses, also with `existing=change`. `joint.edit` takes the value, so that typing can pass through it; the joint then cuts nothing, and the answer and
  `model.check` say so. The braces of `joint.brace`, of carports and of timber-framed walls get
  shorter instead, in steps of 5 mm and not below 30, and `joint.brace` and the carport say so. If not even 30 are left, there is no brace, and the message names the way out, `axis` or `square`; in a timber-framed wall the end is only cut to fit, and it names `square`. A joint that gets there later (a brace turned flatter) reports it and cuts nothing,
  as one that does not fit does today. "Der Zapfen ist für diese Schräge zu tief, er liefe unten spitz zu. Bis 75 mm geht es." / "The tenon is too deep for this slope, its end would run to a point. Up to 75 mm will do."
- **A guest that leans to both of its sides** is refused (`Askew`), as with `square`. `axis` stays possible there.
- **Out of the host**: the tenon never goes further along the host than the shoulder of its guest. What is measured in the open (`checks.md`) follows its own edges, the heel at its slant, and a brace needs only the room of its leg: with leg 600, 45 degrees, 80 and 70 that
  is 600 instead of 610.6 for `axis`. Deeper than the host is thick stays as it is for the others.
- **Round edges**: such a tenon stands square, whatever the choice, as today. The choice is kept and comes back with sharp edges. If `flat` was named in the same command or the edges of a flat tenon are made round, a
  note says so: "Mit runden Kanten steht der Zapfen rechtwinklig auf dem anderen Holz." / "With round edges the tenon stands square on the other beam."
- **At 90 degrees** (cosine as today) all three take the same way through the code, so they agree to the last digit. Which side is the toe is never stored: it follows from how the guest leans, so turning, mirroring and drawing from the other end need no rule.

## 4. The mortise

The same trapezium with *p* square to each side, at the end and at both flat sides. Outside of the face its walls go on straight, as today's overshoot does.

- Depth *d* + *p* everywhere, clear width *t* + 2 *p*. The heel end leans by *a* against the face and opens towards the mouth, the toe end is at 90 degrees.
- Clear length at the face *F* = *B* + *p* + *p* / sin *a*, at the floor *G* = *F* - (*d* + *p*) / tan *a*. Volume (*t* + 2 *p*) (*d* + *p*) (*F* + *G*) / 2.
- No wall is undercut. So it can be chiselled from the face, and a plate can be lowered onto a brace that stands already, which `axis` does not allow.

**Part sheets.** They read the numbers from the exact cut and not from the joint, so a recess that came from a file gets them too. The note is for a recess that is closed all round, has a level floor and two ends across the
long side of which one at least is not square to the face. All others, and square mortises, keep their text. Without room it is the depth alone, `50 tief`.

| mortise | German | English |
|---|---|---|
| `flat` | `50 tief, Enden 45° und 90°, unten 77,3 lang` | `50 deep, ends 45° and 90°, 77.3 long at the bottom` |
| `axis`, also in old drawings ([part-sheets.md](part-sheets.md)) | `max. 67,2 tief, Grund links 45°, rechts 45°` | `max. 67.2 deep, bottom left 45°, right 45°` |

- The angle of an end is the one between face and tool: 90 goes straight down. On which side it leans shows the edge of the floor in the view.
- The clear length at the face is in the running dimensions already, and so are the corners of the tenon at its part.
- **Lists** name no mortises. Length, volume and weight come from the solid: a brace gets longer or shorter in them when the choice changes.

## 5. Pegs and tenons that meet

**Pegs** (*D* thick, *n* of them, *e* apart) keep their rule: 1.5 *D* of wood from the axis to every edge of tenon and timbers. Edges of the tenon are now the four sides of the trapezium. At the depth *y* the row stands
in the middle between the two lines that are 1.5 *D* away from heel and toe:
the middle is (*y* / tan *a* + 1.5 *D* (1 / sin *a* - 1)) / 2 towards the toe, and the room for the row *B* - *y* / tan *a* - 1.5 *D* (1 + 1 / sin *a*), at least (*n* - 1) *e*. Depths are tried as today: the middle, then 1.5 *D* from the shoulder, then 1.5 *D* from the end, each time first in the middle and then aside. The refusal names what this shape needs: depth 3 *D*, width 1.5 *D* (1 + sin
*a* + cos *a*) + (*n* - 1) *e* sin *a*. A peg of 20 at 45 degrees takes 72.5, so the usual 100 x 100 brace with a tenon of 70 takes pegs of up to 19 mm in the width, and with its usual depth of 55 up to 18. `joint.edit`
checks a peg that is there against the same four edges.

**The usual peg** [own] is 20 thick, and 16 in a tenon where 20 has no room: in `joint.pegs` and for the pins of timber-framed walls. The answer says once in how many. This holds only as long as nobody names a diameter; a named one is never
changed. A wall keeps that nobody named one (`thinner_pins`); a wall of an older file does not have it, so its holes stay what and where they are. A peg of 16 takes a depth of 48 and at 45 degrees a width of 24 (1 + sqrt 2) = 58.

**Two tenons in one host** keep 10 mm between them, found with the real mortises, as today. Floors are level, so from both sides of a post of 140 each may be 140 / 2 - 5 = 65 deep, as with `square`. The least length is
30; the extra for a slanting end is only for `axis`. Where tenons are changed, 10 mm also stay between a mortise and the tenon that its timber has itself. `joint.edit` says so if less is left and changes the tenon all the same; many at once: section 7. Bridle joints, step joints, dovetails and all others stay as they are.

## 6. BTLx 2.1

**Mortise: `Pocket`, not `Mortise`.** A `Mortise` is a box. With a `Slope` its floor tilts along with its ends, which is today's shape. A `Pocket` with `Angle` 0 or a turn about Z alone has a level floor, and its tilts
are the angles between floor and wall inside: 180 - *a* at the heel, 90 at the toe and at both sides. `StartDepth` *d* + *p*, `Length` *G*, `Width` *t* + 2 *p*, `Inclination` and `Slope` 0, limited all round but at the
top. The writer has this case since the floor of laps was mended (section 6 of `btlx.md`, "`Pocket` with a floor parallel to its side"); it needs the cut as a prism across the host.

**Tenon: the wood beside it, no `Tenon`.** A BTLx tenon is a box square to its shoulder; this one has a slanting heel. Written are, for a tenon with wood on all four sides:
- beside each flat side a `Lap` (its start face is upright there), at the heel a `Pocket` with its floor parallel to its side and the shoulder as leaning wall, as today;
- at the toe, two faces square to each other and both aslant to the brace, a `DoubleCut`; the end a `JackRafterCut` with the angles of the shoulder, *d* / sin *a* further along the brace.

**Reading**: our reader makes a notch of `Pocket`, `Lap` and `DoubleCut` and a plane cut of `JackRafterCut`. The solids come back the same, as cuts and not as a tenon, as with `axis`. `docs/handbuch/austausch.md` says
so for the slanting tenon already. Whoever wants a tenon that the machine knows as one takes `square`. `Mortise` with `Slope` for `axis` is right and stays.

## 7. What makes tenons, and changing them

| who | today | then |
|---|---|---|
| `joint.tenon`, `joint.brace` | the choice | the third value |
| carport and terrace roof, braces | always `axis` | a value `tenon_direction` with all three, `flat` for new ones; posts stand square, nothing changes for them |
| timber-framed wall, braces | always `square`, so that the plate comes down from above | a value with `flat` (new ones) and `square`; both allow that. `axis` is not offered. No narrowing, but shorter until 10 mm of the end stay |
| joists, posts, rails: 90 degrees; roofs, stairs, railings, windows, detail groups: no tenons | - | nothing |

- **Constructions of old files**: a value that is not in the file means `axis` for a carport and `square` for a wall. It must not come from the defaults of the rules: both have `serde(default)` for the whole struct, so a
  new default would change old carports at their next edit. The value is written only if it is another one than that.
- **One tenon**: properties or `joint.edit` with `tenon_direction`. All numbers stay; `length` then means the depth or the way along the axis. An emptied `length` is the usual one again (section 11). The note with the new sawing lengths comes as today.
- **Many**: `joint.tenon` with `elements` skips joined pairs today. It gets `existing`: `keep` (default) or `change` (`vorhandene=ändern`): the tenons that are there between these timbers take the values **that are named
  in the line**, all others stay. A tenon that would leave less than 10 mm to another one in the same timber (section 5) stays as it was. What counts is how all of them are after the line, not their order: if two meet, both stay, and if one
  of those stays in the way of a third, that one stays too. One undo step. The answer counts the changed ones and gives the reason for each one that cannot be changed. The note about skipped pairs names this line.

## 8. Acceptance

Brace 100 wide and 140 high, square cut at its far end, 1000 along its axis up to the face of a post 140 x 140 x 2000. Tenon *t* 40, *c* 90, *d* 50. Volumes in mm³, to 1 mm³; lengths to 0.001.

| | 45°, *p* 0 | 45°, *p* 2 | 60°, *p* 0 | 60°, *p* 2 | 90°, *p* 0 | 90°, *p* 2 |
|---|---|---|---|---|---|---|
| tenon at shoulder / end | 127.279 / 77.279 | same | 103.923 / 75.056 | same | 90 / 90 | same |
| tenon volume (brace 14,000,000 +) | 204,558.4 | same | 178,978.6 | same | 180,000 | same |
| blank beyond the axis point | 80.355 | same | 69.282 | same | 50 | same |
| mortise at face / floor, 50 + *p* deep | 127.279 / 77.279 | 132.108 / 80.108 | 103.923 / 75.056 | 108.232 / 78.210 | 90 / 90 | 94 / 94 |
| mortise volume (post 39,200,000 -) | 204,558.4 | 242,774.3 | 178,978.6 | 213,290.4 | 180,000 | 215,072 |

By hand at 45 degrees: *B* = 90 √2 = 127.279, *s* = 50, 40 · 50 · (127.279 - 25) = 204,558.4. With play *F* = 127.279 + 2 + 2 √2 = 132.108, *G* = *F* - 52, 44 · 52 · (*F* - 26) = 242,774.3. Blank: 45 + 50 / √2 = 80.355,
more than the 70 of the toe of the shoulder. At 60 degrees: *B* = 90 / 0.866025, *s* = 50 / 1.732051 = 28.868, blank 25.981 + 43.301.

1. **Corners**, not only volumes, since a tenon with toe and heel exchanged has the same volume. At 45°: tenon (-63.640, 0), (63.640, 0), (63.640, 50), (-13.640, 50); mortise with *p* 2 (-66.468, 0), (65.640, 0),
   (65.640, 52), (-14.468, 52). At 60°, tenon: (±51.962, 0), (51.962, 50), (-23.094, 50).
2. All columns again with the whole turned by 23° about an axis that is none of the world, mirrored, and with the brace drawn from its other end: same numbers, the square end at the toe. At 90° `axis`, `flat` and `square` give the same solids, sheets and BTLx.
3. `axis` at 45° in the same place stays as it is: 180,000 at tenon and mortise, blank + 70, depth 3.536 to 67.175. The sheet has the two notes of section 4.
4. No overlap between brace and post in `model.check` in any case; the closest distance of the walls is *p*.
5. Deepest: brace 100 x 100, *c* 70, 30°, *d* 80 is refused with 75 ((140 - 10) tan 30° = 75.06). *d* 75 is made.
6. Pegs at 45°, *d* 50: one of 16 sits 25 deep and 17.47 towards the toe. One of 20 is refused (needs 60 of depth). Brace 100 x 100, *c* 70, *d* 80 with 20: refused with a width of 73; with *c* 73 it is set.
7. Two braces 100 x 100 with *d* 80 from both sides of a post of 140: both 65, and the note.
8. BTLx at 45°, *p* 0: `Pocket` with `StartDepth` 50, `Length` 77.279, `Width` 40, tilts 135, 90, 90, 90; at 60° 75.056 and 120. Both parts read back by the test reader and by our own with the volumes of the table;
   `compas-check.sh` agrees.
9. Files: a drawing without `flat` is written byte for byte as before and keeps its version; with one it is version 7, and again the old version once the tenon is changed back. An old carport, whose braces have `axis`, and an old timber-framed wall,
   whose braces have `square`, keep their volumes when they are opened, edited, copied and mirrored, whatever the default constant is.
10. Played as a carpenter: set, move the post, turn by 23°, stretch, undo, save, open; make the brace flatter until it is too deep and read what is said.

## 9. Limits and steps

Left out: flush or bare-faced tenons as a kind of their own (`offset_y` does it), a housing for the brace, a check of the load over the toe face, guests that lean to both sides.

**Step 1: the shape.** `frato-timber`: `joint.rs`, `tenon.rs` (with the four corners of the profile as a public answer beside `TenonPlace`, so that nobody works them out again), `brace.rs`, `suggest.rs`, `part.rs`,
`messages.rs`. `frato-session`: `specs.rs`, `commands.rs`, `joints.rs`, `braces.rs`, `pegs.rs`, `doc.rs`, and the places that build a `Tenon` (`canopy_plan.rs`, `floor_plan.rs`, `timberwall_build.rs`) without a change of
shape. `frato-drawing`: `view.rs`, `words.rs`. `frato-io-btlx`: tests, code only if case 8 fails. `frato-ui`: `input/words.rs` ("abgestirnt"). Docs: the specs named at the top, `verbindungen.md` and `austausch.md` in
both languages. Cases 1 to 10 without the carport.

**Step 2: handing on.** `frato-session`: `canopy_rules.rs`, `canopies.rs`, `canopy_plan.rs`, `timberwall_rules.rs`, `timberwalls.rs`, `timberwall_build.rs` (pins and `Body` take the corners from step 1), `doc.rs`,
`pairing.rs` and `specs.rs` for `existing`. Docs: `canopy.md`, `timber-frame-wall.md`, `commands.md`, the manual pages on carport and timber-framed walls. Checks: the carport of case 9, a wall with `flat` at 60 and 70
degrees with pins, eight tenons changed in one line and undone.

## 10. Settled

Source: a carpenter's answer, December 2026.

1. The toe side is cut square to the post, as in section 3.
2. `flat` is the default for everything new that slants, also for braces of timber-framed walls. Drawings that are there keep their shapes.
3. Whether "abgestirnt" is the word in use was not confirmed. It stays, with the explanation in the bracket.

## 11. Usual depths

**[own]**, not from the carpenter's answer. `length` was the way along the brace and is the depth now, so the same number would make deeper mortises. The usual value of tenons on slanting timbers is chosen so that the mortise at 45 degrees is as
deep as before: 80 sin 45 = 56.6, in steps of 5 mm **55**. Values that are named, in a preset, in a file or in the settings stay what they are.

| | before | now |
|---|---|---|
| `joint.brace`, `tenon` | 80 along the brace | 55 deep (`flat`, `square`), 80 along (`axis`) |
| `joint.tenon`, `length`, at a slanting timber | 80 along it | 55 deep (`flat`, `square`), 80 along (`axis`) |
| `joint.tenon` at 90 degrees | 80 | 80 |
| carport, tenons of the braces | 80 along the brace | 55 deep (`flat`, `square`), 80 along (`axis`) |
| carport, tenons of the posts | 80 | 80 |
| timber-framed wall, all tenons | 60; those of the braces were square, so 60 deep | 60, as deep as before |

- The carport has one value `tenon` for posts and braces. As long as nobody names it, the braces have their own 55 (`brace_tenon` in the file); a named one is that of both. An older file has no `brace_tenon`, so `tenon` is that of both.
- **From both sides of a post** of 140, 55 + 55 leave 30 mm, in one of 120 just the 10 mm. In a post of 100 both get 45 long, with a note, as always. In a timber-framed wall 60 + 60 leave 20 in the usual post of 140.
