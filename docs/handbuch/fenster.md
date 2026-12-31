# Fenster und Haustüren

Die Knöpfe stehen im Reiter „Bauteile“ der Werkzeuge, in der Gruppe „Fenster“.

Das Fenster selbst kommt vom Tischler. Das Programm baut es in die Wand ein: Es macht die Öffnung im Ständerwerk, hält die Fugen frei, lässt die Schichten der Wand am Rahmen enden und setzt Laibungsbretter, Fensterbänke, Keilbrett und Tragklötze. Das Fenster gehört zu seiner Öffnung. Wird die Wand oder die Öffnung geändert, folgen alle Teile.

![Ein Fenster in einer Außenwand, in der Mitte aufgeschnitten](bilder/fenster-einbau.png)

## Ein Fenster einbauen

Knopf „fenster“, Befehl `fenster Stelle`<!-- frato: pattern -->. Auf die Wand klicken und Enter drücken. Mehr braucht es nicht: Es entsteht eine Öffnung von 1200 × 1200 mit 900 Brüstung und darin ein Fenster. Bei einem Klick in eine Öffnung, die schon da ist, kommt das Fenster dort hinein.

Das Beispiel beginnt in einer neuen Zeichnung mit einer Außenwand von 5 m:

<!-- frato: drawing haus expect 2 elements=55 -->
```
wand 0;0 5000;0
fenster 1 1500
```

Das Programm rechnet: Öffnung 1200 × 1200, Fuge seitlich und oben 15, unten 30, also Rahmen **1170 × 1155**. Die Außenseite des Rahmens liegt bündig mit den Ständern.

Weitere Beispiele für eine lange Wand, in der schon drei leere Öffnungen sind:

<!-- frato: drawing beispiele table 2 given wand 0;0 16000;0 | fensteröffnung 1 9000 | fensteröffnung 1 11000 | fensteröffnung 1 13000 -->
| Aufgabe | Eingabe |
|---|---|
| Fenster an der Stelle 1500 | `fenster 1500;0` |
| Fenster in Wand 1, 3500 vom Wandanfang, Öffnung 1200 breit und 1000 hoch | `fenster 1 3500 1200 1000` |
| Fenster nach Bestellmaß, der Rahmen ist 1010 × 1260 | `fenster 1 5500 rahmenbreite=1010 rahmenhöhe=1260` |
| Zweiflügelig, Bänder rechts | `fenster 1 7000 flügel=2 bänder=right` |
| Fenster in die Öffnung 2 | `fenster öffnung=2` |
| In alle Fensteröffnungen, die noch leer sind | `fenster alle` |

Eine **Haustür** wird genauso eingebaut: erst die Türöffnung, dann die Tür hinein. In der Wand vom ersten Beispiel ist das die Öffnung 2:

<!-- frato: drawing haus -->
```
tür 1 3500
fenster öffnung=2
```

`tür alle`<!-- frato: pattern --> baut in jede leere Türöffnung eine Tür ein, wie `fenster alle` bei den Fenstern.

`breite` und `höhe` sind immer die **Öffnung** zwischen den Hölzern, `rahmenbreite` und `rahmenhöhe` immer der **Rahmen**, wie er auf der Bestellung steht. Rahmen sind 200 bis 6000 breit und hoch. Für Schiebe- und Hebeschiebefenster sind mindestens 600 Breite nötig. Nur die Öffnung ohne Fenster entsteht mit `öffnung` oder `fensteröffnung`. Zeichnungen aus älteren Fassungen haben leere Öffnungen. `fenster alle`<!-- frato: pattern --> stattet sie auf einmal aus. Ist eine davon zu klein, bleibt sie leer, und eine Meldung nennt Wand, Öffnung und Grund.

Steht in der Öffnung ein Pfosten oder ein Kämpfer aus der eigenen [Detailgruppe](detailgruppen.md#ein-detail-selbst-zeichnen), dann kommt in jedes Feld ein eigenes Fenster, mit eigenen Fugen und in der Größe seines Feldes. In der Liste für den Tischler stehen gleiche in einer Zeile mit der Anzahl. Sollen sie breiter oder höher werden, die Öffnung ändern. In einer Türöffnung steht die Tür im breitesten Feld, das am Boden oder auf einer Schwelle beginnt, und jedes andere bekommt ein festes Fenster. Soll ein Seitenteil aufgehen, dort die Öffnungsart umstellen. Ein Feld unter 200 bleibt offen, und eine Meldung nennt es.

Das bestellte Fenster wird mit diesen Werten beschrieben:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `rahmendicke` | Rahmendicke | 78 |
| `flügel` | Flügel, 1 oder 2 | 1 |
| `öffnet` | `tilt_turn` Dreh-Kipp, `turn` Drehen, `tilt` Kippen, `fixed` fest, `slide` Schieben, `lift_slide` Hebeschieben | `tilt_turn` |
| `bänder` | Bänder `left` oder `right`, **von innen gesehen**. Beim Schieben ist es der Flügel, der sich bewegt | `left` |
| `schwelle` | flache Schwelle statt des unteren Rahmens, 10 bis 100 hoch, 0 heißt keine | |
| `sprossen` | Sprossen in jedem Flügel | keine |
| `sprossenbreite`, `sprossenart` | Breite der Sprossen, und ob sie aufgeklebt sind (`glued`) oder das Glas teilen (`dividing`) | 25, `glued` |
| `glas`, `ug`, `uw` | Glas als Text, U-Wert des Glases und des Fensters in W/(m²K) | |
| `sicherheitsglas` | `ja` schreibt „Sicherheitsglas“ in die Bestellung | nein |
| `farbe_außen`, `farbe_innen` | Farbe außen und innen als Text | |
| `material` | Material des Rahmens | Holz |
| `bemerkung` | Bemerkung für die Bestellung | |

Zwei Flügel treffen sich in der Mitte ohne Pfosten. Das ist ein Stulpfenster, einen eigenen Wert braucht es dafür nicht.

## Schieben, Schwelle und Sprossen

Ein **Schiebefenster** hat immer zwei Flügel: Der feste steht außen, der andere schiebt innen an ihm vorbei. `bänder` sagt, welcher sich bewegt. `lift_slide` ist genauso gezeichnet, nur in der Bestellung steht „Hebeschieben“.

In einer Türöffnung wird daraus eine **Terrassentür** mit Scheiben und einer flachen Schwelle von 20. Soll eine Terrassentür aufgehen wie eine Haustür, genügt es, die Schwelle anzugeben. Eine Schiebetür, die auf eine andere Öffnungsart umgestellt wird, behält Scheiben und Schwelle; erst `schwelle=0` macht aus ihr eine Haustür.

Das Beispiel beginnt mit einer neuen Wand von 9 m. Die Tür ist Fenster 1:

<!-- frato: drawing terrasse -->
```
wand 0;0 9000;0
tür 1 500 3030 2215
fenster öffnung=1 öffnet=slide bänder=right
fenster 1 5000 sprossen=2x3 sprossenart=dividing
```

Der Rahmen der Tür ist **3000 × 2200**. Dazwischen sind 3000 − 2 × 70 = 2860 frei. Die Flügel überdecken sich in der Mitte um 75, also ist jeder (2860 + 75) / 2 − 8 = **1459,5** breit. Das Fenster hat eine Scheibenfläche von 872 × 857. Mit Sprossen von 25 bleiben 2 × 3 Felder von **423,5 × 269**.

<!-- frato: drawing terrasse table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Der linke Flügel soll schieben | `fensterdaten 1 bänder=left` |
| Hebeschiebetür | `fensterdaten 1 öffnet=lift_slide` |
| Terrassentür, die aufgeht, zweiflügelig | `fensterdaten 1 öffnet=turn flügel=2 schwelle=20` |
| Sprossen: zwei Felder nebeneinander, vier übereinander | `fensterdaten 2 sprossen=2x4` |
| Sprossen an festen Stellen: senkrecht bei 300 und 600, waagerecht bei 400 | `fensterdaten 2 sprossen=300;600/400` |
| Breitere Sprossen | `fensterdaten 2 sprossenbreite=40` |
| Sprossen wieder weg | `fensterdaten 2 sprossen=keine` |
| Glas und Farbe für die Bestellung | `fensterdaten 2 glas=4/18/4/18/4 ug=0,5 uw=0,8 sicherheitsglas=ja farbe_außen="RAL 7016"` |

Die Stellen zählen von innen gesehen vom linken und vom unteren Rand der Scheibe bis zur Mitte der Sprosse. Zwischen zwei Sprossen und neben ihnen müssen 50 mm Glas bleiben, und mehr als 12 Felder in einer Richtung gehen nicht. Eine Haustür ohne Schwelle hat keine Scheibe und nimmt keine Sprossen.

Glas und Sprossen, die immer gelten sollen, stehen in den [Einstellungen](erste-schritte.md#einstellungen) unter „Neue Fenster“. Fenster, die schon da sind, bleiben, wie sie sind. Passen die üblichen Sprossen nicht in die Scheibe, kommt das Fenster ohne, und eine Meldung sagt es.

Wie ein Fenster aufgeht, zeigen die Zeichnung außen am Fenster, sein Blatt „Von innen“ und die Ansichten für den Bauantrag: ein Dreieck mit der Spitze am Griff, beim Schieben ein Pfeil. Im Grundriss liegt der Pfeil vor dem Flügel im Raum.

## Öffnung oder Rahmen: was bleibt stehen?

Solange nichts bestellt ist, führt die **Öffnung**: Wird sie breiter, wird auch das Fenster breiter.

Ist das Rahmenmaß angegeben, führt der **Rahmen**, denn er ist bestellt. Die Öffnung richtet sich nach ihm. Wird später doch die Öffnung geändert, bleibt der Rahmen, und die Fugen nehmen den Unterschied auf. Das Programm meldet es, zum Beispiel: „Fenster 1 behält seinen Rahmen 1170 × 1155; die Fuge ist jetzt seitlich 5 und oben 15.“ Passt der Rahmen nicht mehr hinein, lehnt es ab.

<!-- frato: drawing haus table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Das Fenster ist bestellt, der Rahmen soll bleiben | `fensterdaten 1 festhalten=frame` |
| Neues Rahmenmaß, die Öffnung bleibt, die Fugen ändern sich | `fensterdaten 1 rahmenbreite=1140 festhalten=opening` |
| Neues Rahmenmaß, die Öffnung folgt | `fensterdaten 1 rahmenbreite=1000` |
| Wieder nach der Öffnung | `fensterdaten 1 festhalten=opening` |

Die Mitte des Fensters bleibt dabei, wo sie ist, und die Brüstung auch.

## Fuge, Lage und Auflager

Knopf „fenstereinbau“. Vorher ein Teil des Fensters wählen oder seine Nummer eingeben. Gibt es nur ein Fenster, ist beides unnötig.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `fuge_seitlich`, `fuge_oben` | Fuge seitlich (je Seite) und oben | 15 |
| `fuge_unten` | Fuge unten. Ohne Angabe so groß, wie Fensterbank und Keil es brauchen, mindestens 30, bei Türen keine | |
| `lage` | `flush` außen bündig mit den Ständern, `middle` mittig im Ständer, `front` vor den Ständern in der Dämmung | `flush` |
| `rücksprung` | statt `lage`: Rücksprung von der Außenseite der Ständer, negativ heißt davor | |
| `auflager` | `blocks` zwei Tragklötze, `rail` ein durchgehendes Holz, `none` nichts | `blocks` |
| `montagerahmen` | Montagerahmen aus Latten um die Öffnung: `nach_wandaufbau` nur wenn das Fenster vor den Ständern sitzt, `yes`, `no` | `nach_wandaufbau` |
| `kastenhöhe`, `kastentiefe` | Platz für den Rollladenkasten auf dem Rahmen. Die Öffnung wird höher oder der Rahmen niedriger | keiner |
| `kastenlage` | `over_frame` auf dem Rahmen, `before_lintel` vor dem Sturz | `over_frame` |

Beispiele für das Fenster 1:

```
fenstereinbau 1 fuge_seitlich=10
fenstereinbau 1 lage=middle
fenstereinbau 1 rücksprung=20
fenstereinbau 1 kastenhöhe=200 kastentiefe=110
```

## Außen und innen

Die Vorgaben richten sich nach dem **Wandaufbau**:

- **Hinterlüftete Fassade** (es gibt eine Lattung): Laibungsbretter an drei Seiten, Fensterbank mit Gefälle, darunter das Keilbrett. Die Schichten enden hinter den Brettern.
- **Ohne Lattung** (Putz auf Holzfaserplatte oder nur Platten): keine Bretter. Die äußeren Schichten überdecken den Rahmen um 30.
- **Innen beplankt:** Laibungsbretter und Fensterbank innen. Ist innen nichts, bleibt auch das Fenster innen ohne Bretter.

Ändert sich der Aufbau, ändern sich die Teile mit. Was selbst angegeben ist, bleibt. Mit `nach_wandaufbau=ja` gilt wieder der Aufbau.

Knopf „fensteraußen“:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `überdeckung` | so weit überdeckt die Laibung den Rahmen, bis zur sichtbaren Kante | 30 |
| `laibung` | Dicke der Laibungsbretter, 0 heißt keine | nach Aufbau 20 |
| `fensterbankdicke` | Dicke der Fensterbank, 0 heißt keine | 2 (Aluminium) |
| `neigung` | Neigung der Fensterbank in Grad | 5 |
| `überstand` | Überstand vor der Wand | 40 |
| `unter_rahmen` | so weit reicht die Fensterbank unter den Rahmen | 20 |
| `enden` | Enden: `caps` mit Endstücken, `turned_up` aufgekantet, `plain` glatt | `caps` |
| `keilbrett` | Keilbrett unter der Fensterbank | nach Aufbau |
| `beplankung`, `fassade` | eigenes Maß für die Beplankung und für Lattung und Schalung. Negativ heißt: endet vor dem Rahmen | |
| `laibungsmaterial`, `fensterbankmaterial` | Material | Lärche, Aluminium |

Knopf „fensterinnen“: `überdeckung` (10), `laibung`, `fensterbankdicke` (20), `überstand` (40), `seitenüberstand` (so viel ist die Fensterbank vor der Wand an jeder Seite länger, 30), `beplankung`, `bekleidung`, `laibungsmaterial`, `fensterbankmaterial`.

Beispiele:

```
fensteraußen 1 überdeckung=25 überstand=50
fensteraußen 1 enden=turned_up
fensterinnen 1 laibung=0
fensterinnen 1 fensterbankdicke=25 fensterbankmaterial=Eiche
fensterinnen 1 nach_wandaufbau=ja
```

Soll ein Fenster eingebaut sein wie ein anderes, `wie` und die Nummer eines Teils von diesem Fenster angeben. Ein oft gebrauchter Einbau lässt sich als [Vorgabe](verbindungen.md) oder in der eigenen [Detailgruppe](detailgruppen.md) merken: ein Fenster wie gewohnt in eine Wand einbauen und die Wand mit `detailsmerken` in die Gruppe übernehmen. Neue Fenster in Wänden dieser Gruppe sitzen dann genauso. Was beim Einbauen eingegeben wird, geht vor.

## Fenster und Wand

- Wird die Wand verschoben oder kopiert, gehen die Fenster mit.
- Wird ein ganzes Fenster an seiner Wand entlang verschoben, geht die Öffnung mit. Aus der Wand heraus geht es nicht.
- Wird ein Fenster an der Wand entlang kopiert, bekommt die Kopie ihre eigene Öffnung.
- Wird die Öffnung entfernt, ist auch das Fenster gelöscht. Mit `fensterweg 1`<!-- frato: drawing beispiele run --> verschwindet nur das Fenster, die Öffnung bleibt. `öffnung öffnung=1 entfernen=ja`<!-- frato: pattern --> schließt auch die Öffnung.

## Listen, Blätter und andere Programme

- **Fensterliste:** `fensterliste fenster.csv`<!-- frato: run --> schreibt die Bestellung für den Tischler als CSV oder Excel, gleiche Fenster in einer Zeile: Position, Anzahl, Rahmenmaß, Rahmendicke, Flügel, Öffnungsart, Bänder von innen gesehen, Brüstungshöhe, Öffnung und Bemerkung. Spalten für Sprossen, Schwelle, Glas, U-Werte und Farben kommen dazu, sobald ein Fenster dort etwas hat. Die Fenster in Gauben und im Dach stehen als „Gaubenfenster“ und „Dachfenster“ darunter, mit dem Maß der Öffnung. Einen Rahmen haben sie in der Zeichnung nicht. Mit `storey` fehlen sie, weil ein Dach zu keinem Geschoss gehört, und eine Meldung sagt, wie viele es sind.
- **Stücklisten:** Bretter, Fensterbänke, Keil und Klötze stehen in den Listen wie andere Teile. Rahmen, Flügel und Scheibe nicht, die kommen vom Tischler.
- **Blatt:** Ein Teil des Fensters anklicken oder `wählen Fenster 1`<!-- frato: drawing haus run --> eingeben, dann `übersicht fenster.pdf`<!-- frato: run -->. Das Blatt zeigt das Fenster von innen, im senkrechten und im waagerechten Schnitt, mit der Wand ringsum.
- **IFC und STEP:** Das Fenster geht mit, in IFC als ein Fenster mit seinen Teilen. **BTLx** bekommt nur, was die Säge schneidet: Hölzer und Bretter, keine Fensterbank aus Aluminium ([mehr dazu](austausch.md#btlx-ausgeben)).

## Was noch fehlt

Der Rahmen ist einfach gezeichnet, ohne Profile und Eckverbindungen. Oberlichter und Fenster über Eck gibt es noch nicht. Füllt ein Fenster die Öffnung allein aus, zählt für den Wärmeverlust sein U-Wert `uw`, nicht der Glaswert `ug`. Innentüren mit Futter und Bekleidung fehlen noch. Folien und Dichtbänder zeichnet das Programm nicht. Welche Abdichtung und welche Befestigung nötig ist, muss der Anwender festlegen.
