# Timber stair

What `frato-stair` works out and what the commands `stair.*` do with it, in our own words. Sources are trade practice and
these public texts:

- The step rule, two rises and a going, 59 to 65 cm:
  [baunetzwissen.de, Schrittmaßregel](https://www.baunetzwissen.de/glossar/S/schrittmassregel-3272931). The two other rules of
  thumb, comfort (going less rise 12 cm) and safety (going and rise 46 cm):
  [heinze.de](https://heinze.de/m2/82/65382/pdf/79/15230979px595x842.pdf),
  [DGUV](https://dguv.de/medien/barrierefrei/anforderungen/bau_gestaltung/treppen/gestaltung/kapitel8-1.pdf). All three meet at
  a rise of 170 and a going of 290.
- Usual rises, goings and nosings of stairs in dwellings:
  [baunetzwissen.de, steps](https://www.baunetzwissen.de/treppen/fachwissen/treppenelemente/stufen-definition-begriffe-und-regeln-3352555).
- What winding steps are, and that there are several ways to lay them out, one of them by calculation:
  [baunetzwissen.de, Stufenverziehung](https://www.baunetzwissen.de/glossar/s/stufenverziehung-8104722).
- Strings and how steps sit in them:
  [baunetzwissen.de, strings](https://www.baunetzwissen.de/treppen/fachwissen/treppenelemente/wangen-3352551). Risers let into the
  tread above: textbooks on joinery out of copyright.
- After how many rises a landing should follow, and how deep it is:
  [baunetzwissen.de, landing](https://www.baunetzwissen.de/treppen/fachwissen/treppenelemente/podest-167520).
- How high a railing is and that its height is measured plumb from the front edges:
  [baunetzwissen.de, railing](https://www.baunetzwissen.de/treppen/fachwissen/treppenelemente/gelaender-167516). That 120 between balusters is
  what a building rule asks for where small children are expected: [LBOAVO of Baden-Württemberg, § 3](https://lxgesetze.de/lboavo/3).
- That a building rule may only ask for a width that is enough for the traffic:
  [BayBO, article 32](https://www.gesetze-bayern.de/Content/Document/BayBO-32).

The crate is pure calculation: millimetres, Z up, no session, no kernel, no window. **Every size is a usual one and no proof
of strength. The building rules of the place decide**; the limits below are values that a joiner changes and keeps as a
preset.

**Done: stairs with closed strings** (Wangentreppe, eingestemmt) **or cut strings** (aufgesattelt), straight or turning a quarter or a
half, on a landing or with winding steps, and railings. What comes next is in section 11.

## 1. Words and measures

| Word | German | Meaning |
|---|---|---|
| Height | Geschosshöhe | from the finished lower floor to the finished upper floor |
| Rise | Steigung | from tread to tread; all are equal |
| Going | Auftritt | from front edge to front edge, level; all are equal |
| Run | Lauflänge | from the first front edge to the last one; the exit tread lies beyond it |
| Stride | Schrittmaß | two rises and a going |
| Nosing | Unterschneidung | how far a tread stands out beyond the riser below it |
| String | Wange | the board at each side that carries the steps |
| Closed string | eingestemmte Wange | treads and risers are let into it |
| Cut string | aufgesattelte Wange | sawn to the shape of the steps; the treads lie on it |
| Width | Laufbreite | clear, between closed strings; on cut ones the length of the treads |
| Flight | Lauf | rises that follow each other without a landing |
| Landing | Podest | the level place between two flights |
| Gap | Treppenauge | between the flights of a half turn, from string to string |
| Winding step | gewendelte Stufe | narrower at the inner side of a turn than at the outer one |
| Walking line | Lauflinie | where people walk and the going is measured: in the middle of the stair |

A stair of 15 rises has 14 treads and 14 goings: the upper floor is the last step. With a landing there is a tread and a going
less, because the landing is a step as well. Left and right are those of a person who goes up.

## 2. The steps

| Value | Default |
|---|---|
| Rise that is looked for | 180 |
| Stride that is looked for | 630 |
| Rise within | 140 to 200 |
| Going at least | 230 |
| Stride within | 590 to 650 |
| Width at least | 800 |
| Headroom at least | 2000 |
| Rises of one flight at most | 18 |
| Going of winding steps at the inner strings at least | 100 |

- **Number.** The one that brings the rise nearest to 180. If going or run are given, the one that brings the stride nearest
  to 630. If the rise would be higher than the limit, there is one step more.
- **Going.** 630 less two rises, but not less than the least going.
- A person can fix the number, or a rise near which it is to lie, and the going, or the run. What is fixed stays when other
  values change. The run counts the goings of all flights, not the landing.
- **All flights have the same rise and going.** Half of the rises lead to the landing, of an odd number the larger half. The
  number up to the landing can be given (`first`); on either side of the landing there are at least two.
- **Missing a limit is a note, not a refusal.** The stair is built, and the answer names the value and the limit.
- Refused is what cannot be built: less than 2 or more than 100 rises, treads with less than 10 between them, a going of less
  than 50, or less than the nosing or the riser.

Example, 2700 high: 15 rises of 180, going 270, run 3780.

## 3. The parts

| Rule | Default |
|---|---|
| Width | 900 |
| Strings | closed |
| Strings, thickness | 50 |
| Upper edge of the strings over the front edges, square to the pitch | 40 |
| Lower edge of the strings below the steps | 40 |
| Depth of the housings | 15 |
| Wood that stays of cut strings under the steps, square to the pitch | 150 |
| Treads beyond cut strings, at each side | 40 |
| Treads, thickness | 45 |
| Nosing | 40 |
| Risers, thickness | 20 |
| Depth of the groove for a riser in the tread above it | 10 |
| Exit tread | yes; reaches 0 onto the upper floor |
| Material | C24 |

Width, thickness of treads and strings, housing, nosing and the height of the handrail are the delivered ones; a new stair begins with those of the settings ([settings.md](settings.md)).

- **Treads** are as deep as the going and the nosing. Their top lies at the height of the step.
- **Risers** stand behind the tread below them, from its underside, and end in the groove of the tread above. The first one
  stands on the lower floor. A stair can do without them.
- **The exit tread** (Austrittsstufe) lies level with the upper floor, from the last front edge to the end of the strings, and
  further onto the floor if asked for. Without it the last riser reaches up to the floor.
- **Strings** are boards whose edges run with the pitch. They are as wide as steps and margins ask for, in full centimetres
  upwards; the lower margin takes what is left over. A given width is refused if the steps would come out below.
- They are cut plumb in front, as far before the first front edge as the upper margin, level on the lower floor, and plumb at
  the end, flush with the back of the last riser. There the opening of the floor begins.
- **Housings.** Every tread and every riser sits in both strings; the string loses exactly the room they take. A housing for
  the exit tread is open at the end of the string.

Example with round numbers: 2700 high, 15 rises, going 240. The pitch line is the long side of a triangle 3 : 4 : 5.
Square to it the steps take 216, with both margins 296, so the strings are 300 wide; their blanks are 4445 long.

### Cut strings

- The strings stand under the treads, in from their ends. Their upper side follows the steps: level under each tread, plumb behind
  each riser. Margins and housings have no meaning here.
- **Risers stand on the tread below**, their back flush with its back and with the plumb cut of the strings, and end in the
  groove of the tread above. So a tread is deeper by the thickness of a riser: going, nosing and riser.
- The strings are as wide as the steps are sawn into them and the wood that has to stay asks for, in full centimetres upwards. A given
  width is refused if less than 20 stays.
- They begin plumb behind the first riser, level on the floor. At the top they go on by 60 under the exit tread, which
  is deeper by that; the opening of the floor begins there. Without an exit tread they end at the last riser.
- A step sawn into the string is a birdsmouth between string and tread, a joint like that of a rafter on its purlin.

With the same example: a step is sawn 180 × 240 / 300 = 144 deep. With 150 below that the strings are 300 wide, and 156
stay. The whole is 3480 long.

## 4. The landing

Two flights and a level board between them, on posts and beams. **Quarter turn** (Viertelwendung): the second flight goes off
square to the first one. **Half turn** (halbe Wendung): it goes back beside the first one. Both to the left or to the right.

| Rule | Default |
|---|---|
| Posts, square | 100 |
| Posts over the landing | 0: 50 over the strings that end at them |
| Beams, width and height | 60 × 160 |
| Gap of a half turn | 150 |

- **A flight is that of section 3**, with its own strings. The first one ends at the landing as a straight stair ends at the
  floor, and the board of the landing is its last step.
- **Posts** stand on the lower floor where strings and beams meet, in the line of the strings: four for a quarter turn, six for a half
  turn. The inner post of a quarter turn carries strings of both flights. The front of the posts is where the strings of the first
  flight end. Strings are cut plumb and end at the posts.
- Posts at strings go through the board and stand out over it, as something to hold a rail later. Those in the far corners
  end under the board. If a height over the landing is given, all posts have it.
- **Beams** lie under the board between the posts, let into them as deep as a housing. A half turn has a long one at the
  back and a short one under the gap, unless the posts there touch.
- **The board** is as thick as the treads and lies level with the last step of the first flight. It reaches to the outer faces of the
  posts, over the last riser of the first flight like a tread, and up to the first riser of the second, which stands behind it as
  behind a tread. The posts are cut out.
- The first step of the second flight begins as far behind the posts as the upper margin of the strings, 40.
- **Refused**: a gap that leaves no room for two posts (post less string), a post thinner than the string, beams so
  wide that two of them would meet in a post, fewer than four rises.

The board is deeper than the stair is wide: 1050 for a width of 900, without the parts over and before the risers.

**With cut strings** nothing stands out over the landing: all posts end under the board, unless a height over the landing is
given. Their outer faces lie under the ends of the treads, and the strings end within their thickness, so treads may reach beyond the
strings by at most post less string. The first riser of the second flight stands on the board, its back flush with the edge of the
board. The gap of a half turn lies between the ends of the treads and may be 0.

Example: 2880 high, 16 rises of 180, going 240, landing after 8 rises at 1440. Its front edge is at 7 × 240 = 1680, the posts begin
at 1740 and the landing ends at 2790. A quarter turn takes 2830 × 2830, a half turn 2830 × 2200.

## 5. Winding steps

The stair turns without a landing, by one quarter or by two. All steps keep the same rise and, on the walking line, the same going.
Only closed strings can do this.

**The walking line** runs through the middle and turns in a quarter circle around each inner corner, with half the width as radius.
For a width of 900 the quarter is 706.9 long.

**Where it turns** (`at`): at the start, one going after the first front edge; in the middle; at the end, one going before the last
one. In the middle of a quarter turn the corner lies where a step is evenly around it, so that no front edge runs into the corner. Or `before` says how long the first flight is from the first front edge to the inner corner. It is refused if nothing would be
left of the inner strings beside a post.

**How the steps are laid out.** At the inner strings the quarter circle shrinks to a corner. So the steps there are together
706.9 less deep than on the walking line, half of that before the corner and half behind it. The loss is spread:

- A step loses most at the corner, and evenly less with the distance from it on the walking line, down to nothing.
- It is spread just so far that `least_inner` stays at the corner. With a share `v` = 1 - least/going that may be lost and a half
  quarter `h`, the loss ends 2h/v from the corner. A place at the distance `t` on the walking line lies `t - v (t - t²/(4h/v))` from the
  corner at the inner strings, and from `t = 2h/v` on `t - h`. There the steps are straight.
- If the stair begins or ends before that, or the next corner is nearer, the loss is spread over what is there and does not come down
  to nothing. The room between the two corners of a half turn belongs to each with its half.
- A side of a corner that is too short for its half of the loss loses `v` at every step, and the other side takes the rest. If both
  together are too short, all steps on both sides lose the same, which leaves the most that is possible.
- The front edge of a step is the straight line through its place on the walking line and its place at the inner strings.

If less than `least_inner` stays, the stair is built and a note says how much it is.

**Beside the post** a step is mostly narrower than at the inner strings. The post in the inner corner stands out into the stair by
half of what it is thicker than a string, 25, and the front edges end there. The number beside the post is the least distance between
the ends of two neighbouring front edges of which at least one ends at a post. `least_inner` is not compared with it. The note, the
answer (`post_going`) and the list name it beside the other one; if it is not less, all three leave it out.

**The gap of a half turn** is at least as wide as a post is thick, 100, because one stands in each of the two corners. (At a landing 50
are enough, section 4.) What is taken by itself is 150, or the thickness of the post if that is more.

**No room for nosing and riser.** Both lie behind the front edge. If together they reach past the end of the inner string the edge
stands at, the stair is refused. The refusal says which length is too short, that of the first flight up to the inner corner or the
gap, what nosing and riser take, and a value that is enough by itself: a longer first flight or a wider gap, in steps of 10, otherwise
a smaller nosing.

**Treads** follow the front edges of two steps, with the nosing square to the front edge behind them, and follow the corner of the
strings. **Risers** stand under the front edges. Their ends are sawn square and sit as deep as the treads in the middle of
their thickness, so the housings of askew ones are a little deeper at one side. Between the corners of a half turn a line can pass by
the housings of the short inner string; it ends as deep in the post there.

A riser reaches into its groove, and the next one begins at the underside of the same tread. So no riser may reach behind the front of
the next one. In a narrow corner it is sawn shorter at the inner end, as long as both corners of its end still lie at least a third
of the housing depth, 5, in a string or a post. Otherwise it ends under the tread: over its whole length it is lower by the depth of
the groove, 10, the tread above it has no groove, and a note names all such risers. Such a stair is not refused: one that is refused
could not be read from an older drawing any more.

**Loose wedges.** In a corner an askew riser can come in at one face of a post and out at the next one, close to the corner between them.
Of the wood in front of the riser the housings of the treads below and above it then leave a wedge that nothing holds, as high as the
room between the two treads. It is cut off with them: the housing goes on up to the faces, as a notch of its own in the post. The same goes for the end of a
string. Riser and treads keep their size, and the wood behind the riser is not touched. The list of joints calls it "Wedge beside riser". If somebody deletes
the riser, the tread below or above it, or the housing of one of them in that timber, the cut goes too: the wood is held again.

What decides is what holds the wedge, not how thick it is. It counts as loose if

- at the ends of the riser less than 5 of wood is left up to the face the riser runs towards, or nothing, and
- above and below less than 5 × 5 of it lies beside the tread. The first riser stands on the floor, and nothing holds a wedge there.

5 is also what stays at least behind the housings of a string (section 10). The numbers behind this: in 148 stairs with winding steps
(quarter and half turns, gaps 100 to 300, 800 to 1200 wide, turning at the start, in the middle, at the end, after 400 and 900) 21 wedges of 1 mm² or more
were wholly loose, in 20 stairs. They were 1.2 to 21.1 thick, measured square to the riser, and 1.5 to 454 mm² large, so no thickness tells them from the
wood that is held. Eight more hung on 0.5 to 4.4 of wood beside the end of the riser; the next ones have 5.5 and more.

**Strings.** A string is one board for each side of each flight, sawn to the outline that its steps ask for. Unrolled along
the stair, the upper edge is the line through the front edges and the lower edge the line through the feet of the risers, each
moved outwards by its margin, so the edges bend from step to step and go on around the corner at the same height. Askew steps lie further on
or further back where they are let in deepest; the edges leave room for that. In a narrow corner a riser can stand before the one
below it; the edges count such steps as at least 20 apart. The outer
string of a flight goes on behind that of the next one, which ends at it. The inner strings end at a post in the inner corner, which
stands on the lower floor and 50 (or `post_above`) over the strings. Steps in the corner sit in the post.

Example: 2700 high, 15 rises of 180, going 270, a quarter turn in the middle. The first flight is 1401.6 long up to the inner
corner, which lies in the middle of the seventh step. The loss ends 1122.7 from there on the walking line. The seventh step has
110.2 at the inner strings, those beside it 140.9, 181.8, 222.7, 261.1, and from there on all have 270.

## 6. Railing

`railing` says on which sides of somebody who goes up there is one: `none`, `left`, `right` or `both`.

| Rule | Default |
|---|---|
| Upper edge of the handrail, plumb over the front edges and over a landing | 900 |
| Handrail, width and thickness | 60 × 40 |
| Balusters, square | 30 |
| Between two balusters at most | 120 |

- **Posts.** One stands on the lower floor in front of the string (on cut strings in front of the first step), one on the upper floor behind
  it, in line with the strings and with the section of the other posts. The posts of a landing and in the corners of winding steps are there
  anyway; they get as long as the handrails need. In the outer corners of winding steps there is a post only for a railing, and
  the strings end at it then. All stand 50 over the highest handrail that ends at them.
- **With cut strings** the posts of a landing go up through it. Those at which the second flight begins are also cut out of its first tread
  and riser.
- **Handrails** go straight from post to post, over the middle of the posts, and are sawn plumb at both ends. Their upper edge is as high
  over the front edges as the rule says. Over winding steps these are not in line. There it runs parallel to the line between its ends,
  so high that it is nowhere lower.
- **Balusters** are plumb. They stand on the upper edge of the strings, on a landing or on the treads, end under the handrail, and are sawn
  to the slope at both ends. There are as few as keep the rule. Between two posts all distances are equal, also those to the posts. On cut strings each baluster stands
  on one tread with its whole foot. There the distances between two posts may be up to 7.5 more or less than their mean, so 15 from one to another. If the fewest that
  keep the rule are less even than that, there is one more if that is more even, never two, and they are as even as they can be. A thickness of 0 leaves them out.
- Between posts that are no further apart than two balusters there is nothing, as in the usual gap of a half turn.
- **Refused**: a handrail that comes nearer than 50 to the timber under it.

A stair takes the thickness of a post more in front and behind, and at the side of a railing 25 more than its strings.

Example, the stair of 3 : 4 : 5 with closed strings: the handrail is 4355 long, 23 balusters are 822.5 long before their cuts, and 115.4
lie between them.

## 7. Place

The start is the front edge of the first step on the lower floor, on the line of the stair, and a second point gives the way
up. The stair lies on both sides of the line, or to its left or right. The outer faces of the strings are 1000 apart with the
defaults. For a stair with a landing this is the line of the first flight.

## 8. Commands

Parameters are in `commands.md`.

- **`stair.create`** (Treppe erzeugen) takes start and second point. The height is, in this order: `height`; that of the second
  point, if it lies at least 1000 higher; the top of the next floor above the start (from 1000 on). Otherwise it is asked for.
- **`form`** is `straight`, `quarter_landing`, `half_landing`, `quarter_winding` or `half_winding`, with `turn` (`left`, `right`) and
  `gap` (of a half turn); a landing has `first` (rises up to it), winding steps have `at` (`start`, `middle`, `end`) or `before` (length up
  to the inner corner). What a form does not have is refused. **`strings`** is `closed` or `cut`.
- **`stair.edit`** (Treppe ändern) changes place, height, width, steps, form, name. `by_rule` takes back what was fixed. If the stair
  moves, the way up stays unless a second point is given. When a stair gets a landing, its first flight and its steps keep their
  numbers and what was changed by hand.
- **`stair.parts`** (Wangen und Stufen) changes the rules of sections 3 to 6 and the limits of section 2.
- **`stair.delete`** takes the stair away.
- `steps` and `rise` exclude each other, as do `going` and `run`. What a person gives goes before what a preset says of the other
  one. The answer has `steps`, `rise`, `going`, `run`, `stride`, `pitch` (radians), `string_width`, `outer_width`, `form`, `length` (along
  the first flight, with the strings and the landing), `breadth` (square to it) and `top`; with a landing also `turn`, `first` and `landing`
  (its height), with winding steps `turn`, `inner_going` (the least depth at the inner strings) and `post_going` (that beside
  the post, if it is less).

A stair is a construction (`constructions.md`): its parts keep their numbers and what was changed by hand. Copying all of it
gives another stair. Raising a floor adjusts the height of the stair with it (`floor.md`, section 7). After a move by hand
or with `lift_above=no`, change the height with `stair.edit`.

On paper (`sheet.plan`) it is seen from above and cut along the middle of each flight; a straight one is also seen from its foot
(`plans.md`). The sheet of
a string (`sheet.part`) has the housings of the first step with all measures and of every other one the place where it begins
(`part-sheets.md`), running from the front end of the string.

### Names

Wange links, Wange rechts, Trittstufe, Setzstufe, Austrittsstufe; left string, right string, tread, riser, exit tread. Pfosten,
Podestbalken, Podestplatte; post, landing beam, landing. Antrittspfosten, Austrittspfosten, Handlauf, Geländerstab; post at the foot, post at the
head, handrail, baluster. The group is the stair; the subgroup is Wangen, Stufen, Podest, Geländer or, for posts that carry no landing, Pfosten. Strings and
steps, handrails and balusters are written to IFC as `IfcMember`, posts as `IfcColumn`, beams as `IfcBeam`, the board as `IfcPlate` (`names.md`).
All of them are parts of one `IfcStair` with its flights, its landing and its railings (`file-interop.md`, section 10).

### Keys of the parts

Part of the file format. `st1/` and then:

| Key | Part |
|---|---|
| `flight1/left`, `flight1/right` | the strings of the first flight |
| `flight2/left`, `flight2/right` | those of the second |
| `tread3` | the tread on the third rise from below, counted through all flights |
| `riser3` | the riser under it |
| `exit` | the exit tread |
| `landing1/board` | the board of the landing |
| `landing1/post/inner`, `/flight1`, `/flight2`, `/corner`, for a half turn also `/inner2`, `/corner2` | posts: at the inner strings, at the outer string of a flight, in the far corners |
| `landing1/beam/flight1`, `/flight2`, `/outer1`, `/outer2`, for a half turn also `/back`, `/eye` | beams: at the end of a flight, along its outer side, at the back, under the gap |
| `foot/left`, `head/left` | the posts of a railing in front of the stair and behind it |
| `rail/flight1/left`, `rail/landing1/outer1` | the handrail over a string, and beside a landing, named like the beam there |
| `baluster/flight1/left/3` | the third baluster from below under that handrail |

A stair with winding steps has `flight1` to `flight3` and the posts `turn1/post`, `turn2/post`, with a railing outside also `turn1/outer/post`. The landing after 8 rises takes the
place of `tread8`. Joints: the cuts of a string `st1/flight1/left/cut/front`, `/floor`, `/top`, for
a cut string also `/level`; a housing, or the step sawn into a cut string, is the key of the step with the string, `st1/tread3/left`, in the
corner of winding steps also `/left2`, `/turn1`; a loose wedge beside a riser `st1/riser5/turn1/wedge`; the groove for a riser is `st1/riser3/groove`; the end of a beam in a
post `st1/landing1/beam/flight1/inner`; the cut-out of the board for a post `st1/landing1/board/inner`, and of a step `st1/tread9/inner`. A handrail has the cuts
`/front` and `/top`, a baluster `/foot` and `/head`.

## 9. The room over the stair

Headroom is measured plumb over the plane through the front edges of the steps, as
[DGUV](https://dguv.de/medien/barrierefrei/anforderungen/bau_gestaltung/treppen/gestaltung/kapitel8-1.pdf) and the building
trade do. A stair that is too low cannot be repaired with a plane, so the program says so twice.

- **At once.** A command after which a floor leaves less than the limit names the headroom, the opening that is needed, and the
  words that make it: `treppenloch 344;-500 3420;500 floor=1`. If the floor has an opening for stairs there, the words make that one
  larger. This looks at the values of stairs and floors only, and says nothing twice.
- **The opening a stair leaves behind.** A stair makes no opening by itself, so none moves by itself either. If a stair is moved,
  changed or deleted and an opening for stairs that it needed serves no stair any more, a note names the opening and the words that
  close it. As long as a stair lacks room in that floor, closing is not advised: the note names the words that move the old opening there.
- **The opening goes, the stair goes along.** If `floor.opening` moves an opening without another size or way, the stairs that go up
  through it, the railings tied to them and those drawn along its edge (every piece within 50) move the same way, in one step, and a note
  names them. `take_along=no` leaves them. A stair goes up through a floor if it begins below that and ends at it (less than 500 off) or
  above it. Its opening is the one in which it ends 50 before its exit, or else the one for stairs with most of the room that it needs.
  - Everything stays if a stair would stand deeper in a wall, lack more room in an opening of another floor, or lose the lower floor under
    its first step. The note says which and by how much; for a wall, how far aside the stair would have to be.
  - If the opening is brought to a stair that stands beside it, only the railings go, unless `take_along=yes` is said.
  - With another size everything stays. A stair for which there is too little room is named with the millimetres that are missing.
- **The stair goes, the opening stays**, for its joists would change. A note names the words that move the opening by the same way,
  if the floor has room there and every other stair in the opening keeps its own. Otherwise it says which stair would lack how much, and
  names the words that make the opening larger if the moved stair needs that.
- **A change of run with the floor.** If the exit met the edge of the opening across the flight, measure the new distance
  along the last flight to that edge, not by the change of the whole run. Count the clearance with the opening.
  Allow 1.1 mm at the old edge for rounding the opening out to full millimetres and its corners to tenths;
  the edge may be out of square by 0.1 mm across the flight. Give the distance if it changes by more than
  0.5 mm. A different run need not move the exit in plan, for instance on a half turn with equal flights.
  An exit beside the opening or at the outside of the floor does not count. The check cannot tell a gap left on purpose
  from one that came with a change of height.
- **The check names what fits.** If parts of a stair clash with the floor because the stair ends beyond its opening, the finding names the
  run with which it ends at the edge. If a joint does not fit a post any more, the finding and the note after the command name the least of
  the usual thicknesses with which it fits again and no other joint is lost; the stair is worked out with it first.
- **As long as there is no floor** where the stair ends, `stair.create` and changes of the opening name the opening for a floor of
  300 (`ceiling`), so that it can be typed when the floor is drawn.
- Over a landing the headroom is measured from its board.
- Over winding steps the plane becomes a surface of flat pieces from front edge to front edge. It is laid out once, from the outer face
  of one string to that of the other, and the way between the strings is cut out of it. So every place has one height, and the opening
  that is asked for is enough.
- **The opening** is the rectangle around everything of the stair that lies too high under the floor: from where the plane through
  the front edges is the headroom below the underside, to the back of the last riser, as wide as the strings, and with a landing
  that lies too high around its posts as well. It lies along the
  joists. Corners are rounded to full millimetres, outwards.
- **A railing** may need more at its side: its handrails and the posts between them fit through the opening as well, wherever they reach
  over the underside. The post at the head stands on the floor and does not make the opening longer. If only the railing is in the way, the
  floor and the opening are named like that.
- **A floor that is not where the stair ends** (more than 0.5 higher or lower) is named with the height that brings the stair there.
- **`model.check`** compares the solids. The room over the way between the strings, as high as the limit, is compared with every
  part that is not of the stair: joists, beams, rafters, walls.

Example: 2700 high, going 240, floor of 262 whose underside is at 2438. The plane is at 438 where 2000 are left, so the opening
begins (438 - 180) / 0.75 = 344 behind the first front edge and ends at 3420.

## 10. Limits

- Height 100 to 30 000, width 200 to 10 000, housings at least 5 less deep than the string is thick.
- The housings are exactly as large as the steps. Room for glue, wedges or a tapered housing is not there.
- Treads and risers only sit in their housings; screws and stair bolts are set by hand.
- Strings end at the posts with a plumb cut, without tenon or housing. Bolts, screws or a housing are set by hand. **How strings,
  beams and posts are fastened, and whether they carry, is not looked at.**
- Treads on cut strings lie loose: no dowels, screws or brackets, and whether the wood between the steps splits is not looked at.
  BTLx has no birdsmouth yet, so the steps of cut strings are missing in that file, and its notes say so.
- The board of a landing is one piece in one thickness, larger than boards come. Whoever makes it of planks or panels
  cuts it apart or replaces it.
- A stair has one landing. All flights have the same width.
- Risers much thicker than usual (100) go through the strings where winding steps are very askew.
- Strings of winding steps are panels in lists, and each is one piece however long. The outer ones meet without a joint; tenons,
  screws or wedges are set by hand. Rounded inner strings are not there, and winding steps cannot lie on cut strings.
- Nothing looks at where a front edge meets the outer corner. `before` or `going` moves it.
- Handrails and balusters are only sawn to fit. Tenons, dowels and screws are set by hand, and **whether a railing holds a person
  is not looked at.** The post at the head stands on the upper floor, whether there is one or not. The railing around the opening of that
  floor is one of its own (`railing.md`). Handrails at a wall and handrails that bend are not there.
- The floor at the top is not cut by itself: set its opening with `floor.opening`.
- Moving a floor or a stair as a whole says nothing about the headroom; `model.check` finds it.
- A stair askew to the joists needs an opening that is larger than itself, because openings lie with the joists. One that turns gets
  the rectangle around all of it that lies too high, also where the corner inside the turn could stay closed.

## 11. What comes next

Handrails at the wall, curved strings (Krümmling), spiral stairs.
