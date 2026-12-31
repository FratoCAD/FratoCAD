# Keys and mouse

The keys follow what many carpenters are used to from their CAD program: digits and letters are commands. 5 moves, 6 copies, L and once more L draws a beam. You still type words as always.

## Letters and words

- As long as no command is running and the command line is empty, every key is a key. If several commands begin with it, a list opens above the command line, for example with L or V. Press the next key, click a row or use the arrow keys and Enter. Esc closes the list, Backspace goes back one key.
- If you type a word, the program notices after one or two letters. The word is then in the command line, and what the first letters had begun is gone. That is how `dormer` gets through, although D is a key.
- If a letter could also be the beginning of a word and its command would change something at once, the command is in the list and waits for Enter. This is so with D when timbers are selected.
- With Space or a click in the command line you type only words, until Enter or Esc.
- A held key acts once. Ctrl+Z, Ctrl+Y and moving the section view repeat, as do steps and turns with Alt+Shift and an arrow key.
- If a command asks for a value, digits and letters belong to this value. Shortcuts with Ctrl or Alt and F1 to F12 still work, but Ctrl+A selects the text instead of the timbers. Ctrl+Z and Ctrl+Y also act on the text.

After V the list shows the joints. V S takes the usual sizes, V Alt+S asks for all of them. Ctrl+A selects everything. If something is already selected, Ctrl+A opens a list: M adds what is of the same material, L what has the same length and so on, Enter selects everything.

## Changing keys

The command `keys` (key ?) opens the page with all commands in the settings. The gear wheel in the title bar leads there, too, by “General” and then “Keys”.

1. Look for the command. Its keys are on the right.
2. Click a key to replace it, or “+” for another one.
3. Press the new key, or several one after the other. The program says which command has it so far.
4. Enter takes it. The other command then no longer has it. Esc leaves everything as it was.

“reset” gives one command its keys back, “Reset this page …” at the bottom all of them; there the program asks first. At the bottom of the page a command with its values can also get a key, the wall with a height of 2700 for example. There you write the same line as in the command line. If the command does not understand the values later, the key says so and does nothing.

At the top of the page you choose the key set. “Carpenter” is the usual one. With “Command line” every letter goes to the command line, as up to version 0.2. Below it you write your keys to a file and fetch them again on another computer.

Not available are Enter, Tab, Space, Backspace, Esc and the arrow keys alone, Ctrl+C, X and V, and everything with AltGr. You write with them, or Windows needs them. Outside text fields Ctrl+C and Ctrl+V act on parts, see [wiederverwenden.md](wiederverwenden.md).

## Key set “Carpenter”

<!-- tasten: zimmerer -->

### Digits and letters

| Key | Effect | Command |
|---|---|---|
| 1 A | Attributes | `attributes` |
| 1 Q | Change section | `resize` |
| 1 L | Length | `length` |
| 1 V | Change joint | `change` |
| 4 | Rotate | `rotate` |
| 5 | Move | `move` |
| 6 | Copy | `copy` |
| 7 | Stretch | `stretch` |
| 8 | Beam, like the selected one | `beam` |
| 9 | Select, Last selection | `select` |
| 0 L | Construction line | `aidline` |
| 0 P | Construction point | `aidpoint` |
| 0 R | Construction rectangle | `aidrect` |
| 0 G | Building grid | `buildinggrid` |
| 0 C | Clear construction aids | `clearaids` |
| K | Construction point | `aidpoint` |
| A L | Construction line | `aidline` |
| A B | Bore | `bore` |
| A T | Bolt, screw, dowel | `fastener` |
| L L | Beam | `beam` |
| L S | Beam | `beam` |
| L R | Round timber | `round` |
| L P | Panel | `panel` |
| L D | Beam, like the selected one | `beam` |
| I W | Draw wall | `wall` |
| I C | Make floor | `floor` |
| I R | Make roof | `roof` |
| I O | Opening in the wall | `opening` |
| C W | Notch, with the selected ones | `notch` |
| C X | Cut off, square to X | `cutoff` |
| C Y | Cut off, square to Y | `cutoff` |
| C Z | Cut off, square to Z | `cutoff` |
| V S | Step joint, At the toe | `stepjoint` |
| V F | Step joint, At the heel | `stepjoint` |
| V D | Step joint, Double | `stepjoint` |
| V K | Half lap | `lap` |
| V T | Half lap | `lap` |
| V E | Half lap | `lap` |
| V B | Birdsmouth | `birdsmouth` |
| V C | Splice | `splice` |
| V Alt+S | Step joint, At the toe … | `stepjoint` |
| V Alt+F | Step joint, At the heel … | `stepjoint` |
| V Alt+D | Step joint, Double … | `stepjoint` |
| V Alt+K | Half lap … | `lap` |
| V Alt+T | Half lap … | `lap` |
| V Alt+E | Half lap … | `lap` |
| D | Merge | `weld` |
| O | Measure | `measure` |
| U | Read cadwork file | `cadwork` |
| J | Show everything | `reveal` |
| Shift+O | Tip | `tip` |
| Shift+A | As shown before | `previous` |
| Shift+J | Joined parts as one | `joinmode` |

### Signs and single keys

| Key | Effect | Command |
|---|---|---|
| / | Show only these | `isolate` |
| * | Hide | `hide` |
| Esc | Select, Select nothing | `select` |
| Shift+Esc | Select, Last selection | `select` |
| > | The whole model | `whole` |
| + | Zoom to a box | `magnify` |
| . | Work on this face | `plane` |
| ? | Keys … | `keys` |
| Del | Delete | `delete` |

### With Ctrl

| Key | Effect | Command |
|---|---|---|
| Ctrl+A | Select, Select all | `select` |
| Ctrl+A T | Select alike, Kind | `alike` |
| Ctrl+A M | Select alike, Material | `alike` |
| Ctrl+A N | Select alike, Name | `alike` |
| Ctrl+A A | Select alike, Group | `alike` |
| Ctrl+A X | Select alike, Section | `alike` |
| Ctrl+A L | Select alike, Length | `alike` |
| Ctrl+A P | Select alike, Part number | `alike` |
| Ctrl+A K | Select alike, Touching the chosen ones | `alike` |
| Ctrl+K | Check for clashes | `clash` |
| Ctrl+Space | Find a command | `find` |
| Ctrl+N | New | `new` |
| Ctrl+O | Open | `open` |
| Ctrl+S | Save | `save` |
| Ctrl+Z | Undo | `undo` |
| Ctrl+Y | Redo | `redo` |
| Ctrl+C | Copy to clipboard | `clip` |
| Ctrl+V | Paste | `paste` |
| Ctrl+1 | Tools to design | `design` |
| Ctrl+2 | Tools to connect | `connect` |
| Ctrl+3 | Tools for the building | `building` |
| Ctrl+4 | Tools to evaluate | `evaluate` |
| Ctrl+5 | Tools to exchange | `exchange` |
| Ctrl+Shift+S | Save as … | `saveas` |
| Ctrl+, | Settings … | `settings` |

### With Alt

| Key | Effect | Command |
|---|---|---|
| Alt+A | Across the part | `widthways` |
| Alt+S | Along the part | `lengthways` |
| Alt+D | Down onto the part | `heightways` |
| Alt+F | In space | `space` |
| Alt+Shift+X | From the right | `right` |
| Alt+Shift+Y | From the front | `front` |
| Alt+Shift+Z | From above | `top` |
| Alt+H | Work in the picture plane | `sheet` |
| Alt+. | Without a work plane | `free` |
| Alt+W | Next way to show the model | `showas` |
| Alt+E | Framing of walls | `framing` |
| Alt+Shift+M | Measure an angle | `protractor` |
| Alt+1 | From above | `top` |
| Alt+2 | From the front | `front` |
| Alt+3 | From the right | `right` |
| Alt+4 | From behind | `back` |
| Alt+5 | From the left | `left` |
| Alt+6 | From below | `below` |
| Alt+0 | In space | `space` |
| Alt+Page down | Section deeper | `inwards` |
| Alt+Page up | Section nearer | `outwards` |
| Alt+Shift+S | Without section | `uncut` |
| Alt+Shift+D | As a drawing | `drawing` |
| Alt+← | Previous view | `lookback` |
| Alt+→ | Next view | `lookon` |
| Alt+↑ | Closer to what is chosen | `closer` |
| Alt+M | Measure | `measure` |
| Alt+Shift+↑ | One step on | `stepon` |
| Alt+Shift+↓ | One step back | `stepback` |
| Alt+Shift+← | Look to the left | `lookleft` |
| Alt+Shift+→ | Look to the right | `lookright` |
| Alt+Enter | Button of the newest message | `answer` |

### F1 to F12

| Key | Effect | Command |
|---|---|---|
| F5 | Perspective or parallel | `parallel` |
| F8 | Section view | `section` |
| Shift+F8 | Without section | `uncut` |
| F1 | Manual | `manual` |
| F3 | Show or hide properties | `properties` |
| F4 | Show or hide lists | `lists` |
| F7 | Read messages again | `messages` |
| F6 | Keyboard to the next area | `onward` |

<!-- tasten: ende -->

## Key set “Command line”

Here the keys with Ctrl, Alt and F1 to F12 from above hold. Ctrl+A and the keys that follow it, Ctrl+Space, Alt+Shift+X, Y and Z, Alt+H, Alt+period, Alt+W, F5, F8 and Shift+F8 have no command. These are different:

<!-- tasten: befehlszeile -->

| Key | Effect | Command |
|---|---|---|
| Ctrl+J | Joined parts as one | `joinmode` |
| Alt+F | The whole model | `whole` |
| Alt+P | Perspective or parallel | `parallel` |
| Alt+D | Next way to show the model | `showas` |
| Alt+E | Work on this face | `plane` |
| Alt+B | Work in the picture plane | `sheet` |
| Alt+G | Without a work plane | `free` |
| Alt+S | Section view | `section` |
| Alt+A | Look at this face | `lookat` |
| Alt+Z | Zoom to a box | `magnify` |
| Ctrl+K | Find a command | `find` |

<!-- tasten: ende -->

## Mouse in the model

There are two ways of using the mouse. The command `mouse` changes between them, and the program remembers your choice. This is how it starts:

| Mouse | Effect |
|---|---|
| Left click | selects the timber under the pointer and replaces the selection |
| Right click | adds the timber to the selection |
| Right click beside the model | one step back while a command is asking, like Esc |
| Double click | selects the timber and puts the active point exactly under the pointer, not at the nearest corner |
| Middle click | takes the timber out of the selection |
| Drag with the left button | selects in a frame (“lasso”) |
| Drag with the right button | turns the view |
| Drag with the middle button | moves the view |
| Wheel | zooms towards the pointer |

Alt+↑ fills the view with what is selected, the second time with the face you clicked, the third time it goes back. Alt+← goes back to the last ten places at which the view stood, Alt+→ forward again. The way of showing, the section and what is hidden stay as they are.

In the other way left selects, the middle button turns and right moves. Alt and dragging with the left button also turns. With Ctrl a click adds the timber or takes it out again. There is no frame there. The mouse help below the model always says what holds at the moment.

Drag direction matters only for a rectangle. Dragging right selects what lies completely inside it. Dragging left also selects what the rectangle touches. The key W swaps this while you drag. With Ctrl+W the choice of direction stays for the next lassos.

| Held while dragging | Effect |
|---|---|
| Shift | adds to the selection with a rectangle or polygon, not with a crossing line |
| Ctrl+Alt | polygon instead of rectangle |
| Ctrl+Shift | cutting line: selects what the dragged line crosses |

## In the command line

| Key | Effect |
|---|---|
| Enter | enters the line or the value; on the empty field: finish, as soon as nothing that is needed is missing |
| Ctrl+Enter | “Finish”: runs the command, even if there is something in the field |
| Esc | Back one question, up to ten times in succession; at the first question or on the eleventh press it cancels the command. |
| Shift+Esc or × | Cancel the running command immediately. With no running command, Shift+Esc recalls the previous selection. |
| Tab | takes the suggestion, also the name of a wall or a window; on the empty field: on to the next value |
| Up arrow, down arrow | chooses among the suggestions; otherwise the up arrow brings the offered value into the field to change it |
| Ctrl+down arrow | list of all values of the command; the beginning of a name and Enter lead there |
| Backspace | drops the last point if the line is empty |

## Lists

| Key | Effect |
|---|---|
| Arrow keys | change the row |
| Page up, Page down | page by page |
| Home (Pos1 on German keyboards), End | first or last row |
| Space | selects the row |
| Ctrl+A | selects all rows |
| Shift | extends the selection |

## Snapping

While you draw, the program snaps in this order: intersection, edge end, cut corner, corner of the section, origin, edge middle, face centre, square to construction lines, point on the edge, axis line, face. What is near enough and higher in the list wins.

On the right in the status bar you switch the kinds of snapping off and on one by one. The commands `corners`, `middles`, `crossings`, `squareon`, `edges` and `axes` do the same. The face under the pointer always counts.
