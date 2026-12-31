# Using parts again

A gate frame, a carport bay, a stair, a post with its foot: many things you draw once and need often. There are three ways. With the **clipboard** you quickly bring parts into another drawing. With **insert a drawing** a whole file comes in. In the **catalogue** there are parts with a picture that you need again and again.

The example is a frame of two posts and a top plate with tenons:

<!-- frato: new -->
```
beam 0;0;0 0;0;2400 120x120 name=Post
beam 3000;0;0 3000;0;2400 120x120 name=Post
beam -300;0;2400 3420;0;2400 120x200 name="Top plate"
tenon #1 #3
tenon #2 #3
```

## What comes along

With the selected parts come their joints, cuts, bores and fasteners, and also names, colours, fields of your own and changed materials. If **all** parts of a wall, a roof, a floor or a stair are selected, it comes along as a whole and can still be changed in the other drawing. If one part is missing, the others come as plain timbers.

Part numbers, plans and aids do not come along. A joint is left behind if one of its timbers is not selected. The program names what is left behind.

In the other drawing nothing changes that is already there. If it has a material or a field of its own with the same name and other values, the values of this drawing hold, and a message names the difference.

## With Ctrl+C and Ctrl+V

1. Select the parts. Click last on the corner by which you want to hold them: that becomes the base point.
2. Ctrl+C.
3. Change to the other drawing, also in a second window of FratoCAD, and press Ctrl+V. The parts hang on the pointer, see-through.
4. A click puts them down. Snapping, axes and typed points work as with copying. After that the next piece hangs on the pointer, until Esc.

You can turn them before you put them down: click “Turned by” in the command line and type the degrees, for example 90. The angle stays for the next pieces. Each piece put down is one step for Ctrl+Z.

While you are typing in a field or in the command line, Ctrl+C and Ctrl+V act on the text as always.

The buttons are called “copy (Ctrl+C)” and “paste (Ctrl+V)” and are on the tab “Design” under “Clipboard”. Typed, the commands are called `clip` and `paste`. `copy`, however, sets the parts at a distance beside the old ones ([konstruieren.md](konstruieren.md)). Here the frame comes once more 6 m further on, then turned by 90°:

<!-- frato: expect 2 elements=6 expect 3 elements=9 -->
```
clip #1-3 base=0;0;0
paste 6000;0;0
paste 12000;0;0 90
```

Without a base point the program takes the front left bottom corner of the box around all parts.

## Inserting one drawing into another

`insert` brings in a whole file. It hangs on the pointer by its base point. Where that lies you set in the file itself with `partdata`, together with a remark:

```
partdata base=3000;0;0 remark="Frame, right post"
save C:\Carpentry\frame.frato
```

In a new drawing:

<!-- frato: new -->
<!-- frato: expect 1 elements=9 -->
```
insert C:\Carpentry\frame.frato 0;0;0
```

The button “insert drawing” first asks for the file and then for the place. Everything that is in the model comes, also what is hidden. Plans, aids and saved views stay in their file.

## The catalogue

The catalogue is a folder on your computer, and each part in it an ordinary drawing. Subfolders are groups. You see it in the list “Catalogue” beside the other lists, or with the command `catalog`: on the left the groups, on the right the parts with a picture, above them a field to search by name.

![The catalogue with groups and pictures](../bilder/katalog.png)

- **Putting a part in:** select parts, button “Put into the catalogue”, type name and group. The program makes a picture by itself. Prices entered in the drawing for the materials of the part go with it. If you give no base point, it uses the drawn start of the first timber selected. Unlike with Ctrl+C, a corner clicked beforehand does not override that start.
- **Also without the list:** the same buttons are on the tab “Exchange”, group “Catalogue”.
- **Getting a part:** click the picture. The part hangs on the pointer as after Ctrl+V. The button “catalogpart” shows the same parts as a list; type a bit of the name.
- **Name, group, remark:** after a click on a part they are below the pictures and can be changed there.
- **Changing a part:** open its file like any drawing and save it. What is already in other drawings stays as it is.

If the catalogue is to be on the network drive of the workshop so that everybody uses it, choose the folder with the button “Folder of the catalogue”. The program remembers it. The folder has to exist already. What others put in you see as soon as you change to the catalogue or come back to the window.

For typing:

<!-- frato: new -->
<!-- frato: given balken 0;0;0 0;0;2400 120x120 name=Pfosten | balken 3000;0;0 3000;0;2400 120x120 name=Pfosten | balken -300;0;2400 3420;0;2400 120x200 name=Rähm -->
<!-- frato: table 2 expect 4 elements=6 -->
| Task | Input |
|---|---|
| Choose the folder | `catalogfolder C:\Carpentry\Catalogue` |
| Put three timbers as “Gate” into the group “Frames” | `shelve Gate group=Frames remark="3 m wide" elements=#1-3 base=0;0;0` |
| See what is in the catalogue | `cataloglist` |
| Put the gate down at 0, 6000 | `catalogpart Frames/Gate 0;6000;0` |
| Rename it | `catalogedit Frames/Gate name="Gate 3 m"` |
| Delete it | `catalogdrop "Frames/Gate 3 m"` |

If there is already a part with this name, the program does not ask but refuses. With `replace=yes` `shelve` replaces the old one.

Deleted parts are not lost: their files are in the catalogue in the folder `.deleted`. Move them back in the Explorer if you need them again.

## What the workshop shares

Four folders sit beside the parts: **Materialien**, **Details**, **Vorgaben** and **Zeichnungsvorlagen**. Each is created on first use. These names are reserved at the top level. If a folder with one of those names already holds parts, move just the parts to another group, for example “Old details”. Leave the shared entries where they are. Nothing is moved or deleted. A group under “Frames” can still be called “Details”.

Use a name without a path or extension. The detail group comes from your profile. Its catalogue name can be different:

```
wall 0;0;0 5000;0;0 build_up=inner
framing 1 spacing=500
keepdetails Partition wall=1
putdetails Inside group=Partition
getdetails Inside
```

Using a group in a wall copies it into the drawing even without Get. Getting it keeps it in the profile even when the network drive is unavailable. A different local group with the same name or id is never replaced. See [materials and prices](materialien.md) for their commands.

Presets have no effect until you get them. This example puts all the drawing's presets into the catalogue, changes a value and brings back the old one:

```
preset tenon Z play=2
putpresets Joints
preset tenon Z play=5
getpresets Joints
```

The program names replaced presets. Ctrl+Z undoes the entire import, not writing a file. A drawing template includes the whole drawing with plans and presets, but no material prices. Save your work first:

```
puttemplate Hall
cataloglist kind=template name=Hall
save C:\Carpentry\Draft.frato
new catalog=Hall
```

The new drawing has no file name yet. Your usual template stays selected. A damaged template leaves the current drawing in place.

**Replacing a file:** Without a revision, Put only creates new files. Inspect the kind and name as above. Scripts receive the value as `revision`. Pass it back with `revision=` when putting the file into the catalogue. If the file has changed, read it again. The folder setting stays even if the share is unavailable. Read it again with `cataloglist`. You can still get files from a read-only catalogue.

## What does not work yet

- Changing a part in length or width while you put it down. Put it down and change it afterwards, for example with `stretch`.
- Parts you have put down do not follow if you change the file in the catalogue.
- There are no catalogues of manufacturers and no parts that ship.
- Ctrl+X does not cut parts out. Use Ctrl+C and Del.
