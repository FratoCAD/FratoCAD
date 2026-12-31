# Plans in the window

A plan that is kept in the drawing opens in the place of the model. This page says how the window shows it and what the
hand does on it. What a plan is and which commands change it belongs to the session; what the window sees of it is
`DrawingView`, `DrawingState` and `DrawnSheet` in `frato-command`.

The behaviour is our own. It follows what every drawing board and every Windows program does: tabs, choosing by a
click, pulling, Del, Esc, undo.

## Rules

- The window shows and asks. It works out no measure and no place, and what is to stay is a command (`drawing.move`,
  `drawing.hide`, `drawing.show`, `drawing.reset`). A picture that looks moved before the new one is there is only a
  look and goes away if the command is refused.
- Nobody changes the model without seeing it. A typed command that shows or changes the model or its parts goes to the
  model first. A key for one does nothing on a plan, as it would run on parts that are chosen where nobody sees them; the
  status line says that it belongs to the model. The key for "show all" shows the whole paper.
- If something is chosen on the plan, the commands of the model that move, delete, hide and show neither run nor leave
  the plan. One line names the word for the plan, such as `implanschieben`.
- What the window remembers of a plan, such as the zoom, belongs to that plan of that drawing. It is forgotten with the
  plan and when another drawing is there, whoever opened it.
- Nothing waits for a picture. While a new one is worked out the old one stays, can be used, and a quiet word stands in
  the corner.
- Which plan is open belongs to the window: it is not saved and not undone. A plan that is gone closes its tab.

## Tabs

The row below the model holds the model, the plans in their order and the saved views. It is there as soon as there is a
plan, whatever the settings say about the views, also in a low window. Tabs without room are counted at its end, never the one that is
open. `+` begins `drawing.new`, a right click on a plan renames, copies, prints and deletes it. The same plans stand in
the list "Views", and `openplan` (`planöffnen`) and `model` (`modell`) go there by typing.
`drawing.new`, `drawing.ground_plan`, `drawing.keep` and `drawing.copy` answer with the new plan, and it opens at once.

## On the paper

- The sheet is white in both shades, as it is printed. Lines have the width of their pen, at least one pixel. Lines of
  a hatch that would run into each other are drawn paler instead of thicker.
- The wheel zooms at the pointer, the middle and the right button push the sheet, and the key for "show all" shows the
  whole paper.
- What the pointer is over gets a frame. A thing counts within 4 points of its lines, the smallest first; without a
  line near, the thing around the place counts.
- One click takes the innermost thing, one more at the same place what it belongs to: value, chain, view. Ctrl adds and
  takes away. A frame from left to right takes what is wholly inside, from right to left also what it touches. Esc lets
  go.
- Pulling moves what is chosen, or the thing under the pointer. On the parts of a view, where nothing else can be moved, that is the view, chosen or not. Among
  its dimensions and with Ctrl it draws a frame. A thing with a `direction` goes only along it, and of
  several each follows its own; what lies within another chosen thing goes along with that. Less than 5 points beside
  the way stay level, Shift keeps to one direction, and edges and middles catch at those of like things, which a thin
  line shows. Alt switches all of that off. Arrow keys move by 1 mm on the paper, with Shift by 10 mm. One pull is one
  step of undo, and so is one press of an arrow key, however long. If nothing chosen can go that way, a line says so.
- Del hides, and what is hidden is no longer chosen. It stands in the properties of the plan with the name of its view
  and comes back from there, one by one or all at once. What belongs to a hidden view is not listed besides it.
- What was moved by hand, also a view, is sent back to its own place in the properties.
- A double click on a part goes to it in the model. On a value or a chain it is two clicks.
- Notes and refusals stand in one line above the paper with their number and fold out by a click. The session gives
  them by weight, and the first one is shown. The line has its room whether there are any or not, so that the paper
  does not move when they come and go. They are not repeated in the corner of the window.

## Views and their tools

The row above the paper has the tools at its right end: `+ View`, Section, Detail, Piece and Arrange anew. In a narrow window only `+ View` is left, and
its menu has all of them. The menu also offers the saved views of the model by name, ten at most, and while parts are selected in the
model a switch by which the new view shows only those. Each ends in one command, `drawing.view_add`, `drawing.view_edit` or `drawing.arrange`.

- **Section:** a line in a view, pulled or with two clicks, and then a click on the side that the section is to show. The line is level or
  plumb, with Alt it slants. **Detail** and **Piece:** a rectangle, pulled or with two clicks. All of them can begin and end anywhere in the field of a view, which is
  its parts, its dimensions and 15 mm around. The points catch at the parts like all points on a plan, but only close to an edge. A rectangle that caught at the outermost edge
  goes 1 mm past it, or the parts there would lose their edge. If a click cannot be used, a line beside it says why.
  The line at the bottom says what the next click does. Esc puts the tool away, and so does another click on it.
- A view that is new on the sheet is chosen, so that it can be pulled where it is wanted at once.
- **Handles:** a chosen view has eight. Pulling one shows only a piece of the view, or more of it again. An isometric view has none.
  A handle takes hold only in the outer quarter of the view on its side, so that the middle always moves it, however narrow it is.
- **In line:** the views that go along are shown moving along. Pulled along the line a view just goes. Across it the view holds for the first
  28 points, then it comes loose and goes alone (`in_line=no`).
- **Properties:** for a view its name, scale, dimensions, layers, hidden edges, numbers and hatching, how many parts it leaves out, whether a piece is shown, and the tie to the
  other views. For parts chosen on the plan or in the model: leave them out in this view, or show only them. With nothing chosen the views of the plan are listed with
  their scales and how many parts each leaves out.
- **Del on a view hides it** as it hides anything else. "Take off the plan" in the properties is `drawing.view_delete`. Neither asks; undo brings the view back.
- `view.save` keeps from where one looks along with the scene, which is what `drawing.view_add view=saved` needs. A view saved before that is refused with the way out.

## Commands typed while a plan is open

A command of the plans that has a parameter `drawing` or `things` is told the open plan and what is chosen on it, unless
the line says otherwise: a line that names plans gets no other, and what is chosen is only told for the open plan and
never beside `all` or `lost`. `drawing.edit` sets up the whole plan: it is only told what is chosen if it is about
`fasteners` and some of them are chosen. The window itself never says `all`. Nobody is ever asked for a key. If a command needs
things and none is chosen, it says so before it asks for anything else.

`drawing.new` takes the parts that are chosen in the model, or the whole drawing. As the choice cannot be seen from a
plan, a note says of how many parts the plan is.

## Points

`drawing/points.rs` finds the nearest end, crossing, middle or foot on the edges of the parts within 8 points and says
where it is on the paper, in which view, and where in the model. It knows nothing of drawing or moving, so that
measuring on a plan can use it. The depth is not known: the point lies on the plane of the view through the origin, and
the status line leaves out the axis across the view.

## Speed

The lines of a sheet become triangles once for a zoom. Pushing the sheet moves the finished triangles, so its cost
hardly grows with the plan. While the wheel turns, those of a large plan are stretched, and get their right widths when it
rests. A change makes them anew, and only for what is in sight and half a window around.
Texts too small to read are grey bars. While nothing happens no frame is drawn.

Measured in the program with the plan of the example house (2351 parts) on a laptop with built-in graphics: 60 frames a
second while the sheet is pushed, which is what the screen shows, and 76 without waiting for it. The first picture of a
saved plan is there 1.1 to 1.8 s after it is opened; nearly all of that is the session working it out beside the window.

## Limits

Moving something right after the model was changed waits until the plan is drawn again, because the command needs the new
sheet.
