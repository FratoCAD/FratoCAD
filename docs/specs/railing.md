# Railing along an edge (Umwehrung)

A level railing around the opening of a stair, on a gallery, a balcony or a terrace: `frato-stair` works it out (`guard.rs`), the
commands `railing.*` keep it as a construction (`constructions.md`). In our own words, from trade practice and these public texts:

- What a railing is made of, and that its height is measured from the floor to its upper edge:
  [baunetzwissen.de, railing](https://www.baunetzwissen.de/treppen/fachwissen/treppenelemente/gelaender-167516).
- That a building rule asks for one where people can fall, and for no more than 120 between balusters where small children are
  expected: [LBOAVO of Baden-Württemberg, § 3](https://lxgesetze.de/lboavo/3).

**Every size is a usual one. How high a railing has to be and whether it holds a person is not looked at.** The railings beside the
flights of a stair are in `stair.md`, section 6.

## 1. The line

- Two points or more at one height, open or closed, with corners of any angle from 30° on. A point that is there twice or lies on a straight
  piece counts for nothing. A line that ends where it begins is closed. A line that crosses itself, or comes so near to itself that the
  timbers would stand in each other, is refused.
- A piece beside a corner that is so short that its post would stand in the timbers of the other side is refused as well, with the shortest
  length that works. In a closed line, where other pieces would change with it, the length is the least that is needed.
- The line is the edge of the floor. The railing stands on one side of it (`side`), its posts `inset` behind it. Unless it is
  told, that is the side to which the line bends, the inside of a closed one, and the left of a straight one.
- **Around the opening of a stair** (`stair`): the opening through which the stair comes up, in the floor on which it ends. The railing
  stands outside of the opening, on the floor. Where one steps off the stair it is open, as wide as the stair with its strings and posts.
  - If more than one distance between balusters stays free beside the stair on that side of the opening, as with a half turn, the railing goes round
    the corner up to the stair. Otherwise it ends at the corner.
  - If the railing of the stair itself has a post there, that one is the end. It gets no second post beside it: the rails end at its side, or run past it
    and touch it (up to 25 for a packing piece at the handrail). The widest of the rails has to keep clear of it. A post of the stair that is too low or stands askew does not count.
  - **Along a wall** that stands on that floor at the edge there is no railing: one that runs with it for nine tenths of the side and is nearer than the posts
    are deep. Neither is there one beside the opening where the floor ends. What is left out is said. If more than one piece remains, the longest is made, and a note has the
    line for each of the others: it ends with the opening, where it gets a post of its own, and has the sizes that are not the usual ones.
- **Gaps** (`gaps`) are pairs of distances along the line from its beginning, for example `2000;2900`: the room between the two posts that stand there. A gap lies on
  one straight piece. If it begins at the face of a post, that post is enough.

## 2. The timbers

| Rule | Default |
|---|---|
| Upper edge of the handrail over the floor (`rail_height`) | 900 |
| Outer faces of the posts behind the edge (`inset`) | 20 |
| Posts, square (`post`) | 80 |
| From middle to middle of two posts at most (`spacing`), or so many between the ends of each piece without a gap (`posts`) | 1500 |
| Handrail, width and thickness | 80 × 40 |
| Lower rail, width and height; height 0 for none | 40 × 60 |
| From the floor to the lower rail | 80 |
| Balusters, square; most room between them | 30; 120 |
| Upright boards, width, thickness and most room between them | 120 × 20; 20 |
| Lying rails, height and thickness; most room as between balusters | 60 × 30 |

Height, posts, their distance, balusters and their gap are the delivered ones; a new railing begins with those of the settings ([settings.md](settings.md)).

- **Posts** stand at the ends, flush with them, at the corners, on both sides of a gap, and in between at equal distances. The middle
  of a corner post is where the axes of the two sides meet. Up to a turn of 45° it stands askew to both sides by the same angle, beyond that
  with two faces square to them at a right angle, and askew by the same angle otherwise.
- **The handrail** lies on the posts. At a corner two pieces meet in a mitre. Over posts in between it runs through; it is joined over the
  middle of one only if it gets longer than `longest`, which is the longest length in stock unless it is told. Two posts further apart than that are remarked.
- **The lower rail** and lying rails end at the posts, sawn to their faces.
- **Balusters and boards** are plumb, from the lower rail or the floor to the handrail. There are as few as keep the rule, with equal gaps, also beside the
  posts. Boards between which less than half the room would stay are sawn narrower.
- **Openings** are measured level in the middle of the railing, from one timber to the next. Posts with no more between them than balusters (or boards) may have get no
  lower rail and no infill. `widest_gap` is the widest opening of all, without an infill there is none. Beside a post that slants a baluster stands further away if it has to. If there is too much room for nothing and
  too little for a whole baluster, the railing is refused with the shortest length that works. If the infill is so thick that it cannot come near enough to the post of a sharp corner, a note says how wide the opening is.
- A post beside which there is no handrail goes up to the full height.

Example, 3000 long with the defaults: posts at 40, 1500 and 2960, two times nine balusters of 720 with 111 between them, a handrail of 3000.

## 3. Changes

A railing is a construction: its parts keep their numbers and what was changed by hand as long as they are there, and it is moved, turned, copied,
dissolved and deleted as one. The place of a part is the middle of its section, at its foot or its beginning: a timber with another section goes along about its middle. `railing.edit` (umwehrungsdaten) changes every value, also the line. A railing that got a line, or `from_stair=no`, belongs to no stair any more and says nothing about one. A new size, such as another
`inset`, also works out anew where it ends at the post of the stair.

**It moves by itself only with its opening**, if that is moved without another size (`stair.md`, section 9). If the stair it was made for, the opening or the floor changes so that the railing would stand elsewhere, a note says so once, with
the line that takes it along: `guardraildata 1 from_stair=yes` (`umwehrungsdaten 1 from_stair=ja`). Gaps are dropped then if the line got other
lengths, and that is said. If stair and floor move together with it, nothing is said. If the stair has got longer than its opening, as after the floor was raised,
the note has the line that makes the opening large enough first, or says that the floor has no room for that.

A new size can put a side in front of the line or take one away (a `baluster_gap` smaller than what is free beside the stair). Gaps then stay where they
are in the building; one that does not fit any more is dropped and named. `from_stair` goes neither with a line nor with its side or height (`level`).

The storey is raised with the floor it stands on (`storeys.md`).

## 4. Keys

`rl1/first/post`, `rl1/last/post`, `rl1/corner2/post` (the second point of the line), `rl1/gate1/post1`, `rl1/leg1/post1`, `rl1/leg1/rail1` (handrail),
`rl1/leg1/field2/lower`, `rl1/leg1/field2/baluster3`, `…/board3`, `…/rail3`. Leg 1 goes from the first point to the second one.

## 5. Not there

- Railings that slope, at walls, of glass or steel; handrails that bend; caps on posts.
- Tenons, screws and brackets at the floor are set by hand.
- Clicking an edge of the floor instead of typing the line; its corners can be snapped to.
