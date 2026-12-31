# New versions of the program

Our own words. Public source: the documentation of GitHub for the list of releases of a repository (`GET /repos/{owner}/{repo}/releases`).
Code: `crates/fratocad/src/releases.rs` (what an answer means, without network) and `updates.rs` (asking, commands). `installer.rs` loads and checks.
Nothing below the window knows of the network.

## Asking

- One request, `https://api.github.com/repos/FratoCAD/FratoCAD/releases?per_page=10`, with the headers `Host`, `Accept` and
  `User-Agent: FratoCAD`. No version, no number of the computer, nothing about user or drawing. GitHub sees the address of the connection.
- By itself at most once a day, not earlier than five seconds after the start, in a thread of its own. The time of the attempt counts,
  whatever came of it. Right before it the settings file is read again: whether it is still on, whether another window has looked already, and what was skipped. The time is
  written first; if that fails, or the file cannot be read, nobody looks that day. Two windows can still both look if they do so within a few milliseconds. Only where somebody works: not with `--picture`, `--type` or `--mcp`, not in tests and not with `--profile-folder`.
- Setting "Look for new versions" (`settings.versions`, on at first). `help.versions` asks now, also when the setting is off.
- 20 seconds in all, at most 2 MiB, no redirect is followed. TLS, certificates and proxy are those of Windows.

## What the answer means

- A version is `major.minor.build` within the limits of Windows Installer (255.255.65535), its tag `v` and the version. Alphas count, drafts do not.
- An entry without such a tag or without a whole time like `2027-01-14T05:13:00Z` does not count, nor one whose `draft` or `prerelease` is no flag. If no entry of a list makes sense, or it is no list, the answer is strange.
- Only version and day are taken from it. The address of the page is made in the program from the version; no address, name or text of the answer is opened or shown.
- No connection, not found, limit reached, strange answer: silence, but for `help.versions`, which says it.

## Telling

- One remark with version and date, "What is new" (`help.news`, opens the page of the release) and "Skip this version"
  (`help.skip_version`). Nothing up to the highest skipped version is told unless somebody asks; a closed remark comes back on another day.
- There is one such remark at a time: what a later look brings replaces it, and "no newer version" takes it away. Each button carries the version it shows and does nothing but say so
  if that is not on offer any more. While a command runs the remark is hidden, and none comes or changes.
- What is loaded belongs to the version on offer: another offer stops the load and forgets the installer. The buttons for loading and installing also carry the language.
- The program loads and installs nothing by itself.

## Loading

- Only if the program is exactly `%LOCALAPPDATA%\Programs\FratoCAD\fratocad.exe`, the file that the installer puts there (a copy below that folder is not), knows a key, and the list names the installer
  in the language of the window: name `FratoCAD-<version>-<de|en>.msi`, exactly the address that the program makes itself, 1 byte to 400 MiB. Else the page only.
- **Key:** `KEY` in `installer.rs`, the public key of minisign (Ed25519) in base64. The secret key lies outside the repository. If the key
  ever changes, installed copies refuse what is signed with the new one, and that version has to be fetched from the page once.
- Beside each installer lies `<name>.minisig`, at most 4 KiB. Its trusted comment is exactly the name of the file: `minisign -S -t FratoCAD-0.9.0-de.msi -m FratoCAD-0.9.0-de.msi`.
  The signature covers it, so an older installer does not pass for a newer one, nor the English for the German.
- At most three redirects, only to `github.com/FratoCAD/FratoCAD/releases/download/`, `release-assets.githubusercontent.com` and `objects.githubusercontent.com`, only `https`.
- The file goes to `%LOCALAPPDATA%\FratoCAD\updates` as `<name>.<6 letters or digits>.part`. It gets its name only when the size is that of the list and the signature is right; with every failure it is deleted.
- With the next look at the versions, parts that nobody has open and installers older than a day are deleted there. Only files whose whole name is one of these two count as ours.
- `help.stop_loading` stops, and so does closing the window: looked at before every request, while reading, and before the file gets its name.
- `help.install_version` checks the signature once more, in a thread. From then on the file stays open so that others may read it but neither write, rename nor delete it, until
  the installer was started. Then the program asks to save, closes the window and starts `msiexec /i` with this very file, which needs no administrator rights. If somebody cancels the
  closing, the file is let go and nothing is started, also not when the window is closed later.
- Once it is decided that the window closes, agents are refused. Right before it closes the program looks once more for changes that are not saved, and asks again if there are any.

A build with debug assertions takes another address for the list from `FRATOCAD_RELEASES` (installers lie below it) and a key from `FRATOCAD_KEY`, for trials with a server on the
same computer; it prints the file instead of starting it. A release does not know these variables.
