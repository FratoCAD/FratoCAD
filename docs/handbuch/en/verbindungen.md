# Joints

The buttons for joints are on the tab “Connect” of the tools. The cuts (“cut”, “cutoff”, “notch”, “recess”, “chamfer”, “head”, “edgeprofile”, “trim”) are on the tab “Design” in the group “Cut”. “trim” is also here with the joints.

A joint in the program is more than a cut in the wood. It stays linked with the timbers and knows its values. If you move a timber, the joint follows. If something changes so that it no longer fits, it says so instead of silently disappearing. Every joint has a number.

## The truss, second part

You have drawn four timbers in [Design](konstruieren.md):

| No. | Timber | Section |
|---|---|---|
| 1 | Tie beam | 120 × 200 |
| 2 | Rafter left | 80 × 180 |
| 3 | Rafter right | 80 × 180 |
| 4 | King post | 100 × 100 |

Now you connect them. Type the commands one after the other.

1. **Birdsmouth on the left.** The left rafter sits on the tie beam with a birdsmouth. The birdsmouth is to get at most 60 mm deep.

   <!-- frato: given @binder4 -->
   ```
   birdsmouth #2 #1 60
   ```

   The values are the rafter (`#2`), the beam it sits on (`#1`) and the deepest cut allowed. The birdsmouth has a seat and a heel. The program works out both from where the timbers lie. The birdsmouth becomes joint 1.

2. **Birdsmouth on the right.**

   ```
   birdsmouth #3 #1 60
   ```

   Joint 2.

3. **Ridge.** The two rafters meet at the top and are cut to fit there.

   ```
   ridge #2 #3
   ```

   Joint 3.

4. **Trimming the king post to the rafters.** Its upper end is cut to the faces of the two rafters.

   ```
   trim #4 #2
   trim #4 #3
   ```

   Joints 4 and 5. First comes the timber that is trimmed (the king post), then the timber whose face it meets.

5. **Tenon at the bottom.** The king post gets a tenon at the bottom, the tie beam the mortise.

   ```
   tenon #4 #1 thickness=40 width=60 length=60 play=1
   ```

   Tenon 40 thick, 60 wide, 60 long, with 1 mm of play in the mortise. Joint 6. Without these values it is 40 thick and 80 long, and the width follows from the timber. If less than a third of the timber stays behind the mortise, a message says so and names the line for a shorter tenon.

6. **Bore for the peg.** A hole of 20 mm goes through tie beam and tenon. It begins in front of the tie beam at `0;-100;170` and goes in the Y direction.

   ```
   bore #1,#4 0;-100;170 y 20
   ```

   Joint 7. Without a depth the hole goes through everything.

You now have seven joints. Check the truss:

```
clash
```

The answer is “Nothing found.” The program has compared all pairs of timbers that could touch. It has found no overlap and no joint with a problem.

A test of what the joints do: move the tie beam up by 50 mm.

```
move #1 @0;0;50
clash
```

Now the program gives two warnings: the two birdsmouths are now 86.7 mm deep, and 60.0 mm are allowed. Everything else has gone along. The king post is 50 mm shorter, and the bore for the peg still sits in tie beam and tenon. The birdsmouths are still there and follow the timber, but they say that they no longer fit. With Ctrl+Z you take the move back (in the command line `undo`<!-- frato: run -->), and everything is right again.

7. **Repeating the truss.** Four trusses at a spacing of 1250 mm in the Y direction. First give all four timbers the group “Truss 1” and then copy the timbers. The joints are copied too.

   <!-- frato: expect 2 elements=16 -->
   ```
   attributes #1-4 group="Truss 1"
   copy #1-4 @0;1250;0 3
   ```

   The three copies are timbers 5 to 16 and have joints 8 to 28 (seven for each truss). The status line says “16 elements”.

It goes on in [Lists](listen.md) with the numbers and the part list of this truss.

## How you name the partners

The joints between a pair (tenon, step joint, dovetail, splice, bridle joint, lap, birdsmouth, ridge, trimming) take two timbers in fixed roles. The role is in the name of the value:

| Command | first timber | second timber |
|---|---|---|
| `trim` | the beam to cut | the beam it meets |
| `tenon` | the beam with the tenon | the beam with the mortise |
| `stepjoint` | the leaning timber (strut, rafter) | the timber with the notch (sill, purlin) |
| `dovetail` | the beam with the dovetail (secondary beam) | the beam with the pocket (main beam) |
| `splice` | the first beam, its half is below | the second beam, its half is on top |
| `bridle` | the beam with the tenon | the beam with the slot |
| `lap` | the first beam | the second beam |
| `birdsmouth` | the rafter | the purlin or the beam |
| `ridge` | first rafter | second rafter |

With just two timbers that touch you may also write `tenon #1,#2`<!-- frato: pattern -->: the program then sees for itself which one gets the tenon.

There is a second way, in which the program finds the pairs itself by contact. For this you select the timbers and call the command without a pair (or you say `birdsmouth elements=#1,#2,#3`<!-- frato: pattern -->; if you write only `birdsmouth #1,#2,#3`<!-- frato: pattern -->, the program tells you which two ways there are).

The program makes only joints that make sense for their kind. A birdsmouth needs a level beam that the rafter sits on. A ridge needs two rafters that rise towards each other. Tenon and dovetail need beams that meet more or less at right angles (at least about 45°). A bridle joint needs timbers that meet at their ends. If you select timbers 1, 2 and 3 of the truss and call `birdsmouth`, you get the birdsmouths 2 on 1 and 3 on 1. You do not get the birdsmouth of one rafter in the other. With `ridge` you get only the ridge between the two rafters.

> **Message.** The first message says how many joints were made and how many touching pairs were left out, with an example and the reason: “2 joints were made. 1 touching pair was left out, for example 2 and 3: the beam it would sit on does not lie level.” Below it stands every pair left out, one by one. The program does not check timbers like this that you name as a pair: there you decide.

If the roles are the wrong way round (`birdsmouth #1 #2`<!-- frato: pattern -->, the tie beam as the rafter), the program refuses: “the rafter is level or plumb, so seat and heel cannot be told apart”. If the timbers do not touch, it refuses as well. The command says why it does not work and changes nothing.

You cannot put the same joint on the same pair at the same place twice. The program refuses and names the joint that is there already. Change it with `change` or release it first. At another place (another end or another face of the timber) a second joint is allowed.

## The joints one by one

### End cut

Button “cut”. Command `cut beam end tilt`<!-- frato: pattern -->, and `turn` (default 0). Cuts the end of the beam at a slant. The tilt leans the cut towards the beam, the turn swings it sideways. The end is `start` or `end`.

```
cut #2 end 30
```

### Plane cut

See [Design](konstruieren.md), section “Cutting through, welding, cutting off”. The plane cut stays a joint and follows the timber.

### Notch

Button “notch”. Command `notch hosts guests`<!-- frato: pattern -->, and `clearance` (0). The “hosts” lose the shape of the “guests” plus the clearance. The notch stays linked and follows when a guest is moved.

```
notch #3 #4
```

Here the main beam 3 is notched around the secondary beam 4.

### Recess

Button “recess”. Command `recess elements`<!-- frato: pattern -->, and the measures. No second timber belongs to it: a birdsmouth for a purlin that is not drawn, a step at the end, a groove across the timber.

| Value | Meaning |
|---|---|
| `side` | the side the recess opens to: `bottom` (default), `top`, `front`, `back` |
| `end` | the end it is measured from: `start` (default) or `end` |
| `at` | distance from this end (0) |
| `length` | length along the timber |
| `depth` | depth; without it the recess goes right through |
| `corner` | for a birdsmouth: the inner corner lies this far behind the beginning; without it the ground is flat |
| `from`, `breadth` | distance from the edge and breadth across the side; without them the whole breadth |

```
recess #2 at=1000 length=120 depth=40 corner=90
recess #2 side=top end=end length=100 depth=50
```

Only the length is needed. The default counts for everything you do not type. With the button the program asks for every value; Enter takes the default, Ctrl+Enter (“Finish”) takes it for all that are still open.

The first line cuts a birdsmouth into the bottom, 1000 mm from the start, 120 mm long and 40 mm deep. The second cuts a step into the top at the end. Instead of the measures you can also click the corners: from the edge inwards and out again.

The recess moves with the timber. If the timber gets longer, a step at the end goes with the end. A birdsmouth in the middle of the timber stays where it is, because that is where the purlin lies. If the timber gets thicker or thinner, the recess stays as deep as you gave it, measured from the side it is open to. If you measured from the end (`end=end`), every later change of `at` counts from the end too, until you give another end.

**On a rafter**, when you change the pitch or the overhang of the roof afterwards: a recess for which you gave `end`, or which takes wood from the end, stays at that end. Every other one stays at its place in the house, that is as far from the wall or from the ridge as before. Cuts at the foot keep their measures, cuts at the ridge stay with the ridge. If the rafter does not reach there any more, or the ridge is gone, a note names the place.

### Chamfer

Button “chamfer”. Command `chamfer elements`<!-- frato: pattern -->. Takes off the long edges of rectangular timbers. Without anything else all four edges get a chamfer of 10 × 10 along the whole length.

| Value | Meaning |
|---|---|
| `edges` | `four` = all four (default), `top` = both on the top, `bottom` = both on the underside, `front` = both on the front, `back` = both on the back, or a single one: `top_front`, `top_back`, `bottom_front`, `bottom_back` |
| `size` | size of the chamfer, measured on the top or the underside (10) |
| `angle` | angle to the top or the underside (45°), from 5° to 85° |
| `from_start`, `from_end` | so much of the edge stays at the start and at the end (0) |

```
chamfer #4 size=15 from_start=200 from_end=150
```

Every edge is a joint of its own, so you can change or delete them one by one. If the timber gets longer, thicker or thinner, the chamfer keeps its size and its distance from both ends. It stops square to the timber. Round timbers and panels cannot be chamfered.

### Head

Button “head”. Command `head elements`<!-- frato: pattern -->. Gives free ends of rafters and purlins a profile. It takes the corner between the end face and one side. Without anything else a rafter gets its profile at the lower end, a level timber at both ends.

| Value | Meaning |
|---|---|
| `shape` | `slope`, `step`, `cove`, `round` = a rounding, `ogee` = rounded at the end face and hollow towards the side (default) |
| `length` | length along the side (half the height of the timber) |
| `depth` | height along the end face (half the height of the timber) |
| `end` | `free` = the lower end, of a level timber both (default), or `start`, `end`, `both` |
| `side` | side the profile is open to: `bottom` = underside (default), `top`, `front`, `back` |

```
head #4 shape=cove length=120 depth=80
```

If the end is cut plumb, as at the foot of a rafter, `depth` is measured along that cut, else square to the timber. So cut the end first and profile it afterwards. If the timber gets longer or thicker, or the roof another pitch, the profile goes along. If you turn, mirror or transfer the finished timber, it keeps its shape. Every end is a joint of its own. With `change` you give it another shape or other measures. Curves are made of short straight pieces that miss the curve by 0.1 mm at most.



### Edge profile

Button “edgeprofile”. Command `edgeprofile elements`<!-- frato: pattern -->. Rounds the long edges of rectangular timbers or gives them another profile. Without anything else all four edges are rounded with a radius of 10 mm along the whole length.

| Value | Meaning |
|---|---|
| `edges` | which edges, as for the chamfer |
| `shape` | `round` = a rounding (default), `cove`, `ogee`, `step` = a rebate |
| `size` | size, measured on the top or the underside (10) |
| `depth` | depth down the side (as much as `size`) |
| `from_start`, `from_end` | so much of the edge stays at the start and at the end (0) |

```
edgeprofile #4 edges=front shape=cove size=20
```

Every edge is a joint of its own. If the timber gets longer, thicker or thinner, the profile keeps its measures. Roundings are made of short straight pieces that miss the curve by 0.1 mm at most. A slope at the edge is a chamfer. BTLx files leave out profiles with roundings; the message when saving names them.

### Trimming

Button “trim”. See the truss above. The end of one beam is cut flush with the face of the other that it runs into.

The beam may also run right through the other one, however far. If you click it in the model after the button, the side you clicked stays. Without a click the longer part stays. What counts is what can be seen of the timber, not how long it is drawn. In one line you give the side by a point on the part that stays:

<!-- frato: new -->
```
beam 0;0;0 x5000 80x180
beam 3000;-1000;20 y2000 100x140
trim #1 #2 near=500;0;90
```

If more than 1000 of the timber goes, it is drawn shorter as well. What sat in the piece that goes is gone: cuts, bores and joints there. A message names them, and one undo brings everything back. Of a row of bolts, screws or dowels those stay that still hold.

If the beam ends before the other one, it is made up to 1000 longer. If the gap is larger, the message says how far it is and offers “Make it longer” to click. “Do not meet” means that the beam passes beside the other one; making it longer does not help there.

Tenon, step joint, dovetail and joist hanger sit at the drawn end of the timber. It may lie no more than 1000 before or behind the other one. Otherwise the message gives the distance and the line that makes it fit.

### Tenon

Button “tenon”. Command `tenon guest host`<!-- frato: pattern -->: the beam with the tenon, then the one with the mortise. Values: `thickness` of the tenon (40), `width` of the tenon (without it, it follows from the timber), `length` of the tenon (80; at a slanting timber 55 deep, with `axis` 80 there too), `play` in the mortise (0), `tenon_direction` `flat` (default), `axis` or `square`. For an example see above.

The numbers for thickness, length and play are the delivered ones. If you have set your own in the settings under “Drawing”, those count. The length that you set counts at right angles and with `axis`. Otherwise a tenon at a slanting timber stays 55 deep, and the message says so if your setting did not count there.

On a slanting timber, such as a strut or a brace, there are three kinds:

- `tenon_direction=flat`: the tenon runs in the direction of the timber, but its end lies parallel to the other timber. The mortise is equally deep everywhere. One narrow side stays in line with the timber; there the wall of the mortise slants. The other one is cut square to the other timber; there the wall goes straight down. Here `length` is the depth in the other timber.
- `tenon_direction=axis`: the tenon runs in the direction of the timber and ends square to it. So the floor of the mortise slopes as well. `length` is measured along the timber.
- `tenon_direction=square`: the tenon stands square on the other timber, and the mortise goes straight in. It is narrower, because it would otherwise stick out of the slanting timber, and the timber is sawn longer.

**New since 0.6.0:** until now `axis` was the default. Tenons in older drawings stay as they are, also when you edit, copy or mirror them. If you want them `flat`, change them with the line under [Braces](#kopfbänder). If a timber leans to two of its sides at once and you name no kind, the tenon runs along the timber, because there is no `flat` one there.

A `flat` tenon gets narrower towards its end. At least 10 mm stay there, or the message says how deep it can go. At the mortise the part sheet names the depth, the angles of the ends and the length at the bottom: “50 deep, ends 45° and 90°, 77.3 long at the bottom”. For a tenon along its timber it says “max. 67.2 deep, bottom left 45°, right 45°”.

With `shape=round` the tenon gets round edges, as many machines mill it, and the mortise the same shape. With nothing else given both narrow sides are half round; with `radius=10` only the edge is rounded that far. A round tenon always stands square on the other timber, even if you have chosen something else.

`offset_z` moves the tenon out of the middle of its timber towards the top, `offset_y` towards the back, with a minus towards the bottom and the front. Meant are the sides of the timber with the tenon, as for the notch. So the shoulder gets wider on one side than on the other.

A width that you give stays. If the timber has less room, the tenon gets as wide as it can be, and the message says so: “the tenon is 61 wide instead of 70, the wood has no room for more”. If you make the timber higher later, the tenon gets its full width. What you leave open the program works out once, when the joint is made. After that the value stays until you change it.

### Pegs

Button “pegs”. Command `pegs elements`<!-- frato: pattern -->. Select the timbers together. The program puts a wooden peg into every tenon between them, across the mortise. If only one timber is selected, all of its tenons get one.

Example in a new drawing: a post on a sill, with two pegs.

<!-- frato: new -->
```
beam 0;0;0 0;2000;0 140x140 name=Sill
beam -140;1000;140 -140;1000;1140 140x140 name=Post
tenon #2 #1 thickness=40 width=100
pegs #1,#2 2
```

| Value | Meaning |
|---|---|
| `count` | number in each tenon (1) |
| `diameter` | Diameter. Without it 20, and 16 in tenons that have no room for 20. The message says in how many. If you have set another diameter in the settings, that one counts. It does not get smaller, and neither does one that you give. |
| `spacing` | Distance. Without it four diameters, or less if the tenon is narrower. |
| `kind` | `peg` wooden peg (default) or `bore` only the hole |

The hardware list names empty holes across tenons. Use “pegs” to fill them in place with pegs of the same diameter. Holes over 20 mm and rows that partly miss the tenon stay empty. When you change a construction, new tenons of the same kind get the same pegs if all the others are pegged alike. When you remove a tenon, its pegs go with it. Pegs removed by hand stay out.

Around every peg stays as much wood as it is thick. So a peg of 20 needs a tenon at least 60 wide, and two need 100. If there is no room in the middle of the tenon, for example because another peg sits there, it goes aside. If that does not work either, the tenon stays without a peg, and the message names it with the reason. The same goes for a tenon whose wide side lies across the timber with the mortise, because the peg would run along that timber. Then exchange thickness and width in the properties of the tenon, such as thickness 90 and width 40. The timber has to be wide enough for it. Where timbers cross or are lapped, `fasten … kind=peg`<!-- frato: pattern --> sets the pegs.

### Braces

Button “brace”. Command `brace elements leg angle width height`<!-- frato: pattern -->. Select posts and purlins together. In every corner where a post ends under a purlin the program puts a brace with tenons at both ends, on both sides of the post.

The **leg** (700) is measured from the inner corner along the post to the **outer edge** of the brace, that is to its lower edge. At 45° it is just as long along the purlin. The **angle** is the one between brace and purlin.

Example in a new drawing: a purlin 140 × 240 (no. 1) on two posts 140 × 140 (no. 2 and 3) that stand 3000 apart.

<!-- frato: new -->
```
beam -600;-70;2250 x4200 140x240 name=Purlin material=C24
beam -70;-70;0 z2250 140x140 name=Post
copy #2 @3000;0;0
brace #1-3 600
```

Leg, section and the sizes of the tenons come from the settings under “Drawing”. The numbers here are the delivered ones. The material is that of the “New elements” strip if there is one in it. Otherwise it is that of the purlin, then that of the post, and last that of the settings.

The program puts two braces 100 × 100 between the posts. On the outside the purlin goes on for only 530 mm, and there is no room there. The message says so: “2 corners got none: for example beside #2 Post, #1 Purlin ends after 530 mm, it takes 600 mm.”

| Value | Meaning |
|---|---|
| `leg` | from the inner corner along the post to the outer edge (700) |
| `angle` | between brace and purlin (45°) |
| `width`, `height` | section (100 × 100) |
| `sides` | `both` (default) or `inner`: only where there is another post under the purlin on this side |
| `towards` | only in this direction from the post, such as `x` or `-x` |
| `measure` | `edge` (default) or `axis`: the leg then goes to the axis of the brace. |
| `tenon`, `thickness`, `play` | the tenons (55 deep, with `axis` 80 long; 40; 0). With `tenon=0` the ends are only cut to fit, for example to be screwed. |
| `tenon_direction` | `flat` (default): in the direction of the brace, and the mortise is equally deep everywhere. `axis`: likewise, but the floor of the mortise slopes. `square`: straight into post and purlin, and narrower where the timber has no more wood |

Every mortise is 55 deep from one end to the other. That is how deep a tenon of 80 along the timber went at 45° until now. The braces are sawn 896.3 long. On a brace that lies flat the end of the tenon would run to a point. It then gets shorter until 10 mm stay there, and the message says how long it is. If the timber is too thin even for that, the corner stays free, and the message names `axis` and `square` as the way out.

**Straight mortises.** Take the two braces back and put them in with tenons that go square into post and purlin:

```
undo
brace #1-3 600 tenon_direction=square
```

The tenons now stand 27.5 beside the axis; the braces are sawn 914.7 long instead of 896.3.

**Changing tenons that are there.** With `existing=change` all tenons between the named timbers take the values in the line. Everything else stays, and `undo` takes it back in one step:

```
tenon elements=#1-5 existing=change tenon_direction=flat
```

This is also how you change the braces of an older drawing. Add `length=55` there, because the old 80 were measured along the timber and would now be the depth. The message counts the changed tenons. If one cannot take the value, it stays as it is, and the message says why. The same goes if less than 10 mm would stay between two tenons in the same timber after the change.

**Tenons from two sides.** If two braces arrive at one post, their tenons lie opposite each other in the timber. In a post of 140 the usual 55 leave 30 mm between them. If it were less than 10 mm, the program shortens both by the same amount and says how long they are now.

**Other corners.** If you name exactly two timbers, the program puts a brace into every corner between them, also at the foot of a post on the sill.

A brace is an ordinary timber. If the post gets thicker, the ends adapt. With `stretch` it goes along with its post. If the leg is to be another one, delete the brace and put it in anew.

### Step joint

Button “stepjoint”. The end of a slanting timber sits in a notch of the timber it pushes against, such as a strut on the sill.

| Value | Meaning |
|---|---|
| `kind` | `toe` = step at the toe (default), `heel` = step at the heel, `double` = double step |
| `depth` | Depth. Without it a fifth of the height of the notched timber. A rule of thumb, no structural proof. |
| `heel_depth` | for the double step the depth at the heel. Without it a quarter more than `depth`. |
| `gap` | gap at the face that does not carry (0) |
| `full_width` | notch across the whole width of the carrying timber (no) |

Example in a new drawing: a sill 120 × 200 (no. 1) and a strut 100 × 100 (no. 2) that rises from the sill at 45°.

<!-- frato: new -->
```
beam 0;-60;0 4000;-60;0 120x200 name=Sill
beam 1500;-50;100 @1000;0;1000 100x100 name=Strut
stepjoint #2 #1
```

For a step at the heel 30 mm deep you first release the first step joint:

```
release 1
stepjoint #2 #1 kind=heel depth=30
```

The program refuses if timber and strut are parallel, if the angle is under 10° or over 80° or if the notch does not fit into the timber.

### Dovetail

Button “dovetail”. A secondary beam hangs in the main beam by a dovetail.

| Value | Meaning |
|---|---|
| `length` | length into the other beam (30) |
| `width` | width at the tip. Without it 70 % of the beam, rounded down to 10 mm. |
| `height` | height from the top. Without it three quarters, rounded down to 10 mm. |
| `flank` | angle of the flanks (15°) |
| `clearance` | clearance at the flanks and the tip (0) |
| `entry` | the side of the secondary beam that looks to where it is put in from: `top`, `bottom`, `front`, `back` |

Example in a new drawing: a main beam 120 × 240 (no. 1) and a secondary beam 100 × 200 (no. 2) that arrives from the side.

<!-- frato: new -->
<!-- frato: refused=4 -->
```
beam 0;1000;0 4000;1000;0 120x240 name="Main beam"
beam 1800;-1500;0 @0;2500;0 100x200 name="Secondary beam"
dovetail #2 #1
dovetail #2 #1 length=40 flank=12
```

The program refuses the second `dovetail` on the same pair (see above). If you want other values, change the joint with `change`.

The pocket is open to one side of the main beam. The secondary beam is let in there and stands on the foot of the dovetail. On a main beam lying level that is the top. Between rafters or posts, as with a collar tie, it is the front of the collar tie, and at both ends, or it could not be put in. If the other end has a dovetail already, the second one follows it. With `entry=back` it goes in from the other side. If you change the side at one end later, the program turns the other one with it and says so. If the secondary beam lies on its side between two posts, its front faces up or down. Then the program takes one of the two other sides. The field `entry` shows which.

If the timber meets the other at a slant, a wide dovetail no longer fits. The message then gives the width and length that work. The flanks run straight, not tapered.

### Splice

Button “splice”. Two beams in one line are lengthened so that they overlap. Each keeps half of the overlap; the second lies on top.

| Value | Meaning |
|---|---|
| `kind` | `half_lap` = half lap (default), `scarf` = scarf, `hooked` = hooked lap, `hooked_scarf` = hooked scarf |
| `length` | length of the overlap. Without it twice the height. |
| `clearance` | clearance in front of both ends (0) |
| `step` | height of the blunt ends of a scarf and of the hook. Without it a sixth of the height of the beam. |
| `face_clearance` | clearance between the faces that lie on each other (0) |
| `wedge` | room for wedges at the hook, measured along the beams (0). The wedges themselves do not become parts. |

Example in a new drawing: two purlins 120 × 200, each 3000 long, end to end (no. 1 and 2).

<!-- frato: new -->
```
beam 0;3000;0 3000;3000;0 120x200 name=Purlin1
beam 3000;3000;0 6000;3000;0 120x200 name=Purlin2
splice #1 #2
release 1
splice #1 #2 kind=hooked length=600
```

The program refuses beams that do not lie in one line or have different sections, and an overlap longer than one of the beams. A splice carries less than a whole beam and belongs over or near a support. The program does not check that.

### Bridle joint

Button “bridle”. Two beams meet at their ends at an angle, for example at the corner of a frame or at a ridge without a purlin. The first gets an open tenon, the second a slot that is open at the end and at both sides. Both are lengthened or cut back to the far side of the other.

| Value | Meaning |
|---|---|
| `thickness` | thickness of the tenon. Without it a third of the wood that both have in common, with cheeks in whole millimetres: with 80 that is 26 with cheeks of 27. |
| `clearance` | clearance beside the tenon and at the bottom of the slot (0) |

Example in a new drawing: two rafters 80 × 180 that meet at the top (no. 1 and 2).

<!-- frato: new -->
```
beam 0;0;0 3000;0;2000 80x180 name=Rafter1
beam 3000;0;2000 6000;0;0 80x180 name=Rafter2
bridle #1 #2
```

The beams may differ in thickness and lie further to one side; the tenon stands in the middle of the common wood. Their sides have to be parallel. If the timbers had a ridge cut or cuts of their own there, the bridle joint takes their place, and a message says so. The bolt or the wooden nail through the tenon you set with `bolt` or `bore`.

### Lap

Button “lap”. Two crossing beams are notched into each other. `ratio` says which share of the overlap the first one loses (0.5). `clearance` is the clearance at the base and at the sides (0); with `side_clearance` the sides have one of their own.

If a beam ends at the other one, as a T or at a corner, its end stays as you drew it. With `back_cut=0` it ends flush with the outer side of the other one: the program lengthens or shortens it. With `back_cut=20` it stays 20 behind that, and the lap in the other beam stops there. A beam that goes on past the other one stays as long as it is.

Example in a new drawing: a rail and a post, both 120 × 160, that cross in the middle (no. 1 and 2).

<!-- frato: new -->
```
beam 0;5000;0 3000;5000;0 120x160 name=Rail
beam 1500;4500;0 @0;1000;0 120x160 name=Post
lap #1 #2
```

### Birdsmouth and ridge

See the truss. The birdsmouth reaches from the heel to where the seat runs out of the rafter, but at most to the other side of the purlin. So on a shallow roof it is as wide as the purlin and has a second, lower shoulder on the other side. `depth` is the deepest cut allowed. If it gets deeper later, for example because you move a timber, the joint stays and reports the problem.

### Loose tongue

Button “tongue”. Command `tongue panels`<!-- frato: pattern -->. Connects panels that lie side by side in one plane, at most 20 mm apart. Every seam gets a tongue as a timber of its own, and both panels get the groove for it. Choose as many panels as you like; the program finds the seams.

| Value | Meaning |
|---|---|
| `width` | width of the tongue, half in each panel (100) |
| `thickness` | thickness of the tongue (20) |
| `count` | tongues in each seam, 1 (default) or 2 |
| `position` | `middle` = in the middle (default), `top` = at the upper side, `bottom` = at the underside |
| `offset` | distance from this side (0); of two tongues from either side |
| `clearance` | clearance around the tongue (0) |
| `inset` | distance of the tongue from both ends of the seam (0) |
| `material` | material of the tongue (plywood) |

<!-- frato: new -->
```
panel 0;0;0 3000 1250 100
panel 0;1250;0 3000 1250 100
tongue #1,#2 width=80 thickness=27 clearance=1
```

With `position=top` the tongue lies flush in the upper side and becomes a **cover strip**. Of standing panels the top is the side their thickness grows to.

The grooves are notches that hang on the tongue: if it gets another section or is moved, they follow. If you move one panel alone, the tongue stays where it is. Where several panels meet at a corner, the tongue of the longest seam goes through and the others end before it.

Beside the groove at least half of the thickness of the tongue should stay in wood. If it is less, a message says so, also when you make the panels thinner or the tongue thicker later. The program refuses a tongue as thick as the panels. It also refuses a tongue or a rebate that would go through a tongue that is already in the seam. The message names the joint of that one and what helps. Where tongues and rebates come together at a corner, make the tongues first and give them half of the width of the rebate as `inset` from their ends.

### Rebate

Button “rebate”. Command `rebate panels`<!-- frato: pattern -->. Connects panels that lie side by side in one plane, at most 20 mm apart. Both panels grow over the seam and overlap there, each with a part of its thickness. Of two panels the one chosen first lies on top. The program finds the seams itself.

| Value | Meaning |
|---|---|
| `width` | width of the overlap (50) |
| `depth` | thickness of the upper part (half without it) |
| `clearance` | gap in front of both edges (0) |
| `base` | gap between the upper and the lower part (0) |
| `shift` | shift from the old seam, towards the lower panel (0), at most half the width |
| `swap` | `yes` = the panel chosen first lies below |

<!-- frato: new -->
```
panel 0;0;0 3000 1250 100
panel 0;1250;0 3000 1250 100
rebate #1,#2 width=60 clearance=2
```

The panels are larger afterwards by half of the overlap, in the lists as well. The rebate itself is a notch in each panel. If you move a panel later, its notches go with it and those of the other one stay. For other measures take the rebate back with Ctrl+Z and cut it anew.

Where several panels meet at a corner, the rebate of the longest seam goes through. Within its width the other panels meet bluntly.

### Mitre

The button “ridge” cuts not only rafters but every corner of two timbers on a mitre, for example a frame. The cut halves the angle. With `gap` there is clearance between them, each timber gives half of it.

Example in a new drawing: two timbers of a frame, 100 × 120, with a gap of 4 mm.

<!-- frato: new -->
```
beam 0;0;0 900;0;0 100x120 name=Frame
beam 1000;60;0 1000;800;0 100x120 name=Frame
ridge #1 #2 gap=4
```

### Bore

Button “bore”. Command `bore elements start direction diameter depth`<!-- frato: pattern -->. A round hole along a line through the timbers, for example for a peg. Default 16 mm diameter, without a depth through everything. The direction is `x`, `y`, `z`, `-x` and so on, or `x;y;z`.

The bore belongs to the timber it begins in and stays at its place in it. If you saw the timber shorter or make it longer, wider or higher, wood is only added or taken away; the bores do not move. So a row stays together, and a bore through two timbers still meets both. Only where it begins is looked for anew: bored from a side, it goes with this side, from the end, with the end. It stays as deep as you bored it. Laps, birdsmouths and recesses do not shift it.

If there is no wood there any more, it bores nothing, and a message names it. If the wood comes back, the bore is back as well. If the program builds a wall, a floor or a roof anew, the reference says what a bore in a wall plate, joist, rafter or batten goes with (next section). In the other timbers, for example in a stud, the measure along the length counts from the end that was nearer when you bored.

### Reference

Wall plates, joists, rafters and battens are built anew with their wall, floor or roof. The reference says what work on them goes with then:

| Reference | Meaning |
|---|---|
| “free” | The work stays at its place in the house. |
| “timber end” | It stays as far from the outer end as it was. |
| “opening 1”, “girder 2”, “dormer 1”, “joint” | The timber is interrupted there, and the work goes with that place. |

The word stands beside the joint in the properties and can be changed there. On the command line the value is called `tied`: `free`, `start` or `end`. That means the start and the end of this piece; the program finds out what the end belongs to. A new reference moves nothing.

<!-- frato: new -->
```
wall 0;0 6000;0
door 1 2000 width=1000
recess #1 side=top at=1500 length=60 depth=12
change 1 tied=end
door opening=1 position=2300
```

The bottom plate ends at 2000, left of the door. The recess begins at 1500, that is 500 before the door, and belongs to “opening 1” after the fourth line. When the door moves to 2300, the recess begins at 1800. With `tied=free` it would stay at 1500.

Without a value, bores, screws and recesses in the middle of a timber are free; recesses measured with `end` belong to that end. A chamfer and a recess along the whole piece have two values, `tied_start` and `tied_end`. If you later change what is left at the start or at the end of a chamfer, that side belongs to the end of the piece again. A recess that you make as long as the whole piece gets the two values as well. If the opening or the dormer goes, the work stays where it is and is free.

Joints and bores through several timbers, work on other timbers and work on a timber that you turned round by hand have no reference. The row is missing in the properties there. If work reaches beyond the piece at the moment and another reference would cut the wood differently, the program refuses it; change the measures first. A preset does not keep a reference. Cuts and steps at an end always go with that end. For work from older drawings the row is missing in the properties until a reference is set with `change`.

## Fasteners

Button “fastener” (group “Bores and fasteners”). Command `fastener`. A bolt, a screw, a steel dowel, a wooden peg, a threaded rod or only a hole goes through all timbers that lie on a line, and each gets the hole it needs. The program works out length, washers and nut itself and counts everything in the hardware list.

Give a point on the side of the head and either a second point or a direction. An axis such as `y` is always a direction:

<!-- frato: drawing main -->
```
fastener 0;-100;1000 y diameter=16
```

That is a bolt M16 across the king post (timber 4). The program chooses the length 130 mm (100 mm of timber, two washers 56 × 5, nut, one turn of thread). The hardware list (command `hardware`) names it: 1 bolt 16 × 130, 1 nut, 2 washers.

If bolts, screws and plates disturb you in the picture, `smallparts` (group “View”, under “more”: “Show or hide bolts”) hides them. The same command brings them back. It changes nothing in the drawing or the lists.

| Value | Meaning |
|---|---|
| `kind` | `bolt` bolt with nut (default), `screw` timber screw, `dowel` steel dowel, `peg` wooden peg, `rod` threaded rod, `bore` only the hole |
| `diameter` | Diameter. Without it the one from the settings, as delivered bolt 16, screw 8, dowel 12. |
| `length` | Length. Without it one that fits the timbers, for bolts and threaded rods at each place of a row by itself. |
| `count`, `spacing` | Number in a row and distance. Without a distance the program takes five diameters, or twelve for screws without a pilot hole. This does not replace a structural proof. |
| `along` | Direction of the row, for example `z`. Without it along the first timber. |
| `rows`, `row_spacing` | number of rows and distance of the rows |
| `washers` | washers: `both`, `head`, `nut`, `none` |
| `head_depth`, `nut_depth` | depth of the countersink for head and nut |
| `slot_length` | Length of a slotted hole in all, from round end to round end. The fastener sits in its middle. |
| `slot_in` | timbers with the slotted hole: `all` (default), `head` the first one, at the head, `nut` the last one, at the nut, `middle` those between |
| `slot_along` | Direction of the slotted hole. Without it that of the row, that is along the first timber. |
| `plate`, `plate_width`, `plate_depth` | steel plate let into slots of the timbers: thickness, width, depth (see below) |
| `plate_at` | Place of the plate: from the timber face at the head to the middle of the plate. Without it the plate sits in the middle of all timbers that the fastener goes through. |
| `only_selected` | only through the selected timbers (yes or no) |

The diameters that you always use are set once in the settings (Ctrl+,) on the page “Drawing”, or with `usualbolt bolt=12 screw=6`. Threaded rods and bores go by the bolt. What is there already stays. Groups of details, screw plans and carports have diameters of their own.

Without a length the program looks for a usual screw that sits 6 diameters deep in the last timber and does not come out. If there is none, it takes the longest that fits, as long as it still sits 4 diameters deep, and says so in the message. That is only enough against shear, not against being pulled out. With less than that it sets none. Each time it names a usual screw that holds with 6 diameters, if there is one. A length that you give yourself counts; if it leaves too little thread, the message says that too.

A slotted hole leaves the timbers room when they shrink or settle. `fastener … diameter=16 slot_length=60 slot_in=head`<!-- frato: pattern --> makes it 17 wide and 60 long in the first timber, and the others get their round hole. A countersink gets longer with it, so that the washer can move along. Where the thread of a screw holds, the hole stays round, and so do the holes in the steel plate.

A slotted hole that reaches from one side of the timber to the other saws it in two. The program refuses that. If you make the timber narrower later, the joint stays and reports the problem. If a slotted hole only runs out of one edge, or two in a row run into one another, the message says so.

A steel plate needs two diameters from every fastener to every edge. If it is smaller, the program gives the measure that is enough. If a bolt goes past the plate altogether, for example because the post ends beside it, the joint and the check say so.

It is always one single plate for all timbers. What `plate_depth` means depends on how they meet:

- **In one timber**, and where **two timbers in one line meet end to end**, it is the depth from the end of the timber. At such a joint the plate is 300 long with `plate_depth=150`. This also holds if the timbers bend there by up to 10°.
- **Everywhere else**, for example with a post on a sill, at the ridge or at the foot of a truss, `plate_depth` is the length of the whole plate and `plate_width` its width. Without them it gets as small as the bolts allow. It lies along one of the timbers, and each timber gets exactly the slot that this plate needs.

Example in a new drawing: a post on a sill, one bolt in each timber.

<!-- frato: new -->
```
beam -1000;0;0 1000;0;0 120x200
beam 50;10;200 50;10;1500 100x100 up=-1;0;0
fastener 0;-200;110 y along=z diameter=12 count=2 spacing=190 plate=8
hardware plates.csv
```

The plate is 240 × 50 × 8 and sits 115 deep in the sill and 125 deep in the post. The bolt in the sill is 150 long, the one in the post 130.

In a drawing from alpha 0.4.0 or earlier a plate keeps its shape until you change the joint. Sizes that you gave then are converted so that the plate stays as large as it was.

Screws up to 6 mm in diameter are not pre-drilled. Thicker ones get a hole for the shank and a narrower one for the thread. Bolts and threaded rods get a hole 1 mm wider than they are, dowels a hole of their size. With `hole` and `thread_hole` you set the holes yourself; 0 means no hole.

<!-- frato: drawing main -->
```
screw -1000;0;100 y diameter=8 length=120 count=3 spacing=60
```

Those are three timber screws 8 × 120 at a distance of 60.

The program takes the line literally: it goes through every timber the line meets. So a dowel that you put along the grain through the king post also goes through the tie beam below. From three timbers on, the message names them all. If it goes through more than five, or if there is more air than wood between, it says that too. Then also give the point where it is to end with `end`.

A fastener looks for its timbers when you set it. If a timber or a tenon comes later, it does not get a hole by itself. `clash` reports it and names the line that gives the timber its hole, or says that one of the two has to move. It also names a timber that a steel plate runs through. An example in a new drawing: a beam with a bolt, then a second beam beside it.

<!-- frato: new -->
```
beam 0;0;0 2600;0;0 120x200
fastener 700;-30;100 y diameter=12
beam 0;120;0 2600;120;0 60x200
clash
change 1 kind=bolt
clash
bore 1 300;-30;100 y 14
change 2 add=2
```

The last two lines show it with a bore: at first it goes through the first beam only, then, with `add` and the number of the second, through both.

**A row through many timbers**, such as a bore for a cable through all studs of a wall, belongs to all of them together. If you delete one, or the wall does not need it any more after a change, the row stays in the others, on the same line. The program does not bore new studs on the line by itself: a note names them with the line that takes them in, and `clash` reminds you. If you chose the timbers of the row yourself, the note is all there is. The row also stays at its height when the wall gets higher; if it has to go along with its timbers after all, a note says by how many millimetres. A joint goes altogether only when what is left makes no sense any more, such as a bolt with a single timber, or a screw whose head or tip was in the timber that goes: the program does not set it deeper by itself. Then the note says which timbers lose their bores and cuts.

### At every crossing

Button “fasten”. Command `fasten elements kind diameter length`<!-- frato: pattern -->. Select rafters and purlins together. At every place where two of the selected timbers cross, the program sets a fastener, from above through both. It works out the length for each place.

Example in a new drawing: two purlins 140 × 240, one of them on a post, and four rafters 80 × 200 on top.

<!-- frato: new -->
```
beam 0;0;2250 x4200 140x240 name=Purlin
copy #1 @0;3000;0
beam 530;0;0 z2250 140x140 name=Post
beam 140;-500;2490 y4140 80x200 name=Rafter
divide #4 0;0;0 1500;0;0 3 last=yes
fasten #1-7 bolt 12
```

The message: “7 bolts were set: M12 × 480 mm. 1 crossing got none: there is no room for the nut, #3 Post is there.” The second rafter lies exactly above the post. Timber screws need no nut. The same command with another kind fills what was left free and leaves the bolts alone:

```
fasten #1-7 screw 8
hardware hardware.csv
```

Change the length of bolts 1 to 3 and 7 together. All joints must be of the same kind. If one fails, none changes.

```
change 1-3;7 length=500
```

| Value | Meaning |
|---|---|
| `kind`, `diameter`, `length` | as for the bolt; without them bolts of a length that fits, as delivered M16 |
| `direction` | `square` to the lower timber (default) or `plumb` |
| `washers` | as for the bolt |
| `head_depth`, `nut_depth` | Depth of the countersink. On a sloping rafter the head does not lie flat; the message then gives the depth that makes a seat for it. |

A **crossing** is where both timbers go on. Where one ends at the other, like a post under the purlin, the command sets nothing; a joint belongs there. On the ridge purlin each rafter gets its own screw, in the middle of its seat and not in the joint between the two. If there is less wood beside the middle of the hole than its diameter, as with steep rafters on a narrow ridge purlin, the command sets none there and names the rafters. A wider purlin or a plate at the ridge helps then. If a post stands between two ties, one bolt goes through all three.

**When the roof changes.** If the roof gets longer, or the rafters stand at another spacing afterwards, screws, bolts and bores go along with their crossing. If rafters are added and all crossings on the purlin were fastened alike before, the program sets the same screws there, and a note counts them. That also goes for a purlin or a girder that you drew yourself. If you deleted one, if they differ, or if the other crossings have two instead of one, it sets nothing: the note then names the free crossings with the line that fastens them. Floors, walls, stairs and carports work the same way.

**What stays behind.** Timbers that you drew yourself, such as ties at the rafters, do not go along with the roof. A note counts them, and the button “Show” chooses them. If there is air afterwards between timbers that a bolt held tight before, the notes say that too, and `clash` names it until it fits again.

**Too close to the edge.** `clash` names holes and countersinks that come out of the side of the timber, and those with less wood beside them than the hole is wide. A screw or bolt closer to the edge than three times its diameter is a hint. If at least four crossings on one timber have the same fastener and others have none, that is listed too, with the line that makes up for it. Timbers that have no wood for one at the crossing get a warning of their own. This includes rafters on a wall plate. If a new rafter lacks the birdsmouth that its neighbours have, cut it before setting the screw.

**Double plate.** The screw tip may run into a second timber that touches the first along the screw. This only changes the warning about a protruding tip, not how much thread holds.

**Copying and dividing.** A rafter takes along not only its birdsmouths but also its bolts, if the purlin lies under the copy in the same way.

**Hardware list.** Button “hardware” (tab “Evaluate”, group “Lists”), command `hardware file.csv`<!-- frato: pattern -->. It counts bolts, screws, wooden pegs, dowels, threaded rods, nuts, washers, steel plates, joist hangers and angle brackets by size. For what is made of sheet steel the weight stands beside it, holes not taken off. Bolts, rods and nuts stand in it as `M12`, with their washers. Bores do not count as hardware. Bought parts are listed with their name, size and element number unless already covered by the window list.

## Joist hangers and angle brackets

Both are folded from sheet steel and sit on the outside of the timber. They belong to two timbers and go along when you move, turn, lengthen, split or copy these or change their section. They stand in the hardware list with their sizes and weight, can be seen in the view and go into IFC and STEP.

**The program does not say how much a joist hanger or a bracket carries.** That stands in the papers of its maker. The number of nails comes from there too. The sizes here are defaults for drawing and no product.

### Joist hanger

Button “hanger”. First the timber that hangs, then the one that carries. The one that carries may also be a panel or a wall face.

| Value | Meaning |
|---|---|
| `width` | width inside. Without it that of the timber |
| `height` | height of the cheeks. Without it three quarters of the timber, in whole 10 mm, at least 90, but never more than the timber. From 30 to the height of the timber is allowed |
| `depth` | depth of the bottom (80), 30 to 200 |
| `flange` | width of a flange (40, less for flanges turned in on narrow timbers), 10 to 200 |
| `sheet` | thickness of the sheet (2), 0.5 to 6 |
| `flanges` | `outside` = flanges turned out (default), `inside` = turned in, behind the end of the timber, where there is no room beside it |
| `let_in` | with `yes` the bottom is let into the underside. Otherwise a hanger cuts nothing |
| `nails_host`, `nails_guest` | nails in the timber that carries and in the one that hangs. Without them the list says “nails as the maker says” |

Example in a new drawing: a header (no. 1) and a tail joist (no. 2) that ends at its side.

<!-- frato: new -->
```
beam 0;1000;0 4000;1000;0 120x240 name=Header
beam 1800;-1500;0 @0;2500;0 80x240 name="Tail joist"
hanger #2 #1
change 1 nails_host=12 nails_guest=6
```

The hanger is 80 wide inside and 180 high. For many places at once you select all timbers and call the command without a pair. If a timber arrives at a slant, the hanger is bent to it up to 45°, and the angle stands in the list. In height the timber has to meet the face square, or the program refuses.

**Flanges that are turned in** stand between the end of the timber and the one that carries, and need the thickness of the sheet there. The timber is not made shorter for it: saw it shorter by the thickness of the sheet (2 mm by default), or pull its end back yourself. It is the same in a floor, where a message counts these ends.

If you turn a timber that hangs onto its side, the hanger turns with it. If its bottom then no longer points down, it does not carry. The program says so with the change and in the check. Then delete it and put in a new one.

In a floor with `joint=hanger` the program puts in the hangers itself, see [Floors](decken.md).

### Angle bracket

Button “bracket”. First the timber that is held, then the other one. The bracket sits in the corner where two faces of them meet at a right angle.

| Value | Meaning |
|---|---|
| `side` | the side of the held timber: `top`, `bottom`, `front`, `back`, `start` or `end`. Without it the one at which both legs have the most wood |
| `leg_guest`, `leg_host` | legs on the held timber and on the other one (90 and 90) |
| `width` | width (65) |
| `sheet` | thickness of the sheet (2.5) |
| `count`, `spacing` | number along the corner (1) and distance of the middles. Without a distance they are spread evenly |
| `offset` | moved along the corner (0) |
| `both` | with `yes` on the opposite side too |
| `nails` | nails in each bracket |

In the same drawing a post (no. 4) on a sill (no. 3), with a bracket on each side. Then the hanger gets a price, and both stand in the list:

```
beam 6000;0;0 9000;0;0 100x100 name=Sill
beam 7000;0;100 @0;0;2000 100x100 name=Post
bracket #4 #3 both=yes
materialrow "Joist hanger 80 x 180" density=7850 price=4 unit=piece
hardware hardware.csv
```

For the price the program looks in the [list of materials](materialien.md) for a row that is called like the part with its sizes, and else for one that is only called “Joist hanger” or “Angle bracket”. The price has to be per piece.

**What no longer fits** stands at the joint and in the check: the timber ends before the face, it is wider than the hanger, the faces no longer stand at a right angle, or less than three quarters of a flange or a leg lie on wood. If brackets stand on both sides and one side loses its timber, for example because the sill is split, the other bracket stays. A message names the one that is missing. `clash` also names another timber that stands in the steel.

## Changing and releasing joints

Select exactly one timber. Under “Joints” the properties show every joint of the timber with number, kind, the values, the switch “Active” and a button “Delete” (also Del).

- To **change a value**, write it into the field and confirm. The command `change` does the same. Typed alone, it asks for the joint and then for its values. The Tab key goes to the next value; Enter on the empty field finishes. In one line the number of the joint comes first and then what changes:

  <!-- frato: drawing main -->
  ```
  change 6 thickness=50 length=70
  ```

- To **switch a joint off**, take the tick from “Active”, or `change 6 active=no`<!-- frato: pattern -->. The values stay. The timber is then as if the joint did not exist.
- To **release** a joint: “Delete” or `release 6`<!-- frato: pattern -->. The beams stay, only without the cuts.
- Release **several** at once: `release 97-104;110`<!-- frato: pattern --> takes away joints 97 to 104 and 110. `release Roof 1 kind=screw`<!-- frato: pattern --> releases all timber screws between the timbers of roof 1, and `bolt`, `rod` and `dowel` work the same way. It is one step for “Undo”, and the answer says how many there were.

If a joint has a problem, it stands in words below it, for example “the cut is 86.7 mm deep, the limit is 60.0 mm”. When the timbers that the joint needs change, the program works it out anew.

## Presets

If you often use the same measures for tenons or rafter sections, keep the values under a name. A preset belongs to the drawing and can be for these commands: beam, panel, end cut, tenon, step joint, dovetail, splice, bridle joint, lap, birdsmouth, notch, bore, brace, joist hanger, angle bracket, bolt, wall, opening in the wall, framing, roof, timbers of the roof, window and how it is fitted.

1. Button “preset” (tab “Connect”). The command line asks what for (“What it is for”), for the name and then for the values of this command. What you leave open stays open in the preset. It also works in one line:

   ```
   preset tenon "Tenon 60" thickness=60 length=60
   ```

2. Later you give `preset="Name"` with the command. What you say yourself comes first, then the preset, then `like`, then the default.

The king post has a tenon already (joint 6). Release it first, then the preset makes a new one:

```
release 6
tenon #4 #1 preset="Tenon 60"
presetsout presets.json
forget tenon "Tenon 60"
presetsin presets.json
```

**What counts where:** a preset counts in the drawing in which you kept it, and goes to your colleague with it. You bring it into another drawing with a file: `presetsout` writes all presets, `presetsin` reads them there. One of the same name is replaced, and a message names it. If you always need the same presets, keep them in the drawing that you have set as the template for new drawings. [Lists of your own](listen.md), however, count for all drawings on your computer. A [row of materials](materialien.md) counts in its drawing until you keep it for all with `keepmaterial`.

A preset is a set of values and not a link. What was made with it keeps its values, even if you change or delete the preset. “forget” deletes a preset. A preset of the same name replaces the old one, and a message says so.
