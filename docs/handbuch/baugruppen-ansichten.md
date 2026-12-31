# Baugruppen, Ansichten, Schnitt und Prüfungen

Dieses Kapitel macht mit dem Binder aus [verbindungen.md](verbindungen.md) weiter. Vorhanden sind vier Binder mit 16 Hölzern. Zum Ausprobieren reicht ein Binder mit vier Hölzern und eine Kopie davon:

<!-- frato: given @binder4 -->
```
kopieren #1-4 @0;1250;0 1
```

## Gliederung

Im Reiter „Baugruppen“ steht oben die Wahl zwischen den Baugruppen und der Gliederung (`gliederung`). Die Gliederung zeigt, woraus die Zeichnung besteht: die Geschosse von unten nach oben, in jedem seine Wände, Dächer, Decken und Treppen, danach die übrigen Hölzer nach ihrer Gruppe. Eine Ebene tiefer stehen die Namen der Teile, zum Beispiel „Ständer“. Jedes Teil zählt nur einmal. Geschosse erscheinen, sobald sie einen Namen haben (`geschoss`). Bis dahin beginnt die Liste mit den Konstruktionen.

- Der Pfeil vor einer Zeile klappt sie auf und zu. Mit der Tastatur geht das mit Strg+→ und Strg+←.
- Ein Klick auf die Zeile wählt alles, was darin ist. Mit Strg kommt es zur Auswahl dazu.
- Das Auge blendet alles darin aus. Ist davon schon etwas ausgeblendet, zeigt es alles wieder. Der Rest der Zeichnung bleibt, wie er ist.
- Enter oder ein Doppelklick wählt die Teile und rückt sie ins Bild.

## Baugruppen

Eine Baugruppe fasst Hölzer zusammen, die zusammen gebaut, geliefert oder gezählt werden, zum Beispiel einen Binder. Sie hat einen Namen, eine Nummer und eine Bemerkung. Die Knöpfe stehen im Reiter „Bauteile“.

1. Die vier Hölzer des ersten Binders wählen.
2. Knopf „baugruppe“, oder eingeben:

   ```
   baugruppe #1-4 name=Binder1
   ```

3. Das Programm antwortet mit der Nummer der Baugruppe (hier 1).
4. Die zweite Baugruppe bilden:

   ```
   baugruppe #5-8 name=Binder2
   ```

Name, Bemerkung und Mitglieder lassen sich mit den Befehlen aus der Tabelle unten ändern:

```
baugruppendaten 1 bemerkung=Prüfstatik
herausnehmen #4
aufnehmen 1 #4
baugruppeganz 1
```

Viele Baugruppen auf einmal bildet `baugruppennach`, je Gruppe, Untergruppe oder Geschoss eine, benannt nach ihr. Mit `berührung` gehört zusammen, was sich berührt oder verbunden ist. So werden aus einer Reihe loser Binder so viele Baugruppen, wie es Binder sind:

<!-- frato: drawing zug expect 1 "2 Baugruppen gebildet" given @binder4 | kopieren #1-4 @0;1250;0 1 -->
```
baugruppennach berührung alle Binder
```

Was schon genau eine Baugruppe ist, bleibt. Hölzer ohne Gruppe oder ohne Nachbarn lässt der Befehl aus und sagt, wie viele es sind.

<!-- frato: drawing main -->

Baugruppen lassen sich schachteln. Kommt eine fertige Baugruppe in eine neue, wird sie deren Teil.

<!-- frato: pattern -->
| Befehl | Wirkung |
|---|---|
| `baugruppe` | bildet eine Baugruppe. Werte: `name`, `comment`, `joined` (gemeinsam bewegen, Vorgabe nein) |
| `baugruppennach` | bildet viele Baugruppen in einem Zug, je `gruppe`, `untergruppe`, `geschoss` oder nach `berührung` |
| `aufnehmen` | nimmt gewählte Hölzer in eine Baugruppe auf (`assembly`). Gehört ein Holz schon zu einer anderen, muss es dort erst heraus. |
| `herausnehmen` | nimmt gewählte Hölzer aus ihrer Baugruppe. Eine leere Baugruppe verschwindet. |
| `auflösen` | löst eine Baugruppe auf. Die Hölzer bleiben und gehen an die übergeordnete. Ohne Nummer gilt die Baugruppe der gewählten Hölzer; ohne Auswahl fragt das Programm nach der Nummer. |
| `baugruppendaten` | ändert Name, Nummer, Text davor (`prefix`), Bemerkung, Koppelung: `baugruppendaten 1 bemerkung=Prüfstatik` |
| `baugruppeganz` | wählt alle Hölzer einer Baugruppe. Von gewählten Hölzern aus nimmt es ihre Baugruppe, und beim zweiten Mal die nächsthöhere. |

### Mehrere gleiche Baugruppen ändern

Steht ein Binder fünfmal im Dach, genügt es, einen davon zu ändern und die anderen nachziehen zu lassen. Knopf „angleichen“ hinter „mehr“. Zuerst wird ein Holz der geänderten Baugruppe genannt, das noch liegt wie vorher, dann dasselbe Holz in den anderen:

<!-- frato: drawing gleich given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
<!-- frato: expect 1 elements=8 -->
```
angleichen #1 #5
```

Die Hölzer und Verbindungen der zweiten Baugruppe werden durch Kopien der ersten ersetzt und bekommen neue Nummern. Name, Nummer und Bemerkung jeder Baugruppe bleiben, ebenso Gruppe und Geschoss ihrer Hölzer. Werden die anderen Hölzer weggelassen, gilt der Befehl allen Baugruppen gleichen Namens; das genannte Holz darf dann in jeder nur einmal vorkommen. Fällt dabei eine Verbindung mit einem Holz außerhalb weg, sagt es eine Meldung. Eine Baugruppe, in der nichts so liegt wie in der geänderten, und Teile von Wänden, Decken und Dächern lehnt das Programm ab.

<!-- frato: drawing main -->

### Baugruppen nummerieren

```
baugruppennummern start=1
```

Allein getippt fragt der Befehl nach dem Start, und Enter auf dem leeren Feld nimmt für alle Fragen die Vorgabe. Baugruppen aus gleichen Teilen in gleicher Lage zueinander bekommen dieselbe Nummer, auch wenn eine gedreht steht, etwa der gleiche Binder im Haupthaus und im Anbau. Ein Spiegelbild bekommt eine andere. Nummern, die noch stimmen, bleiben. Mit `start=10` beginnt die Zählung bei 10. Im Beispiel haben beide Binder die Nummer 1.

**Elemente von Wänden, Decken und Dächern** haben je eine eigene Nummer und behalten sie. `baugruppennummern` lässt sie in Ruhe und gibt anderen Baugruppen keine Nummer, die ein Element hat. Wie Elemente neu nummeriert werden, steht unter [Elemente am Kran](kran.md#die-nummer-eines-elements).

**Eigene Nummern für Binder, Wände und so weiter:** Mit `name` werden nur Baugruppen dieses Namens nummeriert, `*` steht für beliebigen Text. `prefix` setzt einen Text vor die Nummer. So bekommen die beiden gleichen Binder die Nummer B101, der nächste anders gebaute bekäme B102:

<!-- frato: drawing nummern given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
```
baugruppennummern 101 name=Binder* prefix=B
baugruppendaten 1 prefix=T-
baugruppendaten 1 prefix=""
```

<!-- frato: drawing main -->

Jeder Text zählt für sich, es kann also B1 und W1 geben. Er hat höchstens zehn Zeichen und am Ende keine Ziffer. Was nicht nummeriert wird, behält seine Nummer. Die Nummer steht mit dem Text davor in der Baugruppenliste, auf den Blättern und im Fenster. Elemente bekommen keinen Text, denn sie werden zusammen durchgezählt.

**Passt die Nummer noch?** Wird ein Binder geändert, behält er seine Nummer, bis neu nummeriert wird. `prüfen` mit `baugruppen` zeigt, welche Baugruppen unter einer Nummer nicht mehr gleich sind, und welche gleichen verschiedene Nummern haben:

<!-- frato: drawing passt expect 3 "1 Problem mit den Nummern" given @binder4 | kopieren #1-4 @0;1250;0 1 | baugruppe #1-4 name=Binder1 | baugruppe #5-8 name=Binder2 -->
```
baugruppennummern start=1
löschen #8
prüfen baugruppen
```

<!-- frato: drawing main -->

Im Reiter „Funde“ steht, was am zweiten Binder anders ist: ein Holz fehlt, ist zu viel, liegt so viele Millimeter woanders oder ist ein anderes, zum Beispiel länger. Ein Klick wählt diese Hölzer. Für eine einzelne Baugruppe gibt es im Reiter „Baugruppen“ den Knopf „Nummer prüfen“.

### Baugruppenliste

```
baugruppenliste g.csv
```

Die Datei ist eine CSV-Datei mit Semikolon und Dezimalkomma. Sie öffnet in Excel und jedem ähnlichen Programm. Endet der Name auf `.xlsx`, entsteht eine Excel-Datei. Beim Binder:

| Nummer | Name | Bemerkung | Ebene | Teile | Inhalt | Volumen [m3] | Gewicht [kg] |
|---|---|---|---|---|---|---|---|
| 1 | Binder1 | Prüfstatik | 0 | 4 | 1x Hängepfosten; 2x Sparren; 1x Zerrbalken | 0,276697 | 116,2 |
| 1 | Binder2 | | 0 | 4 | 1x Hängepfosten; 2x Sparren; 1x Zerrbalken | 0,276697 | 116,2 |
| | | | | 8 | | 0,553395 | 232,4 |

Die Summe zählt nur die äußersten Baugruppen. Das Volumen kommt aus dem Körper nach den Schnitten. Das Gewicht zählt die Teile, deren Dichte bekannt ist. Wie viele fehlen, steht unter „Ohne Gewicht“.

### Koppeln

Gekoppelte Hölzer werden gemeinsam verschoben, kopiert, gedreht, gespiegelt, geteilt und gewählt. Sie sind eine Baugruppe, bei der „gemeinsam bewegen“ eingeschaltet ist.

<!-- frato: pattern -->
| Befehl | Wirkung |
|---|---|
| `koppeln` | koppelt die gewählten Hölzer. Das Programm nennt die Nummer der Baugruppe, die dabei entsteht. |
| `entkoppeln` | hebt die Koppelung der äußersten gekoppelten Baugruppe auf. Hat sie weder Namen noch Nummer noch Bemerkung, verschwindet sie. |
| `koppelmodus on=nein` | schaltet aus, dass gekoppelte Hölzer als eines gelten. Dann lässt sich ein einzelnes Holz anfassen. `on=ja` schaltet wieder ein. |

Beispiel: Binder 1 und 2 koppeln, einen Binder wieder lösen, die Koppelung des anderen auflösen. Die gekoppelten Baugruppen bekommen die Nummern 3 und 4.

```
koppeln #1-4
koppeln #5-8
koppelmodus on=nein
koppelmodus on=ja
entkoppeln #5
auflösen baugruppe=3
```

Der Koppelmodus gilt bis zum Beenden des Programms. Er steht nicht in der Datei, und Strg+Z ändert ihn nicht. Löschen, Attribute, Verbindungen und Länge ändern wirken immer nur auf die genannten Hölzer.

Werden Hölzer gekoppelt, die schon in einer Baugruppe sind, legt das Programm eine neue gekoppelte Baugruppe darum. Die alte bleibt darin.

## Gemerkte Ansichten

Eine gemerkte Ansicht speichert, was gezeigt wird, unter einem Namen. Später holt ein Befehl sie zurück.

1. Ausblenden, was nicht zu sehen sein soll, oder einen Filter wählen.
2. Knopf „ansichtmerken“. Ohne weitere Angaben merkt der Name die aktuelle Ansicht. Ein Filter lässt sich unter „mehr“ wählen, oder eingeben:

   ```
   ansichtmerken Nur1 merken=assembly text=Binder1
   ```

3. Zurückholen:

   ```
   ansichtholen Nur1
   ```

   Binder2 verschwindet, Binder1 bleibt. Sind noch Teile von Binder2 gewählt, „Nur1“ ein zweites Mal aufrufen.

4. Anders nennen und löschen:

   ```
   ansichtumbenennen Nur1 Vorn
   ansichtverwerfen Vorn
   ```

   Die Hölzer bleiben, wie sie sind. Strg+Z holt die Ansicht zurück.

Der Name muss nicht getippt werden: Nach `ansichtholen` und `ansichtverwerfen` allein stehen die gemerkten Ansichten zur Wahl. Ein Klick oder die Pfeiltasten und Enter nehmen eine. Beim Löschen ist die Ansicht vorgeschlagen, die gerade gezeigt wird.

Sobald es gemerkte Ansichten gibt, steht unter dem Modell für jede ein Reiter. Ein Klick holt sie zurück, auch die markierte, wenn die Kamera inzwischen bewegt wurde. Was keinen Platz hat, zählt der letzte Reiter, zum Beispiel „+ 4“. Er öffnet die Liste der Ansichten. Mit einem Rechtsklick auf den Reiter lässt sich die Ansicht umbenennen, neu merken oder löschen. In den Einstellungen unter „Allgemein“ lassen sich die Reiter abschalten. Gibt es Pläne in der Zeichnung, bleibt die Zeile mit ihnen stehen, siehe [zeichnungen.md](zeichnungen.md#einen-plan-im-fenster-bearbeiten).

**Gewählte Teile bleiben sichtbar:** Beim Wechsel der Ansicht im Fenster bleiben die gewählten Teile eingeblendet und gewählt, auch wenn die neue Ansicht sie nicht zeigt. Die Meldung sagt es: „3 gewählte Teile bleiben eingeblendet.“ Hat die Ansicht einen Schnitt, kann er sie trotzdem wegschneiden.

Ein zweiter Klick auf dieselbe Ansicht blendet diese Teile aus, sie steht dann allein da. Das gilt, solange nichts anderes ein- oder ausgeblendet wurde. Nach „Alles zeigen“ oder „Ausblenden“ ist der nächste Klick wieder ein erster, und die gewählten Teile bleiben. Wurde vor dem Wechsel Esc gedrückt, bleibt keines.

Die gemerkte Ansicht ändert sich dadurch nicht. Pläne, Blätter und Listen der sichtbaren Teile lassen die fremden Teile weg, auch wenn sie nicht mehr gewählt sind, und beim nächsten Öffnen der Datei sind sie ausgeblendet. Sollen sie auf den Plan, vor dem Anlegen alles wählen, was darauf soll. Wird die Ansicht neu gemerkt, sagt die Meldung, wie viele Teile dazukommen und wie viele herausfallen.

Mit `by` wird bestimmt, was die Ansicht merkt:

| `by` | merkt | `text` |
|---|---|---|
| `hidden` (Vorgabe) | was jetzt ausgeblendet ist | nicht nötig |
| `name` | Hölzer mit diesem Namen | der Name |
| `group` | Hölzer dieser Gruppe | der Gruppenname, z. B. `"Binder 1"` |
| `storey` | Hölzer dieses Geschosses | z. B. `EG`, siehe [waende.md](waende.md) |
| `material` | Hölzer dieses Materials | z. B. `C24` |
| `assembly` | Hölzer dieser Baugruppe samt ihren Unterbaugruppen | Name oder Nummer |
| `all` | Hölzer, auf die alles passt | z. B. `"geschoss=EG; material=C24"` |
| `any` | Hölzer, auf die eines davon passt | ebenso |

**Mehrere Merkmale:** Sie werden mit `;` verbunden. Möglich sind `name`, `gruppe`, `geschoss`, `material` und `baugruppe`.

```
ansichtmerken Sparrenholz merken=all text="name=Sparren; material=C24"
```

Wird ein Merkmal zweimal genannt, genügt bei `all` einer der beiden Werte: `"geschoss=EG; geschoss=OG; material=C24"` zeigt das C24 beider Geschosse.

Groß- und Kleinschreibung zählen nicht. Eine Ansicht gleichen Namens wird ersetzt. Im Fenster merkt die Ansicht auch Kamera und Darstellung.

**Ansichten je Baugruppe, Geschoss, Gruppe, Name oder Material:** `ansichtenje` legt für jeden Wert, den die Hölzer haben, eine Ansicht an, bei Baugruppen für jeden Namen der äußersten. Ansichten, die es schon gibt, bleiben, wie sie sind.

```
ansichtenje assembly
ansichtholen Binder1
ansichtholen Binder2 wie=dazu
```

`mode=dazu` zeigt die Ansicht zusätzlich zu dem, was schon zu sehen ist, und lässt die Kamera stehen. `mode=kamera` holt nur die Kamera. In der Liste „Ansichten“ sind das die Knöpfe „Dazu“ und „Nur Kamera“.

Ausblenden und Einblenden nimmt Strg+Z nicht zurück. Ist alles ausgeblendet, hilft `zeigen alle`<!-- frato: pattern --> oder der Knopf „einblenden“.

Die Ansichten stehen auch im Reiter „Ansichten“ der Listen (F4). Eine Stückliste oder ein Zuschnittplan lässt sich auf eine Ansicht beschränken, siehe [listen.md](listen.md).

## Blickrichtung

Links in der Gruppe „Sicht“ stehen `vorne`, `rechts`, `oben` und `schräg`, unter „mehr“ auch `hinten`, `links` und `unten`. Von einer Seite erscheint das Modell parallel, wie auf einer Zeichnung. Mit `schräg` ist es wieder wie vorher. Ist das nicht gewünscht, in den Einstellungen unter „Seitenansichten“ die Antwort „wie eingestellt“ wählen. `parallel` (F5) wechselt jederzeit von Hand: parallel zum Vergleichen von Richtungen, denn gleich gerichtete Hölzer liegen auch im Bild gleich, Perspektive zum Anschauen.

Schneller geht es am Achsenkreuz unten links: Ein Klick auf X zeigt das Modell von rechts, auf Y von hinten, auf Z von oben, und ein Klick in die Mitte wieder schräg. Was gewählt ist, bleibt gewählt. Fragt ein Befehl gerade nach einer Richtung oder einem Punkt, beantwortet das Achsenkreuz diese Frage und die Ansicht bleibt.

Drehen und zoomen geht auch mit einer Zeile:

| Eingabe | Wirkung |
|---|---|
| `blick 30 20` | von vorne, 30 Grad nach rechts gedreht und 20 Grad von oben |
| `blick 90 0` | genau von rechts, auf Augenhöhe |
| `blick zoom=2` | alles doppelt so groß, `zoom=0,5` halb so groß |
| `blick at=0;0;2500 zoom=4` | dieser Punkt in der Mitte und viermal so groß |

### Durch das Modell gehen

`standort` stellt den Blick ins Modell: auf einen Punkt des Bodens, die Augen 1650 mm darüber, der Blick waagerecht.

| Eingabe | Taste | Wirkung |
|---|---|---|
| `standort at=0;-5000;0 toward=0;0;0` | | 5 m vor dem Nullpunkt stehen und zu ihm blicken |
| `standort eye=1200` | | am jetzigen Standort, mit den Augen 1200 mm über dem Boden |
| `vorgehen` | Alt+Umschalt+↑ | ein Schritt von 500 mm in Blickrichtung |
| `zurückgehen` | Alt+Umschalt+↓ | ein Schritt zurück, der Blick bleibt |
| `linksblicken` | Alt+Umschalt+← | dreht den Kopf um 15 Grad nach links |
| `rechtsblicken` | Alt+Umschalt+→ | dreht den Kopf um 15 Grad nach rechts |

Bei gedrückt gehaltener Taste geht oder dreht es weiter. Ohne `at` gilt als Boden die Höhe 0; für ein Obergeschoss einen Punkt auf dessen Boden angeben oder anklicken. Gehen ist nur in Perspektive möglich, `standort` schaltet sie ein. Wände sind dabei kein Hindernis. Mit `alles` erscheint wieder das ganze Modell.

## Schnittansicht

Die Schnittansicht nimmt weg, was vor einer Ebene liegt, und gibt den Blick in das Modell frei. Weggenommenes lässt sich weder anklicken noch fangen. Die Schnittansicht ändert das Modell nicht.

Die Schnittfläche zeigt, was geschnitten ist. Pläne zeigen dasselbe in Schwarz und mit weniger Linien, quer geschnittenes Holz dort mit geraden schrägen Linien:

| Material | Schnittfläche |
|---|---|
| Vollholz, quer geschnitten | schräge Linien, gebogen wie Jahresringe |
| Vollholz, längs geschnitten | Linien in Faserrichtung, jede zweite unterbrochen |
| Brettschichtholz | dasselbe je Lamelle, die Schräge wechselt von Lamelle zu Lamelle |
| Holzwerkstoffplatte | kurze Striche quer durch die Platte |
| Gipsplatte | Punkte |
| Dämmstoff | eine Welle |
| Beton, Mauerwerk, Estrich, Putz | schräge Linien, abwechselnd voll und unterbrochen |
| Stahl | schräge Doppellinien, dünnes Blech dunkel gefüllt |
| Glas | Gruppen aus drei kurzen Strichen |
| Belag | gekreuzte Linien |
| Folie | dunkel gefüllt |

Welches Muster ein Material hat, bestimmt seine Art, siehe [Materialien](materialien.md). Ist eine Fläche auf dem Bildschirm zu schmal für ein Muster, bleibt nur ihre Farbe.

Die Knöpfe stehen links in der Gruppe „Schnitt“:

| Knopf | Befehl | Taste | Wirkung |
|---|---|---|---|
| Schnittansicht | `schnittebene` | F8 | nimmt weg, was vor der Arbeitsebene liegt. Ohne Arbeitsebene nimmt das Programm eine lot- oder waagerechte Ebene durch den zuletzt angeklickten Punkt. |
| schnittkasten | `schnittkasten` | | lässt nur stehen, was in einem Kasten um die ausgewählten Hölzer liegt |
| einwärts | `einwärts` | Alt+Bild ab | schiebt den Schnitt 50 mm vom Betrachter weg |
| auswärts | `auswärts` | Alt+Bild auf | schiebt den Schnitt 50 mm auf den Betrachter zu |
| gegenseite | `gegenseite` | | zeigt, was weg war, und nimmt den Rest weg |
| achsschnitt | `achsschnitt B` | | schneidet lotrecht entlang der Achse B eines Achsrasters |
| scheibe | `scheibe 500` | | lässt hinter der Ebene nur 500 mm stehen |
| ungeschnitten | `ungeschnitten` | Umschalt+F8 | zeigt wieder alles |

Solange der Schnitt an ist, steht oben links in der Ansicht „Schnittansicht an“ und die Taste, die ihn aufhebt. Der Pfeil in der Ansicht verschiebt die Ebene mit der Maus. Die Punkte, an denen die Ebene durch Kanten geht, sind Fangpunkte. Hilfslinien werden mitgeschnitten.

**Schnitt an einer Achse:** `achsschnitt B depth=500` macht Schnitt und Scheibe in einem. Gibt es die Achse in mehreren Rastern, gibt `aid=4` an, welches gemeint ist. Wie ein Achsraster gezeichnet wird, steht unter [Hilfen](konstruieren.md#hilfen).

**Scheibe:** Ist noch kein Schnitt da, macht `scheibe` erst einen. Der Pfeil, `einwärts` und `auswärts` verschieben die ganze Scheibe. `scheibe whole=ja` zeigt hinter der Ebene wieder alles.

Die Schnittansicht ändert nur, was zu sehen ist. An den Hölzern und in Listen ändert sie nichts. Nur „ansichtsplan“ übernimmt den Schnitt aufs Blatt.

### Schnittkasten

Damit lässt sich ein Knoten oder ein Raum mitten im fertigen Haus ansehen. Die Hölzer auswählen und `schnittkasten` eingeben. Der Kasten ist auf jeder Seite 200 mm größer als die Hölzer, mit `schnittkasten 500` sind es 500 mm. Ein negativer Rand schneidet in die Hölzer hinein. Ohne Auswahl liegt der Kasten um alles Sichtbare. Der Pfeil, `einwärts` und `auswärts` verschieben nur die Vorderseite, `gegenseite` macht die Rückseite zur Vorderseite. `ungeschnitten` nimmt den Kasten weg.

## Darstellung

Das Modell lässt sich auf vier Arten zeigen. Links in der Gruppe „Darstellung“ hat jede ihren Knopf. Der Strich unter dem Knopf zeigt, welche gerade an ist.

![Ein Carport in den vier Darstellungen, die Hölzer haben eigene Farben](bilder/darstellung.png)

| Darstellung | Befehl | Was zu sehen ist |
|---|---|---|
| Drahtmodell | `drahtmodell` | alle Kanten, auch die hinteren |
| Drahtmodell ohne verdeckte Linien | `sichtkanten` | nur die Kanten, die nichts verdeckt |
| Körper in Farbe | `farbig` | geschlossene Körper, jeder in seiner Farbe |
| Körper mit Material | `textur` | geschlossene Körper mit Maserung oder Struktur. So beginnt das Programm. |

Alt+W geht reihum durch alle vier. Oben links in der Ansicht stehen dann kurz die vier Namen, und der aktuelle ist gelb. Das Programm merkt sich die letzte Darstellung bis zum nächsten Start.

Hat ein Teil keine eigene Farbe und sein Name auch keine, bekommt es bei „Körper in Farbe“ und in den Drahtmodellen eine ruhige Farbe für sein Material: Vollholz ist strohgelb, Brettschichtholz aprikosenfarben, OSB grün, Gips hellblau, Stahl blau. So ist auf einen Blick zu sehen, was woraus ist. Eine selbst in die [Liste der Materialien](materialien.md) geschriebene Farbe bleibt.

Im Drahtmodell haben die Linien die Farbe des Bauteils. Sehr helle Farben zeigt das Programm auf hellem Grund dunkler, sehr dunkle auf dunklem Grund heller, damit sie lesbar bleiben.

Dazu gibt es zwei Zusätze:

| Eingabe | Wirkung |
|---|---|
| `bild edges=nein` | Körper ohne Linien an den Kanten. `edges=ja` holt sie zurück. |
| `bild hidden=ja` | verdeckte Kanten gestrichelt statt gar nicht, im Drahtmodell ohne verdeckte Linien und im Strichbild |

Für Bilder zeigt `strichbild` (Alt+Umschalt+D) dunkle Linien auf weißem Papier. Derselbe Befehl noch einmal geht zurück.

## Farben der Achsen

Rot, Grün und Blau stehen für X, Y und Z, wie in den meisten Programmen. Wer Rot und Grün schlecht unterscheiden kann, nimmt Grün, Gelb und Blau oder drei eigene Farben. Das geht auch in den Einstellungen (Strg+,) unter „Darstellung“.

| Eingabe | Wirkung |
|---|---|
| `achsfarben grün` | X grün, Y gelb, Z blau |
| `achsfarben üblich` | X rot, Y grün, Z blau. So beginnt das Programm. |
| `achsfarben x=orange y=weiß z=blau` | eigene Farben, mit Namen oder als `#ff8800` |

Eine Farbe, die auf dem Grund kaum zu sehen wäre, zeigt das Programm von selbst dunkler oder heller. Die Buchstaben X, Y und Z stehen am Achsenkreuz unten links, am Nullpunkt und neben dem Zeiger, solange ein Punkt auf einer Achse gehalten wird. Dann hat auch die Linie zum Punkt die Farbe der Achse. Reicht eine Achse am Nullpunkt aus dem Bild, steht ihr Buchstabe am Rand.

**Achsen am gewählten Teil.** Ist ein Holz gewählt, zeigen drei gestrichelte Pfeile an seinem Anfang, wohin seine Länge (L, gelb), Breite (B, blau) und Höhe (H, grün) laufen. Dieselben Buchstaben werden beim [Schieben](konstruieren.md#schieben), Strecken und Spiegeln getippt. Bei mehreren Hölzern erscheinen die Pfeile einmal, wenn alle gleich ausgerichtet sind, auch wenn eins um 180° gedreht ist. Sie stehen dann an dem Holz, das `l`, `b` und `h` meinen. `teilachsen` schaltet die Pfeile aus und wieder ein.

## Hölzer beschriften

`beschriften` schreibt an jedes sichtbare Holz ein paar Worte aus seinen Angaben, zum Beispiel Nummer und Name:

<!-- frato: run -->
```
beschriften "{nummer} {name}"
beschriften "{name} {breite}x{höhe}" selected=ja
beschriften ""
```

In den Klammern stehen dieselben Wörter wie bei den [Feldern, die sich selbst füllen](listen.md): `name`, `gruppe`, `untergruppe`, `geschoss`, `material`, `bemerkung`, `breite`, `höhe`, `nummer`, `bestellnummer` und die eigenen Felder. Mit `selected=ja` haben nur die gewählten Hölzer eine Beschriftung. Mit leerem Text verschwinden alle wieder.

Eine Beschriftung ist immer aktuell und bleibt beim Herangehen gleich groß. Sieht ein Holz kürzer aus als sein Text, bleibt es ohne, bis die Ansicht näher ist. Was vor einem Holz steht, verdeckt auch dessen Beschriftung. Die Einstellung gilt für die ganze Zeichnung und wird mit ihr gespeichert.

## Schön oder einfach

Das Modell bekommt dunklere Ecken, wo Hölzer aneinanderstoßen, und einen weichen Schatten am Boden. So ist leichter zu sehen, was vorn und was hinten liegt. Dazu zeigt es, woraus ein Teil ist: Balken haben Maserung in Längsrichtung und Jahrringe am Hirnholz, OSB hat Späne, Mineralwolle liegt in weichen Lagen, Mauerwerk hat Schichten mit Fugen, Sperrholz an der Kante Furnierlagen. Beton ist leicht wolkig, Gipsplatten sind fast glatt, Stahl ist es ganz. So ist auch zu erkennen, wie ein Holz liegt. Einem langsamen Rechner ist das zu viel. Der Befehl `bild` (Gruppe „Sicht“, unter „mehr“) stellt es ein. Bis Version 0.2.0 hieß er `darstellung`, und das Wort geht weiterhin.

| Eingabe | Wirkung |
|---|---|
| `bild schön` | dunklere Ecken, Schatten am Boden und Maserung. So beginnt das Programm. |
| `bild einfach` | alles weg. Das Modell dreht sich so am schnellsten. |
| `bild corners=nein` | nur die dunkleren Ecken weg. Sie kosten am meisten Zeit. `corners=ja` holt sie zurück. |
| `bild ground=nein` | nur den Schatten am Boden weg |
| `bild grain=20` | schwächere Maserung. 0 heißt keine, 50 ist üblich, 100 ist die stärkste. |

Ohne Angabe fragt der Befehl nach dem Bild. Bei „einzeln“ fragt er danach nach den Ecken, nach dem Schatten, nach der Maserung und nach den Kanten.

Muster und Farbe richten sich nach dem Material des Teils. Erkannt werden zum Beispiel KVH, BSH, Lärche, Eiche, OSB, Gips, Holzfaser, Brettsperrholz, Beton und Stahl. Was das Programm nicht kennt, zeigt es als Holz. Ein Teil ohne Material sieht aus wie Fichte.

Merkt das Programm beim Drehen, dass der Rechner zu langsam zeichnet, stellt es einmal selbst auf „einfach“ und sagt es. Selbst Gewähltes ändert es nie. Die Wahl gilt für alle Zeichnungen und bleibt bis zum nächsten Start. Am Modell, an Listen und an Plänen ändert sie nichts, und rückgängig machen lässt sie sich nur mit demselben Befehl.

Die Maserung ist nur bei „Körper mit Material“ zu sehen. In den Drahtmodellen und im Strichbild gibt es auch keine dunkleren Ecken und keinen Schatten.

## Prüfungen

### Kollisionen

Der Befehl `kollision` sucht Fehler im Modell. Er ändert nichts. Bei einem großen Haus dauert das ein paar Sekunden; so lange lässt sich weiterarbeiten, die Funde erscheinen von selbst. Wird dabei die Zeichnung geändert, prüft das Programm sie noch einmal. Mit Esc oder „Abbrechen“ neben „Wird geprüft …“ endet die Prüfung; die Liste bleibt dann leer.

```
kollision
```

Beim fertigen Binder meldet das Programm „Nichts gefunden.“ Wird der Zerrbalken um 50 mm nach oben geschoben (`schieben #1 @0;0;50`<!-- frato: pattern -->), findet das Programm zwei Warnungen: „Verbindung #1: Die Kerve ist 86,7 mm tief, erlaubt sind 60,0 mm.“ und dasselbe für die Verbindung 2. Nichts überschneidet sich, denn die Kerven gehen mit. Mit `zurück` ist alles wieder gut.

Solange die Hölzer noch nicht verbunden sind, stecken sie ineinander. Bei einer Prüfung der vier Hölzer des Binders vor der ersten Kerve sieht ein Fund so aus: „Holz #1 Zerrbalken und Holz #2 Sparren überschneiden sich: Der gemeinsame Körper hat 173,6 cm³, etwa 87 x 80 x 50 mm.“ Darüber steht die Zahl der Funde: „5 Fehler, 0 Warnungen, 0 Hinweise.“

Ist etwas gewählt, sieht der Befehl nur danach. Dann steht dahinter, wie viel er geprüft hat: „Nur das Gewählte ist geprüft: 3 von 57 Teilen. Die übrigen nicht.“ Mit `kollision alle`<!-- frato: run --> wird alles geprüft.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `elements` | welche Hölzer | Auswahl, sonst alle |
| `find` | was gesucht wird | alles |
| `limit` | Überschneidungen bis zu dieser Größe in mm³ zählen nicht, ebenso solche unter 0,05 mm Tiefe | 1 |
| `shortest` | kürzester Balken, kürzere sind ein Fund | 50 mm |
| `select` | gefundene Hölzer auswählen | nein |

`find` kennt: `overlap` Überschneidungen, `double` doppelte Teile, `inside` Teile in anderen Teilen, `unfit` Verbindungen, die nicht mehr passen, `joint` Verbindungen mit Problemen, `element_screws` Elemente, die nach der Regel ohne Schrauben bleiben, `build` nicht herstellbare Teile, `apart` Hölzer, die ihre Verbindungen in Stücke schneiden, `short` sehr kurze Teile, `headroom` zu wenig Kopfhöhe über Treppen, `opening` Türen und Fenster, in denen eine andere Wand oder ein Holz steht oder weniger als 100 davor, `through` Wände, die aus dem Dach ragen, `above` Dächer und Decken, die über einer niedriger gemachten Wand stehen, und Fußpfetten, unter denen keine Wand mehr trägt, `storey_lap` Geschossstöße, an denen die inneren Platten nicht überstehen können, `sheathing` Hinweise zur Befestigung von Platten, `room_gaps` Lücken an Räumen, `attributes` fehlender Name oder fehlendes Material.

Verbindungen gehen beim Schieben eines Holzes mit. Wird eine Kerve oder Ausklinkung dabei so tief, dass vom Holz weniger als die Hälfte bleibt, steht das sofort unter den Meldungen, mit Tiefe und Holzstärke. `kollision`<!-- frato: run --> nennt sie, bis sie wieder passt: „Verbindung #2: 104,0 mm tief in 180,0 mm Holz, dort bleibt weniger als die Hälfte.“ Dasselbe gilt für Hölzer, die sich nicht mehr berühren. Wird eine Kerve von Anfang an so tief gezeichnet, sagt es das Programm einmal und meldet sie danach nicht mehr.

Schneidet eine Ausklinkung oder ein anderer Schnitt ein Holz ganz durch, heißt der Fund: „Holz #1 Rähm wird in 2 Stücke zerschnitten, 1000 und 2900 mm lang. Das macht Verbindung #3 (Ausklinkung).“ Dann die Verbindung lösen oder den Schnitt flacher machen.

Die Funde stehen im Reiter „Funde“ der Listen (F4). Mit `select=ja` werden die betroffenen Hölzer gleich gewählt.

### Nummern prüfen

`prüfen` prüft die Positionsnummern. Es steht in [listen.md](listen.md).

### Blätter prüfen

`blattprüfung` sagt, ob gedruckte Einzelteilblätter noch stimmen. Siehe [zeichnungen.md](zeichnungen.md).
