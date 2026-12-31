# Bauantrag als Plan

`bauantrag` druckt alle Pläne des Hauses in eine PDF-Datei: Ansichten, Schnitte und Grundrisse. Wer an den Blättern noch arbeiten will, behält sie in der Zeichnung. Dann folgen sie dem Haus, und Änderungen von Hand bleiben. Diese Seite geht den ganzen Weg einmal durch. Was auf den Blättern steht, und alle Werte stehen unter [Pläne für den Bauantrag](zeichnungen.md#pläne-für-den-bauantrag).

Ein kleines Haus mit zwei Geschossen:

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
wand 0;0;2900 8000;0;2900
wand 8000;0;2900 8000;5000;2900
wand 8000;5000;2900 0;5000;2900
wand 0;5000;2900 0;0;2900
fensteröffnung 1 3000 2000 1200
```

## Die Blätter anlegen

1. Im Reiter „Auswerten“, Gruppe „Zeichnungen“, auf „bauantrag“ klicken oder das Wort tippen.
2. In der Zeile stehen die Werte, zum Beispiel Maßstab und Gelände. Ändern, was nicht passt.
3. Rechts daneben stehen zwei Knöpfe. „Drucken …“ fragt nach einer Datei und schreibt sie. „Als Plan behalten“ legt die Blätter in der Zeichnung an und öffnet das erste.

Dieselben zwei Knöpfe hat „grundriss“. Seine Grundrisse zeigen die Hölzer, die des Bauantrags geschlossene Wände. Darum sind beide nebeneinander möglich. Getippt entstehen die Blätter so:

<!-- frato: expect 1 "Plansatz „Bauantrag“" -->
```
bauantragplan name=Bauantrag ground=-300
planliste
```

Ist der Bauantrag schon gedruckt, braucht es keinen Neuanfang: `planbehalten` nimmt den Druck in die Zeichnung ([Einen gedruckten Plan übernehmen](zeichnungen.md)).

## Der Satz in der Liste

Alle Blätter eines Bauantrags bilden einen Plansatz. Er steht in den Listen (F4), Reiter „Ansichten“, Knopf „Pläne“. Er ist dort eine einzige Zeile mit Namen und Zahl der Blätter. Ein Klick darauf klappt ihn auf, noch einer zu. Mit der Tastatur geht das mit Strg+Rechts und Strg+Links.

- **Ein Blatt öffnen:** Doppelklick, Enter oder „Öffnen“. Dann bekommt es unter dem Modell einen Reiter mit seinem Platz, zum Beispiel „2/3 Schnitte“. Nur geöffnete Blätter haben einen Reiter. Ein Klick mit der mittleren Maustaste schließt ihn, ein Rechtsklick und „Reiter schließen“ auch. Das Blatt bleibt im Satz.
- **Ordnen:** Ein Blatt nach oben oder unten ziehen. Eine Linie zeigt, wohin es kommt. Auf der Zeile seines Satzes kommt es nach vorn. Mit Esc bleibt es, wo es war, ebenso beim Loslassen außerhalb der Liste oder auf einem anderen Satz. Reiter, Blattnummer und Druck richten sich sofort danach.
- **Rechtsklick auf den Satz:** umbenennen, drucken, auflösen oder mit allen Plänen löschen. Wird er aufgelöst, bleiben die Pläne einzeln in der Liste.
- **Rechtsklick auf ein Blatt:** Dort lässt es sich auch aus dem Satz nehmen. Der Plan bleibt. Zurück kommt es ebenso: Rechtsklick auf den einzelnen Plan, „In den Satz … aufnehmen“.

Zum Tippen alle Blätter in der neuen Folge nennen, mit den Nummern aus der Planliste. Hier kommen die Grundrisse nach vorn:

```
plansatz set=Bauantrag drawings=3,1,2
```

## Auf einem Blatt schreiben

Ein Blatt öffnen. Links daneben stehen die Werkzeuge: „Text“ für ein paar Worte, „Hinweis“ für Worte mit einem Pfeil auf ein Teil, dazu Linien, Wolken und Maße. Ketten lassen sich verschieben, und Entf blendet aus, was stört. Mehr dazu steht unter [Zeichnungen](zeichnungen.md).

```
implantext 40;60 "Fassade: Lärche, unbehandelt" on=sheet drawing=1
```

## Das Haus ändert sich

Das Fenster 250 zur Seite rücken:

```
fensteröffnung opening=1 position=3250
```

Ansicht, Schnitt und Grundriss zeichnen sich neu. Der eigene Text steht noch da.

- **Ein Geschoss fällt weg:** Hat es ein eigenes Blatt, wird dessen Zeile in der Liste grau und sagt warum. Das Blatt wird nicht gedruckt und zählt nicht mit; die anderen zählen neu. Kommt das Geschoss mit Strg+Z zurück, ist auch das Blatt mit allen Änderungen wieder da.
- **Ein Geschoss kommt dazu:** Über der Liste steht, welcher Grundriss fehlt. „Ergänzen“ zeichnet ihn auf ein eigenes Blatt. Von selbst kommt nichts dazu.
- **Das Gelände liegt anders:** Das lässt sich für alle Blätter auf einmal ändern.

```
bauantragplan plansatz=Bauantrag gelände=-500
```

## Drucken

Mit der rechten Maustaste auf den Satz und dann auf „Drucken …“ klicken. Als PDF kommen alle Blätter in der Folge der Liste in eine Datei, jedes mit seiner Nummer. Bei SVG und DXF entsteht je Blatt eine Datei.

```
plandrucken bauantrag.pdf set=Bauantrag
```

Den Druck vor dem Abgeben mit dem vergleichen, was die Bauaufsicht verlangt. Eine fehlende Angabe mit „Text“ dazuschreiben.

## Bestand, Abbruch und Neubau

Zuerst das Haus zeichnen, wie es steht. In diesem Beispiel weicht die fünfte Wand einer neuen Trennwand. In die erste Außenwand kommt eine Tür.

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
wand 0;2500 8000;2500 aufbau=inner
bestand alles
abbruch wand=5
wand 0;3000 8000;3000 aufbau=inner
tür 1 3700 breite=885
bauantrag umbau.pdf
bauantrag vorher.pdf stand=vorher
bauantrag nachher.pdf stand=nachher
```

Statt einer Wandnummer lässt sich ein Holz wählen. „Bestand“, „Abbruch“ und „Neubau“ gelten für die ganze Wand mit ihren jetzigen Öffnungen, die Decke, das Dach mit den Gauben, die Treppe, die Fachwerkwand, das Geländer, das Vordach, den Carport oder das einzelne freie Teil. „Neubau“ löscht die Marke. Kopien übernehmen die Marke; neu gezeichnete Teile haben keine.

**Neue Gaube auf einem bestehenden Dach:** Auch eine später eingesetzte Gaube zählt zum Bestand. Weder die Gaube noch eine neue Dämmschicht lassen sich einzeln als Neubau kennzeichnen. Beides gesondert bestellen.

Im Grundriss steht Grau mit schrägen Strichen für Bestand, Gelb gestrichelt für Abbruch und Rot mit Kreuzschraffur für Neubau. Zwischen den Türleibungen ist gelb, was aus der alten Wand herauskommt. Nur den Durchbruch zuzumauern oder eine einzelne Schicht abzubrechen ist nicht vorgesehen.

Ansichten und Schnitte zeigen den Zustand nach dem Umbau ohne Farbzeichen. Abbruch und Neubau zeigt der Grundriss. Beim Umbau zählen die Maße und Raumflächen von nachher. „Vorher“ und „Nachher“ zeigen jeweils nur einen Stand, ohne Farbzeichen. Der Plansatz merkt sich den Stand auch ohne Marken. Ohne Marken zeigen alle drei das ganze Haus. `stand=umbau` stellt den Satz zurück.

Bestellung, Kosten, Zuschnitt und Verladung zählen nur Neues. Das gilt auch für Dämmung, Beschläge, Befestigungsmittel und Fenster. Das Holz für neue Öffnungen in alten Wänden gesondert bestellen. Teilepläne, Element- und Zeichnungslisten sowie IFC, STEP, STL und GLB enthalten alle drei Bauzustände. Als Stückzahl steht auf den Blättern nur, was herzustellen ist, und klein darunter der Rest: „Dazu 1 Bestand, 1 Abbruch“. Auf Plänen steht dort auch, was zugekauft ist, zum Beispiel ein Fenster. In der Elementliste zählt der Abbruch nicht in der Summe. Für eine Wand, die wegkommt, zeichnet „pläne“ kein Blatt; Meldung und Zeichnungsliste nennen sie: „Ohne Plan: 1 Abbruch (Wand 7)“. BTLx enthält nur Neues; Hölzer aus dem Bestand kommen hinein, wenn sie gewählt sind. Die Produktionsliste trennt Bestand, Abbruch und Neubau, ihre Preissumme enthält alle drei. Mit `state=demolished` enthält sie nur den Abbruch, mit `state=after` nur die Teile, die nachher stehen. Was wegkommt, zählt weder für die Räume und den Wärmebedarf noch für die Kranlast.
