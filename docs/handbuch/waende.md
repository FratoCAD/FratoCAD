# Wände und Dächer

Die Knöpfe stehen im Reiter „Bauteile“ der Werkzeuge, in den Gruppen „Wand“, „Dach“ und „Decke“. „freigeben“ und „rücksetzen“ gelten für alle drei und stehen darunter.

Eine Wand wird mit zwei Punkten gezeichnet. Das Programm macht daraus alle Hölzer: Schwelle, Rähm, Ständer, Sturz, Brüstungsriegel, Riegel, Platten und Lattung. Die Wand bleibt eine Wand. Werden Höhe, Öffnungen oder Regeln geändert, folgen die Hölzer. Die Hölzer sind gewöhnliche Hölzer: Sie lassen sich verschieben, nummerieren, verbinden und in Listen führen.

Eine Wand aus sichtbarem Fachwerk macht `fachwerk`, siehe [fachwerk.md](fachwerk.md).

![Eine Wand mit Fenster und Tür](bilder/wand.png)

## Eine Wand zeichnen

Knopf „wand“, Befehl `wand Anfangspunkt Endpunkt`<!-- frato: pattern -->. Die Linie ist die **Innenseite** der Wand. Der Körper der Wand liegt rechts von der Linie, vom Anfang zum Ende gesehen (Vorgabe, Wert `seite=right`). Werden die Wände eines Raumes gegen den Uhrzeigersinn gezeichnet, liegen alle Wände außen, und die Linien sind die Innenkanten des Raumes. Mit `seite=left` liegt der Körper links.

Mit Enter beginnt die erste Wand im leeren Modell am Nullpunkt. Ist als Ende nur eine Länge eingegeben, X oder Y wählen und bestätigen. Auch ein Endpunkt lässt sich anklicken oder die Länge ausdrücklich „Zum Zeiger“ abtragen. Ein gefangener Punkt oder eine gehaltene Achse gibt die Richtung direkt vor.

Beispiel: eine Außenwand 6000 lang.

<!-- frato: expect 1 elements=35 -->
```
wand 0;0;0 6000;0;0
```

Das gibt 35 Hölzer in der Gruppe „Wand 1“: 11 Ständer 60 × 160 mit 2320 Länge, eine Schwelle und zwei Rähm 160 × 60 mit 6000 Länge, 11 Konterlatten 60 × 40 mit 2500 Länge und Beplankung innen und außen. Die Beplankung besteht aus Platten 1250 × 2500, am Ende ein schmalerer Streifen.

Die Werte:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `höhe` | Höhe | 2500 |
| `aufbau` | Aufbau: `outer` Außenwand 160 mit Beplankung und Lattung, `inner` Innenwand 100 beidseitig beplankt, `frame` nur Ständerwerk 160, `masonry_plastered` Mauerwerk verputzt | `outer` |
| `seite` | `right` oder `left` der Linie | `right` |
| `schichten` | eigene Schichten statt des Aufbaus, siehe unten | |
| `fußhöhe` | Fußhöhe | die Höhe des Anfangspunkts |
| `name` | Name der Wand, zugleich die Gruppe ihrer Hölzer | „Wand 1“, „Wand 2“ … |
| `durchlaufend` | läuft an Ecken durch | die zuerst gezeichnete Wand |
| `sprache` | Sprache der Teilnamen in der ganzen Zeichnung: `de` oder `en` | Sprache des Fensters |

Aufbau von innen nach außen:

| Aufbau | Schichten |
|---|---|
| `outer` | OSB 15, Ständer 160 mit Mineralwolle 035, Gipsfaserplatte 15, Konterlattung 40 |
| `inner` | Gipsfaserplatte 12,5, Ständer 100, Gipsfaserplatte 12,5 |
| `frame` | Ständer 160 |
| `masonry_plastered` | Kalkzementputz 15, Ziegelmauerwerk 240, Kalkzementputz 15 |

**Massivwände.** Für eine durchgehende Schicht ohne Plattenstöße `massiv` schreiben und das Material angeben. Mit `auto` laufen Mauerwerk, Beton, Putz und Estrich durch, andere Materialien werden zu Platten. Eine ausdrücklich gewählte `platte` bleibt eine Platte. Tragend ist das Ständerwerk, sonst die erste Schicht aus Mauerwerk oder Beton. `kern` wählt eine andere tragende Schicht, von innen ab 1 gezählt. Beim Ändern bleibt die bisherige Tragschicht erhalten, wenn sie sich eindeutig zuordnen lässt. Sonst nennt das Programm die einzige mögliche Ersatzschicht oder bittet darum, mit `kern` zu wählen. Beim Teilen oder Einstellen des Ständerwerks nennt es die ausgelassenen Massivwände der Auswahl.

Die Produktionsliste zeigt je Wand eine Zeile mit der Nettofläche des Kerns und dem Volumen aller massiven Schichten nach Abzug der Ausschnitte. Bei einer Auswahl zählen nur die gewählten Schichten. Ohne Kern bleibt die Kernfläche leer. Nach dem Auflösen der Wand steht das Volumen jedes Massivkörpers in einer eigenen Zeile. Bei der Listenausgabe für `massiv` den Wert `ohne` wählen, um diese Zeilen wegzulassen. Massivschichten zählen weder beim Zuschnitt noch beim Krangewicht oder in BTLx, auch wenn alle Teile gewählt sind.

**Eigene Schichten.** `schichten` ist ein Text, von innen nach außen, Schichten durch Semikolon getrennt. Jede Schicht besteht aus einem Wort, der Dicke und, wenn es nicht das Übliche sein soll, dem Material (üblich: C24 für Holz, OSB/3 für Platten):

```
wand 0;3000;0 3000;3000;0 schichten="platte 15 OSB; ständer 160 + Zellulose; konterlattung 40"
```

Die Wörter sind `platte`, `ständer`, `lattung` (liegend), `konterlattung` (stehend), `dämmung`, `folie` und `luft`. Dämmung, Folie und Luft nehmen Platz ein, machen aber keine Hölzer. Was zwischen Ständern oder Latten liegt, kommt hinter ein Pluszeichen: `ständer 160 + Zellulose`<!-- frato: pattern -->. Die Dämmung braucht dort keinen eigenen Platz. Sie zählt für den U-Wert und steht in der Dämmliste. Englisch gehen `panel`, `studs`, `battens`, `counterbattens`, `insulation`, `membrane`, `air`.

**U-Wert.** Aus den Schichten rechnet das Programm, wie viel Wärme durch die Wand geht und wie dicht jede Schicht für Dampf ist:

```
uwert wand=1
uwert uwerte.csv
```

Für die Außenwand oben kommt 0,24 W/(m²K) heraus. Der Holzanteil ist dabei Ständerbreite durch Ständerabstand. Dahinter steht der Wert mit allem Holz, das die Wand hat, also auch Schwelle, Rähm und Sturz. Er ist etwas schlechter. Ist eine Datei genannt, steht darin jede Schicht mit λ, Widerstand und sd-Wert. Darunter stehen beide U-Werte: „nur mit den Ständern im Raster“ und „mit allem Holz der Wand“. In der Liste „Konstruktionen“ steht der U-Wert in einer eigenen Spalte, die Schichten zeigt die Maus darauf.

| Wert | Bedeutung |
|---|---|
| `path` | Datei, CSV oder XLSX |
| `wand`, `dach`, `decke` | nur diese Wand, dieses Dach oder diese Decke, sonst alle |
| `towards` | `outside` nach außen, `room` zu einem anderen Raum. Ohne Angabe gehen Wände nach außen, außer Innenwänden und Wänden, die von beiden Seiten gleich sind. Wände mit massivem Kern gelten als innen, wenn auf beiden Seiten ein benannter Raum liegt |
| `flow` | bei Decken: `up` nach oben, `down` nach unten |
| `sprache` | Sprache der Datei |

**Hinterlüftung ist eine Annahme.** Eine Lattung außen, in der nichts liegt, gilt als hinterlüftet. Sie und alles davor zählt nicht mit. Außen heißt: vor den Ständern, bei einer Wand ohne Ständer vor der dicksten Platte oder massiven Schicht. Ist die Luft dort eingeschlossen, `konterlattung 40 + Luft`<!-- frato: pattern --> schreiben. Fehlt ein Wert, nennt ihn das Programm und gibt keinen U-Wert aus. λ und µ stehen in den [Materialien](materialien.md). Schrauben, Fugen und die Ränder an Ecken und Fenstern sind nicht dabei. Das Ergebnis hilft beim Planen und ist kein Nachweis.

**Ecken und T-Stöße.** Endet eine Wand an einer anderen (bis auf 5 mm genau), verbindet das Programm sie von selbst. Treffen zwei Wandenden aufeinander, ist es eine Ecke. Endet eine Wand an oder in einer anderen, ist es ein T-Stoß. Sie reicht dann bis an die Fläche, auf die sie trifft, auch wenn sie bis auf die Linie der anderen Wand gezeichnet ist. Welche Wand an der Ecke durchläuft, bestimmt `durchlaufend`. Sonst läuft die zuerst gezeichnete durch. Ist nicht eindeutig, was gemeint ist, sagt eine Meldung, was das Programm angenommen hat. Nur Wände auf gleicher Fußhöhe treffen sich. Steckt eine Wand wegen anderer Fußhöhe ungeschnitten in einer anderen, sagt eine Meldung, wie tief, und nennt die Zeile, mit der sie an der Fläche endet.

Beispiel: eine zweite Wand von `6000;0;0` nach `6000;4000;0` als Innenwand zeichnen.

```
wand 6000;0;0 6000;4000;0 aufbau=inner name=Innenwand
```

Das Rähm der ersten Wand wird dabei länger, von 6000 auf 6112,5, weil sie an der Ecke durchläuft.

**Schräge Ecken,** etwa an einem Erker. Drei Wände mit Ecken von 135°:

<!-- frato: drawing erker -->
```
wand 0;0 1500;-1500
wand 1500;-1500 4500;-1500
wand 4500;-1500 6000;0
```

Bei flachen Ecken, im Raum 120° und mehr, teilen sich beide Wände die Ecke: Schwelle, Rähme, Latten und Platten sind auf Gehrung geschnitten, und der letzte Ständer bekommt die schräge Seite. Bei spitzeren Ecken läuft eine Wand durch und die andere stößt schräg an sie, ebenso an einem schrägen T-Stoß. Würde der letzte Ständer dabei zu breit, füllt ein zweites Holz die Spitze. Wird eine Wand zwischen zwei schrägen Ecken gerade vor oder zurück geschoben, etwa die Front eines Erkers, passt ihre Länge sich an. Sagt `durchlaufend`, wer durchläuft, gilt das bis 150°. Darüber ist es immer eine Gehrung. Eine Ecke unter 20° lehnt das Programm ab.

<!-- frato: drawing main -->
Die Hölzer einer Wand bekommen Namen: Schwelle, Rähm, Ständer (auch die kurzen), Riegel, Sturz, Futterholz (Brett neben einem dünnen Sturz, trägt nichts), Brüstungsriegel, Latte, Konterlatte. Die Platten heißen nach ihrer Schicht „Beplankung innen“ und „Beplankung außen“. Die Gruppe ist der Name der Wand, die Untergruppe die Schicht.

## Einen Raum nach Aufmaß zeichnen

In einem alten Haus ist kaum ein Raum rechtwinklig. Die Seiten der Reihe nach messen und dazu die Diagonalen, den Rest rechnet das Programm. Knopf „aufmass“ in der Gruppe „Wand“, Befehl `aufmass`:

<!-- frato: drawing aufmass -->
<!-- frato: expect 1 "Diagonale 2-4 ist 10,8 länger" -->
```
aufmass seiten="5200; 4071; 5177; 3981" diagonalen="1-3: 6555; 2-4: 6590" höhe=2480
```

Das gibt vier Wände, die sich an den Ecken schließen, und einen Raum mit 20,9 m². Es sind Wände wie alle anderen: Öffnungen, Decke, Raumliste und Grundriss gehen wie immer weiter.

**So zählen die Ecken.** Den Raum von oben vorstellen und gegen den Uhrzeigersinn gehen. Seite 1 geht von Ecke 1 nach Ecke 2, Seite 2 von Ecke 2 nach Ecke 3. Im Raum stehend, mit Blick auf die Wände, geht es also von rechts nach links. Andersherum gezählt wird der Raum spiegelverkehrt. Aus den Maßen allein kann das Programm das nicht merken.

**Welche Diagonalen.** `1-3: 6555` ist die Diagonale von Ecke 1 nach Ecke 3. Vier Ecken brauchen eine, jede weitere Ecke eine mehr, die sich nicht kreuzen. Die Reihenfolge, in der sie genannt werden, ist gleich. Fehlt eine, sagt das Programm, welche noch zu messen ist.

**Springt eine Ecke in den Raum,** wie in einem L, alle Diagonalen von dieser Ecke aus messen: Nur dann verlaufen sie sicher im Raum. Am einfachsten ist diese Ecke die Ecke 1. Dann nennt das Programm von selbst die richtigen Diagonalen:

<!-- frato: new -->
```
aufmass seiten="3000; 2500; 5000; 6000; 2000; 3500" diagonalen="1-3: 3905; 1-4: 3202; 1-5: 4031" innenecken=1
```

Das L hat 19,5 m². `innenecken` sagt, welche Ecken in den Raum springen, bei mehreren `innenecken="4; 5"`, bei keiner `innenecken=0`. Nötig ist es nur, wenn die Maße auf mehrere Umrisse passen. Das Programm rät dann nicht, sondern fragt danach oder nach einer weiteren Diagonale.

**Eine Diagonale mehr als nötig messen.** Sie prüft die anderen Maße. Passt sie nicht genau, steht in der Antwort, um wie viele Millimeter. Bei `spread` zählen alle Seiten und Diagonalen gleich viel. Die Korrekturen können unterschiedlich groß sein. Mit `abweichung=keep` bleibt der Fehler an einer Ecke. Weicht ein Maß um mehr als 1 % und mehr als 30 mm von dem ab, was alle anderen ergeben, lehnt das Programm ab und sagt, was zuerst nachzumessen ist. Eine lange Wand mit einem leichten Knick braucht eine Diagonale von der Ecke am Knick aus, denn über den Knick hinweg gemessen sagt ein Maß fast nichts.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `seiten` | Längen der Seiten, 3 bis 24, durch Semikolon getrennt, jede zwischen 100 und 100000 mm | |
| `diagonalen` | jede mit ihren beiden Ecken: `1-3: 6555; 2-4: 6590`. Statt des Semikolons geht auch ein Komma mit Leerzeichen | |
| `innenecken` | Ecken, die in den Raum springen: `4; 5`, oder `0` für keine | |
| `höhe` | Höhe der Wände. Ohne sie entstehen nur Hilfslinien, an denen sich weiterzeichnen lässt | |
| `aufbau` | Aufbau der Wände wie bei `wand` | wie bei `wand` |
| `gemessen` | `inside` innen oder `outside` außen | `inside` |
| `dicke` | Wanddicke. Nötig bei Außenmaßen ohne genannten Aufbau | |
| `abweichung` | `spread` auf alle Maße verteilen oder `keep` an einer Ecke lassen | `spread` |
| `stelle` | Ecke 1. Bei Außenmaßen ist es die äußere Ecke | 0;0;0 |
| `richtung` | Richtung der Seite 1 | X |

Außen gemessen, mit 365 dicken Wänden und nur als Linien:

<!-- frato: new -->
```
aufmass seiten="9730; 7730; 9730; 7730" diagonalen="1-3: 12427; 2-4: 12427" gemessen=outside dicke=365
```

Die Linien liegen auf den Innenseiten der Wände. Auch bei fertigen Wänden speichert das Programm die gemessenen Seiten und Diagonalen nicht. Deshalb vor dem Weiterzeichnen prüfen. Für eine Berichtigung das Aufmaß zurücknehmen und neu eingeben. Dabei gehen auch die späteren Schritte verloren und müssen wiederholt werden.

<!-- frato: drawing main -->
## Öffnungen für Fenster und Türen

Hier geht es um die Öffnung im Ständerwerk. Ein Fenster mit Rahmen, Laibung und Fensterbänken setzt der Befehl `fenster`, siehe [fenster.md](fenster.md). Er macht die Öffnung gleich mit.

Knopf „öffnung“, Befehl `öffnung Stelle`<!-- frato: pattern -->. Einen Punkt angeben, der auf oder neben der Wand liegt (bis 500 mm). Daraus folgen die Wand und der Abstand vom Wandanfang.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Öffnung für ein Fenster an der Stelle 1500 | `fensteröffnung 1500;0` |
| Öffnung in Wand 1, 5000 vom Wandanfang, 800 breit und 1000 hoch | `fensteröffnung 1 5000 800 1000` |
| Türöffnung in Wand 1, 3500 vom Wandanfang | `tür 1 3500` |
| Öffnung 1 breiter machen | `öffnung öffnung=1 breite=1000` |
| Öffnung 2 entfernen | `öffnung öffnung=2 entfernen=ja` |

Die Maße:

| Wert | Fenster | Tür |
|---|---|---|
| Breite (`breite`) | 1200 | 885 |
| Höhe (`höhe`) | 1200 | 2005 |
| Brüstungshöhe (`brüstungshöhe`) | 900 | 0 |

Die Stelle (`stelle` oder `position`) ist der Abstand vom Wandanfang bis zur nahen Kante. Mit `bezug=middle` meint sie die Mitte, mit `bezug=end` die ferne Kante.

Hat die Öffnung eine Nummer, ändert oder entfernt der Befehl diese Öffnung. Dazu gehören `öffnung=Nummer` und nur die Werte, die sich ändern. Wände und Öffnungen zählt das Programm durch die ganze Zeichnung. Ändert sich der Anfang oder das Ende der Wand, bleiben die Öffnungen, wo sie sind.

Das Programm lehnt ab: Öffnungen, die sich überlappen oder berühren, eine Öffnung außerhalb der Wand, zu nah am Ende oder an einer Ecke, zu hoch für den Sturz, eine Brüstung, die weder bis zum Boden reicht noch Platz für den Brüstungsriegel lässt.

Kurze Ständer über dem Sturz und unter dem Brüstungsriegel sind mindestens 100 mm lang. Bleibt weniger Platz, wird der Sturz so viel höher, dass er bis unter das Rähm reicht, und der Brüstungsriegel so viel dicker, dass er auf der Schwelle liegt.

Das Bild oben zeigt die Wand von 6000 mm Länge mit dem Fenster bei 1500 und der Tür bei 3500. Die Tabelle gilt der Reihe nach für die Wand 1 aus dem Beispiel oben: Die Fenster haben die Nummern 1 und 2, die Tür die Nummer 3. Wird ein Fenster oder eine Tür eingebaut, behalten sie die Nummer ihrer Öffnung: „Fenster 2“ steht in der Öffnung 2. Zeichnungen bis zur Alpha 0.2.0 haben Fenster und Öffnungen getrennt gezählt. Kann dort eine Nummer zweierlei heißen, fragt das Programm nach, und das Fenster muss mit `fenster=2`<!-- frato: pattern --> genannt werden.

## Wand ändern

Knopf „wanddaten“. Ändern lassen sich Höhe, Aufbau, Seite, Schichten, Fußhöhe, Name, Anfangs- und Endpunkt, `durchlaufend` und `sprache`. Was nicht angegeben ist, bleibt. Die Hölzer folgen. Auch mit einem anderen Aufbau bleiben die Ständer dieselben, mit ihren Nummern, Verbindungen und dem, was von Hand geändert ist.

**Die Nachbarn gehen mit.** Wände, die an der geänderten Wand enden, werden länger oder kürzer, an der Ecke wie am T-Stoß. Ihre Fenster und Türen bleiben im Haus, wo sie sind. Das gilt auch, wenn alle Hölzer einer Wand verschoben werden. Die Vorderwand 300 weiter nach innen:

```
wanddaten 1 anfangspunkt=0;300 endpunkt=6000;300
```

Die Meldung nennt die Nachbarn mit alter und neuer Länge. Kann eine Wand nicht mitgehen, etwa weil ein Fenster nicht mehr hineinpasst, bleibt sie stehen, und die Meldung nennt den Grund. Decken, Dächer und Wände, die auf der geänderten Wand stehen, bleiben, wo sie sind. Die Meldung nennt sie und die Zeile, mit der sie sich nachziehen lassen. Oder sie gehen gleich mit, siehe [Länger und breiter](#länger-und-breiter).

Die Wand wird mit ihrer Nummer genannt. Oder mit einem ihrer Hölzer: eines wählen oder seine Nummer mit `#` tippen.

```
wanddaten 1 höhe=2700
wanddaten #1 höhe=2600
```

`wanddaten 3`<!-- frato: pattern --> ist also die Wand 3, und `wanddaten #3`<!-- frato: pattern --> die Wand, zu der das Holz 3 gehört. `name`, `anfangspunkt`, `endpunkt` und `durchlaufend` gehen nur bei einer Wand auf einmal.

**Mehrere auf einmal.** Die Nummern mit Komma schreiben: `wanddaten 1,2,3,4 höhe=2700`<!-- frato: pattern -->. `1-4` geht auch. Alle ändern sich in einem Schritt, und ein Strg+Z nimmt ihn ganz zurück. Geht es bei einer Wand nicht, ändert sich keine, und die Meldung nennt sie. Dasselbe geht bei `ständerwerk`, `wandauf`, `wandweg`, `öffnung`, `decke…`- und `dach…`-Befehlen. Kommas trennen nur dort, wo Nummern hingehören: `höhe=2500,5` bleibt eine Höhe.

Sind die Wände eines Geschosses gewählt (`wählen geschoss=EG`<!-- frato: pattern -->) und ist nur eine Höhe angegeben, bleiben Wände stehen, die mehr als 1000 höher oder niedriger sind als die meisten, etwa die hohen eines Flügels, und solche, die an einem Dach enden. Die Meldung nennt sie und die Zeile, die auch sie ändert. Hat keine Höhe die Mehrheit, ändern sich alle, und die Meldung nennt die alten Höhen und die Zeile, die den höchsten ihre zurückgibt.

**Schräge Oberkante.** Eine Wand kann unter einem Dach oder an eigenen Höhen enden. Ständer, Platten, Riegel und Lattung werden an der Schräge geschnitten, das Rähm liegt in der Schräge.

<!-- frato: pattern -->
| Aufgabe | Eingabe |
|---|---|
| Wand 5 bis unter das Dach darüber | `wanddaten 5 oberkante=roof` |
| Giebel mit gleichmäßig verteilten Höhen | `wanddaten 5 höhen="2500; 5300; 2500"` |
| Höhen in Abständen vom Wandanfang | `wanddaten 5 höhen="0: 2500; 3000: 5300; 6000: 2500"` |
| Rähm waagerecht auf der Wandhöhe, der Giebel steht als eigenes Teil darauf | `wanddaten 5 rähm=ja` |
| wieder waagerecht | `wanddaten 5 oberkante=level` |

Eine Wand, die am Dach endet, folgt ihm: Mit einer anderen Neigung ändern sich auch ihre Ständer. Pfetten liegen auf der Wand, unter jeder steht ein Pfosten. Wird das Dach gelöscht, behält die Wand ihre Form.

Liegt eine [Decke](decken.md) auf der Giebelwand, endet die Wand unter der Decke. Den Giebel darüber schließt „wandauf“.

## Wände auf eine Decke stellen

Knopf „wandauf“. Der Befehl stellt Wände auf eine Decke, genau über die Wände, die sie tragen: mit derselben Linie, demselben Aufbau und denselben Ecken. Punkte und Fußhöhe sind nicht nötig. Hat die Wand darunter einen eigenen Namen, heißt die neue genauso mit dem Geschoss dahinter: über „Süd“ steht „Süd OG“.

<!-- frato: pattern -->
| Aufgabe | Eingabe |
|---|---|
| Giebel zwischen Decke und Dach schließen | `wandauf` |
| Das nächste Geschoss auf die Decke stellen, solange kein Dach darauf liegt | `wandauf` |
| Das nächste Geschoss mit denselben Fenstern und Türen | `wandauf öffnungen=ja` |
| Kniestock, 1000 hoch, rundum | `wandauf höhe=1000` |
| Nur über Wand 2 | `wandauf wand=2` |
| Über den Wänden 1 bis 4 | `wandauf wand=1,2,3,4` |

Mit `öffnungen=ja`<!-- frato: pattern --> bekommt jede neue Wand die Fenster und Türen der Wand darunter, mit deren Namen und Einbau und mit eigenen Nummern. Passt eines nicht, etwa unter einen niedrigen Kniestock, fehlt es dort, und eine Meldung nennt es mit dem Grund.

Giebelwände reichen bis unter das Dach und folgen ihm. Außen enden ihre Platten und Latten an der Hausecke in einer Linie mit denen darunter. Steht neben dem Giebel ein Anbau an derselben Wand, endet die neue Wand mit dem Giebel. Alle anderen Wände sind so hoch wie die Wand darunter. Liegt das Dach beim Kniestock schon auf der Decke, setzt `dachdaten von_wänden=ja`<!-- frato: pattern --> es danach auf die neuen Wände. Die Giebel gehen dann von selbst bis unter das Dach.

So entsteht aus vier Wänden ein Haus mit zwei Geschossen. Die Wände sind die vier aus dem Abschnitt „Geschosse benennen“, gegen den Uhrzeigersinn gezeichnet:

<!-- frato: drawing haus given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 -->
```
decke alle
wandauf
decke alle
dach alle
wandauf
```

![Ein Haus mit zwei Geschossen. Die Giebel reichen bis unter das Dach.](bilder/haus.png)

Danach sind es Wände wie alle anderen. Bekommt die Wand darunter andere Schichten, behält die obere ihre eigenen. Mit der Höhe geht sie mit, und auf Wunsch auch zur Seite, siehe unten.

**In der Liste.** Die Listen öffnen (F4), Reiter „Konstruktionen“. Dort steht jede Wand mit ihrer Nummer, darunter eingerückt ihre Fenster und Türen. Ein Klick auf eine Wand wählt alle ihre Hölzer. Wird umgekehrt ein Holz im Modell gewählt, zeigt die Liste seine Wand. Unter den Zeilen lassen sich Name, Höhe und Aufbau der Wand oder Lage, Breite, Höhe und Brüstung der Öffnung ändern: in das Feld schreiben und bestätigen. „Wand löschen“ und „Öffnung entfernen“ stehen daneben.

## Höher und tiefer

Wird das Erdgeschoss höher, geht alles mit, was darauf steht: die Decke, die Wände auf ihr, die nächste Decke und das Dach. Dasselbe gilt, wenn eine Decke dicker wird oder eine Decke zwischen Wände und Dach gelegt wird.

```
wanddaten alle höhe=2600
```

`alle` meint auch die Wände im Obergeschoss. Soll nur das Erdgeschoss höher werden, seine Wände wählen und `wanddaten höhe=2600`<!-- frato: pattern --> tippen.

- Die Meldung sagt in einem Satz, was um wie viel höher oder tiefer liegt. Es ist ein Schritt, `zurück` nimmt alles zurück.
- Eine Decke liegt auf der höchsten ihrer Wände. Wird eine Wand höher, hebt sie die Decke an, und wird sie wieder niedriger, kommt die Decke mit herunter. Liegt sie danach noch auf anderen Wänden, bleibt sie, und die Meldung nennt die niedrigere Wand.
- Wird die Wand gelöscht, die eine Decke angehoben hat, senkt sich nichts. Die Meldung sagt, wie weit die Decke jetzt über den anderen Wänden liegt, und ein Klick legt sie wieder auf. Das geschieht auch, sobald eine Wand darunter eine andere Höhe bekommt.
- Eine Treppe zwischen zwei Decken bekommt die neue Geschosshöhe und teilt ihre Stufen neu ein. Eine feste Zahl von Stufen bleibt.
- Einzelne Hölzer gehen mit, wenn sie nur auf dem stehen, was sich hebt. Alle anderen bleiben, und die Meldung nennt sie: zum Beispiel ein Unterzug, der von unten an die Decke stößt.
- Mit `anheben=nein` ändert sich nur das Genannte.
- Werden Wände oder eine Decke von Hand nach oben verschoben, hebt sich nichts mit. Die Meldung nennt, was stehen bleibt: Wände, Decken, das Dach, einzelne Hölzer und eine Treppe, die nicht mehr passt.

`auf_decke` stellt eine Wand auf eine Decke, ohne dass die Höhe auszurechnen ist: `wand 0;0 5000;0 auf_decke=1`<!-- frato: pattern -->.

## Länger und breiter

Geht eine Außenwand 500 nach außen, kann das ganze Haus darüber mitgehen. Dafür `mitnehmen=ja` angeben. Das Haus hier hat zwei Geschosse und ein Dach, und die Wand 2 ist die rechte:

<!-- frato: drawing länger given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle | wandauf | dach alle -->
<!-- frato: expect 1 "Mitgenommen: Wand 6, Decke 1, Dach 1" -->
```
wanddaten 2 anfangspunkt=8500;0 endpunkt=8500;5000 mitnehmen=ja
```

- Mit gehen die Enden der Nachbarwände, die Decken, deren Rand an der Wand lief, die Wände, die genau darüber standen, und das Dach. Es ist ein Schritt, `zurück` nimmt alles zurück.
- Jedes Teil behält den Abstand zur Wand, den es hatte. Eine Decke, die 1000 weit auskragt, kragt danach genauso weit aus. Eine Wand oben, die weiter innen steht, bleibt stehen. Liegt eine Decke höher als die Wand, mit Luft dazwischen, bleibt sie auch, und die Meldung nennt sie.
- Treppen, Schornsteine, Gauben, Fenster, Räume und Unterzüge bleiben an ihrem Platz im Haus. Was danach nicht mehr passt, nennt die Meldung einmal.
- Kann etwas nicht mitgehen, ändert sich gar nichts: weil eine Treppe im Weg ist zum Beispiel, oder weil ein Nebendach das Hauptdach nicht mehr treffen würde. Die Meldung sagt, was im Weg ist. Mit `mitnehmen=nein` geht die Wand allein.
- Beim Drehen geht nichts mit. Läuft die Wand danach in eine andere Richtung, kommen Decke und Dach mit `von_wänden=ja` nach.

**Dickere Ständer** sind dasselbe wie eine verschobene Wand. Hier liegen die Außenseiten der Ständer danach 40 weiter außen, und Decke und Dach gehen mit:

<!-- frato: drawing dicker given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle | wandauf | dach alle -->
<!-- frato: expect 1 "Mitgenommen: Decke 1, Dach 1" -->
```
wanddaten alle schichten="platte 15; ständer 200; platte 60" mitnehmen=ja
```

Eine dickere Platte außen ändert daran nichts, eine dickere Schicht innen schon: Sie schiebt die Ständer nach außen, denn die Linie der Wand ist ihre Innenseite. Werden die Wände beider Geschosse in einem Schritt geändert, bleiben sie in einer Ebene.

Eine Decke geht nach der Seite der Wand, an der ihr Rand liegt. Liegt sie zwischen den Wänden, bleibt sie, wenn die Ständer nach außen dicker werden. Treffen sich zwei Decken auf einer Innenwand, bleiben beide, wenn diese dicker wird.

`mitnehmen` gibt es auch beim Schieben und bei „strecken“: `schieben y -500 mitnehmen=ja`<!-- frato: pattern --> verschiebt die gewählte Wand mit allem, was darauf liegt. Soll es immer so sein, in den Einstellungen (Strg+,) unter „Zeichnen“ **Wand verschieben nimmt Decke und Dach mit** einschalten. Das gilt auch für die Maus und die Eigenschaften.

**Nachträglich.** Ist die Wand allein gegangen, nennt eine Meldung, was stehen geblieben ist. `nachziehen` holt es nach, `nachziehen wand=2`<!-- frato: pattern --> nur für die Wand 2:

<!-- frato: drawing länger -->
<!-- frato: expect 3 "Mitgenommen: Wand 6, Decke 1, Dach 1" -->
```
zurück
wanddaten 2 anfangspunkt=8500;0 endpunkt=8500;5000
nachziehen
```

Das geht auch später und nach dem Speichern. Die Zeichnung merkt sich den alten Abstand, bis Decke, Dach oder Wand von Hand dorthin gebracht werden.

## Geschosse benennen

Wände wählen und tippen, wie ihr Geschoss heißt, etwa `geschoss EG`<!-- frato: pattern -->. Es genügt ein Holz jeder Wand, der Name gilt für die ganze Wand. Alles auf einmal benennt:

```
geschoss alle EG
```

Knopf „geschoss“, Reiter „Bauteile“, Gruppe „Konstruktionen“. Oder den Namen in den Eigenschaften in das Feld „Geschoss“ schreiben. Der Befehl gilt auch für Decken, Dächer, Treppen und einzelne Hölzer. Den Namen geben, bevor weitergebaut wird: Neue Wände und Treppen übernehmen ihn von den Wänden auf ihrer Höhe, eine Decke von den Wänden, die sie tragen. So wird aus dem Beispiel oben ein Haus mit zwei benannten Geschossen:

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
geschoss alle EG
decke alle
wandauf geschoss=OG
dach alle
```

Danach gehört die Decke zum EG. Soll sie zum Geschoss darüber gehören, sie wählen und `geschoss OG`<!-- frato: pattern --> tippen.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Ein Geschoss allein zeigen | `zeigen geschoss=EG` |
| Wieder alles zeigen | `zeigen alle` |
| Alle Hölzer eines Geschosses wählen | `wählen geschoss=OG` |
| Alles wählen, was so heißt | `wählen name=ständer` |
| Eine Stückliste für ein Geschoss | `liste production eg.xlsx geschoss=EG` |
| Ein Plan je Geschoss | `pläne storey geschosse.pdf` |
| Die Pläne aller Wände im EG | `pläne group waende-eg.pdf geschoss=EG` |
| Umbenennen | `wählen geschoss=EG`, dann `geschoss Erdgeschoss` |

Eine Kopie bleibt im selben Geschoss. Steht sie einen Meter oder mehr höher oder tiefer, bekommt sie das Geschoss der Wände auf ihrer Höhe oder gar keines. In [IFC-Dateien](austausch.md) steht jedes Geschoss mit seiner Höhe.

## Ständerwerk und Regeln

Knopf „ständerwerk“. Hier stehen die Regeln, nach denen die Hölzer entstehen. Ohne Angabe von Wänden gilt der Befehl für alle Wände.

<!-- frato: drawing main -->
```
ständerwerk 1 ständerabstand=500
ständerwerk ständerabstand=500 riegel="800; 1600"
```

Das zweite Beispiel legt für alle Wände den Ständerabstand auf 500 und setzt Riegel in 800 und 1600 mm Höhe.

Die wichtigsten Werte mit ihren Vorgaben (Millimeter):

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `ständerabstand` | Ständerabstand, Achse zu Achse | 625 |
| `ständerbreite` | Ständerbreite | 60 |
| `ständertiefe` | Ständertiefe | Dicke der Schicht |
| `raster_ab` | Ständerraster beginnt am `start`, `end` oder an einer Linie `line` (`rasterabstand`) | `start` |
| `schwellendicke` | Dicke von Schwelle und Rähm | 60 |
| `schwelle` | Schwelle | ja |
| `rähme` | Anzahl Rähme | 2 |
| `randständer`, `öffnungsständer`, `sturzständer` | Randständer, Öffnungsständer, Sturzständer | ja |
| `kurzständer` | Kurzständer über und unter Öffnungen | ja |
| `sturzbreite`, `sturzhöhe`, `sturzhölzer`, `sturz_flach` | Sturz: Breite 60, Höhe 160, 2 Hölzer, hochkant. Passen zwei nicht nebeneinander in die Ständertiefe, wie bei der Innenwand 100, wird es eines in der Mitte. | |
| `brüstungsdicke` | Dicke des Brüstungsriegels | 60 |
| `riegel` | Riegelhöhen, durch Semikolon getrennt | keine |
| `stoßriegel` | Riegel an Plattenstößen | ja |
| `eckständer` | Eckständer als Nagelbasis | ja |
| `mindestabstand` | Mindestabstand zwischen Ständern | 50 |
| `zu_nah` | zu nahe Ständer: `move` oder `drop` | |
| `plattenbreite` | Plattenbreite | 1250 |
| `plattenlänge` | Plattenlänge | von selbst: die kürzeste, die die Wand abdeckt |
| `platten_stehend` | Platten stehen | |
| `versatz`, `schmalster_streifen` | Versatz der Reihen (625), schmalster Streifen (100) | |
| `stoß_auf_ständern` | Plattenstöße auf Ständern | ja |
| `lattenbreite`, `lattenabstand`, `konterlattenabstand` | Lattung: Breite, größter Abstand, größter Abstand der Konterlatten | |
| `über_decke` | Die äußeren Schichten gehen über den Deckenrand hinunter bis zur Wand darunter | von selbst: ja am Deckenrand |
| `unter_fuß` | So weit gehen die äußeren Schichten unter den Fuß, mit `über_decke` so viel weiter. Eine negative Zahl lässt eine Fuge | 0 |
| `geschossüberstand` | So weit stehen die inneren Platten am Geschossstoß über, wenn die Wand direkt auf der Wand darunter steht | 0 |
| `überstand_an` | Welche Wand die überstehenden Platten trägt: `lower` (die untere) oder `upper` (die obere) | `lower` |

**Der Deckenrand zwischen zwei Geschossen** ist von selbst verkleidet. Wird eine Wand mit „wandauf“ oder „wand“ an den Rand einer Decke gestellt, gehen ihre äußeren Schichten über den Deckenrand hinunter bis zur Wand darunter. Innenwände enden auf der Decke. So wird es abgeschaltet, für alle Wände oder mit der Nummer für eine:

```
ständerwerk über_decke=nein
```

„wandauf“ übernimmt, was bei der Wand darunter von Hand eingestellt ist, auch das Nein. In Zeichnungen, die es schon gibt, ändert sich nichts von selbst; dort schaltet `ständerwerk über_decke=ja`<!-- frato: run --> es ein.

Eine Meldung nennt Decke, Seite und Wand, wenn der Rand offen bleibt:

- Die Decke steht vor dem Ständerwerk vor, oder die Wand steht weiter innen.
- Die Wand hat außen keine Schicht.

Bleibt er nur auf einem Stück offen, steht auch das Stück da, etwa „von 1000 bis 4000 ab ihrem Anfang“.

Schließt ein Anbau an die Wand an, gehen die äußeren Schichten links und rechts davon hinunter. Liegt die Decke des Anbaus vor dem Deckenrand, sind Platten und Latten nur dort ausgeklinkt.

**Der Geschossstoß ohne Decke dazwischen:** Hängt die Decke zwischen den Wänden, steht die obere Wand direkt auf der unteren. Mit `geschossüberstand=27` bei der oberen Wand stehen die inneren Platten der unteren um 27 über, und die der oberen bleiben um 27 zurück. Der Überstand liegt auf der Schwelle der oberen Wand und wird auf der Baustelle befestigt, siehe [Detailgruppen](detailgruppen.md). Mit `überstand_an=upper` ist es umgekehrt. An Türen bleibt der Durchgang frei. Beide Werte lassen sich auch in der Liste „Konstruktionen“ neben der Höhe der Wand ändern. Eine Meldung kommt, wenn die Wände nicht in einer Linie stehen, einer von beiden innen die Platte fehlt, das Holz für den Überstand zu niedrig ist oder die Decke vor dem Stoß liegt: Dann lassen sich die Platten dort nur befestigen, bevor die Decke eingehängt ist.

**Wie lang die Platten sind,** richtet sich nach der Wand. Jede Schicht aus stehenden Platten nimmt die kürzeste Länge, die sie von unten bis oben abdeckt: 2500, 2800 oder 3000. Hat das Material in der Zeichnung eigene Plattenformate (`sheets` in [materialien.md](materialien.md)), gelten diese, soweit sie so breit sind wie `plattenbreite`. Reicht keine Länge, gibt es einen Stoß mit einem Riegel dahinter, und das Stück oben ist mindestens 400 hoch. Nur in der Spitze eines Giebels ist es so hoch, wie es dort ausgeht, aber nie schmaler oder niedriger als der schmalste Streifen (100). Dafür rückt das Programm Stöße neben der Firstpfette und an der Dachschräge auf einen anderen Ständer oder etwas tiefer. Eine mit `plattenlänge` genannte Länge bleibt.

Das Programm sorgt dafür, dass sich in einer Schicht keine Hölzer überschneiden, dass Ständer zwischen den Rähmen stehen und dass Plattenstöße auf Ständern liegen.

## Platten befestigen

Einmal angeben, womit eine Schicht gehalten wird und in welchem Abstand. Das Programm sucht die Hölzer hinter jeder Platte, legt die Reihen darauf und zählt.

<!-- frato: drawing platten -->
<!-- frato: expect 3 "124 Klammern 1,8x65 auf 2 Platten" -->
```
wand 0;0;0 2500;0;0 höhe=2700 schichten="platte 15 OSB; ständer 160"
ständerwerk 1 rähme=1
beplankung Wand 1 art=Klammern größe=1,8x65
```

Mit `alle` überspringt und nennt der Befehl Wände, Decken und Dächer ohne die gewünschte Plattenschicht. Sind sie selbst genannt, bricht der Befehl stattdessen ab.

Zwei Platten von 1250 × 2700, auf jeder 62 Klammern: 19 an jeder langen Kante, 8 dazwischen unten, 8 oben und 8 auf dem Ständer in der Mitte. Am Rand sitzen sie höchstens 150 auseinander, auf den Hölzern im Feld höchstens 300. Damit es an beiden Enden aufgeht, sind es am langen Rand 146,7.

**Die Abstände sind Vorgaben, kein Nachweis.** Was die Statik verlangt, muss von Hand eingetragen werden. Das steht auch in jeder Liste.

In der Liste „Konstruktionen“ geht es ohne Tippen: die Wand, die Decke oder das Dach anklicken. Unter der Liste stehen „Platten“ mit den Plattenschichten und „Befestigung“ mit Klammern, Nägeln, Schrauben oder „Nicht befestigt“, dahinter die Maße.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `art` | Klammern, Nägel, Schrauben oder „nicht befestigt“ | Klammern, auf Decken Schrauben |
| `größe` | Durchmesser x Länge | Klammer 1,8x50, Nagel 2,8x65, Schraube 4,5x60 |
| `rückenbreite` | Rückenbreite der Klammer | 11 |
| `am_rand`, `im_feld` | größter Abstand am Rand und im Feld | 150 und 300 |
| `randabstand` | vom Plattenrand bis zur Reihe | Mitte des Holzes, am Stoß Mitte der halben Holzbreite |
| `reihen` | Reihen an jedem Rand, 1 oder 2 | 1 |
| `baustelle` | größter Abstand, wo eine Platte erst auf der Baustelle am nächsten Element befestigt wird; „keine“: wie am Rand | in Wänden 70 |
| `baustelle_art`, `baustelle_größe` | womit dort: `same` wie im Werk, Klammern, Rillennägel oder Schrauben, und ihre Maße | wie im Werk; Rillennagel 2,1x50 |
| `schicht` | welche Schicht, wenn es mehrere aus Platten gibt: ihr Platz im Aufbau, in Decken und Dächern „oben 1“ oder „unten 1“ | |

```
beplankung Wand 1 am_rand=75
beplankung Wand 1
```

Was nicht genannt ist, bleibt. Die zweite Zeile ändert nichts und sagt, wie die Wand befestigt ist. Wird ein Fenster verschoben, die Wand geteilt oder ein anderer Ständerabstand genommen, rechnet das Programm die Reihen neu. Bei einem anderen Aufbau behält eine Schicht ihre Regel, wenn auf derselben Seite der Ständer wieder Platten aus ihrem Material liegen. Entfällt die Regel oder gilt sie jetzt für eine andere Dicke, sagt es eine Meldung.

**Einzelne Platten.** Die Platten wählen und `nur=ja` angeben. Mit `art=Schicht` folgen sie wieder ihrer Schicht. Selbst gezeichnete Platten werden genauso befestigt, dort gilt die Regel immer nur für die Platte. Sie wird an allen Hölzern gehalten, auf denen sie flach liegt.

**Am Grat.** Auf einem abgegrateten Gratsparren liegen die Platten beider Dachflächen, dort bekommt jede ihre Randreihe. Mit `abgraten=nein` am Dach berühren sie nur eine Kante, die nichts hält: Die Ränder am Grat werden dann als frei gemeldet. Ist das Dach in Elemente geteilt, zählen die Reihen im Gratsparren zur Baustelle, denn er steht schon, wenn die Elemente kommen. Bei steilen Dächern, schmalen Gratsparren oder langen Nägeln können die Nägel beider Platten im Holz aufeinandertreffen. Das sagt eine Meldung; dann hilft ein kürzeres Befestigungsmittel oder ein breiterer Gratsparren.

**Das obere Rähm** mit eigenen Stößen, wie im Detail „Elementstoß versetzt“, kommt erst drauf, wenn die Wände stehen. Dann bekommt die Platte oben zwei Reihen: eine im Werk in das untere Rähm und eine auf der Baustelle in das obere, beide mit dem Abstand am Rand.

**Auf der Baustelle.** Reicht eine Platte über den [Elementstoß](detailgruppen.md) auf den Ständer des nächsten Elements, wird sie dort erst befestigt, wenn beide stehen. Diese Reihe hat ihren eigenen Abstand und, auf Wunsch, ein eigenes Befestigungsmittel:

```
beplankung Wand 1 baustelle=70 baustelle_art=nail baustelle_größe=2,1x50
```

In der Liste steht sie in einer eigenen Zeile. In der BTLx-Datei fehlt sie, weil die Maschine im Werk sie nicht setzen kann; eine Meldung nennt die Anzahl. Regeln aus älteren Zeichnungen haben keinen eigenen Abstand und bleiben, wie sie sind.

**Meldungen** nennen, was angesehen werden sollte: Platten ohne Holz dahinter, freie Kanten, zu wenig Platz neben der Reihe und Befestigungsmittel, die zu kurz sind oder hinten herauskommen. Bei Wänden findet sie auch die [Prüfung](konstruieren.md).

**In der Ansicht** sind die Reihen an dem zu sehen, was gerade gewählt ist. An allen Platten zeigt sie:

```
befestigungzeigen on
```

Mit `off` ist keine zu sehen, mit `auto` wieder nur die an der Auswahl.

**Die Liste** zählt nach Element, Schicht und Größe, darunter steht die Summe:

```
beplankungsliste klammern.xlsx
```

Verschnitt und Verpackungsgrößen sind nicht dabei. Hat die eigene [Materialliste](materialien.md) einen Preis für „Klammer 1,8x65“ oder „Klammer“, rechnet sie auch den. Die Reihen gehen in die [BTLx-Datei](austausch.md) und stehen an der Platte im IFC.

## Detailgruppen

Jeder Betrieb baut Ecken, T-Stöße, Fenster und Türen auf seine Art. Eine Detailgruppe hält das fest: den Aufbau der Außen- und der Innenwände, das Raster und ein Detail für jede Stelle. Eine Gruppe wählen und zeichnen, mehr ist nicht nötig:

<!-- frato: new -->
```
detailgruppe "Holzrahmen 160"
wand 0;0;0 8000;0;0
wand 8000;0;0 8000;6000;0
```

Was der Betrieb immer nimmt, wird einmal in den Einstellungen (Strg+,) auf der Seite „Wände, Decken, Dächer“ eingestellt: die Detailgruppe, oder ohne Gruppe Aufbau, Ständerbreite und Ständerraster. Es geht auch mit `wandüblich ständerraster=600`. Das gilt für jede neue Wand in jeder Zeichnung. Was schon da ist, bleibt.

Wie sich Details ändern und selbst zeichnen lassen, wie lange Wände in Elemente geteilt und Gruppen weitergegeben werden, steht in [detailgruppen.md](detailgruppen.md).

<!-- frato: drawing main -->

## Von Hand geändert

Wird ein Ständer geschoben, gekürzt oder umbenannt, bleibt das erhalten, wenn sich die Wand ändert. Was von Hand geändert ist, merkt sich das Programm für jedes Holz einzeln: Lage, Querschnitt, Länge, Umriss und Dicke einer Platte, Name, Material, Gruppe, Farbe, Nummer und Bemerkung. Der Rest folgt der Wand. Eine Meldung nennt bis zu zehn solcher Hölzer.

Braucht die Wand ein Holz mit eigenen Notizen nicht mehr, sagt es die Meldung und wiederholt den Text, zum Beispiel „#2 Ständer (Bemerkung „Astloch“)“. So geht keine Notiz still verloren. Das gilt ebenso für Decken, Dächer und Treppen.

Ein gelöschtes Holz bleibt gelöscht.

<!-- frato: pattern table 3 -->
| Aufgabe | Knopf | Befehl |
|---|---|---|
| Handänderungen an gewählten Hölzern zurücknehmen | „rücksetzen“ | `rücksetzen` |
| Die Wand in einfache Hölzer auflösen | „freigeben“ | `freigeben` |
| Eine Wand mit allem löschen | „wandweg“ | `wandweg 3` |

Mit den Nummern der Hölzer sieht das so aus. Erst nimmt `rücksetzen` Handänderungen am Holz 1 zurück, dann verschwindet die Innenwand mit allem, dann löst `freigeben` die erste Wand in einfache Hölzer auf:

```
rücksetzen #1
wandweg 3
freigeben #1
```

Für die ersten beiden ein Holz der Wand wählen. „rücksetzen“ gibt den gewählten Hölzern wieder die Form, die die Wand vorsieht. „freigeben“ lässt alle Hölzer, wo sie sind. Sie folgen aber nicht mehr der Wand. Wände, die aneinanderstoßen, bilden eine Konstruktion und werden zusammen aufgelöst. Die Meldung sagt, wie viele Wände es waren und wie sie heißen. Sie nennt auch die Fuge oder die Überschneidung, wenn danach an einem Geschossstoß nur noch eine der beiden Wände Werte hat.

Verschieben, Drehen und Spiegeln:

- Werden alle Hölzer einer Wand verschoben, verschiebt sich die Wand. Dasselbe gilt für das Drehen um eine senkrechte Achse. Die Nachbarwände gehen mit, siehe [Wand ändern](#wand-ändern). Bei einer Verschiebung nach oben oder unten bleibt auf seiner Höhe, was darauf steht, und eine Meldung nennt es.
- Werden alle Hölzer einer Wand gekippt oder gespiegelt, bleiben gewöhnliche Hölzer, und eine Meldung sagt es.
- Werden alle Hölzer einer Wand kopiert, ist auch die Kopie eine Wand, mit ihren Öffnungen und dem, was von Hand geändert ist. Werden nur einige kopiert, entstehen gewöhnliche Hölzer. Bei einer gespiegelten Kopie auch, und eine Meldung sagt es.
- Werden alle Hölzer einer Wand gelöscht, ist die Wand gelöscht.

## Zeichnungen von früher

Mit einer neuen Version des Programms können sich die Regeln ändern, nach denen es Wände, Decken und Dächer baut. Alte Zeichnungen bleiben trotzdem, wie sie sind:

- **Öffnen ändert nichts.** Auch ein neuer Name, ein Geschoss, ein Material, eine Bemerkung oder ein Wert, der schon so war, ändert kein Holz.
- **Wird eine Wand wirklich geändert,** baut das Programm sie nach den heutigen Regeln neu, dazu die Wände, die an sie stoßen. Passt eine weitere Wand an der Ecke nicht mehr dazu, geht auch sie mit. Alle anderen Wände bleiben. Eine Decke oder ein Dach wird als Ganzes neu gebaut, wenn daran etwas geändert wird oder an einer Wand, nach der sie sich richten.
- **Ein Hinweis** nennt dann jede Wand, jede Decke und jedes Dach mit neuen Teilen und sagt, wie viele es sind. Er nennt auch Teile, die es vorher nicht gab. Mit `zurück` ist alles wieder wie vorher.
- **Elemente** behalten Gewicht, Schwerpunkt und Anschlagpunkte, solange ihre Hölzer bleiben, wie sie sind.
- **Steht beim Öffnen, dass Elemente nicht sicher sind,** stammt die Zeichnung aus einer Version, die noch nicht gespeichert hat, was zu welchem Element gehört. Dann zeigt das Programm kein Gewicht und keine Anschlagpunkte. Wird ein solches Teil angeklickt, steht das auch in seinen Eigenschaften. Ein Holz der Wand oder Decke wählen und `rücksetzen regeln=ja`<!-- frato: pattern --> eingeben. Dann rechnet das Programm sie nach den heutigen Regeln neu aus, und die Zahlen sind wieder da. Was von Hand geändert ist, bleibt. Ohne `regeln` fragt das Programm bei solchen Teilen nach, statt Handänderungen zurückzunehmen.

Sind die Hölzer schon zugeschnitten, den Hinweis ansehen, bevor es weitergeht.

## Grenzen

Wände stehen senkrecht. Öffnungen sind Rechtecke in der Ebene der Wand. Es gibt keine runden Öffnungen, keine übereinander stehenden Öffnungen und keine Einzelregeln für ein Holz. Höchstens 500 Wände, 200 Öffnungen je Wand und 16 Schichten.

## Dächer

Ein Dach entsteht in einem Schritt: Dachflächen, Pfetten, Sparren, Grate, Kehlen und die Kerven dazwischen. Wie die Wand bleibt es ein Dach. Wird die Neigung geändert, folgen die Hölzer.

![Ein Walmdach auf vier Wänden, darunter die Liste „Konstruktionen“](bilder/dach.png)

Knopf „dach“. Das Dach steht auf Wänden oder auf einem Umriss:

<!-- frato: pattern -->
| Aufgabe | Eingabe |
|---|---|
| Satteldach auf allen Wänden, 38° | `dach` und dann noch einmal Enter |
| Satteldach mit 35° auf allen Wänden | `dach alle 35` |
| Walmdach mit 30° auf allen Wänden | `walmdach alle 30` |
| Dach auf vier Ecken, Oberkante Fußpfette 2500 | `dach 0;0;0 8000;0;0 8000;6000;0 0;6000;0 höhe=2500` |

Die Wände müssen einen geschlossenen Umriss bilden. Gibt es noch keine Wand, fragt der Befehl gleich nach den Ecken des Umrisses. Liegt eine [Decke](decken.md) auf den Wänden, steht das Dach auf der Decke. Stehen mehrere Geschosse übereinander, liegt es auf dem obersten, auch wenn gerade Wände von unten gewählt sind. Die Meldung sagt das. Soll es wirklich auf die unteren Wände, Hölzer von ihnen wählen und `dach auswahl`<!-- frato: pattern --> tippen. Der Umriss ist die Außenkante der Fußpfetten, auf Wänden die Außenseite des Ständerwerks. Ab dort zählt der Überstand.

Bei einem Haus in L-Form bekommen die Enden der beiden Flügel Giebel. An der Außenecke dazwischen treffen sich zwei Traufen, dort entsteht ein Walm. Die Meldung sagt, wo das ist und mit welchen Befehlen dort ein Giebel entsteht.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `dachform` | `gable` Satteldach, `hip` Walmdach, `shed` Pultdach | `gable` |
| `dachneigung` | Dachneigung | 38° |
| `überstand` | Überstand an der Traufe | 500 |
| `ortgang` | Überstand am Giebel | 400 |
| `höhe`, `bezug` | Höhe, gemessen an der Oberkante der Fußpfette (`plate`) oder der Sparren (`rafter`) | die Pfette liegt auf den Wänden |
| `sparrenabstand` | Sparrenabstand | 800 |
| `giebelwände` | Wände an den Giebeln: `roof` bis unter das Dach, `plate` ebenso über einem waagerechten Rähm, `level` waagerecht | `roof` |

**Ändern.** Gibt es nur ein Dach, genügt es zu nennen, was sich ändert. Sonst steht zuerst seine Nummer, oder eines seiner Hölzer ist gewählt.

<!-- frato: drawing haus -->
```
dachdaten dachneigung=40
dachdaten 1 überstand=600
sparren sparrenabstand=700
```

Sparren, Kerve, Pfetten und Überstände, die immer gelten sollen, einmal in den Einstellungen (Strg+,) auf der Seite „Wände, Decken, Dächer“ einstellen, oder mit `dachüblich sparrenbreite=100 sparrenhöhe=220`. Sie gelten für jedes neue Dach, nicht für die vorhandenen.

`dachdaten` ändert Neigung, Höhe, Überstände, Umriss und Namen. Mit `seite` oder `stelle` ist nur eine Seite gemeint: Sie kann Giebel werden (`art=gable`) oder einen Knick bekommen (`knickhöhe`, `knickneigung`). `überstand` (auch `traufe`) ist der Überstand an der Traufe, den Knick setzt nur `knickhöhe`.

`sparren` ändert die Regeln für die Hölzer. Mit `sparren mit_hölzern=nein`<!-- frato: run --> bleiben nur die Dachflächen. Ein Klick auf eine ihrer Kanten führt zum Dach. Mit `sparren mit_hölzern=ja`<!-- frato: run --> kommen die Hölzer wieder dazu.

**Haus länger.** Ist der Umriss ein Rechteck, hat das Dach Länge und Breite: `dachdaten länge=10500`<!-- frato: pattern --> oder die Felder unter der Liste „Konstruktionen“ (F4). Gemeint ist der Umriss ohne Überstände; die Länge läuft in Richtung First, bei einem Walmdach entlang der ersten Seite des Umrisses. Der Anfang bleibt stehen, das ist das linke oder vordere Ende. Mit `ende=anfang` wandert dieses, mit `ende=beide` wandern beide gleich weit. Geändert wird nur das Dach: Wände und Decken bleiben, und die Meldung nennt die Zeilen, mit denen sie nachkommen. Soll das ganze Haus in einem Schritt länger werden, stattdessen die Giebelwand mit [`mitnehmen=ja`](#länger-und-breiter) verschieben. Jeder andere Umriss wird mit seinen Ecken angegeben, auch in Anführungszeichen: `dachdaten umriss="0;0 10500;0 10500;8000 0;8000"`<!-- frato: pattern -->.

**Woran gemessen wird.** Alles zählt ab der Außenkante der Fußpfette. Überstände werden waagerecht gemessen, an Traufe und Giebel. Kerve und Obholz werden quer zum Sparren gemessen, nicht lotrecht. Obholz (`obholz`) ist, was über der Fußpfette vom Sparren stehen bleibt. Zusammen mit der Kerve ergibt es die Sparrenhöhe, darum wird nur eins von beiden angegeben: `obholz` bei `dach`, `kerventiefe` bei `sparren`.

![Schnitt durch die Traufe: Überstand waagerecht, Kerve und Obholz quer zum Sparren](bilder/dach-masse.png)

**Krüppelwalm.** Ein Satteldach zeichnen und aus der Giebelseite eine Traufe machen, die höher liegt als die anderen. `höhe` ist dort die Oberkante der oberen Fußpfette, hier 1300 über der unteren:

<!-- frato: new -->
<!-- frato: expect 2 elements=37 -->
```
dach 0;0;0 8000;0;0 8000;6000;0 0;6000;0 höhe=2500 dachneigung=40
dachdaten seite=2 art=eaves höhe=3800 dachneigung=45
```

**Zwei Neigungen.** Sind beide Seiten verschieden steil, sind die Sparren am First trotzdem auf beiden Seiten lotrecht geschnitten. Die Firstpfette liegt so:

1. Sie bleibt mittig unter dem First, solange die Sparren beider Seiten dort mindestens 30 mm Auflager haben. Die Kerven dürfen verschieden tief sein, aber keine tiefer als eingestellt.
2. Sonst rückt sie zur flacheren Seite, nur so weit, bis beide 30 mm haben.
3. Geht auch das nicht, trägt sie nur die flacheren Sparren, mit voller Kerve über ihre ganze Breite. Die steileren bekommen auf ihr keine Kerve und müssen am First gehalten werden.

Ein Hinweis nennt dann die Seite ohne Auflager und die kleinste Breite der Firstpfette (`firstbreite`), mit der beide 30 mm hätten, wenn es bis 300 mm eine gibt. **Wie die steileren Sparren gehalten werden, muss ein Statiker sagen.**

Zwischen 2 und 3 springt die Pfette. Beispiel: 30° auf der einen Seite, Firstpfette 140, Sparren 200. Bis 43° auf der anderen Seite haben beide ihr Auflager, ab 44° nur noch die flacheren. Bei 45° nennt der Hinweis 160:

<!-- frato: new -->
<!-- frato: expect 2 "Seite 3 keines" expect 2 "160 mm breiten Firstpfette" -->
```
dach 0;0;0 8000;0;0 8000;6000;0 0;6000;0 höhe=2500 dachneigung=30
dachdaten seite=3 dachneigung=45
sparren firstbreite=160
```

Soll statt der lotrechten Schnitte eine Gehrung entstehen, zwei Sparren wählen und den Knopf „first“ aus den [Verbindungen](verbindungen.md) nehmen. Der steilere Sparren wird unten dabei länger und kann in die Firstpfette ragen. `kollision` zeigt es, und eine Kerve auf der Pfette behebt es.

**Wände, die nicht am Dach enden.** Der Umriss gehört auf die Außenseite der Ständer. Liegt er stattdessen auf den Linien der Wände, bleiben die Giebel offen. Das Programm verschiebt nichts von selbst, aber die Meldung nennt die Wände, ihre Seiten des Daches und die Zeile, die es behebt:

<!-- frato: new given wand 0;0 8000;0 | wand 8000;0 8000;6000 | wand 8000;6000 0;6000 | wand 0;6000 0;0 -->
<!-- frato: expect 1 "Wand 2 (Seite 2)" expect 2 "Reicht bis unter das Dach: Wand 2, Wand 4" -->
```
dach 0;0;0 8000;0;0 8000;6000;0 0;6000;0 höhe=2620
dachdaten dach=1 von_wänden=ja
```

Eine Innenwand bleibt so hoch, wie sie gezeichnet ist. Ragt sie in die Sparren oder darüber hinaus, sagt es die Meldung. Die zweite Zeile lässt sie unter dem Dach enden:

<!-- frato: expect 1 "Ragt in die Sparren von Dach 1" -->
```
wand 3000;0 3000;6000 höhe=4000 aufbau=inner
wanddaten 5 oberkante=roof dach=1
```

Auch `kollision` findet Wände, die oben aus dem Dach kommen, selbst wenn sie zwischen zwei Sparren stehen und keinen berühren.

**Dach ohne Wände.** Für ein Dach auf Pfosten, etwa einen Carport, müssen Umriss und Höhe von Hand angegeben werden. Der Umriss ist die Außenkante der Pfetten, `höhe` ihre Oberkante. Seite 1 ist die erste Kante des Umrisses. Beim Pultdach liegt dort die Traufe, gegenüber ist die hohe Seite.

<!-- frato: new -->
<!-- frato: expect 1 elements=15 -->
```
dach -600;-70;0 6600;-70;0 6600;5570;0 -600;5570;0 dachform=shed dachneigung=5 höhe=2490 ortgang=0 pultüberstand=500 sparrenabstand=640 fußpfettenbreite=140 fußpfettenhöhe=240 firstbreite=140 firsthöhe=240
```

Das sind 13 Sparren 80 × 200 × 6682,9 auf zwei Pfetten 140 × 240 × 7200. `pultüberstand` ist der Überstand an der hohen Seite. Ohne ihn gilt dort `ortgang`, der Überstand an den Giebeln. Für die Hölzer gibt es diese Werte. Die mit Stern kennt auch `dach`, alle ändert später `sparren`:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `fußpfettenbreite`, `fußpfettenhöhe` * | Fußpfette | 120 × 120 |
| `firstbreite`, `firsthöhe` * | Firstpfette, beim Pultdach die Pfette an der hohen Seite | 140 × 240 |
| `fußpfette` | mit Fußpfette (`ja`, `nein`) | `ja` |
| `first` * | am First: `purlin` Pfette, `board` Bohle (40 × 240), `none` ohne | `purlin` |
| `mittelpfetten` * | Mittelpfetten, nach Anteil des Wegs von der Wand zum First oder Höhe der Oberkante, etwa `50%` oder `3700; 4400`. Beim Pultdach zählt der Weg von Wand zu Wand, ohne die Überstände | keine |
| `mittelpfettenbreite`, `mittelpfettenhöhe` | Mittelpfetten | 140 × 240 |
| `kerventiefe` | Tiefe der Kerve, höchstens so tief, dass die Auflage nicht breiter wird als die Pfette | 40 |
| `sparrenbreite`, `sparrenhöhe` * | Sparren | 80 × 200 |
| `sparrenabstand` * | Sparrenabstand von Mitte zu Mitte | höchstens 800 |
| `abstandsart` | `even` gleichmäßig geteilt, `left` oder `right` immer der volle Abstand ab links oder rechts, von außen gesehen | `even` |
| `traufschnitt` | Schnitt an der Traufe: `plumb` lotrecht, `square` rechtwinklig, `level` waagerecht, `plumb_level` lotrecht und waagerecht | `plumb` |
| `lothöhe` | Höhe des lotrechten Teils bei `plumb_level` | 100 |
| `gratsparrenbreite`, `gratsparrenhöhe` | Gratsparren | 120 × 240 |
| `abgraten` | Gratsparren abgraten; mit `nein` liegen sie tiefer und bleiben rechteckig | `ja` |
| `kehlsparrenbreite`, `kehlsparrenhöhe` | Kehlsparren | 120 × 220 |
| `kehlbalken`, `kehlbalkenhöhe` | Kehlbalken und die Höhe ihrer Unterkante | `nein` |
| `kehlbalkenbreite`, `kehlbalkendicke` | Kehlbalken, Breite und Höhe | 80 × 160 |
| `doppelt` | doppelt nebeneinander: `trimmers` Sparren neben Öffnungen, `headers` Wechsel | keine |
| `mindestlänge` | Sparren weglassen, die kürzer sind | 300 |
| `material` | Material der Hölzer | C24 |

**Zangen.** „zange“ öffnet die Einstellungen für das gewählte Dach. Gibt es mehrere, vorher einen Sparren wählen oder die Dachnummer angeben. Ohne Dach wird damit weiter ein einzelnes Holz gezeichnet.

<!-- frato: new -->
```
dach 0;0;0 10000;0;0 10000;8500;0 0;8500;0 höhe=940 dachneigung=42 mittelpfetten=50%
sparren kehlart=paar jedes=2 kehlbalkenhöhe=pfette
```

Links und rechts vom Sparren liegt je eine Zange 60 × 160. Die Unterkante folgt den untersten gleich hohen Mittelpfetten. Ohne diese wird die Höhe in Millimetern angegeben. Gezählt wird am Ortgang von 1 an und über Gauben und Öffnungen hinweg. Bei `jedes=2` sitzen die Zangen hier an den Sparrenpaaren 2, 4, 6, 8, 10, 12 und 14. Ist ein Pfosten im Weg oder reicht der Platz nicht, entfallen beide Hölzer. Die Meldung nennt den Platz. Eine andere Neigung oder ein neuer Sparrenabstand ändert die Zangen mit.

Der Rücksprung von der Dachfläche beträgt 20 mm. Je Ende geht ein Bolzen M12 durch alle drei Hölzer. In der Liste „Konstruktionen“ lassen sich Rücksprung, Durchmesser und Bolzenzahl ändern (null bis zwei). Ein Kehlbalken zwischen den Sparren bekommt mit „kehlart=zwischen“ einen eigenen Anschluss: ohne, Zapfen oder Schrauben. Schrauben ins Hirnholz brauchen eine passende Zulassung. Die Abstände sind Setzregeln, kein Tragfähigkeitsnachweis.

Ein Pultdach mit Pfosten und Kopfbändern macht `carport` in einem ([carport.md](carport.md)). Unter einem Dach von `dach` werden die Pfosten von Hand gezeichnet, wie dort im zweiten Teil. Sind sie in die Pfetten gezapft, werden sie bei einer anderen Neigung mit dem Dach länger oder kürzer. Kopfbänder gehen dann mit der Pfette nach oben oder unten und behalten ihren Schenkel. Das Programm nennt, welche.

**Dachfenster und Schornstein.** Knopf „dachwechsel“, oder `dachfenster` tippen. Der Befehl schneidet die Sparren im Weg ab und setzt Wechsel zwischen die Sparren daneben.

<!-- frato: drawing haus table 2 pattern=1 -->
| Aufgabe | Eingabe |
|---|---|
| Fenster 800 × 1200 von Ecke zu Ecke | `dachfenster` und zwei Punkte |
| Fenster auf Seite 1, 3000 vom linken Ende, 2000 über der Traufe | `dachfenster seite=1 position=3000 traufabstand=2000` |
| Schornstein 400 × 400, Mitte bei 6000;1200 | `dachwechsel mitte=6000;1200 für=chimney` |
| Fenster 1 verschieben | `dachwechsel öffnung=1 traufabstand=1800` |
| Fenster 1 wieder entfernen | `dachwechsel öffnung=1 entfernen=ja` |
| Sparren neben Öffnungen und Wechsel doppelt | `sparren doppelt=trimmers,headers` |

`position` zählt vom linken Ende der Seite, von außen gesehen. `traufabstand` zählt von der Traufe in der Dachneigung. Die Länge eines Fensters wird in der Dachneigung gemessen, die eines Schornsteins waagerecht. Zum Schornstein bleiben 50 mm Abstand, `luft` legt ihn fest. **Welcher Abstand nötig ist, sagen Hersteller und Schornsteinfeger.**

Die Sparren bleiben, wo sie sind. Ist neben der Öffnung viel Platz bis zum nächsten Sparren, schließt ein Hilfssparren ihre Seite. Trifft die Öffnung einen Sparren nur am Rand, sagt ein Hinweis, wie weit sie verschoben werden müsste. Läuft eine Pfette durch die Öffnung, wird sie nicht geschnitten, und ein Hinweis nennt sie. In den Listen stehen die Öffnungen unter ihrem Dach. Dort lassen sich Lage und Größe ändern.

**Gaube.** Knopf „gaube“. Angegeben wird, wo die Front steht. Das Programm macht den Rest: Front mit Fenster, zwei Wangen, das Dach der Gaube und die Wechsel im Hauptdach. Ohne weitere Angabe wird es eine **Schleppgaube**.

![Eine Schleppgaube auf einem Dach, dessen Sparren zu sehen sind](bilder/gaube.png)

<!-- frato: table 2 pattern=2 -->
| Aufgabe | Eingabe |
|---|---|
| Mitten auf Seite 1, mit üblichen Maßen | `gaube seite=1` |
| Von einem Ende der Front zum anderen | `gaube` und zwei Punkte |
| Auf Seite 3, 2400 breit, 3000 vom linken Ende, 1000 ab der Traufe | `gaube seite=3 position=3000 traufabstand=1000 breite=2400` |
| Gaube 1 höher machen | `gaube gaube=1 höhe=1300` |
| Fenster 1200 × 700 | `gaube gaube=1 fensterbreite=1200 fensterhöhe=700` |
| Gaube 1 entfernen | `gaube gaube=1 entfernen=ja` |

`position` und `traufabstand` zählen wie bei einer Öffnung, `position` also bis zur linken Ecke der Gaube. Die Breite zählt über die Ständer der Wangen, die Höhe an der Front vom Hauptdach bis zum Dach der Gaube. Die Tiefe wird nicht angegeben: Sie folgt aus der Höhe und den Neigungen. Reicht die Gaube über den First, sagt das Programm, um wie viel. Dann hilft eine niedrigere Front, ein flacheres Gaubendach oder ein Platz weiter unten. Steht sie zu nah am Ortgang, nennt es den kleinsten Abstand. Steht die Front vor der Hauswand über dem Dachüberstand, sagt ein Hinweis auch das.

**Gaube auf die andere Dachseite setzen:** Der Abstand von der Traufe in der Dachschräge bleibt gleich. Passt die Gaube dort nicht, mit `traufabstand` einen anderen Abstand angeben. Ein Dachfenster sitzt beim Seitenwechsel ohne diese Angabe mittig in der Schräge.

Unter jeder Wange laufen zwei Sparren durch, mit `doppelt=nein` einer. Hat das Dach Schichten, liegt außen daneben ein **Beiholz**, wenn die Sparren nicht bis unter die Konterlatte an der Wange reichen. Bei einer dicken Verkleidung ist es ein weiterer Sparren. So endet keine Latte und kein Brett neben der Gaube in der Luft. Das lichte Maß bleibt. Ein Sparren, der ihnen im Weg steht, entfällt. Ein Sparren dicht daneben entfällt auch, wenn das Feld ohne ihn nicht zu breit wird. Sonst rückt er in die Mitte des Feldes. Die Front steht auf einem Wechsel, der oben waagerecht ist. Ohne Angabe wird das Fenster so groß, wie es in die Front passt. `schichten` legt den Aufbau von Front und Wangen fest, wie bei einer Wand. Die Teile gehören zur Gruppe des Dachs. Der Name der Gaube steht in der Untergruppe, nicht in der Spalte „Gruppe“ der Stückliste. Unter dem Dach steht die Gaube selbst mit ihren Maßen zum Ändern. Ändert sich das Dach oder wird es verschoben, geht sie mit. Auch ihre Neigung folgt dem Dach, solange keine eigene angegeben ist. Mit eigener Neigung behält sie diese, und ein Hinweis nennt sie. Ist für ihre Sparren nur eine Breite oder nur eine Höhe angegeben, folgt das andere Maß weiter den Sparren des Dachs. Das Dach einer Schleppgaube endet mit den Wangen.

**Gaube mit Satteldach oder Walm.** Gewählt wird sie mit `art`: `schleppgaube`, `satteldach` oder `walm`. Mit dem Knopf wird zuerst der Ort angeklickt, nach dem Dach der Gaube fragt das Programm am Ende. Eine Gaube, die schon da ist, bekommt so ein anderes Dach und behält ihren Platz, ihre Breite und ihre Höhe.

![Ein Haus mit einer Schleppgaube, einer Gaube mit Satteldach und einer mit Walm](bilder/gauben.png)

<!-- frato: drawing gauben table 2 given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=45 | gaube side=1 -->
| Aufgabe | Eingabe |
|---|---|
| Mitten auf Seite 3 eine mit Satteldach, 1800 breit | `gaube seite=3 art=satteldach breite=1800` |
| Aus Gaube 1 eine mit Satteldach machen | `gaube gaube=1 art=satteldach` |
| Aus Gaube 1 eine mit Walm machen | `gaube gaube=1 art=walm` |
| Den Überstand an den Wangen ändern | `gaube gaube=1 wangenüberstand=200` |

Die Höhe der Front zählt hier bis zum Dach über der Außenseite der Wangen, der First liegt also höher. Ohne Angabe wird das Gaubendach so steil wie das Hauptdach, höchstens aber 45°. Es steht vorn und an den Wangen 300 über. `wangenüberstand` gibt den Wangen einen eigenen Überstand.

Auf den Wangen liegen Fußpfetten, oben eine Firstbohle, beim Walm kommen zwei Gratsparren dazu. Die Öffnung im Hauptdach endet dort, wo die Wangen enden. Dahinter laufen die Sparren des Hauptdachs unter der Gaube durch. Auf ihnen liegen zwei **Kehlbohlen**, und darauf stehen die Sparren der Gaube. Hat das Dach einen Aufbau, enden die Schichten beider Dächer an der Kehle. Unter dem Überstand an den Wangen läuft die Schalung des Hauptdachs bis dorthin weiter. Ist das Dach gedämmt oder innen bekleidet, steht auf dem Wechsel hinter der Gaube ein kleiner **Giebel** aus Schwelle, Rähm und Ständern: Er schließt das Dreieck zwischen Wechsel und Gaubendach, trägt die Bekleidung und wird mit gedämmt. An First, Grat und Kehle der Gaube sind ihre Bretter und Platten schräg geschnitten, damit an der Spitze und an der Traufecke kein Schlitz offen bleibt.

Ist die Gaube mit Walm so niedrig oder so breit, dass sich ihre Grate nicht vor dem Hauptdach treffen, nennt das Programm die kleinste Höhe. Das tut es auch bei einer Front, die für Sparren und Wangen zu niedrig ist. Stehen zwei Gauben zu nah nebeneinander, nennt es den kleinsten Abstand von Mitte zu Mitte. Die Dachschichten zählen dabei mit: Werden sie erst später aufgelegt, brauchen Gauben mit First etwas mehr Platz. Sparren unter 300 Länge an der Spitze lässt es weg und sagt es. Am Walm hängen die Schifter vor der Front und neben den Wangen nur am Gratsparren, unter ihnen ist kein Rähm. Ein Hinweis nennt ihre Zahl: Die Schifter dort anschrauben und an der Traufe mit einem Stirnbrett verbinden. Ob Wechsel, Sparren und Kehlbohlen tragen, rechnet das Programm nicht: **Das sagt der Statiker.**

**Zwei Dächer verschneiden.** Knopf „dachverschneiden“. Ein Anbau, ein Vordach oder ein Zwerchhaus bekommt ein eigenes Dach. Mit diesem Befehl läuft es weiter, bis es auf das Hauptdach trifft.

![Ein Nebendach endet mit zwei Kehlbohlen auf den Sparren des Hauptdachs](bilder/nebendach.png)

<!-- frato: drawing nebendach table 2 pattern=1 given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=42 | dach 3000;-5000;0 7000;-5000;0 7000;0;0 3000;0;0 height=2500 pitch=42 -->
| Aufgabe | Eingabe |
|---|---|
| Beide Dächer im Modell zeigen | `dachverschneiden`, ein Holz von jedem Dach anklicken, Enter |
| Dach 2 endet an Dach 1 | `dachverschneiden nebendach=2 hauptdach=1` |
| Kehlbohlen 50 dick und 200 breit | `dachverschneiden nebendach=2 hauptdach=1 dicke=50 breite=200` |
| Ohne Kehlbohlen | `dachverschneiden nebendach=2 hauptdach=1 dicke=0` |
| Wieder trennen | `dachverschneiden nebendach=2 hauptdach=1 entfernen=ja` |

Zuerst beide Dächer mit `dach` zeichnen, das Nebendach bis an die Wand des Haupthauses. Das niedrigere endet am höheren. Die Sparren des Hauptdachs laufen darunter durch. Nur wo das Haus des Nebendachs vor der Wand steht, enden sie an der Wand. Auf den Sparren liegen entlang der Kehlen Bohlen, und darauf stehen die Schifter des Nebendachs. Die Bohlen gehören zum Nebendach. Ohne Angabe sind sie 40 mm dick und so breit, wie die Schifter es brauchen.

Beide Dächer bleiben änderbar. Wird eines verschoben oder gehoben, oder werden Neigung oder Umriss geändert, rechnet das Programm den Anschluss neu. Treffen sich die Dächer nicht mehr, endet das Nebendach an seiner eigenen Seite, und ein Hinweis sagt den Grund. Sobald sie sich wieder treffen, ist der Anschluss wieder da. In den Listen steht er unter dem Nebendach als „Endet an Dach“. Dort lassen sich die Bohlen ändern oder die Dächer trennen.

Das Hauptdach muss mindestens so hoch sein wie das Nebendach. Das Nebendach muss auf eine einzige Dachfläche treffen, nicht über einen Grat oder First hinaus. Schifter unter 300 mm Länge lässt das Programm weg und nennt ihre Zahl. **Eine Pfette, die auf dem Hauptdach endet, braucht dort ein Auflager.** Das muss von Hand gezeichnet werden, ein Hinweis erinnert daran. Ob die Sparren des Hauptdachs die Last tragen, sagt der Statiker.

**Dachaufbau.** Knopf „dachaufbau“, dann Enter. Ein Wort legt alles auf die Sparren, was ein Ziegeldach unter den Ziegeln braucht: Schalung, Folie, Konterlattung und Lattung.

![Ein Dach mit Schalung, Konterlattung und Lattung, die Latten nach dem Lattmaß eingeteilt](bilder/dachaufbau.png)

<!-- frato: drawing haus table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Aufbau für ein Ziegeldach | `dachaufbau tiles` |
| Dazu Dämmung zwischen den Sparren und Gipsplatten innen | `dachaufbau insulated` |
| Lattmaß nach den Angaben des Ziegels | `dachaufbau lattmaß=340 erste_latte=320 letzte_latte=30` |
| Eigene Schichten auf den Sparren | `dachaufbau oben="platte 22; konterlattung 40; lattung 40"` |
| Schalung aus schmaleren Brettern | `dachaufbau oben="schalung 24; konterlattung 30; lattung 30" brettbreite=120` |
| Unter den Sparren nur Latten | `dachaufbau unten="lattung 30"` |
| Dämmung 160 in Sparren von 200, die Luft darüber eingeschlossen | `dachaufbau dazwischen="dämmung 160 Mineralwolle; luft 40 Luft"` |
| U-Wert des Dachs | `uwert dach=1` |
| Alle Schichten entfernen | `dachaufbau none` |

Die Schichten beginnen immer an den Sparren: `oben` zählt nach oben, `unten` nach unten, `dazwischen` liegt dazwischen. Es gelten die Wörter der Wand: `schalung`, `platte`, `lattung`, `konterlattung`, `dämmung`, `folie` und `luft`. Dämmung, Folie und Luft brauchen Platz und stehen mit ihrer Fläche in der Dachliste, sind aber keine Teile. Die Fläche der Dämmung zählt über die Sparren hinweg, bei 80 breiten Sparren alle 770 also rund ein Zehntel mehr, als dazwischen liegt. Bei Schichten ist dort jede Öffnung abgezogen, auch eine kleine.

**U-Wert des Dachs.** Sobald ein Dach Schichten hat, rechnet `uwert` auch für das Dach. Jede Gaube bekommt eigene Werte für ihr Dach, ihre Wangen und ihre Front ohne das Fenster. Dämmung in den Wangen wird der Gaube mitgegeben, zum Beispiel `gaube gaube=1 schichten="platte 15 OSB; ständer 120 C24 + Mineralwolle 035; platte 15"`<!-- frato: pattern -->. Füllt die Dämmung die Sparren nicht ganz, nimmt das Programm an, dass die Luft darüber hinterlüftet ist: Sie und alles darüber zählt dann nicht mit. Ist sie eingeschlossen, muss die Luft als Schicht dazugeschrieben werden, bis die Sparren voll sind, wie in der Tabelle.

**Lattmaß.** Das Programm misst in der Dachneigung von Oberkante Latte bis Oberkante Latte. Ohne Angabe liegt die erste Latte mit ihrer Oberkante 350 über der Traufe, die letzte 40 unter dem First. Dazwischen teilt es gleichmäßig auf, und kein Feld wird größer als `lattmaß`. Ohne Angabe richtet sich das größte Lattmaß nach der Dachneigung. Ein Hinweis nennt Reihen und Lattmaß jeder Seite. **Es gilt, was der Hersteller des Ziegels vorgibt.**

Bretter und Latten sind ohne Angabe höchstens 5000 lang (`board_length`, `batten_length`) und stoßen auf Sparren, in der nächsten Reihe auf anderen. An Traufe und Ortgang enden die Schichten bündig. An First, Grat und Kehle treffen sich die Schichten beider Seiten. An Grat und Kehle sind Bretter und Latten schräg geschnitten. Neben einer Gaube läuft an Wange und Kehle eine eigene Konterlatte mit, auf der die Latten enden. Ragt ein Brett oder eine Latte mehr als 100 über das letzte Holz hinaus, nennt ein Hinweis Zahl und Ort. Das trifft vor allem Grate und Kehlen: Dort ein Holz unter die Enden setzen. Dachfenster und Schornstein bleiben frei. **Gauben** bekommen auf ihrem Dach dieselben Schichten, mit eigenem Lattmaß für ihre Neigung. Sind die Sparren der Gaube niedriger als die Dämmung dick ist, sagt es ein Hinweis. Er nennt auch Schichten, die dort ganz entfallen. Wo ein **Nebendach** am Hauptdach endet, enden die Schichten beider Dächer an der Kehle. Jedes der beiden Dächer hat seinen eigenen Aufbau, er muss also zweimal eingegeben werden. Innen endet die Bekleidung des Nebendachs an der Wand des Haupthauses.

![Ein Haus mit Gaube und Anbau, die Schalung und die Latten enden an den Kehlen und an der Gaube](bilder/dachaufbau-gaube.png)

Die Bekleidung innen endet an den Wänden, an Pfetten und an Kehlbalken. Die Schichten gehören zum Dach: Neue Neigung, neue Öffnung, und sie passen wieder.

Nicht dabei sind Konterlatten entlang von Grat und Kehle des Dachs, Gratlatten, Traufbohlen und die Ziegel selbst. Die Maße der Latten sind übliche Werte. Liegen die Sparren für die Latten weit auseinander, sagt es ein Hinweis.

### Dächer in Elementen

Knopf „dachelemente“. Er teilt Dächer in Elemente, die in der Halle gebaut und mit dem Kran verlegt werden. Ein Element ist ein Stück einer Dachseite von der Traufe bis zum First: Sparren mit allen Schichten. Hat das Dach keine Schichten, sind es Rahmen aus Sparren. **Nicht dabei sind** Pfetten, Grat- und Kehlsparren, Kehlbalken, Kehlbohlen und die Gauben mit ihren Sparren. Sie stehen schon, wenn die Elemente kommen.

Die Stöße laufen die Dachneigung hinauf und liegen auf Sparrenachsen. Sie gehen nie durch ein Dachfenster, einen Schornstein oder eine Gaube und nie durch die Wechsel darum herum. An einem Grat endet das Element am Gratsparren.

Auf beiden Seiten des Firsts liegen die Stöße an denselben Stellen, solange die Elemente damit klein genug bleiben. Ist auf einer Seite ein Fenster oder eine Gaube im Weg, bekommt jede Seite ihre eigenen Stöße. Reichen die Sparrenachsen nicht, liegt ein Stoß auch direkt neben der Öffnung: Der Sparren, an dem der Wechsel hängt, ist dann der letzte seines Elements.

**Ohne Firstholz und mit Kehlbalken** stehen die Sparren in Paaren, und keiner darf gegenüber fehlen. Dort liegen Stöße mit Sparren immer auf beiden Seiten gleich, und ein Fenster stört auch gegenüber. Mit `sparren=between` bleiben alle Sparren stehen, und die Seiten dürfen sich unterscheiden.

**Bleibt ein Element zu groß**, nennt die Meldung, welche Öffnung oder Gaube auf welcher Seite im Weg ist und was hilft: um wie viel ein Fenster zur Seite rücken müsste und wo dann ein Stoß Platz hat, oder mit welcher Breite und welchem Gewicht das Element so bleiben könnte.

![Ein Dach in acht Elementen, eines davon zum Zeigen angehoben](bilder/dachelemente.png)

<!-- frato: drawing dachelemente table 2 expect 1 "10 Elemente" given dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=30 | dachaufbau tiles -->
| Aufgabe | Eingabe |
|---|---|
| Alle Dächer in Elemente teilen | `dachelemente alle` |
| Elemente bis 2 m Breite und 250 kg | `dachelemente alle elementbreite=2000 gewicht=250` |
| Volle Breiten vom ersten Rand an, die letzten zwei teilen sich den Rest | `dachelemente alle elementbreite=2550 gewicht=2000 breiten=full` |
| Der Stoß liegt zwischen zwei Sparren | `dachelemente alle sparren=between` |
| Ein gemeinsamer Sparren am Stoß | `dachelemente alle sparren=shared` |
| Wieder für jedes Element einer | `dachelemente alle sparren=own` |
| Ein Stoß von Hand, am nächsten freien Sparren | `dachstoß 3100;1000` |
| Ein Stoß genau 6500 vom linken Ende der Seite 1 | `dachstoß seite=1 position=6500` |
| Den Stoß 1 verschieben | `dachstoß stoß=1 seite=1 position=3300` |
| Stoß 1 bekommt nur einen Sparren | `dachstoß stoß=1 sparren=shared` |
| Stoß 1 nur auf seiner Seite des Firsts | `dachstoß stoß=1 einseitig=ja` |
| Den Stoß 1 entfernen | `dachstoß stoß=1 entfernen=ja` |
| Alles wieder in einem Stück | `dachelemente alle entfernen=ja` |

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `elementbreite` | größte Breite entlang der Traufe | 2550, so breit wie ein Lkw |
| `höchstlänge` | größte Länge in der Dachneigung. Quer zu den Sparren wird nicht geteilt: Ist die Dachseite länger, sagt es eine Meldung | 12 000 |
| `gewicht` | größtes Gewicht in kg, mit Dämmung und Folien wie in der [Elementliste](kran.md) | 2000 |
| `breiten` | `even`: alle möglichst gleich breit; `full`: volle Breiten vom ersten Rand an | `even` |
| `sparren` | Sparren am Stoß: `own` für jedes Element einer, `shared` ein gemeinsamer, `between` keiner | `own` |

Mit 0 ist eine Größe beliebig. Die Breite zählt mit dem Überstand am Ortgang. Sollen alle Dächer eines Betriebs gleich geteilt werden, werden die Werte einmal in einer [Detailgruppe](detailgruppen.md) abgelegt.

**Welche Sparren am Stoß?** Mit `own` ist jedes Element für sich steif, und jede Platte und jede Latte endet auf Holz. Das kostet einen Sparren mehr je Stoß. `shared` spart ihn, aber das nächste Element hat eine offene Kante, bis es liegt. Bei `between` bleiben alle Sparren, wie sie sind. Schalung und Latten stehen dann ein halbes Feld über den letzten Sparren hinaus, ohne Auflager. Für einen einzelnen Stoß lässt sich etwas anderes wählen. Dafür auf ihn zeigen: `dachstoß 3100;1000 sparren=shared`<!-- frato: pattern -->. Mit `sparren=none` richtet er sich wieder nach dem ganzen Dach.

**Wie bei Wänden und Decken** ist jedes Element eine Baugruppe: „Dach 1 / 3“ mit Stückliste und eigenem Blatt. Das Blatt zeigt es senkrecht auf die Dachfläche und im Schnitt, und das Gesamtmaß ist das des liegenden Elements. Gezählt wird Seite für Seite, von außen gesehen von links. In der Liste „Konstruktionen“ stehen die Elemente unter ihrem Dach. Zum Verschieben eines Stoßes dort die Stelle ändern, an der das Element beginnt. Ändert sich das Dach, wird es neu geteilt. Ein Stoß von Hand bleibt, wo er ist, auch bei anderer Neigung und anderem Überstand. Liegt dort später ein Fenster, rückt er zur Seite, und eine Meldung sagt es. Liegt das Fenster gegenüber, bleibt er, wo er ist, und fehlt nur dort. Sind Hölzer eines Dachs gewählt, teilt auch `elemente`<!-- frato: pattern --> das Dach.

Gewicht, Schwerpunkt und Anschlagpunkte eines Elements zeigt ein Klick darauf in der Liste: liegend vom Lkw und geneigt für die Montage, siehe [Elemente am Kran](kran.md).

Die Reihen der Latten laufen über alle Elemente gleich durch, und jeder Sparren hat seine Konterlatte. Zwei verschnittene Dächer werden jedes für sich geteilt.

Im Reiter „Konstruktionen“ der Listen steht jedes Dach mit Neigung, Fläche und den Längen von First, Graten, Kehlen, Ortgängen und Traufen. Unter den Zeilen lassen sich Name, Neigung und Überstände ändern und das Dach löschen. `dachliste flaechen.xlsx`<!-- frato: run --> schreibt die Flächen und Längen in eine Datei, dazu Dach, Wangen und Front jeder Gaube und von jeder Schicht die Fläche und die Länge der Latten. Das Dach unter einer Gaube zählt nicht mit. Öffnungen bis 2,5 m² werden übermessen: Dachfenster und Schornsteine stehen mit ihrer Fläche dabei, gehen aber nicht ab. Größere werden abgezogen. `dachweg 2`<!-- frato: pattern --> löscht Dach 2 mit allen Hölzern.

Werden die Wände höher oder tiefer, geht das Dach mit. Verschieben sie sich, bleibt es, wenn nichts anderes angegeben ist: siehe [Länger und breiter](#länger-und-breiter). `dachdaten von_wänden=ja`<!-- frato: pattern --> übernimmt Umriss und Höhen neu. Umgekehrt folgen die Giebelwände dem Dach. Eine Innenwand folgt ihm mit `wanddaten 5 oberkante=roof`<!-- frato: pattern -->. Eine Wand, die so unter dem Dach endet, hebt es nie an. Hat eine Giebelwand eigene Höhen (`höhen`), zählt für das Dach, wie hoch sie an der Traufe endet, nicht ihre Spitze. Die Maße der Hölzer sind übliche Werte und kein statischer Nachweis. `dachweg 1`<!-- frato: run --> löscht das Dach mit allen Hölzern.

## Decken

Auch Decken entstehen in einem Schritt, liegen auf Wänden oder einem Umriss und bleiben als Ganzes änderbar: siehe [decken.md](decken.md).
