# Umwehrung

Ein Geländer dort, wo jemand hinunterfallen kann: um das Treppenloch, an der Galerie, am Balkon, an der Terrasse. Es besteht aus Pfosten, Handlauf, Untergurt und Stäben. Es bleibt eine Umwehrung: Jedes Maß lässt sich später ändern, und die Hölzer kommen in Listen, Pläne und Dateien wie die einer Treppe. Das Geländer neben den Stufen gehört zur Treppe, siehe [treppen.md](treppen.md).

**Das Programm prüft nicht, wie hoch eine Umwehrung sein muss und ob sie jemanden hält.** 900 hoch und höchstens 120 zwischen den Stäben sind übliche Maße für Wohnhäuser. Bei großer Absturzhöhe und in anderen Gebäuden wird mehr verlangt. Was gilt, steht in der Bauordnung des Landes. Das klärt, wer für den Bau verantwortlich ist.

## Entlang einer Kante

Knopf „umwehrung“. Die Punkte der Kante angeben, einen nach dem anderen, und zum Schluss Enter. Alle liegen auf einer Höhe, das ist die Oberkante des Bodens. Ein Beispiel für eine Galerie auf 2700, mit einer Ecke:

<!-- frato: new -->
```
umwehrung 0;0;2700 5000;0;2700 5000;3000;2700
```

Die Linie ist die Kante des Bodens. Die Umwehrung steht auf der Seite, zu der die Linie abbiegt, an einer geraden Linie links davon, in Laufrichtung der Linie gesehen. Die Außenseite der Pfosten liegt 20 hinter der Kante. Steht sie auf der falschen Seite, wird sie umgedreht: `umwehrungsdaten 1 seite=right`<!-- frato: run -->.

<!-- frato: new table 2 -->
| Aufgabe | Eingabe |
|---|---|
| Ringsum, zum Beispiel um eine Dachterrasse | `umwehrung 0;0 5000;0 5000;4000 0;4000 closed=ja` |
| Mit einer Lücke für eine Tür, 900 breit | `umwehrung 0;0 5000;0 gaps=1000;1900` |
| Mit zwei Lücken | `umwehrung 0;0 8000;0 gaps="1000;1900 4000;4900"` |
| Mit senkrechten Brettern | `umwehrung 0;0 5000;0 füllung=boards` |
| Mit liegenden Riegeln | `umwehrung 0;0 5000;0 füllung=rails` |
| Nur Pfosten und Handlauf | `umwehrung 0;0 5000;0 füllung=none lower_rail=0` |

Eine Lücke wird mit zwei Abständen angegeben, vom Anfang der Linie an gemessen. An beiden Seiten steht ein Pfosten, dazwischen bleibt genau so viel frei wie angegeben.

## Um das Treppenloch

Führt die Treppe durch eine Öffnung in der Decke, kennt das Programm die Kante schon:

<!-- frato: new given decke 0;0 4000;0 4000;6000 0;6000 height=2500 | treppe 2000;1000 2000;5000 | treppenloch 1500;1448 2500;4725 floor=1 -->
```
umwehrung stair=1
```

Wo die Treppe auf den Boden führt, bleibt es offen. Auch diese Seiten bekommen keine Umwehrung, und eine Meldung sagt das:

- Seiten, an denen eine Wand entlangläuft.
- Seiten, neben denen kein Boden ist.

Teilt eine Wand die Umwehrung in zwei Stücke, entsteht das längere. Für das andere nennt die Meldung die Zeile zum Eintippen, mit den angegebenen Maßen.

Hat die Treppe oben einen Pfosten für ihr eigenes Geländer, schließt die Umwehrung an ihn an. Einen zweiten Pfosten daneben gibt es nicht.

Wird die Öffnung verschoben, ohne ihre Größe zu ändern, geht die Umwehrung mit, außer bei `mitnehmen=nein`. Eine von Hand gezeichnete geht nur mit, wenn sie auf Bodenhöhe ganz am Öffnungsrand verläuft.

**Wird die Decke angehoben, geht sie mit hoch. Bei jeder anderen Änderung an Treppe, Öffnung oder Decke bleibt sie stehen.** Das Programm meldet einmal, dass sie nicht mehr passt. Diese Zeile stellt sie neu um die Öffnung:

```
umwehrungsdaten 1 from_stair=ja
```

Ist die Treppe länger geworden als ihre Öffnung, nennt die Meldung zuerst die Zeile für die Öffnung.

Wird alles zusammen verschoben, passt sie weiter, und es kommt keine Meldung.

## Umwehrung ändern

Knopf „umwehrungsdaten“. Gibt es nur eine Umwehrung, genügt es zu nennen, was sich ändert. Sonst steht zuerst ihre Nummer, oder eines ihrer Hölzer wird gewählt. In den Listen (F4) steht sie unter „Konstruktionen“, und dort lassen sich ihre Maße auch ändern.

<!-- frato: new given umwehrung 0;0 5000;0 5000;3000 -->
```
umwehrungsdaten 1 rail_height=1000
umwehrungsdaten 1 abstand=1200
umwehrungsdaten 1 posts=2
umwehrungsdaten 1 gaps=1000;1900
umwehrungsdaten 1 gaps=keine
umwehrungsdaten 1 linie=0;0 6000;0 6000;3000
```

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `rail_height` | Oberkante des Handlaufs über dem Boden | 900 |
| `inset` | Abstand der Pfosten von der Kante | 20 |
| `post` | Dicke der Pfosten | 80 |
| `spacing` | größter Abstand der Pfosten, von Mitte zu Mitte | 1500 |
| `posts` | statt `spacing`: Anzahl der Pfosten dazwischen, auf jedem geraden Stück; eine Lücke teilt es in zwei Stücke | |
| `rail_width`, `rail_thickness` | Breite und Dicke des Handlaufs | 80, 40 |
| `longest` | längstes Stück des Handlaufs | längste Lagerlänge des Materials |
| `lower_rail`, `lower_width` | Höhe und Breite des Untergurts; Höhe `0`: keiner, die Stäbe stehen dann auf dem Boden | 60, 40 |
| `lower_gap` | Luft unter dem Untergurt | 80 |
| `infill` | Füllung: `balusters` Stäbe, `boards` Bretter, `rails` Riegel, `none` keine | `balusters` |
| `baluster`, `baluster_gap` | Dicke der Stäbe und größter Abstand dazwischen | 30, 120 |
| `brettbreite`, `brettdicke`, `board_gap` | Größte Brettbreite, Dicke und größte Fuge. Wären die Fugen zu eng, schneidet das Programm alle Bretter im Feld gleichmäßig schmaler | 120, 20, 20 |
| `bar_height`, `sprossenbreite` | Höhe und Dicke der Riegel | 60, 30 |

Zwischen zwei Pfosten sind alle Abstände gleich und nie größer als eingestellt. Stehen zwei Pfosten so nah beieinander, kommt nichts dazwischen. Neben einer spitzen Ecke kann ein Stab weiter weg vom schrägen Pfosten stehen. Passt dort keiner hin, nennt das Programm die kürzeste Länge, mit der es geht. An den Ecken ist der Handlauf auf Gehrung geschnitten. Über die Pfosten dazwischen läuft er durch. Wird er länger als `longest`, ist er über der Mitte eines Pfostens stumpf gestoßen.

Was an einem Holz von Hand geändert wurde, bleibt, solange es das Holz gibt. Fällt es weg, nennt das Programm, welche Änderung verloren geht. `umwehrungweg 1`<!-- frato: run --> löscht die Umwehrung mit allen Hölzern.

Höhe, Pfosten, Pfostenabstand und Stäbe, die immer gelten sollen, einmal in den Einstellungen (Strg+,) auf der Seite „Treppen und Geländer“ einstellen, oder mit `umwehrungüblich umwehrungshöhe=1000 pfostenabstand=1200`. Sie gelten für jede neue Umwehrung, nicht für die vorhandenen. Die Vorgaben in der Tabelle sind die ausgelieferten. Bei weniger als 900 Höhe oder mehr als 120 Abstand kommt ein Hinweis, wenn diese Maße eingestellt oder aus den Einstellungen übernommen werden. Der Abstandshinweis gilt nur für Stäbe und liegende Riegel.

Eigene Maße lassen sich als Vorgabe merken, wie bei jedem Befehl, siehe [verbindungen.md](verbindungen.md).

## Zeichnen und auflisten

In den Listen stehen die Hölzer in der Gruppe der Umwehrung unter „Pfosten“ und „Geländer“. Für einen Plan alle Hölzer wählen und den Knopf „übersicht“ nehmen, siehe [zeichnungen.md](zeichnungen.md). In einer IFC-Datei ist sie ein Geländer.

## Grenzen

- Handlauf, Untergurt und Stäbe stoßen stumpf an. Zapfen, Schrauben und Winkel am Boden müssen von Hand gesetzt werden, siehe [verbindungen.md](verbindungen.md).
- Die Kante tippen oder ihre Ecken anklicken. Eine ganze Kante auf einmal anzuklicken, geht noch nicht.
- Noch nicht dabei: schräge Umwehrungen, Geländer aus Glas oder Stahl, runde Handläufe, Kappen auf Pfosten.
