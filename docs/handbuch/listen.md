# Namen, Nummern, Listen

Die Knöpfe stehen im Reiter „Auswerten“ der Werkzeuge: Gruppen „Ausgeben“, „Nummern“, „Prüfen“, „Listen“ und „Zeichnungen“. Unter „Ausgeben“ steht, was am häufigsten gedruckt oder verschickt wird: Holzliste, Bestellliste, Einzelteilblätter, Pläne und die BTLx-Datei. Die Listen selbst zeigt der Schalter „Listen“ in der Titelleiste oder F4.

Dieses Kapitel macht mit dem Binder aus [verbindungen.md](verbindungen.md) weiter. Es sind vier Binder, 16 Hölzer, in der Gruppe „Binder 1“.

## Positionsnummern vergeben

Gleiche Teile bekommen dieselbe Nummer. Gleich sind Teile, wenn Name, Material, Rohling und Bearbeitung gleich sind, gemessen im eigenen Maßsystem des Teils. Eine halbe Drehung um eine Achse darf dazwischen liegen. Die beiden Sparren eines Binders sind gleich, ebenso alle acht Sparren der vier Binder.

1. Knopf „nummern“, oder tippen:

   <!-- frato: given @binder -->
   ```
   nummern zweck=production
   ```

   Wird nur `nummern`<!-- frato: pattern --> getippt, fragt die Befehlszeile nach den Werten, die weiter unten stehen. Noch einmal Enter nimmt für alle die Vorgabe.

2. Das Programm gibt jeder Sorte eine Nummer. Beim Binder entstehen drei Positionen:

   | Nr. | Anzahl | Name | Querschnitt | Länge |
   |---|---|---|---|---|
   | 1 | 8 | Sparren | 80 × 180 | 4000,0 |
   | 2 | 4 | Hängepfosten | 100 × 100 | 1742,1 |
   | 3 | 4 | Zerrbalken | 120 × 200 | 6000,0 |

   Die Länge ist die des fertigen Teils, gemessen längs seiner Achse vom ersten bis zum letzten Punkt. Der Hängepfosten ist 1750 lang gezeichnet. Unten kommt der Zapfen mit 60 dazu, oben schneiden ihn die beiden Sparren auf eine Spitze zu und nehmen 67,9 weg. Es bleiben 1742,1. Ein Balken, der 5000 lang gezeichnet und bei 4000 gerade abgeschnitten ist, steht mit 4000 in der Liste. Endet er schräg, zählt die längste Stelle. Bei Platten steht das gezeichnete Maß.

3. Die Positionsnummern stehen in den Eigenschaften und in den Listen.

Die Werte des Befehls:

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `zweck` | `production` Produktion (Zeichnung, Abbund) oder `order` Bestellung (Holz kaufen) | `production` |
| `erste_nummer` | erste Nummer | 1 |
| `behalten` | Nummern behalten, die noch stimmen | ja |
| `nach` | in welcher Reihenfolge neue Nummern vergeben werden: `group` Gruppe, dann Querschnitt und Länge, `name`, `material`, `section`, `position` (Lage in der Zeichnung: X, dann Y, dann Z), `id` (Reihenfolge des Zeichnens), `assembly` (Baugruppe, darin wie `group`) | `group` |
| `platz` | Platz für jede Baugruppe, nur mit `nach=assembly` | keiner |
| `teile` | `all` alle Teile, `visible` nur die sichtbaren, `selected` nur die gewählten | alle |
| `geschoss`, `ansicht` | nur dieses Geschoss, nur diese gemerkte Ansicht | keins |
| `einzeln` | jedem Teil eine eigene Nummer, auch gleichen | nein |
| `lückenlos` | neue Nummern am Stück, im ersten Bereich, in dem so viele frei sind | nein |

Mit `behalten=ja` bleibt eine Nummer, die noch stimmt, auch wenn `erste_nummer` etwas anderes sagt. Neue Teile bekommen die niedrigste freie Nummer ab `erste_nummer`. Mit `behalten=nein` werden alle Nummern neu vergeben, außer denen von Hand. Da frei gewordene Nummern wieder vergeben werden, nach einer Bestellung die Nummern gelöschter Teile von Hand mit der Bestellung abgleichen.

**Nach Baugruppen:** Mit `nach=assembly` kommen zuerst die Teile der Baugruppe 1, dann die der Baugruppe 2 und so weiter, am Ende die Teile ohne Baugruppe. Mit `platz=100` beginnt jede bei einem eigenen Hunderter. So gehören 101, 102 und 103 zum ersten Binder und 201 zu dem, was der zweite anders hat:

<!-- frato: drawing hunderter given @binder4 | baugruppe #1-4 name=Binder -->
```
nummern erste_nummer=101 behalten=nein nach=assembly platz=100
```

<!-- frato: drawing main -->

Gleiche Teile haben weiter eine Nummer, die aus der ersten Baugruppe, in der sie vorkommen. Kommt später ein Teil dazu, bekommt es die nächste freie Nummer im Hunderter seiner Baugruppe.

**Nur ein Teil der Zeichnung:** Mit `teile`, `geschoss` oder `ansicht` bekommen nur diese Teile Nummern. Alle anderen behalten, was sie haben, auch mit `behalten=nein`, und keine ihrer Nummern geht an ein Teil, das anders ist. Ein gleiches Teil ohne Nummer bekommt dieselbe wie sie. So wird nur nummeriert, was gewählt ist, am Stück ab 200. Eine Meldung nennt den Bereich:

<!-- frato: drawing auswahl given @binder4 | wählen mode=all -->
```
nummern erste_nummer=200 behalten=nein teile=selected lückenlos=ja
```

<!-- frato: drawing main -->

Mit `einzeln=ja` bekommt jedes Teil seine eigene Nummer. Eine Zeile der Stückliste ist dann ein Teil, und „prüfen“ meldet die gleichen Teile mit verschiedenen Nummern. Mit `behalten=nein` und ohne `einzeln` haben gleiche Teile wieder eine Nummer. Trägt ein gleiches Teil, das nicht gemeint ist, schon eine, behalten die gewählten also ihre alte oder bekommen seine, auch wenn `erste_nummer` angegeben ist. Eine Meldung sagt, wie viele.

Die **Bestellnummer** vergleicht Listenmaß, Material und Name und übersieht die Schnitte. Links- und Rechtsteile teilen sich also eine Bestellnummer.

### Nummern von Hand

Knopf „position“. Befehl `position Hölzer`<!-- frato: pattern -->, dazu `wie`:

| `wie` | Wirkung |
|---|---|
| `count` | zählt in der Reihenfolge hoch, in der die Hölzer angeklickt oder genannt werden (Vorgabe). Was mit einem Kasten auf einmal gewählt wird, zählt in der Reihenfolge des Zeichnens. `nummer` ist die erste Nummer, `schritt` der Schritt (1), `reihenfolge` eine Richtung, nach der die Hölzer geordnet werden |
| `hold` | alle bekommen dieselbe Nummer. Nur gleiche Teile, außer mit `trotzdem=ja` |
| `take` | übernimmt die Nummer des Holzes `von`. Nur bei gleichen Teilen, außer mit `trotzdem=ja` |
| `shift` | verschiebt die Nummern der gewählten Hölzer um `um`, mit Minus nach unten. `nummer` und `letzte` sind die erste und letzte Nummer, die verschoben wird. Hölzer mit derselben Nummer gehen mit, auch wenn sie nicht gewählt sind. Auf eine vergebene Nummer kommt sie nur mit `trotzdem=ja` |
| `clear` | nimmt die Nummern weg |

Beim Zählen kann auch eine Linie die Reihenfolge vorgeben. `anfang` und `ende` sind ihre Enden, von oben gesehen. Gezählt werden die gewählten Hölzer, die sie trifft, in der Reihenfolge, in der sie sie trifft. Für eine Wand oder einen Giebel gibt `blickrichtung` die Blickrichtung an.

Beispiel: die Nummern 2 und 3 auf 102 und 103 heben. Danach die Zerrbalken und Sparren so zählen, wie eine Linie von vorn nach hinten sie bei x = 1000 trifft. Beides wird wieder zurückgenommen.

```
position alle wie=shift nummer=2 letzte=3 um=100
zurück
position alle nummer=1 anfang=1000;-500 ende=1000;4500
zurück
```

Eine Nummer von Hand steht so in der Stückliste, wie sie vergeben wurde. `nummern` ändert sie nicht und gibt sie keinem anderen Teil. Ein gleiches Teil ohne eigene Nummer bekommt dieselbe. `wie=clear` nimmt sie weg. Danach vergibt sie wieder das Programm.

### Nummern prüfen

Knopf „prüfen“. Befehl `prüfen`. Das Programm sagt, welche Teile unter einer Nummer nicht gleich sind, und welche gleichen Teile verschiedene Nummern tragen. Es nennt ein Bezugsteil und sagt in Worten, wie die anderen abweichen: Länge, Querschnitt, Material, Name, eine Bohrung fehlt oder ist breiter oder verschoben, eine Ausklinkung ist tiefer, breiter, länger oder verschoben, ein Stirnschnitt ist gedreht oder weiter innen, das Teil ist gespiegelt. Es ändert nichts. Ohne Auswahl prüft es alle Hölzer.

Beispiel: dem Sparren 6 von Hand die Nummer 9 geben.

```
position #6 wie=hold nummer=9
prüfen
```

Im Reiter „Funde“ steht „Die Nummern stimmen.“ Darunter steht als Hinweis, dass gleiche Teile die Nummern 1 und 9 tragen. Die Stückliste hat dann zwei Zeilen für diese Teile, eine mit 1 und eine mit 9. Soll das nicht so sein, die Nummer wegnehmen und neu nummerieren lassen:

```
position #6 wie=clear
nummern produktion
```

Die Liste „Funde“ zeigt das Ergebnis der letzten Prüfung. Die Nummern prüfen, bevor Listen ausgegeben werden.

**Nach dem Nummerieren geändert.** Bekommt eines von zwei Teilen mit der Nummer 1 ein Loch, sind sie nicht mehr gleich. Das Programm ändert die Nummern nicht von selbst. Jedes der beiden bekommt aber seine eigene Zeile in der Stückliste, sein eigenes Einzelteilblatt und seinen eigenen Eintrag in der BTLx-Datei, alle mit der Nummer 1 und der richtigen Stückzahl. Beim Ausgeben sagt eine Meldung, welche Teile nicht mehr zusammengehören. `nummern produktion`<!-- frato: run --> gibt ihnen eigene Nummern. Nummern von Hand vorher wegnehmen, die Meldung nennt die Zeile dafür. Ein neues Teil ohne Nummer zählt bei seinen gleichen Teilen mit.

## Namen mit Einstellungen

Bei Zimmerern sagt der Name eines Teils, wie es behandelt wird. Das Programm hat eine Liste der Namen. Eine Zeile steht für einen Namen oder ein Muster (`*` steht für beliebigen Text, Groß- und Kleinschreibung zählt nicht). Sie legt fest:

| Wert | Wirkung |
|---|---|
| `role` | `production` (kommt in die Listen) oder `auxiliary` (Hilfsholz, kommt in keine Liste, keine Nummerierung und nur mit `auxiliary=ja` in die IFC-Datei). Was an einem Holz selbst eingestellt ist („Hilfsholz“ oder „Kaufteil“), geht vor. |
| `ifc` | IFC-Klasse: `auto` (nach Richtung: waagerechter Balken, senkrechte Stütze, sonst Stab), `beam`, `column`, `member`, `plate`, `covering` |
| `lists` | erscheint nur in diesen Listen: `production`, `order`, `sheets`, `material`, `cutting` |
| `farbe` | Farbe aller Hölzer dieses Namens, zum Beispiel `rot` oder `#a0522d`. Ein Holz mit einer eigenen Farbe behält sie. |
| `add_length`, `add_width`, `add_height` | Übermaß für Bestellliste und Zuschnittplan |
| `round_to` | Länge aufrunden auf ein Vielfaches davon |

Knopf „namenzeile“. Das Muster wird mit `pattern=` genannt:

```
namenzeile pattern=Sparren add_length=50 round_to=100
```

Eine Zeile für denselben Namen ersetzt die alte. Die Hölzer selbst bleiben unberührt. Das Programm schlägt die Zeile erst nach, wenn eine Liste, die Ansicht oder eine IFC-Datei sie braucht, deshalb wirkt eine Änderung sofort und Strg+Z nimmt sie zurück. `namenzeilelöschen pattern=Sparren`<!-- frato: run --> löscht die eigene Zeile. Das Programm hat eine eingebaute Liste mit Wörtern des Holzbaus, auf Deutsch und Englisch (Sparren, Pfette, Schwelle, Stütze, Strebe, Schalung …). Sie legt nur die IFC-Klasse fest und lässt sich nicht löschen. Eine eigene Zeile geht vor.

Welche Zeile gilt, wenn mehrere passen: Die eigenen Zeilen vor den eingebauten. Ein genauer Name vor einem Muster. Ein Muster mit mehr festen Buchstaben vor einem mit weniger. Eine frühere Zeile vor einer späteren.

### Übermaß

Das Übermaß steht für die Länge, die bestellt wird, nicht für die, die gebaut wird.

Rechnung: Bestelllänge = Länge + Übermaß, aufgerundet auf ein Vielfaches von `round_to`. Breite und Höhe nehmen nur das Übermaß.

Beispiel mit dem Sparren: Die Länge ist 4000, das Übermaß 50, also 4050. Aufgerundet auf 100 ergibt das 4100. Stünde dort 4650 + 50 = 4700, bliebe es bei 4700, denn 4700 ist ein Vielfaches von 100. Bei 4651 + 50 = 4701 würden es 4800.

Die Bestellliste zeigt die Bestelllänge, die Produktionsliste immer das fertige Maß. Der Zuschnittplan schneidet die Bestelllänge. Beide sind nie kürzer als das fertige Teil.

Ein einzelnes Holz bekommt mit „übermaß“ ein eigenes Übermaß. Es geht allen Zeilen der Namen vor. `clear=ja` nimmt es wieder weg.

```
übermaß #1 add_length=20
```

## Eigene Felder

Eigene Felder nehmen Merkmale auf, die das Programm nicht kennt, etwa einen Lieferanten.

<!-- frato: table 2 -->
| Knopf | Befehl | Wirkung |
|---|---|---|
| „feld“ | `feld key=Lieferant title_de=Lieferant values="Müller; Schmidt"` | legt das Feld an: Schlüssel, Titel auf Deutsch (`title_de`) und Englisch (`title_en`), Art (`text` oder `number`), erlaubte Werte mit Semikolon |
| „feldwert“ | `feldwert #1-4 Lieferant Müller` | setzt den Wert an den Hölzern. Ohne Wert wird das Feld weggenommen |
| „feldlöschen“ | `feldlöschen key=Lieferant` | löscht Titel und Auswahl, die Werte an den Hölzern bleiben |

Ein Feld mit Werteliste nimmt nur diese Werte an, ein Zahlenfeld nur Zahlen. Die Produktionsliste und die Bestellliste bekommen eine Spalte für jedes Feld, hinter den üblichen Spalten.

**Felder, die sich selbst füllen.** Mit `fill` setzt sich ein Feld aus anderen Angaben des Holzes zusammen, zum Beispiel für ein Etikett:

<!-- frato: run -->
```
feld key=Etikett fill="{material} {breite}x{höhe}"
```

In den Klammern steht, was eingesetzt wird: `name`, `gruppe`, `untergruppe`, `geschoss`, `material`, `bemerkung`, `breite`, `höhe`, `nummer`, `bestellnummer` oder der Schlüssel eines selbst ausgefüllten eigenen Feldes. Der Wert ist immer aktuell: Ändert sich das Material, steht das neue sofort im Feld, in der Liste, in der IFC- und in der BTLx-Datei. Was fehlt, bleibt weg. Eintippen lässt sich in ein solches Feld nichts, auch in den Eigenschaften steht es nur zum Lesen. Wird `feld` ohne `fill` eingegeben, wird es wieder von Hand ausgefüllt, und frühere Werte sind noch da. In eine andere Zeichnung kommt die Regel mit einzelnen Teilen nicht mit.

**In eine andere Zeichnung.** `namenaus` schreibt die eigene Liste der Namen und die eigenen Felder in eine Datei, `namenein` liest sie in einer anderen Zeichnung ein:

<!-- frato: drawing namen given feld key=Lieferant title_de=Lieferant -->
```
namenaus namen.json
namenein namen.json
```

<!-- frato: drawing main -->

Eine Zeile für denselben Namen und ein Feld mit demselben Schlüssel werden dabei ersetzt, und eine Meldung nennt sie. Alles andere bleibt, auch die Hölzer mit ihren Werten. Strg+Z nimmt das Einlesen zurück. Soll jede neue Zeichnung damit beginnen, eine [Vorlage](erste-schritte.md) speichern.

## Die Listen im Fenster

Die Listen öffnen (F4). Der Reiter **Stücklisten** zeigt die Teile, je Sorte eine Zeile. Oben wird die Liste gewählt:

| Liste | Inhalt |
|---|---|
| Produktionsliste | je Position eine Zeile: Nummer, Anzahl, Name, Gruppe, Material, Breite, Höhe, Länge, Volumen je Stück und gesamt, Gewicht je Stück und gesamt, Bemerkung |
| Bestellliste | je Material und Bestellmaß eine Zeile, liegend und stehend gezeichnete Hölzer zusammen (60 × 120 und 120 × 60 sind ein Querschnitt): Material, Bestellbreite, Bestellhöhe, Bestelllänge, Anzahl, Bestell-Laufmeter, Bestellvolumen. Sind [Bretter in Längen](#zuschnittplan) dabei, kommt eine Spalte „Fläche als Rechtecke“ in m² dazu: gekaufte Breite mal Bestelllänge jedes Bretts, schräge zählen mit dem vollen Rechteck. Ein schmaleres Brett steht hier mit der gekauften Breite, und so rechnet auch der Preis je m² |
| Plattenliste | die Platten. „Plattenfläche, brutto“ ist Breite mal Länge, ohne Ausschnitte abzuziehen; Volumen und Gewicht sind netto |
| Materialzusammenstellung | je Material: Anzahl, Laufmeter der Balken (ohne Bretter), Volumen, Gewicht, Anteil Volumen |
| Elementliste | je Element einer Wand, einer Decke oder eines Dachs: Maße, Gewicht, Schwerpunkt, Anschlagpunkte, siehe [kran.md](kran.md) |
| Raumliste | je Raum: Geschoss, Nummer, Name, Fläche, Umfang, lichte Höhe und die Fläche ab 2 m, von 1 bis 2 m und unter 1 m Höhe, dazu das Volumen, siehe [zeichnungen.md](zeichnungen.md) |
| Zeichnungsliste | je gedrucktem Plan und je Position: Nummer, Name, Anzahl der Teile und ob die Zeichnung aktuell, veraltet oder noch nicht gezeichnet ist, siehe [zeichnungen.md](zeichnungen.md) |

Ist die Liste niedrig, stehen Gruppe, Geschoss, Ansicht, die Haken dazu und die eigene Liste hinter dem Knopf „Filter …“, damit Platz für die Zeilen bleibt. Ist sie auch schmal, heißt er „Filter, Pläne …“ und hat auch „Zuschnittplan“, „Ganze Platten“ und „Dämmung“. Ist etwas davon an, steht es auf dem Knopf.

„Alle Gruppen“ lässt sich auf eine Gruppe einschränken. Haben die Geschosse Namen, steht daneben „Alle Geschosse“: Mit der Wahl eines Geschosses gelten die Zeilen, die ausgegebene Liste und der Zuschnittplan nur dafür. Sind [Ansichten gemerkt](baugruppen-ansichten.md), steht dort auch „Ohne Ansicht“: Mit der Wahl einer Ansicht gelten die Listen nur für die Teile, die sie zeigt. Was gerade ausgeblendet ist, spielt keine Rolle, außer der Haken „Nur sichtbare Teile“ ist gesetzt. Ihn gibt es, sobald etwas ausgeblendet ist. Für eine Liste von ausgewählten Teilen also zuerst die anderen ausblenden. Mit dem Haken „Nach Elementen“ stehen die Teile jedes [Elements](kran.md) zusammen, vorn mit seinem Namen und seiner Nummer, darunter mit seinen Summen. So zeigt sich, was an einem Tisch gebraucht wird. „Nach Baugruppen“ macht dasselbe für [Baugruppen](baugruppen-ansichten.md), etwa für jeden Binder. Den Haken gibt es, sobald die Zeichnung eine Baugruppe hat. Steht rechts daneben „Eine Tabelle“, lässt sich dort „Je Geschoss eine“, „Je Gruppe eine“ oder „Je Ansicht eine“ wählen. Das ändert die Zeilen im Fenster nicht, nur die ausgegebene Liste. Ein Klick auf eine Spaltenüberschrift sortiert die Zeilen. Mit den Pfeiltasten, Bild auf und ab, Pos1 und Ende geht es durch die Zeilen, die Leertaste wählt die Zeile, Strg+A wählt alle.

Gibt es zu einer Liste etwas zu sagen, steht es über den Zeilen, etwa dass Teile mit einer Nummer nicht mehr gleich sind. Dieselben Meldungen kommen beim Ausgeben.

**So sind die Listen im Fenster zu lesen.** „Länge“ ist überall die Länge des fertigen Teils. In der Liste aller Hölzer steht daneben „Länge gezeichnet“, sobald ein Holz anders gezeichnet ist, als es gesägt wird, etwa wegen eines Zapfens. Eine Nummer in Klammern ist nur ein Vorschlag: Das Teil hat noch keine, „nummern“ vergibt sie. Volumen stehen mit drei Stellen da, Gewichte mit einer; in den Dateien stehen mehr Stellen.

Sind die Spalten breiter als das Fenster, steht unter den Zeilen „Weiter rechts:“ mit den Namen der Spalten, die gerade nicht zu sehen sind. Ein Klick darauf führt hin. Auch der Balken daneben, das Mausrad mit Umschalt und Umschalt mit den Pfeiltasten schieben die Zeilen zur Seite.

Längen sind immer aufgerundet, nie abgerundet: Ein Holz von 4000,04 mm steht mit 4000,1 in den Listen, im Zuschnittplan und auf dem Blatt.

Das Gewicht ist Dichte mal genauen Rauminhalt. Kennt das Programm die Dichte nicht, bleibt die Zelle leer. Unter der Liste steht dann, wie viele Teile in der Summe fehlen und welche Materialien es sind. Eine Summe, in der etwas fehlt, heißt im Fenster und in der PDF „mind. 551,7“; in CSV und Excel steht daneben die Spalte „Ohne Gewicht“ mit der Anzahl dieser Teile. Die Dichten stehen in der Materialliste (siehe [materialien.md](materialien.md)); mitgeliefert sind übliche Werte: Fichte und C24 420 kg/m³, Lärche 600, Eiche 710, Brettschichtholz GL24h 420, Furnierschichtholz 510, OSB/3 600, Gipsfaserplatte 1150. Sie hängen von Feuchte und Erzeugnis ab. Für ein Angebot das Datenblatt des Erzeugnisses nehmen.

**Preise.** Hat ein Material in der Materialliste einen Preis, bekommen Produktionsliste, Bestellliste und Materialzusammenstellung eine Spalte „Preis“ (in der Bestellliste „Bestellpreis“, nach den Bestellmaßen) und eine Summe. Der Preis gilt je Kubikmeter, Quadratmeter, Meter oder Stück, wie er in der Materialliste angegeben ist. Beim Umbau rechnet die Produktionsliste auch Bestand und Abbruch mit; `state=new` nimmt nur den Neubau. Fehlt der Preis bei einem Teil, steht neben der Summe die Spalte „Ohne Preis“ mit der Anzahl dieser Teile, die Summe ist dann nicht vollständig. Hat kein Material einen Preis, gibt es keine Preisspalte.

Die anderen Reiter:

| Reiter | Inhalt |
|---|---|
| Hölzer | jedes Holz eine Zeile |
| Baugruppen | die Baugruppen mit ihren Teilen, siehe [baugruppen-ansichten.md](baugruppen-ansichten.md), oder die [Gliederung](baugruppen-ansichten.md#gliederung): die Geschosse von unten nach oben, darin Wände, Dächer, Decken und die übrigen Hölzer nach Gruppe |
| Konstruktionen | Wände mit Fenstern und Türen, Dächer, Decken mit ihren Öffnungen, Treppen und eingebaute Fenster, zum Ändern, siehe [waende.md](waende.md) |
| Detailgruppen | wie Ecken, Fenster, Türen und Elementstöße gebaut werden, mit Bildern, zum Ändern, siehe [detailgruppen.md](detailgruppen.md) |
| Katalog | eigene Teile zum Wiederverwenden, siehe [wiederverwenden.md](wiederverwenden.md) |
| Ansichten | die gemerkten Ansichten, und zum Ein- und Ausblenden die Hölzer nach Art, Geschoss, Gruppe, Name oder Material, siehe [konstruieren.md](konstruieren.md#ausblenden-und-zeigen) |
| Hilfen | Hilfslinien, Raster und die unterlegten Pläne mit ihren Ebenen |
| Materialien | Dichte, Querschnitte, Lagerlängen, Preis und Werte für Wärme und Feuchte je Material, zum Ändern, siehe [materialien.md](materialien.md) |
| Namen | die Liste der Namen, siehe oben. Eigene Zeilen löscht „Zeile löschen“ |
| Funde | das Ergebnis der letzten Prüfung |
| Meldungen | alles, was das Programm gesagt hat, auch mit F7 |

Mit den Pfeiltasten nach links und rechts wechselt der Reiter. Oder seinen Namen in die Befehlszeile tippen, zum Beispiel `konstruktionen`<!-- frato: window -->. Eigene Felder werden in den Eigenschaften ausgefüllt.

## Listen ausgeben

Über den Zeilen steht „Liste ausgeben …“. Oder der Befehl `liste Art Datei`<!-- frato: pattern -->, mit der Art `production`, `order`, `sheets`, `material` oder `elements`:

```
liste production produktion.csv
liste order bestellung.xlsx
liste liste=material datei=material.csv sprache=en
liste production farben.csv farbe=ja
liste production tische.xlsx nach_elementen=ja
liste sheets platten.csv nach_elementen=ja
liste production binder.xlsx nach_baugruppen=ja
liste production gruppen.xlsx je=group
liste production drucken.pdf
```

- Endet der Dateiname auf `.xlsx`, entsteht eine Excel-Datei, bei `.pdf` entstehen Seiten zum Drucken, bei `.csv` eine CSV-Datei. Andere Endungen nimmt das Programm nicht an. Das gilt für alle Listen, auch für den Zuschnittplan.
- Die Seiten sind A4, hoch oder quer, je nachdem, wie viel Platz die Spalten brauchen. Nur sehr breite Listen werden A3. Oben stehen Titel, Projekt und das eigene Logo, die Kopfzeile steht auf jeder Seite, unten stehen Datum und Seitenzahl.
- Eine CSV-Datei hat Semikolon als Trennzeichen, das Komma als Dezimalzeichen und UTF-8 mit Kennung, damit Excel die Umlaute richtig liest. Mit `sprache=en` trennt das Komma, und Zahlen haben einen Punkt. Kopfzeile: `Nr.;Anzahl;Name;Gruppe;…;Breite [mm];…`.
- In der Excel-Datei sind Zahlen Zahlen. Die Kopfzeile ist fett und bleibt beim Blättern stehen. Zwischen- und Gesamtsummen sind Formeln (`SUBTOTAL`). Summen entstehen aus den genauen Werten, deshalb kann die letzte Stelle von der Summe der gerundeten Zeilen abweichen. Texte bleiben immer Text, auch wenn sie wie eine Formel beginnen.
- `gruppe="Binder*"` beschränkt die Liste auf Gruppen, deren Name so beginnt, `geschoss=EG` auf ein Geschoss, `ansicht="Nordwand"` auf das, was eine gemerkte Ansicht zeigt. Bei der Raumliste geht nur das Geschoss, bei der Verladeliste nichts davon. Haben die Geschosse Namen, hat die Produktionsliste eine Spalte dafür. `sprache=de` oder `en` bestimmt die Sprache der Liste.
- `teile=visible` nimmt nur, was gerade nicht ausgeblendet ist, `teile=selected` nur die gewählten Teile. Das geht auch bei `zuschnitt` und `plattenzuschnitt`. Ohne diese Angabe gilt die Liste für alle Teile, auch wenn etwas gewählt oder ausgeblendet ist.
- `nach_elementen=ja` ordnet die Liste nach Elementen, wie der Haken „Nach Elementen“. Das geht auch mit einer eigenen Liste.
- `nach_baugruppen=ja` ordnet sie nach Baugruppen. Baugruppen mit gleicher Nummer und gleichem Namen stehen zusammen, ihre Teile sind zusammengezählt. Steckt eine Baugruppe in einer anderen, zählt die innere. Teile, die nur gekoppelt sind, stehen unter „ohne Baugruppe“.
- `je=storey` schreibt in einem Zug eine Tabelle für jedes Geschoss, `je=group` für jede Gruppe, `je=view` für jede gemerkte Ansicht. In Excel ist jede ein eigenes Blatt, im PDF beginnt jede auf einer neuen Seite. Als CSV entsteht je eine Datei, etwa `liste-EG.csv` und `liste-OG.csv`. Gibt es eine Datei mit diesem Namen schon, wird sie ersetzt. Teile ohne Geschoss oder Gruppe stehen in einer letzten Tabelle. Tabellen ohne Teile entfallen. Bei Ansichten bestimmt `ansicht`, welche gemeint sind: `je=view view="Wand*;Dach"`. Für Raumliste, Verladeliste und Zeichnungsliste gibt es das nicht.
- `farbe=ja` gibt der Produktions- und der Bestellliste eine Spalte mit der Farbe, die dem Holz oder seinem Namen gegeben wurde. Eine übliche Farbe steht mit ihrem Wort da, eine andere als Zahl wie `#a0522d`. Hat ein Holz nur die Farbe seines Materials, bleibt das Feld leer. Gleiche Hölzer mit verschiedenen Farben stehen dann in eigenen Zeilen.

## Eigene Listen

Reicht keine der mitgelieferten Listen, lässt sich eine eigene machen. Sie beginnt als Kopie einer anderen, dann werden die Spalten gewählt.

1. Im Reiter „Stücklisten“ die Liste wählen, die der gewünschten am nächsten kommt, und den Haken bei „Eigene Liste einrichten“ setzen. Links neben den Zeilen erscheinen die Einstellungen.
2. Einen Namen eintippen und auf „Eigene Liste anlegen“ klicken.
3. Haken bei den benötigten Spalten setzen. Eine Spalte anklicken, dann stehen rechts daneben „Nach oben“ und „Nach unten“, ihre Einheit, die Nachkommastellen und die Überschrift. „Noch einmal“ setzt sie ein zweites Mal in die Liste, zum Beispiel die Länge in mm und in m.
4. Unter „Sortieren, Summen“ wählen, wonach sortiert wird und wo Zwischensummen stehen, unter „Auswahl“, welche Teile die Liste nimmt. Daneben erscheint sofort das Ergebnis.
5. Unter „Name, Datei“ die Liste umbenennen, kopieren, weitergeben oder löschen. „Rückgängig“ bringt eine gelöschte Liste nicht zurück, darum fragt das Programm vorher.

Die Liste gilt für alle Zeichnungen und steht in der Auswahl neben den mitgelieferten. Alles geht auch mit Befehlen. Eine Ladeliste mit Nummer, Name, Querschnitt, Länge in Metern und Gewicht, das Schwerste zuerst:

```
eigeneliste Ladeliste spalten="Nr.; Anzahl; Name; Breite; Höhe; Länge:m:2; Gewicht je Stück::1; Gewicht::1" sortierung="Gewicht je Stück ab"
liste eigene=Ladeliste datei=laden.xlsx
```

Eine Liste für den Preis, mit einer Zwischensumme je Gruppe. Preisspalten erscheinen, sobald in der [Materialliste](materialien.md) ein Preis steht:

```
eigeneliste Angebot vorlage=order spalten="Gruppe; Material; Anzahl; Bestellvolumen::3; Bestellpreis; Ohne Preis" zwischensummen=Gruppe sortierung=Material
liste eigene=Angebot datei=angebot.xlsx
```

| Wert | Bedeutung |
|---|---|
| `name` | Name der Liste. Gibt es sie schon, wird sie geändert, und Ungenanntes bleibt |
| `vorlage` | die Liste, mit der sie beginnt: eine mitgelieferte oder eine eigene |
| `spalten` | die Spalten in ihrer Reihenfolge, getrennt durch `;`. Hinter dem Feld können mit `:` Einheit, Nachkommastellen und Überschrift stehen: `Länge:m:2:Länge fertig` |
| `sortierung` | wonach sortiert wird, `ab` dahinter heißt: das Größte zuerst |
| `zwischensummen` | Zwischensummen je Gruppe, Material und so weiter, höchstens vier |
| `nur_namen`, `nur_gruppen`, `nur_materialien` | nur Teile, auf die einer der Namen passt, ein `*` steht für beliebigen Text |
| `nur_teile` | nur `Kanthölzer`, `Rundhölzer` oder `Platten` |
| `zusammenfassen`, `gesamtsumme` | gleiche Teile in einer Zeile, Gesamtsumme |
| `neuer_name` | neuer Name |

Felder sind alle Spalten, die aus den mitgelieferten Listen bekannt sind, dazu die eigenen Felder und Anteile (`Anteil Volumen`). Mit `Elementnr.` und `Element` steht bei jedem Teil, in welches [Element](kran.md) es gehört; danach lässt sich auch sortieren und Zwischensummen bilden. Welche es gibt, zeigt `eigenelisten`. Eine eigene Liste darf nicht heißen wie eine mitgelieferte. Höchstens 100 eigene Listen sind möglich.

**Spalten berechnen.** Eine Spalte kann aus anderen berechnet werden. Sie beginnt mit `=` und besteht aus Feldern, Zahlen, `+ - * /` und Klammern. Im Fenster eine Spalte wählen und „Formel daraus“ drücken, dann die Formel weiterschreiben. Hier das Gewicht je Meter und die Laufmeter mit einem Zehntel Verschnitt:

```
eigeneliste Kalkulation spalten="Name; Anzahl; Laufmeter; =Gewicht/Laufmeter::1:kg je Meter; =Laufmeter*1,1::2:mit Verschnitt" zusammenfassen=ja
liste eigene=Kalkulation datei=kalkulation.xlsx
```

Jedes Feld zählt in seiner üblichen Einheit: Längen und Querschnitte in mm, Laufmeter in m, Flächen in m², Volumen in m³, Gewicht in kg. Eigene Felder zählen mit, wo eine Zahl steht. In eigenen Listen und Formeln haben jetzt auch [Bretter in Längen](#zuschnittplan) Laufmeter. Fehlt ein Wert, bleibt die Zelle leer. Eine Summe steht nur dort, wo sie stimmt: Laufmeter mit Verschnitt haben eine, das Gewicht je Meter hat keine.

Für einen Kollegen lassen sich die Listen in eine Datei schreiben, er liest sie bei sich ein. Hat er schon eine andere mit dem Namen, bekommt die neue eine Nummer dahinter; liest er die Datei noch einmal ein, kommt nichts doppelt. Die Datei endet auf `.json`. Eine Datei, die etwas anderes enthält, überschreibt das Programm nicht:

```
listenvorlagenaus meinelisten.json
listenvorlagenein meinelisten.json
eigenelisten
eigenelistelöschen Angebot
```

Die Zeichnung selbst merkt sich die eigenen Listen nicht. Fehlt eine auf einem anderen Rechner, gibt das Programm die mitgelieferte aus und sagt es. Die Elementliste, die Raumliste und die Fensterliste haben feste Spalten. Ein KI-Agent kann die eigenen Listen ausgeben, aber nicht ändern.

## Zuschnittplan

Der Zuschnittplan verteilt die Balken mit möglichst wenig Verschnitt auf Stangen vorhandener Längen. Im Reiter „Stücklisten“ den Haken bei „Zuschnittplan“ setzen, dann erscheint gleich der Plan: je Zeile gleiche Stangen mit ihren Stücken, dem Rest und dem Verschnitt. Werden Lagerlängen, Sägeschnitt oder das Besäumen vorn und hinten geändert, rechnet der Plan neu. Bleiben die Felder leer, gelten die blass gezeigten Werte. „Zuschnittplan ausgeben …“ schreibt die Datei. Oder der Befehl:

```
zuschnitt datei=zuschnitt.csv
zuschnitt lagerlängen="6000 13000" datei=zuschnitt2.csv
zuschnitt 6000 13000 5x8000 sägeschnitt=4 zuschnitt3.csv
```

Längen und Datei brauchen keinen Namen: Alle Zahlen hinter dem Befehl sind Lagerlängen, auch mehrere. Sägeschnitt und Besäumen stets mit Namen angeben.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `lagerlängen` | Lagerlängen in mm. `6000 13000` heißt: Stangen von 6000 und von 13000. `5x8000` heißt: fünf Stangen zu 8000 von jedem Querschnitt | siehe unten |
| `sägeschnitt` | Sägeschnitt | aus den Einstellungen, sonst 5 |
| `besäumen` | Besäumen vorn | aus den Einstellungen, sonst 10 |
| `besäumen_hinten` | Besäumen hinten | wie `besäumen` |
| `gruppe` | nur diese Gruppe | alle |
| `datei` | Datei | |

Ohne eingetippte Lagerlängen gilt der Reihe nach: die Lagerlängen aus der eigenen [Materialzeile](materialien.md), dann die aus den Einstellungen (Strg+, „Listen und Zuschnitt“), dann die mitgelieferten des Materials, sonst 13000. Selbst Festgelegtes geht also immer vor dem, was mit dem Programm kommt. Eine eigene Zeile, in der noch die mitgelieferten Längen stehen, etwa weil nur der Preis geändert wurde, zählt dabei wie die mitgelieferte. Eine Meldung am Plan sagt für jedes Material, woher die Längen sind, zum Beispiel „C24 5000 7000 8000 9000 10000 11000 13000 (mitgeliefert)“. Der Händler hat vielleicht andere Längen: Diese in den Einstellungen eintragen.

Auch Sägeschnitt und Besäumen stehen in den Einstellungen. Es sind dieselben Werte wie in den Feldern über dem Plan. Rechnet der Plan damit, sagt es eine Meldung, zum Beispiel „Für die Säge gilt: Sägeschnitt 4 mm (Einstellungen)“. Was beim Befehl eingetippt ist, geht vor. Ist nur `besäumen` getippt, gilt es für beide Enden. Einen Sägeschnitt über 30 mm und ein Besäumen, das von der längsten Stange nichts übrig lässt, lehnt das Programm ab und nennt den üblichen Wert.

Hölzer 60 × 120 und 120 × 60 aus einem Material kommen aus denselben Stangen. Die kleinere Seite steht vorn. In der Produktionsliste bleiben Breite und Höhe, wie gezeichnet.

Ein Teil, von dem es keinen Körper gibt, etwa weil seine Schnitte nichts übrig lassen, wird nicht gesägt. Es steht ohne Stange unten im Plan, und eine Meldung nennt den Grund.

Ein Stück braucht Länge plus Sägeschnitte. Eine Stange von 13000 mm bietet 13000 − 10 − 10 = 12980 mm für Stücke und Schnitte. Ist kein Besäumen festgelegt, darf ein Stück eine Stange auch ganz füllen: Eine Pfette von 7000 kommt aus einer Stange von 7000, und die Zeile und eine Meldung sagen, dass dort zum Besäumen nichts übrig bleibt. Muss besäumt werden, `besäumen` eintippen, dann nimmt der Plan die nächste Länge.

**Bretter in Längen.** Fassadenbretter, Dachschalung und andere Bretter aus Holz stehen im selben Plan wie die Balken, je Material und Querschnitt, zum Beispiel 24 × 160. Dazu zählt jede Schicht aus Brettern in Wand, Dach und Decke. Eine einzeln gezeichnete Platte zählt als Brett, wenn sie höchstens 300 breit und mindestens viermal so lang wie breit ist und ihr Material keine Plattenformate hat. Schräge Enden stören nicht. Ein schmaleres Brett am Rand kommt aus einem ganzen, und die Zeile sagt es hinter der Länge: „4 × 2346,7 (4 auf 106,2 breit gesägt)“. Ohne eigene Lagerlängen kommen Bretter bis 40 Dicke und ab 80 Breite aus Stangen von 3000, 4000 und 5000. Ist ein Stück länger, kommt die kürzeste passende Lagerlänge des Materials dazu.

Eine Wand von 5000 × 2500 mit stehenden Brettern 24 × 160 hat 31 ganze und ein auf 40 gesägtes Brett von 2500, zusammen 80 m. Je zwei kommen aus einer Stange von 5000, wenn Sägeschnitt und Besäumen auf 0 stehen: 16 Stangen.

**Was fehlt, steht dabei.** Eine Meldung sagt, welche Teile nicht in diesem Plan sind und wo sie zu finden sind, zum Beispiel „Nicht in diesem Plan: 23 Platten (im Plattenzuschnitt)“. Dasselbe steht bei den ganzen Platten. Die Teile gekaufter Fenster und Türen sind als „zugekauft“ genannt. Die Fenster und Türen selbst stehen in der Fensterliste.

Das Ergebnis für die vier Binder mit Stangen von 13000 (`zuschnitt 13000 datei=binder.csv`<!-- frato: run -->):

| Material | Querschnitt | Stangen | Zuschnitte | Rest je Stange | Verschnitt |
|---|---|---|---|---|---|
| C24 | 100 × 100 | 1 | 4 × 1742,1 | 5996,6 | 46,4 % |
| C24 | 120 × 200 | 2 | 2 × 6000,0 je Stange | 975,0 | 7,7 % |
| C24 | 80 × 180 | 3 | zweimal 3 × 4000,0 und einmal 2 × 4000,0 | 970,0 und 4975,0 | 7,7 % und 38,5 % |
| | | 6 | | | 19,3 % insgesamt |

Zur Probe die Zerrbalken: 13000 − 10 − 10 − 6000 − 5 − 6000 = 975. Der Verschnitt zählt Sägeschnitt, Besäumen und Rest. Stahl steht unter dem Holz und hat eine eigene Summe: Sein Verschnitt zählt nicht beim Holz mit.

Bei mehreren Lagerlängen nimmt das Programm die, mit denen am wenigsten Holz zu kaufen ist: zuerst zählt die Gesamtlänge der Stangen, dann ihre Anzahl, dann, dass es wenige verschiedene sind. 36 Sparren von 5275 kommen zum Beispiel aus 36 Stangen von 6000 (216 m) und nicht zu zweit aus 18 Stangen von 13000 (234 m).

Kleine Listen löst das Programm genau. Bei großen mit vielen verschiedenen Längen sucht es nur begrenzt weiter, damit es nicht lange dauert, und eine Meldung sagt dann, dass der Plan der beste gefundene ist, aber nicht nachweislich der beste. Unter solchen Plänen nimmt es den mit den wenigsten Stangen, solange er höchstens ein halbes Prozent länger ist als der kürzeste. Davon abgesehen braucht es mit mehreren Lagerlängen nie mehr Holz als mit einer davon allein. Stücke, die in keine Stange passen, nennt das Programm als „nicht untergebracht“, gleich lange in einer Zeile mit ihrer Anzahl. Eine Meldung sagt, wie viele es sind und wie lang das längste ist. Gibt es gar keine Stange, steht auch kein Verschnitt da.

In der CSV-Datei des Zuschnittplans stehen die Längen in der Spalte „Zuschnitte“ mit einer Stelle hinter dem Komma wie in den anderen Listen, zum Beispiel `3 × 4000,0`. Dort steht Text, keine Zahl.

## Ganze Platten bestellen

Wie viele Platten braucht die Beplankung? Im Reiter „Stücklisten“ den Haken bei „Ganze Platten“ setzen. Der Plan legt die Zuschnitte jedes Materials und jeder Dicke auf ganze Platten. Links steht, wie viele in welchem Format zu bestellen sind, rechts je Zeile, welche Zuschnitte aus einer Platte kommen und welcher Rest bleibt. In einem schmalen Fenster steht beides untereinander. „Platten ausgeben …“ schreibt die Datei. Oder der Befehl:

<!-- frato: drawing platten given platte 0;0;0 2500 600 22 material=OSB/3 | platte 0;1000;0 2500 600 22 material=OSB/3 | platte 0;2000;0 2500 600 22 material=OSB/3 -->
<!-- frato: expect 1 "2 Platten zu bestellen" -->
```
plattenzuschnitt datei=platten-bestellen.csv
plattenzuschnitt plattenformate="2500x1250 5x2800x1250" sägeschnitt=4 datei=platten-bestellen.xlsx
plattenzuschnitt 2500x1250 2800x1250 platten-bestellen2.csv
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `plattenformate` | Plattenformate in mm. `2500x1250` heißt: so viele wie nötig. `5x2800x1250` heißt: fünf Platten von jedem Material und jeder Dicke. Leerzeichen um das x stören nicht | siehe unten |
| `sägeschnitt` | Sägeschnitt | aus den Einstellungen, sonst 5 |
| `gruppe`, `geschoss`, `ansicht` | nur diese Gruppe, nur dieses Geschoss, nur diese gemerkte Ansicht | alle |
| `datei` | Datei | |

Ein Beispiel: Drei Zuschnitte 2500 × 600 aus OSB brauchen zwei Platten 2500 × 1250. Aus der ersten kommen zwei, und es bleiben 1250 − 600 − 5 − 600 − 5 = 40 mm. Aus der zweiten kommt einer, und es bleibt ein Rest von 2500 × 645.

Ohne eingetipptes Format gelten die Formate aus den Einstellungen (Strg+, „Listen und Zuschnitt“), dieselben wie im Feld über dem Plan. Stehen dort keine, gilt das aus der [Materialzeile](materialien.md) (`sheets`), sonst 2500 × 1250. Eine Meldung sagt für jedes Material, woher das Format ist. Zu beachten:

- **Genaue Hälften.** Zwei Zuschnitte von 1250 kommen nicht aus einer Platte von 2500, weil die Säge dazwischen etwas wegnimmt. Kostet das ganze Platten, sagt es eine Meldung. Dürfen die Zuschnitte um so viel schmaler sein, den Sägeschnitt auf 0 stellen.
- **Faserrichtung.** Zuschnitte dürfen quer auf der Platte liegen. Bei Platten, die nur in einer Richtung tragen, den Plan prüfen.
- **Schräge Zuschnitte und Ausschnitte** zählen mit dem vollen Rechteck darum.
- **Streifen als Balken.** Ein Streifen aus Plattenmaterial, der als Balken gezeichnet ist, ist nicht dabei. Er steht im Zuschnittplan. Eine Meldung nennt die Anzahl.
- **Viele Zuschnitte.** Ab etwa 250 im ganzen Plan rechnet das Programm einfacher, damit es nicht lange dauert, und sagt es. Meist kostet das höchstens ein paar Platten. Genauer wird der Plan je Geschoss oder Gruppe.
- **Reserve** für Bruch und Fehlschnitte ist nicht dabei.

Materialien, die nicht in Platten kommen, etwa Folien, bleiben draußen, und eine Meldung nennt sie. Bretter in Längen stehen im [Zuschnittplan](#zuschnittplan).

## Dämmung und Folien bestellen

Wie viel Dämmung und Folie braucht es? Im Reiter „Stücklisten“ den Haken bei „Dämmung“ setzen. Gezählt wird, was in Wänden, Decken und Dächern zwischen den Hölzern steckt, und jede Schicht aus Dämmung oder Folie, auch in Giebeln und Gauben. Hölzer und Öffnungen sind abgezogen. „Dämmung ausgeben …“ schreibt die Datei. Oder der Befehl:

<!-- frato: drawing daemmung given material.set name=Klemmfilz density=50 kind=insulation | wand 0;0;0 4000;0;0 height=2700 layers="folie 0,2 PE-Folie; ständer 200 C24 + Klemmfilz; platte 15 OSB/3" -->
```
dämmliste datei=daemmung.csv
dämmliste nach=gefach übermaß=10 datei=zuschnitte.csv
dämmliste rollenbreite=1500 verschnitt=10 datei=folie.csv
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `nach` | je Zeile: Material und Dicke (`material`), dasselbe je Element (`element`) oder jeder Zuschnitt zwischen den Hölzern (`gefach`). Hinter einem Sturz oder dünnen Ständern ist die Dämmung dünner und hat eine eigene Zeile | `material` |
| `rollenbreite` | Rollenbreite der Folie, wenn sie nicht beim Material steht | |
| `überlappung` | Überlappung der Folienbahnen | 100 |
| `übermaß` | Übermaß der Zuschnitte, in Breite und Höhe. Die Nettomenge bleibt | 0 |
| `verschnitt` | Verschnitt in Prozent, in eigenen Spalten neben der Nettomenge | 0 |
| `gruppe`, `geschoss`, `ansicht` | nur diese Gruppe, nur dieses Geschoss, nur diese gemerkte Ansicht | alle |
| `datei` | Datei | |

Ein Beispiel: eine Wand von 4000 × 2700 mit Ständern 60 × 200 im Raster 625, einer Schwelle und zwei Rähmen von je 60. Zwischen Schwelle und Rähm bleiben 2700 − 60 − 60 − 60 = 2520, zwischen zwei Ständern 625 − 60 = 565.

- **Zuschnitte:** Fünf Gefache sind 565 × 2520 groß, mit 10 Übermaß wird 575 × 2530 geschnitten. Das erste Gefach ist 535 breit und das letzte 160.
- **Dämmung:** Zusammen sind das 3520 × 2520 = 8,87 m², bei 200 Dicke 1,774 m³ und bei 50 kg/m³ 88,7 kg.
- **Folie:** 10,8 m² netto. Eine Bahn von 1500 reicht nicht, zwei decken 1500 + 1500 − 100 = 2900. Es braucht 8 m von der Rolle, also 12 m². Mit 10 % Verschnitt sind es 8,8 m.

Zu beachten:

- **Wonach bestellt wird.** Matten und Platten werden nach Fläche bestellt, lose Dämmung wie Zellulose nach Gewicht oder Volumen. Das erkennt das Programm am Namen des Materials. Sagt der Name es nicht, stehen alle drei Mengen da.
- **Rollen.** Steht beim Material unter `sheets` ein Format, gilt dessen kleinere Seite als Rollenbreite. Ohne eine Breite gibt es nur die Fläche. Die Bahnen liegen längs an Wand, Decke oder Traufe und laufen über Öffnungen und Lücken bis 2 m Breite durch. Hinter einer größeren Lücke beginnt die Bahn neu.
- **Schräge Gefache** im Giebel und am Grat stehen mit dem Rechteck darum, ihrer wirklichen Fläche und dem Winkel da. Neigt sich eine Seite, wie am Gratsparren, gilt das Maß in der Mitte der Dicke.
- **Ausgeklinkte Zuschnitte** haben eine Bemerkung. Zuschnitte mit gleichen Maßen stehen in einer Zeile, auch wenn ihre Ausklinkungen verschieden sind.
- **Hinter einem Sturz** ist weniger Platz. Dort steht ein eigener Zuschnitt mit der Dicke, die übrig bleibt.
- **Kleine Ecken** unter 10 mm Breite oder 100 cm² sind kein Zuschnitt. Sie stehen zusammen in einer letzten Zeile, damit die Summe stimmt.
- **Gewicht.** Das Gewicht ist dasselbe, das in der Elementliste zählt, auch zwischen Latten und über den Sparren. Nur hier gezählt, nicht in den Elementgewichten, ist Dämmung außen auf den Elementen. Eine Meldung sagt es. Gauben haben hier eigene Zeilen, solange sie nicht [zu einem Element gehören](kran.md). Das Gewicht braucht die Dichte des Materials.
- **Eigene Namen.** Eine Schicht, die mit dem Wort `dämmung` beginnt, ist Dämmung, gleich wie ihr Material heißt. Bei anderen Schichten ohne Teile entscheidet das Material.
- **Dämmung als Platten.** Als Teile gezeichnete Dämmplatten stehen in der Plattenliste, und eine Meldung sagt es.

Welche Wände, Decken, Dächer und Gauben keine Angabe haben, was zwischen ihren Hölzern steckt, sagt eine Zeile unter der Liste. Ein Klick auf eine Zeile wählt die Teile, zu denen sie gehört.

## Bauteile für die Energieberatung

Für die Energieberatung braucht es zu jedem Bauteil um die beheizten Räume Fläche, Himmelsrichtung, U-Wert und Speichermasse. Dafür den Bestand mit Wänden, Decken und Dach zeichnen. Jede Schicht bekommt ihr Material, dann rechnet `hüllliste` alles aus:

<!-- frato: drawing huelle given wand 0;0;0 8000;0;0 height=2700 storey=EG | wand 8000;0;0 8000;6000;0 height=2700 storey=EG | wand 8000;6000;0 0;6000;0 height=2700 storey=EG | wand 0;6000;0 0;0;0 height=2700 storey=EG | projekt north=0 -->
<!-- frato: expect 1 "Außenluft" -->
```
hüllliste huelle.xlsx
```

Ohne Datei steht das Ergebnis nur in der Antwort, und mit `geschoss=EG`<!-- frato: pattern --> gibt es nur ein Geschoss. Die Datei darf Excel, CSV oder PDF sein und hat drei Teile: die Bauteile, die Summen und die Räume.

- **Beheizt** sind alle Räume, solange keiner einen Namen hat, auch ein ausgebautes Dach. Bekommen Räume mit `raum` Namen, zählen nur noch die Räume mit Namen. Keller, Garage oder Dachboden fallen heraus, wenn die anderen benannt werden. Im letzten Teil der Liste steht zu jedem Raum, ob er zählt.
- **Eine Zeile je Bauteil** und Seite. Grenzt eine Wand zum Teil an einen kalten Raum und zum Teil an die Außenluft, hat sie zwei Zeilen. Ein Fenster davor teilt sich genauso auf. Ist eine Wand nur zum Teil dabei, nennt eine Meldung sie mit der fehlenden Fläche. Bauteile, die an keinen beheizten Raum grenzen, fehlen, und eine Meldung nennt ihre Zahl.
- **Steht eine zweite Wand direkt davor**, etwa die einer Garage oder des Nachbarhauses, zählt der Raum dahinter, so lang und hoch wie diese Wand. Darüber beginnt die Außenluft. Zwei beheizte Häuser Wand an Wand grenzen also an einen beheizten Nachbarn. Der U-Wert zählt nur die Schichten der eigenen Wand, und die Fuge darf höchstens 5 mm breit sein.
- **Die Flächen** gelten außen, so wie gezeichnet: brutto mit Fenstern und Türen, netto ohne sie. Dächer zählen in der Schräge ohne Überstand. Streifen an den Rändern der Decken fehlen, die Summe ist also nicht die Hüllfläche des Hauses.
- **Himmelsrichtung** gibt es erst, wenn im Projekt steht, wo Norden ist, zum Beispiel `projekt north=15`<!-- frato: run -->.
- **Der U-Wert** zählt alles Holz der Wand mit, auch Schwelle, Rähm und Stürze, und hat drei Stellen. Fenster haben den Wert, der beim Fenster als `uw` angegeben ist. Fehlt er oder kennt das Programm ein Material nicht, bleibt das Feld leer, und eine Meldung nennt das Bauteil.
- **Speicherfähigkeit** steht zweimal da: für den ganzen Aufbau und wirksam, also für die ersten 10 cm vom Raum her, höchstens bis zur Dämmung. Bei einer Wand zwischen zwei beheizten Räumen zählen beide Seiten.
- **Auf dem Erdreich** liegt eine Decke ohne etwas darunter, wenn ihre Unterseite höchstens 50 cm über dem tiefsten Wandfuß im Haus liegt.

Was nicht in der Zeichnung steht, wird mit `hüllwerte` eingetragen. Der Befehl steht bei den Listen unter „Mehr“:

```
hüllwerte raum=1 beheizt=ja
hüllwerte geschoss=EG beheizt=nein
hüllwerte wand=1 u_wert=1,4 masse=500
hüllwerte wand=2 nachbar=erdreich
```

- **Beheizt** gilt für einen Raum oder für alle Räume eines Geschosses und geht dem Namen vor. Mit `beheizt=preset`<!-- frato: pattern --> entscheidet wieder der Name.
- **U-Wert und Masse** sind bei alten Bauteilen oft nur aus Tabellen bekannt. Sie werden für `wand`, `decke` oder `dach` angegeben, der U-Wert auch für eine `öffnung`. Eine Dachöffnung braucht dazu ihr `dach`. Ohne Nummer gelten die gewählten Bauteile, so geht es auch bei einem einzelnen Körper. In der Liste steht dann „eingetragen“ und daneben der U-Wert aus den Schichten.
- **Gaubenfenster:** Dach und Öffnung bezeichnen ein Dachfenster, nicht das automatisch gezeichnete Fenster in der Gaubenfront. Für dieses Fenster lässt sich kein U-Wert eintragen. Gehört es zur beheizten Hülle, bleibt es bei der Teilsumme ohne Heizlast.
- **Nachbar** sagt, was außen an der Wand steht: ein beheiztes Gebäude (`heated`), Erdreich (`ground`) oder nichts (`none`). Bei einer Decke legt `ground` Erdreich unter der freien Unterseite fest, mit `none` zählt wieder die Zeichnung.
- **Wegnehmen:** Ein leerer Text wie `masse=""`<!-- frato: pattern --> nimmt U-Wert oder Masse wieder weg.

Eine Zeichnung mit solchen Werten öffnet FratoCAD 0.7.0 oder älter nicht mehr. Sind alle weg, geht es wieder.

Die Liste hilft beim Planen und ist kein Nachweis.

## Wärmeverlust und Heizlast schätzen

Bei **Auswerten → Listen → Mehr** öffnet **Wärmeverlust des Gebäudes** das Fenster **Energie**.
Die grauen Werte sind Vorgaben. Für den Lüftungsverlust das beheizte **Bruttovolumen** eintragen,
für die Heizlast zusätzlich die Auslegungs-Außentemperatur. Mit **Übernehmen** werden die Eingaben
in der Zeichnung gespeichert. Ein leeres Feld nimmt einen Wert wieder weg.

In derselben Zeichnung geht das auch über die Befehlszeile:

```
hüllwerte raum=1 beheizt=ja
energiewerte volume=240 outside=-12
energieliste waerme.csv
```

Ohne Datei steht das Ergebnis nur in der Antwort, mit `.xlsx` oder `.pdf` entsteht dieselbe
Rechnung als Excel-Tabelle oder PDF. Fehlt bei einem Bauteil, das Wärme verliert, ein U-Wert, bleibt die Gesamtsumme
leer; die Liste nennt das Bauteil und gibt die bekannte Teilsumme an.
Fehlt unter einem beheizten Raum der Boden oder darüber Decke oder Dach, gibt es
auch bei bekannten U-Werten nur die Teilsumme und keine Heizlast.
Die Flächen gelten wie
gezeichnet. Das ist eine Planungshilfe, kein Nachweis und keine Auslegung der Heizung.

**So rechnet das Programm.** Für jedes Bauteil gilt Nettofläche × U-Wert × Faktor. Der Faktor hängt von der anderen Seite ab: 1,0 für Außenluft, 0,6 für Erdreich, 0,5 für eine Wand zum unbeheizten Nebenraum auf gleicher Höhe, 0,8 für eine Decke zum kalten Dachboden und 0 für einen beheizten Nachbarn.

Beispiel mit 40 m³ beheiztem Bruttovolumen und einem halben Luftwechsel je Stunde:

- Wände zur Außenluft: 38,20 × 1 × 1,0 = 38,20 W/K. Boden zum Erdreich: 12 × 0,5 × 0,6 = 3,60 W/K. Decke zur Außenluft: 12 × 0,25 × 1,0 = 3,00 W/K.
- Wärmebrücken: Zuschlag × angerechnete Fläche, hier 0,05 × 62,20 = 3,11 W/K. Zusammen mit den Bauteilen sind das 47,91 W/K.
- Lüftung: Lüftungsfaktor × beheiztes Bruttovolumen. Bei 0,6, 0,7 und 1,0 Luftwechseln je Stunde ist der Faktor 0,163, 0,190 bzw. 0,270. Sonst gilt 0,272 × Luftwechsel je Stunde. Hier also 0,272 × 0,5 × 40 = 5,44 W/K. Nicht das lichte Volumen aus der Raumliste einsetzen.
- Bei 20 °C innen und −10 °C außen beträgt der Unterschied 30 K. Geschätzte Heizlast: (47,91 + 5,44) × 30 = 1600,5 W, rund **1,60 kW**.

## Projekt über der Liste

Hat die Zeichnung einen Projektnamen oder eine Projektnummer, stehen beide über jeder Liste, in Excel, CSV und auf dem Papier. Wie sie einzugeben sind, steht in [zeichnungen.md](zeichnungen.md) unter „Projekt, Firma und Schriftfeld“. Ohne Projekt beginnt die Liste mit den Überschriften. Liest ein anderes Programm die CSV-Dateien ein, sind die zusätzlichen Zeilen am Anfang zu beachten.

## Weitere Listen

- Die U-Werte von Wänden, Dächern mit ihren Gauben und Decken mit allen Schichten (`uwert`): siehe [waende.md](waende.md).
- Die Bauteile um die beheizten Räume (`hüllliste`): siehe [oben](#bauteile-für-die-energieberatung).
- Die Bestellung für den Tischler (`fensterliste`): siehe [fenster.md](fenster.md).
- Die Eisenteilliste (`eisen`): siehe [verbindungen.md](verbindungen.md).
- Die Klammern, Nägel und Schrauben der Beplankung (`beplankungsliste`): siehe [waende.md](waende.md).
- Die Montageliste mit den Schrauben zwischen Elementen (`montageliste`): siehe [detailgruppen.md](detailgruppen.md#elemente-verschrauben).
- Die Liste der Baugruppen (`baugruppenliste`): siehe [baugruppen-ansichten.md](baugruppen-ansichten.md).
- Einzelteilblätter: siehe [zeichnungen.md](zeichnungen.md).
