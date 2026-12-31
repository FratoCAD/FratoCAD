# Konstruieren

Die Knöpfe zu dieser Arbeit stehen im Reiter „Konstruieren“ der Werkzeuge. Die Knöpfe für Ansicht, Schnitt, Arbeitsebene, Ausblenden und Auswahl stehen im Bereich „Sicht“.

Durch dieses Kapitel und durch [verbindungen.md](verbindungen.md) zieht sich ein Beispiel: ein kleiner Dachbinder aus Zerrbalken, zwei Sparren und einem Hängepfosten. Er hat 6000 mm Spannweite und 30° Dachneigung. In diesem Kapitel werden die vier Hölzer gezeichnet, im nächsten verbunden.

Mit einer neuen, leeren Zeichnung beginnen. Die Hölzer bekommen dabei die Nummern 1 bis 4. Die Zahlen unten stimmen nur, wenn die Schritte in dieser Reihenfolge gemacht werden.

## Beispiel: Die Hölzer des Binders

**Die Bezugsecke.** Bei einem Balken sind „Anfang“ und „Ende“ keine Mittelpunkte, sondern Ecken des Querschnitts. Von dieser Ecke aus misst das Programm die Breite und die Höhe. Vom Anfang zum Ende gesehen steht die Breite von der Ecke aus nach links. Die Höhe steht nach oben. Bei einem geneigten Holz ist „oben“ senkrecht zur Holzachse, zur oberen Dachseite hin. Ein Balken von `-3000;-60;0` nach `3000;-60;0` mit 120 Breite liegt also in Y von -60 bis +60, symmetrisch zur X-Achse. Beim Zeichnen oder Tippen steht das Holz blass in der Ansicht, wie es liegen wird, auch bei `balken 0;0;0 y2800`<!-- frato: pattern -->, noch vor dem Enter. Es soll auf die andere Seite? Dann vom anderen Ende her zeichnen.

![Blick vom Anfang zum Ende: Die Breite liegt links der getippten Linie, die Höhe darüber](bilder/bezugsecke.svg)

Liegt ein Balken auf der falschen Seite, Anfang und Ende tauschen. Ein Balken in X-Richtung hat seine Breite nach +Y, einer in Y-Richtung nach -X.

1. **Zerrbalken.** Knopf „balken“. Oder eingeben:

   <!-- frato: expect 1 "Balken: 1 neu" -->
   ```
   balken -3000;-60;0 3000;-60;0 120x200 name=Zerrbalken material=C24
   ```

   Das ist ein Balken 6000 lang, 120 breit, 200 hoch. Er liegt mit seiner Unterkante auf Z = 0. Er bekommt die Nummer 1.

2. **Sparren, linke Seite.** Der Sparren beginnt unten außen und steigt nach rechts an. Seine Unterkante soll den Zerrbalken am Balkenende 50 mm unter der Oberkante treffen. Dort entsteht später die Kerve. Auf 3464 mm Länge in X steigt er um 2000 mm (das sind 30°).

   ```
   balken -3374;-40;-66 @3464;0;2000 80x180 name=Sparren material=C24
   ```

   `@3464;0;2000` zählt vom Anfang des Sparrens aus: Das Ende liegt bei `90;-40;1934`. Der Sparren ist rund 4000 mm lang. Seine Unterkante ragt waagerecht gemessen 374 mm über das Ende des Zerrbalkens hinaus. Er bekommt die Nummer 2.

3. **Sparren, rechte Seite, durch Spiegeln.** Der rechte Sparren ist das Spiegelbild des linken an der senkrechten Ebene durch die Mitte (X = 0).

   <!-- frato: expect 1 "1 gespiegelt, die Originale bleiben" -->
   ```
   spiegeln #2 0;0;0 x copy=ja
   ```

   Die drei Werte sind das Holz (`#2`), ein Punkt auf der Spiegelebene (`0;0;0`) und die Richtung, die senkrecht auf der Ebene steht (`x`). `copy=ja` behält das Original. Das Spiegelbild ist Holz Nummer 3.

   Mit Knöpfen: den linken Sparren anklicken, „spiegeln“ wählen, als Richtung `x` und dann den Punkt eingeben. Die Vorschau zeigt beide Sparren. „Originale behalten“ mit Enter bestätigen.

4. **Hängepfosten.** Er steht auf dem Zerrbalken in der Mitte, 100 × 100 mm, 1750 mm hoch.

   <!-- frato: expect 1 elements=4 -->
   ```
   balken -50;-50;200 @0;0;1750 100x100 name=Hängepfosten material=C24
   ```

   Er beginnt auf der Oberkante des Zerrbalkens (Z = 200) und endet bei Z = 1950. Er bekommt die Nummer 4.

Die Statuszeile sagt jetzt „4 Hölzer“. Den Zerrbalken anklicken: In den Eigenschaften stehen Länge 6000 mm und Querschnitt 120 × 200 mm. Die Sparren zeigen rund 4000 mm. F4 öffnet die Listen. Im Reiter „Hölzer“ stehen alle vier.

Die Verbindungen kommen im nächsten Kapitel dazu. Zuerst die Werkzeuge im Einzelnen.

## Balken und Rundholz

Knopf „balken“. Befehl `balken Anfang Ende Breite Höhe`<!-- frato: pattern -->. Weitere Werte: `up` (Richtung, in die die Höhenseite zeigt, sonst nach oben), `name`, `material`, `neigung` (dreht ein waagerecht angegebenes Holz an seinem Anfang hoch, die Länge bleibt), `like` (ein Holz, von dem Querschnitt, Name und Material kommen, soweit sie nicht angegeben sind).

Nicht Angegebenes kommt aus dem Bereich „Neue Hölzer“ und sonst aus der Vorgabe: 80 breit, 200 hoch.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Balken 3000 lang in X-Richtung, mit den Vorgabemaßen | `balken 0;0;0 x3000` |
| Pfette 120 × 240 | `pfette 0;500;0 x2500 120x240 material=C24` |
| Stütze 100 × 100, 2000 hoch | `balken 0;1000;0 @0;0;2000 100x100` |
| nur die Höhe 300, Breite wie üblich | `balken 0;500;0 x1000 _ 300` |
| Sparren mit 30° Neigung, 3000 waagerecht gemessen | `balken 0;0;2400 @0;3000;30° 80x200` |
| Sparren mit 30° Neigung, das Holz selbst 3500 lang | `balken 0;0;2400 y3500 80x200 neigung=30` |

**Schritt für Schritt.** Wird nur `balken` getippt und Enter gedrückt, fragt die Befehlszeile nach einem Wert nach dem anderen. Für einen Stiel von 2400 Höhe in einer leeren Zeichnung `stiel` tippen und dann:

1. **Anfang.** Enter nimmt den Nullpunkt `0;0;0`, auch beim nächsten Holz. Sitzt der aktive Punkt an einem gewählten Holz, nimmt Enter stattdessen ihn. Ein anderer Punkt lässt sich anklicken oder mit seinen Koordinaten tippen; eine Länge allein ist kein Anfangspunkt.
2. **Ende oder Länge.** Das Ende anklicken oder die Länge tippen, hier `2400`.
3. **Richtung.** Nach einer Länge fragt das Programm, wohin das Holz geht. X, Y oder Z anklicken, den Buchstaben tippen oder mit den Pfeiltasten hingehen. In der Ansicht steht das Holz blass in der Richtung, die gerade gelb ist. Ein Minus dreht sie um: `-x`, oder nur `-` für die gelbe. Enter nimmt sie. Bei `stiel`, `ständer`, `pfosten` und `stütze` ist es Z, sonst X. Esc geht zur Länge zurück.
4. **Breite und Höhe.** Das Holz ist jetzt vollständig: Enter zeichnet es mit dem Querschnitt, der im Feld steht. Für einen anderen die Breite tippen, Enter, die Höhe tippen, Enter. Beides lässt sich auch anklicken, die Höhe auch im Freien. Gemessen wird vom Anfang aus auf einer Linie in Richtung der Breite oder der Höhe. Das gelbe Schild zeigt das Maß. Ein Klick ins Freie gibt ganze Millimeter, eine gefangene Ecke ihr genaues Maß. Steht schon eine Zahl im Feld, gilt die Zahl. Schaut die Ansicht genau in Richtung der Höhe, wie von oben, sagt das Programm, dass die Ansicht gedreht oder eine Zahl getippt werden muss.

   Auf die falsche Seite geht es weder mit einem Klick noch mit einer negativen Zahl. Das Programm sagt, wohin die Breite geht, und fragt weiter. Soll sie auf die andere Seite, an einer anderen Ecke anfangen oder vom anderen Ende her zeichnen. Bei der Höhe hilft nur eine andere Ecke.

Die Frage nach der Richtung entfällt, wenn sie schon klar ist: Mit `z2400` geht das Holz nach Z. Hat der Zeiger einen Punkt gefangen, etwa eine Ecke, geht es dorthin. Der Streifen sagt vorher, was Enter tut, zum Beispiel „2400 nach Z“. `rundholz` und `stahlträger` fragen genauso.

Wird ein Balken genau dorthin gezeichnet, wo schon ein gleicher liegt, entsteht er trotzdem. Eine Meldung sagt dann, dass dort jetzt zwei liegen. War das nicht gewollt, hilft Strg+Z.

Knopf „rundholz“, Befehl `rundholz Anfang Ende Durchmesser`<!-- frato: pattern -->. Anfang und Ende sind die Ecken des Quadrats um den Querschnitt, nicht der Mittelpunkt. Vorgabe: Durchmesser 160.

```
rundholz 0;2000;0 @4000;0;0 220
```

## Stahlträger

Knopf „stahlträger“, Befehl `stahlträger Anfang Ende Profil`<!-- frato: pattern -->. Getippt wird der Name des Profils, das Programm kennt die Maße. Anfang und Ende sind die Ecken des Kastens um den Querschnitt, wie beim Balken. Das Material ist `S235`, wenn nichts anderes angegeben ist.

<!-- frato: drawing stahl -->
<!-- frato: table 2 -->
| Profil | Eingabe |
|---|---|
| I-Träger: `IPE` 80 bis 600, `HEA` und `HEB` 100 bis 600 | `stahlträger 0;0;0 x5000 "HEB 160"` |
| U-Profil: `UPE` 80 bis 400 | `stahlträger 0;500;0 x3000 "UPE 200"` |
| Winkel: Schenkel und Dicke | `stahlträger 0;1000;0 x2000 "L 100x65x8"` |
| Hohlprofil: Höhe, Breite, Wand | `stahlträger 0;1500;0 x2000 "RHS 120x80x5"` |
| Rohr: Durchmesser, Wand | `stahlträger 0;2000;0 @0;0;2500 "CHS 114,3x5"` |

Quadratische Hohlprofile und gleichschenklige Winkel haben eine Zahl weniger: `SHS 100x5`, `L 80x8`. Gibt es eine Größe nicht, nennt das Programm die nächsten. Vom Anfang aus gesehen ist ein U-Profil nach rechts offen, und der stehende Schenkel eines Winkels ist links. Andersherum wird es mit „spiegeln“.

Verbindungen nehmen vom Stahl weg wie vom Holz, Bohrungen und Bolzen gehen hindurch. Die Länge wird wie bei einem Holz geändert. Ein anderes Profil kommt in den Eigenschaften oder mit dem Knopf „stahlprofil“. Die Achse bleibt dabei, wo sie ist, oder die mit `bleibt` genannte Seite:

```
stahlprofil #1 "HEB 180" bleibt=oben
länge #1 ende 500
```

In den Listen steht das Profil hinter dem Material, etwa „S235, HEB 180“. Der Zuschnittplan rechnet für jedes Profil mit eigenen Stangen. In BTLx-Dateien fehlen Stahlträger, denn die sind für Holzmaschinen.

<!-- frato: drawing main -->

## Platten

Knopf „platte“, Befehl `platte Ecke Länge Breite`<!-- frato: pattern -->. Dazu `thickness` (Dicke, 18), `name`, `material`. Die Platte liegt eben und wächst um ihre Dicke nach oben. `like` übernimmt Länge, Breite und Dicke von einer anderen Platte.

```
platte 0;3000;0 4000 1200 dicke=24 name=Boden
```

Soll sie stehen oder schräg liegen, den Knopf „rechteckplatte“ nehmen und drei Punkte anklicken: zwei Ecken, zwischen denen die Länge liegt, und einen Punkt auf der Seite gegenüber. Wo er auf dieser Seite sitzt, ist gleich; die Platte bleibt rechtwinklig. Sie wächst zu der Seite, die nach oben schaut. Diese hier ist 2000 lang, 1000 breit und steigt nach hinten an:

```
rechteckplatte 0;4500;0 2000;4500;0 0;5100;800 dicke=22 name=Schalung
```

Knopf „umriss“, Befehl `umriss Punkt Punkt Punkt …`<!-- frato: pattern -->. Angegeben werden die Eckpunkte des Umrisses. Sie müssen in einer Ebene liegen. Die Platte wächst zu der Seite, die nach oben schaut. Aussparungen lassen sich nicht eintippen. Sie entstehen, wenn eine Platte aus einem Plan gemacht wird (siehe [austausch.md](austausch.md)).

```
umriss 0;6000;0 2000;6000;0 2000;7000;0 0;7000;0 dicke=24 name=Deckel
```

## Punkte und Fangen

Fragt ein Befehl nach einem Punkt, lässt er sich eintippen (siehe [erste-schritte.md](erste-schritte.md)) oder im Modell anklicken. Beim Anklicken rastet der Zeiger an einem Punkt ein. Ein kleines Zeichen zeigt, wo. Sind mehrere Punkte in der Nähe, gilt diese Rangfolge, der höchste gewinnt:

1. Schnittpunkt zweier Kanten, die sich kreuzen (nicht dort, wo sie ein Ende teilen)
2. Ende einer Kante
3. Ecke eines Schnitts, wo die Schnittansicht eine Kante trifft
4. Ecke des Querschnitts im Rahmen des Holzes. Das hilft, wo ein schräges Ende die Ecke verloren hat.
5. der Nullpunkt `0;0;0`. Liegt dort die Ecke eines Holzes, gilt die Ecke.
6. Mitte einer Kante
7. Mitte einer ebenen Fläche, auf die der Zeiger zeigt. Am Ende eines Holzes ist das die Mitte des Querschnitts.
8. Lot auf eine Hilfslinie
9. ein Punkt auf der Kante
10. die Achsen X, Y, Z durch den Nullpunkt und die Parallelen dazu durch den Bezugspunkt
11. die Fläche unter dem Zeiger

Zwischen Punkten gleicher Art gewinnt der nähere. Punkte, die ein anderes Holz verdeckt, zählen nicht. Hilfslinien und Hilfspunkte zählen wie Kanten, ebenso die Linien eines unterlegten Plans.

**Der aktive Punkt.** Wird ein Holz angeklickt, sitzt der aktive Punkt an der Ecke dieses Holzes, die dem Zeiger am nächsten ist. Bei einem Rundholz ist es die Mitte oder der Rand eines Endes. Ein Doppelklick setzt ihn genau dorthin, wo der Zeiger das Holz trifft. Oben in den Eigenschaften stehen seine Koordinaten in Millimetern. Sie lassen sich markieren und kopieren.

Fragt ein Befehl nach dem Punkt, von dem er ausgeht, übernimmt Enter den aktiven Punkt. Der Streifen zeigt ihn vorher an. Das gilt beim Schieben, Kopieren, Verteilen, Strecken, Drehen, Spiegeln, Auftrennen, Schneiden, Bohren und beim Anfang eines neuen Balkens. „schnitt“ nimmt mit Enter das Ende, an dem er sitzt. „spiegeln“ fragt zuerst nach der Richtung. Dort Enter drücken, dann kommt die Frage nach dem Punkt auf der Ebene. Der Punkt muss auf einem der Hölzer liegen, die der Befehl bearbeitet. Sonst bietet das Programm ihn nicht an.

Der aktive Punkt gehört zu seinem Holz und geht mit ihm mit, auch bei getippten Werten. Wird es um 500 in X geschoben, sitzt er 500 weiter an derselben Ecke. Wird es länger oder höher, bleibt er an seinem Ende und seiner Kante. Nach dem Kopieren sitzt er an der ersten Kopie, nach dem Spiegeln weiter am Original. Wird der Befehl rückgängig gemacht, geht der Punkt mit zurück. Wird sein ganzes Ende abgeschnitten, sitzt er an der nächsten Ecke. Nimmt ein schräger Schnitt nur seine Ecke weg, bleibt er dort, wo sie war; dann eine neue anklicken. Wird sein Holz gelöscht, gibt es keinen, bis wieder eins angeklickt wird.

So lässt sich ein Holz mit einer Ecke an eine andere schieben:

1. Das Holz nahe der Ecke anklicken.
2. `schieben` tippen und Enter drücken, dann `punkt` und Enter.
3. Enter drücken. Damit ist die Ecke der Ausgangspunkt.
4. Die Ecke anklicken, an die sie soll.

Stört eine Fangart, lässt sie sich ausschalten. Rechts in der Statuszeile steht für jede ein Schalter mit dem Zeichen, das auch im Modell erscheint. Der Nullpunkt gehört zu den Hauptachsen, sein Zeichen ist ein Kreis mit einem Kreuz. Ist eine Fangart aus, gilt die nächste Art in der Reihenfolge.

<!-- frato: window table 2 -->
| Schalter | Befehl | fängt |
|---|---|---|
| Ecken und Enden | `ecken` | Enden von Kanten und Linien, Ecken der Hölzer und eines Schnitts |
| Mitten | `mitten` | die Mitte einer Kante, einer Linie oder einer ebenen Fläche |
| Kreuzungen | `kreuzungen` | wo sich zwei Kanten oder Linien kreuzen |
| Lot | `lot` | den Punkt einer Hilfslinie, der dem letzten Punkt im rechten Winkel gegenüberliegt |
| Kanten | `kanten` | jede Stelle auf einer Kante oder Linie |
| Hauptachsen | `achsen` | den Nullpunkt, X-, Y- und Z-Achse und ihre Parallelen durch den letzten Punkt |

Der Punkt auf der Fläche unter dem Zeiger lässt sich nicht ausschalten. Das Programm merkt sich die Schalter, auch für den nächsten Start.

### Messen

Knopf „messen“ (O oder Alt+M). Unten in der Befehlszeile steht jetzt „Messen“, und der Knopf ist gelb. Zwei Punkte anklicken oder tippen: `0;0;0`, `@0;0;500` oder `x500` vom ersten Punkt aus. Das Programm zeigt den Abstand und wie weit es in x-, y- und z-Richtung ist (dx, dy, dz). Danach geht es mit dem nächsten Paar weiter. Das letzte Ergebnis bleibt stehen, bis das nächste da ist. Esc oder noch einmal Alt+M beendet das Messen. Das Ergebnis steht dann in der Statuszeile.

Was gemessen wird, hängt davon ab, was angeklickt wird. Schon vor dem zweiten Klick steht am Zeiger, was er ergibt:

| Angeklickt | Ergebnis |
|---|---|
| zwei parallele Kanten oder Flächen | „Rechtwinklig“: das Maß quer zwischen beiden, egal wo geklickt wurde |
| eine Ecke oder Mitte und eine Kante oder Fläche | „Rechtwinklig“: das Lot von dem Punkt auf die Kante oder Fläche |
| zwei Ecken oder Mitten | „Abstand“: von Punkt zu Punkt |
| ins Freie, oder ein getippter Punkt | „Abstand“: von Punkt zu Punkt, mit `@0;0;500` also 500 |

Als parallel gilt, was auf 5 m höchstens einen halben Millimeter abweicht. Sind zwei Kanten oder Flächen nicht parallel, steht das am Ergebnis, und gemessen ist dann von Klick zu Klick. Ändert sich das Modell, verschwindet das Ergebnis.

Falsch geklickt? Esc oder die Rücktaste nimmt den ersten Klick zurück. Erst das nächste Esc beendet das Messen. Beim Winkel ist es genauso.

War gerade ein Befehl offen, wartet er so lange und geht danach dort weiter, wo er war.

**Winkel:** Knopf „winkelmessen“ (Alt+Umschalt+M), gleich neben „messen“. Mit dem Schalter „Abstand | Winkel“ in der Befehlszeile lässt sich auch mitten im Messen wechseln.

![Der Winkel zwischen Sparren und Balken: Bogen und Zahl im Modell, unten in der Leiste die Werte](bilder/winkelmessen.png)

1. Über das Modell fahren. Es leuchtet auf, was ein Klick meint, und am Zeiger steht „Kante“, „Fläche“, „Achse“ oder „Ecke“.
2. Die erste Kante anklicken. In der Leiste stehen sofort ihre Neigung, ihre Länge und ihre Richtung im Grundriss zur X-Achse. So ist die Dachneigung an einem Sparren mit einem einzigen Klick abgelesen.
3. Die zweite Kante anklicken. Im Modell steht der Bogen mit dem Winkel, in der Leiste dazu der Rest bis 180° und beide Neigungen.

Statt einer Kante lässt sich auch eine Fläche anklicken. Zwei Flächen geben den Winkel, in dem sie zueinander stehen, zum Beispiel zwei Dachflächen am Grat. Gemessen wird der Winkel auf der angeklickten Seite. Sind beide parallel, steht statt des Winkels ihr Abstand da. Auf schmalen Flächen nimmt die Mitte die Fläche und der Rand die Kante; das Wort am Zeiger sagt, was gilt. Ein Klick auf eine Zahl in der Leiste kopiert sie.

**Ebene:** Daneben lässt sich wählen, wie auf den Winkel geschaut wird, auch noch nach den Klicks. „wahr“ ist der Winkel im Raum. „wie Ansicht“ misst, was gerade zu sehen ist, und die Zahl geht beim Drehen der Ansicht mit. Bei „Fläche“ die Fläche anklicken, in deren Ebene gemessen wird. „senkrecht zu Z“ ist der Grundriss, „senkrecht zu X“ und „zu Y“ sind die Seitenansichten. Steht eine Kante genau senkrecht auf der Ebene, ist sie darin nur ein Punkt. Das sagt das Programm dann, statt einer Zahl. „In dieser Ebene parallel“ heißt: Von dort gesehen laufen beide gleich, im Raum vielleicht nicht.

**An einer Ecke:** Zuerst eine Ecke anklicken, dann je einen Punkt auf den beiden Schenkeln. Für den Abstand der Ecke von einer Fläche auf „Abstand“ schalten. Tippen lässt sich das auch in einer Zeile:

```
winkelmessen 0;0;0 4000;0;3000 5000;0;0
```

Das Programm sagt: „Der Winkel ist 36,87°, bis 180° fehlen 143,13°.“ Dazu nennt es die Neigung beider Schenkel gegen die Waagerechte.

## Arbeitsebene

Ohne Arbeitsebene liegen die angeklickten Punkte auf den Hölzern. Wo kein Holz ist, liegen sie in der Hauptebene, auf die der Blick geht. Mit einer Arbeitsebene liegt jeder angeklickte Punkt in dieser Ebene. So lässt sich auf einer Wand oder einer Dachfläche zeichnen.

| Knopf | Taste | Wirkung |
|---|---|---|
| „ebene“ | . (Punkt) | Arbeitsebene ist die Fläche, die zuletzt angeklickt wurde |
| „bildebene“ | Alt+H | Arbeitsebene ist eine Ebene, auf die gerade geblickt wird |
| „punktebene“ | | Arbeitsebene ist die Ebene durch drei Punkte, die angeklickt oder getippt werden |
| „frei“ | Alt+. | keine Arbeitsebene |
| „ansehen“ | | die Ansicht dreht sich so, dass der Blick gerade auf die zuletzt angeklickte Fläche geht |
| `längsachse` | Alt+S | Blick entlang der Länge des zuletzt angeklickten Bauteils |
| `breitenachse` | Alt+A | Blick entlang seiner Breite |
| `höhenachse` | Alt+D | Blick entlang seiner Höhe |

Beispiel: Latten auf eine Dachfläche legen. Die Fläche eines Sparrens anklicken, „ebene“ und „ansehen“ wählen. Die Ansicht blickt jetzt gerade auf die Fläche, und jeder weitere Punkt liegt in ihr.

**Durch drei Punkte.** „punktebene“ fragt nach drei Punkten. Eine Arbeitsebene, die schon an ist, gilt dabei nicht: Jeder Punkt im Modell lässt sich anklicken. Danach nimmt Enter die Ebene so, wie die Punkte liegen. Wird stattdessen `lotrecht` getippt, steht sie senkrecht, mit `waagerecht` liegt sie flach, beides durch den ersten Punkt. Das hilft bei einem Aufmaß, dessen Punkte um ein paar Millimeter schwanken. Liegen die drei auf einer Linie, bleibt alles, wie es war, und das Programm sagt es.

**Aus der Ebene heraus.** `n` heißt: senkrecht zur Arbeitsebene. So kommt ein Holz mit seinem Querschnitt auf eine schräge Fläche: Knopf „balken“, den Anfang in der Ebene anklicken, dann `n1200` tippen. Das Holz steht senkrecht auf der Fläche und ist 1200 lang. Minus geht zur anderen Seite. Wird nur `n` getippt, folgt das Ende dem Zeiger auf dieser Linie. Auch beim Schieben, beim Bohren und als Achse beim Drehen geht `n`. Vorn ist bei einer angeklickten Fläche die Außenseite, bei „bildebene“ die Seite, von der geschaut wurde. Ist keine Arbeitsebene an, sagt das Programm es.

## Schieben

Die Hölzer wählen, `schieben` tippen und Richtung und Abstand angeben: `x`, `625`. Ein Ausgangspunkt ist nicht nötig. Minus geht zurück.

**Richtungen.** `x`, `y` und `z` sind die Achsen der Zeichnung. `l`, `b` und `h` sind Länge, Breite und Höhe eines Holzes, auch wenn es schräg liegt. Gemeint ist das zuletzt angeklickte Holz, sonst das zuerst gewählte. Die Frage und die Meldung nennen seine Nummer. Die Zahl darf gleich dahinter stehen: `l-625` ist dasselbe wie `l -625`. Statt der Zahl geht auch ein Punkt. Dann zählt, wie weit er in dieser Richtung vom zuletzt angeklickten Punkt weg ist. Ist nichts angeklickt, erst den Punkt angeben, von dem aus gezählt wird, dann den zweiten. Das gilt beim Schieben, Kopieren, Verteilen, Strecken und Spiegeln.

Auf einer Zeile geht es in einem Zug:

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Holz 1 um 100 nach oben | `schieben #1 z 100` |
| und wieder hinunter | `schieben #1 z -100` |
| in seiner eigenen Länge um 50 zurück | `schieben #1 l-50` |
| in X so weit wie von einem Punkt zum anderen | `schieben #1 x 0;0;0 50;0;300` |
| in mehreren Richtungen zugleich | `schieben #1 @0;0;50` |
| von einem Punkt zum anderen | `schieben #1 0;0;0 0;0;50` |
| ebenso, aber 20 vor dem Ziel halten | `schieben #1 0;0;0 0;0;50 stop_short=20` |

Mit der Maus: Knopf „schieben“, dann auf X, Y oder Z am Achsenkreuz unten links klicken und den Abstand tippen. Oder gleich zwei Punkte im Modell anklicken, von wo und bis wohin. In der Leiste steht unter „Wie“, was gerade gilt. Ein Klick darauf ändert es.

**Abstand zum Ziel.** Soll das Holz nicht bis an den Zielpunkt gehen, sondern davor halten, vor dem zweiten Punkt in der Leiste auf „Abstand, der vor dem Zielpunkt bleibt“ klicken und ihn tippen. Auf einer Zeile heißt er `stop_short`. Gemessen wird auf dem Weg vom ersten zum zweiten Punkt, bei einer Richtung entlang der Richtung. Das geht auch beim Kopieren. Mit einem getippten Abstand statt eines Zielpunkts lehnt das Programm es ab.

Verbindungen folgen dem Holz. Holznägel und Bolzen, die es mit einem anderen verbinden, gehen mit der Stelle mit, an der die beiden verbunden sind: Wird ein Pfosten unter der Pfette entlang geschoben, wandern Zapfenloch und Nagel mit. Eine einfache Bohrung (`bohren`) gehört dagegen zu dem Holz, in dem sie anfängt, und bleibt bei ihm. Teilt das Programm die Sparren eines Daches neu ein, gehen auch die Schrauben an den Kreuzungen mit, und neue Sparren bekommen die gleichen: [An jeder Kreuzung](verbindungen.md#an-jeder-kreuzung). Passt eine Verbindung am neuen Platz nicht mehr, sagt es eine Meldung.

## Kopieren

Kopieren geht auf drei Arten: um einen Abstand weiter (das Übliche), gedreht um eine Achse oder von Punkt zu Punkt. Die Eingabe sagt, was gemeint ist. Die Zahl am Ende ist die Anzahl, ohne sie entsteht eine Kopie. Jede weitere Kopie sitzt noch einmal um dasselbe Maß weiter. Diese Zeilen gelten für gewählte Hölzer. Nichts gewählt? Dann die Hölzer vorn nennen: `kopieren #1 x 625`<!-- frato: pattern -->.

<!-- frato: drawing kopieren -->
<!-- frato: given balken 0;0;0 x3000 | wählen #1 -->
<!-- frato: table 2 expect 2 elements=6 -->
| Aufgabe | Eingabe |
|---|---|
| eine Kopie, 625 weiter in X | `kopieren x 625` |
| vier Kopien, jede 300 weiter zurück in Y | `kopieren y -300 4` |
| zwei Kopien, jede 100 weiter in der Breite des Holzes | `kopieren b100 2` |
| in mehreren Richtungen zugleich, zwei Kopien | `kopieren @1000;0;200 2` |
| von Punkt zu Punkt | `kopieren 0;0;0 0;0;500` |
| gedreht um 90° um die senkrechte Achse durch die Mitte | `kopieren drehen z 90` |
| drei Kopien um den Punkt 0;0;0, bei 90°, 180° und 270° | `kopieren drehen z 0;0;0 90 3` |
| gedreht um die Linie durch zwei Punkte | `kopieren drehen zwei 0;5000;0 1000;5000;0 45` |

Mit der Maus: Hölzer wählen, Knopf „kopieren“, auf X, Y oder Z am Achsenkreuz unten links klicken, den Abstand tippen und zweimal Enter. Zum Drehen erst „Drehen“ anklicken.

Verbindungen zwischen den kopierten Hölzern werden mitkopiert. Eine Verbindung mit einem nicht kopierten Holz entsteht an der Kopie auch, wenn dort etwas so liegt wie beim Original: Wird ein Sparren entlang der Pfette kopiert, hat jede Kopie ihre Kerve. Eine Meldung zählt diese Verbindungen und auch die, die fehlen, etwa weil die Pfette zu kurz ist. Kopien, die genau auf den Originalen lägen, lehnt das Programm ab, zum Beispiel die vierte bei 90°.

Eine ganze Wand, ein Dach oder eine Decke ist auch als Kopie eine Wand, ein Dach oder eine Decke mit eigenen Werten. Wird sie beim Drehen umgekippt, besteht die Kopie aus einfachen Hölzern.

### An andere Hölzer übertragen

Knopf „übertragen“. Was an einem Holz sitzt, etwa Knaggen, Streben oder Laschen mit ihren Bolzen, kommt an andere Hölzer an dieselbe Stelle. Erst wählen, was kopiert wird, dann das Holz nennen, an dem es sitzt, und danach die Hölzer, die dasselbe bekommen.

<!-- frato: drawing uebertragen -->
<!-- frato: given balken 0;0;0 1000;0;0 80 200 | balken 5000;1000;0 5000;3000;0 80 200 | balken 0;5000;1000 2000;5000;1000 80 200 | balken 300;80;50 500;80;50 40 60 | wählen #4 -->
<!-- frato: table 2 expect 1 elements=6 expect 2 elements=8 -->
| Aufgabe | Eingabe |
|---|---|
| Knagge #4 von Balken #1 an #2 und #3 | `übertragen auswahl #1 #2,#3` |
| dasselbe, gemessen vom Ende der Balken | `übertragen auswahl #1 #2,#3 ende` |

Die Stelle zählt vom Anfang des Holzes an seiner unteren linken Kante, und die Kopie ist so gedreht, wie das andere Holz liegt. Sind die Hölzer verschieden lang, sagt `mitte` oder `ende`, von wo gemessen wird. Verbindungen gehen mit wie beim Kopieren: Der Bolzen zwischen Knagge und Balken entsteht auch am anderen Balken. Gekoppelte Hölzer gehen als Ganzes mit.

<!-- frato: drawing main -->

## Verteilen

Knopf „verteilen“. Das Holz wird in gleichen Abständen entlang einer Strecke kopiert, nach Anzahl der Teilstrecken oder nach Abstand. Die Fragen: die Richtung, die Strecke im Ganzen, die Anzahl der Teilstrecken und „End-Element erzeugen?“. Bei der letzten nimmt Enter Nein, `j` ist Ja.

```
verteilen #2 z 1200 4
verteilen #2 0;0;0 0;0;1200 abstand=400
```

Die Strecke ist beide Male 1200 lang und geht nach oben: einmal mit Richtung und Maß, einmal vom ersten zum zweiten Punkt. `4` teilt sie in vier Teile von 300 und ergibt drei Kopien, um 300, 600 und 900 mm versetzt. Mit `abstand=400` kommen zwei Kopien, um 400 und 800 mm versetzt. Eine Kopie um die ganze Strecke (hier 1200) ist das End-Element. Ein `j` am Ende erzeugt es: `verteilen #2 z 1200 4 j`<!-- frato: pattern -->.

Von Punkt zu Punkt mit der Maus: Bei der Frage nach der Richtung gleich den ersten Punkt anklicken, dann den zweiten. Wird dort Enter gedrückt, beginnt die Strecke beim zuletzt angeklickten Punkt. Mit den Verbindungen ist es wie beim Kopieren.

## Drehen

Achse und Winkel in Grad angeben. Die Achse geht durch die Mitte der gewählten Hölzer, wenn kein Punkt genannt ist. Von oben gesehen dreht ein positiver Winkel um Z gegen den Uhrzeigersinn.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Holz 2 um 90° im Grundriss, um seine Mitte | `drehen #2 z 90` |
| um die senkrechte Achse durch einen Punkt | `drehen #2 z 0;0;0 90` |
| um die Linie durch zwei Punkte | `drehen #2 zwei 0;0;0 0;0;1000 -90` |
| um eine schräge Achse durch einen Punkt | `drehen #2 0;0;0 1;1;0 180` |
| um 0;0;0, bis das, was zu 400;300;0 zeigt, an der X-Achse liegt | `drehen #2 z 0;0;0 400;300;0 x` |
| um 0;0;0, bis das, was zu 400;300;0 zeigt, zu 0;900;0 zeigt | `drehen #2 z 0;0;0 400;300;0 0;900;0` |

Mit der Maus: Knopf „drehen“, die Achse am Achsenkreuz unten links oder in der Liste anklicken, den Winkel tippen und Enter. Oder eine Kante im Modell anklicken: Sie leuchtet unter dem Zeiger auf, und ein Klick nimmt sie als Achse, mit Richtung und Ort. Bei einem Rundholz ist es seine Mittelachse. Eine senkrechte Kante dreht von oben gesehen gegen den Uhrzeigersinn, mit Minus andersherum. Bei einer liegenden oder schrägen Kante zählt, ob sie am weitesten in Richtung X, Y oder Z geht: Von dem Ende her gesehen, das in dieser Richtung weiter vorn liegt, dreht es gegen den Uhrzeigersinn. Schon vor dem Klick zeigt das Modell blass, wie es mit 90° um die Kante läge. Werden dagegen zwei Ecken angeklickt, dreht sich alles um die Linie durch beide. Die Buchstaben L, B und H nehmen Länge, Breite oder Höhe des Holzes als Achse.

Bei der Frage nach dem Winkel stehen 90° bereit, Enter nimmt sie. Jedes `O` dreht um 90° weiter, und das Modell zeigt blass, wie alles danach liegt.

Heißt die Frage „Winkel, oder von Punkt“, lassen sich statt der Zahl auch zwei Punkte anklicken, erst „von Punkt“, dann „nach Punkt“. In der Leiste steht das als „oder: von … nach …“, ein Klick darauf führt hin. Nach dem ersten Punkt dreht sich das Holz blass mit dem Mauszeiger mit, und daneben steht der Winkel.

**Eine Kante ausrichten:** Der Winkel muss nicht bekannt sein. Nach der Achse eine Ecke anklicken, um die gedreht wird, und bei der Frage nach dem Winkel einen zweiten Punkt auf der Kante. Dann angeben, wohin die Kante soll: mit einem dritten Punkt, auf den sie zeigen soll, oder mit dem Buchstaben X, Y oder Z oder einem Klick aufs Achsenkreuz, damit sie an dieser Achse liegt. An eine Achse gelegt geht sie den kürzeren Weg, also nie um mehr als 90°. Es zählt nur, was in Richtung der Drehachse zu sehen ist: Bei Z ist egal, wie hoch die Punkte liegen. Beim Kopieren mit „Drehen“ geht es genauso.

## Ausrichten: bündig oder dagegen

Knopf „ausrichten“. Die Hölzer wählen, die Seite angeben und das Teil anklicken, nach dem sie sich richten. Jedes Holz geht für sich so weit, bis seine Seite bündig mit derselben Seite dieses Teils liegt. Statt des Teils lässt sich ein Punkt anklicken.

<!-- frato: drawing ausrichten -->
<!-- frato: given balken 0;0;0 x5000 120x200 | balken 0;1000;500 x3000 80x100 | balken 0;2000;800 x3000 80x100 | wählen #2,#3 -->
<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Oberseiten auf die Höhe der Oberseite von Balken 1 | `ausrichten oben teil=#1` |
| auf Balken 1 legen | `ausrichten oben teil=#1 lage=außen` |
| von hinten an Balken 1, mit 20 Luft | `ausrichten hinten teil=#1 lage=außen abstand=20` |
| mittig zu Balken 1 in der Breite | `ausrichten mittey teil=#1` |
| Unterseiten auf Höhe 2500 | `ausrichten unten punkt=0;0;2500` |

<!-- frato: drawing main -->

Links ist −X, rechts +X, vorn −Y und hinten +Y. Gemessen wird am fertigen Holz mit seinen Schnitten und Zapfen; bei einem schrägen zählt die äußerste Ecke. Der Abstand geht nach außen, mit Minus nach innen. Gekoppelte Hölzer gehen gemeinsam, ebenso eine Wand, von der alle Teile gewählt sind.

## Länge ändern

Das Holz nahe an dem Ende anklicken, das sich ändern soll. Dann Knopf „länge“ und die Änderung tippen: `länge 500`<!-- frato: pattern -->. Ist nichts angeklickt, fragt das Programm nach dem Ende. Dann genügt ein Klick ans Holz, nahe an diesem Ende. Sind mehrere Hölzer gewählt, ändert sich jedes an seinem eigenen Ende, das dem Klick am nächsten liegt. Die Leiste nennt das Ende; ein Klick darauf fragt noch einmal danach. `länge` bewegt das angeklickte Ende, die Länge in den Eigenschaften dagegen hält es fest und bewegt das andere.

Auf einer Zeile lässt sich das Ende auch nennen: `länge Hölzer Ende Änderung`<!-- frato: pattern -->. „Ende“ ist `anfang` oder `ende`, so wie das Holz gezeichnet wurde. Eine positive Zahl verlängert, eine negative kürzt. Bei 0 ändert sich nichts: Das Programm sagt es und legt keinen Schritt zum Zurücknehmen an. Die Verbindungen folgen.

```
länge #2 ende 500
länge #2 ende -200
```

Statt der Änderung lässt sich der Punkt nennen, bis zu dem das Ende gehen soll. Jedes Holz wird dann für sich so lang, wie es sein muss, mit einem geraden Ende auf der Höhe des Punkts:

```
länge #2,#4 anfang bis=0;0;0
```

So reichen Pfosten verschiedener Länge alle bis auf den Boden.

Oder die neue Länge nennen. Gemeint ist das fertige Teil, mit seinen Zapfen und ohne das, was Schnitte wegnehmen. Hört ein Holz an diesem Ende an einer Verbindung auf, nennt das Programm sie und ändert nichts. Mehrere Hölzer werden in einem Schritt alle gleich lang, auch wenn sie vorher verschieden waren:

```
länge #2,#4 ende länge=2600
```

Ist ein Holz länger gezeichnet, als es nach seinen Schnitten zu sehen ist, macht `sichtbar=ja` beides gleich, siehe weiter unten bei „Kappen“.

## Bis an eine Fläche

Die Balken wählen, dann Knopf „bisfläche“, und im Modell die ebene Fläche anklicken, an der sie enden sollen, zum Beispiel die Unterseite eines Sparrens oder einer Platte. Jeder Balken wird an dem Ende, das der Fläche näher ist, so lang oder so kurz, wie er sein muss, und entlang der Fläche geschnitten. Die Fläche zählt auch über ihren Rand hinaus.

Auf einer Zeile steht statt der Fläche die Richtung quer zu ihr und einen Punkt darauf. Hier fällt sie um 1 auf 2:

```
bisfläche #2,#4 0;1;2 0;0;2700
```

Der neue Schnitt ersetzt die Endschnitte, die an diesem Ende waren, und das Programm nennt sie. Also lässt sich auch zu einer anderen Fläche wechseln. Der Schnitt ist ein Stirnschnitt: Er bleibt am Ende des Balkens, folgt der Fläche aber nicht, wenn sie sich später bewegt. Soll ein Balken einem anderen folgen, dient dazu „anpassen“. Hält eine Verbindung einen Balken an diesem Ende oder läuft die Fläche fast in seiner Richtung, nennt das Programm ihn und ändert nichts.

## Querschnitt ändern

Knopf „querschnitt“. Befehl `querschnitt Hölzer Breite Höhe`<!-- frato: pattern -->. Rundhölzer haben statt Breite und Höhe `durchmesser`, Platten haben `dicke`. Nicht Angegebenes bleibt.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Balken 1 bis 4 auf 14 × 14 | `querschnitt #1-4 140x140` |
| Balken 40 höher, die Oberseite bleibt | `querschnitt #5 höhe=240 bleibt=oben` |
| Rundholz auf 18 cm | `querschnitt #11 durchmesser=180` |
| Platte auf 22 mm | `querschnitt #12 dicke=22` |
| Platte auf 22 mm, die Oberseite bleibt | `querschnitt #12 dicke=22 bleibt=oben` |

Ohne weitere Angabe bleibt die Achse, wo sie ist, und das Holz wächst nach allen Seiten gleich. Eine Platte wächst nur nach einer Seite: weg von der Fläche, auf der sie gezeichnet ist. Aus 18 auf Höhe 0 wird mit `dicke=22`<!-- frato: pattern --> also 0 bis 22. Soll die andere Fläche bleiben, bei einer liegenden Platte `bleibt=oben`<!-- frato: pattern --> nehmen, dann reicht sie von −4 bis 18. `bleibt` hält eine Seite fest (`oben`, `unten`, `links`, `rechts`) oder eine Kante (`obenlinks`, `obenrechts`, `untenlinks`, `untenrechts`). Links und rechts gelten vom Anfang des Holzes aus gesehen. Es lässt sich auch ein Punkt angeben (`punkt=0;0;500`): Dann bleibt die Seite, die zu ihm schaut.

Die Verbindungen bleiben und werden neu gerechnet. Eine Strebe, die am Pfosten endet, wird kürzer, wenn er dicker wird. Der Holznagel in ihrem Zapfen wandert mit. Die Meldungen sagen, welche Hölzer jetzt eine andere Länge haben, welche Verbindung nicht mehr passt (etwa ein Zapfen, der breiter ist als das Holz) und welche Hölzer nur anlagen und darum nicht mitgegangen sind.

Dasselbe geht über die Attribute: `attribute #1-4 querschnitt=140x140`<!-- frato: pattern -->, bei Rundholz `querschnitt=ø180`, bei Platten `querschnitt=22`.

## Hölzer kippen und wenden

Knopf „kippen“ oder Umschalt+O dreht jedes gewählte Holz dort, wo es liegt, um die eigene Längsachse, von hochkant auf flach. Das Modell zeigt blass, wie es danach liegt, und Enter führt es aus.

- **Weiter um 90°:** Taste `O` oder ein Klick auf den Drehpfeil in der Befehlszeile. Nach dreimal liegt alles wie vorher, nach viermal kippt Enter wieder um 90°.
- **Anderer Winkel:** Den Winkel tippen und zweimal Enter drücken.
- **Über eine Kante:** Einen Punkt anklicken. Gedreht wird dann um die Linie, die längs durch diesen Punkt geht. Mehrere Hölzer drehen sich dabei alle zusammen um diese eine Linie.
- **Was bleibt:** Bei der Frage „Um“ stehen dafür die Knöpfe „Eigene Achse“, „Unten bleibt“ und „Oben bleibt“. Damit dreht sich jedes Holz für sich. Enter nimmt die eigene Achse, wenn nichts anderes gewählt ist.

`wenden` dreht um 180°, die Oberseite kommt nach unten. **Neu seit 0.7.0:** Bisher waren es bei `wenden` ohne Winkel 90°, das heißt jetzt `kippen`.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Balken 1 bis 4 flach legen, die Achse bleibt | `kippen #1-4` |
| dasselbe, die Unterseite bleibt auf ihrer Höhe | `kippen #1-4 bleibt=unten` |
| Balken über die Kante durch einen Punkt kippen | `kippen #1 0;0;0` |
| Balken um 45° | `kippen #1 45` |
| Balken umdrehen, oben nach unten | `wenden #1` |

Mit `drehen` drehen sich dagegen immer alle gewählten Hölzer zusammen um eine gemeinsame, frei wählbare Achse. Ein Pfosten hat weder Unter- noch Oberseite und dreht sich immer um seine Achse. Die Verbindungen bleiben an ihrem Ort und werden neu gerechnet: Der Zapfen von unten sitzt danach wieder in der Unterseite. Bohrungen, Kerben und Schnitte, die nur dieses eine Holz haben, drehen sich mit.

## Umwandeln: Balken, Platte, Bohrung

Befehl `umwandeln`: Aus einem Kantholz wird eine Platte (`platte`), aus einer rechteckigen Platte ohne Öffnungen ein Balken (`balken`) und aus einem Rundholz eine Bohrung (`bohrung`). Das Holz bleibt, wo es ist, und behält Nummer, Name und Material. So kommt ein breites Brett in die Plattenliste, oder eine Platte lässt sich wie ein Balken verbinden.

```
umwandeln #12 balken
umwandeln #12 platte
```

Schnitte, Ausklinkungen, Bohrungen und Verbindungsmittel bleiben im Holz. Zapfen, Blätter, Stirnschnitte und andere Verbindungen, die nur ein Balken haben kann, entfallen; die Meldungen nennen sie.

Ein Rundholz bohrt alle Teile, durch die seine Achse läuft, so tief, wie es darin steckt, und ist danach weg. Steckt es wie ein Dübel mit jedem Ende in einem anderen Teil, bekommt jedes seine eigene Bohrung.

## Strecken: länger, breiter, höher

Strecken ändert die gewählten Hölzer in ihrer Länge, Breite oder Höhe, jedes für sich. Üblich ist die Länge: `strecken`, dann das Maß. Minus macht kürzer. Mit einem Gleichheitszeichen davor ist es das neue Maß.

<!-- frato: drawing strecken -->
<!-- frato: given balken 0;0;0 x3000 80x200 | platte 0;1000;0 2000 1000 18 | wählen #1 -->
<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| 500 länger, am Ende | `strecken 500` |
| 250 länger, mit Buchstabe | `strecken l 250` |
| auf 2400 lang | `strecken =2400` |
| am Anfang 100 kürzer | `strecken -100 anfang` |
| 20 breiter, auf beiden Seiten gleich viel | `strecken b 20` oder `strecken breite 20` |
| auf 240 hoch, die Unterseite bleibt | `strecken höhe =240 unten` |
| Platte 2 um 250 schmaler und auf 22 dick | `strecken #2 breite -250` und `strecken #2 dicke=22` |
| bis zu einem Punkt lang | `strecken l 5000;700;0` |

Die Buchstaben `l`, `b` und `h` meinen Länge, Breite und Höhe des Holzes, wie die ganzen Wörter.

**Bis zu einem Punkt:** Zuerst „Länge“, „Breite“ oder „Höhe“ wählen. Ein Klick davor verschiebt eine Seite. Dann bei der Frage „Um“ einen Punkt anklicken oder tippen. Das Ende, das näher am Punkt liegt, geht bis auf seine Höhe, längs des Holzes gesehen, und das andere bleibt. Bei Breite und Höhe geht genauso die nähere Seite dorthin. Sind mehrere Hölzer gewählt, reicht jedes für sich bis zu diesem Punkt.

Mit der Maus: Das Holz nahe an dem Ende anklicken, das sich bewegen soll, dann Knopf „strecken“, das Maß tippen und zweimal Enter. Für Breite, Höhe oder Dicke vorher in der Liste anklicken.

Ohne Angabe bewegt sich bei jedem Holz das Ende, das dem letzten Klick am nächsten liegt. Lag der Klick an keinem der gewählten Hölzer, fragt das Programm nach dem Ende. Ist nichts angeklickt, ist es das hintere. Bei Breite und Höhe bleibt die Achse, wo sie ist. Eine Platte wird von der Fläche weg dicker, auf der sie gezeichnet ist; `strecken #2 dicke =22 oben`<!-- frato: pattern --> hält stattdessen ihre Oberseite fest. `oben`, `unten`, `links` oder `rechts` hält eine Seite fest. Bei einer Platte mit Stufen oder Schrägen wandert mit, was jenseits ihrer Mitte liegt. Die Verbindungen folgen. Ist eine ganze Wand, ein Dach oder eine Decke gewählt, deren eigene Werte ändern oder die Seite nehmen.

<!-- frato: drawing main -->

### Eine Seite verschieben

Damit wird eine Halle breiter, ohne etwas neu zu verbinden: Eine Seite verschiebt sich, die andere bleibt, und was dazwischen liegt, wird länger. Sobald eine Richtung genannt ist, ist die Seite gemeint.

Die Hölzer wählen, die sich verschieben sollen, also etwa die Pfosten und die Fußpfette der rechten Seite. Was nur an ihnen hängt (Streben, Sparren), geht von selbst mit. Der Binderbalken, der von der bewegten zur festen Seite reicht, wird länger. Geht es nach oben oder unten, werden freistehende Pfosten länger oder kürzer, ihr Fuß bleibt. Gehen alle Sparren, die auf einer Mittelpfette liegen, mit ihrer Fußpfette mit, geht auch die Mittelpfette mit. Ihre Stützen stehen auf einem Balken, der mitgeht, oder werden oben länger.

<!-- frato: pattern table 2 -->
| Aufgabe | Eingabe |
|---|---|
| die gewählten Hölzer 500 nach rechts, der Rest folgt | `strecken x 500` |
| Pfosten 4 und Pfette 22 um 500 nach rechts | `strecken #4,#22 x 500` |
| alles ab X = 5000 um 500 nach rechts | `strecken kasten 5000;0;0 20000;0;0 x 500` |
| 300 höher: Binderbalken und Fußpfetten wählen | `strecken z 300` |

Ein Dach mit eigenem Umriss, das nur zum Teil im Kasten liegt, bleibt stehen. Die Meldung nennt dann die fertige Zeile, die es mitnimmt: `dachdaten … umriss=…`<!-- frato: pattern --> mit den neuen Ecken. Ein Klick darauf genügt.

Mit der Maus: Hölzer wählen, Knopf „strecken“, auf X, Y oder Z am Achsenkreuz unten links klicken und den Abstand tippen.

Soll die Seite entlang der Länge, Breite oder Höhe eines Holzes gehen, gehört das Wort dazu: `strecken seite h 200`<!-- frato: pattern --> verschiebt die Seite um 200, `strecken h 200`<!-- frato: pattern --> macht jedes Holz um 200 höher.

Ein kleines Beispiel: zwei Pfosten unter einem Balken. Der rechte Pfosten rückt 500 nach rechts, und der Balken wird um 500 länger.

<!-- frato: new -->

```
balken 0;0;0 @0;0;2500 100x100 name=Pfosten
balken 5900;0;0 @0;0;2500 100x100 name=Pfosten
balken 0;0;2500 x6000 100x200 name=Binderbalken
zapfen #1 #3
zapfen #2 #3
strecken #2 x 500
```

Statt der Hölzer lässt sich ein Kasten zwischen zwei Ecken angeben (`kasten`). Alles darin verschiebt sich, und Hölzer mit einem Ende darin werden länger. Liegen beide Ecken in einer Richtung gleich weit, wie oben in Y und Z, hat der Kasten dort keine Grenze.

**Am Dach** rückt der First mit, wenn sich nur eine Seite bewegt. Ein gleichseitiges Dach bleibt gleichseitig: Bei 500 mehr Breite geht der First um 250 zur Seite. Was dabei bleiben soll, sagt `bleibt`:

| Eingabe | Was geschieht |
|---|---|
| `bleibt=neigung` (Vorgabe) | Beide Sparren behalten ihre Neigung und werden länger. Der First kommt höher, bei 45° um 250. |
| `bleibt=höhe` | Der First bleibt auf seiner Höhe. Beide Seiten werden flacher. |
| `bleibt=first` | Der First bleibt, wo er ist. Nur die bewegte Seite wird flacher, das Dach hat danach zwei verschiedene Neigungen. |

Die Meldung nennt die Maße und die neue Neigung. Die Kerven bleiben so tief, wie sie waren. Gehen auch Mittelpfetten und ihre Stützen mit, nennt die Meldung sie. Firstpfette, Stützen darunter, Kehlbalken und Latten gehen mit: Die Firststütze rückt auf dem Binderbalken weiter und wird oben länger. Liegt eine Firstpfette unter den Sparren, ist mit der Höhe die der Pfette gemeint.

Was nicht folgen kann, bleibt, wie es war, und eine Meldung nennt es mit dem Grund. Das ist zum Beispiel eine Strebe von der Firststütze zum Sparren. Sie muss von Hand neu gesetzt werden. Wände, Dächer und Decken gehen ganz mit oder gar nicht. Ihre Maße werden an ihnen selbst geändert.

**Reihen.** Gehen von zwölf losen Sparren nur die letzten mit, ist danach ein Feld breiter als die anderen. Das merkt das Programm bei Reihen ab fünf gleichen Hölzern. Die Meldung nennt die beiden Sparren, den neuen und den alten Abstand und die fertige Zeile, die das Feld wieder teilt, zum Beispiel `verteilen #24 0;0;0 940;0;0 2`<!-- frato: pattern --> beim [Carport](carport.md#länger-machen). Das neue Holz bekommt Kerven und Bolzen wie beim Kopieren. Die Sparren eines Daches teilt das Programm selbst neu ein.

## Spiegeln

Knopf „spiegeln“, dann die Richtung und der Abstand. Der Abstand ist das lichte Maß zwischen Original und Spiegelbild. Bei 0 berühren sie sich, mit Minus liegt das Bild auf der anderen Seite. Statt des Abstands lässt sich ein Punkt anklicken: Durch ihn geht dann die Ebene, an der gespiegelt wird. Die letzte Frage zeigt in der Vorschau, ob die Originale bleiben. Direkt nach dem Spiegeln lässt sich das noch mit dem Knopf in der Meldung ändern.

<!-- frato: drawing spiegeln -->
<!-- frato: given balken 0;0;0 x3000 80x200 | wählen #1 -->
<!-- frato: table 2 expect 1 elements=2 -->
| Aufgabe | Eingabe |
|---|---|
| Spiegelbild in X, 500 frei dazwischen | `spiegeln x 500` |
| in der Breite des Holzes, die beiden berühren sich | `spiegeln b0` |
| an der Ebene durch einen Punkt | `spiegeln y 0;1000;0` |
| dasselbe, aber ohne Original | `spiegeln y 0;1000;0 nein` |

<!-- frato: drawing main -->

Die Ebene lässt sich auch mit einem Punkt und der Richtung nennen, die senkrecht auf ihr steht: `spiegeln Hölzer Punkt Normale`<!-- frato: pattern -->. Soll das Original bleiben, gehört `copy=ja` dazu. In der Leiste dafür bei der Frage nach der Richtung Enter drücken.

Verbindungen zwischen den gespiegelten Hölzern werden mit ihren Werten mitgespiegelt. Eine Verbindung mit einem nicht gespiegelten Holz wird mit dem verbunden, was dort so liegt wie beim Original. Liegt dort nichts, sagt es eine Meldung.

Beispiel siehe oben beim Binder.

## Durchschneiden, Verschweißen, Kappen

**Durchschneiden** (Knopf „durchschneiden“) macht aus einem Balken oder einer Platte an einer Ebene zwei Stücke, quer oder der Länge nach. Einen Punkt auf der Ebene und die Richtung angeben, die senkrecht auf ihr steht. Mit `gap=50` wird eine Scheibe von 50 mm Dicke herausgeschnitten. Steht die Ebene schräg zum Balken, bekommen beide Teile einen Kappschnitt. Verbindungen gehen an das Teil, an dem sie sitzen. Wirkt eine auf beide Teile, etwa eine Abschrägung der Länge nach oder eine Ausklinkung für zwei Hölzer, behalten beide ihren Schnitt. Wird mitten in einem Zapfenloch oder dicht daneben getrennt, gehört die Verbindung zu beiden Stücken: Wird der Riegel verschoben, wandert das Loch mit, auch von einem Stück ins andere. Die Meldungen sagen, wohin die Verbindungen gehen. Lässt sich eine nicht teilen, nennt eine Meldung sie und das Teil, dem der Schnitt fehlt. Auch eine Bohrung, die sich dabei verändert, wird genannt. Was schon abgeschnitten war, kommt nicht wieder: Ist auf einer Seite der Ebene vom Holz nichts mehr übrig, entsteht dort kein Teil. Würde sich gar nichts ändern, lehnt das Programm ab.

<!-- frato: new -->
```
balken 0;0;0 x3000 120x200
durchschneiden #1 1500;0;0 x lücke=50
```

Ein Balken von 3000 mm Länge, an der Ebene X = 1500 mit 50 mm Lücke getrennt, wird so zu zwei Stücken von je 1475 mm. Es sind jetzt zwei Hölzer, jedes mit eigener Nummer; die Meldung nennt beide. Soll nur eine Seite übrig bleiben, dient dazu „kappen“.

**Der Länge nach durchschneiden** geht mit demselben Befehl, die Richtung zeigt dann quer zum Holz:

<!-- frato: new -->
```
balken 0;0;0 x4000 100x200
durchschneiden #1 0;40;0 y lücke=4
```

Aus einem Balken 100x200 werden zwei Hölzer von 38x200 und 58x200, beide 4000 mm lang; 4 mm nimmt die Säge. Läuft die Ebene schräg durch den Querschnitt oder wird das Holz zum Ende hin schmaler, bekommt jedes Stück den kleinsten Querschnitt, in den es passt, und einen Kappschnitt der Länge nach. So stehen in den Listen die Zuschnittmaße.

Bohrungen, Aussparungen und Schnitte gehen an das Stück, in dem sie sitzen, oder an beide. Eine Verbindung bleibt eine, wenn sie am Stück genau dasselbe wegnimmt wie vorher am ganzen Holz, etwa ein Zapfenloch. Sonst wird sie aufgelöst, und die Stücke behalten ihre Schnitte als eigene. Die Meldungen sagen es.

Eine **Platte** wird genauso durchgeschnitten, in jeder Richtung und auch durch einen Ausschnitt hindurch. Zerfällt sie dabei in mehr als zwei Teile, wird jedes eine eigene Platte. Mit der Richtung quer zur Fläche werden aus einer dicken Platte zwei dünnere.

<!-- frato: new -->
```
platte 0;0;0 2000 1000 20
durchschneiden #1 500;0;0 x
durchschneiden #1 0;0;8 z
```

Nicht möglich ist der Schnitt der Länge nach bei Rundhölzern und bei Körpern aus anderen Programmen: sie kopieren und mit „kappen“ von beiden je eine Seite wegnehmen. Ginge eine Aussparung ganz durch eines der Stücke, sodass es auseinanderfiele, lehnt das Programm ab. Das Holz dort zuerst quer durchschneiden. Auch eine Bohrung, deren Achse genau im Schnitt liegt, lässt sich nicht aufteilen: Den Schnitt oder die Bohrung verschieben.

**Zerteilen** (Knopf „zerteilen“) schneidet Hölzer auf einmal in mehrere Teile. `parts` gibt die Anzahl gleicher Teile an, `spacing` die Länge eines Teils; der Rest bleibt am Ende. Ohne weitere Angabe wird jeder Balken entlang seiner eigenen Achse geteilt:

<!-- frato: new -->
```
balken 0;0;0 x6000 120x200
zerteilen #1 parts=3 art=half_lap länge=400
```

So werden aus einem Balken von 6000 mm drei, die mit geraden Blättern gestoßen sind. `kind` sagt, was an jeder Teilung sitzt: `cut` = ein einfacher Schnitt (Vorgabe, auf Wunsch mit `gap` als Lücke zwischen den Teilen), `half_lap` = gerades Blatt, `scarf` = schräges Blatt, `hooked` = Hakenblatt. `length` ist die Länge des Stoßes, ohne Angabe die doppelte Höhe, `clearance` die Luft vor seinen Enden. Jeder Stoß ist eine eigene Verbindung und lässt sich mit „ändern“ anpassen.

`gap` rechnet das Sägeblatt ein. Jedes Teil wird so lang wie verlangt, und die Lücken gehen vom Rest ab: 6000 mm mit `spacing=2500 gap=5` geben 2500, 2500 und 990.

Zwei Punkte `from` und `to` teilen mehrere Hölzer an denselben Stellen, rechtwinklig zur Strecke zwischen den Punkten. Mit `ends=ja` wird auch an beiden Enden der Strecke geschnitten, dort immer ohne Stoß:

<!-- frato: new -->
```
balken 0;0;0 x6000 120x200
balken 0;800;0 x6000 120x200
zerteilen #1,#2 parts=2 von=1000;0;0 bis=5000;0;0 enden=ja
```

Verbindungen gehen dabei an die Teile, an denen sie sitzen, wie beim Durchschneiden. Alle Schnitte zusammen sind ein Schritt beim Rückgängigmachen. Passt ein Stoß nicht, weil die Teile zu kurz für ihn sind, bleibt alles, wie es war.

**Verschweißen** (Knopf „verschweißen“) fügt Balken gleichen Querschnitts, die Ende an Ende in einer Linie liegen, zu einem Balken zusammen. Alles andere lehnt das Programm ab und nennt den Grund. Verbindungen an den Stellen, die nach innen rücken, entfallen, und eine Meldung nennt sie. Ein Schnitt längs an nur einem der Balken endet dort, wo dieser Balken aufhörte. Er wird dafür zur Aussparung. Eine Bohrung der Länge nach bleibt so lang, wie sie war. Nimmt eine andere Verbindung jetzt auch im Nachbarn Holz weg, etwa eine schräge Bohrung, sagt es eine Meldung. Hat einer der Balken eine eigene Farbe, behält der neue sie. Bei verschiedenen Farben bleibt die des vorderen, und eine Meldung sagt es.

<!-- frato: new -->
```
balken 0;0;0 x2000 120x200
balken 2000;0;0 x1000 120x200
verschweißen #1,#2
```

**Kappen** (Knopf „kappen“) schneidet jedes Holz an einer Ebene ab. Angegeben werden ein Punkt auf der Ebene, die Normale und ein Punkt auf der Seite, die stehen bleibt. Der Schnitt bleibt eine Verbindung und folgt dem Holz. Andere Schnitte (Stirnschnitt, Ausklinken, Anpassen) stehen in [verbindungen.md](verbindungen.md). Ihre Knöpfe stehen hier in der Gruppe „Schneiden“. „anpassen“ steht außerdem im Reiter „Verbinden“ bei den Verbindungen.

<!-- frato: drawing main -->
```
kappen #1 1000;0;0 x 0;0;0
```

Beim Kappen bleibt das Holz so lang gezeichnet, wie es war: Ohne den Schnitt ist es wieder lang. Die Meldung sagt es, zum Beispiel „gezeichnet bleibt 8000,0“, und in den Eigenschaften steht die gezeichnete Länge klein unter der Länge. Daneben erscheint dann „auf sichtbare Länge“. Ein Klick darauf setzt beide gezeichneten Enden dorthin, wo das Holz zu Ende ist. Das Holz sieht danach genauso aus. Schnitte, die dann nichts mehr schneiden, fallen weg, und eine Meldung nennt sie. Auf einer Zeile geht das mit `sichtbar=ja`:

<!-- frato: new -->
```
balken 0;0;0 x8000 80x180
kappen #1 6700;0;0 x 0;0;0
länge #1 sichtbar=ja
```

Danach ist der Balken 6700 lang gezeichnet, und der Schnitt ist weg. Zählt eine Verbindung ab dem gezeichneten Ende und nimmt dort noch Holz weg, zum Beispiel ein schräger Stirnschnitt, ändert das Programm nichts und nennt sie. Dasselbe gilt, wenn ein anderes Holz dabei einen Schnitt verlöre, etwa eine Überblattung hinter dem Kappschnitt. Schneidet eine Bohrung am neuen Ende noch ins Holz, bleibt es bis zu ihrem Rand gezeichnet, und eine Meldung sagt es.

## Auswählen

Die meisten Befehle arbeiten mit der Auswahl. Gewählte Hölzer sind in der Ansicht blau umrandet. Die Statuszeile zählt sie, die Eigenschaften zeigen, was sie gemeinsam haben.

- Mit der Maus: siehe [erste-schritte.md](erste-schritte.md).
- Knopf „wählen“, Befehl `wählen Hölzer`<!-- frato: pattern -->. `mode=add` fügt hinzu, `mode=remove` nimmt heraus, `mode=all` wählt alles, `mode=none` nichts. `mode=last` holt die vorige Auswahl zurück, auch wenn dazwischen nichts gewählt war, und beim nächsten Mal wieder die andere (Taste 9 oder Umschalt+Esc). `name=Pfette` wählt, was so heißt: Ein Teil des Namens genügt, groß oder klein geschrieben, und die Meldung nennt die Anzahl. `geschoss=EG` wählt, was zu diesem Geschoss gehört.
- Knopf „gleiche“, Befehl `gleiche`: Fügt der Auswahl alle Hölzer hinzu, die den gewählten gleichen. Gleich heißt ohne weitere Angabe: Art, Material, Querschnitt und Länge. Es geht auch nach Farbe, Name, Gruppe, Untergruppe, Bemerkung, Geschoss, Positionsnummer oder gleicher Bearbeitung („Gleiches Teil“) auswählen, nach Breite, Höhe oder Länge allein, nach denselben Arten von Verbindungen, nach der Baugruppe oder nach Berührung der gewählten. Mit `field=` und dem Schlüssel eines [eigenen Feldes](listen.md) kommt dazu, was dort denselben Wert hat.
- Beim Eintippen: `#12`, `#1,#4`, `#1-4`, `alle`, `auswahl`.

<!-- frato: drawing main -->
```
wählen #1,#2
gleiche by=kind,material
gleiche by=width,joints
wählen wie=none
wählen wie=last
wählen wie=none
```

**Nach Attributen wählen.** Gesucht sind gelbe Hölzer im EG, 60 oder 160 mm breit, und die Stahlträger IPE 200 im 1. OG. Von den Hölzern sollen nur die 160 mm hohen bleiben:

1. In „Sicht“ zur Gruppe „Auswählen“ hinunterscrollen und dort auf **nach Attribut** klicken. Links „Art“ wählen, rechts „Holz“ anhaken. Ebenso „Farbe“ → „Gelb“, „Breite“ → „60 mm“ und „160 mm“, „Geschoss“ → „EG“. Beide Breiten zählen. Die Zahl am Wert sagt, wie viele sichtbare Teile dazu passen, wenn die anderen Häkchen dieser Runde gelten.
2. **Nächste Runde** (Tab): „Dazu“ stehen lassen. „Art“ → „Stahl“, „Querschnitt“ → „IPE 200“, „Geschoss“ → „1. OG“.
3. Noch einmal Tab, dann **Nur davon**. „Art“ → „Holz“ und „Höhe“ → „160 mm“. Ohne „Holz“ würde die Höhe für **alle Arten** gelten. „Weg davon“ nimmt stattdessen die Treffer heraus.
4. Die schraffierten Teile und die Gesamtzahl prüfen. **Übernehmen** (Enter) setzt die ganze Auswahl auf einmal. In einer leeren Runde führt Umschalt+Tab zur vorigen zurück.

Wer einen Befehl tippt, schreibt in der Befehlszeile. Von dort führt F6 zur offenen Leiste zurück. Die Runden bleiben auch beim Wechsel auf einen Plan erhalten. Solange die Vorschau zu sehen ist, nimmt kein Befehl stillschweigend die bisherige Auswahl. Erst übernehmen, die Leiste schließen oder die gemeinten Teile mit # nennen.

Mit der Tastatur: Strg+Leertaste, „nach Attribut“ suchen, Enter. Mit ↑ und ↓ blättern, mit → zu den Werten, mit ← zurück zum Attribut und nochmals ← zur Art der Runde. Die Leertaste setzt und löst Häkchen. Die Suche blendet nur Zeilen aus. Für einen Bereich „Von“ und „Bis“ ausfüllen, zum Entfernen beide leeren. Ein Feld mit → oder Leertaste bearbeiten, mit Tab zum nächsten, mit Enter bestätigen. Esc verwirft die Eingabe, geht von den Werten zurück und schließt schließlich ohne Übernahme.

Dasselbe in der Befehlszeile:

<!-- frato: drawing auswahl given beam 0;0;0 x3000 60 160 colour=yellow | beam 0;300;0 x3000 160 160 colour=yellow | beam 0;600;0 x3000 60 120 colour=yellow | steelbeam 0;900;0 x3000 "IPE 200" | select #1-3 | storey EG | select #4 | storey "1. OG" -->
```
wählen nach="art=Holz; farbe=gelb; breite=60,160; geschoss=EG"
wählen nach="art=Stahl; profil=IPE 200; geschoss=1. OG" wie=dazu
wählen nach="art=Holz; höhe=160" wie="nur davon"
```

Das Komma trennt Alternativen, das Semikolon verbindet Bedingungen, die alle zutreffen müssen. Ohne Art in der letzten Zeile gilt „nur davon“ für **alle Arten**: Der 200 mm hohe Stahlträger fiele heraus. `wie="weg davon"` nimmt Treffer aus der Auswahl. Ohne „wie“ wird die Auswahl ersetzt.

Der Filter sucht unter den sichtbaren Teilen. Gekoppelte Teile kommen mit, auch ausgeblendete. Namen müssen hier ganz passen. Für ein Komma im Namen oder im Maß einfache Anführungszeichen nehmen: `breite='60,5'`. Ein Bereich wird mit zwei Punkten angegeben: `breite=6cm..160mm`. Der leere Wert `gruppe=''` findet Teile ohne Gruppe.

Ganze Wände, Fenster, Türen, Dächer, Decken und Treppen werden beim Namen genannt. Das geht bei jedem Befehl, der Hölzer nimmt:

<!-- frato: drawing namen given wand 0;0 6000;0 | fenster 1 1500 | wand 0;5000 6000;5000 -->
```
wählen Fenster 1
wählen Wand 2, Fenster 1, #1
kopieren Fenster 1 x 2000
löschen Wand 2
```

Es gilt der Name aus der Liste „Konstruktionen“ („Wand 1 / 2“ für ein Element der Wand), auch ein selbst vergebener, und immer das Wort mit der Nummer, deutsch oder englisch. Den Anfang tippen, zum Beispiel „wählen fen“, und Tab ergänzt den Rest. Mehrere werden mit Komma getrennt, einzelne Hölzer dahinter mit `#` geschrieben. „Wand 2“ meint die Hölzer und Platten der Wand. Ihre Fenster gehen beim Kopieren trotzdem mit.

<!-- frato: drawing main -->

Gekoppelte Hölzer und Baugruppen werden zusammen gewählt, siehe [baugruppen-ansichten.md](baugruppen-ansichten.md).

## Ausblenden und zeigen

Im Bereich „Sicht“, Gruppe „Zeigen“:

| Knopf | Wirkung |
|---|---|
| „ausblenden“ | blendet die gewählten Hölzer aus |
| „freistellen“ | zeigt nur die gewählten Hölzer, alles andere wird ausgeblendet |
| „einblenden“ | zeigt alles wieder |
| „vorher“ | geht zurück zu dem, was vor dem letzten Ein- oder Ausblenden zu sehen war |
| „nachher“ | geht nach „vorher“ wieder vor |

Das Programm merkt sich die letzten zehn Zustände. Ausgeblendete Hölzer zählt die Statuszeile mit. Ist alles ausgeblendet, sagt sie das und nennt den Weg zurück.

Das Ausblenden gehört zur Ansicht, und Strg+Z nimmt es nicht zurück. Beim Speichern geht mit in die Datei, was gerade ausgeblendet ist, und beim Öffnen ist es wieder ausgeblendet. Ausblenden allein gilt aber nicht als Änderung: Das Programm fragt deswegen beim Schließen nicht nach. Soll es bleiben, mit Strg+S speichern. Mehrere Ansichten nebeneinander lassen sich unter einem Namen merken (siehe [baugruppen-ansichten.md](baugruppen-ansichten.md)).

**Nach Werten.** Der Reiter „Ansichten“ der Listen (F4) zählt auch, wie viele Hölzer es von jeder Art, in jedem Geschoss, in jeder Gruppe, mit jedem Namen oder aus jedem Material gibt. Wonach, wird in der Zeile darüber gewählt; „Gemerkt“ führt zu den gemerkten Ansichten zurück. Ein Klick auf das Auge blendet alle Hölzer dieser Zeile aus oder wieder ein. Ein Klick auf die Zeile wählt sie aus, ein Doppelklick zeigt nur sie. Hölzer ohne Angabe stehen am Ende unter „ohne“.

Mit einem einzigen Befehl geht das auch in der Befehlszeile:

<!-- frato: table 1 pattern=4 -->
| Eingabe | Wirkung |
|---|---|
| `zeigen alle` | zeigt alles wieder |
| `zeigen nur #3` | zeigt nur das Holz 3 |
| `zeigen #3` | blendet das Holz 3 aus |
| `zeigen geschoss=EG` | zeigt nur dieses Geschoss, siehe [waende.md](waende.md) |
| `zeigen ausblenden wonach=art value=Balken` | blendet alle Balken aus; ebenso mit `geschoss`, `gruppe`, `name`, `material` und `baugruppe` |
| `zeigen wieder wonach=art value=Balken` | zeigt sie wieder, der Rest bleibt, wie er ist |
| `zeigen wonach=art value=Balken` | zeigt nur sie |
| `zeigen voriger`, `zeigen nächster` | geht zurück und wieder vor |

## Eigenschaften ändern

Oben in den Eigenschaften stehen der aktive Punkt, Name, Länge, Breite, Höhe, Material und Farbe. Die **Länge** ist die des fertigen Holzes, mit Zapfen und ohne das, was Schnitte wegnehmen. So steht es auch in den Listen und auf dem Einzelteilblatt. Klein darunter steht die gezeichnete Länge: „(gezeichnet 2000)“. Ist sie größer, haben Schnitte das Holz gekürzt; „auf sichtbare Länge“ daneben macht beide gleich.

Länge, Breite und Höhe lassen sich dort ändern. Der aktive Punkt bleibt dabei, wo er ist: Wurde das Holz am Ende angeklickt, bewegt sich der Anfang. Liegt der Punkt in der Mitte, bewegen sich beide Seiten. `länge` bewegt das angeklickte Ende, die Länge in den Eigenschaften dagegen hält es fest und bewegt das andere. Sind mehrere Hölzer gewählt, hält jedes seine eigene Fläche auf derselben Seite fest: Wird ein Balken oben angeklickt und werden alle höher gemacht, bleiben alle Oberkanten, wo sie sind.

- **Länge:** Die neue Länge ins Feld schreiben und Enter drücken. Daneben steht, welches Ende sich bewegt. Soll es das andere sein, Anfang oder Ende wählen. Das gilt bis zum nächsten Klick auf ein Holz. Hört das Holz dort an einer Verbindung auf, zum Beispiel am First, bestimmt diese die Länge. Dann sagt das Programm das und ändert nichts.
- **Breite × Höhe:** Jedes Maß hat sein Feld. Ins erste lassen sich auch beide schreiben, etwa `80x240`. Das kleine Bild daneben zeigt, was liegen bleibt: der aktive Punkt, die Achse, eine Seite oder eine Kante. Ein Klick darauf ändert es. Rundhölzer haben hier den Durchmesser, Platten Breite und Dicke.

Tab führt ins nächste Feld. Der alte Wert ist dort markiert, der neue wird einfach darüber getippt. Hölzer über 100 m Länge oder über 5 m Breite oder Höhe legt das Programm nicht an. Platten dürfen bis 100 m breit sein.

Ohne aktiven Punkt gelten die zuletzt gewählten Antworten, auch nach dem nächsten Start. Sind mehrere Hölzer gewählt, gilt der neue Wert für alle, und `zurück` nimmt ihn mit einem Schritt zurück. Haben sie verschiedene Werte, steht „verschieden“ im Feld.

Ein oder mehrere Hölzer wählen. In den Eigenschaften stehen außerdem Gruppe, Untergruppe, Geschoss, Bemerkung, „Hilfsholz, nicht zum Abbund“ und „Kaufteil“. In das Feld schreiben und bestätigen. Links neben dem Feld stehen Werte, die andere Hölzer der Zeichnung schon haben, die häufigsten zuerst; ein Klick übernimmt einen davon. Das gilt auch für den Namen und für die eigenen Felder. Dasselbe macht der Befehl:

```
attribute #1 name=Schwelle gruppe=Bund1 material=C24 bemerkung=Probe
attribute #1,#2 hilfsholz=ja
attribute #1 kaufteil=ja
attribute #1 länge=2500 breite=100 höhe=180
```

Hilfshölzer erscheinen in keiner Liste, keiner Nummerierung und nur mit `auxiliary=ja` in einer IFC-Datei.

**Kaufteile** kommen fertig. Sie stehen mit Name, Maß und Bauteilnummer in der Eisenteilliste, nicht in der Holzliste. Rahmen und Scheiben eines zusammengehörenden Fensters stehen stattdessen in der Fensterliste. Die Ausfachung einer Fachwerkwand steht je Material mit Fläche und Volumen unter der Materialzusammenstellung, außerhalb der Summe. Kaufteile bleiben auf Plänen, im Gewicht und in der IFC-Datei. Ein oder mehrere Teile lassen sich so markieren und die Markierung wieder wegnehmen: `kaufteil=nein` macht aus einem Kaufteil ein Holz, das in die Listen kommt. Ein Hilfsholz bleibt dabei verborgen. Das hilft bei Fenstern aus einer IFC-Datei, die eine ältere Version eingelesen hat. Bei einem selbst gebauten Rahmen das Häkchen wegnehmen. Dann bleibt er auch in der IFC-Datei ein eigenes Holz.

**Farbe.** Das Feld „Farbe“ zeigt die Farbe des Holzes. Ein Klick öffnet 14 übliche Farben und darunter die freie Wahl. Getippt nimmt es einen Namen oder eine Zahl wie `#a0522d`:

```
attribute #1 farbe=rot
attribute #1 farbe=ohne
```

Ohne eigene Farbe bekommt ein Holz die Farbe seines Namens aus der [Liste der Namen](listen.md#namen-mit-einstellungen), sonst die seines Materials. Die Farben sind in den Drahtmodellen und in „Körper in Farbe“ zu sehen, siehe [Darstellung](baugruppen-ansichten.md#darstellung). Bei „Körper mit Material“ bleibt das Holz, wie es ist. Die Farbe eines Ständers bleibt auch, wenn die Wand geändert wird. `gleiche #1 by=colour`<!-- frato: run --> wählt alle Hölzer, die in „Körper in Farbe“ dieselbe Farbe haben, gleich ob sie vom Holz selbst, von seinem Namen oder von seinem Material kommt. In die IFC-Datei geht die Farbe mit, in die STEP-Datei noch nicht.

**Von einem anderen Holz übernehmen.** Die Hölzer wählen, `übernehmen` tippen und das Holz anklicken, das schon alles hat. Name, Gruppe, Untergruppe, Material und Farbe gehen mit, soweit es sie hat; was es nicht hat, bleibt bei den anderen, wie es war. `by` sagt genau, was mitgeht, zum Beispiel auch Bemerkung, Querschnitt, eigene Felder oder Übermaß. Dann wird auch leer, was dort leer ist:

```
übernehmen #1 #2
übernehmen #1 #2 by=material,section
```

Immer wieder Gebrauchtes lässt sich als Vorgabe merken, siehe [wiederverwenden.md](wiederverwenden.md).

## Löschen

Knopf „löschen“, Taste Entf, Befehl `löschen Hölzer`<!-- frato: pattern -->. Verbindungen, die die Hölzer brauchen, gehen mit. Strg+Z holt alles zurück.

```
löschen #13
```

## Hilfen

Hilfen sind Linien, Punkte, Rechtecke und Achsraster, an denen der Zeiger einrastet. Sie stehen in keiner Liste und in keiner Datei für andere Programme. Die Knöpfe stehen in der Gruppe „Hilfen“. Die Liste „Hilfen“ in den Listen zeigt sie mit ihrer Nummer.

<!-- frato: pattern -->
| Knopf | Befehl | Wirkung |
|---|---|---|
| „hilfslinie“ | `hilfslinie von nach` | Linie durch zwei Punkte. Mit `endless=ja` unendlich lang |
| „hilfspunkt“ | `hilfspunkt 500;500;0` | ein Punkt |
| „hilfsrechteck“ | `hilfsrechteck Ecke nächste-Ecke Breite` | Rechteck: eine Ecke, die nächste Ecke entlang der ersten Seite, die Breite quer dazu |
| „achsraster“ | `achsraster x-Abstände y-Abstände` | Achsen A, B, C … quer zu X und 1, 2, 3 … quer zu Y |
| „achsholz“ | `achsholz Hilfe Breite Höhe` | macht aus der Hilfe mit dieser Nummer Hölzer |
| „bemaßung“ | `bemaßung Punkt Punkt … through=Punkt` | Maß zwischen zwei oder mehr Punkten, das stehen bleibt, siehe unten |
| „hilfeweg“ | `hilfeweg 3` | löscht die Hilfe mit dieser Nummer |
| „hilfenräumen“ | `hilfenräumen` | löscht alle Hilfen, nicht die Bemaßungen |

```
hilfslinie 0;0;0 5000;0;0
hilfspunkt 500;500;0
hilfsrechteck 0;0;0 3000;0;0 2000
hilfeweg 1
```

Beim Achsraster werden die Abstände mit Semikolon getrennt. `3*4500` heißt dreimal 4500. Das Raster beginnt bei `origin` (Vorgabe: Nullpunkt). Die Achsen ragen 1000 mm über die äußeren hinaus (`overhang`).

```
achsraster 3*4500 3*6000
achsraster "6000; 2*4500" 3*5000 origin=0;0;0
```

Das erste Beispiel macht Achsen A bis D im Abstand 4500 und 1 bis 4 im Abstand 6000. `hilfenräumen` löscht alle Hilfen wieder:

```
hilfenräumen
```

### Hölzer aus Hilfen

`achsholz` legt Hölzer an, wo eine Hilfe liegt: eines auf einer Linie, vier auf den Seiten eines Rechtecks. Die Linie liegt in der Mitte des Querschnitts. Mit `line=oben` liegt sie auf der Mitte der Oberseite, mit `line=unten` auf der Mitte der Unterseite. `delete_aid=ja` löscht die Hilfe danach. Die Hilfe lässt sich auch im Modell anklicken, statt ihre Nummer zu tippen.

Bei einem Achsraster sagt `axes`, welche Achsen Hölzer werden. `A-C` heißt A bis C. Das Holz reicht von der ersten Achse, die es quert, bis zur letzten, ohne den Überstand der gezeichneten Achsen.

```
hilfslinie 0;0;0 5000;0;0
achsholz 1 80 200 linie=oben
achsraster 2*4500 6000
achsholz 2 120 240 axes="A-C 1"
hilfenräumen
```

Hölzer, die sich kreuzen oder an einer Ecke treffen, stecken ineinander, bis sie verbunden werden ([verbindungen.md](verbindungen.md)).

**Maße, die stehen bleiben:** Knopf „bemaßung“. Die Punkte anklicken, Enter drücken und dann die Stelle anklicken, durch die die Maßlinie geht. Beim Tippen gibt `through` die Stelle an. Mehr als zwei Punkte ergeben eine Kette, die Reihenfolge ist gleich.

```
bemaßung 0;0;0 2000;0;0 5000;0;0 through=0;-800;0
bemaßung 0;0;0 5000;0;2500 through=0;-1200;0 richtung=x
bemaßung 0;0;0 2000;0;0 5000;0;0 through=0;-1600;0 zeigt=beides
```

- `along` sagt, in welcher Richtung gemessen wird: `x`, `y` oder `z`. Ohne Angabe geht es vom ersten zum letzten Punkt.
- `show` sagt, was dasteht: jeder Abstand (Vorgabe), die `laufende` Summe vom ersten Punkt an oder `beides`.

An einer Ecke oder am Ende eines Holzes oder Stahlträgers geht der Punkt mit, auch wenn das Teil gekürzt oder verlängert wird. Trifft er zugleich eine Rasterlinie, sagt die Meldung, zu welchem Teil er gehört. Sonst bleibt ein Punkt auf einer Rasterlinie stehen, auch wenn darunter eine Platte liegt.

Eine Plattenecke abseits des Rasters geht mit der Platte mit. Ein Punkt mitten auf einer Fläche oder Kante geht beim Verschieben und Drehen mit, bleibt aber beim neuen Zuschnitt an seiner alten Stelle. Wird nur der Querschnitt geändert, behält der Punkt seinen Abstand zur näheren Seite oder bleibt in der Mitte. Nimmt eine Verbindung die gemessene Seite dort weg, bleibt der Punkt stehen. In einem Loch oder neben dem Holz bleibt er frei.

Beim Zuordnen gilt ein Spielraum von 1 mm. Gemessen wird genau bis zum angegebenen Punkt. Wird ein Teil ausgeblendet, verschwindet das Maß mit ihm.

Werden Hölzer geteilt oder verschweißt, bleiben die Maßpunkte an ihrer Stelle. Das gilt auch, wenn ein Teil gelöscht wird oder die Hölzer und Platten einer Wand, Decke oder eines Dachs neu eingeteilt werden. Die Punkte hängen dann, wenn möglich, an einem sichtbaren Teil an dieser Stelle. Es kommt eine Meldung. Nur wenn jeder Punkt an einem gelöschten Teil hing, entfällt auch das Maß. So bleibt eine Kette von 7000 und 4000 zwischen zwei freien Punkten erhalten, wenn der mittlere Ständer gelöscht wird.

Zum Löschen das Maß anklicken und Entf drücken. Zum schnellen Nachmessen ohne bleibendes Maß ist `messen` da (Alt+M).

Aus DXF-Dateien unterlegte Pläne stehen ebenfalls in der Liste „Hilfen“, mit einem Schalter für jede Ebene. Ihre Knöpfe stehen im Reiter „Austauschen“ (siehe [austausch.md](austausch.md)).
