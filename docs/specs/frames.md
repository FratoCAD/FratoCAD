# Free-standing frames

Carports, halls and pergolas: posts, purlins and rafters without walls. This says, in our own words, what the commands
for them do. The rules are common trade practice (a brace is given by its leg and its angle; a bolt sits where two timbers
cross); no product was looked at for them. No size here is a proof of strength.

## 1. Braces (`joint.brace`)

A brace (Kopfband) is a short timber across the inner corner where one timber ends at another.

**Which corners.** All pairs of the chosen timbers whose boxes are within 5 mm are looked at. A corner is there if the end
of one stands against a side of the other (within 5 mm, or inside of it; the finished end counts, so a post that `joint.trim` fitted to its purlin ends there, wherever it was drawn), and the other goes on beside it: two corners at a post under
a purlin, one where the purlin ends with the post. The side faces of both must be parallel to the plane that their axes
span. Of more than two timbers only the heads are meant: the post is upright (within 15 degrees), what lies on it rises by
45 degrees at most, and the corner is below it. So the sills and rafters in a selection do no harm. **Two timbers that are
chosen alone are braced wherever they meet.** `sides=inner` keeps to corners with another post on that side of the
same purlin, `towards` to those that open in a direction (within 45 degrees).

**Measures.** The post is the steeper of the two timbers (of two equally steep ones, the one that ends there).

- `leg` (700) goes from the inner corner along the side of the post to the **outer edge** of the brace, the lower one of
  a Kopfband. That is what a carpenter marks on the post. With `measure=axis` it goes to the axis, which is how drawings often give
  it.
- `angle` (45 degrees, 10 to 80) lies between the brace and the purlin. With the opening *o* of the corner and
  `leg` *a*, the leg on the purlin is *a* sin(180 - *o* - `angle`) / sin(`angle`): at a square corner *a* / tan(`angle`).
- The section (100 x 100) is width across the plane of the frame and height in it. The brace lies in the middle of the
  width that post and purlin have in common.

**On wood.** Both ends of the brace have to lie on the post and the purlin with their whole face, as these are made with all their cuts.
What stands out beside a narrower timber does not count. A tenon that goes on along the brace must not come out at the end of the
post or the purlin either: `t` long and `b` wide, the outer corner of its nose lies `t` cos(`angle`) + `b` / 2 sin(`angle`)
from where the axis of the brace meets the purlin, at 45 degrees with 80 and 70 that is 10.6 more than the leg. If there is no room, the refusal names the longest leg that fits, in steps
of 5 mm.

**Left out, and told:** a corner where the post or the purlin ends before the outer edge of the brace (with what is there and
what it takes), one where the legs are too short for the section, one that has a brace already (a timber joined to both that
lies in it). If nothing can be made the command is refused with these reasons.

**Joints.** A tenon at both ends as `joint.tenon` makes it: along the axis of the brace, 55 deep (with `axis` 80 long, see [tenon-end.md](tenon-end.md), section 11), 40 thick, 70 % of the
height wide. `tenon=0` only cuts the ends to fit (`joint.trim`). Tenons in one timber keep 10 mm of wood between them. If
they would not, all that are too near to each other get the longest equal length in steps of 5 mm that leaves it, also those of an
older brace, and a note says so. In a post of 140 with braces of 100 x 100 and tenons of 80 from both sides that is
140 / 2 - 5 = 65, and with tenons along the brace (`axis`) (140 / 2 - 5) sqrt 2 - 35 = 56.9, so 55. No tenon gets shorter than 30, nor so short that a slanted one has no wood
left on one side; if that is not enough, the note says so and what helps.

**Tenons square to the post** (`tenon_direction=square`, also for `joint.tenon`). The tenon then stands square on its shoulder
and the mortise is cut straight down, as most machines and many carpenters make it; BTLx has only this one. The fibres run
through it aslant, and it takes more wood. With the angle *a* between brace and host, the section *h* high and the tenon *l* long:

- The brace stands on *h* / sin *a* of the host. Over *l* its wood goes *l* / tan *a* sideways. What is left has wood over the whole
  length, *h* / sin *a* - *l* / tan *a*, and the tenon stands in the middle of it, *l* / (2 tan *a*) beside the axis.
- The width is 70 % of *h*, but no more than that rest, in whole 10 mm. One that is given stays as given. If the rest is less, the tenon is built
  as wide as the rest in whole mm and the joint says so ("60 instead of 90", "60 instead of 60.4", nothing below 0.1 mm); with more wood or in the other direction it has its own width again.
  The same holds for a tenon along the guest and the height of the guest. A width that was left open is worked out once, when the joint is made.
- `offset_y` and `offset_z` go along the shoulder.
- For 100 x 100 at 45 degrees and 80: 141.42 - 80 = 61.42, so 60 wide, 40 beside the axis, and the blank gets (70 + 80) / sqrt 2
  = 106.07 longer than the axis, instead of 80. The tenon is 40 x 60 x 80 = 192 000 mm³, the mortise as big.
- From both sides of a post of 140 each may be 140 / 2 - 5 = 65 long.
- Where the shoulder is square to the guest anyway both ways are the same. A guest that leans towards both of its sides cannot
  have one.

**Tenons with a level mortise** (`tenon_direction=flat`, usual, also for `joint.tenon`) run along the brace and end parallel to the post, see
[tenon-end.md](tenon-end.md). They stay 70 % of the height wide, never go further along the post or the purlin than the shoulder, and may be as
long as square ones from both sides of a post. For 100 x 100 at 45 degrees and 80 the blank gets 35 + 80 / sqrt 2 = 91.57 longer at each end.

**A brace is a loose timber and no construction** (`constructions.md`). It was weighed up:

- A recipe makes its parts from its own values. The place of a brace follows from two timbers that are not its own and that
  anybody may move, turn or cut. Recipes can follow each other (walls follow roofs), but not a plain part, so this would
  be a new kind of link, for a part with two joints.
- What is needed when something changes is there already: the joints work out both ends anew when a post gets thicker or a
  purlin higher, and `modify.stretch` takes braces along with their post and changes them by the rules of a frame.
- When a wall, roof or floor changes and the rail or the post belongs to it, the brace goes along with its corner, by
  as much as the sides of both went (`Model::keep_legs`). So with another pitch it moves up with the purlin and keeps leg and
  length, as a post that is joined to the purlin gets longer; a note names it. This holds for a loose timber with exactly
  two end joints, one at the post and one at the rail that the post is joined to, whose foot is nearer to that corner than to the far end of the post.
  A strut from the foot of the post keeps its foot. If the corner opens to another angle, the brace stays and the joints work out its ends.
  Bolts, pegs and bores go with the place where their timbers are joined (`Model::settle_fasteners`).
- Braces that were drawn by hand or came from a file would be something else than those made here, though nobody can see
  a difference.
- The price: with another leg a brace is deleted and made again. That is one line, and the corner is found again.

## 2. Fasteners at every crossing (`fastener.crossings`)

One bolt, screw, threaded rod, dowel or bore for every place where some of the chosen timbers lie across each other. What is
made is an ordinary fastener ([fasteners.md](fasteners.md)), so changing, copying and the lists need nothing new.

**What a crossing is.** Two timbers whose boxes are within 5 mm, whose axes make an angle of at least 15 degrees, and whose
axes cross, seen along the fastener, inside the drawn length of both. So a post under a purlin, a brace or a rafter at
another rafter at the ridge is none: those end at each other and have joints. Panels are left out. Timbers that cross on one line (within 1 mm), such as a post between
two ties, get one fastener through all of them.

**Where it goes.** Through the axis of the lower timber, below the axis of the upper one, from above. `direction=square` (default) is
square to that side of the lower timber on which the other one lies; `plumb` is plumb. Timbers beside each other have no
plumb way through them; there it is always square. A round lower timber has no side; there it is square to both axes. A level fastener has its head
towards +X or +Y.

**Beside a cut.** A timber can end on the other one: a rafter at the plumb cut over the ridge purlin, or one that is cut off flush. There the
fastener goes in the middle of what that timber has on the other one, measured on its axis, so each rafter has its own screw into the ridge purlin. Under equal pitches that is a quarter of
the width of the purlin beside the joint, 35 mm on 140. The place where the axes cross would be the joint itself: a screw there has
half of its thread in the gap, splits both ends and holds neither rafter against lifting, and rounding decided through which timbers it went. Only cuts along the fastener
count (`joint.ridge`, `joint.plane_cut`), not a timber that is drawn no longer than that. If one lies on the other and a cut ends it there, it counts, also if its axis is drawn a little
short: the axis of a steep rafter can pass beside the ridge purlin. A cut along the other timber, such as a purlin ripped to a smaller width, makes the seat smaller even if neither timber is cut off at the end.

From the middle of the hole to each edge of the seat there has to be at least the diameter, so a screw of 8 needs a seat 16 wide. With less the timber has no wood
there: nothing is set, and it is told, such as the steep rafters of a roof with 30° and 45°, which end at the edge of the purlin. This is only the limit up to which the
program sets a fastener, not the edge distance of the standard; `model.check` still gives its hint about that ([checks.md](checks.md)). For a slanting fastener it is measured at the crossing, square to it.

An existing bolt follows the middle even if the bearing becomes too narrow to set it anew. The command then names the bolt,
the timber and the wood left beside the hole. When either timber moves or changes section the old middle decides, also for
a bolt set by hand or read from a file. When only a cut changes, the bolt must be known to have been set automatically
([fasteners.md](fasteners.md)). Both rules use the same new middle, not two successive shifts.

**Length, holes, washers** are those of `fastener.create`, from the timbers at each place. The head on a slanted rafter does not lie
flat, which a note says once for all with the depth of the countersink that helps.

**Left out, and told:** a crossing with a fastener through all of its timbers already; one where another timber lies in the way of
the head or the nut with their washers, such as a post or a brace below the purlin; one that a length given by hand does not
get through. The box of that timber counts, with its tenons. Screws need no room below, so the same command with `kind=screw` fills
what bolts left free. If nothing can be set, the command is refused with these reasons.

At most 1000 places at once. Except for the seat beside a cut, distances to ends and edges are not checked here.

**Copies.** A fastener between a copied timber and one that was not copied is made at the copy too, where a partner lies there in
the same way (`modify.copy`, `modify.divide`, `modify.mirror`; the rule is that of all joints). Whether a nut has room there is not looked
at again, so bolts are best set last.
