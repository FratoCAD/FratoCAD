# Detailgruppen

Jeder Betrieb baut seine Wände an Ecken, Anschlüssen, Fenstern und Türen auf eine eigene Art. In FratoCAD wird das einmal als **Detailgruppe** hinterlegt. Danach genügt es, die Gruppe zu nennen, mit der gebaut wird. Eine Gruppe enthält:

- den Aufbau der Außenwände und den der Innenwände,
- das Raster und die übrigen Regeln des Ständerwerks,
- ein Detail für jede Stelle: Wandende, Ecke, Innenecke, T-Stoß, Fenster, Tür, Elementstoß, Wandfuß und Wandkopf,
- auf Wunsch auch die Teilung der [Dächer in Elemente](waende.md),
- auf Wunsch auch den [Einbau der Fenster und Haustüren](fenster.md).

Alles steht im Reiter „Detailgruppen“ unter dem Modell: links die Gruppen, daneben von der gewählten Gruppe ein kleines Bild jedes Details. Ein Klick auf ein Bild zeigt seine Werte, und dort lassen sie sich ändern.

![Der Reiter „Detailgruppen“ mit den Bildern der Details](bilder/detailgruppen.png)

**Die Maße prüfen.** Die mitgelieferten Gruppen haben übliche Querschnitte. Sie sind kein statischer Nachweis. Stürze, Ständer und Raster wie sonst auch für das Bauvorhaben prüfen lassen.

## Mit einer Gruppe bauen

Eine Gruppe wählen, dann zeichnen. Mehr ist nicht nötig: vier Außenwände, eine Innenwand, ein Fenster und eine Tür.

<!-- frato: expect 6 "Aufbau der Innenwände" -->
```
detailgruppe "Holzrahmen 160"
wand 0;0;0 8000;0;0
wand 8000;0;0 8000;6000;0
wand 8000;6000;0 0;6000;0
wand 0;6000;0 0;0;0
wand 5000;0;0 5000;6000;0
fenster 1 1500
tür 3 4500
```

Endet eine Wand vom Raum her an einer anderen, baut das Programm sie als Innenwand der Gruppe und sagt das beim ersten Mal. Soll es anders sein, beim Zeichnen `aufbau=außenwand` oder `aufbau=innenwand` angeben.

Mitgeliefert sind drei Gruppen:

| Gruppe | Aufbau | Besonderheiten |
|---|---|---|
| Holzrahmen 160 | OSB 15, Ständer 160, Gipsfaserplatte 15, Konterlattung 40; Innenwände wie Innenwand 120 | Ecke mit flach liegendem Ständer als Nagelbasis, zwei Ständer hinter jedem T-Stoß, Sturz 2 × 60/160 hochkant |
| Holzrahmen 200 | OSB 18, Ständer 200, Holzfaserplatte 35, Konterlattung 40; Innenwände wie Innenwand 120 | spart Holz: Riegel statt Ständern hinter dem T-Stoß, Sturz 2 × 60/200, die Schwelle läuft unter Türen durch |
| Innenwand 120 | Gipsfaserplatte 12,5, Ständer 120, Gipsfaserplatte 12,5 | ein Rähm, flacher Sturz 60/120 |

Mit `ohne` statt eines Namens bekommen neue Wände wieder die üblichen Regeln.

## Wänden eine andere Gruppe geben

Die Wände wählen und dann im Reiter „Detailgruppen“ den Knopf „Ausgewählte Wände damit bauen“. Oder es für eine Wand tippen, oder für alle:

```
wanddaten 1 detailgruppe="Holzrahmen 200"
wanddaten alle detailgruppe="Holzrahmen 200"
```

Aufbau, Ecken, T-Stöße und Öffnungen folgen. Die Hölzer behalten ihre Nummern, und Änderungen von Hand bleiben. Schichten, die eine Wand von Hand bekommen hat, bleiben ebenfalls, und eine Meldung sagt, wie sie sich austauschen lassen.

## Ein Detail ändern

Am einfachsten auf sein Bild klicken und die Werte darunter ändern. Dasselbe macht der Befehl „detailregel“ mit dem Namen der Gruppe und der Stelle:

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| An Ecken läuft die längere Wand durch | `detailregel "Holzrahmen 200" Ecke runs=longer` |
| Zwei Ständer hinter jedem T-Stoß, die 30 überstehen | `detailregel "Holzrahmen 200" T-Stoß nagelbasis=pair reach=30` |
| Zwei Sturzständer auf jeder Seite eines Fensters | `detailregel "Holzrahmen 200" Fenster jacks=2` |
| Drei Hölzer als Rähm | `detailregel "Holzrahmen 200" Wandkopf pieces=3` |

Die Werte je Stelle:

| Stelle | Werte |
|---|---|
| Wandende | `ständer` Ständer am Ende, `gap` Abstand dazwischen |
| Ecke | `runs`, welche Wand durchläuft: `first` die zuerst gezeichnete, `longer`, `shorter`; `ständer` und `gap` wie am Wandende; `nagelbasis`, die Nagelbasis für die innere Beplankung: `upright` Ständer wie die anderen, `flat` Ständer flach, `none`; `reach`, wie weit sie in den Raum übersteht: 30, damit die Platte etwas zum Nageln hat |
| T-Stoß, Innenecke | `nagelbasis`, was hinter der anstoßenden Wand steht: `pair` zwei Ständer, `flat` ein flacher, `noggings` Riegel im Abstand `every`, `none`; `reach`, wie weit sie auf beiden Seiten übersteht: 30 |
| Fenster, Tür | `kings` Öffnungsständer und `jacks` Sturzständer je Seite; `sturz` (`on_edge` hochkant, `flat`), `sturzbreite`, `sturzhöhe`, `sturzhölzer` für den Sturz; `brüstungsdicke` für den Brüstungsriegel; `kurzständer` für die kurzen Ständer; bei Türen `plate_through`: die Schwelle bleibt, bis die Wand steht |
| Elementstoß | `longest`, `gewicht`, wie lang und wie schwer ein Element höchstens ist; `ständer` und `gap` wie am Wandende; `plattenüberstand`, wie weit die äußeren Platten über den Stoß reichen; `plattenüberstand_innen`, wie weit die inneren; `rähmversatz`, wie weit das obere Rähm |
| Dachstoß | `elementbreite`, `longest`, `gewicht`, `breiten` und `sparren` wie bei den [Dächern in Elementen](waende.md) |
| Wandfuß, Wandkopf | `pieces` Anzahl, `dicke` Dicke, `material` |

**Wände ändern sich nicht von selbst.** Jede Wand merkt sich, womit sie gebaut ist, auch wenn die Gruppe geändert oder gelöscht wird. Im Reiter „Detailgruppen“ steht, wie viele Wände noch einen älteren Stand haben, und ein Knopf bringt sie auf den neuen. Auch die Liste der Konstruktionen zeigt den Stand jeder Wand. Zum Tippen:

```
wanddaten alle detailgruppe="Holzrahmen 200"
```

Wird das Ständerwerk einer einzelnen Wand mit `ständerwerk` geändert, bleibt das bei dieser Wand, und die Liste schreibt „geändert“ dazu.

## Ein anderes Detail an einer Stelle

Für eine Stelle kann es mehrere Details geben. Das erste ist das übliche. Ein weiteres braucht einen Namen. Dann lässt es sich für ein einzelnes Fenster oder ein Wandende wählen, in den Feldern der Liste oder so:

```
detailregel "Holzrahmen 200" Fenster detail=Breit kings=2 jacks=2
öffnung öffnung=1 detail=Breit
```

Mit `detail=ohne` gilt wieder das übliche. `usual=ja` macht ein Detail zum üblichen, `entfernen=ja` entfernt es.

## Ein Detail selbst zeichnen

Reichen die Werte nicht, lässt sich das Detail zeichnen. Das geht für Ecken, Fenster, Türen und Elementstöße. Das Programm stellt ein kurzes Wandstück als Muster auf, gebaut wie bisher, neben allem anderen oder dort, wo `ort=0;-3000` es hinsetzt. Dort lassen sich Hölzer und Platten verschieben, löschen und zeichnen wie überall sonst, hier zum Beispiel einen Pfosten in der Mitte des Fensters:

<!-- frato: new -->
<!-- frato: expect 3 "„Zweiflügelig“ hat 8 Teile" -->
```
detailmuster "Holzrahmen 160" Fenster
balken 1450;-175;900 z1200 100x160 name=Pfosten
detailzeichnen "Holzrahmen 160" detail=Zweiflügelig
```

Ab jetzt baut die Gruppe Fenster so, auch höhere und breitere. Der Pfosten macht aus der Öffnung zwei Felder, und `fenster` setzt in jedes ein eigenes Fenster:

<!-- frato: expect 2 "durch „Pfosten“ in 2 Felder geteilt" -->
```
wand 0;4000 9000;4000 detailgruppe="Holzrahmen 160"
fenster 2 3000 2400 1300
```

Damit das in jede Öffnung passt, findet das Programm heraus, woran jedes Teil hängt: Der Pfosten bleibt in der Mitte der Öffnung und streckt sich von der Brüstung bis zum Sturz. Das steht zu jedem Teil in den Meldungen und im Reiter „Detailgruppen“ unter dem Bild des Details. Hat das Programm falsch geraten, lässt sich das dort umstellen, oder so:

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Teil 8 hält Abstand von der linken Kante | `teilregel "Holzrahmen 160" Fenster 8 richtung=near` |
| Teil 8 wiederholt sich alle 400 bis zur rechten Kante | `teilregel "Holzrahmen 160" Fenster 8 wiederholt=along alle=400` |
| Teil 8 kommt weg | `teilregel "Holzrahmen 160" Fenster 8 entfernen=ja` |

Links und rechts gelten vom Raum aus gesehen. An einem Elementstoß gehört jedes Teil zu dem Element, auf dessen Seite es liegt. Was quer über den Stoß geht, zum Beispiel ein Deckstreifen, gehört zu keinem: Das kommt drauf, wenn beide stehen. Schräge und runde Hölzer, Verbindungen und Schnitte kommen noch nicht mit, das sagt eine Meldung.

Das Muster ist ab jetzt selbst mit dem Detail gebaut und zeigt jede Änderung an der Gruppe sofort. Das Muster stehen lassen, solange daran gearbeitet wird: dort etwas ändern und `detailzeichnen` noch einmal eingeben. Was nicht angefasst wurde, behält seine Nummer und seine Einstellungen. Wird das Muster nicht mehr gebraucht, kann es gelöscht werden, das Detail bleibt in der Gruppe. Steht im Muster ein eingebautes [Fenster](fenster.md), dann merkt sich das Detail auch, wie es eingebaut ist.

## Elemente und ihre Stöße

Wände mit einer Detailgruppe teilt das Programm von selbst in Elemente, sobald sie länger als 12 m oder schwerer als 2000 kg sind. Fehlt der Platz für einen Stoß, bleibt ein Element größer, und eine Meldung nennt es. Die Stöße liegen auf Ständerachsen, nie in einem Fenster, einer Ecke oder hinter einer anstoßenden Wand. Jedes Element ist eine Baugruppe: Es heißt nach seiner Wand, zum Beispiel „Wand 1 / 2“, und hat eine Stückliste, ein Gewicht und ein eigenes Blatt.

<!-- frato: new -->
<!-- frato: expect 2 "2 Elementen" -->
```
detailgruppe "Holzrahmen 160"
wand 0;0;0 14000;0;0
```

12 m gehen ohne Genehmigung auf die Straße, 2000 kg hebt ein kleiner Kran nahe am Mast. Beides nach dem eigenen Lkw und Kran einstellen, für eine Wand oder in der Gruppe für alle:

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Wand 1 in Elemente bis 5 m | `elemente wand=1 höchstlänge=5000` |
| Elemente bis 800 kg, für alle Wände ohne massiven Kern, wenn nichts gewählt ist | `elemente gewicht=800` |
| Neue Wände der Gruppe: höchstens 8 m und 1500 kg je Element | `detailregel "Holzrahmen 160" Elementstoß longest=8000 gewicht=1500` |
| Ein Stoß von Hand, auf der nächsten freien Ständerachse | `elementstoß 6000;0;0` |
| Ein Stoß genau bei 9000 vom Wandanfang | `elementstoß 1 9000` |
| Den Stoß 1 verschieben | `elementstoß wand=1 stoß=1 position=5000` |
| Den Stoß 1 entfernen | `elementstoß wand=1 stoß=1 entfernen=ja` |
| Stöße versetzt statt in einer Linie | `elemente wand=1 detail="Elementstoß versetzt"` |
| Die inneren Platten 27 über den Stoß, auf den Ständer des nächsten Elements | `elemente wand=1 plattenüberstand_innen=27` |
| Fenster erst auf der Baustelle einbauen; dann zählen sie nicht im Gewicht | `elemente wand=1 fenster=site` |
| Wand 1 wieder in einem Stück | `elemente wand=1 entfernen=ja` |

`elemente` geht auch bei Wänden ohne Gruppe. In der Liste „Konstruktionen“ stehen die Elemente unter ihrer Wand, mit Länge und Gewicht. Dort wird ein Stoß verschoben, indem die Stelle geändert wird, an der das Element beginnt.

**Überstehende Platten am Stoß.** Mit `plattenüberstand_innen` steht die innere Platte des einen Elements über und die des nächsten bleibt um dasselbe Maß zurück. Über steht das Element, das in Zeichenrichtung vor dem Stoß liegt. Steht die Wand, wird die Platte dort am Ständer des nächsten Elements befestigt, siehe [Platten befestigen](waende.md). Alle inneren Schichten gehen mit, auch eine Installationsebene. Liegt hinter der Plattenkante kein Ständer mit 10 auf beiden Seiten, sagt es eine Meldung. „Elementstoß versetzt“ hat innen 27 und außen 0. Das ist, was ein Zimmerer macht, und kein Nachweis.

Decken werden genauso geteilt, siehe „Decken in Elementen“ bei den [Decken](decken.md).

## Elemente verschrauben

Auf der Baustelle werden die Elemente miteinander verschraubt. Im Programm einmal angeben, wie. Dann setzt es die Schrauben an jeder Stelle, bohrt vor und zählt sie. Hier ein Elementstoß in einer Wand von 2,70 m Höhe:

<!-- frato: new -->
<!-- frato: expect 4 "6 Schrauben 8 x 110, Abstand bis 444" -->
```
detailgruppe "Holzrahmen 160"
wand 0;0;0 8000;0;0 height=2700
elementstoß 4000;0;0
elementschrauben 1 Elementstoß screw=8
```

Die Schrauben gehen durch den Endständer des einen Elements in den des nächsten. Ist nur der Durchmesser angegeben, findet das Programm die Länge. **Alle Werte sind Vorgaben und kein Nachweis:** Ob die Schrauben halten, was sie sollen, rechnet das Programm nicht.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Alle Wände nach Vorgabe verschrauben, wenn nichts gewählt ist | `elementschrauben screw=üblich` |
| Zwei Reihen am Elementstoß, versetzt | `elementschrauben 1 Elementstoß screw_rows=2` |
| Ecken mit Tellerkopf 10 x 120 | `elementschrauben alle Ecke screw=10x120 screw_head=flange` |
| Schrauben Ø 8 mm am Elementstoß, für alle neuen Wände einer Gruppe | `detailregel "Holzrahmen 160" Elementstoß screw=8 screw_spacing=400` |
| Nachsehen, was es gibt | `elementschrauben alle` |
| Keine Schrauben mehr am Elementstoß | `elementschrauben 1 Elementstoß screw=ohne` |

Ohne Angabe einer Stelle bekommen Ecken, T-Stöße und der Wandkopf unter einer Decke Schrauben. Der Elementstoß, eine Wand auf einer Decke („Wandfuß“) und eine Wand auf einer Wand („Wand auf Wand“) bekommen nur welche, wenn die Stelle genannt wird, denn dort hält meist anderes.

| Wert | Bedeutung |
|---|---|
| `screw`, `screw_head` | Schraube, etwa `8` oder `8x110`; Senkkopf (`countersunk`) oder Tellerkopf (`flange`) |
| `screw_spacing`, `screw_ends` | größter Abstand der Schrauben; Abstand der ersten und letzten vom Ende |
| `screw_rows`, `screw_staggered` | eine Reihe oder zwei; die zweite versetzt |
| `screw_from` | die Seite, von der geschraubt wird: `usual`, `other` |
| `screw_bore` | vorgebohrt wird keines der Hölzer (`none`), das erste (`first`) oder beide (`both`); ohne Angabe das erste, sobald die Schraube dicker als 6 mm ist |
| `screw_made` | verschraubt auf der Baustelle (`site`) oder in der Werkstatt (`workshop`) |

**Die Schrauben folgen der Wand.** Ändern sich die Höhe, ein Stoß oder ein Fenster, rechnet das Programm die Reihen neu, und jede behält ihre Nummer. Liegt eine Bohrung oder ein Riegel im Weg, rücken die Schrauben. Findet sich kein Platz oder kein Holz, bleibt die Reihe weg, und eine Meldung sagt, warum. `kollision` sagt es, solange es so ist. Was die Meldung vorschlägt, hat das Programm vorher an dieser Stelle probiert. Haben Ecken, T-Stöße oder Elementstöße im Geschoss Schrauben und eine Stelle dieser Art hat keine, nennt `kollision` sie mit beiden Wänden. `screw=ohne` an dieser Wand sagt, dass dort keine hinsollen.

**Eine Reihe von Hand ändern.** Die Reihe anklicken und wie jede andere Verbindung ändern. Von da an lässt die Regel sie in Ruhe. Auch eine gelöschte Reihe kommt nicht wieder. Beides gilt für den Ort: Kommt links davon eine Tür dazu, bleibt es bei demselben Stück Schwelle. Wird die Regel abgeschaltet, bleibt eine geänderte Reihe stehen. Mit dem Knopf „Wieder der Regel folgen“ oder so geht sie an die Regel zurück:

```
elementschrauben follow=ja
```

**Platten, die offen bleiben.** Wer im Gefach schraubt, muss herankommen. Ist das Gefach neben dem Stoß auf beiden Seiten beplankt, nennt das Programm die Platten, die bis nach dem Verschrauben wegbleiben. An den Elementen ändert es nichts.

**Die Montageliste** nennt jede Reihe: welche Elemente, welche Schraube, wie viele, in welchem Abstand, was vorgebohrt ist und was offen bleibt. Reihen, die nur Bestand oder Abbruch verbinden, fehlen. Darunter steht die Summe je Schraube. Im Fenster steht sie bei den anderen Listen.

```
montageliste path=montage.csv
```

### Das Anschlagholz neben der Schwelle

Steht eine Wand auf einer Holzdecke, liegt innen neben ihr auf der Rohdecke ein Holz 60 x 60. Es wird mit der Decke und mit der Schwelle verschraubt und hält so die Wand. Bei den mitgelieferten Gruppen kommt es von selbst, sobald unter einer neuen Wand eine Decke liegt:

<!-- frato: new -->
<!-- frato: expect 3 "17 Schrauben 8 x 120 mit Tellerkopf" -->
```
detailgruppe "Holzrahmen 160"
decke 0;-1000 6000;-1000 6000;4000 0;4000 höhe=0
wand 0;0;262 6000;0;262
```

Zur Rohdecke zählen die Platten und Schalungen, die ohne Lücke auf den Balken liegen. Dämmung und Estrich gehören nicht dazu. Steht die Wand auf dem Estrich, liegt das Holz trotzdem auf der Rohdecke, und eine Meldung nennt beide Höhen. Wechselt unter der Wand die Höhe der Decke, bekommt jeder Teil sein eigenes Stück.

Das Holz endet an Türen, an jeder Wand, die ihm im Weg steht, an Deckenöffnungen und an Treppen. Es geht mit, wenn sich dort etwas ändert. In einer Raumecke läuft eines durch, das andere stößt dagegen. Stücke, die für zwei Schrauben zu kurz sind, entfallen, und eine Meldung nennt sie. Das Holz gehört zu keinem Element: Es zählt nicht in dessen Gewicht und kommt erst auf der Baustelle dazu.

**Nach unten** trifft nicht jede Schraube einen Balken. Wie viele nur in der Platte sitzen, sagt eine Meldung bei der ersten Wand. Für alle Wände zusammen steht es in der Prüfung. Dort steht auch, mit wie viel Gewinde die Schrauben halten, wenn es weniger ist als üblich. Fehlt an einer Stelle auch die Platte, setzt das Programm dort keine Schraube und sagt, wie viele es sind. Füllhölzer zwischen den Balken helfen. Liegt gar kein Holz darunter, etwa auf Beton, entfällt diese Reihe, und auch das wird gesagt. Ob das Holz die Wand hält, rechnet das Programm nicht.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Ein breiteres Holz, 80 x 60 | `detailregel "Holzrahmen 160" Wandfuß foot_batten=80x60` |
| Schrauben alle 250 | `detailregel "Holzrahmen 160" Wandfuß foot_batten_spacing=250` |
| Auch auf Beton und ohne Decke | `detailregel "Holzrahmen 160" Wandfuß foot_batten_on=any` |
| Kein Anschlagholz | `detailregel "Holzrahmen 160" Wandfuß foot_batten=ohne` |

Wände, die schon stehen, bekommen es erst, wenn sie die Gruppe neu erhalten. Hat die Wand innen eine Installationsebene, enden deren Latten auf dem Holz. Ist die Ebene dünner als das Holz, steckt es in der Platte davor, und eine Meldung nennt beide Maße.

## Dächer in Elementen

Eine Gruppe kann auch sagen, wie Dächer geteilt werden. Die mitgelieferten tun das nicht: Ein Dach bleibt in einem Stück, bis es mit „dachelemente“ geteilt wird oder die Gruppe ein Detail für die Stelle „Dachstoß“ bekommt. Dann teilt das Programm jedes neue Dach von selbst:

<!-- frato: new -->
<!-- frato: expect 3 "Elemente geteilt" -->
```
detailregel "Holzrahmen 160" Dachstoß elementbreite=2500 gewicht=1500
detailgruppe "Holzrahmen 160"
dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 höhe=2500 dachneigung=30
```

Ein Dach, das schon steht, bekommt die Gruppe in der Liste „Konstruktionen“ oder mit `dachdaten`. So bekommt es auch den neuen Stand, wenn sich die Gruppe geändert hat. Für einzelne Dächer ein weiteres Detail anlegen und wählen:

```
detailregel "Holzrahmen 160" Dachstoß detail=Schmal elementbreite=1600
dachdaten dach=1 detailgruppe="Holzrahmen 160"
dachelemente dach=1 detail=Schmal
```

Was für ein Dach mit „dachelemente“ eingestellt ist, zählt mehr als die Gruppe, bis es die Gruppe erneut bekommt. Eine Meldung nennt dann die Werte, die ersetzt wurden. Von Hand gesetzte Stöße bleiben immer. Mit `dachdaten dach=1 detailgruppe=ohne`<!-- frato: run --> bleiben nur sie.

## Eine eigene Gruppe

Eine Wand wie gewünscht bauen und daraus eine Gruppe machen. Auch eine mitgelieferte lässt sich ändern: Die eigene Fassung gilt dann statt der mitgelieferten.

<!-- frato: new -->
```
wand 0;0;0 5000;0;0 aufbau=inner
ständerwerk 1 ständerabstand=500
detailsmerken Trennwand wand=1
detailsmerken Trennwand new_name="Innenwand 500" bemerkung="Raster 500 für Fliesen"
```

Eigene Gruppen stehen in allen eigenen Zeichnungen zur Wahl. Jede Zeichnung enthält außerdem die Gruppen, mit denen ihre Wände gebaut sind. Nach dem Weitergeben sieht die Zeichnung beim anderen genauso aus. Beim Öffnen einer fremden Zeichnung bleiben deren Gruppen in dieser Zeichnung, bis eine mit „detailsmerken“ und ihrem Namen für alle Zeichnungen gemerkt wird.

Gruppen lassen sich auch ohne Zeichnung weitergeben, als Datei:

```
detailsausgeben C:\Austausch\meine.fratodetails names="Innenwand 500"
detailseinlesen C:\Austausch\meine.fratodetails
detailgruppeweg "Innenwand 500"
```

Wände, die mit einer gelöschten Gruppe gebaut sind, bleiben, wie sie sind.
