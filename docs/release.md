# Release: from source to a double-click

Build locally without GitHub Actions or a paid certificate. The build needs only Rust
and the Visual Studio Build Tools (their `rc.exe` puts icon, version and
manifest into the exe). The tool is the crate `crates/xtask`; it is not shipped.

## Before a release

1. Set the version in one place: `workspace.package.version` in `Cargo.toml`. The exe's
   properties, the ZIP name, the MSI product version and `README.txt` take it from there. The MSI
   needs `major.minor.build` with at most 255.255.65535; anything else stops the build.
2. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, and once more with `--release`: the tests then see what the compiler does to the program people get.
   `.cargo/config.toml` switches off one step of LLVM that reckoned wrong there. `package` passes that flag itself, and the
   build script of `fratocad` stops an optimised build without it.
3. `cargo run -p xtask -- licenses`. Fails if a crate in the program has a licence outside the
   allowed list (`ALLOWED` in `crates/xtask/src/notices.rs`: MIT, Apache-2.0, BSD, Zlib, MPL-2.0 as
   in `CONTRIBUTING.md`, plus ISC, 0BSD, MIT-0, Unlicense, CC0-1.0, BSL-1.0 which are as permissive,
   the font licences OFL-1.1 and Ubuntu-font-1.0, and the Unicode data licences). `A OR B` passes
   if one side is allowed, `A AND B` only if both are. Changing the list needs a decision, not
   just an edit. `package` runs this check itself first. `package` and `notices` also stop when a crate
   in the program holds a font whose licence text is not certain, or when terms that stand only in a source
   file (`HEADS` in the same place) are not found there any more; the message names crate and file.

## Build

```
cargo run --release -p xtask -- package
```

Result in `<target>/package/` (the target folder of cargo):

| File | What it is |
|---|---|
| `FratoCAD-<version>-portable.zip` | one folder: `fratocad.exe`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `THIRD-PARTY-NOTICES.txt`, `README.txt` (German and English), `Handbuch.html`, `Manual.html` |
| `FratoCAD-<version>-de.msi`, `-en.msi` | installer for the current user, one per language |

The compiler writes the folders of the machine that builds into the program, for messages after a crash.
`package` replaces them by `cargo/…` and `fratocad/…` and stops if the home folder is still named.

The library of Visual C++ is built into the program (`+crt-static`), because a new Windows does not have
`VCRUNTIME140.dll`. `package` stops if the program asks for it or for another file of that library. A program from a plain `cargo build` still does.

Other commands: `xtask icons` draws `fratocad.ico`, `frato-file.ico`, the PNG sizes and
`window-icon.rgba` from the two SVG masters in `crates/fratocad/assets` and a preview sheet in
`<target>/package/icon-preview.png` (the results are committed, so a normal build needs no
tool); `xtask notices [file]` writes the third-party notices alone.

## Sign and publish

1. The key owner signs both final installers with minisign. Run from the package folder.
   The trusted comment must match the installer file name exactly, without a path.
   For example, for 0.9.0:

   ```
   minisign -S -t FratoCAD-0.9.0-de.msi -m FratoCAD-0.9.0-de.msi
   minisign -S -t FratoCAD-0.9.0-en.msi -m FratoCAD-0.9.0-en.msi
   ```

2. Create one draft release. Attach both installers, the matching `<installer>.minisig`
   files (including `.msi` before `.minisig`), the portable ZIP and the sample drawings ZIP.
3. Check the names and publish only when all files are present. Otherwise FratoCAD can
   announce an update that it cannot install: it needs the signature to verify the download.

## What the installer does

- No administrator rights. Files go to `%LOCALAPPDATA%\Programs\FratoCAD`.
- Start menu entries "FratoCAD" and, for the manual in the language of the package, "FratoCAD Handbuch" or "FratoCAD Manual" (per user).
- The file type `.frato` for the current user: icon, "Open with FratoCAD" (German: "Mit FratoCAD
  öffnen") and an entry in the "Open with" list. All under `HKCU\Software\Classes`.
- An entry in Windows Settings, Apps, for uninstalling. Uninstalling removes the files, the
  shortcut and the registry entries. Files the program writes elsewhere (settings) stay.
- Upgrade: installing a newer version removes the old one first (major upgrade, same upgrade code
  for all versions and both languages). Installing an older version over a newer one is refused with
  a message. The German and the English package replace each other, also at the same version.
  Every file is written, whatever is there (`REINSTALLMODE=amus`). Without that an upgrade left no
  `fratocad.exe` behind: up to 0.6.0 the packages have this fault. Whoever upgraded with one of them removes
  FratoCAD in Apps and installs it again, or installs the next release. Settings and drawings stay: the tables
  name only the files of the package and its own registry entries for removal. This advice belongs in the
  release notes. Installing the same package once more is not enough to rely on; nobody has tried it.
- A package with other contents is another product for Windows, also at the same version: product code and
  package code come from the contents. Built again after a change, it replaces the older build, as one language
  replaces the other. The same contents keep their codes.
- No dialog and no folder choice: Windows shows its own progress window only.

`xtask package` reads each MSI back after writing it and checks that the tables belong together
(every reference leads somewhere, the cabinet holds the files of the `File` table).

## Trying the installer

```
cargo run --release -p xtask -- package --trial --version 0.9.1 --version 0.9.2 --version 0.9.3
powershell -ExecutionPolicy Bypass -File tools\try-installer.ps1 -Packages <target>\package-trial
```

A trial package comes from the same code, but is called `FratoCAD-Probe`, has codes and a folder of its own and
enters its file type below `HKCU\Software\FratoCAD-Probe\Classes`, where Windows does not look. A real FratoCAD
and the real file type stay as they are; `xtask` refuses to write a trial package that reaches for them. Start the
trial program only through the script: on its own it uses the real settings and may offer to enter the real file type. The script
installs, upgrades, refuses the older version, changes the language, repairs, upgrades under a running program and
uninstalls, compares files, start menu, registry and list of apps after each step, and removes the trial in the
end. Run it before a release whenever the installer changed, in the session of a normal user: over a network logon
without administrator rights Windows does not let anybody at the installer service (error 1601), and with them it
is not what a user has. `-Until 1` ends after the first step.

While the program runs, a silent upgrade ends without an error. A window with unsaved work does not close when
Windows asks for it; the copy for recovery stays in any case. In the run the old program went on until it was closed, and its
file is removed at the next start of Windows. But it ran on a desktop that nobody sees, where Windows does not reach the
window. A visible one with nothing unsaved is probably closed; that has not been tried.

## What Windows shows without a Windows certificate

The minisign signatures are for FratoCAD, not for Windows.

- Downloaded ZIP or MSI: SmartScreen says "Windows protected your PC" with "Unknown publisher".
  The user clicks "More info", then "Run anyway". The same for `fratocad.exe` after unzipping.
  Removing the "Mark of the Web" (file properties, "Unblock") avoids it for the ZIP.
- On Windows 11, Smart App Control can block the unsigned installer or program. Unlike
  SmartScreen, it offers no “Run anyway” and no exception for an individual program.
- MSI: the installer dialog shows "Unknown publisher" in the elevation prompt only for
  per-machine installs; ours is per user and shows no prompt.
- Some virus scanners are more suspicious of unsigned, rarely downloaded programs. A Windows
  certificate that SmartScreen trusts costs money, which is out of scope.

## Open

- Only on a fresh Windows, by a person, because the trial runs on a PC with developer tools and leaves the real
  file type alone:

  | What | What could go wrong | Judged another way |
  |---|---|---|
  | No Visual C++ library | the program does not start | yes: the list of libraries that `fratocad.exe` asks for holds only parts of Windows 10 and 11 since it is built in |
  | No graphics driver, or a virtual PC | no window, or a very slow one | partly: `--graphics` chooses the interface, but not a missing driver |
  | User name with an umlaut or a blank | installation or settings fail | partly: the program runs, saves and opens in such a folder; the installer was not tried with such a user |
  | SmartScreen and "Unknown publisher" | the user finds no way on, or a virus scanner removes the file | no: it depends on the download and on Microsoft |
  | Double click on a `.frato` file, icon, "Open with" | another program opens, or the icon is missing | partly: keys and values are compared under the trial's key, Windows does not act on them there |
  | Another program had `.frato` before | Windows keeps the user's old choice, or uninstalling leaves the ending without a program | no |
  | Upgrade by double click while the program runs | Windows asks to close it, and a user does not know what to choose | partly: tried without a window only; the package has no dialog of its own for it |
  | Second user of the same PC | sees the entry in Apps, but has no program | no: Windows keeps the entry in the list for the whole PC, also for a package of one user |
- No dialog sequence (licence page, folder choice) and no "Start FratoCAD" button at the end.
- `fratocad --version` does not exist: the release exe is a Windows GUI program without a console,
  so a line on standard output would go nowhere. The version is in the exe's properties.
