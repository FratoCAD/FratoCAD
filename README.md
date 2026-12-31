<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/header-dark.svg">
  <img src="docs/brand/header-light.svg" alt="FratoCAD: open-source 3D CAD for timber construction">
</picture>
</h1>

[Deutsch](README.de.md) · [Download](https://github.com/FratoCAD/FratoCAD/releases) · [Manual](docs/handbuch/en/index.md) · [Roadmap](ROADMAP.md)

![A timber house in the FratoCAD window, the roof partly open](docs/screenshots/house-en.jpg)

FratoCAD is made for carpentry and timber building. Walls, floors, roofs and their joints are drawn as one 3D model, and
part lists, part sheets and plans come from it.

> **This is an alpha.** Mistakes are to be expected, and copies of drawings are advisable. FratoCAD is a planning aid.

## Installation

The newest version is under [Releases](https://github.com/FratoCAD/FratoCAD/releases):

- **Installer:** the file ending in `-en.msi` (English) or `-de.msi` (German). No administrator rights needed.
- **Without installing:** unpack `-portable.zip` and start `fratocad.exe`.

The files carry no Windows certificate yet, so Windows may warn of an unknown publisher. Once a day the program asks
GitHub whether there is a new version; nothing about the user or a drawing is sent, and the settings switch it
off. The installed program loads a new version on a click and first checks that the project has signed it. The manual begins
with [First steps](docs/handbuch/en/erste-schritte.md).

## Features

<table>
<tr>
<td width="50%"><a href="docs/screenshots/frame.jpg"><img src="docs/screenshots/frame.jpg" alt="The frame: walls, floor, roof and dormer"></a><br>The frame: walls, floor, roof and dormer</td>
<td width="50%"><a href="docs/screenshots/rafter.jpg"><img src="docs/screenshots/rafter.jpg" alt="Rafters with birdsmouths on the eaves purlin"></a><br>Rafters with birdsmouths on the eaves purlin</td>
</tr>
<tr>
<td width="50%"><a href="docs/screenshots/list-en.jpg"><img src="docs/screenshots/list-en.jpg" alt="Every timber in the list and in the model"></a><br>Every timber in the list and in the model</td>
<td width="50%"><a href="docs/screenshots/permit.png"><img src="docs/screenshots/permit.png" alt="Elevations for the building permit, from the model (German sheet)"></a><br>Elevations for the building permit, from the model (German sheet)</td>
</tr>
</table>

- **Timbers and joints** that stay editable: beams, panels and steel beams, with tenons, laps, birdsmouths, dovetails,
  splices, bores, bolts, screws and steel plates.
- **Whole building parts** that can be changed later: walls, timber-framed walls, floors, stairs, roofs with dormers,
  carports and windows.
- **Rebuilding:** existing, demolished and new parts, marked in the ground plans and the plans for a permit.
- **Lists:** part numbers, part lists, cutting plans and prices, also as Excel files.
- **Drawings:** part sheets, plans of assemblies, ground plans and plans for a building permit as PDF, SVG or DXF.
- **Elements for the crane** with weight and centre of gravity, and a load plan for the lorry (experimental).
- **German and English,** in the window and in the manual.

## Limits

- **It does no structural analysis.** The sizes it proposes are usual values and no proof.
- **Lifting points and load plans are experimental.** They are proposals and do not show that anything holds.
- **It runs on Windows only.**
- **A drawing saved with a newer version** may not open in an older one.

What is new and what is missing stands in the manual under [This alpha](docs/handbuch/en/diese-alpha.md).

## Files of other programs

| Format | Reads | Writes |
|---|---|---|
| IFC, STEP, BTLx | yes | yes |
| DXF | yes, as a plan under the model | sheets and plans |
| GLB, STL | no | yes |

Not everything in a file arrives. After reading, the program lists what is missing; a comparison with the original is advisable.
The BTLx files that FratoCAD writes have not been tried with another program or on a machine yet. All formats and
their limits are in the manual: [Exchange](docs/handbuch/en/austausch.md).

## AI access (MCP)

Built-in MCP server for simple use with Claude, Codex and others:

- **In the open window:** switch the access on with the command `agents`.
- **Without a window:** `claude mcp add fratocad -- fratocad.exe --mcp --folder C:\Projects\Roof`

Setup and limits: [AI agents](docs/handbuch/en/ki-zugang.md) in the manual.

## Building from source

With [Rust](https://rustup.rs) and the Visual Studio Build Tools (C++):

```
cargo run --release -p fratocad -- --demo
```

The first build takes a while, because it includes the geometry kernel.

## Taking part

Mistakes and wishes are collected as [issues](https://github.com/FratoCAD/FratoCAD/issues/new/choose).
[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, check and contribute, [SECURITY.md](SECURITY.md) how to
report a security problem.

## How it is made

FratoCAD is developed largely by AI agents under human direction. The code is checked by tests and reviews.

It is an independent implementation, not affiliated with, sponsored by or endorsed by any other CAD vendor. Product names
are trademarks of their owners and are used only to describe compatibility.

## Licence

MIT OR Apache-2.0, at the choice of the user ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
