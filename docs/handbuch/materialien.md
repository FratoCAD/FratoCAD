# Materialien

Die Materialliste ist die eine Stelle, aus der das Programm Gewicht, Farbe, übliche Querschnitte, Lagerlängen, Preise und die Werte für Wärme und Feuchte nimmt. Sie liefert Zeilen für Vollholz, Brettschichtholz, Platten, Dämmstoffe, Folien, Gipsplatten, Putz und Estrich, Mauerwerk, Stahl und Glas mit. Die Liste lässt sich ändern, mit eigenen Zeilen ergänzen und als CSV-Datei ausgeben, die Excel öffnet.

![Der Reiter Materialien in den Listen, mit den Werten der Zeile Buche](bilder/materialien.png)

Im Fenster steht sie im Reiter „Materialien“ der Listen (F4). Links stehen die Zeilen mit Name, Klasse, Dichte, λ, Preis und Herkunft (Zeichnung, Profil oder eingebaut), rechts die Werte der gewählten Zeile zum Ändern. Die eigenen Zeilen stehen oben, darunter die mitgelieferten nach ihrer Art: zuerst Vollholz, dann Leimholz, Platten, Dämmung, Folien und der Rest. „Zeigen“ beschränkt die Liste auf eine Art. Bei „Maserung“ erscheint jede als kleines Bild in der Farbe des Materials. Steht dort „Platte“ oder „Glatt“ und kennt das Programm den Stoff am Namen oder an der Art, zeigt es sein eigenes Muster: Dämmung als Lagen oder Perlen, Mauerwerk mit Fugen, Putz körnig. „Vollholz“, „Leimholz“, „Bretter“ und „Späne“ bleiben, wie gewählt. Eine Änderung an einer gemerkten oder eingebauten Zeile legt eine Zeile für diese Zeichnung an. „Für alle Zeichnungen merken“ hebt sie im eigenen Profil auf.

Im deutschen Fenster fragt das Programm bei „1.250“ in Dichte, Preis oder Wärmekapazität nach und lässt den alten Wert stehen. Stattdessen 1250 oder 1,25 schreiben. Bei Wärmeleitfähigkeit, µ und Sd ist ein einzelner Punkt ein Dezimalzeichen, auch bei drei Nachkommastellen. In der Befehlszeile gilt weiterhin die Schreibweise unten.

## Woher das Programm ein Material kennt

Das Material eines Holzes ist ein Name, der in den Eigenschaften oder mit `material=` eingetippt wird. Das Programm sucht ihn an vier Stellen, in dieser Reihenfolge:

1. die Zeilen der Zeichnung,
2. die Zeilen des eigenen Profils (gelten für jede neue Zeichnung),
3. die Zeilen im Katalogordner,
4. die mitgelieferten Zeilen.

Die Zeichnung merkt sich beim Speichern alle Zeilen, die ihre Teile brauchen. Öffnet jemand sie auf einem anderen Rechner, stimmen die Gewichte also auch dort. Preise kommen nicht mit in die Zeichnung, es sei denn, sie wurden in der Zeichnung selbst gesetzt.

Steht ein Name nirgends, kennt das Programm die Rohdichte nicht und nennt **kein Gewicht**. In den Listen bleibt die Zelle leer, die Summe zählt nur, was bekannt ist, und darunter steht „Ohne das Gewicht von 3 Teilen“ mit den Namen der Materialien. Die Rohdichte wie unten bei „Buche“ eintragen, dann stehen alle Gewichte da. Teile ganz ohne Material haben auch kein Gewicht. Der Knopf „Auswählen“ am Hinweis wählt sie aus, dann lässt sich ihnen in den Eigenschaften eines geben. Oder die Zeile abtippen, die im Hinweis steht, zum Beispiel:

<!-- frato: drawing ohne given balken 0;0;0 x3000 80x200 | balken 0;500;0 x3000 80x200 | balken 0;1000;0 x3000 80x200 -->
```
attribute #1-3 material=C24
```

<!-- frato: drawing main -->

## Eine Zeile setzen

Eine Zeile braucht einen Namen und beim ersten Mal eine Rohdichte in kg/m³. Alles andere ist freiwillig.

```
materialzeile Buche density=700 art=vollholz grain=glatt class=D30 sections="80x120 100x160" stock_lengths="4000 5000"
```

Der Name ist das erste Wort. Art und Maserung werden mit den vertrauten Wörtern geschrieben (`vollholz`, `leimholz`, `platte`, `dämmung`, `folie`, `mauerwerk`), oder den englischen Schlüsseln. Die Werte heißen so:

| Wert | Bedeutung |
|---|---|
| `name` | Name des Materials |
| `name_de` | deutscher Name, wenn der erste englisch ist |
| `aliases` | weitere Namen, getrennt durch `;`, ein `*` steht für beliebigen Text |
| `kind` | Art: `solid`, `glued`, `sheet`, `gypsum`, `insulation`, `mineral`, `masonry`, `concrete`, `plaster`, `covering`, `membrane`, `steel`, `glass`, `other`. Sie bestimmt auch, wie eine Schnittfläche aussieht |
| `class` | Festigkeitsklasse, zum Beispiel C24 |
| `density` | Rohdichte in kg/m³ |
| `lambda` | Wärmeleitfähigkeit λ in W/(mK), der Bemessungswert |
| `mu` | Diffusionswiderstand µ, eine Zahl oder zwei für feucht und trocken: `20/50` |
| `heat_capacity` | Wärmekapazität in J/(kgK) |
| `sd` | sd-Wert einer Folie in m, eine Zahl oder von und bis: `0.25/25` |
| `sections` | übliche Querschnitte, zum Beispiel `60x120 80x160` |
| `thicknesses` | übliche Dicken in mm |
| `sheets` | übliche Plattenformate, zum Beispiel `2500x1250`. Sind hier eigene eingetragen, wählen neue Wände die Plattenlänge daraus |
| `stock_lengths` | Lagerlängen in mm für den Zuschnittplan. Was hier eingetragen ist, geht vor den Einstellungen; nur was beim Zuschnittplan selbst eingetippt wird, geht noch davor. Die mitgelieferten Längen gelten erst, wenn weder hier noch in den Einstellungen etwas Eigenes steht: für Balken aus C24 5000, 7000, 8000, 9000, 10000, 11000 und 13000, für Bretter bis 40 Dicke und ab 80 Breite 3000, 4000 und 5000 |
| `price`, `unit` | Preis und wofür er gilt: `m3`, `m2`, `m` oder `stück`. In der deutschen Befehlszeile ist „1.250“ 1250, „1,25“ ist eins fünfundzwanzig; bei einem Tausenderpunkt sagt das Programm, wie es gelesen hat |
| `clear_price` | nimmt den Preis der Zeichnung wieder weg. Dann gilt der aus dem Profil, sonst der aus dem Katalogordner |
| `colour`, `grain` | Farbe und Maserung in der 3D-Ansicht: `timber`, `glued`, `planks`, `strands`, `board`, `plain` |
| `source` | woher die Werte stammen |

Das Feld „Material“ bei „Neue Hölzer“ und in den Eigenschaften schlägt beim Tippen Namen vor, das Feld „Querschnitt“ die üblichen Querschnitte des Materials davor.

Beim Setzen einer Zeile, die es schon gibt, bleibt alles Ungenannte, wie es war. Mit einer neuen Rohdichte ändern sich die Gewichte sofort. Rückgängig macht es wieder.

Eine Zeile ändert eine mitgelieferte, ohne sie zu löschen: Die Zeile der Zeichnung steht vor ihr. Ein Preis gehört dazu:

```
materialzeile Buche price=1200 unit=m3
```

## Wärme und Feuchte

Aus λ, µ und dem sd-Wert rechnet das Programm, wie gut ein Aufbau dämmt und wie dicht seine Schichten sind. Die mitgelieferten Zeilen haben Werte aus öffentlichen Tabellen. Dämmstoffe stehen nach ihrer Gruppe da: „Mineralwolle 035“ hat λ 0,035. Liegt das Datenblatt der Dämmung vor, den Bemessungswert eintragen, nicht den Nennwert (λD) des Herstellers.

```
materialzeile Hanfdämmung density=38 art=dämmstoff lambda=0.043 mu=1/2 heat_capacity=2100
materialzeile Klimabremse density=400 art=membrane sd=0.25/25
```

Was fehlt, bleibt leer. Leer heißt unbekannt, nie null. Mit `lambda=0`, `heat_capacity=0` oder leerem `mu=""` und `sd=""` wird ein Wert wieder weggenommen, im Fenster durch Leeren des Felds. Nennt ein Name einen anderen Wert als seine Zeile, zum Beispiel „PUR 030“ oder „Dampfbremse sd 10“, gilt der Wert als unbekannt. Dann eine eigene Zeile anlegen. OSB steht mit µ 30 bis 50 in den Tabellen, Hersteller geben für ihre Platten oft viel mehr an. Soll die Platte als Dampfbremse zählen, den Wert des Herstellers eintragen.

## Zeilen ansehen, merken und löschen

```
materialien shipped=nein
materialmerken Buche
materialzeilelöschen Buche
materialzeilelöschen Buche kept=ja
materialien shipped=ja
```

`materialien` öffnet den Reiter „Materialien“ in den Listen. Für Skripte nennt es die Zeilen der Zeichnung, des Profils und des Katalogordners, mit `shipped=ja` auch die mitgelieferten. `materialmerken` hebt die Zeile mit ihrem Preis für alle Zeichnungen auf (im Fenster: „Für alle Zeichnungen merken“). `materialzeilelöschen` löscht die Zeile der Zeichnung, mit `kept=ja` die gemerkte Zeile aus dem Profil. Mitgelieferte Zeilen bleiben, eine eigene Zeile für den Namen verdeckt sie.

## Materialien im Katalog

Ab der ersten Verwendung bleibt das Material aus dem Katalog bei der Zeichnung. Ändert die Werkstatt den Eintrag, zeigt das Programm beide Werte an. Es gelten weiter die Werte der Zeichnung. `materialzeile` ändert sie gezielt. Fehlt der Ordner, wiegt der Balken deshalb nicht weniger oder mehr.

Beim Ablegen kommen alle eigenen Zeilen aus dem eigenen Profil mit, auch wenn eine Zeile der Zeichnung sie verdeckt. Unveränderte mitgelieferte Zeilen bleiben draußen. Anders als beim normalen Dateiaustausch wird beim Holen das Profil ergänzt, nicht die Zeichnung.

<!-- frato: new -->
```
katalogordner C:\Zimmerei\Katalog
materialzeile Werkplatte density=610 price=80 unit=m3
materialmerken Werkplatte
materialienablegen Platten
materialienholen Platten
```

**Ohne Preise in beiden Richtungen:** `preise=ja` nur dann beim Ablegen **und** beim Holen angeben, wenn Preise mitkommen sollen. Beim Holen ohne Preise bleibt ein eigener Preis stehen. Wo keiner steht, gilt ein Preis aus dem Katalogordner auch ohne Holen. Weicht eine gleichnamige Zeile sonst ab, wird nichts übernommen. Das Holen ins Profil lässt sich nicht mit Strg+Z zurücknehmen.

Bei gleich guten Treffern gilt die Reihenfolge oben. Ein genauer Name geht vor einem einzelnen Wort, ein Wort vor einem Muster. Preise sucht das Programm getrennt. Bei doppelten Namen im Ordner gilt die alphabetisch erste Datei. Das Programm nennt beide; ausdrücklich holen lässt sich jede davon.

## Als Datei

```
materialaus materialien.csv sprache=de
materialein materialien.csv
```

`materialaus` schreibt alle Zeilen in eine Datei, die auf `.csv` endet. Eine Datei, die etwas anderes enthält, überschreibt es nicht. Jeder Name steht bei der Zeile, die in dieser Zeichnung für ihn gilt. Deutsch trennt mit Semikolon und hat das Dezimalkomma, englisch trennt mit Komma und hat den Dezimalpunkt. Die Datei hat UTF-8 mit Kennung, damit Excel die Umlaute richtig liest. Weitere Namen stehen mit `|` getrennt in einer Zelle, Listen wie Querschnitte und die beiden Werte von µ mit Leerzeichen.

`materialein` liest die Datei: Zeilen gleichen Namens werden ersetzt, die anderen kommen dazu. Was in der Datei steht, wie das Programm es schon kennt, ändert nichts. Wird die Liste ausgegeben und gleich wieder eingelesen, bleibt also alles, wie es war.

Eine eigene Zeile geht vor einer mitgelieferten, auch wenn die auf denselben Namen hört. Meinen zwei Zeilen der Datei dasselbe Material, nennt das Programm beide und sagt, welche gilt: bei gleichem Namen die letzte.

Eine Preisliste aus Excel braucht die Spalten „Name“, „Rohdichte“, „Preis“ und „Einheit“. Als Einheit gehen auch `cbm`, `fm`, `qm`, `lfm` und `Stk.` Kennt das Programm eine Einheit nicht, lässt es die Zeile weg und nennt sie. Spalten, mit denen es nichts anfangen kann, nennt es auch. Sieht eine davon nach dem Preis aus, etwa „Preis €/m³“, liest es die Datei nicht, damit kein Preis verloren geht. Hat die Datei gar keine Preise, bleiben die eigenen.

Das Programm erkennt Trennzeichen, Sprache der Kopfzeile und Dezimalzeichen selbst. „1.250,50“ und „1,250.50“ sind eindeutig. „1.250“ kann 1250 oder 1,25 heißen. Dann richtet es sich nach den anderen Zahlen der Datei, sonst nach ihrem Trennzeichen, und sagt, was es gelesen hat. Ist eine Zeile fehlerhaft, nennt es ihre Nummer, und es ändert sich nichts.

Eine Zelle, die mit `=`, `+`, `-` oder `@` beginnt, schreibt das Programm mit einem vorangestellten `'`, damit Excel sie nicht als Formel nimmt. Beim Einlesen fällt es wieder weg.

## Eigene Zeilen für jede Zeichnung

Zeilen im eigenen Profil gelten in jeder Zeichnung, bis die Zeichnung eine eigene Zeile gleichen Namens hat. Das Profil lässt sich nur im Fenster von Hand ändern, ein KI-Agent kann es nicht.
