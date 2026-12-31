# Elemente am Kran

Wer eine Wand, eine Decke oder ein Dach in fertigen Elementen aus der Halle bringt, muss wissen, was jedes wiegt und wo es im Gleichgewicht hängt. Das Programm rechnet beides aus den Körpern der Teile: mit allen Schnitten, mit Platten, Latten und Fenstern. Gibt es von einem Teil keinen Körper, zählt es mit dem, was seine Oberfläche umschließt, oder mit seinem Rohling, und steht mit Namen dabei. Dazu schlägt es Anschlagpunkte vor.

> **Experimentell: eine Planungshilfe und kein Nachweis der Tragfähigkeit.** Die Punkte und Lasten vor dem Heben von einer Fachperson prüfen lassen. Ob der Ständer, die Platte, die Schraube oder die Schlaufe die Last hält, rechnet das Programm nicht. Das bleibt Sache des Anwenders.

Wie geteilt wird, steht bei den [Detailgruppen](detailgruppen.md), den [Decken](decken.md) und den [Dächern](waende.md). Eine ungeteilte Wand oder Decke zählt hier als ein Element. Ein Dach hängt nur am Kran, wenn es geteilt ist.

## Gewicht, Schwerpunkt und Vorschlag sehen

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
deckenelemente alle
```

In der Liste „Konstruktionen“ auf ein Element klicken, zum Beispiel auf „Decke 1 / 2“. In der 3D-Ansicht stehen dann die Anschlagpunkte, jeder mit seiner senkrechten Last und dem Zug in seiner Schlinge, und „S“ mit dem Gewicht am Schwerpunkt. Unter der Liste steht dasselbe in Worten, mit der Schieflage.

![Ein Deckenelement mit Schwerpunkt und vier Anschlagpunkten](bilder/kran.png)

**Gemessen wird ab „0“.** Dort beginnt das Holz, an dem das Maßband angelegt wird, nicht die gezeichnete Linie der Wand und nicht die Beplankung:

- Wand: das Ende des obersten Rähms. Ist das Rähm schräg wie im Giebel, das Ende der Schwelle.
- Decke: die erste Ecke der Hölzer. Der erste Wert geht quer zu den Balken, der zweite längs. Liegt ein Randbalken vor den Balkenköpfen, zählt seine Außenseite.
- Dachelement: die Ecke unten links, von außen gesehen, an der Oberkante der Sparren. Der erste Wert geht längs der Traufe, der zweite die Schräge hinauf.

**An einer Kehle oder einem schrägen Rand** beginnt das linke Holz oft weiter hinten als die anderen. Dann gibt es zwei Stellen mit „0“: Der erste Wert wird von der linken Kante des ersten Holzes gemessen, der zweite vom untersten oder vordersten Ende. Der Text darunter sagt es.

Auf dem Blatt steht an dieser Stelle eine „0“ mit einem Strich und einem Pfeil in die Richtung, in die gezählt wird. In der 3D-Ansicht steht dort ebenfalls „0“. Die Abstände stehen unter der Liste, auf dem Blatt und in der Elementliste, überall dieselben.

Auch das Blatt des Elements zeigt die Punkte und nennt die Annahmen: `pläne assembly`<!-- frato: pattern -->, siehe [Zeichnungen](zeichnungen.md).

- **Eine Wand** hängt an zwei Punkten auf dem Rähm, jeder über einem Ständer, der von unten bis zum Rähm durchgeht. Über einem Sturz oder einem Pfosten unter einer Pfette sitzt keiner. Das Programm sucht zwei Ständer mit passendem Abstand, deren Mitte möglichst nah am Schwerpunkt liegt.
- **Eine waagerechte Decke** hängt an vier Punkten, je zwei auf zwei durchgehenden Balken, vor und hinter dem Schwerpunkt.
- **Ein Dachelement** hängt an vier Punkten auf zwei Sparren, die keine Öffnung unterbricht. Dafür gibt es zwei Rechnungen, siehe [unten](#dachelemente-liegend-und-geneigt).
- **Holz** ist unter jedem Punkt, auch nach allen Schnitten. Geprüft wird ab 5 mm unter dem Punkt, und bis zu 5 % dürfen dort fehlen. Eine flache Ausklinkung kann also unter einem Punkt liegen. Ob das Holz trägt, prüft das Programm nicht. Ist ein Balken gekappt oder das Rähm dort tief ausgeklinkt, nimmt das Programm andere Hölzer.
- **Die Schieflage** ist der Winkel, um den das Element schräg hängt. Liegen die Schichten einer Wand auf einer Seite, neigt sie sich quer, auch wenn die Punkte längs genau stimmen.

Gerechnet ist mit **einem Haken, einer eigenen Schlinge je Punkt und gleich langen Schlingen, die an jedem Punkt im Winkel von 60° zur Waagerechten oder steiler stehen**, solange das Element waagerecht liegt. Wie lang sie sind, ist dann egal: Zu jedem Punkt stehen zwei Zahlen, die für keine Länge überschritten werden. Beide sind aufgerundet.

**Gleich lang heißt: auf 10 mm genau.** So viel darf jede Schlinge länger oder kürzer sein als die anderen, das ist eingerechnet. Nachmessen, vor allem bei Ketten und gebrauchten Schlingen. Sind sie ungleicher, gelten die Zahlen nicht. Auch nicht, wenn eine Schlinge durch den Haken läuft und zwei Punkte hält. An schmalen Elementen macht schon 1 cm viel aus: Auf 25 cm Breite kippt das Element davon um mehr als 2°.

<!-- frato: pattern -->
| Zahl | Was sie sagt |
|---|---|
| Senkrechte Last | was der Punkt höchstens trägt |
| Zug in der Schlinge | was die Schlinge höchstens halten muss. Sie steht schräg, darum ist es mehr: bei 60° das 1,155-fache der senkrechten Last |

**Schlinge, Haken und Befestigung nach dem Zug aussuchen, nicht nach der senkrechten Last.** Stehen die Schlingen flacher als 60°, ist der Zug noch größer.

**An vier Schlingen sind oft eine oder zwei schlaff**, auch wenn sie gleich lang sind. Dann tragen die anderen mehr als ein Viertel. Das ist in beiden Zahlen eingerechnet, ebenso die Schieflage. Darum ergeben die Lasten zusammen mehr als das Gewicht.

**Unter einem schrägen Rähm**, zum Beispiel im Giebel, können die Punkte verschieden hoch liegen. An gleich langen Schlingen hängt die Wand dann schief, und zwar umso mehr, je länger die Schlingen sind. Der tiefere Punkt trägt dabei mehr. Mit verschieden langen Schlingen hängt sie gerader, aber dafür gelten die Zahlen nicht. Liegen die Punkte so verschieden hoch oder so nah beieinander, dass einer allein alles tragen kann, stehen keine Zahlen da. Die Punkte dann auf eine Höhe oder weiter auseinander setzen. Sonst muss der Anwender oder der Kranführer die Kräfte selbst ausrechnen.

**Liegt der Schwerpunkt über den Anschlagpunkten** oder kaum darunter, kann das Element am Haken umschlagen oder plötzlich in eine andere Lage kippen. Das passiert zum Beispiel, wenn auf den Balken schon schwere Platten liegen. Das Programm prüft das für alle Längen und für 10 mm Unterschied. Ist es möglich, stehen keine Zahlen da, sondern ein Hinweis, und in der Liste „kann umschlagen“. **So nicht anheben.** Die Punkte höher setzen oder die schweren Schichten erst aufbringen, wenn das Element an seinem Platz liegt.

**Stehen Zahlen da und dazu „Der Schwerpunkt liegt über den Anschlagpunkten“**, hängt das Element nur ruhig, wenn es niemand anstößt: die Punkte höher setzen oder es beim Heben führen und auf die Schieflage achten, die daneben steht.

## Dachelemente: liegend und geneigt

Ein Dachelement wird zweimal gehoben: liegend vom Lkw und geneigt, wenn es aufs Dach kommt. Das Programm rechnet beides und nennt zuerst die Art, bei der eine Schlinge am meisten halten muss.

<!-- frato: pattern -->
| Art | Schlingen |
|---|---|
| Liegend | alle gleich lang, wie bei einer Decke |
| In der Dachneigung | die zwei oberen sind kürzer. Um wie viel, steht dabei, zum Beispiel „obere Schlingen 1222 mm kürzer“ |

**Dieses Maß auf 10 mm genau einhalten.** Es gilt für die kürzesten Schlingen, die noch 60° haben. Mit längeren bei demselben Unterschied hängt das Element etwas flacher als das Dach. Das ist in den Zahlen eingerechnet, und wie viel es höchstens ausmacht, steht als „Abweichung von der Neigung“ dabei. Geneigt tragen die unteren Schlingen mehr als die oberen.

An jedem Punkt steht in der 3D-Ansicht und auf dem Blatt nur der größere Zug und bei welcher Art er auftritt: „1: Zug 202 kg geneigt“, „2: Zug 179 kg liegend“. Unter der Liste und auf dem Blatt stehen beide Arten ganz. In der Elementliste kommen dafür Spalten dazu: wie das Element gehoben wird, und Last, Zug und Schieflage der anderen Art.

**Dachfenster zählen nicht im Gewicht**, weil niemand weiß, was sie wiegen. Die Liste nennt, wie viele in einem Element sind. Werden sie in der Halle eingebaut, muss ihr Gewicht dazugezählt werden: Dann sind alle Lasten größer.

**Ein loses Teil geht mit**, wenn es in der kleinsten Baugruppe liegt, die das ganze Element enthält. Auch Untergruppen zählen. Was nur außen in der Lieferung liegt oder mehreren Elementen gemeinsam ist, bleibt am Boden, ebenso Unterzug und Stützen unter einer ungeteilten Decke. Jedes Element behält seine eigenen Teile.

Liste und Ladeplan nennen lose Teile einmal, auch bei einer Auswahl oder fehlendem Gewicht. Nach den Warnungen folgen bis zu fünf Namen mit Gewicht, dann Anzahl und Gesamtgewicht der übrigen Teile. Unbekannte Gewichte sind gekennzeichnet. Eine Gaube in der gemeinsamen Elementbaugruppe geht mit dem Element darunter mit, nicht aber, wenn sie nur außen in der Lieferung liegt.

**Gauben zählen nur mit, wenn sie zugeordnet sind.** Das Programm weiß nicht, ob eine Gaube mit dem Dachelement gehoben oder erst auf dem Dach aufgestellt wird. Von selbst lässt es sie weg. Das Element, auf dem sie steht, nennt sie mit ihrem Gewicht unter dem, was fehlt: „Gaube 1 (etwa 325 kg ohne Fenster)“. Das steht überall, wo sein Gewicht steht. Wird sie mitgehoben, alle ihre Hölzer und Platten mit `aufnehmen` in die [Baugruppe](baugruppen-ansichten.md) des Elements aufnehmen. Dann zählt sie mit allem, was in ihr steckt, im Gewicht, im Schwerpunkt und in den Lasten. Wird das Dach neu geteilt, geht sie mit in die Baugruppe des Elements, auf dem sie dann steht. Ist sie einem anderen Element zugeordnet, bleibt sie dort und zählt nur dort. Dabei steht dann, über welchem sie steht: „davon Gaube 1 (etwa 325 kg ohne Fenster, steht über Dach 1 / 3)“. Gibt es dieses Element nicht mehr, sagt es das Programm, und sie muss neu zugeordnet werden. Ist nur ein Teil aufgenommen, nennt die Liste das Gewicht vom Rest. Ihr Fenster zählt nie, weil niemand sein Gewicht kennt.

## Einen Punkt versetzen

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Auf den Balken bei 1915, 1250 vom vorderen Rand. Der nächste Punkt des Elements kommt dorthin | `anschlagpunkt 1915;1250` |
| Punkt 2 kommt auf denselben Balken | `anschlagpunkt stelle=1915;3750 point=2` |
| Zurück zum Vorschlag, für das Element an dieser Stelle | `anschlagpunkt stelle=1915;1250 entfernen=ja` |

Ein Punkt sitzt immer auf einem Balken oder Sparren oder über einem Ständer, der bis zum Rähm reicht. Der Schwerpunkt muss zwischen den Punkten liegen, bei einem Dachelement liegend und geneigt, und zwei Punkte sind mindestens 200 mm auseinander, sonst lehnt das Programm ab. Neben einem Grat sind die Sparren verschieden lang. Dort können die vier Punkte versetzt liegen. Findet das Programm gar keine, steht der Grund dabei: zu wenige Sparren, alle auf einer Seite des Schwerpunkts, oder keine Stelle, die das Element hält. Ein Punkt von Hand bleibt an seiner Stelle im Haus, auch wenn sich die Wand ändert. Liegt sein Holz danach bis zu 100 mm daneben, rückt er auf das Holz. Auf einem Hilfsholz bleibt er ohne Lasten stehen und ist nicht geprüft. Steht dort zu wenig Holz oder liegt der Schwerpunkt nicht mehr zwischen den Punkten, gilt wieder der Vorschlag. Eine Meldung nennt das Element und die Stellen, an denen die Punkte waren. In der 3D-Ansicht und auf dem Blatt steht dann der Vorschlag. Wird ein Element mit Punkten von Hand um 1 kg oder 1 % schwerer oder leichter, bleiben die Punkte. Eine Meldung nennt das alte und das neue Gewicht und die größte Last, die jetzt an einem Punkt hängt.

## Die Nummer eines Elements

Jedes Element hat eine eigene Nummer. Sie ist überall dieselbe: in der Elementliste, auf seinem Blatt, auf den Plänen der Geschosse und Gruppen, im Grundriss, in der Liste „Konstruktionen“ und am Schwerpunkt in der 3D-Ansicht. Auch zwei gleiche Elemente haben verschiedene Nummern, damit sich beim Verladen jedes abhaken lässt.

Die Nummer bleibt, wenn etwas dazugezeichnet oder ein anderes Bauteil geteilt wird. Beim Teilen einer Wand behält das erste Stück die Nummer der Wand, und die anderen bekommen die nächsten freien. Eine Nummer, deren Element es nicht mehr gibt, kommt nicht wieder, denn sie steht vielleicht schon auf einem Blatt.

Soll vor dem ersten Druck alles in der Reihenfolge zählen, in der gebaut wird, neu nummerieren:

```
baugruppennummern start=1 renumber=ja
```

Kran, Liste und Ladeplan nennen dieselbe Nummer und denselben Namen wie das Blatt. Wird die Baugruppe umbenannt, steht der neue Name schon in der nächsten Antwort.

Eine einzelne Nummer lässt sich mit `baugruppendaten` an der Baugruppe des Elements ändern, siehe [Baugruppen](baugruppen-ansichten.md). Hat sie schon ein anderes Element, sagt das Programm, welches.

## Die Liste der Elemente

```
elementliste elemente.csv
elementliste elemente.xlsx
```

Dieselbe Liste steht im Reiter „Stücklisten“, wenn oben „Elementliste“ gewählt ist. Jedes Element hat eine Zeile, in der Reihenfolge, in der gebaut wird: was tiefer steht, kommt zuerst, Dächer zuletzt. Unter der Liste steht, wofür Lasten und Züge gelten. Die Spalten sind Nummer, Name, Länge, Höhe oder Breite, Dicke (alle drei mit allen Schichten, auf dem Blatt des Gerüsts stehen die Maße der Hölzer), Gewicht, Schwerpunkt, Anschlagpunkte mit senkrechter Last und Zug, und die Schieflage. Findet das Programm keine Anschlagpunkte, steht der Grund in der Spalte.

**„Gewicht gilt“** sagt, was im Gewicht fehlt oder geschätzt ist:

<!-- frato: pattern -->
| Was | Wie es zählt |
|---|---|
| Hölzer, Platten, Latten | genau, mit den Dichten der [Materialliste](materialien.md) |
| Dämmung zwischen zwei Schichten mit Teilen, auch über den Sparren | genau, wenn die Schicht ein Material aus der Materialliste hat, zum Beispiel `dämmung 100 Mineralwolle`. Sonst nennt die Liste sie |
| Folien zwischen zwei Schichten mit Teilen | wie die Platten oder Bretter daneben, wenn ihr Material in der Liste steht. Sonst nennt die Liste sie |
| Unterzüge zwischen den Deckenbalken | genau, außer wenn dort eine Reihe von Elementen endet: Dann steht der Unterzug vorher und zählt nicht. Dasselbe gilt für Unterzüge und Stützen unter der Decke |
| Was quer über einen Elementstoß geht, zum Beispiel ein Deckstreifen | nicht dabei. Es kommt drauf, wenn beide Elemente stehen |
| Schichten außen auf dem Element, etwa Putz oder Estrich | nicht dabei. Sie kommen erst auf der Baustelle dazu. Die Liste nennt sie |
| Dämmung zwischen den Ständern, Balken, Sparren oder Latten | genau, wenn die Schicht sie mit einem Material aus der Materialliste nennt: `ständer 160 C24 + Mineralwolle`, `unten="lattung 40 + Mineralwolle"`, zwischen Balken und Sparren der Wert „Zwischen“. Es zählt der Raum, den die Hölzer frei lassen. Wie viel das ist, steht dabei. Ist nichts eingetragen, steht dort, dass sie fehlt. Kommt sie erst auf der Baustelle hinein, muss sie abgezogen werden |
| Hölzer und Platten aus einem Material, das nicht in der Liste steht | gar nicht. Das Element hat dann kein Gewicht und keine Anschlagpunkte, [siehe unten](#wenn-ein-gewicht-nicht-bekannt-ist) |
| Gauben | nur wenn ihre Teile in der Baugruppe des Elements sind. Sonst nennt die Liste sie mit ihrem Gewicht |
| Fenster und Türen | geschätzt: Holz nach Maß, Glas mit 30 kg/m². Griffe zählen nicht, ein Rollladenkasten nur, wenn sein Material bekannt ist. Die Liste sagt, wie viele es sind und was sie wiegen. Kommen sie erst auf der Baustelle in die Wand, zählen sie nicht: `elemente fenster=site` |
| Schrauben, Klammern und Beschläge | nicht dabei. Das steht immer beim Gewicht |

**„Üblicher Lkw“** ist leer, wenn das Element auf einen gewöhnlichen Auflieger passt: 13,60 m lang, liegend 2,55 m breit, stehend 2,80 m hoch. Bei Decken und Dächern liegt die längere Seite längs auf dem Auflieger, auch wenn sie quer zu den Balken oder Sparren läuft. Bei 1,20 m Ladehöhe sind das die erlaubten 4,00 m. Sonst steht dort, was zu groß ist.

**Nach demselben Gewicht wird geteilt.** Mit `gewicht=1500` legt das Programm die Stöße so, dass kein Element in der Liste mehr als 1500 kg wiegt, auch mit Dämmung, Folien und Fenstern und mit den eigenen Dichten. Ist eine Dichte nicht bekannt, teilt es dort mit 420 kg/m³ und sagt das. Gelingt das nicht, etwa weil für einen weiteren Stoß kein Platz ist, nennt eine Meldung das Gewicht, und in der Liste steht „mehr als die erlaubten 1500 kg“. In der Liste „Konstruktionen“ steht neben dem Namen das Gewicht vor den Schnitten. Es ist gleich oder etwas größer. Wird nur eine Dichte in der Materialliste geändert, bleiben die Stöße, wo sie sind, bis die Konstruktion geändert oder neu geteilt wird.

## Auf den Lkw laden

`verladen` schlägt vor, welches Element auf welchen Lkw kommt. **Was zuerst aufgestellt wird, kommt zuerst herunter**: Geschoss für Geschoss erst die Außenwände, dann die Innenwände, dann die Decke darüber, zuletzt das Dach, und darin nach der Nummer.

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
deckenelemente alle
verladen
```

Eine Meldung nennt die Zahl der Ladungen und alles, was nicht passt. Für eine andere Reihenfolge beim Aufstellen angeben, was zuerst kommt. Der Rest folgt wie üblich:

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Erst Element 3, dann 1 und 2 | `verladen order=3 1-2` |
| Nur die Elemente 1 bis 3 | `verladen 1-3` |
| Mit dem kurzen Lkw als üblichem | `verladen vehicle=kurzer` |
| Gestell 600 breit, Hölzer zwischen den Lagen 100 hoch | `verladen frame=600 battens=100` |
| Schon ab 500 kg Unterschied zwischen links und rechts melden | `verladen difference=500` |

**So wird geladen.** Das Programm geht die Elemente der Reihe nach durch und legt jedes auf die offene Ladung, solange alles passt. Sonst beginnt eine neue. Es sucht nicht nach der besten Lösung, dafür lässt sich jeder Schritt nachvollziehen.

- **Wände stehen** links und rechts an einem Gestell in der Mitte der Ladefläche. Jede kommt auf die leichtere Seite, wenn sie dort passt, sonst auf die andere. Gefüllt wird von außen nach innen: Die erste steht außen und ist zuerst frei.
- **Decken und Dachelemente liegen** aufeinander, mit Hölzern dazwischen. Was zuerst aufgestellt wird, liegt oben. Nur wenn ein großes Element so auf einem viel kleineren läge, kommen die größeren nach unten. Dann liegt ein kleines Stück manchmal auf einem, das früher gebraucht wird. Eine Meldung nennt es.
- **Was auf keinen Lkw passt**, bekommt eine eigene Ladung mit dem Wort „Sondertransport“ und dem Maß, das zu groß ist. Eine Meldung sagt, wenn dieser Lkw zugleich mit einem anderen da sein muss.

Gerechnet wird mit 2,55 m Breite und 4,00 m Höhe samt Ladefläche. Was liegt, darf auf jeder Seite 50 mm über die Ladefläche hinausstehen, was steht, gar nicht. Mitgeliefert sind zwei angenommene Lkw: ein Auflieger mit 13600 x 2480 mm, 1200 mm Ladehöhe und 24000 kg Nutzlast, und ein kurzer mit 7000 mm und 10000 kg. **Die Lkw der eigenen Spedition eintragen**, in den Einstellungen unter „Lkw für den Verladeplan“ oder mit `lkwarten Auflieger 13600x2480x1150 25000; Hänger 8000x2450x900 9000`, den üblichen zuerst. `lkwarten` ohne Angabe nimmt wieder die mitgelieferten.

> **Der Plan ist eine Planungshilfe und kein Nachweis der Ladungssicherung.** Vor dem Laden prüfen lassen. Er rechnet nur mit den üblichen Grenzen. Achslasten, Genehmigungen und Verzurren sind Sache der Spedition.

### Den Plan ändern

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Element 3 auf die rechte Seite, dort als erstes herunter | `umladen 3 seite=rechts lage=1` |
| Element 4 auf eine neue Ladung am Ende | `umladen 4 load=3` |
| Ladung 3 aus dem Plan nehmen | `ladunglöschen 3` |
| Neu vorschlagen lassen | `verladen` |

Das Programm setzt das Element an die angegebene Stelle, auch wenn es dann nicht passt, und meldet, was zu groß oder zu schwer ist und was früher aufgestellt wird als etwas auf einer Ladung davor. Der Plan steht in der Zeichnung, und Rückgängig nimmt jeden Schritt zurück.

**Ändert sich danach das Haus, bleibt jedes Element auf seiner Ladung.** Die Liste, die Blätter und jeder Befehl des Plans sagen, welche Elemente jetzt größer oder schwerer sind, eine andere Nummer haben, fehlen oder dazugekommen sind, und was nicht mehr passt. `verladen keep=ja`<!-- frato: run --> übernimmt die neuen Maße und Gewichte und lädt nichts um; andere Angaben gehen dabei nicht. `verladen` ohne Zusatz plant alles neu.

### Liste und Blätter

```
verladeliste ladungen.csv
verladeliste ladungen.xlsx
ladeblätter ladungen.pdf
```

Die Liste hat eine Zeile je Element, mit Seite, Stelle, Maßen und Gewicht. Unter jeder Ladung stehen die Summe, der Schwerpunkt ab der Stirnwand, um wie viel eine Seite schwerer ist, und die Bemerkungen. Was in den Gewichten fehlt oder geschätzt ist, steht dabei. Die Blätter zeigen jede Ladung von der Seite, von hinten und von oben, mit den Nummern der Elemente. **Links und rechts gelten in Fahrtrichtung.**

Im Reiter „Stücklisten“ oben „Verladeliste“ wählen. Bei dieser und bei der Elementliste stehen Knöpfe für den Plan und die Blätter.

## Wenn ein Gewicht nicht bekannt ist

Hier sind die Ständer aus einem Holz, das nicht in der [Materialliste](materialien.md) steht. Das Element hat darum kein Gewicht, keinen Schwerpunkt und keine Anschlagpunkte. Wo sonst das Gewicht steht, nennt das Programm eines der Teile, das Material und die Zeile, die hilft. Wird sie mit einer Zahl dahinter abgetippt, rechnet der Kran:

<!-- frato: new -->
```
wand 0;0 4000;0 layers="ständer 160 Eibe; platte 15"
materialzeile Eibe density=640
anschlagpunkt 1250;0
```

Von Hand gesetzte Punkte bleiben auch ohne Gewicht in der Zeichnung, nur ohne Lasten. Auf dem Blatt des Elements steht dann, dass sie nicht geprüft sind.

`verladen` stellt ein solches Element auf keinen Lkw und nennt es. Mit `umladen` lässt es sich von Hand daraufstellen. Der Lkw zeigt dann „Mindestens … kg“, und ob die Nutzlast reicht, lässt sich nicht prüfen. Dämmung und Schichten ohne eigene Teile, deren Dichte fehlt, sperren nichts: Sie zählen nicht mit, und die Liste nennt sie.

Eine Decke, die nicht waagerecht liegt, und Wände an ihr plant `verladen` noch nicht ein. Alles andere kommt auf die Lkw, und die Meldung, die Liste und die Ladeblätter nennen, was fehlt. Bei einem Plan nur für bestimmte Nummern sagt es nur die Meldung beim Planen, später nichts mehr.
