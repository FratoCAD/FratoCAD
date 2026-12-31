# Ein Carport

Ein Carport oder ein Terrassendach entsteht mit einem Befehl und bleibt danach änderbar. Wie ein größerer Carport aus einzelnen Hölzern entsteht und daraus Stückliste, Zuschnittplan, Zeichnungen und BTLx werden, steht im [zweiten Teil](#aus-einzelnen-hölzern).

**Alle Querschnitte und Abstände sind übliche Werte. Ob sie im Einzelfall halten, sagt ein Statiker, nicht das Programm.** Dasselbe gilt für die Verankerung im Boden und am Haus.

## Mit einem Befehl

Knopf „carport“, dann zwei Ecken. Oder eine Zeile tippen:

```
carport 0;0 6000;5000
```

Die Ecken sind die Außenkanten der Pfosten, die erste liegt vorn, an der niedrigen Seite. Es entstehen 30 Hölzer in der Gruppe „Carport 1“: sechs Pfosten 140 × 140, zwei Pfetten 140 × 240, zwölf Kopfbänder und zehn Sparren 80 × 200, mit Zapfen, Kerven und lotrechten Enden. Unter der vorderen Pfette sind 2250 frei, das Dach steigt mit 5° nach hinten.

Danach wird nur noch genannt, was anders werden soll. Die Hölzer folgen, jedes Mal in einem Schritt:

```
carportdaten höhe=2400 dachneigung=8
carportdaten länge=7500 posts=4
carportdaten fixing=bolt
```

## Terrassendach und Vordach

Am Haus steht nur eine Pfostenreihe. Auf der anderen Seite liegt ein Streichbalken flach an der Wand. `terrassendach` oder `vordach` tippen und die Wand anklicken:

<!-- frato: new given wand 0;0 6000;0 -->
```
terrassendach wand=1 tiefe=3000 at_house=2900
```

`at_house` ist die Oberkante der Sparren am Haus. Die Neigung folgt daraus. Auch `pitch` lässt sich angeben, dann folgt die Höhe. Ohne `length` wird der Streichbalken so lang wie die Wand. Ohne gezeichnete Wand zwei Punkte angeben, von links nach rechts mit Blick auf das Haus: `terrassendach start=0;0 bis=5000;0`<!-- frato: pattern -->.

Die Befestigung des Streichbalkens am Haus muss von Hand gesetzt werden. Wird die Wand später versetzt, bleibt das Terrassendach stehen. Eine Meldung sagt dann, dass es nicht mehr an der Wand liegt.

Stehen Pfosten auf einer Decke, zum Beispiel auf einer Dachterrasse, geht das Carport oder Terrassendach mit, wenn die Decke höher oder tiefer kommt.

## Alle Werte

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `length`, `depth` | Länge und Tiefe über die Außenkanten der Pfosten, am Haus die Tiefe bis zur Wand | 6000, 5000, am Haus 3500 |
| `angle` | Richtung der Pfetten | 0 |
| `height` | lichte Höhe unter der vorderen Pfette | 2250 |
| `top` | statt `height`: Oberkante der vorderen Pfette | |
| `pitch` | Dachneigung, 1 bis 45 | 5 |
| `at_house` | statt `pitch`, nur am Haus: Oberkante der Sparren an der Wand | |
| `posts` | Pfosten je Reihe | nach `post_spacing` |
| `post_spacing` | größter Abstand der Pfosten | 3500 |
| `pfostenbreite`, `pfostentiefe` | Pfosten, längs und quer zur Pfette | 140, 140 |
| `gap` | Luft unter den Pfosten, zum Beispiel für einen Pfostenträger | 0 |
| `pfettenbreite`, `pfettenhöhe` | Pfetten | 140, 240 |
| `overhang` | Pfette über den Eckpfosten hinaus | 650 |
| `ledger_width`, `ledger_height` | Streichbalken, Dicke und Höhe | 80, 200 |
| `sparrenbreite`, `sparrenhöhe` | Sparren | 80, 200 |
| `spacing` | größter Abstand der Sparren, sie werden gleichmäßig verteilt | 800 |
| `overhang_front`, `overhang_back` | Sparren über die Pfette hinaus | 400, 400 |
| `edge` | vom Pfettenende bis zum ersten Sparren | 40 |
| `birdsmouth` | Tiefe der Kerven | 20 |
| `leg` | Schenkel der Kopfbänder, `0` lässt sie weg | 600 |
| `kopfbandbreite`, `kopfbandhöhe` | Kopfbänder | 100, 100 |
| `tenon`, `zapfendicke` | Zapfen, Länge und Dicke. Ohne Angabe sind die Zapfen der Kopfbänder 55 tief, bei `längs` auch 80 lang. Eine angegebene Länge gilt für Pfosten und Kopfbänder. `zapfenlänge=0` lässt sie weg | 80, 40 |
| `zapfenrichtung` | Zapfen der Kopfbänder: `abgestirnt` mit überall gleich tiefem Zapfenloch, `längs` oder `rechtwinklig` ([Zapfen](verbindungen.md#zapfen)). Carports aus älteren Zeichnungen behalten `längs` | `abgestirnt` |
| `fixing`, `diameter` | `bolt` Bolzen oder `screw` Holzschrauben an jeder Kreuzung, `none` nur Kerven | `none` |
| `material` | Material | C24 |

Die Vorgaben für neue Carports lassen sich in den Einstellungen (Strg+,) auf der Seite „Carport“ ändern, oder mit `carportüblich leg=700`.

**Was das Programm sagt.** Hat ein Kopfband neben einem Pfosten keinen Platz, bleibt es weg, und die Meldung nennt den Platz, den es gibt. Über den Eckpfosten hinaus braucht die Pfette so viel wie den Schenkel, bei Zapfen mit `längs` etwas mehr, sonst käme der Zapfen am Ende heraus. Ist eine Pfette länger als das längste Holz im Lager, bleibt sie in einem Stück, und eine Meldung sagt es.

**Listen und Pläne** gibt es wie bei jedem anderen Holz: `nummern`, `liste`, `einzelteil`, `btlx`. `übersicht carport.pdf`<!-- frato: run --> zeichnet Draufsicht und Ansichten mit Maßen, `pläne group plaene.pdf`<!-- frato: run --> einen Plan je Carport und `bauantrag antrag.pdf`<!-- frato: run --> Ansichten, Schnitte und Grundriss. In der IFC-Datei ist er ein Dach mit seinem Namen.

**Von Hand Geändertes bleibt,** solange es das Holz noch gibt, wie bei den [Wänden](waende.md). Schieben und Drehen nimmt den ganzen Carport mit. Gibt es mehrere, steht bei `carportdaten` zuerst die Nummer, oder eines der Hölzer ist gewählt. `carportweg 1`<!-- frato: run --> löscht ihn mit allen Hölzern.

**Was fehlt:** ein Satteldach auf Pfosten, Schalung und Lattung. Dafür gibt es `dach`, siehe [waende.md](waende.md#dächer) unter „Dach ohne Wände“.

## Aus einzelnen Hölzern

Hier entsteht ein Carport Holz für Holz, von der leeren Zeichnung bis zu Stückliste, Zuschnittplan, Eisenteilliste, Zeichnungen und BTLx. Dabei kommen die Befehle vor, mit denen auch alles andere gebaut wird. Das Modell braucht 14 Zeilen.

![Der fertige Carport: sechs Pfosten, zwei Pfetten, acht Kopfbänder, zwölf Sparren](bilder/carport.png)

Er ist 7200 lang und steht auf zwei Reihen von drei Pfosten. Die Pfosten einer Reihe stehen 3000 auseinander, die Reihen 5500. Das Dach steigt mit 5°. Die Querschnitte sind übliche Werte.

Mit einer neuen Zeichnung beginnen (`neu` oder Strg+N). Die Zeilen nacheinander in die Befehlszeile tippen und jede mit Enter abschließen.

## Pfetten

<!-- frato: new -->
```
balken -600;-70;2250 x7200 140x240 name=Pfette material=C24
kopieren #1 @0;5500;5°
```

Die erste Zeile legt die vordere Pfette an, 140 × 240, Unterkante 2250. Die zweite setzt die hintere daneben. `@0;5500;5°` heißt: 5500 weiter in Y-Richtung und dabei mit 5° ansteigend. Die hintere Pfette liegt damit 481,2 höher, ganz ohne Rechnen.

## Pfosten

```
balken -70;-70;0 z2250 140x140 name=Pfosten material=C24
verteilen #3 0;0;0 6000;0;0 2 letzte=ja
kopieren #3-5 @0;5500;5°
länge #6-8 anfang bis=0;0;0
```

Der erste Pfosten bekommt die Nummer 3. „verteilen“ teilt 6000 in zwei Felder und setzt Nr. 4 und 5. Die drei gehen mit derselben Strecke wie die Pfette nach hinten und passen dort oben genau. Unten hängen sie 481,2 über dem Boden. Die letzte Zeile verlängert jeden an seinem Anfang bis auf die Höhe des Punkts `0;0;0`.

## Kopfbänder und Zapfen

```
kopfband #1-8 600
zapfen hölzer=#1-8
```

„kopfband“ findet die Ecken zwischen Pfosten und Pfetten selbst und setzt acht Kopfbänder 100 × 100 mit 600 Schenkel, mit Zapfen an beiden Enden. An den vier äußeren Ecken geht die Pfette nur 530 mm über den Pfosten hinaus. Dort bleibt es frei, und die Meldung sagt es. An den mittleren Pfosten kommen zwei Kopfbänder an. Ihre Zapfen sind 55 tief, dazwischen bleiben im Pfosten 30 mm Holz.

Die zweite Zeile zapft die sechs Pfosten in die Pfetten. Mit `hölzer=` sucht das Programm die Paare selbst: alles, was sich berührt.

## Sparren

```
balken -480;-500;2432 @0;6500;5° 80x200 name=Sparren material=C24
kerve hölzer=#1,#2,#17
schnitt #17 anfang 5
schnitt #17 ende 5
verteilen #17 0;0;0 7040;0;0 11 letzte=ja
```

Zuerst wird ein Sparren fertig gezeichnet und dann verteilt. Die Höhe 2432 kommt so zustande: Die Pfette ist oben bei 2490. An ihrer Außenkante soll der Sparren 20 mm eingelassen sein, dort liegt seine Unterkante also bei 2470. Bis zum Sparrenfuß sind es noch 430, und 430 × tan 5° sind 38 mm: 2470 − 38 = 2432.

„kerve“ schneidet beide Kerven, vorn 20,3 mm tief. Die zwei Stirnschnitte mit 5° stellen die Enden lotrecht. „verteilen“ teilt 7040 in elf Felder zu 640. Die elf neuen Sparren haben dieselben Schnitte und Kerven.

## Bolzen

```
verschrauben #1,#2,#17-28 bolzen 12 kopfsenkung=2
```

An jeder der 24 Kreuzungen von Sparren und Pfette sitzt danach ein Bolzen M12 × 460 mit Mutter und zwei Scheiben. Der Sparren ist oben 5° schräg. In der 2 mm tiefen Senkung liegt die Scheibe trotzdem flach.

Zum Schluss das Modell prüfen:

```
kollision
```

Die Antwort heißt „Nichts gefunden.“.

## Listen, Plan und BTLx

```
nummern produktion
liste production teile.csv
zuschnitt lagerlängen="4000 6600 7500 8000" datei=zuschnitt.csv
eisen eisen.csv
einzelteil einzelteile.pdf papier=a3
übersicht plan.pdf papier=a3
btlx carport.btlx
speichern carport.frato
```

Ohne Pfad landen die Dateien neben der Zeichnung. Ist noch nicht gespeichert, liegen sie im Ordner „Dokumente“. In der Stückliste stehen sieben Positionen:

| Nr. | Anzahl | Name | Querschnitt | Länge |
|---|---|---|---|---|
| 1 | 12 | Sparren | 80 × 200 | 6524,9 |
| 2 | 8 | Kopfband | 100 × 100 | 896,4 |
| 3 | 2 | Pfosten | 140 × 140 | 2330 |
| 4 | 1 | Pfosten | 140 × 140 | 2330 |
| 5 | 2 | Pfosten | 140 × 140 | 2811,2 |
| 6 | 1 | Pfosten | 140 × 140 | 2811,2 |
| 7 | 2 | Pfette | 140 × 240 | 7200 |

Zur Probe: Ein vorderer Pfosten ist 2250 + 80 Zapfen = 2330 lang, ein hinterer 2250 + 481,2 + 80 = 2811,2. Die mittleren Pfosten haben eigene Nummern, weil sie zwei Zapfenlöcher haben. Zusammen sind es 2,08 m³ und 874 kg.

Der Zuschnittplan kommt mit 17 Stangen aus, bei 2,0 % Verschnitt: 12 × 6600 für die Sparren, 2 × 7500 für die Pfetten, 2 × 8000 für die Pfosten und 1 × 7500 für die Kopfbänder. Bei `stock` die Längen eintragen, die der Händler hat.

Die Eisenteilliste nennt 24 Bolzen M12 × 460, 24 Muttern M12 und 48 Scheiben 44 × 4. Die Einzelteile füllen sieben Blätter, der Plan eines.

## Länger machen

Soll der Carport 300 länger werden, rückt alles ab X = 4500 weiter. Pfetten werden länger, Pfosten, Kopfbänder und Bolzen gehen mit:

```
strecken strecke=300;0;0 corner=4500;0;0 opposite=30000;0;0
```

Zwischen zwei Sparren sind es danach 940 statt 640. Die Meldung sagt es und nennt die Zeile, die einen dreizehnten dazwischen setzt, mit Kerven und Bolzen:

```
verteilen #24 0;0;0 940;0;0 2
```

## Mit dem Befehl „dach“

Soll das Dach zwei Seiten, Schalung oder Lattung haben, Pfetten und Sparren vom Befehl `dach` machen lassen. Die Neigung lässt sich auch dort später noch ändern. Eine Zeile ersetzt dann Pfetten und Sparren, Pfosten und Kopfbänder kommen wie oben darunter. Wie das geht, steht in [waende.md](waende.md#dächer) unter „Dach ohne Wände“.
