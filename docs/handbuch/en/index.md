# FratoCAD, Manual

FratoCAD is a free 3D CAD for timber construction. It runs on Windows. You draw beams, round timbers and panels, connect them with timber joints, build walls, floors, roofs and stairs, number the parts and write out lists, part sheets and files for other programs.

This manual is for carpenters and technicians who have worked with a timber CAD before. It explains how to get something done. Every task is set out in numbered steps, with the button, the command to type and an example with numbers.

The program is an alpha. What you read here is true for the version that this manual was written with. What is missing is listed in [This alpha](diese-alpha.md).

## What the program can do

- **Drawing timbers:** beams, round timbers, panels, panels from an outline. Move, copy, rotate, divide, mirror, cut through (across and along), cut into several parts, weld, change length and section, make a hall wider or higher. Construction lines, construction points and a building grid. Snapping to edges, corners and aids.
- **Joints:** end cut, plane cut, notch, recess, trim, tenon, step joint, dovetail, splice (half lap, scarf, hooked), bridle joint, lap, birdsmouth, ridge, loose tongue, rebate, mitre, bore, also chamfers, edge profiles, heads and wooden pegs. Bolts, screws, dowels, threaded rods and steel plates let into slots. Presets for measures you use often.
- **Roofs:** gable, hip and shed roofs with purlins, rafters, hips, valleys and birdsmouths, on walls or on an outline. Openings for roof windows and chimneys with headers, dormers with a shed, gable or hipped roof, with front, window and cheeks. A side roof ends at the main roof, with valley boards and jack rafters. Roof layers with boarding, counter battens, battens spaced for the tiles, insulation and lining. A roof stays a roof: when the pitch changes, the program works out all its timbers anew.
- **Walls:** timber frame walls with bottom plate, top plate, studs, lintel, sill, sheets and battens, with openings for windows and doors. Gable walls reach up to the roof. The wall stays a wall: when its height changes, its timbers follow.
- **Detail groups:** corners, wall junctions, windows, doors and element joints the way your firm builds them, set by values or drawn by you. You pick a group and then only draw the walls.
- **Windows and front doors:** fitting the ordered window into the wall: opening, gaps, reveal boards, sills, wedge and blocks, following the layers of the wall. And the window list for the joiner.
- **Elements:** splitting walls, floors and roofs into pieces that are built in the workshop and set by crane, with weight, centre of gravity and lifting points.
- **Floors:** joists with sheets, on walls or on an outline, with headers around stair and chimney, girders on posts, rim boards, blocking and layers underneath.
- **Stairs:** made of strings, treads and risers, housed or on cut strings, straight, with a landing or winding, with a railing, set out by the step rule.
- **Evaluating:** part numbers, a check of the numbers, a check for clashes, part lists (production, order, panels, material) with prices, lists of your own, cutting plan, whole boards to order, insulation and membranes, hardware list, lists of elements, rooms and assemblies, U-values, output as CSV or Excel.
- **Sheets:** part sheets, plans of trusses, walls, floors, elements and houses, ground plans with rooms and all plans for a building permit, as PDF, SVG or DXF, with your title block.
- **Exchange:** IFC (write and read), STEP (write and read), BTLx (write and read), cadwork files (read), DXF plans laid under the model.
- **Using parts again:** take parts into other drawings, by the clipboard, from a file or from your own catalogue.
- **Order and views:** assemblies, joined timbers, saved views, hiding, section view, work plane, measuring.
- **AI access:** an AI agent on your computer can work in the drawing through a local MCP server. You switch it on yourself.

## What is still missing

What is missing and what you cannot rely on yet is listed in [This alpha](diese-alpha.md). Read it before you rely on a number from the program. There is no connection to machines, no CNC post-processing and no machine control, and none is planned.

## Contents

| File | What it is about |
|---|---|
| [This alpha](diese-alpha.md) | What is new, what is missing, what to check by hand, how to report a mistake |
| [First steps](erste-schritte.md) | The first ten minutes, starting, window, mouse, command line, undo, saving, getting your work back after a crash |
| [Design](konstruieren.md) | Drawing and changing timbers, points and snapping, work plane, selection, hiding, aids. With a small truss as the example |
| [Joints](verbindungen.md) | Joints, presets, fasteners. The truss gets finished |
| [A carport](carport.md) | Carport and terrace roof with one command; a carport from single timbers up to lists, plan and BTLx |
| [Walls and roofs](waende.md) | Walls, openings, layers, storeys, roofs with dormers and roof layers, U-values |
| [Timber-framed walls](fachwerk.md) | Timber-framed walls of sill, posts, rails, braces and plate, with openings and infill |
| [Windows](fenster.md) | Fitting windows and front doors: frame and opening, gap, place in the wall, reveal, sills, window list |
| [Detail groups](detailgruppen.md) | Building with your own details: corners, windows, element joints, details you drew |
| [Floors](decken.md) | Floors of joists and sheets, stair and chimney, floor and roof |
| [Elements and crane](kran.md) | Elements of walls, floors and roofs: weight, centre of gravity, lifting points, element list, load plan |
| [Stairs](treppen.md) | Stairs, straight, with a landing or winding, steps, strings, railing, limits |
| [Guardrails](umwehrung.md) | Railings around the opening of a stair, on a gallery, a balcony and a terrace |
| [Using parts again](wiederverwenden.md) | Bringing parts into other drawings: clipboard, inserting a drawing, catalogue |
| [Lists](listen.md) | Names, numbers, checks, lists, prices, lists of your own, cutting plan, ordering boards, Excel |
| [Materials](materialien.md) | The list of materials: densities, sections, stock lengths, prices, values for heat and moisture, as a file |
| [Sheets](zeichnungen.md) | Project, firm and title block, part sheets, plans, ground plans and rooms, plans for a building permit |
| [The building permit as plans](bauantrag-plan.md) | Keep the sheets of a permit, order them, write on them, let them follow the house and print them |
| [Exchange](austausch.md) | IFC, STEP, BTLx, DXF, cadwork files |
| [Assemblies and views](baugruppen-ansichten.md) | Assemblies, saved views, section view, display from wireframe to bodies with material, checks |
| [AI access](ki-zugang.md) | The local MCP server for AI agents |
| [Keys](tasten.md) | Table of the keys and the mouse |

## How this manual is written

- **Buttons** stand in quotation marks, the way the program names them, for example “beam”. The word on the button is the one you can type into the command line. If the window is narrow, only the picture is left. The name appears when you rest the mouse on it.
- `Commands` to type are set in typewriter letters. You type them into the command line and press Enter.
- Measures are millimetres. Angles are degrees. Z points up.
- The keys have the names of an English keyboard: Ctrl, Shift, Del.
- The timbers have numbers that the program gives them (for example `#12`). The numbers in the examples are right if you type the examples in this order into a new, empty drawing.
