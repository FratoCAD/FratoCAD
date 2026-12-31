# Fachwerkwand

Eine Fachwerkwand aus sichtbaren Hölzern entsteht mit einem Befehl: Schwelle, Stiele, Riegel, Streben und Rähm, mit Zapfen, Eckblättern und Holznägeln. In älteren Wänden `pins` erneut angeben, um die Bohrungen zu füllen, oder die Hölzer wählen und „vernageln“ nehmen. Sie bleibt danach eine Wand. Werden Höhe, Stiele oder eine Öffnung geändert, folgen die Hölzer.

Für eine Wand mit Dämmung und Platten dient `wand`, siehe [waende.md](waende.md).

**Alle Querschnitte und Abstände sind übliche Werte und kein statischer Nachweis. Ob sie im Einzelfall halten, sagt ein Statiker, nicht das Programm.**

Die Knöpfe stehen im Reiter „Bauteile“ der Werkzeuge, in der Gruppe „Wand“.

## Von der Linie bis zur Liste

Knopf „fachwerk“, dann die Punkte der Linie und zum Schluss Enter. Oder eine Zeile tippen:

<!-- frato: expect 1 elements=15 -->
```
fachwerk 0;0 4400;0
```

Die Linie ist die **Außenseite**. Die Wand liegt links von ihr, vom ersten zum zweiten Punkt gesehen. Mit `inside=right` liegt sie rechts, mit `inside=left` wieder links. Bei einem neuen Winkel bleibt die Wand auf ihrer Seite entlang der Linie. Zeichnest du die Linie vom anderen Ende her (beide neuen Enden liegen jeweils näher am gegenüberliegenden alten Ende), bleibt die Wand an Ort und Stelle. Rechts wird dann links und umgekehrt. Es entstehen 15 Hölzer in der Gruppe „Fachwerkwand 1“:

- eine Schwelle und ein Rähm, 140 × 160,
- zwei Eckstiele 160 × 140 und drei Stiele 140 × 140 mit gleichem Abstand,
- eine Reihe Riegel, 120 hoch,
- eine Strebe an jedem Ende.

Ein Fenster und eine Tür setzen. Die Stelle zählt vom linken Ende der Wand, von außen gesehen:

<!-- frato: expect 2 elements=17 -->
```
fachwerköffnung position=1200
fachwerköffnung position=3100 art=door
```

![Eine Fachwerkwand mit Fenster und Tür](bilder/fachwerk.png)

Auf beiden Seiten jeder Öffnung steht ein Stiel. Über Fenster und Tür liegt je ein Riegel, unter dem Fenster ein weiterer. Die übrigen Stiele verteilt das Programm neu. Die Schwelle endet neben der Tür. Mit `fachwerkdaten door_sill=through`<!-- frato: pattern --> läuft sie darunter durch.

Auf ein Holz klicken und dann in seinen Eigenschaften auf **Fachwerkwand bearbeiten**. Dort stehen
die Längen aller Seiten; die Seite des Holzes ist markiert. Zum Ändern einer Öffnung in
ihren freien Ausschnitt oder auf ihren Stiel oder Riegel klicken und dann auf **Öffnung**. Die Maße stehen
schon in den Feldern unter **Konstruktionen**.

Jetzt wird die Wand höher, und das Fenster rückt nach links:

```
fachwerkdaten höhe=2700
fachwerköffnung öffnung=1 position=1000
```

Prüfen, nummerieren und die Liste lesen:

```
kollision
nummern produktion
liste production fachwerk.csv
```

In der Liste heißen die Hölzer Schwelle, Eckstiel, Stiel, Riegel, Strebe und Rähm. Ihre Länge zählt mit den Zapfen.

## Ecken und geschlossene Wände

Eine Linie mit mehreren Punkten macht Wände, die zusammengehören. Alle Ecken haben 90 Grad. Mit `closed=ja` schließt sich die Linie:

<!-- frato: new -->
```
fachwerk 0;0 6000;0 6000;4000 0;4000 closed=ja
fachwerkdaten seite=1 länge=7000
```

An den Ecken sind Schwelle und Rähm überblattet, und dort steht ein Eckstiel. Die Seiten zählen von außen gesehen von links nach rechts. Ist eine Schwelle oder ein Rähm länger als das längste Holz im Lager, stößt das Programm sie mit einem Blatt über einem Stiel. Eckstiele sind an einer Ecke mindestens so breit, wie die Wand dick ist.

## Stiele, Riegel und Streben

<!-- frato: new given fachwerk 0;0 6000;0 -->
```
fachwerkdaten posts=1200/2300/4100
fachwerkdaten rail_heights=900/1700
fachwerkdaten streben=all
fachwerkdaten fields=1/4
fachwerkdaten posts=gleich rail_heights=gleich streben=ends
```

- **Stiele:** `post_spacing` ist der größte Abstand. `posts` setzt die Mitten von Hand, vom linken Ende der Seite. Hat die Wand mehrere Seiten, gehört `side` dazu.
- **Riegel:** `rails` ist die Zahl der Reihen. `rail_heights` nennt die Oberkanten über dem Fuß.
- **Streben:** `braces` ist `ends`, `all` oder `none`. `fields` nennt einzelne Felder, sie zählen von links über die ganze Wand. `art=cross` setzt gekreuzte Streben unter die Fenster.

In einem breiten, niedrigen Feld steht die Strebe mit 45 Grad und endet vor dem nächsten Stiel. Ist das Feld zu schmal oder von einer Öffnung belegt, bleibt sie weg, und eine Meldung nennt das Feld. Gekreuzte Streben bleiben auch weg, wenn unter dem Fenster kein Platz ist, um sie zu überblatten.

## Gefache

Mit einem Material bekommt jedes Gefach einen Körper mit Gewicht. `infill_inset` setzt ihn hinter die Außenseite zurück. Ohne `infill_thickness` ist er so dick wie die Wand ohne diesen Rücksprung, auch wenn die Wand später dicker oder dünner wird. Eine angegebene Dicke bleibt:

```
fachwerkdaten infill=Lehmstein infill_inset=20
fachwerkdaten infill=ohne
```

## Alle Werte

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `height` | Höhe mit Schwelle und Rähm | 2500 |
| `to_floor` | statt `height`: bis unter die Decke mit dieser Nummer | |
| `base`, `auf_decke` | Fußhöhe, oder die Decke, auf der die Wand steht | Höhe des ersten Punkts |
| `thickness` | Dicke der Wand und aller Hölzer | 140 |
| `sill_height`, `rähmhöhe` | Höhe von Schwelle und Rähm | 160, 160 |
| `stielbreite`, `corner_width` | Breite der Stiele und Eckstiele, von vorn gesehen | 140, 160 |
| `rail_height`, `brace_width` | Höhe der Riegel, Breite der Streben | 120, 140 |
| `post_spacing`, `rail_spacing` | größter Abstand der Stiele, größte Höhe zwischen Riegeln | 1100, 1100 |
| `brace_gap` | Abstand der Strebe vom Stiel | 100 |
| `brace_joint` | Verbindung der Streben: `tenon` Zapfen oder `step` Versatz | `tenon` |
| `tenon`, `zapfendicke` | Zapfen, Länge und Dicke | 60, 40 |
| `zapfenrichtung` | Zapfen der Streben: `abgestirnt` oder `rechtwinklig` ([Zapfen](verbindungen.md#zapfen)). Bei beiden lässt sich das Rähm von oben aufsetzen. Wände aus älteren Zeichnungen behalten `rechtwinklig` | `abgestirnt` |
| `pins` | Durchmesser der Holznägel, `0` lässt sie weg. Wo um den Nagel weniger Holz bliebe, als er dick ist, fehlt er, und eine Meldung nennt die Stelle. Ohne Angabe bekommt ein Zapfen, in dem 20 keinen Platz hat, 16 | 20 |
| `door_sill` | Schwelle an Türen: `cut` endet daneben, `through` läuft durch | `cut` |
| `longest` | längstes Holz für Schwelle und Rähm | aus der Materialliste |
| `infill`, `infill_thickness`, `infill_inset` | Ausfachung: Material, Dicke, Rücksprung | leer, Dicke wie die Wand |
| `material` | Material der Hölzer | C24 |

Bei `fachwerköffnung` gibt es `width`, `height`, `sill` (Brüstungshöhe) und `measure`: ob `position` den Anfang, die Mitte oder das Ende meint. Mit `opening` und einer Nummer lässt sich eine vorhandene Öffnung ändern, mit `entfernen=ja` dazu verschwindet sie.

Die Vorgaben für neue Fachwerkwände lassen sich in den Einstellungen (Strg+,) auf der Seite „Fachwerk“ ändern, oder mit `fachwerküblich stielbreite=160`.

## Gut zu wissen

**Von Hand Geändertes bleibt,** solange es das Holz noch gibt, wie bei den [Wänden](waende.md). Passt eine geänderte Länge nicht mehr zu den neuen Werten, bekommt das Holz seine normale Länge, und eine Meldung nennt es. Schieben, Drehen und Kopieren nimmt die ganze Wand mit, gespiegelt sind es einzelne Hölzer. Gibt es mehrere, ein Holz der Wand wählen oder `timberwall=2` nennen. `fachwerkweg 1`<!-- frato: run --> löscht sie mit allen Hölzern.

**Ändert sich die Decke,** geht die Wand mit: Steht sie auf der Decke, bleibt ihr Fuß auf deren Oberseite. Endet sie unter einer Decke, reicht sie danach wieder bis an deren Unterseite. Es zählt, wo die Wand steht, nicht, ob `to_floor` oder eine Zahl getippt wurde. Öffnungen, Stiele und Riegel mit festen Maßen bleiben, wo sie sind. Passen sie nicht mehr, ändert sich nichts, und die Meldung nennt den Grund. Mit `anheben=nein` am Befehl für Wand oder Decke bleibt die Fachwerkwand, wie sie ist.

**Decken und Dächer** stehen nicht von selbst auf einer Fachwerkwand. Ihre Ecken und ihre Höhe müssen angegeben werden, siehe [decken.md](decken.md) und [waende.md](waende.md#dächer).

**Das Fenster selbst** gibt es nur in Wänden von `wand`. In der Fachwerkwand bleibt die Öffnung leer.
