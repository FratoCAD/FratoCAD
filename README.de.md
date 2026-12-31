<h1>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/header-dark.svg">
  <img src="docs/brand/header-light.svg" alt="FratoCAD: quelloffenes 3D-CAD für den Holzbau">
</picture>
</h1>

**Quelloffenes 3D-CAD für den Holzbau. Läuft direkt unter Windows, geschrieben in Rust.**

[English](README.md) · [Laden](https://github.com/FratoCAD/FratoCAD/releases) · [Handbuch](docs/handbuch/index.md)

![Ein Holzhaus im Fenster von FratoCAD, das Dach teilweise offen](docs/screenshots/house-de.jpg)

FratoCAD ist für Zimmerei und Holzbau gemacht. Wände, Decken, Dächer und ihre Verbindungen entstehen als ein 3D-Modell,
Stücklisten, Einzelteilzeichnungen und Pläne kommen daraus.

> **Das ist eine Alpha.** Mit Fehlern ist zu rechnen, Kopien der Zeichnungen sind ratsam. FratoCAD ist eine Planungshilfe.

## Installation

Die neueste Fassung liegt unter [Releases](https://github.com/FratoCAD/FratoCAD/releases):

- **Mit Installation:** die Datei mit `-de.msi` am Ende. Administratorrechte sind nicht nötig.
- **Ohne Installation:** `-portable.zip` entpacken und `fratocad.exe` starten.

Die Dateien haben noch kein Windows-Zertifikat, deshalb warnt Windows vielleicht vor einem unbekannten Herausgeber. Das
Programm sieht einmal am Tag bei GitHub nach, ob es eine neue Version gibt. Dabei wird nichts über Benutzer oder Zeichnungen
übertragen, und in den Einstellungen lässt es sich ausschalten. Das installierte Programm lädt eine neue Version
auf einen Klick und prüft vorher, ob das Projekt sie unterschrieben hat. Das Handbuch beginnt mit [Erste Schritte](docs/handbuch/erste-schritte.md).

## So sieht es aus

<table>
<tr>
<td width="50%"><a href="docs/screenshots/frame.jpg"><img src="docs/screenshots/frame.jpg" alt="Das Tragwerk: Wände, Decke, Dach und Gaube"></a><br>Das Tragwerk: Wände, Decke, Dach und Gaube</td>
<td width="50%"><a href="docs/screenshots/rafter.jpg"><img src="docs/screenshots/rafter.jpg" alt="Sparren mit Kerve auf der Fußpfette"></a><br>Sparren mit Kerve auf der Fußpfette</td>
</tr>
<tr>
<td width="50%"><a href="docs/screenshots/list-de.jpg"><img src="docs/screenshots/list-de.jpg" alt="Jedes Holz in der Liste und im Modell"></a><br>Jedes Holz in der Liste und im Modell</td>
<td width="50%"><a href="docs/screenshots/permit.png"><img src="docs/screenshots/permit.png" alt="Ansichten für den Bauantrag, aus dem Modell"></a><br>Ansichten für den Bauantrag, aus dem Modell</td>
</tr>
</table>

## Grenzen

- **Keine Statik.** Vorgeschlagene Querschnitte sind übliche Werte und kein Nachweis.
- **Anschlagpunkte und Ladepläne sind experimentell.** Es sind Vorschläge; sie zeigen nicht, dass etwas hält.
- **Nur Windows.**

Was neu ist und was fehlt, steht im Handbuch unter [Diese Alpha](docs/handbuch/diese-alpha.md). Was das Programm kann und
welche Dateien es liest, steht ausführlich im [englischen README](README.md).

## KI-Anbindung (MCP)

Integrierter MCP-Server für die einfache Verwendung mit Claude, Codex und weiteren:

- **Im offenen Fenster:** Zugang mit dem Befehl `agenten` einschalten.
- **Ohne Fenster:** `claude mcp add fratocad -- fratocad.exe --mcp --folder C:\Projekte\Dach`

Einrichtung und Grenzen: [KI-Agenten](docs/handbuch/ki-zugang.md) im Handbuch.

## Fehler und Wünsche

Fehler und Wünsche werden als [Issues](https://github.com/FratoCAD/FratoCAD/issues/new/choose) gesammelt.

## Wie es entsteht

FratoCAD wird weitgehend von KI-Agenten unter menschlicher Leitung entwickelt; Tests und Prüfungen sichern den Code ab. Es
ist eine eigenständige Umsetzung ohne Verbindung zu anderen CAD-Herstellern.

Bauen und mitarbeiten: [CONTRIBUTING.md](CONTRIBUTING.md). Sicherheitslücken melden: [SECURITY.md](SECURITY.md) (beide englisch).

Lizenz: MIT oder Apache-2.0, nach Wahl ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
