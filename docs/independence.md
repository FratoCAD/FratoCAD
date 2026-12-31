# Independence

FratoCAD is an independent implementation. It has no connection with any other CAD vendor. Where the name of another product
appears, it describes compatibility only.

These rules apply to every contribution.

## Allowed sources

- Public specifications: BTL/BTLx, IFC, STEP, DXF, SAT where published.
- Public documentation, tutorials, screenshots and videos, read for *what* a function does. Findings are written down in own words,
  with a link; text, pictures and tables are not copied, stored or redrawn.
- Timber engineering standards and trade practice (joint geometry, roof framing).
- Permissively licensed source code, with attribution.
- Data files: samples of a contributor, and files that anyone can download from a public page. They may be examined byte by
  byte to learn the file format. Only what the format is goes into the specs, not the products, drawings, names of persons or
  texts in the files.

## Forbidden sources

- Another product's code, whether leaked, decompiled or disassembled, and its libraries.
- Copies of another product's icons, screenshots, help texts, catalogues, templates and material data, and imitations of its
  artwork, colours or drawn details, also with small changes.
- GPL, LGPL and AGPL sources, even for reading.
- Data obtained by scripting or automating a commercial CAD product.
- Customer projects, unless their owner has agreed.

## Catalogues and material data

- **Tables of the project** ship with the program: strength classes, densities, usual sections and sheet sizes, bolts and screws, from
  standards and other public sources, each with its source.
- **A user's own data** belongs to the user: materials, sections, prices and parts of the workshop. The program may read them on
  the user's machine; they do not enter the repository.
- **Makers' catalogues** (connectors, sheets) ship only if the maker's terms allow it. Otherwise the user loads the file the maker
  offers.

## Specs

What is learned goes into a spec in `docs/specs/` in own words, and the code follows the spec. The same person may write both. A spec
of a file format states for every fact whether it is *published*, *observed* (with the number of files) or *assumed*.

## Sample files

A sample file enters the repository only through a pull request in which its author states that they made it and release it under
MIT OR Apache-2.0. All other samples stay outside; tests that need them read the folder in `FRATOCAD_SAMPLES` and are skipped
without it.

## Name and look

Names, command ids, icons, texts, colours and the drawn design are the project's own.

The arrangement of the window, the mouse buttons and many keys follow what is usual in CAD programs for timber construction, so
that people who change over find their way.
