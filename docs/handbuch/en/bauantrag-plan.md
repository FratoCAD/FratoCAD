# The building permit as plans

`permit` prints all plans of the house into one PDF file: elevations, sections and ground plans. If you want to go on working on the sheets, you keep them in the drawing. Then they follow the house, and what you change by hand stays. This page goes the whole way once. What stands on the sheets, and all values, you find under [Plans for a building permit](zeichnungen.md#pläne-für-den-bauantrag).

A small house with two storeys:

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
wall 0;0;2900 8000;0;2900
wall 8000;0;2900 8000;5000;2900
wall 8000;5000;2900 0;5000;2900
wall 0;5000;2900 0;0;2900
window opening 1 3000 2000 1200
```

## Making the sheets

1. Click “permit” on the tab “Evaluate”, group “Sheets”, or type the word.
2. The line shows the values, for example the scale and the ground. Change what does not fit.
3. To the right of them are two buttons. “Print …” asks for a file and writes it. “Keep as a plan” makes the sheets in the drawing and opens the first one.

“groundplan” has the same two buttons. Its ground plans show the timbers, those of the permit show closed walls. So you can have both. Typed, you make the sheets like this:

```
permitplan name=Permit ground=-300
planlist
```

If you have printed the permit already, you need not begin again: `keepplan` takes the print into the drawing ([Taking over a printed plan](zeichnungen.md)).

## The set in the list

All sheets of a permit make up a plan set. You find it in the lists (F4), tab “Views”, button “Plans”. There it is a single row with its name and the number of sheets. A click unfolds it, another one folds it again. On the keyboard Ctrl+Right and Ctrl+Left do the same.

- **Opening a sheet:** double click, Enter or “Open”. It then gets a tab below the model with its place, for example “2/3 Sections”. Only sheets that are open have a tab. A click with the middle mouse button closes it, and so do a right click and “Close the tab”. The sheet stays in the set.
- **Ordering:** pull a sheet up or down. A line shows where it goes. On the row of its own set it goes to the front. Esc leaves it where it was, and so does letting go outside the list or on another set. Tabs, sheet numbers and prints follow at once.
- **Right click on the set:** rename it, print it, take it apart, or delete it with all its plans. If you take it apart, the plans stay in the list one by one.
- **Right click on a sheet:** here you can also take it out of the set. The plan stays. It gets back the same way: right click on the single plan, “Take into the set …”.

Typed, you name all sheets in their new order, with the numbers from the list of plans. Here the ground plans come to the front:

```
planset set=Permit drawings=3,1,2
```

## Writing on a sheet

Open a sheet. The tools are to the left of it: “Text” for a few words, “Note” for words with an arrow to a part, and also lines, clouds and dimensions. You can move chains, and Delete hides what is in the way. There is more under [Sheets](zeichnungen.md).

```
textinplan 40;60 "Facade: larch, untreated" on=sheet drawing=1
```

## The house changes

Move the window 250 to the side:

```
window opening opening=1 position=3250
```

Elevation, section and ground plan are drawn again. Your text is still there.

- **A storey goes:** if it has a sheet of its own, the row of that sheet turns grey in the list and says why. The sheet is not printed and not counted; the others are counted anew. If you bring the storey back with Ctrl+Z, the sheet is back too, with all changes.
- **A storey is added:** above the list it says which ground plan is missing. “Add” draws it on a sheet of its own. Nothing is added by itself.
- **The ground is at another height:** you change that for all sheets at once.

```
permitplan set=Permit ground=-500
```

## Printing

Right click the set, then “Print …”. In a PDF all sheets go into one file in the order of the list, each with its number. SVG and DXF give one file per sheet.

```
printplan permit.pdf set=Permit
```

Before you hand the print in, compare it with what your building authority asks for. If something is missing, write it on the sheet with “Text”.

## Existing work, demolition and new work

First draw the house as it stands. Here the fifth wall makes way for a new partition. A door goes into the first outside wall.

<!-- frato: new -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
wall 0;2500 8000;2500 build_up=inner
existing all
demolish wall=5
wall 0;3000 8000;3000 build_up=inner
door 1 3700 width=885
permit alterations.pdf
permit before.pdf stage=before
permit after.pdf stage=after
```

Instead of giving a wall number you can pick a timber. “Existing”, “Demolish” and “New work” apply to the whole wall with its present openings, the floor, the roof with its dormers, the stair, half-timber wall, railing, canopy, carport or the single loose part. “New work” clears the mark. Copies keep the mark; parts drawn later have none.

**New dormer on an existing roof:** A dormer added later counts as existing too. Neither the dormer nor a new layer of insulation can be marked separately as new work. Order both separately.

On the ground plan, grey diagonal lines mean existing work, yellow dashes demolition and red cross-hatching new work. The yellow piece between the door jambs is what comes out of the old wall. You cannot mark just an opening to brick it up or remove just one layer.

Elevations and sections show the finished building in ordinary lines. See the ground plan for demolition and new work. The alteration plan gives dimensions and room areas after the change. “Before” and “After” each show one stage without colour marks. The plan set remembers its stage even without marks. With no marks all three show the whole house. Use `stage=change` to reset the set.

Orders, costs, cutting and loading include only new work. This also applies to insulation, hardware, fasteners and windows. Order the timber for new openings in existing walls separately. Part sheets, element and drawing lists, IFC, STEP, STL and GLB include all three states. The quantity on a sheet is only what is to be made, with the rest in small letters below: “Also 1 existing, 1 demolished”. On plans this line also names what is bought in, such as a window. In the element list, demolition is not in the total. “plans” draws no sheet for a wall that goes; the message and the drawing list name it: “Without a plan: 1 demolished (Wall 7)”. BTLx holds only new work; existing timbers go in if you select them. The production list separates existing, demolished and new parts; its price total includes all three. Use `state=demolished` for demolition alone or `state=after` for what will stand. Demolished parts do not count towards rooms, heat demand or crane loads.
