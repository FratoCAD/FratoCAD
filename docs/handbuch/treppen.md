# Treppen

Die Knöpfe stehen im Reiter „Bauteile“ der Werkzeuge, in der Gruppe „Treppe“.

Diese Fassung baut Treppen mit zwei Wangen, eingestemmt oder aufgesattelt. Sie laufen gerade oder drehen, um eine Viertelwendung oder zurück, auf einem Podest oder mit gewendelten Stufen. Auf Wunsch bekommen sie ein Geländer. Angegeben werden Antritt, Richtung und Geschosshöhe. Das Programm teilt die Stufen ein und macht die Hölzer mit allen Einstemmungen und Ausschnitten. Wie Wand, Dach und Decke bleibt sie eine Treppe: Werden Höhe, Breite oder Stufen geändert, folgen die Hölzer.

![Eine gerade Treppe mit 15 Steigungen](bilder/treppe.png)

## Eine Treppe erzeugen

Knopf „treppe“, Befehl `treppe Antritt Richtungspunkt`<!-- frato: pattern -->. Der Antritt ist die Vorderkante der ersten Stufe auf dem unteren Fußboden. Der zweite Punkt gibt nur die Richtung an, in der es nach oben geht. Wie lang die Treppe wird, folgt aus den Stufen.

Die Geschosshöhe zählt von Fußboden bis Fußboden, also mit Bodenaufbau. Es gibt drei Wege, sie anzugeben. Fehlt sie, fragt das Programm danach:

<!-- frato: table 2 pattern=3 -->
| Aufgabe | Eingabe |
|---|---|
| Höhe als Zahl | `treppe 0;0 0;4000 geschosshöhe=2700` |
| Der zweite Punkt liegt auf dem oberen Boden | `treppe 0;0 0;4000;2700` |
| Über dem Antritt liegt schon eine Decke | `treppe 2000;1000 2000;5000` |

Die erste Zeile gibt in einer neuen Zeichnung 32 Hölzer in der Gruppe „Treppe 1“: 2 Wangen 50 × 310, 14 Trittstufen, 15 Setzstufen und eine Austrittsstufe, die mit dem oberen Boden bündig ist. Es sind 15 Steigungen von 180 und ein Auftritt von 270. Mit `offene treppe` statt `treppe` entsteht sie ohne Setzstufen.

Die Werte:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `height` | Geschosshöhe | siehe oben |
| `width` | Laufbreite, frei zwischen den Wangen | 900 |
| `steps` | Anzahl der Steigungen. Der obere Boden zählt als letzte Stufe: 15 Steigungen sind 14 Trittstufen | nach der Regel |
| `rise` | statt `steps`: Steigung ungefähr, die Anzahl folgt | |
| `going` | Auftritt, von Vorderkante zu Vorderkante | nach der Regel |
| `run` | statt `going`: Lauflänge, von der ersten bis zur letzten Vorderkante. Die Austrittsstufe kommt dazu | |
| `form` | `straight` gerade, `quarter_landing` Viertelwendung mit Podest, `half_landing` halbe Wendung mit Podest, `quarter_winding` viertelgewendelt, `half_winding` halbgewendelt | `straight` |
| `strings` | Wangen: `closed` eingestemmt, `cut` aufgesattelt | `closed` |
| `side` | Die Treppe liegt `left`, `right` oder beiderseits (`middle`) der Linie | `middle` |
| `risers` | mit Setzstufen | ja |
| `railing` | [Geländer](#geländer): `none` keins, `left` links, `right` rechts, `both` auf beiden Seiten | `none` |
| `material` | Material | C24 |
| `name` | Name der Treppe, zugleich die Gruppe ihrer Hölzer | „Treppe 1“, „Treppe 2“ … |

Laufbreite, Stufendicke, Wangendicke, Einstemmtiefe, Unterschneidung und die Höhe des Handlaufs, die immer gelten sollen, einmal in den Einstellungen (Strg+,) auf der Seite „Treppen und Geländer“ einstellen, oder mit `treppeüblich trittstufendicke=50 wangendicke=60`. Sie gelten für jede neue Treppe in jeder Zeichnung. Was schon da ist, bleibt. Die Vorgaben in den Tabellen hier sind die ausgelieferten.

## Wie die Stufen eingeteilt werden

Ohne Angabe sucht das Programm eine Steigung nahe 180. Für den Auftritt rechnet es nach der Schrittmaßregel: 630 minus zweimal die Steigung, mindestens aber `least_going` (Vorgabe 230). Bei 2700 Höhe und 13 Steigungen sind es deshalb 230 statt 214,6. Was festgelegt ist, bleibt fest. Der Rest richtet sich danach.

Liegt ein Maß außerhalb der Grenzwerte, baut das Programm die Treppe trotzdem und meldet es. Mit `treppendaten 1 steps=13`<!-- frato: pattern --> zum Beispiel: „Die Steigung beträgt 207,7 mm, die Grenzwerte sind 140 bis 200 mm.“ **Diese Hinweise lesen.** Die Grenzwerte lassen sich mit `treppenteile` ändern:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `least_rise`, `most_rise` | kleinste und größte Steigung | 140, 200 |
| `least_going` | kleinster Auftritt | 230 |
| `least_stride`, `most_stride` | zwei Steigungen und ein Auftritt | 590, 650 |
| `least_width` | kleinste Laufbreite | 800 |
| `least_inner` | kleinster Auftritt gewendelter Stufen an der Innenwange | 100 |
| `most_flight` | größte Zahl der Steigungen ohne Podest | 18 |
| `least_headroom` | kleinste Kopfhöhe, siehe unten | 2000 |

## Eingestemmt oder aufgesattelt

![Eine aufgesattelte Treppe](bilder/treppe-aufgesattelt.png)

Bei der aufgesattelten Treppe sind die Wangen oben stufenförmig ausgeschnitten, die Trittstufen liegen darauf:

<!-- frato: new -->
```
treppe 0;0 0;4000 geschosshöhe=2700 wangen=cut
treppenteile 1 auflagertiefe=180 überstand=50
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `rest` | Holz, das unter den Ausschnitten von der Wange bleibt, rechtwinklig zur Steigung gemessen | 150 |
| `overhang` | so weit stehen die Trittstufen auf jeder Seite über die Wange | 40 |

Anders als bei der eingestemmten Treppe

- ist die Laufbreite (`width`) die Länge der Trittstufen, die Wangen stehen darunter,
- steht jede Setzstufe auf der Trittstufe darunter, darum sind die Trittstufen um die Dicke der Setzstufe tiefer,
- laufen die Wangen oben 60 mm unter der Austrittsstufe weiter.

Statt `treppe … wangen=cut`<!-- frato: pattern --> geht auch `aufgesattelte treppe …`. `treppenteile 1 wangen=closed`<!-- frato: pattern --> macht daraus wieder eine eingestemmte Treppe. Die Trittstufen liegen nur auf. Die Befestigung muss von Hand gesetzt werden.

## Treppe mit Podest

![Eine Treppe, die auf einem Podest nach rechts zurückläuft](bilder/treppe-podest.png)

Angegeben werden wieder Antritt und Richtung, und zwar für den ersten Lauf. Wohin es danach geht, sagt `form`, nach welcher Seite `turn`:

<!-- frato: new table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Viertelwendung nach links, der zweite Lauf geht im rechten Winkel weiter | `treppe 0;0 0;4000 geschosshöhe=2880 form=quarter_landing turn=left` |
| Halbe Wendung nach rechts, der zweite Lauf geht neben dem ersten zurück | `treppe 0;0 0;4000 geschosshöhe=2880 form=half_landing turn=right` |
| Eine gerade Treppe bekommt ein Podest | `treppendaten 1 form=quarter_landing turn=right` |
| Das Podest liegt nach 5 Steigungen | `treppendaten 1 first=5` |
| Wieder gerade | `treppendaten 1 form=straight` |

Kürzer geht es mit `l-treppe` für die Viertelwendung und `u-treppe` für die halbe: `u-treppe 0;0 0;4000 geschosshöhe=2880 turn=right`<!-- frato: run -->.

Links und rechts gelten für jemanden, der hinaufgeht.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `turn` | Die Treppe dreht nach `left` oder `right` | `left` |
| `first` | Steigungen bis zum Podest | die Hälfte |
| `gap` | Treppenauge: Abstand zwischen den Läufen einer halben Wendung | 150 |

Steigung und Auftritt sind in beiden Läufen gleich. Das Podest zählt als Stufe: 16 Steigungen sind mit Podest 14 Trittstufen.

Das Podest besteht aus Pfosten auf dem unteren Boden, Balken dazwischen und einer Platte darauf. Die Viertelwendung hat vier Pfosten, die halbe Wendung sechs. Die Wangen enden an den Pfosten. Bei der aufgesattelten Treppe stehen alle Pfosten unter der Platte. Die Maße lassen sich mit `treppenteile` ändern:

```
treppenteile 1 pfostendicke=120 beam_width=80 beam_height=180
treppenteile 1 post_above=1000
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `post` | Dicke der Pfosten | 100 |
| `post_above` | so hoch stehen alle Pfosten über dem Podest; `0`: nur so hoch, wie Wangen und Handlauf es brauchen | 0 |
| `beam_width`, `beam_height` | Querschnitt der Podestbalken | 60, 160 |

**Das ist ein Entwurf, kein Nachweis.** Wie Wangen, Balken und Pfosten verbunden werden und ob sie tragen, muss der Anwender festlegen. Die Wangen stoßen stumpf an die Pfosten. Die Podestplatte ist ein einziges Stück, 1110 × 1130 bei der Viertelwendung im Beispiel. Soll sie aus Bohlen oder Platten sein, muss sie aufgeteilt werden.

## Gewendelte Treppe

![Eine viertelgewendelte Treppe](bilder/treppe-gewendelt.png)

<!-- frato: new table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Viertelgewendelt nach links, in der Mitte | `treppe 0;0 0;4000 geschosshöhe=2700 form=quarter_winding turn=left` |
| Am Antritt gewendelt | `treppendaten 1 wendelung=start` |
| Der erste Lauf ist 1200 lang, von der ersten Vorderkante bis zur Innenecke | `treppendaten 1 before=1200` |
| Halbgewendelt nach rechts, mit 200 mm Treppenauge | `treppe 0;0 0;4000 geschosshöhe=2880 form=half_winding turn=right gap=200` |

Kürzer geht es mit `gewendelte treppe` für die Viertelwendung und `halbgewendelte treppe` für die halbe.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `at` | wo die Treppe dreht: `start` am Antritt, `middle` in der Mitte, `end` am Austritt | `middle` |
| `before` | statt `at`: Länge des ersten Laufs bis zur Innenecke | |
| `gap` | Treppenauge einer halbgewendelten Treppe, mindestens so breit wie ein Pfosten dick ist, also 100 | 150 |

Die Lauflinie liegt in der Mitte. Auf ihr ist der Auftritt überall gleich. An der Innenwange werden die Stufen zur Ecke hin gleichmäßig schmaler, und zwar über so viele Stufen, dass an der schmalsten noch `least_inner` bleibt, von sich aus 100 mm. Reicht der Platz dafür nicht, sagt das Programm, wie schmal sie wird. Dann hilft eine längere Treppe, ein anderer Platz für die Wendelung oder eine kleinere Laufbreite.

Neben dem Pfosten in der Innenecke ist die schmalste Stufe meistens noch etwas schmaler, weil er 25 mm in die Treppe ragt: In der ersten Zeile der Tabelle sind es 110 mm an der Innenwange und 90 mm neben dem Pfosten. Mit `least_inner` vergleicht das Programm nur das Maß an der Innenwange. In der Liste „Konstruktionen“ stehen beide. Ist die Stufe neben dem Pfosten nicht schmaler, steht dort nur das Maß an der Innenwange. Die ganze Zeile erscheint, wenn die Maus auf der Zeile der Treppe steht.

Wird es in der Ecke sehr eng, beginnt dort schon die nächste Setzstufe, und eine Setzstufe hat keinen Platz mehr für ihre Nut. Dann ist sie auf ganzer Länge um die Nuttiefe (Vorgabe 10 mm) niedriger als sonst und stößt stumpf unter ihre Trittstufe, die gar keine Nut bekommt. Das Programm nennt alle Setzstufen, bei denen das so ist.

Jede Wange ist aus einem Stück nach dem Umriss ausgeschnitten, den ihre Stufen brauchen. In der Innenecke steht ein Pfosten, in den die Stufen eingestemmt sind. Die Außenwangen stoßen in der Ecke stumpf aneinander. Die Verbindung muss von Hand gesetzt werden.

Gewendelte Stufen gibt es nur mit eingestemmten Wangen.

## Geländer

![Eine Treppe mit Podest und Geländer auf beiden Seiten](bilder/treppe-gelaender.png)

Ein Geländer besteht aus Pfosten, einem Handlauf und senkrechten Stäben. Angegeben wird, an welcher Seite es steht. Auch hier gelten links und rechts für jemanden, der hinaufgeht.

<!-- frato: new table 2 given treppe 0;0 0;4000 height=2700 -->
| Aufgabe | Eingabe |
|---|---|
| Die Treppe bekommt auf beiden Seiten ein Geländer | `geländer 1` |
| Nur auf einer Seite | `geländer rechts 1`, `geländer links 1` |
| Gleich beim Erzeugen, links | `treppe 0;0 0;4000 geschosshöhe=2700 geländer=left` |
| Nur ein Handlauf ohne Stäbe | `treppenteile 1 baluster=0` |
| Wieder ohne Geländer | `treppenteile 1 geländer=none` |

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `rail_height` | Oberkante des Handlaufs, senkrecht über den Vorderkanten der Stufen und über dem Podest | 900 |
| `rail_width`, `rail_thickness` | Breite und Dicke des Handlaufs | 60, 40 |
| `baluster` | Dicke der Stäbe; `0`: keine | 30 |
| `baluster_gap` | größter Abstand zwischen zwei Stäben | 120 |

Ein Pfosten steht vor dem Antritt auf dem unteren Boden, einer hinter dem Austritt auf dem oberen. Die Pfosten am Podest werden so lang, wie der Handlauf es braucht. Wie dick alle Pfosten sind, sagt `post`. Eine gewendelte Treppe bekommt für ein Geländer an der Außenseite auch dort Pfosten in den Ecken, und die Wangen enden an ihnen.

Die Stäbe stehen auf den Wangen und auf dem Podest, bei der aufgesattelten Treppe auf den Stufen. Unten und oben sind sie schon nach der Steigung abgeschnitten. Zwischen zwei Pfosten sind alle Abstände gleich und nie größer als `baluster_gap`. Auf den Stufen einer aufgesattelten Treppe weichen sie um bis zu 15 mm voneinander ab, damit jeder Stab ganz auf einer Stufe steht und nicht mehr Stäbe nötig sind. Ist zwischen zwei Pfosten nicht mehr Platz als das, bleibt er frei, wie im üblichen Treppenauge.

Der Handlauf läuft gerade von Pfosten zu Pfosten. Über gewendelten Stufen ist er an keiner Vorderkante niedriger als `rail_height`, an manchen aber höher.

**Ob Höhe und Abstand den Bauvorschriften entsprechen, prüft das Programm nicht.** 900 und 120 sind übliche Maße für Treppen in Wohnhäusern. Bei großer Absturzhöhe und in anderen Gebäuden wird mehr verlangt. Handlauf und Stäbe stoßen stumpf an. Die Befestigung muss von Hand gesetzt werden, und ob das Geländer jemanden hält, ist nicht gerechnet. Das Geländer rund um das Treppenloch im oberen Boden macht der Knopf „umwehrung“, siehe [umwehrung.md](umwehrung.md).

Dicke und Abstand der Stäbe kommen aus den Einstellungen für Umwehrungen. Stehen in den Einstellungen weniger als 900 Höhe oder mehr als 120 Abstand, nimmt das Programm sie und sagt es beim Einstellen und bei jeder neuen Treppe mit Geländer.

## Wer sagt, wie die Treppe sein muss

**Nicht das Programm.** Die Grenzwerte sind übliche Maße aus dem Wohnungsbau, keine Vorschrift. Was für die eigene Treppe gilt, steht in der Bauordnung des Landes und in den Normen, auf die sie verweist. Es hängt auch davon ab, was für ein Gebäude es ist und wer die Treppe benutzt. Das klärt, wer für den Bau verantwortlich ist. Keine Meldung heißt nur, dass die eingestellten Grenzwerte eingehalten sind.

## Treppe ändern

Knopf „treppendaten“. Gibt es nur eine Treppe, genügt es zu nennen, was sich ändert. Sonst steht zuerst ihre Nummer, oder eines ihrer Hölzer wird gewählt.

<!-- frato: new given treppe 0;0 0;4000 height=2700 -->
```
treppendaten 1 geschosshöhe=2850
treppendaten 1 laufbreite=1000 auftritt=280
treppendaten 1 by_rule=ja
treppendaten 1 antritt=500;0 bis=500;4000
```

`by_rule` gibt Anzahl und Auftritt wieder frei, sie folgen dann wieder der Regel. `start` und `to` versetzen und drehen die Treppe. Mit zwei Werten bleibt sie auf ihrer Höhe, mit einem dritten kommt sie auf diese Höhe. `treppeweg 1`<!-- frato: pattern --> löscht sie mit allen Hölzern.

**In der Liste.** Die Listen (F4) öffnen, Reiter „Konstruktionen“. Dort steht jede Treppe mit Höhe, Laufbreite, Steigungen, Auftritt und Form. Unter den Zeilen lassen sich die Maße ändern. Mehr Steigungen machen jede einzelne niedriger, und umgekehrt.

Knopf „treppenteile“ ändert, woraus sie besteht:

```
treppenteile 1 tread_thickness=40 einstemmtiefe=20
treppenteile 1 risers=nein
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `wangendicke` | Dicke der Wangen | 50 |
| `wangenbreite` | Breite der Wangen; `0`: so breit, wie Stufen und Abstände es brauchen, in vollen Zentimetern | 0 |
| `margin_above`, `margin_below` | Abstand der Stufen vom oberen und unteren Wangenrand | 40, 40 |
| `housing` | Einstemmtiefe | 15 |
| `tread_thickness` | Dicke der Trittstufen | 45 |
| `nosing` | Unterschneidung | 40 |
| `riser_thickness` | Dicke der Setzstufen | 20 |
| `groove` | Tiefe der Nut für die Setzstufe in der Trittstufe darüber | 10 |
| `austrittsstufe` | Austrittsstufe | ja |
| `exit_rest` | wie weit die Austrittsstufe auf der Decke aufliegt | 0 |

Was an einem Holz von Hand geändert wurde, bleibt, auch wenn sich die Treppe ändert, wie bei den [Wänden](waende.md). Zum Schluss die Treppe mit allen Hölzern löschen: `treppeweg 1`<!-- frato: run -->.

## Treppe und Decke

Die Treppe schneidet keine Öffnung in die Decke. Sie sagt aber, wie groß die Öffnung sein muss, und nennt den Befehl zum Eintippen. Ein Beispiel in einer neuen Zeichnung:

<!-- frato: new -->
```
decke 0;0 4000;0 4000;6000 0;6000 höhe=2500
treppe 2000;1000 2000;5000
```

Die Meldung dazu: „Decke 1 ist Treppe 1 im Weg. Die Öffnung muss 3277 × 1000 mm groß sein: „treppenloch 1500;1448 2500;4725 floor=1“.“ Genau diese Zeile eingeben:

```
treppenloch 1500;1448 2500;4725 decke=1
```

Danach passt es. Oben endet die Öffnung dort, wo die Wangen enden, und sie ist so breit wie die Treppe mit Wangen und Geländer. Der Handlauf steht ein wenig über die Wange hinaus. Bekommt die Treppe erst später ein Geländer, sagt das Programm, wie sich die Öffnung anpassen lässt. Soll an den Seiten Luft bleiben, muss sie größer sein, mehr dazu in [decken.md](decken.md).

**Treppe und Öffnung verschieben.** Am besten die Öffnung verschieben. Behält sie ihre Größe, gehen Treppe und Umwehrung normalerweise mit, hier um 200 nach rechts:

```
wechsel öffnung=1 mitte=2200;3086,5
```
<!-- frato: given zurück -->
Um nur die Öffnung zu verschieben, den letzten Schritt zurücknehmen und stattdessen eingeben: `wechsel öffnung=1 mitte=2200;3086,5 mitnehmen=nein`<!-- frato: run -->. Stünde die Treppe nach dem Verschieben in einer Wand, oder passt sie in einem anderen Geschoss nicht mehr, bleibt sie stehen, und das Programm sagt, was im Weg ist und um wie viel.

Wird die Treppe selbst verschoben, bleibt die Öffnung, wo sie ist, denn sonst müssten sich die Balken ändern. Das Programm nennt die Zeile, mit der die Öffnung nachgeholt wird. Dann geht nur die Umwehrung mit. Geschlossen werden sollte eine Öffnung erst, wenn keine Treppe sie mehr braucht.

Ist die Treppe zu lang für ihre Öffnung, nennt `kollision` die Lauflänge, die passt.

Dreht die Treppe, muss auch über dem Podest Platz sein. Die Öffnung ist dann das Rechteck um alles, was zu hoch unter der Decke liegt.

Gibt es noch keine Decke, nennt die Treppe die Öffnung für später. Sie rechnet dann mit einer 300 mm dicken Decke. Eine andere Dicke lässt sich mit `treppenteile 1 ceiling=262`<!-- frato: pattern --> angeben.

**Kopfhöhe.** Das ist die Höhe senkrecht über den Vorderkanten der Stufen. Bleiben unter einer Decke weniger als 2000 mm, sagt es das Programm sofort. Balken, Sparren und Wände, die im Weg sind, findet `kollision`:

```
kollision
```

Wird die Decke angehoben, wird die Treppe mit höher. Nach der Schrittmaßregel ändert sich dabei meist auch die Lauflänge. Lag der Austritt vorher über die ganze Breite am Rand der Öffnung, sagt die Meldung bei einer Verschiebung, wie viel bis zum Rand fehlt oder wie weit die Treppe jetzt in die Decke ragt. Bei einer halben Wendung kann der Austritt trotz anderer Lauflänge an derselben Stelle bleiben. Die Meldung nennt den Befehl, mit dem es bei der alten Lauflänge bleibt. Wird die Decke von Hand oder mit „anheben=nein“ verschoben, bleibt die Treppe, wie sie ist.

## Zeichnen und auflisten

`nummern` gibt gleichen Stufen dieselbe Nummer. Für einen Plan alle Hölzer der Treppe wählen und `übersicht treppe.pdf`<!-- frato: pattern --> eingeben. Er zeigt die Treppe von oben und jeden Lauf im Schnitt, eine gerade Treppe auch von vorn.

Das Einzelteilblatt einer Wange zeigt die Einstemmungen der ersten Stufe mit allen Maßen. Bei den übrigen steht, wo sie beginnen, denn sie sind alle gleich.

## Grenzen

- Die Maße der Hölzer sind übliche Werte und **kein statischer Nachweis**.
- Noch nicht dabei: Handläufe an der Wand, mehr als ein Podest, runde Wangen (Krümmlinge), Wendeltreppen.
- Die Einstemmungen sind genau so groß wie die Stufen. Luft für Leim oder Keile ist nicht eingerechnet.
- Schrauben und Treppenbolzen müssen von Hand gesetzt werden, siehe [verbindungen.md](verbindungen.md).
