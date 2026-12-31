# Teile wiederverwenden

Ein Torrahmen, ein Carportfeld, eine Treppe, ein Pfosten mit seinem Fuß: Vieles wird einmal gezeichnet und oft gebraucht. Dafür gibt es drei Wege. Die **Zwischenablage** holt Teile schnell in eine andere Zeichnung. Mit **Zeichnung einfügen** kommt eine ganze Datei herein. Im **Katalog** liegen Teile mit Bild, die immer wieder gebraucht werden.

Das Beispiel ist ein Rahmen aus zwei Pfosten und einem Rähm mit Zapfen:

<!-- frato: new -->
```
balken 0;0;0 0;0;2400 120x120 name=Pfosten
balken 3000;0;0 3000;0;2400 120x120 name=Pfosten
balken -300;0;2400 3420;0;2400 120x200 name=Rähm
zapfen #1 #3
zapfen #2 #3
```

## Was mitkommt

Mit den gewählten Teilen kommen ihre Verbindungen, Schnitte, Bohrungen und Verbindungsmittel mit, dazu Namen, Farben, eigene Felder und geänderte Materialien. Sind von einer Wand, einem Dach, einer Decke oder einer Treppe **alle** Teile gewählt, kommt sie als Ganzes mit und lässt sich in der anderen Zeichnung weiter ändern. Fehlt ein Teil, kommen die anderen als einfache Hölzer.

Nicht mit kommen Nummern der Positionen, Pläne und Hilfen. Eine Verbindung bleibt zurück, wenn eines ihrer Hölzer nicht gewählt ist. Das Programm nennt, was zurückbleibt.

In der anderen Zeichnung ändert sich nichts, was schon da ist. Hat sie ein Material oder ein eigenes Feld mit demselben Namen und anderen Werten, gelten die Werte dieser Zeichnung, und eine Meldung nennt den Unterschied.

## Mit Strg+C und Strg+V

1. Teile wählen. Zuletzt auf die Ecke klicken, an der sie gehalten werden sollen: Das wird der Basispunkt.
2. Strg+C.
3. In die andere Zeichnung wechseln, auch in einem zweiten Fenster von FratoCAD, und Strg+V drücken. Die Teile hängen durchsichtig am Zeiger.
4. Ein Klick setzt sie ab. Fangen, Achsen und getippte Punkte gehen wie beim Kopieren. Danach hängt das nächste Stück am Zeiger, bis Esc.

Vor dem Absetzen lassen sich die Teile drehen: In der Befehlszeile auf „Gedreht um“ klicken und die Grad tippen, zum Beispiel 90. Der Winkel bleibt für die nächsten Stücke. Jedes Absetzen ist ein Schritt für Strg+Z.

Beim Schreiben in ein Feld oder in die Befehlszeile wirken Strg+C und Strg+V wie immer auf den Text.

Die Knöpfe heißen „kopieren (Strg+C)“ und „einfügen (Strg+V)“ und stehen im Reiter „Konstruieren“ unter „Zwischenablage“. Getippt heißen die Befehle `merken` und `einsetzen`; `einfügen` allein geht auch, solange etwas in der Zwischenablage ist. `kopieren` dagegen setzt die Teile im Abstand daneben ([konstruieren.md](konstruieren.md)). Hier kommt der Rahmen noch einmal 6 m weiter, dann um 90° gedreht:

<!-- frato: expect 2 elements=6 expect 3 elements=9 -->
```
merken #1-3 basispunkt=0;0;0
einsetzen 6000;0;0
einsetzen 12000;0;0 90
```

Ohne Basispunkt nimmt das Programm die Ecke links vorne unten vom Kasten um alle Teile.

## Eine Zeichnung in eine andere einfügen

`einfügen` mit einem Dateinamen holt eine ganze Datei. Sie hängt mit ihrem Basispunkt am Zeiger. Wo der liegt, legt `teildaten` in der Datei selbst fest, zusammen mit einer Bemerkung:

```
teildaten basispunkt=3000;0;0 bemerkung="Rahmen, rechter Pfosten"
speichern C:\Zimmerei\rahmen.frato
```

In einer neuen Zeichnung:

<!-- frato: new -->
<!-- frato: expect 1 elements=9 -->
```
einfügen C:\Zimmerei\rahmen.frato 0;0;0
```

Der Knopf „zeichnung einfügen“ fragt zuerst nach der Datei und dann nach dem Platz. Es kommt alles, was im Modell steht, auch Ausgeblendetes. Pläne, Hilfen und gemerkte Ansichten bleiben in ihrer Datei.

## Der Katalog

Der Katalog ist ein Ordner auf dem eigenen Rechner, und jedes Teil darin eine gewöhnliche Zeichnung. Unterordner sind Gruppen. Er erscheint in der Liste „Katalog“ neben den anderen Listen, oder mit dem Befehl `katalog`: links die Gruppen, rechts die Teile mit Bild, darüber ein Feld zum Suchen nach dem Namen.

![Der Katalog mit Gruppen und Bildern](bilder/katalog.png)

- **Ein Teil ablegen:** Teile wählen, Knopf „In den Katalog legen“, Name und Gruppe eintippen. Ein Bild macht das Programm von selbst. Preise, die in der Zeichnung für die Materialien des Teils eingetragen sind, gehen mit. Ohne Angabe eines Basispunkts beim Ablegen nimmt das Programm den gezeichneten Anfang des zuerst gewählten Balkens. Eine vorher angeklickte Ecke zählt dabei nicht wie bei Strg+C.
- **Auch ohne die Liste:** Dieselben Knöpfe stehen im Reiter „Austauschen“, Gruppe „Katalog“.
- **Ein Teil holen:** Auf das Bild klicken. Das Teil hängt am Zeiger wie nach Strg+V. Der Knopf „katalogteil“ zeigt dieselben Teile als Liste; dort ein Stück vom Namen tippen.
- **Name, Gruppe, Bemerkung:** Nach dem Klick auf ein Teil stehen sie unter den Bildern und lassen sich dort ändern.
- **Ein Teil ändern:** Seine Datei wie jede Zeichnung öffnen und speichern. Was schon in anderen Zeichnungen steht, bleibt, wie es ist.

Soll der Katalog auf dem Netzlaufwerk der Werkstatt liegen, damit ihn alle benutzen, den Ordner mit dem Knopf „Ordner des Katalogs“ wählen. Das Programm merkt ihn sich. Den Ordner muss es schon geben. Was andere ablegen, erscheint beim Wechsel zum Katalog oder bei der Rückkehr ins Fenster.

Zum Tippen:

<!-- frato: new -->
<!-- frato: given balken 0;0;0 0;0;2400 120x120 name=Pfosten | balken 3000;0;0 3000;0;2400 120x120 name=Pfosten | balken -300;0;2400 3420;0;2400 120x200 name=Rähm -->
<!-- frato: table 2 expect 4 elements=6 -->
| Aufgabe | Eingabe |
|---|---|
| Den Ordner wählen | `katalogordner C:\Zimmerei\Katalog` |
| Drei Hölzer als „Tor“ in die Gruppe „Rahmen“ legen | `inkatalog Tor gruppe=Rahmen bemerkung="3 m breit" hölzer=#1-3 basispunkt=0;0;0` |
| Nachsehen, was im Katalog liegt | `katalogliste` |
| Das Tor bei 0, 6000 absetzen | `katalogteil Rahmen/Tor 0;6000;0` |
| Umbenennen | `katalogändern Rahmen/Tor name="Tor 3 m"` |
| Löschen | `katalogteilweg "Rahmen/Tor 3 m"` |

Gibt es schon ein Teil mit diesem Namen, fragt das Programm nicht, sondern lehnt ab. Mit `replace=ja` ersetzt `inkatalog` das alte.

Gelöschte Teile sind nicht verloren: Ihre Dateien liegen im Katalog im Ordner `.deleted`. Wer sie wieder braucht, schiebt sie im Explorer zurück.

## Was die Werkstatt gemeinsam nutzt

Neben den Teilen liegen vier Ordner: **Materialien**, **Details**, **Vorgaben** und **Zeichnungsvorlagen**. Sie entstehen erst beim Ablegen. Diese Namen sind auf der obersten Ebene keine Teilegruppen. Liegen dort schon Teile, nur die Teile in eine andere Gruppe verschieben, etwa „Alte Details“. Die gemeinsamen Einträge an ihrem Platz lassen. Es wird nichts verschoben oder gelöscht. Unter „Rahmen“ darf eine Gruppe weiterhin „Details“ heißen.

Beim Ablegen und Holen nur den Namen angeben, ohne Ordner und Dateiendung. Die Detailgruppe kommt aus dem eigenen Profil. Der Name im Katalog darf anders lauten:

```
wand 0;0;0 5000;0;0 aufbau=inner
ständerwerk 1 ständerabstand=500
detailsmerken Trennwand wand=1
detailsablegen Innen gruppe=Trennwand
detailsholen Innen
```

Eine Wand übernimmt die verwendete Gruppe auch ohne Holen in die Zeichnung. Mit dem Holen bleibt sie im Profil verfügbar, selbst wenn das Netzlaufwerk fehlt. Eine andere Gruppe mit demselben Namen oder derselben Kennung im Profil wird nicht ersetzt. Für [Materialien und Preise](materialien.md) gibt es eigene Befehle.

Vorgaben wirken erst nach dem Holen. Das Beispiel legt alle Vorgaben der Zeichnung ab, ändert einen Wert und holt den alten Stand zurück:

```
vorgabe zapfen Z play=2
vorgabenablegen Abbund
vorgabe zapfen Z play=5
vorgabenholen Abbund
```

Das Programm nennt ersetzte Vorgaben. Strg+Z nimmt das Einlesen auf einmal zurück, nicht das Schreiben einer Datei. Eine Zeichnungsvorlage enthält die ganze Zeichnung samt Plänen und Vorgaben, aber keine Materialpreise. Zuerst die eigene Arbeit speichern:

```
vorlageablegen Halle
katalogliste art=Zeichnungsvorlage name=Halle
speichern C:\Zimmerei\Entwurf.frato
neu vorlage=Halle
```

Die neue Zeichnung hat noch keinen Dateinamen. Die übliche Vorlage bleibt eingestellt. Ein beschädigtes Vorbild lässt die bisherige Zeichnung stehen.

**Ersetzen:** Ohne Stand legt der Befehl nur neue Dateien an. Den Stand wie oben mit Art und Name abfragen. Für Skripte heißt der zurückgegebene Wert `revision`. Ihn beim Ablegen mit `stand=` angeben. Hat sich die Datei inzwischen geändert, sie erneut lesen. Ein nicht erreichbarer Ordner bleibt eingestellt. `katalogliste` liest ihn neu. Aus einem schreibgeschützten Katalog lässt sich weiterhin holen.

## Was noch nicht geht

- Ein Teil beim Absetzen in Länge oder Breite ändern. Zuerst absetzen und danach ändern, zum Beispiel mit `strecken`.
- Abgesetzte Teile folgen nicht, wenn sich die Datei im Katalog ändert.
- Kataloge von Herstellern und mitgelieferte Teile gibt es nicht.
- Strg+X schneidet keine Teile aus. Stattdessen Strg+C und Entf nehmen.
