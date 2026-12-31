# Austausch mit anderen Programmen

Die Knöpfe stehen im Reiter „Austauschen“, in den Gruppen „Einlesen“, „Plan unter dem Modell“ und „Ausgeben“. Alle Befehle schreiben oder lesen eine Datei. Den Pfad im Dateidialog angeben oder tippen. Ein Pfad mit Leerzeichen kommt in Anführungszeichen.

| Format | Ausgeben | Einlesen |
|---|---|---|
| STEP | `step` | `stepeinlesen` |
| IFC | `ifc` | `einlesen` |
| BTLx | `btlx` | `btlxeinlesen` |
| 3D-Modell (GLB, STL) | `glb` | nein |
| DXF | nur Blätter und Pläne, zum Beispiel mit `plandrucken` | `dxf` (als Plan unter dem Modell) |
| cadwork-Dateien | nein | `cadwork` (`.3d`, `.3dc`, `.2d`) |

Die Zeichnung selbst wird als `.frato` gespeichert (siehe [erste-schritte.md](erste-schritte.md)). Mit Strg+O oder durch Ziehen auf das Fenster lässt sich auch ein Plan oder eine cadwork-Datei öffnen. Daraus wird dann eine neue Zeichnung. Die Befehle zum Einlesen in der Tabelle fügen dagegen alles in die Zeichnung ein, die offen ist.

## Nur ein Teil der Zeichnung

`step`, `ifc` und `glb` schreiben die ganze Zeichnung, auch was gerade ausgeblendet ist. So lässt sich nur ein Teil davon weitergeben, zum Beispiel ein Binder für den Schlosser. Den Binder wählen, dann:

<!-- frato: given @binder4 | wählen mode=all -->
```
step gewählt.step parts=selected
ifc sichtbar.ifc parts=visible
```

`parts=visible` nimmt, was nicht ausgeblendet ist. `storey=` und `view=` nehmen ein Geschoss oder eine [gemerkte Ansicht](baugruppen-ansichten.md), wie bei den [Listen](listen.md). Ein Bolzen kommt mit, sobald eines seiner Hölzer dabei ist.

## STEP ausgeben

```
step binder.step
```

Schreibt alle Hölzer, so geschnitten, wie sie sind, in eine STEP-Datei. Die Maße kommen aus dem Körper, nicht aus der Darstellung. Hüllen von Wänden und Dächern, Öffnungen und Hilfskörper bleiben weg, wie in den Listen; die Meldungen nennen ihre Zahl. Mit `auxiliary=ja` schreibt das Programm sie mit. Bei IFC ist es ebenso.

In der Datei ist die Zeichnung eine Baugruppe, und jedes Holz ist darin ein Teil mit seinem Namen. Wurde vorher mit `nummern` nummeriert, trägt es auch seine Positionsnummer. Gleiche Hölzer sind ein Teil, das mehrmals eingebaut ist.

Bolzen, Schrauben, Stabdübel, Gewindestangen und Stahlbleche kommen mit, jedes Stück als eigener Körper mit seinem Namen: `Bolzen M16 x 130`<!-- frato: pattern -->, `Mutter M16`, `Unterlegscheibe 56 x 5`. Gewinde sind nicht dabei, und Schrauben enden stumpf. Die Löcher in einem Stahlblech sind so weit wie der Stift, ohne Spiel: Dem Schlosser sagen, wie viel gebraucht wird. Sollen nur die Hölzer in die Datei, `hardware=nein` angeben.

Braucht das andere Programm die Bohrungen nicht oder bohrt es selbst, können sie wegbleiben. Dann fehlen alle runden Löcher in den Hölzern, auch die für Bolzen und ihre Scheiben, und die Langlöcher der Verbindungsmittel. Schnitte und Schlitze für Bleche bleiben, und die Meldungen nennen die Zahl der Löcher:

```
step ohne-löcher.step bores=nein hardware=nein
```

## STEP einlesen

So kommen Teile in die Zeichnung, die jemand anders gezeichnet hat: den Stützenfuß vom Schlosser, einen Verbinder vom Hersteller, eine Stahltreppe.

```
stepeinlesen binder.step
```

Jeder Körper der Datei wird ein „Körper“ mit seiner genauen Form und seinem Namen. Kommt ein Teil in der Datei mehrmals vor, steht es an jeder dieser Stellen. Mehrere Teile sind zusammen eine Baugruppe mit dem Namen der Datei. `at` sagt, wo der Ursprung der Datei liegen soll:

```
stepeinlesen binder.step stelle=0;8000;0
```

Körper lassen sich verschieben, schneiden und verbinden, aber nicht länger ziehen. STEP kennt keine Balken, Schnitte und Bohrungen: Auch Hölzer kommen als Körper. Für Hölzer besser IFC nehmen. Material und Farbe liest das Programm nicht. Beides bei den Attributen angeben, sonst stimmt das Gewicht nicht, und bei gekauften Teilen das Häkchen „Kaufteil“ setzen, dann stehen sie nicht in der Holzliste.

Was sich nicht lesen lässt, fehlt. Die Meldung sagt, wie viele Körper das sind, der Reiter „Meldungen“ (F7) nennt die Gründe.

## IFC ausgeben

```
ifc binder.ifc
```

Schreibt alle Hölzer mit Namen, Material, Farbe, Nummern und Attributen als IFC4-Datei. Ein Holz ohne eigene Farbe hat darin die seines Materials. Mengen stehen auch darin: Längen in mm, Flächen in m², Rauminhalte in m³ und Gewichte. Die Länge ist die des fertigen Holzes, wie in der Stückliste. Die Hölzer einer Treppe gehören darin zu einer Treppe mit ihren Läufen, dem Podest und den Geländern. Wände und Decken stehen als einzelne Hölzer darin. Sind die [Geschosse benannt](waende.md), steht jedes Geschoss mit seiner Höhe in der Datei, und alles in seinem Geschoss. Ohne Namen heißen sie „Geschoss 1“, „Geschoss 2“ und so weiter, von unten gezählt nach der Höhe, auf der die Wände stehen.

Die Baugruppen stehen als Baugruppen darin, mit Name, Nummer und Bemerkung, auch ineinander. Liegt eine ganze Fachwerkwand in der Baugruppe, geht die Wand mit hinein. In IFC gehört ein Holz nur zu einem Ding. Deshalb bleibt ein einzelnes Holz einer Fachwerkwand oder Treppe bei dieser, auch wenn es in einer Baugruppe ist. Eine Baugruppe über mehrere Geschosse steht nicht darin, sonst lägen alle ihre Hölzer in einem. Eine Meldung nennt beides. Nach dem Wiedereinlesen der Datei sind die Baugruppen wieder da.

Bolzen, Schrauben, Stabdübel und Stahlbleche stehen als Verbindungsmittel darin, mit Durchmesser und Länge, nicht als Hölzer. Ein Bolzen ist ein Stück mit Mutter und Scheiben. Die Datei sagt auch, welche Hölzer er verbindet. Mit `hardware=nein` bleiben sie weg. Womit eine [Platte befestigt](waende.md) ist und mit wie vielen, steht als Text an der Platte.

## IFC einlesen

1. Knopf „einlesen“ in der Gruppe „Einlesen“, oder:

   ```
   einlesen binder.ifc
   ```

2. Die Bauteile kommen in die Zeichnung, zu den Hölzern, die schon da sind. Eine kurze Meldung sagt, was gekommen ist, was ausgeblendet ist und was fehlt oder unsicher ist. Alles Genauere steht im Reiter „Meldungen“ (F7).
3. Was ein gerades Holz oder eine Platte ist, lässt sich weiter bearbeiten: Gerade Schnitte werden zu Kappschnitten, Kerven und Ausschnitte zu Aussparungen, runde Löcher zu Bohrungen. Ist ein Stab in der Datei zu lang und hinten gerade abgeschnitten, kommt er gleich in der richtigen Länge.
4. Alles andere kommt als „Körper“ mit seiner genauen Form: Stahlträger und Winkel, gebogene Teile, Teile aus mehreren Stücken, Hölzer mit Ausschnitten, die das Programm nicht sicher zuordnen kann. Körper lassen sich verschieben, schneiden und verbinden, aber nicht länger ziehen.
5. Die Meldungen lesen. „1 Element hat Schnitte, Öffnungen oder Teile, die sich nicht übernehmen ließen. Bitte nachsehen.“ heißt: So ein Teil ist da, aber zu voll. „1 Körper hat runde Flächen, die zu schmalen ebenen Streifen wurden.“ heißt: Die Rundung ist ein Vieleck und weicht um Bruchteile eines Millimeters ab. „1 Element ist nur eine ebene Fläche ohne Dicke.“ heißt: Das Teil ist kein Holz, zum Beispiel eine Beschriftung. Es ist zu sehen, steht aber in keiner Liste.
6. Gibt die Datei an, wie viel Holz ein Teil ist, vergleicht das Programm. „Der Rauminhalt von 48 Teilen stimmt mit den Angaben der Datei überein.“ heißt: Bei diesen Teilen passt die Menge, die Form kann trotzdem abweichen. Weicht ein Teil um mehr als ein Hundertstel und mehr als 0,1 Liter ab, nennt die Meldung seinen Namen und seine Nummer, bei vielen Teilen nur die ersten fünf. Vor dem Bestellen nachmessen.

**Länge, Breite und Höhe eines Körpers.** Bei einem Körper kann das Programm nur raten, was seine Länge ist, und danach richten sich Stückliste und Einzelteilzeichnung. Stimmt es nicht, die Körper wählen und den Knopf „körperachsen“ nehmen. Er fragt nach der Regel: `form` legt den kleinsten Quader um den Körper, mit der Länge an der längsten Kante. `wand`, `dach` und `decke` richten sich danach, wie der Körper im Haus liegt: Bei der Wand geht die Breite nach oben, beim Dach die Länge an der Traufe entlang, bei der Decke die Höhe nach oben. `länge` und `höhe` tauschen das Maß mit der Breite. Der Körper bleibt, wo er ist, seine Schnitte und Bohrungen auch; Balken und Platten rührt der Befehl nicht an.

```
körperachsen alle form
```

**Wände mit Hölzern.** Hat eine Wand in der Datei eigene Stiele und Platten, wird sie zur Baugruppe mit ihrem Namen. Ihre Hülle ist ausgeblendet, weil sie das Holz verdeckt. „Alles zeigen“ blendet sie ein.

**Pläne vom Architekten.** Wände, Decken, Dächer, Treppen, Fenster und Türen ohne eigene Hölzer sind das Gebäude um das eigene Holz herum. Fenster- und Türöffnungen sind herausgeschnitten. Diese Teile sind zu sehen, stehen aber in keiner Liste. Zusammen bilden sie die Baugruppe „Gebäude aus …“, darin je Geschoss eine eigene. Bei jedem Teil steht sein Geschoss: `zeigen geschoss=EG`<!-- frato: pattern --> zeigt eines allein. So wird das Gebäude ausgeblendet: Seine Zeile im Reiter „Baugruppen“ der Listen (F4) wählen, dann „ausblenden“. Soll so ein Teil doch in die Liste, bei den Attributen das Häkchen „Hilfsholz, nicht zum Abbund“ entfernen. Typ, Aufbau der Schichten und die übrigen Angaben des Architekten stehen bei den Attributen.

**Weit weg vom Nullpunkt.** Viele Dateien liegen in den Koordinaten der Landesvermessung, Tausende Kilometer vom Nullpunkt entfernt. Liegt das Haus weiter als einen Kilometer weg, rückt das Programm es an den Nullpunkt. Der erste Satz der Meldung nennt, um wie viel. Der alte Punkt steht auch in der Bemerkung der Baugruppe, zusammen mit der Nordrichtung, wenn die Datei sie nennt. Die Zeichnung merkt sich den Punkt: Eine zweite Datei desselben Hauses, zum Beispiel die vom Statiker, kommt von selbst an die passende Stelle.

Dateien, die FratoCAD selbst schreibt, kommen mit denselben Rauminhalten zurück. Gerade Schnitte sind wieder Schnitte, Kerven und Zapfen werden zu Aussparungen, runde Löcher zu Bohrungen. Jedes Teil bleibt, was es war: Rahmen, Flügel, Glas und Beschläge von Fenstern und Türen sind Kaufteile und stehen in keiner Holzliste, ein selbst gebauter Rahmen bleibt eigenes Holz, und Hilfshölzer bleiben Hilfshölzer. Eine Bohrung behält Durchmesser und Tiefe, eine Öffnung mit vielen Ecken ihre Ecken. Zwei Bohrungen, die sich kreuzen, oder eine, die ein Ausschnitt anschneidet, machen aus dem Holz einen Körper. Die Verbindung selbst kennt die Datei nicht: Wird die Pfette verschoben, bleibt die Kerve, wo sie ist. Bolzen, Schrauben und Bleche liest das Programm nicht wieder ein; die Meldung nennt ihre Zahl. Zum Weiterarbeiten deshalb als `.frato` speichern.

## 3D-Modell für Betrachter und 3D-Drucker

```
glb binder.glb
glb binder.stl scale=20
```

Die Endung der Datei sagt, was es wird:

- **`.glb`** zeigt das Modell mit Farben und Namen auf dem Handy, im Browser, in einer Präsentation oder in einem 3D-Betrachter. So sieht der Bauherr das Haus, ohne ein CAD-Programm zu haben.
- **`.stl`** ist für 3D-Drucker. Farben und Namen gibt es darin nicht. Mit `scale=20` wird das Modell im Maßstab 1:20 geschrieben, eine Länge von 5 m also 250 mm lang.

In die Datei kommt, was gebaut wird, dazu Bolzen, Schrauben und Bleche. Ohne sie geht es mit `hardware=nein`, mit Hüllen und Hilfskörpern mit `auxiliary=ja`. Ausgeblendete Hölzer kommen mit.

Runde Flächen bestehen in so einer Datei aus kleinen ebenen Stücken. Zum Messen und Weiterarbeiten STEP oder IFC nehmen. Liegt das Modell weiter als einen Kilometer vom Nullpunkt, schreibt das Programm es um die Mitte seiner Grundfläche herum und nennt den Punkt.

## BTLx ausgeben

BTLx ist das Austauschformat für Abbundmaschinen. Das Programm schreibt Version 2.1.

```
btlx binder.btlx
```

Ist etwas gewählt, kommen nur diese Hölzer in die Datei, sonst alle neuen. [Bestand und Abbruch](bauantrag-plan.md) bleiben draußen, und die Meldung nennt sie mit ihrer Zahl. Ein Holz aus dem Bestand kommt nur hinein, wenn es gewählt ist, zum Beispiel weil es noch einmal bearbeitet wird. Abbruch kommt nie hinein. Mit `language=en` steht Englisch als Sprache in der Datei. Die Namen der Hölzer bleiben, wie sie sind.

In die Datei kommt, was die Säge schneidet: Holz, Platten aus Holz und Dämmplatten, die als Teile gezeichnet sind. Gips, Blech, Stahl, Folien, Glas und Dachdeckung bleiben draußen, und eine Meldung nennt sie mit ihrer Zahl. Was ein Material ist, sagt seine Art in der [Materialliste](materialien.md). Ein Material, das dort nicht steht, kommt in die Datei. Stahlprofile und Körper aus anderen Programmen bleiben auch bei allen Materialien draußen. Zugekauftes und Hilfsteile kommen wie in den Listen nicht hinein, und die Meldung nennt jede Art mit ihrer Zahl. Lässt sich kein Teil schreiben, bleibt eine vorhandene Datei unverändert. So kommen andere Materialien dazu:

```
btlx alles.btlx alle=ja
```

Jede Maschine bekommt ihre eigene Datei, wenn nach Material, Name oder Element ausgesucht wird. Nach dem Knopf „btlx“ stehen die Angaben über der Befehlszeile: Auf „Nur dieses Material“, „Nur Teile mit diesem Namen“ oder „Nur dieses Element“ klicken oder mit Tab weitergehen. Enter schließt ab und fragt nach der Datei. In einer Zeile getippt:

<!-- frato: drawing maschinen given wand 0;0 6000;0 | elemente longest=4000 -->
```
btlx platten.btlx material=OSB*
btlx stiele.btlx material=C24 name=Ständer
btlx holz.btlx material="C24; OSB*"
btlx tisch1.btlx element=1
btlx tisch2.btlx element="Wand 1 / 2"
```

Der Stern steht für beliebigen Text, der Strichpunkt trennt mehrere. Beim Element gilt die Nummer oder der Name. Bei mehreren Angaben kommt hinein, was zu allem passt. Eine Meldung sagt, wie viele Teile draußen blieben.

In der Datei steht jedes Holz mit seinen Bearbeitungen: Schnitte, Zapfen und Zapfenlöcher (auch schräge, etwa von Kopfbändern), Kerven (auch am Gratsparren), Versätze, Schwalbenschwänze, Blätter, Längsstöße und Bohrungen. Gleiche Hölzer mit gleichem Namen stehen einmal darin, mit ihrer Stückzahl, wie in der Stückliste. Es ist egal, von welcher Seite oder in welcher Reihenfolge sie bearbeitet wurden.

Vorher mit `nummern` nummerieren. Dann trägt jedes Teil in der Datei die Positionsnummer aus Stückliste und Einzelteilblatt. Ohne Nummern steht dort die Nummer des Holzes, und eine Meldung sagt es. Wurden Teile nach dem Nummerieren geändert, stehen sie einzeln in der Datei, und eine Meldung nennt sie, siehe [listen.md](listen.md).

Die Länge in der Datei ist die des fertigen Teils, dieselbe wie in der Stückliste: mit Zapfen, und bei schrägen Enden bis zur Spitze. Alle Bearbeitungen zählen von dort, wo das fertige Holz beginnt. Ist ein Holz länger gezeichnet, als es nach den Schnitten ist, bleibt es in der Zeichnung so. Zuschlag für den Zuschnitt ist in der Länge nicht enthalten.

Bei Kanthölzern ist in der Datei immer die kleinere Seite die Breite. Eine Schwelle, die 160 breit und 80 hoch liegt, heißt dort also 80/160.

Drei Dinge sind zu beachten:

- Der schräge Zapfen eines Kopfbands, auch der abgestirnte, steht als Blätter und Taschen rund um den Zapfen in der Datei, nicht als Zapfen. BTLx kennt nur Zapfen, die rechtwinklig auf der Schulter stehen. Die Form stimmt, aber die Maschine erkennt darin keinen Zapfen. Soll sie es, die Kopfbänder mit `zapfenrichtung=rechtwinklig` ([verbindungen.md](verbindungen.md#kopfbänder)) setzen.
- **BTLx-Dateien aus Version 0.6.0 und älter** stimmen an schrägen Zapfen und an Ausklinkungen mit schräger Wand nicht. Solche Dateien neu schreiben, bevor jemand danach sägt. Beim Einlesen einer solchen Datei sagt es die Meldung.
- Ein Rundholz wird als Kantholz um den runden Querschnitt geschrieben.

**Befestigte Platten.** Jede Reihe von Klammern, Nägeln oder Schrauben steht als Linie mit ihrem Abstand an der Platte. An beiden Enden der Linie sitzt ein Stück. BTLx 2.1 sagt das nicht ausdrücklich, und Durchmesser, Länge und Rücken einer Klammer kennt es nicht. Diese Maße stehen als eigene Merkmale dabei, und `FratoCAD.Count` nennt die Anzahl. Was erst auf der Baustelle am nächsten Element befestigt wird, fehlt in der Datei, und eine Meldung nennt die Anzahl. Die Anzahl vergleichen, bevor die Nagelbrücke zum ersten Mal danach arbeitet.

Was BTLx nicht ausdrücken kann, nennen die Meldungen, jede Art einmal mit Anzahl und Bauteilen. Das betrifft vor allem Körper aus anderen Programmen. Die Meldungen nach jedem Schreiben lesen. Eine Datei ohne Meldung ist vollständig.

## BTLx einlesen

So kommen die Hölzer aus einem anderen Holzbauprogramm herein:

```
btlxeinlesen binder.btlx
```

Jedes Teil der Datei wird ein Balken oder eine Platte, die sich weiter bearbeiten lassen. Schnitte sind wieder Schnitte, Bohrungen wieder Bohrungen. Kerven, Blätter, Zapfen und Zapfenlöcher werden zu Schnitten und Aussparungen. Namen, Material, Gruppen, Geschosse, Bemerkungen und Attribute kommen mit. Die Nummer aus dem anderen Programm steht bei den Attributen als „Kennzeichen“. `at` sagt, wo der Ursprung der Datei liegen soll.

Manche Dateien sind nur für eine Maschine gemacht und sagen nicht, wo die Teile im Haus sitzen. Dann liegen die Teile nebeneinander, und die Meldung sagt es.

Die Meldungen lesen. „Bearbeitungen, die dieses Programm nicht liest“ heißt: Das Teil ist da, aber an diesen Stellen ist es noch voll. Das betrifft vor allem freie Konturen, die nicht ganz durch eine Platte gehen oder an einem Balken sind, dazu Schwalbenschwänze anderer Programme. Umrisse und Ausschnitte, die ganz durch die Platte gehen, kommen mit. Markierungen und Beschriftungen werden nicht übernommen. Runde Ecken von Zapfenlöchern werden eckig.

Welche Hölzer an einer Verbindung zusammengehören, sagt eine BTLx-Datei nicht: Wird die Pfette verschoben, bleibt die Kerve, wo sie ist. Bolzen, Schrauben und Bleche stehen nicht darin. Dateien im alten Format BTL (`.btl`) liest das Programm nicht.

## cadwork-Datei einlesen

<!-- frato: window -->
```
cadwork haus.3d
```

Hölzer mit geraden Schnitten, Kerven und Absätzen werden zu Balken, die sich weiter bearbeiten lassen: länger ziehen, eine Kerve tiefer machen. Gerade Platten werden zu Platten. Alles andere behält als „Körper“ seine genaue Form. Namen, Gruppen, Geschosse, Material und Nummern kommen mit. Schrauben und Bolzen werden zu Verbindungsmitteln, wenn die Bauteile zu ihren Löchern passen. Von Ankern mit einer Mutter mitten im Stoß bleiben nur die Löcher; sie fehlen dann in der Eisenteilliste. Was nicht passte, zählen die Meldungen auf. `at` sagt, wo der Ursprung der Datei liegen soll. Ein 2D-Plan (`.2d`) legt sich unter das Modell wie ein DXF-Plan. Hat er mehrere Ansichten, ist zuerst nur eine zu sehen; die anderen schaltet `planändern` ein.

Was in der Datei ausgeblendet ist, kommt ausgeblendet an. Ausgeblendet sind auch die Hüllen von Wänden und Dächern, die eigene Teile haben, weil sie das Holz verdecken, dazu Öffnungen und Hilfskörper. „Alles zeigen“ blendet alles ein.

Nach dem Einlesen sagt eine kurze Meldung, was gekommen ist, was ausgeblendet ist und was fehlt oder unsicher ist. Alles Genauere steht im Reiter „Meldungen“ (F7).

## DXF-Plan unterlegen

Ein Plan aus einer DXF-Datei liegt unter dem Modell. Balken, Platten und Tafeln rasten an seinen Linien ein. Der Plan gehört zur Zeichnung und wird mit ihr gespeichert. Eine Zeichnung, die nur aus Plänen besteht, erscheint beim Öffnen von oben.

1. Knopf „dxf“, oder:

   ```
   dxf plan.dxf höhe=3000
   ```

2. Der Plan liegt waagerecht in 3000 mm Höhe.

Wichtige Werte:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `path` | die DXF-Datei | nötig |
| `unit` | Einheit der Zahlen: `auto`, `mm`, `cm`, `dm`, `m`, `in`, `ft` | `auto` |
| `origin` | `auto` legt Pläne, die weit weg liegen, neben die Bauteile oder an den Nullpunkt, `keep` lässt sie, wo die Datei sie hat | `auto` |
| `layers` | Ebenen, mit Semikolon getrennt | alle eingeschalteten |
| `hidden` | auch ausgeschaltete und eingefrorene Ebenen | nein |
| `texts` | Texte und Maße übernehmen | ja |
| `height` | Höhe (Z) beim Grundriss | 0 |
| `plane` | `ground` Grundriss, `wall` Wandebene | `ground` |
| `plane_origin`, `plane_x`, `plane_y` | Lage der Wandebene, nur bei `plane=wall` | |
| `name` | Name des Plans | |
| `encoding` | Zeichensatz, nur bei falschen Umlauten | `auto` |
| `curve_tolerance` | Genauigkeit der Kurven in mm | 0,5 |

Beim Start des Programms legt `--plan DATEI` einen Plan unter, mit `--plan-height MM` die Höhe.

**Wo der Plan liegt.** Passt der Plan mit den Koordinaten seiner Datei zu den Bauteilen, bleibt er dort. Liegt er weiter als 10 m neben ihnen, legt das Programm ihn 2 m rechts daneben und sagt es. `planschieben` bringt ihn an seinen Platz: erst einen Punkt des Plans angeben, zum Beispiel eine Hausecke, dann den Punkt am Modell. In einer leeren Zeichnung kommt ein weit entfernter Plan an den Nullpunkt. Ein zweiter Plan aus derselben Vermessung wird wie der erste verschoben, damit beide zusammenpassen. Ansichten aus cadwork-Plänen (`.2d`) liegen immer neben den Bauteilen, denn ihr Platz auf dem Blatt sagt nichts über das Haus.

Bei der Einheit `auto` nimmt das Programm den Vorschlag der Datei. Stimmt der Maßstab nicht, `unit` angeben.

### Plan ändern

Alle vier Befehle gelten für einen Plan. Bei mehreren die Nummer angeben (`plan=2`).

<!-- frato: pattern table 1 -->
| Befehl | Wirkung |
|---|---|
| `planschieben` | bringt den Punkt `from` auf `to` und dreht um `to` um `turn` |
| `planändern` | zeigt oder verbirgt den Plan oder Ebenen (`visible`, `layers`), ändert Höhe (`height`) und Namen |
| `planlöschen` | nimmt den Plan aus der Zeichnung |
| `planumriss` | legt aus einem geschlossenen Umriss eine Platte an |

```
planschieben von=0;0;3000 nach=500;500;3000
planändern name=Grundriss
planändern sichtbar=nein
planändern sichtbar=ja
```

Die Knöpfe stehen im Reiter „Austauschen“, Gruppe „Plan unter dem Modell“. Ohne Plan sind sie nicht wählbar: „Es gibt noch keinen Plan.“

Schneller geht es in der Liste „Hilfen“ (F4). Dort steht jeder Plan mit seinen Ebenen. Ein Klick auf den Schalter in der Zeile zeigt oder verbirgt den ganzen Plan oder eine Ebene. Unter der Tabelle lassen sich Namen und Höhe des gewählten Plans ändern.

### Platte aus dem Umriss

1. Plan unterlegen.
2. Knopf „planumriss“, oder:

   ```
   planumriss stelle=1000;1000;0 dicke=120 material=C24
   ```

3. Es entsteht eine Platte nach dem geschlossenen Umriss um den Punkt `at`. Umrisse innerhalb davon werden Aussparungen. Ohne `at` nimmt das Programm den größten Umriss.

`planlöschen` nimmt den Plan wieder aus der Zeichnung:

```
planlöschen 1
```

Die Dicke ist ohne Angabe die aus den Einstellungen, ausgeliefert 18 mm. `join_tolerance` schließt Lücken im Plan bis zu dieser Größe (Vorgabe 1 mm), `layer` begrenzt auf eine Ebene. Beim Schließen können sich die Plattenkanten verschieben. Den Umriss vor dem Bestellen des Zuschnitts prüfen.
