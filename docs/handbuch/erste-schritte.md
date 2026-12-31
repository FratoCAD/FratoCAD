# Erste Schritte

## Die ersten zehn Minuten

Diese Schritte sind für den ersten Start gedacht. Mit ihnen entsteht ein kleiner Rahmen, verbunden und nummeriert. Die Zeilen genau so abtippen.

1. `fratocad.exe` starten. Das Fenster öffnet mit einer leeren Zeichnung, „Neue Zeichnung“. Beim ersten Mal steht dort ein Hinweis, die Ergebnisse zu prüfen, bevor danach gebaut wird. „Verstanden“ nimmt ihn weg. Tippen lässt sich auch gleich. Beim ersten Start kommen Sprache und Farben von Windows: Deutsch oder Englisch, hell oder dunkel. Unter den vier Karten in der Mitte lässt sich die Sprache wechseln, beides steht auch in den [Einstellungen](#einstellungen).
2. Die Befehlszeile ganz unten ist schon bereit. Dort tippen und Enter drücken:

   ```
   balken 0;0;0 x3000 120x200 name=Schwelle
   ```

   Es entsteht ein Balken, 3000 lang, 120 breit, 200 hoch. In der Statuszeile steht „Balken: 1 neu“. Das Fenster zeigt ihn.
3. Der Pfosten steht auf der Schwelle, 2000 hoch:

   ```
   balken 100;0;200 z2000 100x100 name=Pfosten
   ```

4. Den Pfosten ans andere Ende kopieren. `#2` ist die Nummer des gerade gezeichneten Holzes:

   ```
   kopieren #2 @2700;0;0
   ```

   Die Statuszeile sagt „Kopieren: 1 neu“. Jetzt sind es drei Hölzer.
5. Das Rähm kommt obendrauf:

   ```
   balken 0;0;2200 x3000 120x200 name=Rähm
   ```

   Das Feld „Neue Hölzer“ oben im Fenster hat sich Name und Querschnitt gemerkt, die zuletzt getippt wurden. Ein Balken ohne Angaben heißt jetzt „Rähm“ und ist 120 × 200. Das Feld ändern oder `name=` und den Querschnitt in jeder Zeile angeben.
6. Einen Zapfen vom Pfosten in die Schwelle setzen:

   ```
   zapfen #2 #1
   ```

   Die Statuszeile sagt „Zapfenverbindung: 1 neu“. Die Zahlen sind die Nummern der Hölzer: zuerst der Balken mit dem Zapfen, dann der mit dem Loch. Dasselbe für den zweiten Pfosten: `zapfen #3 #1`<!-- frato: pattern -->.
7. Den Rahmen ansehen. Mit der rechten Maustaste ziehen, dann dreht sich die Ansicht. Das Rad zoomt. Die mittlere Maustaste zieht das Bild. Ein Holz mit links anklicken: Rechts im Fenster stehen seine Maße und seine Verbindungen.
8. Die Teile nummerieren. `nummern`<!-- frato: pattern --> tippen und Enter drücken. Die Befehlszeile fragt, wofür („Produktion“ oder „Bestellung“). Enter noch einmal nimmt „Produktion“. Die Statuszeile sagt „Teile nummerieren: … geändert“. Die Nummern stehen in den Eigenschaften und in den Listen (F4).
9. Strg+Z nimmt einen Fehler zurück, Strg+Y macht den Schritt wieder.
10. Mit Strg+S speichern. Das Programm fragt nach dem Namen, zum Beispiel `Rahmen`. Die Datei heißt `Rahmen.frato`.

Das war der Anfang. Wie es weitergeht, steht in [konstruieren.md](konstruieren.md) (der Binder) und [verbindungen.md](verbindungen.md). Was die Alpha kann und was nicht, steht in [diese-alpha.md](diese-alpha.md).

## Programm starten

`fratocad.exe` starten. Das Fenster öffnet mit einer leeren Zeichnung. Beim Start lässt sich auf Wunsch etwas mitgeben:

| Aufruf | Wirkung |
|---|---|
| `fratocad Dach.frato` | öffnet diese Zeichnung |
| `fratocad --demo` | startet mit vier kleinen Dachbindern zum Ausprobieren |
| `fratocad --german` oder `--english` | Sprache des Fensters |
| `fratocad --light` oder `--dark` | helle oder dunkle Farben |
| `fratocad --size 1280x800` | Größe des Fensters |
| `fratocad --plan plan.dxf` | legt einen DXF-Plan unter das leere Modell, mit `--plan-height 3000` in dieser Höhe |
| `fratocad --graphics dx12` oder `vulkan` | zeichnet dieses eine Mal mit dieser Schnittstelle, siehe [Wenn das Modell schwarz ist](#wenn-das-modell-schwarz-ist-oder-fehlt) |
| `fratocad --help` | zeigt alle Aufrufe |

**Doppelklick auf eine Zeichnung.** Ist FratoCAD installiert, öffnet Windows `.frato`-Dateien damit. Kommt das Programm aus der ZIP-Datei, fragt es beim ersten Start einmal, ob es das eintragen soll. Später geht es in den Einstellungen (Strg+,) in der Zeile „Doppelklick auf .frato“ oder mit dem Befehl `dateityp`. Dort lässt es sich auch zurücknehmen, am besten vor dem Löschen des Ordners. Es gilt nur für den eigenen Benutzer, nicht für andere. Öffnet schon ein anderes Programm diese Dateien, ändert FratoCAD nichts daran. Das Symbol der Dateien wechselt manchmal erst nach dem nächsten Anmelden.

Dateien lassen sich auch auf das Fenster ziehen. Eine `.frato`-Datei öffnet die Zeichnung. Aus einem Plan (`.dxf`, `.2d`) und aus einer cadwork-Datei (`.3d`, `.3dc`) wird eine neue Zeichnung. Eine `.ifc`-Datei fügt ihre Hölzer in die Zeichnung ein, die schon offen ist, ebenso `.btlx`, `.step` und `.stp`; `.fratodetails` bringt Detailgruppen. Solange die neue Zeichnung nicht gespeichert ist, steht im Titel, woher sie kommt: „haus · aus haus.3d“. Beim ersten Speichern schlägt das Programm dann `haus.frato` vor. Andere Endungen lehnt das Programm mit einer Meldung ab.

In einer leeren Zeichnung stehen in der Mitte vier Knöpfe: einen Balken zeichnen, eine Wand zeichnen, ein Beispiel ansehen, üben. Das Beispiel ist der Binder aus diesem Handbuch als eigene Zeichnung. „Einen Balken zeichnen“ fragt nach Anfang, Länge, Richtung und Querschnitt; wie das geht, steht in [konstruieren.md](konstruieren.md) unter „Balken und Rundholz“. Sobald getippt wird oder das erste Teil da ist, sind die Knöpfe weg. Auch das Wort `beispiel` holt das Beispiel. Solange nichts daran geändert wird, ist nichts zu speichern.

**Üben im Programm.** Mit „Üben“ lässt sich Schritt für Schritt etwas bauen: ein Rahmen, ein Carport oder ein kleines Haus. Zum Anfangen eignet sich der Rahmen, er dauert 10 Minuten. Eine Karte links oben im Modell sagt, was als Nächstes kommt, und ein gelber Rahmen zeigt den Knopf dazu. Auch Tippen geht, das Programm merkt selbst, wenn ein Schritt geschafft ist. „Zeig es mir“ führt ihn aus. Aufhören und später weitermachen geht jederzeit. Das Wort `üben` holt die Übungen aus jeder Zeichnung, der Knopf „Hilfe“ rechts oben auch.

![Das Fenster mit dem Demo-Binder](bilder/fenster.png)

## Das Fenster

Das Fenster hat Bereiche um das Modell. Wo sie liegen, lässt sich ändern (siehe unten). Die Namen bleiben.

| Bereich | Was er zeigt |
|---|---|
| **Titelleiste** | Neu, Öffnen (der kleine Pfeil daneben zeigt die zuletzt benutzten Dateien), Speichern, Rückgängig, Wiederherstellen. Der Name der Zeichnung, mit dem Vermerk „nicht gespeichert“, wenn es Änderungen gibt. Rechts: Befehl suchen, Hilfe (Handbuch, Üben, Beispiel, KI-Agenten, neue Versionen, Angaben zum Programm), Schalter für Listen und Eigenschaften, Einstellungen. Solange KI-Agenten hier arbeiten dürfen, steht ihr Zeichen neben der Hilfe. |
| **Neue Hölzer** | Name, Material, Farbe und Querschnitt, die ein neues Holz bekommt, wenn nichts anderes angegeben ist. Die Vorgaben sind 80 × 200 mm und C24. |
| **Werkzeuge** | Die Befehle als Knöpfe, geordnet nach der Arbeit: Konstruieren, Verbinden, Bauteile, Auswerten, Austauschen. Jeder Reiter zeigt die Knöpfe zu seiner Arbeit. Strg+1 bis Strg+5 wechselt zwischen ihnen. In die Befehlszeile lässt sich jeder Befehl tippen, egal welcher Reiter offen ist. |
| **Sicht** | Knöpfe für die Ansicht: Blickrichtung, Darstellung (Drahtmodell bis Körper mit Material), Schnitt, Arbeitsebene und Messen, Zeigen und Ausblenden, gemerkte Ansichten, Auswählen. |
| **Eigenschaften** | Was zu den gewählten Hölzern gehört. Oben der angeklickte Punkt, dann Name, Länge, Breite, Höhe, Material und Farbe, darunter Nummern, Gruppe, Bemerkung und die Verbindungen des Holzes. Die Maße lassen sich gleich hier ändern, siehe [konstruieren.md](konstruieren.md). Wenn nichts gewählt ist, steht dort ein Hinweis. |
| **Listen** | Zwölf Reiter: Hölzer, Stücklisten, Baugruppen, Konstruktionen, Detailgruppen, Katalog, Ansichten, Hilfen, Materialien, Namen, Funde, Meldungen. Was darin steht, sagt [listen.md](listen.md#die-listen-im-fenster). Zuerst ist der Bereich ausgeblendet. Der Schalter ist in der Titelleiste, auf der Tastatur ist es F4. |
| **Maushilfe** | Eine Zeile, die sagt, was die drei Maustasten gerade tun. |
| **Befehlszeile** | Hier werden Befehle getippt. Sie fragt Wert für Wert, was ein Befehl braucht. |
| **Statuszeile** | Anzahl der Hölzer, der gewählten und der ausgeblendeten. Was der letzte Befehl getan hat. Rechts die Schalter für das Fangen und die Lage des Zeigers im Modell (x, y, z in mm). |

Neben jedem Bild steht das Wort des Befehls. Ist dafür zu wenig Platz, bleiben die Knöpfe für jeden Tag, und die übrigen stehen hinter „mehr“ neben dem Namen der Gruppe. Reicht auch das nicht, zeigen die Knöpfe nur Bilder. Unter der Maus erscheinen Name, Taste und Beschreibung. In den Einstellungen (Zahnrad in der Titelleiste) lässt sich unter „Knöpfe“ wählen, ob Bild und Wort, nur das Wort oder nur das Bild zu sehen sind. Die Grenze zwischen Werkzeugen und Eigenschaften lässt sich mit der Maus ziehen. Ein Doppelklick darauf stellt sie zurück.

**Fenster einrichten.** Der Befehl `anordnung` („Fenster einrichten …“, auch über das Zahnrad in der Titelleiste) öffnet ein Fenster, in dem sich Bereiche verschieben, zeigen und verstecken lassen. „Wie geliefert“ stellt den Anfang wieder her. Die Befehlszeile lässt sich nicht verstecken.

**F6** springt der Reihe nach in die Befehlszeile, die Leiste „Nach Attribut“, die Listen, die Eigenschaften und „Neue Hölzer“. Ausgeblendete Bereiche überspringt es.

**Befehl suchen.** Strg+Leertaste (in der Belegung „Befehlszeile“ Strg+K) öffnet eine Liste aller Befehle mit ihrer Beschreibung. Mit jedem getippten Wort wird die Liste kürzer. Enter führt den gewählten Befehl aus.

## Die Maus

Es gibt zwei Belegungen der Maustasten. Das Programm beginnt mit dieser:

| Taste | Kurzer Klick | Ziehen |
|---|---|---|
| Links | wählt das Holz unter dem Zeiger und ersetzt die Auswahl | wählt im Rahmen („Lasso“) |
| Rechts | fügt das Holz der Auswahl hinzu | dreht die Ansicht um den Punkt unter dem Zeiger, neben dem Modell um dessen Mitte |
| Mitte | nimmt das Holz aus der Auswahl | verschiebt die Ansicht |
| Rad | zoomt zum Zeiger | |

Der Befehl `maus` wechselt zur anderen: Links wählt, die Mitte dreht, rechts verschiebt. Einen Rahmen gibt es dort nicht. Die Maushilfe sagt immer, was die Tasten gerade tun.

Solange die Ansicht nicht von Hand bewegt wird, zeigt sie immer das ganze Modell und wächst mit. Ist sie gedreht, verschoben oder gezoomt, bleibt sie, wie sie ist. Nur wenn neue Hölzer überwiegend außerhalb des Bildes liegen, zeigt das Programm wieder alles. Das ganze Modell holen auch `einpassen` oder die Taste >.

Ein Holz muss nicht genau getroffen werden: Zeigt der Fangkreis einen Punkt an ihm, wählt ein Klick daneben dieses Holz. Ein Klick ins Leere hebt die Auswahl auf (links). Beim Lasso gilt:

- Nach rechts gezogen, wählt der Rahmen, was ganz darin liegt. Nach links gezogen, wählt er auch, was er nur berührt. Die Taste W tauscht das beim Ziehen. Strg+W lässt den Tausch stehen.
- Mit gedrückter Umschalttaste fügt das Lasso der Auswahl hinzu.
- Strg+Alt gedrückt: ein freies Vieleck statt des Rahmens.
- Strg+Umschalt gedrückt: eine Linie. Gewählt wird, was die Linie kreuzt.

Wenn ein Befehl nach einem Punkt fragt, setzt der Klick im Modell diesen Punkt. Der Zeiger rastet dabei an Ecken, Kanten, Mitten und Hilfen ein (siehe [konstruieren.md](konstruieren.md)).

## Befehle eintippen

Alles, was hier als Zeile steht, lässt sich einfach lostippen. Einzelne Buchstaben und Ziffern sind auch Tasten für Befehle: Wird nur L getippt, öffnet sich eine Liste. Beim Weitertippen wird ein Wort daraus. Wie das zusammengeht und welche Tasten es gibt, steht in [tasten.md](tasten.md).

Jeder Befehl hat ein Wort, zum Beispiel `balken`. Das Wort steht auf dem Knopf. Es wird in die Befehlszeile getippt. Die deutschen und die englischen Wörter gehen beide, auch für die Namen der Werte: `höhe=2500` und `height=2500` sind dasselbe. Für viele Befehle gehen auch andere Wörter, zum Beispiel `rückgängig` für `zurück` oder `verschieben` für `schieben`. Die üblichen Namen einzelner Hölzer zeichnen einen Balken, der so heißt: `pfette`, `fußpfette`, `mittelpfette`, `firstpfette`, `schwelle`, `rähm`, `riegel`, `zange` (nur ohne Dach, sonst die Zangeneinstellungen), `kehlbalken`, `ständer` und `stiel`. Manche Wörter sagen einen Wert gleich mit: `fensteröffnung` und `tür` sind Öffnungen dieser Art, `satteldach`, `walmdach` und `pultdach` sind Dächer dieser Form, dazu `innenwand`, `außenwand`, `schraube`, `stabdübel`, `gewindestange`, `stirnversatz`, `fersenversatz`, `hakenblatt`, `treppenloch`, `schornstein` und `bestellliste`. Kennt das Programm ein Wort nicht, nennt es die ähnlichsten. Ein Wort, das noch nicht ganz dasteht, ergänzt die Tabulatortaste. Die Pfeiltasten nach oben und unten gehen durch die Vorschläge und durch frühere Befehle.

![Die Befehlszeile mit Vorschlägen](bilder/befehlszeile.png)

Es gibt zwei Wege.

**Weg 1: Der Befehl fragt.** Das Wort allein tippen und Enter drücken. Der Anfang genügt ab zwei Buchstaben, zum Beispiel „bal“ für „balken“: Enter nimmt den Befehl, der in der Liste über der Befehlszeile markiert ist, die Pfeiltasten wählen einen anderen. Löschen, auflösen, speichern, rückgängig machen, eine neue Zeichnung beginnen oder eine andere öffnen: Dafür braucht es das ganze Wort oder mindestens drei Buchstaben, die zu keinem anderen Befehl passen. Die Befehlszeile fragt nach jedem Wert, einer nach dem anderen. Oben erscheint ein Streifen mit einem Feld je Wert. Das aktuelle ist gelb.

1. Den Wert eingeben. Bei Punkten geht stattdessen ein Klick ins Modell. Hölzer werden angeklickt.
2. Enter nimmt den Wert. Ist das Feld leer, übernimmt Enter, was die Befehlszeile anbietet (den Wert vom letzten Mal, die Vorgabe oder das gewählte Holz). Vom letzten Mal bleiben nur Maße neuer Bauteile, etwa Plattendicke, Wandhöhe, Dachneigung und Überstände. Was zu einer Verbindung gehört, zum Beispiel „Nach oben“ beim Zapfen, beginnt jedes Mal wieder mit der Vorgabe.
3. Fehlt nichts mehr, was der Befehl braucht, führt Enter auf dem leeren Feld ihn aus. Auf dem Knopf „Fertig“ steht dann „Enter“. Alles, was noch offen ist, bleibt auf der Vorgabe. Zum Ändern eines dieser Werte mit der Tabulatortaste zum nächsten Feld gehen. Pfeil auf holt den angebotenen Wert zum Ändern ins Feld.
4. Haben nicht alle Felder Platz, steht am Ende des Streifens zum Beispiel „+ 14 weitere“. Ein Klick darauf oder Strg+Pfeil ab öffnet die Liste aller Werte. Den Anfang eines Namens tippen und Enter drücken, dann fragt die Befehlszeile nach diesem Wert. Auch ein Klick auf ein Feld im Streifen führt dorthin. In einer ganzen Zeile schreibt die Liste den Namen hin, etwa `höhe=`.
5. Strg+Enter führt den Befehl auch dann aus, wenn gerade etwas im Feld steht.
6. Esc geht einen Schritt zurück. Am Anfang bricht es den Befehl ab. Dasselbe tun die Knöpfe „Zurück“ und „Abbrechen“ und ein Rechtsklick irgendwo neben dem Modell.
7. Nach einem ausgeführten Befehl bietet die Befehlszeile an, ihn mit Enter noch einmal zu machen („noch einmal: öffnung“).

**Weg 2: Eine ganze Zeile.** Getippt werden das Wort und alle Werte in einer Zeile. Die Werte stehen in der Reihenfolge, in der der Befehl sie fragt.

```
balken -3000;-60;0 3000;-60;0 120x200 name=Zerrbalken material=C24
```

- `name=Zerrbalken` setzt einen Wert, ohne die Reihenfolge zu beachten.
- `_` lässt einen Wert auf der Vorgabe: `balken 0;500;0 x1000 _ 300`<!-- frato: pattern --> macht einen Balken 300 hoch, so breit wie unter „Neue Hölzer“ eingetragen.
- `120x200` füllt Breite und Höhe auf einmal.
- Eine Auswahl, die eine Vorgabe hat, darf übersprungen werden. Eine Zahl, die keine ihrer Möglichkeiten ist, gilt für den nächsten Wert, der eine Zahl nimmt.
- Texte mit Leerzeichen stehen in Anführungszeichen: `group="Binder 1"`.
- Ein Ja-Nein-Wert heißt `ja` oder `nein`: `copy=ja`.
- Fehlt in der Zeile etwas, das der Befehl braucht, fragt die Befehlszeile danach und nennt es beim Namen: „Noch offen: Ende.“ Es lässt sich tippen oder im Modell anklicken.
- Bei Befehlen, die ohne Auswahl für alles gelten, die Hölzer einfach weglassen: `einzelteil blaetter.pdf`<!-- frato: pattern -->, `btlx haus.btlx`<!-- frato: pattern -->, `ständerwerk ständerabstand=500`<!-- frato: pattern -->.

### Punkte

Ein Punkt hat drei Werte, mit Semikolon getrennt: `x;y;z`. Ohne Höhe ist sie null: `wand 0;0 8000;0`<!-- frato: pattern -->. Was schon da ist, behält dabei seine Höhe: Eine Treppe im Obergeschoss rückt mit zwei Werten zur Seite und bleibt oben. Auf den Boden kommt sie nur mit der Null als drittem Wert. Das Komma gehört zur Zahl (`2,5`). Auf `0,0` fragt das Programm zurück: „Meinst du 0;0?“

| Eingabe | Bedeutung |
|---|---|
| `1500;0;200` | der Punkt mit diesen Koordinaten |
| `1500;0` | derselbe Punkt auf der Höhe 0. Wird etwas versetzt, das schon da ist, behält es seine Höhe. |
| `@0;0;500` | 500 nach oben vom vorigen Punkt aus |
| `@4000;0` | 4000 in X-Richtung vom vorigen Punkt aus, auf dessen Höhe |
| `@0;5500;5°` | 5500 in Y-Richtung, waagerecht gemessen, und dabei mit 5° ansteigend: Der Punkt liegt 481,2 höher. Mit `-5°` fällt es. |
| `x2500` | 2500 in X-Richtung vom vorigen Punkt aus |
| `y-300`, `z1200` | ebenso in Y- oder Z-Richtung |
| `n3000` | 3000 vom vorigen Punkt aus, senkrecht zur Arbeitsebene nach vorn. `n-300` geht nach hinten. |
| `2500` | 2500 vom vorigen Punkt aus, in Richtung des Zeigers im Modell. Beim Ende eines neuen Holzes ist es die Länge, und das Programm fragt nach der Richtung, außer der Zeiger hat einen Punkt gefangen. |
| `x` | so weit in X-Richtung, wie der Zeiger im Modell in X liegt |

Fragt ein Befehl nach einer Richtung, genügt eine Achse: `x`, `y`, `z` oder `-y`, mit einer Arbeitsebene auch `n` oder `-n`. Das gilt in einer ganzen Zeile auch dort, wo statt der Richtung ein zweiter Punkt stehen könnte: `bolzen 0;-100;1000 y`<!-- frato: pattern -->.

Der „vorige Punkt“ ist der Punkt, der in demselben Befehl davor angegeben wurde. Bei `balken 0;500;0 x2500`<!-- frato: pattern --> ist das Ende also `2500;500;0`. Die letzten beiden Formen der Tabelle brauchen den Zeiger im Modell und gehen deshalb nicht in einer ganzen Zeile, sondern nur, wenn die Befehlszeile nach dem Punkt fragt. Die Rücktaste nimmt den letzten Punkt zurück, wenn die Befehlszeile Punkte sammelt und nichts getippt ist.

Beim Schieben und Kopieren (`schieben`, `kopieren`) reichen Richtung und Abstand: `schieben z 100`<!-- frato: pattern -->. Geht es in mehrere Richtungen zugleich, wird die Strecke mit `@` angegeben: `schieben @0;0;100`<!-- frato: pattern -->. Auch hier geht die Neigung: `kopieren #1 @0;5500;5°`<!-- frato: pattern --> setzt eine zweite Pfette so viel höher, wie es das Dach auf 5500 braucht.

### Zahlen

Eine Zahl ohne Einheit sind Millimeter. Erlaubt sind `mm`, `cm` und `m`, das Komma oder der Punkt als Dezimalzeichen, Summen und Klammern: `2500+120`, `2,5m`, `2*(1,2m-80)`. Winkel werden in Grad angegeben, mit oder ohne `°`. Intern rechnet das Programm in Millimetern und im Bogenmaß, das zeigt sich nur bei Dateien und am MCP-Server.

### Hölzer angeben

| Eingabe | Bedeutung |
|---|---|
| `#12` | das Holz mit der Nummer 12 |
| `Holz 12` oder `E12` | dasselbe |
| `#1,#4` oder `#1;#4` | die Hölzer 1 und 4 |
| `#1-4` | die Hölzer 1 bis 4 |
| `alle` | alle Hölzer |
| `auswahl` | die gewählten Hölzer |

Eine Zahl ohne `#` ist bei Wänden, Dächern und Konstruktionen deren eigene Nummer: `wandweg 3`<!-- frato: pattern --> löscht die Wand 3, `wandweg #3`<!-- frato: pattern --> die Wand, zu der das Holz 3 gehört. Hölzer werden deshalb am besten immer mit `#` geschrieben.

Ist etwas gewählt und stehen keine Hölzer in der Zeile, arbeitet der Befehl mit der Auswahl. Steht in der Zeile als Erstes `#12`, `alle` oder `auswahl`, gilt das auch dann, wenn etwas anderes gewählt ist.

Die Nummer eines Holzes steht in den Eigenschaften und in der Liste „Hölzer“. Die Meldungen schreiben sie genauso, mit dem Namen dahinter: „#12 Ständer“. Getippt wird nur `#12`. Verbindungen haben eigene Nummern: Zu „Verbindung #7“ passt `ändern #7`<!-- frato: pattern -->.

## Rückgängig machen

Jeder Befehl, der die Zeichnung ändert, ist ein Schritt. Strg+Z nimmt den letzten zurück, Strg+Y macht ihn wieder. In der Befehlszeile heißen die Wörter `zurück`<!-- frato: run --> und `wieder`<!-- frato: run -->, auch `rückgängig` und `wiederherstellen` gehen. Die Statuszeile sagt, was zurückgenommen wurde.

Auswählen, Ausblenden und die Ansicht sind keine Schritte. Sie lassen sich nicht zurücknehmen. Das Ausblenden hat sein eigenes „Vorher“ und „Nachher“.

Ein Befehl, der nicht geht, ändert nichts. Die Meldung sagt, warum. F7 zeigt alle Meldungen noch einmal. Esc auf der leeren Befehlszeile schließt alle, die noch dastehen; ist etwas gewählt oder läuft eine Prüfung, beendet das erste Esc das. Eine Frage mit einem Knopf bleibt, bis sie beantwortet oder mit ihrem Kreuz geschlossen wird. Stehen mehrere da, geht es auch mit „Alle schließen“ an der obersten.

Empfiehlt eine Meldung genau für den eigenen Fall eine Zeile, kann darunter der Knopf „Ausführen“ stehen. Er geht nur mit der Maus und nur, solange die Meldung auf dem Bildschirm steht. Beispiele und Zeilen, die etwas löschen, müssen von Hand getippt werden.

Weiß eine Meldung, wie es weitergeht, hat sie dafür einen Knopf, etwa „Nachziehen“ oder „Umriss holen“. Er tut dasselbe wie der Befehl, der in der Meldung steht, in einem Schritt. Danach steht dort „Erledigt.“, und nach dem Zurücknehmen ist der Knopf wieder da. Wurde die Zeichnung inzwischen anders geändert, sagt die Meldung das statt des Knopfes. Wird die Änderung zurückgenommen, ist der Knopf wieder da. Der Befehl aus der Meldung lässt sich immer noch tippen.

Nennt eine Meldung Hölzer, Verbindungen oder Bauteile, zum Beispiel „#12“ oder „Wand 2“, wählt der Knopf „Zeigen“ sie aus und holt sie ins Bild. An der Zeichnung ändert das nichts. Ohne Maus drückt Alt+Enter den Knopf der neuesten Meldung.

F1 (Befehl `handbuch`) öffnet dieses Handbuch im Browser. Es liegt als `Handbuch.html` neben dem Programm.

## Speichern, Öffnen, Neu

<!-- frato: pattern -->
| Aufgabe | Knopf | Taste | Befehl |
|---|---|---|---|
| Neue Zeichnung | Neu | Strg+N | `neu` |
| Zeichnung öffnen | Öffnen | Strg+O | `öffnen Pfad` |
| Speichern | Speichern | Strg+S | `speichern` |
| Speichern unter einem neuen Namen | | Strg+Umschalt+S | `ablegen` oder `speichern unter` |

```
speichern Rahmen.frato
neu discard=ja
öffnen Rahmen.frato
```

Die Datei heißt `Name.frato`. Beim ersten Speichern fragt das Programm nach dem Namen. Der Pfad kann auch hinter dem Befehl stehen: `speichern C:\Zeichnungen\Dach.frato`<!-- frato: pattern -->.

Steht bei einem Befehl eine Datei ohne Ordner, etwa `stückliste holz.csv`<!-- frato: pattern -->, liegt sie danach neben der Zeichnung. Ist die Zeichnung noch nicht gespeichert, liegt sie in den eigenen Dokumenten. Die Meldung „Gespeichert in“ nennt den ganzen Pfad.

Gibt es ungespeicherte Änderungen beim Neubeginnen, Öffnen oder Schließen des Fensters, fragt das Programm „Änderungen speichern?“ mit „Speichern“, „Nicht speichern“ und „Abbrechen“. Zum Verwerfen der Änderungen ohne Frage: `neu discard=ja`<!-- frato: pattern -->.

Das Programm legt eine Sicherung `Name.frato.bak` daneben, bevor es eine Datei zum ersten Mal seit dem Start überschreibt. Gelingt das nicht, speichert es trotzdem.

**Mit den eigenen Vorgaben beginnen.** Eine Vorlage ist eine gewöhnliche Zeichnung, mit der jede neue anfängt. Darin anlegen, was immer gebraucht wird: Vorgaben für Verbindungen, die Liste der Namen, eigene Felder, Geschosse, ein Achsraster.

1. Die Vorlage zeichnen und speichern, zum Beispiel als `Vorlage.frato`.
2. `vorlage` tippen und die Datei wählen. Oder die Einstellungen (Strg+,) öffnen und unter „Allgemein“ bei „Neue Zeichnungen“ auf „Vorlage wählen …“ klicken.
3. Strg+N beginnt jetzt mit einer Kopie davon. Die Vorlage selbst ändert sich dabei nicht. Projekt, Nummer und Änderungen sind in der neuen Zeichnung leer.

Mit „zurücksetzen“ neben dem Namen dieser Einstellung beginnt eine neue Zeichnung wieder ohne alles. Gibt es die Datei nicht mehr, sagt das Programm es und beginnt leer.

### Nach einem Absturz

Solange es ungespeicherte Änderungen gibt, legt das Programm eine Kopie ab, die erste zehn Sekunden nach der ersten Änderung, dann alle zwei Minuten. Sie liegt nicht neben der Datei, sondern im Ordner `%LOCALAPPDATA%\FratoCAD\recovery`. Speichern oder ein normales Beenden löscht die Kopie.

Antwortet die Grafikkarte nicht mehr, versucht FratoCAD sofort, auch die letzten Änderungen zu sichern. „Neu starten“ öffnet die gesicherte Zeichnung wieder, ohne die Originaldatei zu überschreiben.

Beendet sich das Programm unerwartet, fragt es beim nächsten Start „Arbeit wieder aufnehmen?“ und nennt den Namen und die Zeit der Kopie.

1. „Wiederherstellen“ öffnet die Kopie. Sie gilt als ungespeichert und trägt den Namen der Originaldatei.
2. Die Zeichnung prüfen.
3. Strg+S überschreibt die Originaldatei. War die Zeichnung noch nie gespeichert, fragt das Programm nach dem Namen. Soll sie bleiben, wie sie ist, Strg+Umschalt+S und einen neuen Namen nehmen.
4. „Löschen“ wirft die Kopie weg. „Später“ lässt sie liegen, bis zum nächsten Start.

Sind es mehrere Kopien, fragt das Programm eine nach der anderen. Zwei offene Fenster nehmen sich nie gegenseitig die Kopien weg.

Stürzt das Programm ab, merkt es sich, wo: Zeit, Version, Stelle im Programm und Grafikkarte. Beim nächsten Start fragt es einmal, ob die Notiz angesehen werden soll. Von der Zeichnung steht nichts darin, auch keine Dateinamen. Das Programm verschickt nichts. Wer einen Absturz melden will, kopiert die Notiz mit „Kopieren“ und schickt sie selbst. Die letzten zehn Notizen liegen in `%LOCALAPPDATA%\FratoCAD\crashes`, der Befehl `angaben` zeigt sie wieder.

### Wenn das Modell schwarz ist oder fehlt

Das Programm spricht mit der Grafikkarte über Direct3D 12 oder Vulkan und wählt selbst. Auf manchen Rechnern geht nur eines davon gut.

1. `grafik` eingeben und die andere Schnittstelle wählen, oder „Grafikschnittstelle“ in den Einstellungen (Strg+,) unter „Darstellung“ nehmen.
2. Das Programm beenden und neu starten. Vorher ändert sich nichts.

Ist im Fenster nichts zu lesen, das Programm in der Eingabeaufforderung mit `fratocad --graphics dx12` oder `fratocad --graphics vulkan` starten. Das gilt nur für diesen einen Start. Danach mit `grafik` fest einstellen.

Sagt das Programm beim Start, dass die Muster der Materialien aus sind, ist der letzte Start mit ihnen an der Grafikkarte gescheitert. Das Modell hat dann einfarbige Bauteile, sonst fehlt nichts. Zum erneuten Versuch `grafik` eingeben, eine Schnittstelle wählen, gern dieselbe, und das Programm neu starten. Nach einem neuen Treiber oder einer neuen Programmversion versucht es das Programm von selbst wieder.

Der Befehl `angaben` zeigt Version, Grafikkarte, Treiber und Schnittstelle. „Kopieren“ legt den Text in die Zwischenablage, damit er sich weitergeben lässt.

## Neue Versionen

Einmal am Tag, einige Sekunden nach dem Start, fragt das Programm bei GitHub nach der Liste der veröffentlichten Versionen. Ist eine neuere dabei, nennt eine Meldung rechts Nummer und Datum:

- „Was ist neu“ öffnet die Seite dieser Version im Browser. Dort liegt sie auch zum Herunterladen.
- „Diese Version überspringen“: Das Programm nennt sie und alle älteren nicht mehr von selbst, erst die nächste danach.
- Eine nur geschlossene Meldung kommt an einem anderen Tag wieder.
- Während ein Befehl läuft, ist die Meldung nicht zu sehen.

Von selbst lädt und installiert das Programm nichts. Kam es mit dem Installationsprogramm auf den Rechner, geht es auch gleich hier:

1. „Laden“ holt das Installationsprogramm der neuen Version in der Sprache des Fensters und prüft seine Signatur. Die Meldung zeigt, wie weit es ist; „Anhalten“ bricht ab und löscht, was schon da ist.
2. „Jetzt installieren“ prüft die Datei noch einmal, fragt nach dem Speichern, schließt dieses Fenster und startet das Installationsprogramm. Wer beim Speichern abbricht, arbeitet einfach weiter; installiert wird dann nichts.
3. Andere Fenster von FratoCAD vorher schließen.

Bei der Fassung ohne Installation (zip) führt die Meldung nur zur Seite.

**Was gesendet wird:** beim täglichen Nachsehen nur die Frage nach dieser Liste mit dem Namen „FratoCAD“, ohne Versionsnummer. Erst nach „Laden“ fragt das Programm nach der Signatur und dem Installationsprogramm; beide Adressen nennen die neue Version und die Sprache. Sie kommen von GitHub und dessen Dateiservern. Nichts davon sagt etwas über Benutzer, Rechner oder Zeichnungen. Wie bei jeder Seite im Internet sieht GitHub die Adresse des Anschlusses. Sind mehrere Fenster offen, fragt nur eines nach der Liste. Ohne Netz sagt das Programm nichts und versucht es am nächsten Tag wieder.

**Abschalten:** in den Einstellungen (Strg+,) unter „Über FratoCAD“, „Nach neuen Versionen sehen“, oder mit `versionssuche nein`. Der Befehl `neueversion` sieht sofort nach, auch wenn das abgeschaltet ist, und sagt in jedem Fall, was dabei herauskam. `wasistneu` öffnet die Seite, `versionüberspringen` überspringt die gefundene Version. `versionladen`, `ladenanhalten` und `versioninstallieren` tun dasselbe wie die Knöpfe.

## Einstellungen

Strg+, oder der Befehl `einstellungen` öffnet alles, was für den Benutzer gilt und nicht für eine Zeichnung. Links stehen die Gruppen, rechts die Einstellungen der Gruppe, jede mit einem Satz dazu.

1. **Suchen:** Einfach lostippen, etwa `hell`, `rasten ende` oder `lagerlängen`. Es wird in allen Gruppen gesucht, deutsch und englisch, auch nach dem Wort des Befehls.
2. **Ändern:** Jede Änderung gilt sofort. Ein Feld gilt mit Enter oder sobald es verlassen wird.
3. **Zurück:** Ein blauer Punkt heißt, dass etwas anders ist als üblich. „zurücksetzen“ daneben holt den üblichen Wert, „Diese Seite zurücksetzen …“ unten alle der Gruppe. Dort fragt das Programm vorher.
4. Mit Tab, den Pfeiltasten und der Leertaste geht alles ohne Maus. Esc schließt.

Die ersten beiden Einstellungen sind Sprache und Farben. Bei „wie Windows“ wechseln die Farben mit, wenn Windows zwischen hell und dunkel wechselt. „hell“ und „dunkel“ bleiben. In der Befehlszeile tun das `sprache`<!-- frato: window --> und `farben`<!-- frato: window -->.

Manches hat auch einen Befehl. `lagerlängen 6000 13000` sagt, womit der Zuschnittplan in jeder Zeichnung rechnet, `lagerlängen` ohne Angabe nimmt das zurück. `einstellungsordner` öffnet den Ordner mit den Einstellungen, `lizenzen` die Liste der benutzten Bibliotheken, und `katalogüblich` nimmt für den Katalog wieder den üblichen Ordner.

**Womit Neues beginnt**, wird einmal für alle Zeichnungen eingestellt. Was schon gezeichnet ist, ändert sich dadurch nie. Angaben im Befehl gehen vor.

| Seite | Was sich dort einstellen lässt | Befehl |
|---|---|---|
| Wände, Decken, Dächer | neue Wände: Detailgruppe oder Aufbau, Ständer und Raster | `wandüblich ständerraster=600` |
| | neue Decken: Balken, Balkenabstand, Platte, Material | `deckeüblich balkenabstand=500` |
| | neue Dächer: Sparren, Sparrenabstand, Kerve, Pfetten, Überstände | `dachüblich sparrenabstand=700` |
| | größtes Element: Länge, Breite und Gewicht, beim Teilen von Wänden, Decken oder Dächern | `elementüblich elementbreite=2400` |
| Treppen und Geländer | neue Treppen: Laufbreite, Stufen, Wangen, Handlauf | `treppeüblich laufbreite=1000` |
| | neue Umwehrungen: Höhe, Pfosten, Abstand, Stäbe | `umwehrungüblich pfostenabstand=1200` |
| Carport | Pfosten, Kopfbänder, Pfetten, Sparren | `carportüblich leg=700` |
| Fachwerk | Stiele, Riegel, Streben, Zapfen | `fachwerküblich stielbreite=160` |
| Zeichnen | Material einzelner Hölzer und Platten | `materialüblich holz=C24 platte=ohne` |
| | Dicke einzelner Platten | `platteüblich dicke=22` |
| | Durchmesser einzelner Bolzen, Stabdübel und Schrauben | `bolzenüblich bolzen=12 schraube=6` |
| | Zapfendicke, Zapfenlänge, Spiel und Holznageldurchmesser | `zapfenüblich zapfenlänge=40` |
| | Querschnitt und Schenkellänge einzelner Kopfbänder | `kopfbandüblich breite=80 höhe=100 schenkel=500` |
| | Glas und Sprossen neuer Fenster, Stoß langer Deckenbalken | |
| Listen und Zuschnitt | Lagerlängen, Sägeschnitt, Lkw für den Verladeplan | `lkwarten` |

Zwei Dinge gehen den Einstellungen vor: eine im Befehl genannte Vorgabe und eine Detailgruppe mit eigenen Werten. Es sind übliche Maße, kein statischer Nachweis.

Einzelne Hölzer bekommen im Fenster normalerweise C24, einzelne Platten kein Material. Mit „ohne“ in der
Materialfrage bleibt nur das neue Teil ohne Material. Unter „Zeichnen“ lässt sich das für alle neuen Teile einstellen.
Ein im Streifen „Neue Hölzer“ eingetragenes Material geht vor; das Feld dort leeren, damit wieder die
Einstellung zählt.

Die eingestellte Zapfenlänge gilt am geraden Anschluss und bei Zapfen längs zum Holz. Abgestirnte und
rechtwinklige Zapfen am schrägen Holz bleiben 55 mm tief, sofern keine Tiefe angegeben ist. Carports und
Fachwerkwände haben dafür eigene Einstellungen.

Das Programm merkt sich Sprache, Farben, die Anordnung der Bereiche, die Belegung der Maustasten, die Fangarten, die Darstellung (Drahtmodell bis Körper mit Material), schön oder einfach (Befehl `bild`), ob Seitenansichten parallel sind, was die Knöpfe zeigen, welches Ende sich bei einer neuen Länge bewegt und was bei einem neuen Querschnitt liegen bleibt, die zehn zuletzt benutzten Dateien, die Fenstergröße und die Standardmaße für neue Hölzer. Die Datei liegt in `%APPDATA%\FratoCAD\settings.json`. Ist sie beschädigt, startet das Programm mit den Grundeinstellungen.
