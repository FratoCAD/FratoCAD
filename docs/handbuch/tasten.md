# Tasten und Maus

Die Tasten folgen dem, was viele Zimmerer aus ihrem CAD-Programm gewohnt sind: Ziffern und Buchstaben sind Befehle. 5 schiebt, 6 kopiert, L und noch einmal L zeichnet einen Balken. Wörter lassen sich trotzdem wie immer tippen.

## Buchstaben und Wörter

- Solange kein Befehl läuft und die Befehlszeile leer ist, ist jede Taste eine Taste. Beginnen mehrere Befehle mit ihr, öffnet sich über der Befehlszeile eine Liste, zum Beispiel bei L oder V. Dann die nächste Taste drücken, eine Zeile anklicken oder die Pfeiltasten und Enter nehmen. Esc schließt die Liste, die Rücktaste geht eine Taste zurück.
- Dass ein Wort getippt wird, merkt das Programm nach ein, zwei Buchstaben. Dann steht das Wort in der Befehlszeile, und was die ersten Buchstaben begonnen haben, ist weg. So kommt `dach` an, obwohl D eine Taste ist.
- Könnte ein Buchstabe auch der Anfang eines Worts sein und würde sein Befehl sofort etwas ändern, steht der Befehl in der Liste und wartet auf Enter. So geht es D, wenn Hölzer ausgewählt sind.
- Mit der Leertaste oder einem Klick in die Befehlszeile werden nur Wörter getippt, bis Enter oder Esc.
- Eine gedrückt gehaltene Taste wirkt einmal. Strg+Z, Strg+Y und das Schieben der Schnittansicht wiederholen sich, ebenso Schritte und Blickwechsel mit Alt+Umschalt und einer Pfeiltaste.
- Fragt ein Befehl nach einem Wert, gehören Ziffern und Buchstaben zu diesem Wert. Strg- und Alt-Kürzel sowie F1 bis F12 bleiben aktiv, aber Strg+A markiert dann den Text statt der Hölzer. Auch Strg+Z und Strg+Y wirken auf den Text.

Hinter V zeigt die Liste die Verbindungen. V S nimmt die üblichen Maße, V Alt+S fragt nach allen. Strg+A wählt alles. Ist schon etwas ausgewählt, öffnet Strg+A eine Liste: M wählt dazu, was aus demselben Material ist, L die gleiche Länge und so weiter, Enter wählt alles.

## Tasten ändern

Der Befehl `tasten` (Taste ?) öffnet in den Einstellungen die Seite mit allen Befehlen. Auch das Zahnrad in der Titelleiste führt dorthin, über „Allgemein“ und dann „Tasten“.

1. Den Befehl suchen. Rechts stehen seine Tasten.
2. Auf eine Taste klicken, um sie zu ersetzen, oder auf „+“ für eine weitere.
3. Die neue Taste drücken, auch mehrere nacheinander. Das Programm sagt, welcher Befehl sie bisher hat.
4. Enter übernimmt sie. Der andere Befehl hat sie dann nicht mehr. Esc lässt alles, wie es war.

„zurücksetzen“ gibt einem Befehl seine Tasten wieder, „Diese Seite zurücksetzen …“ unten allen; dort fragt das Programm vorher. Unten auf der Seite bekommt auch ein Befehl mit seinen Werten eine Taste, etwa die Wand mit einer Höhe von 2700. Dort wird dieselbe Zeile eingetragen wie in der Befehlszeile. Versteht der Befehl die Werte später nicht, sagt die Taste das und tut nichts.

Oben auf der Seite wird die Belegung gewählt. „Zimmerer“ ist die übliche. Bei „Befehlszeile“ geht jeder Buchstabe in die Befehlszeile, wie bis Version 0.2. Darunter lassen sich die eigenen Tasten in eine Datei schreiben und auf einem anderen Rechner wieder holen.

Nicht zu vergeben sind Enter, Tab, Leertaste, Rücktaste, Esc und die Pfeiltasten allein, Strg+C, X und V sowie alles mit AltGr. Sie dienen zum Schreiben, oder Windows braucht sie. Strg+C und Strg+V gelten außerhalb von Textfeldern für Teile, siehe [wiederverwenden.md](wiederverwenden.md).

## Belegung „Zimmerer“

<!-- tasten: zimmerer -->

### Ziffern und Buchstaben

| Taste | Wirkung | Befehl |
|---|---|---|
| 1 A | Attribute | `attribute` |
| 1 Q | Querschnitt ändern | `querschnitt` |
| 1 L | Länge | `länge` |
| 1 V | Verbindung ändern | `ändern` |
| 4 | Drehen | `drehen` |
| 5 | Schieben | `schieben` |
| 6 | Kopieren | `kopieren` |
| 7 | Strecken | `strecken` |
| 8 | Balken, wie das ausgewählte Holz | `balken` |
| 9 | Wählen, Vorige Auswahl | `wählen` |
| 0 L | Hilfslinie | `hilfslinie` |
| 0 P | Hilfspunkt | `hilfspunkt` |
| 0 R | Hilfsrechteck | `hilfsrechteck` |
| 0 G | Achsraster | `achsraster` |
| 0 C | Hilfen räumen | `hilfenräumen` |
| K | Hilfspunkt | `hilfspunkt` |
| A L | Hilfslinie | `hilfslinie` |
| A B | Bohrung | `bohren` |
| A T | Bolzen, Schraube, Stabdübel | `bolzen` |
| L L | Balken | `balken` |
| L S | Balken | `balken` |
| L R | Rundholz | `rundholz` |
| L P | Platte | `platte` |
| L D | Balken, wie das ausgewählte Holz | `balken` |
| I W | Wand zeichnen | `wand` |
| I C | Decke erzeugen | `decke` |
| I R | Dach erzeugen | `dach` |
| I O | Öffnung in der Wand | `öffnung` |
| C W | Ausklinken, mit den ausgewählten Hölzern | `ausklinken` |
| C X | Kappen, quer zu X | `kappen` |
| C Y | Kappen, quer zu Y | `kappen` |
| C Z | Kappen, quer zu Z | `kappen` |
| V S | Versatz, Stirnversatz | `versatz` |
| V F | Versatz, Fersenversatz | `versatz` |
| V D | Versatz, Doppelter Versatz | `versatz` |
| V K | Überblattung | `blatt` |
| V T | Überblattung | `blatt` |
| V E | Überblattung | `blatt` |
| V B | Kerve | `kerve` |
| V C | Längsstoß | `stoß` |
| V Alt+S | Versatz, Stirnversatz … | `versatz` |
| V Alt+F | Versatz, Fersenversatz … | `versatz` |
| V Alt+D | Versatz, Doppelter Versatz … | `versatz` |
| V Alt+K | Überblattung … | `blatt` |
| V Alt+T | Überblattung … | `blatt` |
| V Alt+E | Überblattung … | `blatt` |
| D | Verschweißen | `verschweißen` |
| O | Messen | `messen` |
| U | cadwork-Datei einlesen | `cadwork` |
| J | Alles zeigen | `einblenden` |
| Umschalt+O | Kippen | `kippen` |
| Umschalt+A | Wie vorher gezeigt | `vorher` |
| Umschalt+J | Gekoppelte Hölzer als eines | `koppelmodus` |

### Zeichen und einzelne Tasten

| Taste | Wirkung | Befehl |
|---|---|---|
| / | Nur diese zeigen | `freistellen` |
| * | Ausblenden | `ausblenden` |
| Esc | Wählen, Nichts wählen | `wählen` |
| Umschalt+Esc | Wählen, Vorige Auswahl | `wählen` |
| > | Ganzes Modell | `alles` |
| + | Ausschnitt vergrößern | `lupe` |
| . | Auf dieser Fläche arbeiten | `ebene` |
| ? | Tasten … | `tasten` |
| Entf | Löschen | `löschen` |

### Mit Strg

| Taste | Wirkung | Befehl |
|---|---|---|
| Strg+A | Wählen, Alles wählen | `wählen` |
| Strg+A T | Gleiche wählen, Art | `gleiche` |
| Strg+A M | Gleiche wählen, Material | `gleiche` |
| Strg+A N | Gleiche wählen, Name | `gleiche` |
| Strg+A A | Gleiche wählen, Gruppe | `gleiche` |
| Strg+A X | Gleiche wählen, Querschnitt | `gleiche` |
| Strg+A L | Gleiche wählen, Länge | `gleiche` |
| Strg+A P | Gleiche wählen, Positionsnummer | `gleiche` |
| Strg+A K | Gleiche wählen, Berührt die gewählten | `gleiche` |
| Strg+K | Auf Kollisionen prüfen | `kollision` |
| Strg+Leertaste | Befehl suchen | `suchen` |
| Strg+N | Neu | `neu` |
| Strg+O | Öffnen | `öffnen` |
| Strg+S | Speichern | `speichern` |
| Strg+Z | Rückgängig | `zurück` |
| Strg+Y | Wiederherstellen | `wieder` |
| Strg+C | In die Zwischenablage | `merken` |
| Strg+V | Einsetzen | `einsetzen` |
| Strg+1 | Werkzeuge zum Konstruieren | `konstruieren` |
| Strg+2 | Werkzeuge zum Verbinden | `verbinden` |
| Strg+3 | Werkzeuge für Bauteile | `bauteile` |
| Strg+4 | Werkzeuge zum Auswerten | `auswerten` |
| Strg+5 | Werkzeuge zum Austauschen | `austauschen` |
| Strg+Umschalt+S | Speichern unter … | `ablegen` |
| Strg+, | Einstellungen … | `einstellungen` |

### Mit Alt

| Taste | Wirkung | Befehl |
|---|---|---|
| Alt+A | Entlang der Breite | `breitenachse` |
| Alt+S | Entlang der Länge | `längsachse` |
| Alt+D | Entlang der Höhe | `höhenachse` |
| Alt+F | Schräg von oben | `schräg` |
| Alt+Umschalt+X | Von rechts | `rechts` |
| Alt+Umschalt+Y | Von vorne | `vorne` |
| Alt+Umschalt+Z | Von oben | `oben` |
| Alt+H | In der Bildebene arbeiten | `bildebene` |
| Alt+. | Ohne Arbeitsebene | `frei` |
| Alt+W | Nächste Darstellung | `anzeigeart` |
| Alt+E | Ständerwerk der Wände | `ständerwerk` |
| Alt+Umschalt+M | Winkel messen | `winkelmessen` |
| Alt+1 | Von oben | `oben` |
| Alt+2 | Von vorne | `vorne` |
| Alt+3 | Von rechts | `rechts` |
| Alt+4 | Von hinten | `hinten` |
| Alt+5 | Von links | `links` |
| Alt+6 | Von unten | `unten` |
| Alt+0 | Schräg von oben | `schräg` |
| Alt+Bild ab | Schnittansicht tiefer | `einwärts` |
| Alt+Bild auf | Schnittansicht näher | `auswärts` |
| Alt+Umschalt+S | Ohne Schnittansicht | `ungeschnitten` |
| Alt+Umschalt+D | Als Zeichnung | `strichbild` |
| Alt+← | Voriger Blick | `blickzurück` |
| Alt+→ | Nächster Blick | `blickvor` |
| Alt+↑ | Heran an das Ausgewählte | `heran` |
| Alt+M | Messen | `messen` |
| Alt+Umschalt+↑ | Einen Schritt vor | `vorgehen` |
| Alt+Umschalt+↓ | Einen Schritt zurück | `zurückgehen` |
| Alt+Umschalt+← | Nach links blicken | `linksblicken` |
| Alt+Umschalt+→ | Nach rechts blicken | `rechtsblicken` |
| Alt+Enter | Knopf der neuesten Meldung | `antworten` |

### F1 bis F12

| Taste | Wirkung | Befehl |
|---|---|---|
| F5 | Perspektive oder parallel | `parallel` |
| F8 | Schnittansicht | `schnittebene` |
| Umschalt+F8 | Ohne Schnittansicht | `ungeschnitten` |
| F1 | Handbuch | `handbuch` |
| F3 | Eigenschaften ein- und ausblenden | `eigenschaften` |
| F4 | Listen ein- und ausblenden | `listen` |
| F7 | Meldungen nachlesen | `meldungen` |
| F6 | Tastatur in den nächsten Bereich | `weitergehen` |

<!-- tasten: ende -->

## Belegung „Befehlszeile“

Hier gelten die Tasten mit Strg, Alt und F1 bis F12 von oben. Ohne Befehl sind Strg+A samt Folgetasten, Strg+Leertaste, Alt+Umschalt+X, Y und Z, Alt+H, Alt+Punkt, Alt+W, F5, F8 und Umschalt+F8. Anders belegt sind diese:

<!-- tasten: befehlszeile -->

| Taste | Wirkung | Befehl |
|---|---|---|
| Strg+J | Gekoppelte Hölzer als eines | `koppelmodus` |
| Alt+F | Ganzes Modell | `alles` |
| Alt+P | Perspektive oder parallel | `parallel` |
| Alt+D | Nächste Darstellung | `anzeigeart` |
| Alt+E | Auf dieser Fläche arbeiten | `ebene` |
| Alt+B | In der Bildebene arbeiten | `bildebene` |
| Alt+G | Ohne Arbeitsebene | `frei` |
| Alt+S | Schnittansicht | `schnittebene` |
| Alt+A | Auf diese Fläche blicken | `ansehen` |
| Alt+Z | Ausschnitt vergrößern | `lupe` |
| Strg+K | Befehl suchen | `suchen` |

<!-- tasten: ende -->

## Maus im Modell

Es gibt zwei Belegungen. Der Befehl `maus` wechselt zwischen ihnen, und das Programm merkt sich die Wahl. So beginnt es:

| Maus | Wirkung |
|---|---|
| Linksklick | wählt das Holz unter dem Zeiger und ersetzt die Auswahl |
| Rechtsklick | fügt das Holz der Auswahl hinzu |
| Rechtsklick neben dem Modell | ein Schritt zurück, solange ein Befehl fragt, wie Esc |
| Doppelklick | wählt das Holz und setzt den aktiven Punkt genau unter den Zeiger, nicht an die nächste Ecke |
| Mittelklick | nimmt das Holz aus der Auswahl |
| Ziehen mit links | wählt im Rahmen („Lasso“) |
| Ziehen mit rechts | dreht die Ansicht |
| Ziehen mit der Mitte | verschiebt die Ansicht |
| Rad | zoomt zum Zeiger hin |

Alt+↑ füllt die Ansicht mit dem Ausgewählten, beim zweiten Mal mit der angeklickten Fläche, beim dritten Mal geht es zurück. Alt+← geht zu den letzten zehn Stellen zurück, an denen die Ansicht stand, Alt+→ wieder vor. Darstellung, Schnitt und Ausgeblendetes bleiben dabei, wie sie sind.

In der anderen Belegung wählt links, die Mitte dreht und rechts verschiebt. Alt und Ziehen mit links dreht ebenfalls. Mit Strg fügt ein Klick das Holz hinzu oder nimmt es wieder heraus. Einen Rahmen gibt es dort nicht. Die Maushilfe unter dem Modell sagt immer, was gerade gilt.

Nur beim Rechteck zählt die Zugrichtung. Nach rechts gezogen wählt es, was ganz darin liegt. Nach links wählt es auch, was das Rechteck nur berührt. Die Taste W vertauscht das während des Ziehens. Mit Strg+W bleibt die Wahl der Richtung für die nächsten Lassos.

| Beim Ziehen gehalten | Wirkung |
|---|---|
| Umschalt | fügt bei Rechteck und Vieleck zur Auswahl hinzu, nicht bei der Schnittlinie |
| Strg+Alt | Vieleck statt Rechteck |
| Strg+Umschalt | Schnittlinie: wählt, was die gezogene Linie kreuzt |

## In der Befehlszeile

| Taste | Wirkung |
|---|---|
| Enter | gibt die Zeile oder den Wert ein; auf dem leeren Feld: fertig, sobald nichts Nötiges mehr fehlt |
| Strg+Enter | „Fertig“: führt den Befehl aus, auch wenn etwas im Feld steht |
| Esc | Eine Frage zurück, bis zu zehnmal hintereinander; am Anfang oder beim elften Mal bricht der Befehl ab. |
| Umschalt+Esc oder × | Den laufenden Befehl sofort abbrechen. Ohne laufenden Befehl holt Umschalt+Esc die vorige Auswahl. |
| Tab | nimmt den Vorschlag, auch den Namen einer Wand oder eines Fensters; auf dem leeren Feld: weiter zum nächsten Wert |
| Pfeil auf, Pfeil ab | wählt unter den Vorschlägen; Pfeil auf holt sonst den angebotenen Wert zum Ändern ins Feld |
| Strg+Pfeil ab | Liste aller Werte des Befehls; der Anfang eines Namens und Enter führen dorthin |
| Rücktaste | wirft den letzten Punkt weg, wenn die Zeile leer ist |

## Listen

| Taste | Wirkung |
|---|---|
| Pfeiltasten | Zeile wechseln |
| Bild auf, Bild ab | seitenweise |
| Pos1, Ende | erste oder letzte Zeile |
| Leertaste | wählt die Zeile |
| Strg+A | wählt alle Zeilen |
| Umschalt | erweitert die Auswahl |

## Fangen

Das Programm fängt beim Zeichnen in dieser Reihenfolge: Schnittpunkt, Kantenende, Schnittecke, Ecke des Querschnitts, Nullpunkt, Kantenmitte, Flächenmitte, Lot auf Hilfslinien, Punkt auf der Kante, Achslinie, Fläche. Was nahe genug liegt und höher in der Liste steht, gewinnt.

Rechts in der Statuszeile lassen sich die Fangarten einzeln aus- und einschalten. Dasselbe tun die Befehle `ecken`, `mitten`, `kreuzungen`, `lot`, `kanten` und `achsen`. Die Fläche unter dem Zeiger gilt immer.
