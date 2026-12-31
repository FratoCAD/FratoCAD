# First steps

## The first ten minutes

You have the program in front of you for the first time. With these steps you draw a small frame, connect it and number it. Type the lines exactly as they stand here.

1. Start `fratocad.exe`. The window opens with an empty drawing, “New drawing”. At the first start a message appears: check the results before anyone builds from them. “Got it” takes it away. You can also start typing at once. At the first start language and colours come from Windows: German or English, light or dark. Below the four cards in the middle you can change the language, and both are in the [settings](#einstellungen).
2. The command line at the very bottom is ready. Type there and press Enter:

   ```
   beam 0;0;0 x3000 120x200 name=Sill
   ```

   You get a beam, 3000 long, 120 wide, 200 high. The status line says “Beam: 1 new”. The window shows it.
3. The post stands on the sill, 2000 high:

   ```
   beam 100;0;200 z2000 100x100 name=Post
   ```

4. Copy it to the other end. `#2` is the number of the timber you have just drawn:

   ```
   copy #2 @2700;0;0
   ```

   The status line says “Copy: 1 new”. Now you have three timbers.
5. The top plate goes on top:

   ```
   beam 0;0;2200 x3000 120x200 name="Top plate"
   ```

   The field “New elements” at the top of the window has kept the name and section you typed last. A beam for which you say nothing is now called “Top plate” and is 120 × 200. Change the field, or give `name=` and the section in every line.
6. Put a tenon from the post into the sill:

   ```
   tenon #2 #1
   ```

   The status line says “Mortise and tenon: 1 new”. The numbers are those of the timbers: first the beam with the tenon, then the one with the mortise. The same for the second post: `tenon #3 #1`<!-- frato: pattern -->.
7. Look at the frame. Drag with the right mouse button and the view turns. The wheel zooms. With the middle button you drag the picture. Click a timber with the left button: its measures and its joints appear on the right of the window.
8. Number the parts. Type `number`<!-- frato: pattern --> and Enter. The command line asks what for (“Production” or “Order”). Enter once more takes “Production”. The status line says “Number parts: … changed”. The numbers stand in the properties and in the lists (F4).
9. You take a mistake back with Ctrl+Z; Ctrl+Y does the step again.
10. Save with Ctrl+S. The program asks for the name, for example `Frame`. The file is called `Frame.frato`.

That was the beginning. It goes on in [Design](konstruieren.md) (the truss) and [Joints](verbindungen.md). What the alpha can do and what it cannot is in [This alpha](diese-alpha.md).

## Starting the program

Start `fratocad.exe`. The window opens with an empty drawing. If you like, you give it something along:

| Call | Effect |
|---|---|
| `fratocad Roof.frato` | opens this drawing |
| `fratocad --demo` | starts with four small roof trusses to try things |
| `fratocad --german` or `--english` | language of the window |
| `fratocad --light` or `--dark` | light or dark colours |
| `fratocad --size 1280x800` | size of the window |
| `fratocad --plan plan.dxf` | lays a DXF plan under the empty model, with `--plan-height 3000` at this height |
| `fratocad --graphics dx12` or `vulkan` | draws with this graphics interface this one time, see [If the model is black](#wenn-das-modell-schwarz-ist-oder-fehlt) |
| `fratocad --help` | shows all calls |

**Double click on a drawing.** If you have installed FratoCAD, Windows opens `.frato` files with it. If you take the program out of the ZIP file, it asks once at the first start whether it should set this up. Later you do it in the settings (Ctrl+,) in the row “Double click on .frato” or with the command `filetype`. There you also take it back, best before you delete the folder. It counts only for you, not for other users. If another program opens these files already, FratoCAD changes nothing about it. The icon of the files sometimes changes only after you sign in the next time.

You can also drag files onto the window. A `.frato` file opens the drawing. A plan (`.dxf`, `.2d`) and a cadwork file (`.3d`, `.3dc`) become a new drawing. An `.ifc` file adds its timbers to the drawing that is open, and so do `.btlx`, `.step` and `.stp`; `.fratodetails` brings detail groups. As long as the new drawing is not saved, the title says where it comes from: “house · from house.3d”. When you save it for the first time, the program suggests `house.frato`. The program refuses other endings with a message.

In an empty drawing there are four buttons in the middle: draw a beam, draw a wall, look at an example, practise. The example is the truss from this manual as a drawing of its own. “Draw a beam” asks for start, length, direction and section; how that goes stands in [konstruieren.md](konstruieren.md) under “Beams and round timbers”. As soon as you type or the first part is there, the buttons are gone. You also get the example with the word `example`. As long as you change nothing in it, there is nothing to save.

**Practise in the program.** “Practise” leads you step by step through a frame, a carport or a small house. Begin with the frame, it takes 10 minutes. A card at the upper left of the model says what comes next, and a yellow frame shows the button for it. You can type as well; the program sees by itself when a step is done. “Show me” does it for you. You can stop at any time and go on later. The word `practise` brings the lessons from any drawing, and so does the button “Help” at the top right.

![The window with the example truss](../bilder/fenster.png)

## The window

The window has areas around the model. You can change where they lie (see below). The names stay.

| Area | What it shows |
|---|---|
| **Title bar** | New, Open (the small arrow beside it shows the files you used last), Save, Undo, Redo. The name of the drawing, with the note “not saved” if there are changes. On the right: find a command, help (manual, lessons, example, AI agents, new versions, about the program), switches for lists and properties, settings. As long as AI agents may work here, their sign stands beside the help. |
| **New elements** | Name, material, colour and section that a new timber gets if you say nothing else. The defaults are 80 × 200 mm and C24. |
| **Tools** | The commands as buttons, in the order of the work: Design, Connect, Building, Evaluate, Exchange. Each tab shows the buttons for its work. Ctrl+1 to Ctrl+5 change between them. You can type every command into the command line, whichever tab is open. |
| **View** | Buttons for the view: direction, display (wireframe to bodies with material), section, work plane and measuring, showing and hiding, saved views, selecting. |
| **Properties** | What belongs to the selected timbers. At the top the point you clicked, then name, length, width, height, material and colour, below them numbers, group, comment and the joints of the timber. You change the measures right here, see [Design](konstruieren.md). If nothing is selected, there is a hint instead. |
| **Lists** | Twelve tabs: elements, part lists, assemblies, constructions, detail groups, catalogue, views, aids, materials, names, findings, messages. What is in them is told in [Lists](listen.md#die-listen-im-fenster). At first the area is hidden. The switch is in the title bar; on the keyboard it is F4. |
| **Mouse help** | One line that says what the three mouse buttons do at the moment. |
| **Command line** | Here you type commands. It asks you for what a command needs, value by value. |
| **Status line** | How many timbers there are, how many are selected and how many hidden. What the last command did. On the right the switches for snapping and the place of the pointer in the model (x, y, z in mm). |

The word of the command stands beside each picture. If there is too little room for that, the buttons for every day stay, and the others are behind “more” beside the name of the group. If even that is not enough, the buttons show only pictures. Rest the mouse on one, and its name, key and description appear. In the settings (the gear in the title bar) you choose under “Buttons” whether you want to see picture and word, only the word or only the picture. You drag the border between tools and properties with the mouse. A double click on it puts it back.

**Arranging the window.** The command `arrange` (“Arrange the window …”, also behind the gear in the title bar) opens a window in which you move, show and hide areas. “As delivered” brings the beginning back. The command line cannot be hidden.

**F6** cycles through the command line, the “By attribute” panel, the lists, properties and new elements. It skips hidden areas.

**Finding a command.** Ctrl+Space (Ctrl+K in the key set “Command line”) opens a list of all commands with their descriptions. Type a word and the list gets shorter. Enter runs the chosen command.

## The mouse

There are two ways the mouse buttons can work. The program begins with this one:

| Button | Short click | Dragging |
|---|---|---|
| Left | selects the timber under the pointer in place of the selection | selects in a frame (“lasso”) |
| Right | adds the timber to the selection | turns the view about the point under the pointer, beside the model about its middle |
| Middle | takes the timber out of the selection | moves the view |
| Wheel | zooms to the pointer | |

With the command `mouse` you change to the other one: left selects, the middle turns, right moves. There is no frame there. The mouse help always says what the buttons do at the moment.

As long as you do not move the view yourself, it always shows the whole model and grows with it. Once you have turned, moved or zoomed it, it stays as it is. Only when new timbers lie mostly outside the picture does the program show everything again. You call up the whole model yourself with `fit` or the key >.

You need not hit a timber exactly: if the snap circle shows a point on it, a click beside it selects this timber. A click into empty space clears the selection (left button). For the lasso:

- If you drag to the right, the frame selects what lies wholly inside. If you drag to the left, it also selects what it only touches. The key W swaps this while you drag. Ctrl+W keeps the swap.
- With Shift held, the lasso adds to the selection.
- Ctrl+Alt held: a free polygon instead of the frame.
- Ctrl+Shift held: a line. It selects whatever the line crosses.

When a command asks for a point, the click in the model sets this point. The pointer snaps to corners, edges, middles and aids (see [Design](konstruieren.md)).

## Typing commands

Whatever stands here as a line, you simply start typing. Single letters and digits are also keys for commands: if you type only L, a list opens. If you go on typing, it becomes a word. How that goes together and which keys there are is in [Keys](tasten.md).

Every command has a word, for example `beam`. The word stands on the button. You type it into the command line. You can use the English and the German words, for the names of the values too: `height=2500` and the same with the German name both make it 2500 high. Many commands also know other words, for example `drill` for `bore` or `duplicate` for `copy`. The usual names of single timbers draw a beam of that name: `post`, `column`, `purlin`, `ridge purlin`, `sill`, `top plate`, `nogging`, `collar tie` and `stud`. Some words say a value at the same time: `window opening` and `door` are openings of that kind, `gable roof`, `hip roof` and `shed roof` are roofs of that shape, and there are `inner wall`, `outer wall`, `screw`, `dowel`, `threaded rod`, `scarf`, `hooked lap`, `stairwell`, `chimney` and `order list`. If the program does not know a word, it names the ones most like it. The Tab key completes a word that is not all there yet. The arrow keys up and down go through the suggestions and through earlier commands.

![The command line with suggestions](../bilder/befehlszeile.png)

There are two ways.

**Way 1: the command asks.** Type the word alone and press Enter. The beginning is enough from two letters on, for example “bea” for “beam”: Enter takes the command that is marked in the list above the command line, and with the arrow keys you choose another. Deleting, dissolving, saving, undoing, starting a new drawing or opening another one needs the whole word, or at least three letters that fit no other command. The command line asks for each value, one after the other. At the top you see a strip with a field for every value. The current one is yellow.

1. Enter the value. For points you can click in the model instead. Timbers you click.
2. Enter takes the value. If the field is empty, Enter takes what the command line offers (the value from last time, the default or the selected timber). Only measures of new parts are kept from last time, such as the thickness of a panel, the height of a wall, the pitch and the overhangs of a roof. What belongs to a joint, for example “Upwards” of a tenon, starts from the default every time.
3. When nothing that the command needs is missing any more, Enter on the empty field runs it. The button “Finish” then says “Enter”. Everything still open stays at its default. If you want to change one of these values, go to the next field with the Tab key. Arrow up puts the offered value into the field, so that you can change it.
4. If there is no room for all fields, the end of the strip says for example “+ 14 more”. A click on it or Ctrl+Arrow down opens the list of all values. Type the beginning of a name and press Enter, and the command line asks for this value. A click on a field in the strip gets you there too. In a whole line the list writes the name for you, such as `height=`.
5. Ctrl+Enter runs the command even if there is something in the field.
6. Esc goes back one step. At the beginning it cancels the command. The buttons “Back” and “Cancel” and a right click anywhere beside the model do the same.
7. When you have run a command, the command line offers to do it once more with Enter (“again: opening”).

**Way 2: a whole line.** You type the word and all values in one line. The values stand in the order in which the command asks for them.

```
beam -3000;-60;0 3000;-60;0 120x200 name="Tie beam" material=C24
```

- `name="Tie beam"` sets a value whatever the order.
- `_` leaves a value at its default: `beam 0;500;0 x1000 _ 300`<!-- frato: pattern --> makes a beam 300 high, as wide as entered under “New elements”.
- `120x200` fills width and height at once.
- You may skip a choice that has a default. A number that is none of its possibilities counts for the next value that takes a number.
- Texts with spaces stand in quotation marks: `group="Truss 1"`.
- A yes-or-no value is `yes` or `no`: `copy=yes`.
- If something the command needs is missing in the line, the command line asks for it and names it: “Still missing: End.” You type it, or you click it in the model.
- With commands that work on everything when nothing is selected, you simply leave the timbers out: `partsheet sheets.pdf`<!-- frato: pattern -->, `btlx house.btlx`<!-- frato: pattern -->, `framing spacing=500`<!-- frato: pattern -->.

### Points

A point has three values, separated by semicolons: `x;y;z`. If you leave the height out, it is zero: `wall 0;0 8000;0`<!-- frato: pattern -->. What is there already keeps its height: a stair on the first floor moves aside with two values and stays up there. It only comes down to the ground if you write the zero as the third value. A comma or a full stop belongs to the number (`2.5`). If you write `0,0`, the program asks back: “Do you mean 0;0?”

| Entry | Meaning |
|---|---|
| `1500;0;200` | the point with these coordinates |
| `1500;0` | the same point at height 0. If you move something that is there already, it keeps its height. |
| `@0;0;500` | 500 up from the previous point |
| `@4000;0` | 4000 in the X direction from the previous point, at its height |
| `@0;5500;5°` | 5500 in the Y direction, measured level, and rising at 5° on the way: the point lies 481.2 higher. With `-5°` it falls. |
| `x2500` | 2500 in the X direction from the previous point |
| `y-300`, `z1200` | the same in the Y or Z direction |
| `n3000` | 3000 from the previous point, square to the work plane towards its front. `n-300` goes to the back. |
| `2500` | 2500 from the previous point, towards the pointer in the model. For the end of a new timber it is the length, and the program asks for the direction, unless the pointer has caught a point. |
| `x` | as far in the X direction as the pointer in the model lies in X |

If a command asks for a direction, an axis is enough: `x`, `y`, `z` or `-y`, and with a work plane `n` or `-n` as well. In a whole line that is also true where a second point could stand instead of the direction: `fastener 0;-100;1000 y`<!-- frato: pattern -->.

The “previous point” is the point you gave before in the same command. So with `beam 0;500;0 x2500`<!-- frato: pattern --> the end is `2500;500;0`. The last two forms in the table need the pointer in the model. That is why they do not work in a whole line, only when the command line asks for the point. The Backspace key takes the last point back when the command line collects points and nothing is typed.

For moving and copying (`move`, `copy`), direction and distance are enough: `move z 100`<!-- frato: pattern -->. If it goes in several directions at once, you give the way with `@`: `move @0;0;100`<!-- frato: pattern -->. The slope works here too: `copy #1 @0;5500;5°`<!-- frato: pattern --> puts a second purlin as much higher as the roof needs over 5500.

### Numbers

A number without a unit is millimetres. You can use `mm`, `cm` and `m`, the comma or the full stop as the decimal sign, sums and brackets: `2500+120`, `2.5m`, `2*(1.2m-80)`. You give angles in degrees, with or without `°`. Inside, the program works in millimetres and radians; you see that only if you use files or the MCP server.

### Naming timbers

| Entry | Meaning |
|---|---|
| `#12` | the timber with the number 12 |
| `element 12` or `E12` | the same |
| `#1,#4` or `#1;#4` | timbers 1 and 4 |
| `#1-4` | timbers 1 to 4 |
| `all` | all timbers |
| `selection` | the selected timbers |

For walls, roofs and constructions a number without `#` is their own number: `removewall 3`<!-- frato: pattern --> deletes wall 3, `removewall #3`<!-- frato: pattern --> the wall that timber 3 belongs to. So it is best always to write timbers with `#`.

If you have selected something and leave the timbers out, the command works on the selection. If the first thing in the line is `#12`, `all` or `selection`, that counts even if something else is selected.

You see the number of a timber in the properties and in the list “Elements”. The messages write it the same way, with the name behind it: “#12 Stud”. You type only `#12`. Joints have numbers of their own: for “joint #7” you type `change #7`<!-- frato: pattern -->.

## Undoing

Every command that changes the drawing is one step. Ctrl+Z takes the last one back, Ctrl+Y does it again. In the command line the words are `undo`<!-- frato: run --> and `redo`<!-- frato: run -->. The status line says what was taken back.

Selecting, hiding and the view are not steps. They cannot be undone. Hiding has its own “previous” and “next”.

A command that does not work changes nothing. The message says why. With F7 you read all messages again. Esc on the empty command line closes all that still stand there; if something is selected or a check is running, the first Esc ends that. A question with a button stays until you answer it or close it with its cross. If several stand there, “Close all” on the topmost one does it too.

If a message recommends a line for this very case, the button “Run” can stand below it. It works only with the mouse and only while the message is on the screen. Examples and lines that delete something you type yourself.

If a message knows how to go on, it has a button for that, such as “Bring along” or “Fit to the walls”. It does the same as the command that stands in the message, in one step. After that it says “Done.” there, and once you undo it the button is back. If you have changed the drawing in another way in the meantime, the message says so in place of the button. Once you undo that change, the button is back. You can still type the command from the message.

If a message names timbers, joints or parts of the building, for example “#12” or “Wall 2”, the button “Show” selects them and brings them into view. That changes nothing in the drawing. Without the mouse you press the button of the newest message with Alt+Enter.

With F1 (command `manual`) you open this manual in the browser. It lies beside the program as `Manual.html`.

## Saving, opening, new

<!-- frato: pattern -->
| Task | Button | Key | Command |
|---|---|---|---|
| New drawing | New | Ctrl+N | `new` |
| Open a drawing | Open | Ctrl+O | `open path` |
| Save | Save | Ctrl+S | `save` |
| Save under a new name | | Ctrl+Shift+S | `saveas` or `save as` |

```
save Frame.frato
new discard=yes
open Frame.frato
```

The file is called `Name.frato`. When you save for the first time, the program asks for the name. You can also write the path behind the command: `save C:\Drawings\Roof.frato`<!-- frato: pattern -->.

If you write a file without a folder behind a command, such as `list wood.csv`<!-- frato: pattern -->, it lies beside your drawing afterwards. If the drawing has not been saved yet, it lies in your documents. The message “Written to” names the whole path.

If you have unsaved changes and want to begin anew, open a drawing or close the window, the program asks “Save the changes?” with “Save”, “Do not save” and “Cancel”. If you want to drop the changes without a question, type `new discard=yes`<!-- frato: pattern -->.

The program puts a backup `Name.frato.bak` beside a file before it overwrites it for the first time since the start. If that fails, it still saves.

**Beginning with your own defaults.** A template is an ordinary drawing that every new one begins with. Put into it what you always need: presets for joints, the list of names, fields of your own, storeys, a building grid.

1. Draw the template and save it, for example as `Template.frato`.
2. Type `template` and choose the file. Or open the settings (Ctrl+,) and click “choose template …” under “General” at “New drawings”.
3. Ctrl+N now begins with a copy of it. The template itself does not change. Project, number and changes are empty in the new drawing.

With “put back” beside the name of this setting a new drawing begins without anything again. If the file is gone, the program says so and begins empty.

### After a crash

As long as you have unsaved changes, the program keeps a copy, the first one ten seconds after the first change, then every two minutes. It does not lie beside your file but in the folder `%LOCALAPPDATA%\FratoCAD\recovery`. Saving or closing the program normally deletes the copy.

If the graphics card stops responding, FratoCAD tries to save even the latest changes straight away. Choose “Restart” to reopen the recovered drawing without overwriting the original file.

If the program ends unexpectedly, it asks “Take up the work again?” at the next start and gives the name and the time of the copy.

1. “Restore” opens the copy. It counts as unsaved and has the name of the original file.
2. Check the drawing.
3. With Ctrl+S you overwrite the original file. If the drawing was never saved, the program asks for a name. If you do not want that, take Ctrl+Shift+S and a new name.
4. “Delete” throws the copy away. “Later” leaves it there until the next start.

If there are several copies, the program asks about one after the other. Two open windows never take each other's copies away.

If the program crashes, it notes where: time, version, place in the program and graphics card. At the next start it asks once whether you want to look at this note. Nothing of your drawing is in it, no file names either. The program sends nothing. If you want to report a crash, copy the note with “Copy” and send it yourself. The last ten notes lie in `%LOCALAPPDATA%\FratoCAD\crashes`; the command `about` shows them again.

### If the model is black or missing

The program talks to the graphics card through Direct3D 12 or Vulkan and chooses by itself. On some computers only one of them works well.

1. Type `graphics` and choose the other interface, or take “Graphics interface” in the settings (Ctrl+,) under “Picture”.
2. Close the program and start it again. Nothing changes before that.

If you cannot read anything in the window, start the program from the command prompt with `fratocad --graphics dx12` or `fratocad --graphics vulkan`. That counts only for this one start. Afterwards set it for good with `graphics`.

If the program says at the start that the patterns of the materials are off, the last start with them failed on the graphics card. Parts then have one plain colour; nothing else is missing. To try again, type `graphics`, choose an interface, the same one if you like, and start the program again. After a new driver or a new version the program tries by itself.

The command `about` shows version, graphics card, driver and interface. “Copy” puts the text into the clipboard, so that you can pass it on.

## New versions

Once a day, a few seconds after the start, the program asks GitHub for the list of published versions. If there is a newer one, a message at the right gives its number and date:

- “What is new” opens the page of this version in the browser. It can be downloaded there too.
- “Skip this version”: the program does not mention it or any older one again by itself, only the next one after it.
- A message that was only closed comes back on another day.
- While a command runs, the message is hidden.

The program loads and installs nothing by itself. If it came to the computer with the installer, it can also be done right here:

1. “Load” fetches the installer of the new version in the language of the window and checks its signature. The message shows how far it is; “Stop” ends it and deletes what has come so far.
2. “Install now” checks the file once more, asks to save, closes this window and starts the installer. Cancelling at the question about saving simply goes on with the work; nothing is installed then.
3. Other windows of FratoCAD have to be closed before.

With the copy that needs no installation (zip) the message only leads to the page.

**What is sent:** with the daily look only the question for this list with the name “FratoCAD”, without a version number. Only after “Load” does the program ask for the signature and the installer; both addresses name the new version and the language. They come from GitHub and its file servers. None of it says anything about the user, the computer or a drawing. As with every page on the internet, GitHub sees the address of the connection. If several windows are open, only one asks for the list. Without a network the program says nothing and tries again the next day.

**Switching it off:** in the settings (Ctrl+,) under “About FratoCAD”, “Look for new versions”, or with `versioncheck no`. The command `newversion` looks at once, even if this is switched off, and always says what came of it. `whatsnew` opens the page, `skipversion` skips the version that was found. `loadversion`, `stoploading` and `installversion` do the same as the buttons.

## Settings

Ctrl+, or the command `settings` opens everything that counts for you and not for one drawing. The groups stand at the left, the settings of the group at the right, each with a sentence about it.

1. **Search:** Just start typing, for example `light`, `snap end` or `stock lengths`. The search goes through all groups, in German and English, and also finds the word of the command.
2. **Change:** Every change counts at once. A field counts with Enter or as soon as you leave it.
3. **Back:** A blue dot means that something differs from the usual value. “put back” beside it brings the usual value, “Reset this page …” at the bottom all those of the group. There the program asks first.
4. With Tab, the arrow keys and the space bar everything works without a mouse. Esc closes.

The first two settings are language and colours. With “as Windows” the colours change along when Windows changes between light and dark. “light” and “dark” stay. In the command line `language`<!-- frato: window --> and `colours`<!-- frato: window --> do that.

Some of them have a command too. `stocklengths 6000 13000` says what the cutting plan reckons with in every drawing, `stocklengths` without a value takes that back. `settingsfolder` opens the folder with the settings, `licences` the list of the libraries in use, and `usualcatalogue` takes the usual folder for the catalogue again.

**What new things begin with** you set once for all drawings. It never changes what is drawn already. What you say in the command goes before it.

| Page | What you set there | Command |
|---|---|---|
| Walls, floors, roofs | new walls: group of details, or build-up, studs and spacing | `usualwall spacing=600` |
| | new floors: joists, spacing, board, material | `usualfloor spacing=500` |
| | new roofs: rafters, spacing, birdsmouth, purlins, overhangs | `usualroof spacing=700` |
| | largest element: length, width and weight when you divide walls, floors or roofs | `usualelement widest=2400` |
| Stairs and railings | new stairs: width, treads, strings, handrail | `usualstair width=1000` |
| | new guardrails: height, posts, distance, balusters | `usualrailing spacing=1200` |
| Carport | posts, braces, purlins, rafters | `usualcarport leg=700` |
| Timber framing | posts, rails, braces, tenons | `usualtimberframe post_width=160` |
| Drawing | material of single timbers and panels | `usualmaterial timber=C24 panel=none` |
| | thickness of single panels | `usualpanel thickness=22` |
| | diameter of single bolts, dowels and screws | `usualbolt bolt=12 screw=6` |
| | tenon thickness, length, play and wooden peg diameter | `usualtenon length=40` |
| | section and leg of single braces | `usualbrace width=80 height=100 leg=500` |
| | glass and bars of new windows, joints of long joists | |
| Lists and cutting | stock lengths, saw cut, lorries for the load plan | `lorries` |

Two things go before the settings: a preset that you name in the command, and a group of details with values of its own. These are usual sizes, no proof of strength.

In the window, single timbers normally get C24 and single panels get no material. Say “none” in the material
question to leave just the new part unassigned. Set the material for all new parts under “Drawing”.
A material you entered in the “New elements” strip takes precedence; clear the field there to use the setting again.

The length setting applies at right angles and to tenons along the timber. Flat and square tenons on a
slanting timber stay 55 mm deep unless you name a depth. Carports and timber-framed walls have settings of
their own.

The program remembers the language, the colours, where the areas lie, what the mouse buttons do, the kinds of snapping, the display (wireframe to bodies with material), fine or plain (command `picture`), whether side views are parallel, what the buttons show, which end moves when the length changes and what stays in place when the section changes, the ten files you used last, the size of the window and the default measures for new timbers. The file is `%APPDATA%\FratoCAD\settings.json`. If it is damaged, the program starts with the default settings.
