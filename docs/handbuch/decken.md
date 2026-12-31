# Decken

Die Knöpfe stehen im Reiter „Bauteile“ der Werkzeuge, in der Gruppe „Decke“.

Eine Decke entsteht in einem Schritt: Deckenbalken, Randbalken und die Platten darauf. Treppe und Schornstein werden danach ausgeschnitten. Wechsel, Wechselbalken und Stichbalken macht das Programm von selbst. Wie Wand und Dach bleibt sie eine Decke: Werden Höhe, Abstand oder Öffnungen geändert, folgen die Hölzer. Sie sind gewöhnliche Hölzer, die sich nummerieren, verbinden und in Listen führen lassen.

![Eine Decke auf vier Wänden, mit Treppenloch und Schornstein](bilder/decke.png)

## Eine Decke erzeugen

Knopf „decke“. Die Decke liegt auf Wänden oder auf einem Umriss aus Punkten:

<!-- frato: pattern -->
| Aufgabe | Eingabe |
|---|---|
| Decke auf allen Wänden | `decke` und dann noch einmal Enter, oder `decke alle` |
| dasselbe, die Balken zwischen den Wänden | `decke alle balkenlage=inside` |
| mit 100 mm Auflager auf den Wänden | `decke alle auflagertiefe=100` |
| Decke auf vier Ecken, Unterkante der Balken 2500 | `decke 0;0 4000;0 4000;3000 0;3000 höhe=2500` |

Die Wände müssen einen geschlossenen Umriss bilden. Gibt es noch keine Wand, fragt der Befehl gleich nach den Ecken. Stehen mehrere Geschosse übereinander, nimmt das Programm das oberste. Sind andere Wände gemeint, vorher Hölzer von ihnen wählen und `decke auswahl`<!-- frato: pattern --> eingeben.

Beispiel: In einer neuen Zeichnung vier Wände zeichnen, innen 8000 × 5000, und eine Decke darauf legen.

<!-- frato: drawing decke -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
```

Das gibt 37 Hölzer in der Gruppe „Decke 1“: 13 Deckenbalken und 2 Randbalken 80 × 240, alle 5350 lang, und 22 Platten OSB/3 mit 22 mm. Die Balken reichen bis zur Außenkante des Ständerwerks. Sie liegen auf den Wänden, ihre Unterkante ist bei 2500, die Oberkante der Platten bei 2762.

Die Werte:

<!-- frato: pattern -->
| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `höhe`, `bezug` | Höhe, gemessen an der Unterkante der Balken (`bottom`) oder an ihrer Oberkante (`top`) | auf Wänden die der Wände |
| `balkenlage` | `outside`: auf den Wänden, bis Außenkante Ständerwerk; `inside`: zwischen den Wänden, von Innenseite zu Innenseite, oben bündig mit ihnen | `outside` |
| `auflagertiefe` | Auflagertiefe auf dem Ständerwerk, von innen gemessen | |
| `richtung` | Richtung der Balken | der kürzere Weg |
| `balkenbreite`, `balkenhöhe` | Balkenbreite und Balkenhöhe | 80, 240 |
| `balkenabstand` | Balkenabstand, Achse zu Achse | 625 |
| `oben` | Schichten auf den Balken, siehe unten | `platte 22 OSB/3` |
| `anheben` | mitnehmen, was auf den Wänden steht: ein Dach, Wände | ja |
| `name` | Name der Decke, zugleich die Gruppe ihrer Hölzer | „Decke 1“, „Decke 2“ … |

Balken, Abstand, Platte und Material, die immer gelten sollen, einmal in den Einstellungen (Strg+,) auf der Seite „Wände, Decken, Dächer“ einstellen, oder mit `deckeüblich balkenbreite=100 balkenabstand=500`. Dann beginnt jede neue Decke damit, und die Befehlszeile zeigt die Werte vor dem Enter. Decken, die schon da sind, bleiben, wie sie sind.

Haben die Punkte des Umrisses alle dieselbe Höhe und ist sie nicht 0, gilt sie als Unterkante der Balken. Dann ist `höhe` nicht nötig. Der Umriss darf Winkel und Schrägen haben. Ein Balken an einer Schräge bekommt den passenden Schnitt.

Die Hölzer bekommen Namen: Deckenbalken, Randbalken (am Rand entlang), Wandbalken (auf einer Wand), Wechselbalken (neben einer Öffnung), Wechsel (quer davor), Stichbalken (vom Rand bis zum Wechsel). Die Platten heißen „Beplankung oben“.

## Wände unter und auf der Decke

Das Programm sucht selbst, welche Wände die Decke tragen und welche auf ihr stehen. Läuft so eine Wand in Balkenrichtung, bekommt sie einen eigenen Balken, den Wandbalken. Er liegt mitten auf der Wand. Mit `wandbalken=beside` liegen stattdessen zwei Streichbalken neben dem Ständerwerk, mit `wandbalken=none` gibt es keinen. Eine Wand unter einem Randbalken oder Wechselbalken braucht keinen.

Wird die Wand verschoben, geht ihr Balken mit. Wird auf der Decke eine neue Wand gezeichnet, entsteht darunter ein Balken, und die Meldung sagt es. Eine Wand trägt die Decke, wenn sie an der Unterkante der Balken endet oder höchstens 50 mm darunter.

In das Beispiel von oben zwei Innenwände zeichnen, eine in Balkenrichtung und eine quer dazu:

```
wand 4000;5000 4000;0 aufbau=inner
wand 4000;2500 8000;2500 aufbau=inner
```

Balken über 13 m stößt das Programm über einer Wand. `höchstlänge` ändert diese Länge. Mit `gestoßen=ja` stoßen die Balken über jeder Wand, die sie kreuzen. Fehlt für einen Stoß die Wand, bleibt der Balken lang, und eine Meldung zählt solche Balken. Endet eine Innenwand mehr als 50 mm unter den Balken, stoßen sie dort auch nicht; die Meldung nennt die Wand und wie viel ihr fehlt.

**Wie die Stücke über der Wand zusammenkommen,** sagt `balkenstoß`. Auf einer Innenwand von 100 mm liegt bei einem stumpfen Stoß jedes Stück nur 50 mm auf, und nichts hält beide zusammen. Darum gibt es zwei andere Arten:

| Wert | Stoß |
|---|---|
| `butt` | stumpf über der Wandmitte, die Vorgabe |
| `beside` | nebeneinander: Beide Stücke gehen über die Wand hinaus und greifen zusammen 300 mm übereinander. Jedes zweite Stück rückt um eine Balkenbreite zur Seite, das dritte liegt wieder in der Linie des ersten. `übergriff` ändert den Übergriff |
| `scarf` | in einer Linie verblattet. `verblattung` wählt das Blatt: `lying` liegend, `upright` stehend, `slanted` schräg |

```
balkenlage gestoßen=ja balkenstoß=beside
balkenlage übergriff=400
balkenlage balkenstoß=scarf
balkenlage verblattung=slanted
balkenlage gestoßen=nein balkenstoß=butt
```

Nebeneinander rückt ein Stück nach rechts oder, wenn dort etwas im Weg ist, nach links. Neben einem solchen Balken wird ein Feld bis zu zwei Balkenbreiten größer. Bleibt kein Platz, stoßen die Stücke stumpf, und eine Meldung nennt die Stelle. So ist es auch bei Balken, die der Länge nach auf einer Wand liegen, und über einer schrägen Wand. Beim Blatt bleibt der Stoß stumpf, wo ein Wechsel daran oder so dicht daneben anschließt, dass sein Balkenschuh keinen Platz hätte. Das Blatt ist ein Längsstoß wie in [verbindungen.md](verbindungen.md): Er lässt sich einzeln ändern und bleibt so, wenn sich die Decke ändert. Schrauben, Bolzen und Nägel setzt das Programm nicht. Sollen neue Decken immer so gestoßen werden, das in den Einstellungen (Strg+,) unter „Zeichnen“ bei **Stoß langer Deckenbalken** einstellen.

Die Antwort des Befehls nennt unter `span` die größte lichte Weite zwischen zwei tragenden Wänden oder Unterzügen. Sie hilft dem, der den Querschnitt bemisst.

## Treppe und Schornstein

Knopf „wechsel“. Zwei gegenüberliegende Ecken der Öffnung angeben. Oder die Mitte, dazu die Länge in Balkenrichtung und die Breite. Die Wörter `treppenloch` und `schornstein` meinen denselben Befehl und sagen gleich, was es wird.

<!-- frato: table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Treppenloch von Ecke zu Ecke | `treppenloch 3000;1000 4000;4000` |
| Schornstein, 400 × 400, Mitte bei 6500;2500 | `schornstein mitte=6500;2500` |
| Öffnung 1 breiter machen | `wechsel öffnung=1 breite=1100` |
| Öffnung 2 entfernen | `wechsel öffnung=2 entfernen=ja` |

Auf der Höhe der Punkte kommt es nur an, wenn mehrere Decken übereinander liegen. Dann ist die Decke gemeint, die den Punkten am nächsten ist.

Wie sich die Öffnung mit oder ohne Treppe und Umwehrung verschieben lässt, steht in [treppen.md](treppen.md).

| Wert | Treppe (`stairs`) | Schornstein (`chimney`) |
|---|---|---|
| Länge in Balkenrichtung (`länge`) | 3000 | 400 |
| Breite (`breite`) | 1000 | 400 |
| Abstand von Holz und Platten (`luft`) | 0 | 50 |

`für` ist `stairs`, `chimney` oder `other`. **Den Abstand zum Schornstein muss der Anwender festlegen.** Er hängt von der Feuerungsverordnung des Landes und vom Hersteller des Schornsteins ab. Die 50 mm sind nur eine Vorgabe.

**Womit Wechsel und Stichbalken halten,** sagt `balkenlage wechselverbindung=…`<!-- frato: pattern -->:

| Wert | Bedeutung |
|---|---|
| `hanger` | Balkenschuhe aus Blech. Die Hölzer enden stumpf darin, und jeder Balkenschuh steht in der Eisenteilliste. Das ist die Vorgabe |
| `tenon` | Zapfen, liegend, höchstens 40 lang |
| `dovetail` | Schwalbenschwanz, von oben eingelassen, höchstens 30 lang |
| `butt` | stumpf, ohne Eisenteile |

Zapfen und Schwalbenschwanz reichen höchstens 45 % der Holzdicke ins tragende Holz, abgerundet auf ganze Millimeter. Bei 80 mm Dicke sind das 36 mm für den Zapfen und 30 mm für den Schwalbenschwanz.

Alle drei sind gewöhnliche Verbindungen, die sich wie andere ändern lassen, siehe [verbindungen.md](verbindungen.md). Ist neben einem Balkenschuh zu wenig Platz, zeigen seine Flansche nach innen. Das Blech steht dann hinter dem Balkenende: Den Balken dort 2 mm kürzer sägen. Eine Meldung zählt diese Enden. Liegt ein Balken dort mit mindestens 40 mm auf einer Wand, bekommt er keinen, etwa der Randbalken auf der Giebelwand am bündigen Unterzug. Doppelte Hölzer brauchen einen Balkenschuh für beide zusammen. Den macht das Programm noch nicht; eine Meldung zählt diese Enden. Am Holz steht dann eine Bemerkung wie „1 Balkenschuh 80 × 240“, damit er in der Stückliste nicht fehlt. Was er trägt und wie er genagelt wird, sagen die Unterlagen des Herstellers.

In Zeichnungen aus Alpha 0.4.0 und davor steht statt der Balkenschuhe eine Bemerkung am Holz, etwa „1 Balkenschuh 80 × 240“. Sie bleibt bis zur nächsten Änderung der Decke. Dann kommen die Balkenschuhe, und die Bemerkung geht überall, wo einer sitzt. Selbst Geschriebenes bleibt.

Die Wechselbalken laufen neben der Öffnung von Rand zu Rand durch. Eine Öffnung am Rand der Decke bekommt dort keinen Wechsel. Liegen zwei Öffnungen nah beieinander, teilen sie sich einen Wechselbalken. Reicht der Platz nicht, sagt die Meldung, wie viel frei bleiben muss.

## Unterzüge

Ist der Weg von Wand zu Wand zu weit, trägt ein Unterzug die Balken dazwischen. Knopf „unterzug“. Ein Punkt genügt: Dann läuft er quer zu den Balken über die ganze Decke. Mit zwei Punkten geht er vom einen zum anderen. Ändert sich der Umriss der Decke, geht ein Ende am Rand mit dem Rand mit und eines an einer Wand mit der Wand; ein Ende innerhalb der Decke bleibt, wo es ist. Liegen mehrere Decken übereinander, ist die nächste über dem Punkt gemeint.

<!-- frato: drawing unterzug table 2 given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle -->
| Aufgabe | Eingabe |
|---|---|
| quer unter der Decke durch, bei y = 2500 | `unterzug 0;2500` |
| Stützen enger stellen | `unterzug unterzug=1 abstand=2000` |
| ohne Stützen | `unterzug unterzug=1 stützen=nein` |
| gleich hoch wie die Balken, sie hängen darin | `unterzug unterzug=1 lage=flush` |
| Unterzug 1 entfernen | `unterzug unterzug=1 entfernen=ja` |
| von einem Punkt zum anderen | `unterzug 1000;2500 6000;2500` |

**Unter den Balken** (`under`, die Vorgabe) liegen sie auf ihm wie auf einer Wand. Balken, die gestoßen werden, stoßen auch über ihm. Der Unterzug endet an den Wänden, denn deren Oberkante liegt auf derselben Höhe. In die Wand hinein geht er nicht. Soll er dort aufliegen, die Aussparung von Hand machen.

**Deckengleich** (`flush`) liegt er zwischen den Balken, oben bündig. Sie enden an ihm und hängen darin, so wie `balkenlage wechselverbindung=…`<!-- frato: pattern --> es sagt. Besteht er aus mehreren Stücken, rückt der Stoß mit seiner Stütze zurück, bis er neben dem Balken und seinem Balkenschuh liegt. Kann er das nicht, etwa über einer Wand, nennt eine Meldung den Balken, und an ihm steht eine Bemerkung statt eines Balkenschuhs. Er liegt dann selbst auf den Wänden. Ist er höher als die Balken, ragt er unten heraus und endet wieder vor den Wänden.

**Stützen** stehen an jedem Ende, das keine Wand trägt, und gleichmäßig dazwischen. Sie stehen so tief wie die Wände unter der Decke. Werden die Wände höher, werden auch die Stützen länger.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `breite`, `höhe` | Breite und Höhe | 160, 280; deckengleich so hoch wie die Balken |
| `stützen` | Stützen | ja |
| `abstand` | größter Abstand der Stützen, Achse zu Achse | 3000 |
| `stützenbreite`, `stützentiefe` | Stützen längs und quer zum Unterzug | so dick, wie der Unterzug breit ist |
| `fuß` | Höhe, auf der die Stützen stehen | Fuß der Wände |
| `material` | Material von Unterzug und Stützen | wie die Balken |

**Diese Maße sind kein statischer Nachweis.** Querschnitt, Stützen und Fundamente bemisst jemand, der dafür zuständig ist.

## Decken in Elementen

Knopf „deckenelemente“. Er teilt waagerechte Decken in Elemente, die in der Halle gebaut und mit dem Kran verlegt werden. Die Stöße laufen mit den Balken und liegen auf Balkenachsen. Sie gehen nie durch eine Öffnung mit ihren Wechseln und nie durch eine Stütze. Jedes Element bekommt am Stoß seinen eigenen Balken, und die Platten enden dort.

![Eine Decke in vier Elementen, eines davon zum Zeigen angehoben](bilder/deckenelemente.png)

<!-- frato: drawing deckenelemente table 2 expect 1 "4 Elemente" given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle -->
| Aufgabe | Eingabe |
|---|---|
| Alle Decken in Elemente teilen | `deckenelemente alle` |
| Elemente bis 2 m Breite und 600 kg | `deckenelemente alle elementbreite=2000 gewicht=600` |
| Volle Breiten vom ersten Rand an, die letzten zwei teilen sich den Rest | `deckenelemente alle elementbreite=2550 breiten=full` |
| Ein gemeinsamer Balken am Stoß statt zwei | `deckenelemente alle balken=shared` |
| Die Platten greifen 40 mm über den Stoß auf den nächsten Balken | `deckenelemente alle balken=own plattenüberstand=40` |
| Ein Stoß von Hand, auf dem nächsten freien Balken | `deckenstoß 5000;2500` |
| Ein Stoß genau bei 3000 vom ersten Rand | `deckenstoß 1 3000` |
| Den Stoß 1 verschieben | `deckenstoß decke=1 stoß=1 position=4300` |
| Den Stoß 1 entfernen | `deckenstoß decke=1 stoß=1 entfernen=ja` |
| Alles wieder in einem Stück | `deckenelemente alle entfernen=ja` |

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `elementbreite` | größte Breite quer zu den Balken | 2550, so breit wie ein Lkw |
| `höchstlänge` | größte Länge in Balkenrichtung | 12 000 |
| `gewicht` | größtes Gewicht in kg, mit Dämmung und Folien wie in der [Elementliste](kran.md) | 2000 |
| `breiten` | `even`: alle möglichst gleich breit; `full`: volle Breiten vom ersten Rand an | `even` |
| `balken` | Balken am Stoß: `own` für jedes Element einer, `shared` ein gemeinsamer. Den bekommt das Element davor | `own` |
| `plattenüberstand` | so weit greifen die Platten über den Stoß | 0 |

Mit 0 ist eine Größe beliebig. Der erste Rand ist der linke, oder der vordere, wenn die Balken von links nach rechts laufen.

**Ist die Decke länger als `höchstlänge`,** endet jedes Element auch über einer Wand oder einem Unterzug, wenn die Decke dort auf ganzer Breite aufliegt. Dasselbe gilt, wo die Balken gestoßen sind und wo ein deckengleicher Unterzug quer durchläuft. Die Meldung nennt die Wand oder den Unterzug. Der Unterzug und seine Stützen gehören zu keinem Element, denn sie stehen schon, wenn die Decke kommt. Fehlt so eine Stelle, bleibt das Element zu groß, und eine Meldung sagt es.

**Wie bei den Wänden** ist jedes Element eine Baugruppe: „Decke 1 / 2“ mit Stückliste, Gewicht und eigenem Blatt, siehe [Baugruppen](baugruppen-ansichten.md) und [Zeichnungen](zeichnungen.md). In der Liste „Konstruktionen“ stehen die Elemente unter ihrer Decke. Zum Verschieben eines Stoßes dort die Stelle ändern, an der das Element beginnt. Ändert sich die Decke, werden die Elemente neu geteilt. Ein Stoß von Hand bleibt, wo er ist, solange dort Platz ist. Sind Hölzer einer Decke gewählt, teilt `elemente`<!-- frato: pattern --> die Decke statt der Wände.

## Decke und Dach

Von unten nach oben zeichnen: Wände, Decke, Dach. Liegt eine Decke auf den Wänden, stellt `dach alle`<!-- frato: pattern --> das Dach oben auf die Decke. Die Fußpfette liegt dann auf den Platten.

Steht das Dach schon, wenn die Decke erzeugt wird, geht es mit nach oben. Beides ist ein Schritt, und `zurück` nimmt beides zurück. Soll das Dach bleiben, wo es ist, `decke alle anheben=nein`<!-- frato: pattern --> eingeben. Dann nennt eine Meldung, was nicht mehr passt.

Giebelwände enden unter der Decke, die auf ihnen liegt. Den Giebel darüber schließt `wandauf`, siehe „Wände auf eine Decke stellen“ bei den [Wänden](waende.md). Ohne Dach stellt derselbe Befehl das nächste Geschoss auf die Decke.

## Decke ändern

Knopf „deckendaten“. Gibt es nur eine Decke, genügt es zu nennen, was sich ändert. Sonst steht zuerst ihre Nummer, oder eines ihrer Hölzer wird gewählt. `alle` ändert alle Decken auf einmal.

<!-- frato: drawing decke -->
```
deckendaten höhe=2600
deckendaten richtung=1;0;0
deckendaten 1 name=Dachbodendecke
```

Das zweite Beispiel dreht die Balken in die X-Richtung. Die Öffnungen bleiben dabei, wo sie sind.

**Länger und breiter.** Eine rechteckige Decke hat Länge und Breite: `deckendaten länge=10500 breite=8000`<!-- frato: pattern --> oder die Felder in der Liste. Die Länge misst quer zu den Balken. Der Anfang bleibt stehen, mit `ende=anfang` oder `ende=beide` wandert er, wie beim [Dach](waende.md).

**In der Liste.** Die Listen (F4) öffnen, Reiter „Konstruktionen“. Dort steht jede Decke mit ihrer Fläche, darunter eingerückt ihre Öffnungen und Unterzüge. Unter den Zeilen lassen sich die Maße ändern.

**Was auf der Decke steht, geht mit.** Wird die Decke höher, dicker oder dünner, folgen die Wände, Dächer und Hölzer darüber. Eine [Fachwerkwand](fachwerk.md), die unter der Decke endet, bekommt ihre neue Höhe. Mehr dazu unter „Höher und tiefer“ bei den [Wänden](waende.md).

**Wenn sich die Wände ändern,** folgt die Decke ihrer Höhe, und die Balken auf und neben den Wänden gehen mit. Der Umriss bleibt zuerst, wie er ist. `deckendaten von_wänden=ja`<!-- frato: pattern --> nimmt ihn neu von den Wänden. `nachziehen`<!-- frato: pattern --> bringt den Rand mit seinem alten Abstand zur verschobenen Wand, und mit `mitnehmen=ja` geht er gleich mit ([waende.md](waende.md#länger-und-breiter)). Die Öffnungen bleiben an ihrer Stelle. `balkenlage` und `auflagertiefe` holen den Umriss ebenso neu.

`deckeweg 1`<!-- frato: pattern --> löscht Decke 1 mit allen Hölzern, Öffnungen und Unterzügen.

## Balkenlage und Platten

Knopf „balkenlage“. Hier stehen die Regeln, nach denen die Hölzer entstehen.

```
balkenlage balkenabstand=500 balkenhöhe=220
balkenlage doppelt=trimmers,headers
balkenlage randbohle=ja füllhölzer=walls,rows
balkenlage oben=ohne
```

Das zweite Beispiel verdoppelt Wechselbalken und Wechsel. Das dritte setzt eine Randbohle vor die Balkenenden und Füllhölzer über die Wände und in Reihen. Das vierte nimmt die Platten weg, zum Beispiel für ein Bild der Balkenlage.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `abstandsart` | Der Balkenabstand beginnt links oder vorn (`start`), rechts oder hinten (`end`) oder an einem Punkt (`line`). Mit `even` sind alle Abstände gleich und höchstens so groß wie `balkenabstand` | `start` |
| `linie` | der Punkt für `abstandsart=line`; durch ihn läuft ein Balken | |
| `randbalken` | Randbalken | ja |
| `doppelt` | doppelt sind: `joists` Deckenbalken, `edges` Randbalken, `trimmers` Wechselbalken, `headers` Wechsel, `walls` Balken auf oder neben Wänden; mehrere mit Komma | keine |
| `wechselbreite` | Breite der Wechsel | wie die Balken |
| `wechselverbindung` | womit Wechsel und Stichbalken halten, siehe oben | `hanger` |
| `wandbalken` | Balken für Wände in Balkenrichtung: `on`, `beside` oder `none` | `on` |
| `höchstlänge`, `gestoßen` | größte Balkenlänge, mit Übergriff oder Blatt; Stoß über jeder Wand | 13 000, nein |
| `balkenstoß` | Stoß der Balken: `butt`, `beside` oder `scarf`, siehe oben | `butt` |
| `übergriff`, `verblattung` | Übergriff nebeneinander; Art des Blatts: `lying`, `upright` oder `slanted` | 300, `lying` |
| `randbohle`, `randbohlenbreite` | Randbohle vor den Balkenenden, ihre Breite. Die Balken werden um diese Breite kürzer. Ist sie so breit wie die Balken, geht sie mit `balkenbreite` mit | nein, wie die Balken |
| `füllhölzer` | Füllhölzer: `ends` an den Balkenenden, `walls` über Wänden quer zu den Balken, `rows` in Reihen; mehrere mit Komma | keine |
| `füllholzabstand`, `füllholzbreite` | größter Abstand der Reihen, Breite der Füllhölzer | 2500, wie die Balken |
| `mindestabstand` | Mindestabstand zwischen zwei Balken | 50 |
| `mindestlänge` | kürzere Balken fallen weg, eine Meldung zählt sie | 300 |
| `lattenbreite`, `lattenabstand` | Breite und Abstand der Latten | 60, 500 |
| `plattenbreite`, `plattenlänge` | Platte | 1250 × 2500 |
| `platten_längs` | Platten laufen in Balkenrichtung statt quer | nein |
| `versatz`, `schmalster_streifen` | Versatz der Reihen, schmalster Streifen | 625, 100 |
| `stoß_auf_balken` | Plattenstöße auf Balken | ja |
| `material` | Material der Balken | C24 |

Ein Balken des Rasters, der zu nah an einem Wechselbalken oder Randbalken läge, rückt ein Stück zur Seite. Der Abstand zum nächsten Balken wird dadurch nie größer als das Rastermaß. 

**Schräge Ränder.** Was auf die ganze Länge höchstens 5 mm aus dem Winkel ist, gilt als gerade. Darüber kommt es auf den Winkel an, in dem die Balken auf den Rand treffen:

- **45° und steiler:** Die Balken laufen schräg geschnitten bis zum Rand und behalten ihr Auflager auf der Wand. Dazwischen liegen am Rand Füllhölzer von Balken zu Balken, damit die Platten Holz haben.
- **Flacher als 45°:** Am Rand liegt ein Randbalken, und die Balken enden schräg geschnitten daran. Ist die Decke irgendwo zu schmal für ihn, nennt ein Hinweis die Seite mit ihrer Länge. Dort liegen dann Füllhölzer, wo sie Platz haben.

Mit `randbohle=ja` liegt an jedem Rand eine Randbohle, und alle Balken enden an ihr.

**Zu wenig Auflager.** Liegt ein Balken mit weniger als 40 mm auf den Ständern der Wand, nennt ein Hinweis die Stelle und die Millimeter. Er braucht dann einen Balkenschuh oder ein anderes Auflager. Das Programm setzt dort keinen, denn in Höhe des Balkens hat die Wand meist keine Fläche dafür. Liegt dort ein Holz, das Paar selbst mit `balkenschuh` nennen. Bei `balkenlage=inside` gilt das für alle Balken, denn sie enden an der Wand. Fehlt einem Balken die Wand ganz, obwohl sein Rand zum Teil auf einer liegt, steht er mit 0 mm im Hinweis. Kein Hinweis kommt, wenn er weiter innen an zwei Stellen auf Wänden oder Unterzügen liegt und nur darüber hinausragt, etwa über einem zurückgesetzten Eingang, oder wenn der ganze Rand frei auskragt.

**Schichten.** `oben` ist ein Text wie bei den Wänden, von den Balken nach oben, Schichten durch Semikolon getrennt:

```
balkenlage oben="platte 22 OSB/3; folie 1; dämmung 30; platte 18"
```

Die Wörter sind `platte`, `lattung` (quer zu den Balken), `konterlattung` (längs, unter oder auf jedem Balken), `dämmung`, `folie` und `luft`. Platten und Latten werden zu Hölzern, das andere nimmt Platz ein. Liegen zwei Plattenschichten übereinander, sind ihre Stöße versetzt.

`unten` sind die Schichten unter den Balken, von den Balken nach unten. Sie enden an den Wänden, jeder Raum wird für sich belegt:

```
balkenlage unten="lattung 30; platte 12,5 Gipsplatte"
```

`dazwischen` ist, was zwischen den Balken liegt, von ihrer Unterseite nach oben. Es macht keine Hölzer und zählt für den U-Wert. Es darf nicht höher sein als die Balken; sonst sagt das Programm, wie viel hineinpasst. Darüber bleibt Luft:

```
balkenlage dazwischen="dämmung 100 Mineralwolle 035"
uwert decke=1 durch=down wärme=outside
```

`uwert` rechnet eine Decke zwischen zwei Räumen, der warme liegt darunter. Mit `flow` und `towards` lässt es sich anders angeben, hier für eine Decke über einer offenen Durchfahrt. Mehr dazu bei den [Wänden](waende.md). Ist weder etwas zwischen noch unter den Balken angegeben, zählt nur, was auf ihnen liegt. Die Antwort sagt es dazu: „ohne die Balkenlage“.

## Von Hand geändert

Es gilt dasselbe wie bei den [Wänden](waende.md): Was an einem Balken von Hand geändert wurde, bleibt, auch wenn sich die Decke ändert. Ein gelöschter Balken bleibt gelöscht. „rücksetzen“ holt die Form zurück, die die Decke vorsieht. „freigeben“ macht aus der Decke einfache Hölzer.

Werden alle Hölzer einer Decke verschoben, verschiebt sich die Decke. Werden sie alle kopiert, ist auch die Kopie eine Decke, mit ihren Öffnungen und Unterzügen. Zum Schluss die Decke mit allen Hölzern löschen: `deckeweg 1`<!-- frato: run -->.

## Zeichnen und auflisten

`nummern` nummeriert die Decke wie alles andere. Für einen Plan die Decke in der Liste anklicken, das wählt alle ihre Hölzer, und `übersicht decke.pdf floor`<!-- frato: pattern --> eingeben. Die Datei hat dann zwei Pläne. Der erste zeigt die Balkenlage von oben und in zwei Schnitten, einer längs und einer quer zu den Balken. Der zweite, „Oberseite“, zeigt die Platten von oben. Mit Schichten unter den Balken gibt es einen dritten, „Unterseite“, auch er von oben gesehen. Mehr dazu in [zeichnungen.md](zeichnungen.md).

## Grenzen

- Die Maße der Balken sind übliche Werte und **kein statischer Nachweis**. Spannweite, Querschnitt und Auflager prüft jemand, der dafür zuständig ist.
- Wo Balken aus mehreren Stücken nebeneinander liegen oder verblattet sind, setzt das Programm keine Nägel, Schrauben oder Bolzen.
- Balkenschuhe setzt das Programm an Wechseln, Stichbalken und bündigen Unterzügen, nicht an Wänden.
- Ein selbst gezeichneter Balken ist für die Decke kein Unterzug. Die Kopfhöhe über einer Treppe rechnet Unterzüge nicht mit.
- Über schrägen Wänden entstehen keine Füllhölzer.
- Eine Decke hat eine Balkenrichtung. Für einen Winkelbau mit wechselnder Richtung zwei Decken machen.
- Öffnungen sind Rechtecke, längs oder quer zu den Balken.
- Höchstens 100 m in jeder Richtung, 100 Öffnungen, 500 Wände und 10 000 Hölzer je Decke.
