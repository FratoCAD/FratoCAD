# Diese Alpha

Vor dem Zuschnitt Maße und Stückzahlen prüfen. Weiter unten steht, wo auch ohne Warnung Fehler möglich sind.

## Neu seit 0.9.0

FratoCAD 0.9.1 ist eine Alpha-Version für Windows 10 und 11 (64 Bit). Das Dateiformat bleibt bei Version 9. Zeichnungen aus 0.9.0 und 0.9.1 lassen sich in beiden Versionen öffnen.

- Dachöffnungen bleiben auf der gewählten Dachfläche und im richtigen Geschoss. Beim Seitenwechsel bleibt die Gaubenhöhe erhalten. Gaubenfenster und Dachflächenfenster werden getrennt erfasst.
- Die Linien des Holzrahmens bleiben erhalten. Bei Öffnungen zählt die nächstgelegene Fläche.
- Geht bei einer Änderung Handarbeit verloren, nennt der Hinweis die betroffenen Bearbeitungen. Verbindungen, die sich nicht wieder einlesen lassen, werden abgewiesen.
- Senkungen bieten auch an den Ecken des Schraubenkopfs Platz und bleiben in BTLx erhalten. Beim Einlesen bilden zwei Taschen wieder die gemeinsame Kerve am Gratsparren.
- Beim Nachdruck werden nur veraltete Einzelteilpläne neu ausgegeben. Ein Hinweis nennt lose Balken über der Schnittebene, die im Plan fehlen.
- An Deckenkanten zählt das tatsächliche Auflager von Wand und Unterzug.
- Raumliste und Verladeplan weisen unzulässige Filter zurück, statt alles auszugeben. Für Dachöffnungen gilt nur eine Art der Positionsangabe auf einmal.
- Materialgewichte bleiben je Zeichnung erhalten, auch bei mehreren Fenstern. Die Hilfe im Installer führt zur öffentlichen Projektseite.
- Die Bestellsumme berücksichtigt Einkaufsmaße und weist auf fehlende Preise hin.
- Für den Wärmeverlust zählen die aktiven Schichten und die tatsächlich vorhandenen Wandhölzer.
- Die lichte Höhe berücksichtigt gekürzte Balken. Hinweise und Höhenkoten bleiben in der zugehörigen Ansicht.
- Unterschiedliche Bohrungen ergeben getrennte Positionen. Beim Export bleiben Beschläge und Bearbeitungen unterscheidbar.
- Nach dem Verschieben einer Trennwand nennt ein Hinweis die Lücke am Wandende.
- Sicherheit: Programmbibliotheken werden nur noch aus Windows und dem Programmordner geladen. Zeichnungsdateien mit unplausiblen Größenangaben werden vor dem Einlesen abgelehnt, und Text in CSV-Tabellen gilt in Tabellenprogrammen nicht als Formel. Das Update wird für alle Installationen empfohlen.

## Neu seit 0.8.0

FratoCAD 0.9.0 ist eine Alpha-Version für Windows 10 und 11 (64 Bit). Die Version steht im Fenstertitel. Fehlt sie dort, läuft eine ältere Version.

**Installation:** Das Handbuch liegt als `Handbuch.html` und `Manual.html` bei. Das Programm ist nicht für Windows signiert. Meldet SmartScreen „Der Computer wurde durch Windows geschützt“, „Weitere Informationen“ und dann „Trotzdem ausführen“ wählen. Sperrt die „Intelligente App-Steuerung“ (Smart App Control) in Windows 11 das nicht signierte Programm, lässt es sich nicht starten. Eine Ausnahme für einzelne Programme gibt es dort nicht.

**Umbau und Bestand**

- **Bestand, Abbruch und Neubau:** `bestand` und `abbruch` kennzeichnen ganze Wände, Decken, Dächer, Treppen oder einzelne Teile. Nur im Umbaugrundriss erscheint Bestand grau, Abbruch gelb gestrichelt und Neubau rot. Der Bauantrag zeigt wahlweise den Zustand vorher, nachher oder den Umbau ([bauantrag-plan.md](bauantrag-plan.md#bestand-abbruch-und-neubau)).
- **Listen beim Umbau:** Bestellung, Materialkosten, Zuschnitt und Verladung zählen nur Neubau. Für BTLx Bestandshölzer eigens auswählen. Meldungen fassen zusammen, was fehlt.
- **Massive Wände** aus Mauerwerk oder Beton, mit Putz und Dämmung. Nettofläche und Volumen stehen in der Produktionsliste ([waende.md](waende.md)).
- **Schiefe Böden:** `decke` und `deckendaten` nehmen mit `höhen` die gemessenen Höhen der Ecken an. Die Antwort nennt Gefälle und Abweichungen.
- **Decke an den Kehlbalken:** Mit `kehldecke=kehlbalken` bei `dachaufbau` endet der Raum an der waagerechten Bekleidung. Der Schnitt zeigt auch das Dach darüber.

**Handarbeit am Holz**

- **Neue Bohrungen, Schrauben und Ausklinkungen** an Schwellen, Rähmen, Balken, Sparren und Latten bleiben bei Längenänderungen an ihrer Stelle im Gebäude. Bohrungen in Ständern folgen dem näheren Ende.
- **Bezug:** Die Eigenschaften einer Bearbeitung zeigen, woran sie hängt, zum Beispiel „frei“, „Holzende“ oder „Öffnung 1“. Wo es möglich ist, lässt sich die Bearbeitung dort an ein Holzende binden oder davon lösen, ohne sie zu verschieben. Offene Absätze bleiben am Ende.
- **Neue Teilung oder Maße:** Ändern sich Abstand oder Teilungsseite von Sparren, Balken, Ständern oder Latten, Dachüberstand, Dachneigung oder Wandhöhe, bleibt Handarbeit am jeweiligen Holz. Fällt das Holz weg, nennt das Programm die Bearbeitung. Danach `kollision` aufrufen: Was in ein stark gekürztes Holz nicht mehr passt, wird nicht immer sofort gemeldet.
- **Mehrere Verbindungen auf einmal ändern,** wenn sie von gleicher Art sind. Geht es bei einer nicht, bleiben alle, wie sie sind ([verbindungen.md](verbindungen.md)).
- **Platten aller Wände** lassen sich auf einmal befestigen. Das Programm nennt Wände ohne diese Lage.
- **Wechsel in neuen Dächern** werden an Dachfenstern, Schornsteinen und Gauben nach Möglichkeit gleich verschraubt. Das Programm meldet fehlende Anschlüsse. Schrauben ins Hirnholz brauchen eine Zulassung, die das erlaubt.

**Programm und Werkstatt**

- **Neue Versionen:** Das Programm sieht einmal am Tag bei GitHub nach, ob unter FratoCAD/FratoCAD eine neue Version liegt, und meldet sie mit Nummer, Datum und „Was ist neu“. Ohne Zustimmung wird kein Installer geladen oder gestartet. Mit Installer: „Laden“, dann „Jetzt installieren“; vorher prüft das Programm die Signatur des Projekts. Die Version ohne Installation führt nur zur Download-Seite. Die Anfrage nennt nur den Namen „FratoCAD“, nichts über Benutzer oder Zeichnungen; GitHub sieht wie bei jedem Aufruf die IP-Adresse. Solange dort keine Version veröffentlicht ist, findet die Suche nichts.
- **Suche ausschalten:** In den Einstellungen (Strg+,) unter „Über FratoCAD“ die Option „Nach neuen Versionen sehen“ ausschalten oder `versionssuche nein` eingeben. `neueversion` sieht sofort nach ([erste-schritte.md](erste-schritte.md#neue-versionen)).
- **Gemeinsamer Ordner:** Materialien, Details, Vorgaben und Zeichnungsvorlagen lassen sich in der Werkstatt gemeinsam nutzen ([wiederverwenden.md](wiederverwenden.md#was-die-werkstatt-gemeinsam-nutzt)). Preise gehen nur auf ausdrückliche Angabe mit.
- **Oben rechts** stehen Suche, Hilfe, Listen, Eigenschaften und Einstellungen. Bei freigegebenem KI-Zugang kommt dessen Anzeige dazu. Handbuch, Übungen, Beispiel, KI-Zugang und neue Versionen stehen unter Hilfe.
- **Der erste Start** richtet sich bei Sprache und Farben nach Windows: Deutsch bei deutscher Sprache, sonst Englisch, dazu helle oder dunkle Farben. Vorhandene Einstellungen bleiben. Unter „Hintergrund und Farben“ lässt sich „wie Windows“ wählen ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **Neues Programmsymbol** und neues Startbild. Mehr Platz für die Beschriftungen der Werkzeugleiste auf kleinen Bildschirmen.

**Was anders geht als in 0.8.0**

- **Dateien:** Zeichnungen aus 0.2.0 bis 0.8.0 lassen sich öffnen. Umgekehrt kann 0.8.0 Zeichnungen ablehnen, die in 0.9.0 neu angelegt oder geändert wurden (Dateiversion 9). Dafür reicht schon ein neues Dach, eine neue Decke, eine neue Bohrung oder ein Bauteil im Bestand. Für die weitere Arbeit mit 0.8.0 ist eine Kopie nötig.
- **Bei Längenänderungen** konnten die oben genannten Bearbeitungen in 0.8.0 mit dem Ende wandern. Wird die ganze Wand, die Decke oder das Dach verschoben oder gedreht, gehen die Bearbeitungen auch in 0.9.0 mit.
- **Fasen und Ausklinkungen über die ganze Länge** behalten beide Enden.
- **Schrägschnitte und Absätze** bleiben an ihrem Holzende oder ihrer Öffnung, auch wenn das Holz geteilt wird. Schnitte, die dabei wegfallen, werden genannt.
- **Pläne aus älteren Zeichnungen:** Einmal nach dem Öffnen gelten fast alle Element- und Schnittpläne aus 0.8.0 und älter als veraltet, auch wenn an der Zeichnung nichts geändert wurde. Bei Ausdrucken kann stehen, dass nicht bekannt ist, ob sie noch stimmen. `pläneerneuern` zeichnet sie neu; für den Bauantrag und die Ladeblätter gelten `bauantrag` und `ladeblätter`.
- **Wechsel in älteren Dächern** bleiben ohne Verbindung. Bei neuen Öffnungen nennt das Programm die Zahl der Wechsel ohne Verbindung und den Befehl für die Anschlüsse.
- **U-Wert von Wänden:** Der Holzanteil richtet sich nach den gebauten Wandenden. Bei Wänden, die über eine Ecke laufen, ändert sich der U-Wert leicht.
- **Listen und BTLx** sagen nach Art und Anzahl, was sie weglassen, mit Beispielen. BTLx zählt nur Teile, die in der Datei stehen.
- **Elementpläne** zeigen auch bei ungeteilten Wänden und Decken Anschlagpunkte, Gewicht und Schwerpunkt.

**Ältere Zeichnungen prüfen**

Erneutes Öffnen behebt keine Fehler. Zuerst die betroffenen Hölzer prüfen und nötigenfalls berichtigen. Danach Listen (auch Dach- und Dämmstofflisten), Pläne und BTLx-Dateien neu ausgeben.

- **Bohrungen in Sparren** konnten verrutschen, wenn dort später ein Schornstein oder Dachfenster entstand. In 0.9.0 gesetzte Bohrungen bleiben an ihrer Stelle.
- **Entfernte Öffnungen:** Schnitte und Absätze an den geteilten Hölzern konnten danach das ganze Holz kürzen.
- **Konterlatten auf Dachflächen über 5 m Länge** konnten bis zu 85 cm verlieren, wenn sie am Stoß und die Sparren an der Traufe gekürzt waren und das Dach nach erneutem Öffnen neu berechnet wurde.
- **Dachliste:** Lose Stücke außerhalb der Dachfläche werden mit ihrer Länge genannt, aber nicht mitgezählt. Von der Folie geht nur der Teil einer Pfette ab, der in der Dachfläche liegt.
- **Gratsparren an einem sehr kurzen First** konnten zu kurz sein, bei geprüften Dächern bis zu 9 cm. Öffnen allein ändert die Länge nicht, erst eine Änderung am Dach.
- **Hölzer, von denen nach den Schnitten nichts übrig bleibt,** standen mit voller Länge in der BTLx-Datei. BTLx, STEP und IFC lassen sie jetzt weg und nennen sie mit Nummer und Grund.

**Weitere Korrekturen in 0.9.0**

- **Zersägte Sparren und Balken:** Wird das Stück mit der ursprünglichen Nummer gelöscht, tritt der Rest an seine Stelle und behält seine Verbindungen. Wird die Zeichnung zwischen Sägen und Löschen neu geöffnet, bleibt der Rest ein loses Holz.
- **Handarbeit neben Öffnungen und an Wandenden:** Ändern sich Brüstungshöhe, Lage der Öffnung, Schwelle oder Rähm, behalten Absätze, Schnitte und Bohrungen an kurzen Ständern und Latten ihre Größe und Lage. Entfällt das Holz, werden sie genannt.
- **Fußpfette ohne Auflager:** `kollision` prüft auch leicht versetzte Wände und Wände, die nach dem Dach entstehen. Bei teilweisem Auflager nennt es die Länge ohne Auflager, bei einem Höhenversatz den Abstand.
- **Schiefe Böden:** Platten und Lagen enden am Umriss. Bei Böden, die gleich schief angelegt werden, die Anschlüsse an die Wände mit `kollision` prüfen.
- **Wände auf verschiedenen Fußhöhen,** die ungeschnitten ineinanderstecken, werden genannt, mit einem Weg zur Abhilfe.
- **Ladeblätter** des ganzen Verladeplans nennen die Elemente, die auf keiner Ladung stehen.
- **Bauantrag:** Wird ein vorgegebener Schnitt ersetzt, zeigt der Grundriss die aktuellen Schnitte mit ihren Buchstaben. Die Buchstaben eng liegender Schnitte stehen an der eigenen Linie.
- **Schnitte und Details:** Fällt das letzte Holz weg, an dem eine Ansicht hängt, wird die entfallene Ansicht genannt.
- **Neue Sparren:** Auf fehlende Schrauben und Kerven achten. Das Programm meldet Lücken, die es am Muster der Nachbarverbindungen erkennt.
- **Wand verschieben:** Bleibt die Decke darüber stehen oder fehlt der Boden darunter, nennt das Programm das Bauteil.
- **Teilen:** Fällt eine Teilung aus, weil kein Stück übrig bliebe, wird auch ihre Stelle genannt.
- **Bolzen und Schrauben in der Verbindungsliste:** Nach einer Änderung stehen dort die Hölzer, durch die sie wirklich gehen.
- **Schräg gezeichnete Rechteckplatten** zählen in der Plattenliste als Standardmaß, wenn ihre Breite passt. Nach Spiegeln oder Auflösen einer Wand nennt der Hinweis Werkstatt und Baustelle getrennt.
- **Langlöcher:** `kollision` nennt auch Langlöcher, an deren Enden zu wenig Holz stehen bleibt.
- **Klammern an sehr steilen Plattenrändern** stehen nicht mehr zu dicht nebeneinander; Liste, Plan und BTLx stimmen überein.
- **Eingelesener Stahl** ohne Katalogprofil zählt in der Bestellung mit seinem gemessenen Volumen und Preis, sofern sein Material als Stahl angelegt ist; sonst wird das Teil mit Nummer genannt.
- **Dämmliste:** Die Stückzahl bleibt gleich, wenn das Haus gedreht wird.
- **Gewichte und Ladungen:** Gesägte Hölzer und Teile, die nur teilweise zu einer Baugruppe gehören, zählen einmal. Was auf keiner Ladung steht, wird mit Nummer und Gewicht genannt.
- **Hüllfläche:** Überlappende Decken- und Bodenflächen zählen einmal und werden mit Größe und Ort genannt. Fehlende Streifen unter Trennwänden in Holzrahmenbauweise zählen mit.
- **Raumliste:** Bilden lose Platten die Decke eines Raumes, werden sie mit Nummer genannt; Volumen und lichte Höhe bleiben dann leer. Wände mit schrägem oberem Rand bekommen keine Nennhöhe mehr.
- **Montagegruppen:** Teile, die zu keiner Gruppe gehören, werden mit Anzahl und Gewicht genannt.
- **Ansichten:** Ein Maß quer zur Dachfläche behält seinen Bezug, wenn sich Querschnitt oder Dachneigung ändern. Einzelstückpläne weisen darauf hin, wenn die Fläche einer eigenen Änderung entfallen ist.
- **Zangenpaare:** Verlieren sie nach einer Änderung ihre Bolzen oder ihr Auflager, werden Seite, Platz, Bolzen und Spaltmaß genannt.
- **Ältere Zeichnungen:** Decken mit mehr Dämmung, als zwischen die Balken passt, werden beim Öffnen genannt.
- **Elementpläne:** Bei schräg gedrehten Häusern stehen im Plankopf jetzt die Maße des Elements, nicht die Ausdehnung im Grundriss.
- **Eigene Materialien** aus dem gemeinsamen Ordner gelten auch nach erneutem Öffnen. Einträge in Zeichnung und Profil haben Vorrang.
- **`kollision`** bei vielen verbundenen Hölzern und die Ausgabe einzelner Geschossgrundrisse sind schneller.

## Neu seit 0.7.0

**Messen, drehen und auswählen**

- **Winkel messen:** `winkelmessen` tippen und zwei Kanten oder Flächen anklicken. Der Winkel steht gleich am Bauteil. Zum Drehen lässt sich statt X, Y oder Z eine Kante als Achse anklicken.
- **Kippen und Wenden:** `kippen` dreht das Holz um 90°, `wenden` um 180°. In der Vorschau dreht O um 90° weiter. Enter übernimmt die Lage. Das Holz lässt sich auch über eine Kante kippen.
- **Strecken bis zu einem Punkt,** in Länge, Breite und Höhe ([konstruieren.md](konstruieren.md#strecken-länger-breiter-höher)).
- **Ansichten:** Ein Rechtsklick auf den Reiter einer gemerkten Ansicht benennt sie um oder löscht sie. Gewählte Teile können beim Wechsel sichtbar bleiben, auch wenn sie nicht zur neuen Ansicht gehören. Unter „Farben der Achsen“ lassen sich die Farben einstellen. Ein gewähltes Holz zeigt auch seine eigenen Achsen.
- **Alle passenden Teile wählen:** Unter „Sicht“ → „Auswählen“ → „nach Attribut“ lässt sich etwa nach Material, Querschnitt, Länge von … bis und Geschoss eingrenzen. Die schraffierten Treffer prüfen, dann Enter drücken.
- **Nach einem Schnitt** rechnen Strecken und `anpassen` jetzt ab dem sichtbaren Ende. Vorher zählte beim Strecken das gezeichnete Ende.
- **Suche:** Strg+Leertaste öffnet die Suche. Dort den Befehl wie in der Befehlszeile wählen. Für eine weitere Innenwand etwa in der leeren Zeile Enter drücken und die neuen Punkte angeben.

**Vom Aufmaß zum Plan**

- **Bestand:** Aus Wandlängen und Diagonalen entsteht der [Umriss des Raums](waende.md#einen-raum-nach-aufmaß-zeichnen). Auch Fachwerkwände schließen Räume; in älteren Zeichnungen stehen solche Räume deshalb neu in der Raumliste.
- **Energie:** Zuerst angeben, welche Räume beheizt sind. In der Bauteilliste stehen Fläche, Himmelsrichtung und U-Wert. Bekannte U-Werte lassen sich eintragen. Fehlen größere Stücke von Boden oder Decke, nennt das Programm die Lücken statt einer Summe. [Wärmeverlust und Heizlast](listen.md#wärmeverlust-und-heizlast-schätzen) sind Schätzungen, kein Nachweis.
- **Wärmeverlust:** Podeste, doppelte Decken und Innenwände aus Fachwerk, die über Eck gehen, zählen nur einmal. Fehlt eine Fläche oder ein U-Wert, nennt das Programm das Teil und gibt keine Summe. Das trifft auch Fachwerkwände zwischen warm und kalt: Für sie lässt sich noch kein U-Wert eingeben. Die Flächen mit dem Schnitt vergleichen.
- **Niedriger Anbau an der Hauswand:** Als Wand zum Anbau zählt nur, was er wirklich verdeckt. Der Rest zählt als Außenwand, mit Fenstern und Türen darin.
- **Pläne:** Eine ganze Ansicht oder ein Schnitt lässt sich auf einmal bemaßen. Auch nach dem Austausch eines Pfostens bleibt eine volle Maßkette beim Speichern und Öffnen erhalten. Eigene Maße können an Kerven, Ausklinkungen und Endschnitten hängen. Für die Befestigungsreihen die Platten mit auf den Plan nehmen und „Beplankung“ auf „Reihen“ stellen. Einzelteilblätter gibt es als Satz. Die Blätter des Bauantrags lassen sich in die gewünschte Reihenfolge ziehen ([zeichnungen.md](zeichnungen.md)).

- **Schräge Wände im Grundriss:** „Bemaßen“ setzt auch an Wänden, die schräg zu den anderen stehen, eine Maßkette ([zeichnungen.md](zeichnungen.md)).

**Wände und Dach**

- **Das erste Holz:** `balken` fragt nach Länge und Richtung. Enter beim ersten Punkt nimmt den Nullpunkt. Vom Ständer führen seine Eigenschaften zur Wand.
- **„kopieren (Strg+C)“ und „einfügen (Strg+V)“** heißen jetzt die Knöpfe der Zwischenablage. Der Knopf für eine ganze Datei heißt „zeichnung einfügen“ ([wiederverwenden.md](wiederverwenden.md)).
- **`anpassen`:** Das angeklickte Stück bleibt. „auf sichtbare Länge“ in den Eigenschaften kürzt ein gekapptes Holz nur so weit, wie es seine Verbindungen zulassen ([konstruieren.md](konstruieren.md#durchschneiden-verschweißen-kappen)).
- **Mittelpfetten und Firstbohle** lassen sich schon bei `dach` angeben ([waende.md](waende.md)).
- **Kehlbalken und Zangen** gehen zum Beispiel an jedes zweite Sparrenpaar ([waende.md](waende.md)).
- **Übliche Maße** werden einmal eingestellt: Treppen, Geländer, Plattendicke und die Durchmesser von Bolzen, Stabdübeln und Schrauben ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **Wände höher, niedriger oder versetzt:** Kommt das Dach oder die Decke nicht mit, sagt das Programm, wie groß Lücke oder Überschneidung ist. Wo es eindeutig ist, nennt es die Zeile, die es richtet.
- **Treppenloch verschieben:** Behält es seine Größe, gehen Treppe und Umwehrung mit, wenn Platz ist ([treppen.md](treppen.md)). Wird die Treppe verschoben, bleibt das Loch, und das Programm nennt die Zeile, die es nachholt. Soll danach die Umwehrung wieder um das Loch stehen, `umwehrungsdaten`, die Nummer der Umwehrung und `um_treppe=ja` in einer Zeile eingeben.
- **Holznägel** bleiben, wenn ihre Verbindung beim Ändern von Dach oder Fachwerkwand erhalten bleibt. Sie stehen in der Eisenteilliste ([verbindungen.md](verbindungen.md#holznägel)).
- **Beim Öffnen** erscheint das Haus früher. Manche Hölzer erscheinen zunächst ohne Schnitte, bis das Programm sie fertig gerechnet hat.

**Was anders geht als in 0.7.0**

- **Dateien:** Für 0.7.0 eine Kopie aufheben. Schon ein Raum „unbeheizt“, ein U-Wert von Hand, ein neuer Holznagel, bestimmte Maße auf Plänen oder der 501. Plan können Dateiversion 8 erfordern. Dann öffnet 0.7.0 die Datei nicht mehr und meldet das.

<!-- frato: drawing kippen -->
<!-- frato: given balken 0;0;0 x3000 80x200 -->

- **Vierteldrehung:** Ohne Winkel drehte `wenden` früher um 90°. Dafür gibt es jetzt `kippen` oder Umschalt+O ([konstruieren.md](konstruieren.md#hölzer-kippen-und-wenden)).
- **`kippen` war getippt bis 0.7.0 dasselbe wie `drehen`.** Heute kippt es das Holz um seine Längsachse. Für 30° um die X-Achse heißt es statt `kippen #1 x 30`<!-- frato: refused --> jetzt `drehen #1 x 30`<!-- frato: run -->.
- **Wand:** Steht nach dem Anfangspunkt nur die Länge, fragt das Programm jetzt nach der Richtung.
- **Längen wie „2.400“:** Im deutschen Fenster fragt das Programm oft nach, statt 2,4 mm zu nehmen. In einigen Feldern, bei Koordinaten und in ganzen Befehlszeilen gilt der Punkt als Dezimalpunkt. Für 2400 mm 2400 tippen.
- **Werte ohne Namen bedeuten bei `dach` hinter der Höhe etwas anderes.** Dort kommen jetzt Mittelpfetten, Breite, Höhe und Abstand der Sparren. Bis 0.7.0 war es das Obholz über der Fußpfette, dann erst die Sparren. In einer alten Zeile mit „… 2600 160 80 200 800“ war 160 das Obholz. Jetzt liest das Programm die 160 als Höhe der Oberkante einer Mittelpfette. Bei 2600 mm Fußpfettenhöhe liegt sie unter dem Dach und entfällt mit einer Meldung. Der Name gehört dazu: `dach 0;0 8000;0 8000;6000 0;6000 gable 38 500 400 2600 obholz=160 sparrenbreite=80 sparrenhöhe=200 sparrenabstand=800`<!-- frato: run -->.
- **Gewichte auf Elementplänen** sind auf volle Kilogramm aufgerundet. Die Elementliste zeigt Transportmaße in ganzen Millimetern, aufgerundet.
- **Raumfläche:** Hat der Boden eines Raums eine Schornsteinöffnung, aber der Schornstein ist nicht gezeichnet, zählt die Öffnung nur als Abzug, wenn sie ohne Sicherheitsabstand größer als 0,10 m² ist.
- **„Ausgeben“** steht im Reiter „Auswerten“ ganz vorn: Holzliste, Bestellliste, Blätter, Pläne und BTLx ([listen.md](listen.md)).
- **Höhenkoten im Bauantrag** zählen ab ±0,00 des Plans statt ab Höhe 0 der Zeichnung. Liegt der fertige Erdgeschossfußboden höher oder tiefer, ändern sich die Zahlen.
- **Nummern:** Sind zwei Teile nach einer Änderung gleich, lässt `nummern` ihre verschiedenen Nummern stehen und meldet das. `behalten=nein` fasst sie zusammen, außer bei Nummern von Hand.
- **Bestellliste:** Bei Platten mit Übermaß zählt die bestellte Fläche. Der Preis kann deshalb steigen. IFC gibt Volumen jetzt in m³ statt in mm³ aus.
- **Die Länge in der BTLx-Datei** ist jetzt die aus der Stückliste, auch bei Hölzern, die länger gezeichnet sind. Bis 0.7.0 stand dort die gezeichnete Länge ([austausch.md](austausch.md#btlx-ausgeben)).
- **100 weitere Baustoffe.** S355 führt jetzt zu eigenem Stahl statt zu S235 (beide 7850 kg/m³). Selbst geänderte Einträge bleiben erhalten. Bei frei getippten Namen kann jetzt ein genauer Treffer statt einer allgemeinen Zeile zählen. Deshalb bei älteren Zeichnungen Gewicht und U-Wert prüfen. [Was sich ändert](#baustoffe-und-alte-zeichnungen).

<!-- frato: drawing main -->

**Was aus 0.7.0 noch einmal zu prüfen ist**

- **Sacklöcher:** Lag der Anfang im Holz, konnte die Bohrung bis zu 10 mm vor diesem Punkt beginnen. Das Holz prüfen, das vor dem Loch stehen bleiben soll. Die BTLx-Datei neu ausgeben.
- **Verlängerte Wände:** Die Schwelle konnte in BTLx zu kurz sein. Die Enden, von Hand gesetzte Schnitte und Schrauben prüfen. Auch diese Datei neu ausgeben.
- **Fachwerkwände mit von Hand gesetzten Stielen** wurden beim Speichern und Öffnen zu losen Hölzern. Jetzt bleiben sie Wände, die sich ändern lassen. In einer Zeichnung aus 0.7.0 ist die Wand wieder da, wenn die Zeichnung nach dem Öffnen nicht noch einmal gespeichert wurde. Sonst hilft eine ältere Kopie.
- **Gedrehte Häuser:** Auf jeder Dachseite konnte ein Sparren fehlen. Die Sparrenzahl je Dachseite prüfen. Setzt das Programm beim Neuberechnen fehlende Sparren wieder ein, meldet es das.
- **Von Hand geänderte Sparren:** Bei einer neuen Dachneigung verließen sie die Dachfläche, ihre Kerven waren zu tief oder fehlten. Bei so einem Dach diese Sparren prüfen und die BTLx-Datei neu ausgeben.
- **Zersägte Sparren und Deckenbalken:** War ein Stück davon gelöscht und danach das Haus geändert, konnten Zangen, Kerven, Balkenschuhe und Zapfen am Rest ohne Meldung verschwinden. Wechsel konnten dadurch um die Zapfenlänge zu kurz werden. Solche Stellen prüfen und die BTLx-Datei neu ausgeben.
- **Türen, Treppen und neue Elementteilung nach Handarbeit:** War vorher eine Schwelle, ein Rähm oder ein Deckenbalken gekürzt oder zersägt, konnten dort zwei Hölzer übereinander liegen, beide in Liste und BTLx-Datei. `kollision` zeigt sie. Jetzt lehnt das Programm so eine Änderung ab, nennt das Holz und sagt, wie es weitergeht.
- **Schrauben an zersägten Hölzern:** Eine Schraube mit automatischer Länge konnte bis ins nächste Stück wachsen, auf über einen Meter. Die Eisenteilliste prüfen.
- **Walmdach:** Ein steiler Gratsparren konnte unter die Fußpfette ragen. Das ist bei alten Walmdächern zu prüfen.
- **Gelöschte oder weggelassene Pfetten und Zangen** konnten leere Taschen im gemauerten Giebel hinterlassen, Innenwände zu niedrig halten und die Innenbekleidung verkürzen. Das ist behoben. Öffnen allein ändert alte Wände aber nicht. Sie sind zu prüfen.
- **Blätter:** Die Entf-Taste auf einem Plan konnte gewählte Hölzer im Modell löschen. Das passiert jetzt nicht mehr. Fehlt Holz, die Zeichnung mit einer älteren Kopie vergleichen.
- **Pläne nach Änderungen:** Beim Teilen eines Holzes konnte das neue Stück auf dem Plan der gewählten Teile fehlen. Jetzt bleiben beide Stücke auf dem Plan. Ein nachträglich eingefügter Keller verschiebt den Grundriss nicht mehr ins falsche Geschoss.
- **Höhenmaße im Schnitt:** War eine Decke verschoben, konnte ein Maß weiter ihre Höhe zeigen, obwohl sie dort nicht mehr lag. Jetzt zeigt der Schnitt dort keine Höhe mehr und nennt die fehlende Decke. Schnitte aus 0.7.0 prüfen.
- **Bauantrag:** Traufhöhe, Firsthöhe und Neigung konnten bei ungleichen Dachseiten falsch sein. Solche Pläne neu ausgeben.
- **Neuer Querschnitt:** Ändert sich nur der Querschnitt, gehen Maße an den Seitenflächen mit. Bei Plänen aus 0.7.0 die Maße an gefasten Hölzern und rechteckigen Hohlprofilen prüfen und neu setzen, wenn das Programm darauf hinweist.
- **Schornstein am Rand seiner Öffnung:** Die Raumfläche bleibt gleich, wenn das Haus um 180° gedreht wird.
- **Längsschnitt und Querschnitt:** Bei einem Bau nur aus einzelnen Hölzern folgt der Längsschnitt jetzt dem First, wenn die Sparren seine Richtung zeigen. Sonst zählt die längere Gebäudeseite. Läuft der First parallel zur kurzen Seite, können sich alte Schnitte beim Neuzeichnen drehen. Eigene Maße darauf prüfen, geänderte und fehlende neu setzen.
- **Gewichte am Kran:** Lagen mehrere Wände in einer Baugruppe, zählte jede das Gewicht der anderen mit. Steckte eine Baugruppe in einer anderen, konnten Hölzer fehlen, und das Element war schwerer als angegeben. Hilfshölzer zählen nicht mehr mit und bekommen keinen Anschlagpunkt. Kranliste und Verladeplan neu ausgeben.
- **Treppe nach dem Anheben der Decke:** Die Lauflänge änderte sich ohne Meldung. Nachmessen, ob der Austritt noch an der Deckenkante liegt. Jetzt nennt das Programm die alte und die neue Länge.
- **Sichern:** Antwortet die Grafikkarte nicht mehr, versucht das Programm, die Arbeit zu sichern. Meldet es, dass die Zeichnung gesichert ist, lässt sich die Kopie mit „Neu starten“ oder beim nächsten Start öffnen.

## Neu seit 0.6.0

**Was anders geht als vorher:**

- **Zeichnungen mit Plänen, Regeln für Platten oder Schrauben, neuen Zapfen an schrägen Hölzern oder Platten, die innen über den Stoß gehen,** lassen sich in 0.6.0 nicht mehr öffnen. Das trifft auch neue Kopfbänder, Carports und Fachwerkwände. Ältere Zeichnungen öffnet 0.7.0 weiterhin, und was darin steht, behält seine Form.
- **Zapfen an schrägen Hölzern** enden jetzt gleichlaufend zum anderen Holz, und das Zapfenloch ist überall gleich tief. Auf dem Einzelteilblatt stehen am Zapfenloch Tiefe, Winkel und Länge ([verbindungen.md](verbindungen.md#zapfen)).
- **Kein Gewicht ohne Dichte.** Steht ein Material nicht in der Materialliste oder hat ein Teil keines, bleibt sein Gewicht leer, statt mit 420 kg/m³ geraten zu werden. Unter der Liste steht, was in der Summe fehlt. Ein Element mit so einem Teil hat keine Anschlagpunkte, bis die Dichte eingetragen ist ([kran.md](kran.md#wenn-ein-gewicht-nicht-bekannt-ist)).
- **Elemente wiegen mehr als vorher,** wenn Dämmung zwischen Latten von Decken und Dächern steckt. Die fehlte. Gauben zählen nicht mit und werden genannt.
- **Stahlbeton zählt als Beton.** Bisher nahm das Programm dafür die Dichte von Stahl. Teile mit diesem Material wiegen in Listen jetzt etwa ein Drittel.
- **Neue einzelne Hölzer sind im Fenster C24,** wenn nichts anderes angegeben ist. `material=ohne` lässt es weg.
- **U-Wert einer Decke:** Ist nicht angegeben, was zwischen den Balken liegt, zählt die Balkenlage nicht mit, und die Antwort nennt das.
- **Räume mit einem Fußboden, der höher liegt als der Fuß der Wände,** messen jetzt ab dessen Oberkante. Dort ändern sich lichte Höhe, Flächen nach Höhe und die Linien bei 1 m und 2 m im Grundriss.
- **`zuschnitt` versteht lose Zahlen als Lagerlängen:** `zuschnitt 4000 5000 6000`<!-- frato: pattern -->. Sägeschnitt und Besäumen brauchen ihren Namen ([listen.md](listen.md#zuschnittplan)).
- **Befehle, die Hölzer verbinden, merken sich keine Werte mehr** vom letzten Mal, zum Beispiel Tiefe, Versatz oder Durchmesser. Sie sind jedes Mal anzugeben oder als übliche Werte einzustellen. Maße von Balken, Wänden und Dächern bleiben gemerkt.
- **Laufende Meter** in Bestellliste und eigenen Listen zählen jetzt auch Bretter ([listen.md](listen.md)).
- **Mehr Nägel und Klammern an schrägen Plattenkanten und Gratsparren:** Dort setzt das Programm jetzt eine eigene Reihe, auch in alten Zeichnungen. Anzahl, Listen und BTLx-Dateien ändern sich. Ist das Dach geteilt, zählen die Nägel in den Gratsparren zur Baustelle ([waende.md](waende.md#platten-befestigen)).
- **Einige getippte Werte bedeuten etwas anderes:** `lattenbreite` und `lattenlänge` meinen die Latten, nicht die Platten. `fenster=2` bei `fensteraußen` und `fensterinnen` ist das Fenster 2. `stoß=1`, `öffnung=1`, `gaube=1` und `unterzug=1` meinen die Nummer 1 und entfernen nichts mehr, das macht `ja`. `dach=2` bei `dachdaten` ist das Dach, nicht die Neigung. `höhe` beim Carport ist ab 1000 die lichte Höhe.

**Was dazugekommen ist:**

- **Pläne gehören zur Zeichnung.** Sie stehen als Reiter neben dem Modell und werden mitgespeichert. Ändert sich das Holz, stimmt der Plan wieder, und was von Hand geändert ist, bleibt ([zeichnungen.md](zeichnungen.md#pläne-die-in-der-zeichnung-bleiben)).
- **Auf dem Plan arbeiten:** Maßketten, Nummern, Texte und ganze Ansichten mit der Maus schieben oder ausblenden, eigene Maße setzen, die am Holz hängen, Schnitte und Einzelheiten dazuholen, zeichnen und schreiben ([zeichnungen.md](zeichnungen.md#einen-plan-im-fenster-bearbeiten)).
- **Schrauben, Bolzen und Bleche auf Plänen** mit Zeichen und Beschriftung, auf Wunsch mit ihren Abständen.
- **Ein Grundriss je Geschoss,** der sich weiter bearbeiten lässt. Maße hängen an Wand, Schicht oder Öffnung, Texte bleiben bei ihrem Raum ([zeichnungen.md](zeichnungen.md#grundrisse-der-geschosse)).
- **Bauantrag als Plansatz:** `bauantragplan` legt die Blätter des Bauantrags in der Zeichnung an. Sie bleiben zusammen, folgen dem Haus, zählen ihre Nummern selbst und lassen sich von Hand weiterbearbeiten. Kommt im Haus etwas dazu, sagt der Satz, welches Blatt fehlt. „Als Plan behalten“ steht neben „Drucken …“, und in der Liste der Pläne lassen sich die Blätter mit der Maus ordnen ([bauantrag-plan.md](bauantrag-plan.md)).
- **Einzelteilblätter behalten:** Ein Holz wählen und rechts auf „Blatt als Plan behalten“ klicken. Auf dem Blatt lassen sich Ketten verschieben, Maße ausblenden und Texte dazuschreiben. Es gilt für alle gleichen Hölzer, und die Änderungen bleiben an ihrer Fläche ([zeichnungen.md](zeichnungen.md#pläne-die-in-der-zeichnung-bleiben)).
- **Platten befestigen:** Einmal sagen, womit und in welchem Abstand, dann legt das Programm Klammern, Nägel oder Schrauben auf die Hölzer dahinter und zählt sie ([waende.md](waende.md#platten-befestigen)).
- **Elemente verschrauben.** Auch hier einmal sagen, wie. Das Programm setzt die Schrauben an Ecken, Stößen und T-Stößen, und sie folgen der Wand. Die Platten können innen über den Stoß gehen ([detailgruppen.md](detailgruppen.md#elemente-verschrauben)).
- **Anschlagholz neben der Schwelle:** Steht eine neue Wand auf einer Holzdecke, liegt innen neben ihr ein Holz 60 x 60 auf der Rohdecke, verschraubt mit Decke und Schwelle ([detailgruppen.md](detailgruppen.md#das-anschlagholz-neben-der-schwelle)).
- **Üben im Programm:** Drei Übungen führen Schritt für Schritt durch einen Rahmen, ein Carport und ein kleines Haus ([erste-schritte.md](erste-schritte.md)).
- **Übliche Werte einmal einstellen:** Wände, Decken, Dächer, größtes Element, Material, Zapfen, Holznägel und Kopfbänder. Neues beginnt damit, Gezeichnetes ändert sich nicht ([erste-schritte.md](erste-schritte.md#einstellungen)).
- **Dämmung und Folien** gibt es als Liste zum Bestellen ([listen.md](listen.md#dämmung-und-folien-bestellen)).
- **Volumen der Räume:** `raum` und die Raumliste nennen zu jedem Raum auch den lichten Rauminhalt bis unter Decke oder Dach ([zeichnungen.md](zeichnungen.md)).
- **Muster je Material:** Mauerwerk zeigt Schichten und Fugen, Dämmung, Beton, Gips- und Sperrholzplatten haben ein eigenes Bild. Die Stärke stellt `bild grain=20` ein ([baugruppen-ansichten.md](baugruppen-ansichten.md#schön-oder-einfach)).
- **Bretter von Fassade und Dach** stehen im Zuschnittplan und in der Bestellliste, als Meterware mit laufenden Metern und Fläche ([listen.md](listen.md#zuschnittplan)).
- **Mehrere Verbindungen auf einmal lösen** (`lösen 97-104;110`<!-- frato: pattern -->), Hölzer nach Namen wählen (`wählen name=Firstpfette`<!-- frato: pattern -->) und alle Meldungen mit Esc schließen. Passt eine Schraube nicht, steht da, welche übliche Länge passt.
- **Mit einem KI-Assistenten zeichnen:** eine fertige Anweisung zum Kopieren, damit er Häuser aus Wänden, Decken und Dächern baut statt aus losen Hölzern ([ki-zugang.md](ki-zugang.md)).
- **Vorschau beim Zeichnen:** Ein Balken zeigt schon beim Tippen und Klicken, wo und auf welcher Seite er liegen wird.
- **Bohrungen und Schrauben bleiben,** wenn sich eine Wand, eine Decke oder ein Dach ändert. Vorher verschwanden manche mit dem alten Holz.
- **Hinweise im Fenster stehen still** und gehen nicht mehr verloren, wenn mehrere auf einmal kommen.
- **Beim ersten Start** steht einmal da, wofür das Programm gedacht ist.

## Neu seit 0.5.0

**Was anders geht als vorher:**

- **Zeichnungen mit einigen der neuen Verbindungen** lassen sich in 0.5.0 nicht mehr öffnen: Scherzapfen, Balkenkopf, Kantenprofil, runde Zapfen, Langlöcher, schräges Hakenblatt, Stöße mit `step`, `wedge` oder `face_clearance`, Gehrung mit Luft und Blätter mit `back_cut` oder eigener Luft an den Seiten. Das gilt auch für Zeichnungen mit Maßen im Modell, mit einem Text vor den Baugruppennummern oder mit eigenen Feldern, die sich selbst füllen. Hat 0.6.0 sie gespeichert, öffnet 0.5.0 sie noch, lässt diese Angaben aber weg; nach dem Speichern dort sind sie verloren. Ältere Zeichnungen öffnet 0.6.0 weiterhin.
- **In den Leisten** stehen mehr Knöpfe als bisher unter „mehr“, nämlich die seltener gebrauchten.
- **Im Zuschnittplan** steht Stahl für sich, mit eigener Summe und eigenem Verschnitt ([listen.md](listen.md#zuschnittplan)).
- **In einer niedrigen Listenleiste** liegen Geschoss, Gruppe, Ansicht und die übrigen Filter hinter dem Knopf „Filter …“. Er nennt, was gerade gewählt ist.
- **Gleiche Baugruppen** bekommen eine gemeinsame Nummer, auch wenn sie gedreht stehen. Nummern, die schon vergeben sind, bleiben. `prüfen` mit `baugruppen` nennt die, die nicht mehr passen.

**Was dazugekommen ist:**

- **Neue Verbindungen:** Scherzapfen, Fremdfeder und Stufenfalz zwischen Platten, Gehrung, Ecke und T als bündiges Blatt, Hakenblatt mit Keilen, runde Zapfen und Langlöcher. `vernageln` setzt Holznägel durch die Zapfen ([verbindungen.md](verbindungen.md#holznägel)).
- **Fasen, Kantenprofile und Balkenköpfe** an Balken, Pfetten und Sparren ([verbindungen.md](verbindungen.md#fase)).
- **Stahlträger** mit den üblichen Profilen, mit Gewicht in den Listen ([konstruieren.md](konstruieren.md#stahlträger)).
- **Hölzer schneller ändern:** bündig ausrichten, bis an eine Fläche verlängern, von hochkant auf flach kippen, in gleiche Teile zerteilen, mitsamt den Verbindungen an andere Hölzer übertragen ([konstruieren.md](konstruieren.md#ausrichten-bündig-oder-dagegen)).
- **Platte und Arbeitsebene durch drei Punkte,** Fangen in der Mitte einer Fläche, Hölzer entlang von Hilfslinien und Winkel messen ([konstruieren.md](konstruieren.md#punkte-und-fangen)).
- **Maße im Modell,** die mitgehen, wenn sich die Hölzer ändern ([konstruieren.md](konstruieren.md#hilfen)).
- **Ansicht:** ein Schnittkasten um die Auswahl, der Schnitt an einer Rasterachse, die Gliederung der Zeichnung als Baum, Beschriftungen an den Hölzern, durch das Modell gehen. Gemerkte Ansichten liegen als Reiter unter dem Modell und entstehen auf Wunsch für jedes Geschoss, jede Gruppe oder jedes Material auf einmal ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
- **Baugruppen** in einem Zug bilden, nach Gruppe, Geschoss oder Berührung, mit eigenen Nummern und Kürzeln davor. Ist eine geändert, gleicht `angleichen` die anderen an ([baugruppen-ansichten.md](baugruppen-ansichten.md#mehrere-gleiche-baugruppen-ändern)).
- **Listen** je Geschoss, Gruppe, Ansicht oder Baugruppe, nur für die ausgewählten oder sichtbaren Teile, auch als PDF. Eigene Listen rechnen mit Formeln, eigene Felder füllen sich aus anderen Angaben ([listen.md](listen.md#listen-ausgeben)).
- **Nummern:** nur einen Teil der Hölzer nummerieren, einen Nummernkreis verschieben, nach Baugruppen nummerieren ([listen.md](listen.md#positionsnummern-vergeben)).
- **Pläne:** was das Fenster zeigt, im Maßstab aufs Blatt, Maße für Bohrungen, Maße in Metern und Zentimetern. Eine Liste sagt, welche Blätter veraltet sind, und `pläneerneuern` gibt sie neu aus ([zeichnungen.md](zeichnungen.md#pläne-von-bindern-wänden-und-häusern)).
- **Austausch:** STEP- und BTLx-Dateien einlesen, das Modell für Betrachter und 3D-Drucker ausgeben, nur ausgewählte Teile ausgeben, Baugruppen in IFC ([austausch.md](austausch.md)).

## Neu seit 0.4.0

**Was anders geht als vorher:**

- **Balkenschuhe und Winkel** sind jetzt Teile aus Stahl mit Maßen und Gewicht, in der Ansicht, in der Eisenteilliste und in IFC und STEP. In älteren Zeichnungen steht dafür eine Bemerkung am Balken, bis sich die Decke ändert ([verbindungen.md](verbindungen.md#balkenschuhe-und-winkel)).
- **Ein Stahlblech** ist immer ein einziges Blech für alle Hölzer, die sich treffen, auch beim Pfosten auf der Schwelle und am First. `plate_depth` ist dort die Länge des ganzen Blechs ([verbindungen.md](verbindungen.md)).
- **Schnitte und Ausklinkungen von Hand am Sparren** behalten ihren Platz auch, wenn sich die Neigung ändert. Geht das nicht, sagt es eine Meldung ([verbindungen.md](verbindungen.md#aussparung)).

**Was dazugekommen ist:**

- **Fachwerkwände** mit einem Befehl, danach änderbar wie eine Wand: Stiele, Riegel, Streben, Öffnungen und Gefache, mit Zapfen und Holznagel-Bohrungen ([fachwerk.md](fachwerk.md)).
- **Carport, Terrassendach und Vordach** mit einem Befehl, danach änderbar wie eine Wand: Höhe, Neigung, Pfosten, Kopfbänder, Sparren ([carport.md](carport.md)).
- **Umwehrungen:** Geländer um das Treppenloch, an Galerie, Balkon und Terrasse ([umwehrung.md](umwehrung.md)).
- **Fenster:** Schiebefenster und Terrassentüren mit flacher Schwelle, Sprossen, und Glas, U-Werte und Farben für die Bestellung. Zeichnung, Blatt und Ansichten zeigen, wie ein Fenster aufgeht ([fenster.md](fenster.md#schieben-schwelle-und-sprossen)).
- **Das Haus länger oder breiter machen:** Wird eine Außenwand verschoben, gehen auf Wunsch die Wände darüber, Decken und Dach in einem Schritt mit. `nachziehen` holt es nach, wenn die Wand allein gegangen ist ([waende.md](waende.md#länger-und-breiter)).
- **Lange Deckenbalken** liegen über einer Wand auf Wunsch nebeneinander oder sind verblattet, statt nur stumpf zu stoßen ([decken.md](decken.md#wände-unter-und-auf-der-decke)).
- **Verladeplan:** `verladen` schlägt vor, welches Element auf welchen Lkw kommt, damit der Kran sie in der Reihenfolge abnimmt, in der sie aufgestellt werden. Dazu gibt es eine Liste und ein Blatt je Ladung ([kran.md](kran.md#auf-den-lkw-laden)).
- **Knöpfe in Meldungen:** Weiß eine Meldung, wie es weitergeht, tut ein Knopf es in einem Schritt. „Zeigen“ holt die Teile ins Bild, die sie nennt ([erste-schritte.md](erste-schritte.md)).

## Neu seit 0.3.0

**Was anders geht als vorher:**

- **Die Einstellungen (Strg+,)** haben links Gruppen und oben eine Suche über alles. Ein blauer Punkt zeigt, was geändert ist ([erste-schritte.md](erste-schritte.md#einstellungen)). Eigene Tasten lassen sich auf der Seite „Tasten“ in eine Datei schreiben und von dort zurückholen ([tasten.md](tasten.md)).
- **Sägeschnitt, Besäumen und Plattenformate** aus den Einstellungen gelten auch für getippte Befehle `zuschnitt` und `plattenzuschnitt`. Eine Meldung sagt, womit der Plan rechnet. Was beim Befehl steht, geht vor ([listen.md](listen.md#zuschnittplan)).
- **Schnitte und Ausklinkungen von Hand am Ende eines Sparrens** bleiben an diesem Ende, wenn sich der Überstand ändert, nur bei Grat- und Kehlsparren nicht. Bekommt der Sparren durch ein Fenster oder ein Nebendach ein neues Ende, bleiben sie am alten Platz im Haus. Das Programm meldet, wenn sie das Holz dort nicht mehr treffen.

**Was dazugekommen ist:**

- **Das ganze Handbuch auf Englisch.** Es liegt als `Manual.html` neben dem Programm, beim englischen Installationsprogramm steht es im Startmenü. F1 öffnet das Handbuch in der Sprache, in der das Programm gerade läuft.
- **Der Dachraum eines Hauses in der Mitte einer Reihe** steht jetzt bei den Räumen, mit seiner Fläche ([zeichnungen.md](zeichnungen.md)).

## Neu seit 0.2.0

**Was anders geht als vorher:**

- **Strg+K** prüft auf Kollisionen. Die Suche nach einem Befehl liegt auf **Strg+Leertaste** ([tasten.md](tasten.md)). Alle Tasten lassen sich ändern.
- **Neue Wörter:** `listen` statt `tabellen`, `baugruppendaten`, `baugruppenliste`, `baugruppeganz` und `baugruppennummern` statt der Wörter mit `gruppe`. „Positionsnummer“ heißt jetzt überall so, auch wo „Produktionsnummer“ stand. Die alten Wörter gehen weiterhin.
- **`bild`** heißt der Befehl für schöne oder einfache Bilder. `darstellung` geht weiterhin.
- **`traufe=`** bei `dachdaten` setzt den Überstand an der Traufe. Einen Knick setzt nur noch `break_height=` ([waende.md](waende.md#dächer)).
- **Fenster und Öffnungen zählen zusammen:** „Fenster 2“ steht in der Öffnung 2 seiner Wand. In älteren Zeichnungen fragt das Programm nach, wenn eine Nummer zweierlei heißen kann.
- **Ein Dachraum ohne Kniestock zählt als Raum.** Dadurch können sich Raumnummern verschieben. Die Namen bleiben bei ihren Räumen.
- **Öffnungen im Dach bis 2,5 m²** zieht die Dachliste nicht ab, größere schon.
- **Längen in den Listen** sind immer die des fertigen Holzes, auf ein Zehntel aufgerundet.
- **Blätter wählen ihre Richtung selbst.** Teile, die dadurch größer werden, stehen im Hochformat. Mit `orientation=quer` kommen die Blätter wie bisher ([zeichnungen.md](zeichnungen.md)).

**Was dazugekommen ist:**

- **Fenster und Haustüren einbauen,** mit Fugen, Laibungsbrettern, Fensterbänken und der Liste für den Tischler ([fenster.md](fenster.md)).
- **Elemente:** Wände, Decken und Dächer in Stücke teilen, die der Kran hebt, mit Gewicht, Schwerpunkt und Anschlagpunkten ([kran.md](kran.md)).
- **Eigene Details zeichnen,** einmal gezeichnet und in jeder Wand gebaut ([detailgruppen.md](detailgruppen.md)).
- **Schichten auf und unter den Sparren,** Gauben mit Satteldach oder Walm, Dächer mit zwei Neigungen und Ecken, die nicht rechtwinklig sind ([waende.md](waende.md)).
- **Das nächste Geschoss** mit einem Befehl auf die Decke stellen, mit denselben Wänden ([waende.md](waende.md)).
- **Unterzüge, Füllhölzer und die Randbohle** an Decken ([decken.md](decken.md)).
- **U-Werte** von Wand, Dach und Decke ([waende.md](waende.md), [materialien.md](materialien.md)).
- **Grundrisse, Räume mit Namen und Flächen und alle Pläne für den Bauantrag** in einer Datei ([zeichnungen.md](zeichnungen.md)).
- **Blätter von A4 bis A0,** hoch oder quer. Beim Bauantrag stehen mehrere Ansichten auf einem Blatt ([zeichnungen.md](zeichnungen.md)).
- **Schriftfeld mit Firma und Logo,** dazu ein Verzeichnis der Änderungen ([zeichnungen.md](zeichnungen.md)).
- **Eigene Listen und Preise** ([listen.md](listen.md), [materialien.md](materialien.md)).
- **Listen nach Elementen und ganze Platten zum Bestellen** ([listen.md](listen.md)).
- **Einzelteilblätter und BTLx nur für die Teile, die gebraucht werden** ([zeichnungen.md](zeichnungen.md), [austausch.md](austausch.md)).
- **Zuschnittplan mit mehreren Lagerlängen,** so gemischt, dass am wenigsten Holz zu kaufen ist ([listen.md](listen.md)).
- **Verbindungen, die nach einer Änderung nicht mehr passen,** nennt das Programm sofort und in der Kollisionsprüfung ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
- **Große Häuser drehen sich flüssiger,** und die Kollisionsprüfung läuft neben der Arbeit weiter. **Esc** bricht sie ab.
- **Pläne für den Bauantrag** auch für Hallen und Carports aus einzelnen Hölzern ([zeichnungen.md](zeichnungen.md)).
- **Katalog und Zwischenablage:** Teile in andere Zeichnungen mitnehmen ([wiederverwenden.md](wiederverwenden.md)).
- **Maße ändern, ohne zu rechnen:** Länge und Querschnitt gleich in den Eigenschaften, schieben und kopieren mit Richtung und Abstand, durchschneiden der Länge nach ([konstruieren.md](konstruieren.md)).
- **Farben für einzelne Hölzer** und vier Arten, das Modell zu zeigen ([konstruieren.md](konstruieren.md), [baugruppen-ansichten.md](baugruppen-ansichten.md#darstellung)).
- **Ein Doppelklick auf eine Zeichnung** öffnet das Programm ([erste-schritte.md](erste-schritte.md)).

## Was in einem Nachmittag geht

Mit den Beispielen dieses Handbuchs entsteht an einem Nachmittag, was eine Zimmerei für einen kleinen Auftrag braucht:

1. **Eine Zeichnung beginnen** und speichern. Die ersten zehn Minuten stehen in [erste-schritte.md](erste-schritte.md), und „Üben“ führt durch die ersten drei Zeichnungen.
2. **Einen Binder zeichnen**: Zerrbalken, zwei Sparren, Hängepfosten ([konstruieren.md](konstruieren.md)).
3. **Verbinden**: Kerven, First, Zapfen, Bohrung. Das Programm meldet, wenn eine Verbindung nicht mehr passt ([verbindungen.md](verbindungen.md)).
4. **Einen Carport zeichnen**: mit einem Befehl oder Holz für Holz in 14 Zeilen, mit allen Listen ([carport.md](carport.md)).
5. **Mehrfach setzen**: den Binder vierfach kopieren, Hölzer gruppieren, Baugruppen und gemerkte Ansichten bilden ([baugruppen-ansichten.md](baugruppen-ansichten.md)).
6. **Nummerieren und listen**: Positionsnummern, Stückliste, Bestellliste, Zuschnittplan, Excel ([listen.md](listen.md)).
7. **Zeichnungen ausgeben**: Einzelteilblätter und Pläne der Binder, Wände und Häuser als PDF, oder Pläne, die in der Zeichnung bleiben und mitgehen ([zeichnungen.md](zeichnungen.md)).
8. **Wände, eine Decke, eine Treppe und ein Dach** bauen, mit Öffnungen ([waende.md](waende.md), [decken.md](decken.md), [treppen.md](treppen.md)), und Fenster einsetzen ([fenster.md](fenster.md)).
9. **Grundrisse und die Pläne für den Bauantrag** ausgeben ([zeichnungen.md](zeichnungen.md)).
10. **Austauschen**: IFC, STEP und BTLx schreiben, cadwork-Dateien, IFC-Dateien, STEP-Dateien, BTLx-Dateien und DXF-Pläne einlesen ([austausch.md](austausch.md)).

## Was fehlt oder noch nicht verlässlich ist

<!-- frato: drawing prüfen -->
<!-- frato: given balken 0;0;0 x3000 80x200 -->

**Hier kann eine Zahl ohne Warnung falsch sein:**

- **Schräg gedrehtes Haus mit Giebel- oder Walmgauben:** Nach erneutem Dachaufbau können die Stückzahl der Konterlatten und geringfügig die Gesamtlänge der Dachlatten abweichen; die Flächen stimmen. Beides mit dem Stand vor dem Drehen vergleichen.
- **Unter dem Dach:** Bei einer Decke an den Kehlbalken kann der Raum bis zum First zählen, wenn sie nicht mit `kehldecke=kehlbalken` beim Dachaufbau angegeben ist. Raumhöhe, Flächen und die Grenze des beheizten Raums mit dem Schnitt vergleichen.
- **Abgehängte Decke,** als eigene Decke unter einer Geschossdecke gezeichnet: Die Deckenfläche in der Hüllfläche und im Wärmeverlust kann zu klein sein, in einem geprüften Haus um 15 %, seltener etwas zu groß. Fläche von Hand prüfen oder die Bekleidung als Lage der Geschossdecke eingeben.
- Dachfenster, von einer Dachseite aus gesetzt und höher als der First reicht: Es schneidet die gegenüberliegende Dachseite aus, statt abgelehnt zu werden. Lage nach dem Setzen prüfen.
- Unterzug, dessen Balkenstöße knapp neben den tragenden Wänden liegen: Einzelne Balkenstücke können zwei freitragende Stöße bekommen. Stöße und Auflager prüfen.
- Bestellung: Dämmung mit Preis je Kubikmeter fehlt in der Bestellsumme, ohne dass es dabeisteht; in der Nettosumme ist sie enthalten.
- Bestellung: Hölzer gleicher Fertiglänge mit verschiedener Zugabe können dieselbe Bestellnummer tragen. Die Mengen stimmen.
- Fachwerkwand mit automatischer Höhe unter einer Decke mit Gefälle: Liegen beide Wandenden außerhalb der Decke, kann das Rähm zu tief sitzen. Höhe von Hand angeben.
- Dachfenster über einer niedrigen Innenwand: Die Hüllfläche zählt die Fensterfläche zu klein und die Dachfläche entsprechend zu groß, im geprüften Fall 0,80 statt 1,00 m².
- Umbau, Ansicht des Zustands vor dem Umbau: Von Hand gesetzte Höhenkoten beziehen sich auf das ±0,00 der ganzen Zeichnung, die automatischen auf das des Bestands. Eigene Koten dort prüfen.
- Höhenkote auf einer Decke mit Gefälle: Wird die Decke so gekürzt, dass die Kote knapp daneben liegt, bleibt sie stehen und zeigt einen falschen Wert.
- Ein Balken, dessen Ende von Hand abgesägt wurde, kann im Schnitt des Bauantrags noch mit seiner alten Länge gelten und die lichte Raumhöhe zu klein erscheinen lassen.
- Achsmaße im Schnitt können ein Holz mitzählen, das hinter der Schnitttiefe liegt und nicht gezeichnet ist.
- Eine Reihe von Schrauben oder Bohrungen, die mit einem Befehl gesetzt ist, wartet als Ganzes, wenn eine davon durch eine Tür, eine kürzere Wand oder eine Elementteilung kein Holz mehr hat. Bis dahin fehlt die ganze Reihe in Beschlag- und Holzliste. Nach solchen Änderungen die Reihe neu setzen.
- **Bohrungen und Langlöcher:** Das Programm kann sie auch mit nur 1 mm Holz zum Rand ohne Rückfrage annehmen. `kollision` zeigt den knappen Rand an. Bohrungen und Langlöcher von Hand prüfen.
- **Von Hand gesägte und wieder verschweißte Hölzer:** Eine Schraube im zweiten Stück kann mit dem Ende des Holzes wandern, wenn sich seine Länge ändert. Solche Schrauben prüfen.
- **Fase an einem Sparren neben einer Kehle:** Wird der Abstand so geändert, dass der Sparren vorübergehend zu kurz ist, und dann zurückgestellt, kann die Fase bis ans Holzende laufen. Länge der Fase prüfen.
- **Öffnung breiter oder schmaler:** Dabei können von Hand gesetzte Schnitte und Absätze an Sturz, Brüstungsriegel und Wechseln länger oder kürzer werden. Solche Stellen nach der Änderung prüfen.
- **Zeichnungen aus 0.8.0 und älter:** Eine Bohrung nahe am oberen Ende eines Schifters oder eines Sparrens an einer Gaube kann mit diesem Ende wandern, wenn das Holz durch einen neuen Abstand eine andere Länge bekommt. Öffnen allein gibt älteren Bohrungen und Ausklinkungen keinen Bezug.
- **Schräg gedrehtes Haus mit Gaube:** Nach einer neuen Dachneigung kann Handarbeit an den Latten neben der Gaube auf deren andere Seite geraten. Nach Änderungen die Lage von Bohrungen und Aussparungen prüfen.
- **Fenster in der Wand verschoben:** Bearbeitungen an den Konterlatten dahinter können ohne Meldung aussetzen. Danach `kollision alle`<!-- frato: run --> aufrufen. Es nennt solche Bearbeitungen. Nach dem Zurückschieben sind sie wieder da.
- **Ausklinkung an einer Konterlatte genau an der Öffnungskante:** Die Ausklinkung kann nach dem Ändern und Zurückstellen der Öffnung versetzt sein. Ihre Lage danach prüfen.
- **Zangen neben von Hand verschobenen Sparren** können ohne Auflager stehen; Bolzen können fehlen oder den Spalt überbrücken. Auflager, Anzahl und Länge der Bolzen prüfen.
- **Eigenes Holz statt eines gelöschten Sparrens:** Steht an der Stelle eines gelöschten Sparrens ein eigenes Holz, können die Konterlatten dort zu kurz sein oder fehlen. Stückzahl und Länge vergleichen. Die Dachliste warnt nicht. Beim erneuten Dachaufbau kann eine Meldung erscheinen.
- **Dachlatten und Konterlatten von Hand gekürzt oder zersägt:** Nach einer Änderung am Dach oder einem neuen Dachfenster können in dieser Reihe zwei Latten übereinander liegen. `kollision alle`<!-- frato: run --> zeigt sie. Gekürzte Latten mit `rücksetzen` zurücksetzen und lose Stücke löschen.
- **Maße von Hand an Fachwerkwänden:** Wird ein quadratisches Fachwerk allein um 90° gedreht, kann ein Maß zu einem Bauteil, das stehen bleibt, danach den Abstand in der anderen Richtung zeigen. Dasselbe gilt, wenn die Ecken von einer anderen ersten Ecke aus neu eingegeben werden. Auch Maße an verlängerten Seiten und in alten Plänen mit Wänden schräg zum Fachwerk prüfen und falsche Maße neu setzen.

**Weitere Grenzen:**

- **Umbau:** Hölzer für neue Öffnungen in bestehenden Wänden fehlen in der Bestellung. Sie nennt Wand und Öffnung, nicht die einzelnen Hölzer. Diese getrennt bestellen. Eine einzelne Schicht abbrechen oder nur eine Öffnung zumauern geht nicht. Ansichten und Schnitte zeigen keine Umbaufarben.
- **Schiefe Decke als Abbruch:** Wird ein Geschoss darüber gesetzt, können sich die oberen und unteren Wände um einige Millimeter überschneiden; `kollision alle`<!-- frato: run --> zeigt die Stelle.
- **Schiefe Böden** nehmen höchstens 5 % Gefälle an, keine Öffnungen und Unterzüge und keine Teilung in Elemente. Auf Kran und Lkw lassen sie sich nicht planen; `verladen` lässt sie und die mit ihnen verknüpften Wände weg und nennt sie. Prüfen, ob alle angrenzenden Wände erfasst sind.
- **Massive Wände** stehen nicht im Zuschnitt, nicht im Krangewicht und nicht in der BTLx-Datei. Massive Decken und Dächer gibt es nicht.
- **Sacklöcher,** die vor der Oberfläche beginnen, können beim Verlängern im Holz verschwinden. Die BTLx-Ausgabe meldet das.
- **Pläne in der Zeichnung** gibt es von Bauteilen, als Grundriss, als Einzelteilblatt und als Satz für den Bauantrag. Ladeblätter gehören nicht dazu: Die Beladung lässt sich ändern, die Blätter gibt `ladeblätter` als PDF, SVG oder DXF aus. In Schnitten und Ansichten des ganzen Hauses können die vielen Positionsnummern das Lesen erschweren. Einzelheiten sind von Hand zu bemaßen. Bögen und Koordinaten lassen sich nicht bemaßen. Der Ausdruck der Pläne auf Papier ist noch nicht geprüft.
- **Maße in Plänen aus 0.7.0:** Bekommt ein gefastes Holz oder ein rechteckiges Hohlprofil einen neuen Querschnitt, behält ein altes Maß daran seine Zahl. Das Programm weist darauf hin. Dann das Maß neu setzen.
- **Rest eines zersägten Holzes:** Wird ein Sparren oder Balken durchgesägt und das Stück mit der alten Nummer gelöscht, tritt der Rest an seine Stelle, behält seine Verbindungen und geht bei Änderungen mit. Wurde die Zeichnung zwischen Sägen und Löschen geschlossen und wieder geöffnet, bleibt der Rest ein loses Holz. Ändern sich dann Dach oder Decke, kann der Rest Kerven, Balkenschuhe oder Zapfen verlieren. Das Programm nennt das Holz. Es ist dann von Hand zu verbinden, bevor Listen und BTLx-Dateien ausgegeben werden. Beim Verschieben von Decke oder Dach den Rest mit auswählen, sonst werden angeschlossene Hölzer zu lang. Das Programm meldet die neue Länge.
- **Gedrehte Pfosten im Bauantrag:** Haben sie Fasen oder Rundungen, die Maßketten prüfen. Kann das Programm den fertigen Querschnitt eines Pfostens auf Schnitthöhe nicht bestimmen, meldet es das und lässt die Pfostenmaße weg.
- **Längsschnitt unter einzelnen Sparren:** Hat ein Haus gezeichnete Wände und einzeln gesetzte Sparren, läuft der Längsschnitt an der längeren Seite entlang, auch wenn der First anders läuft.
- **Hohe Fenster in Fachwerkwänden:** Liegen sie auf oder über der Schnitthöhe, nennt das Programm sie im Grundriss nicht. Im Bauantrag lässt sich die Schnitthöhe nicht einstellen, nur im eigenen Grundriss.
- **Dach ohne Hölzer im Schnitt:** Wo der Schnitt es schneidet, zeigt eine Linie die Dachfläche. Sie läuft auch durch Gauben und Dachfenster.
- **Schräg zur Ansicht:** Auf dem Plan erscheint eine schräge Wand verkürzt. Zum Ablängen gilt der Wert „am Holz“, nicht das Maß in der Ansicht.
- **Beim Spiegeln eines Hauses** werden aus seinen Wänden einzelne Hölzer. Der Grundriss ist dann leer.
- **Reihen der Beplankung** stehen auf Plänen erst, wenn „Beplankung“ auf „Reihen“ steht. Schräge Kanten und sehr enge Stellen von Hand nachzählen.
- **Wärmeverlust und Heizlast** sind mit Handrechnungen verglichen, nicht mit einem zugelassenen Programm. Sie taugen zur Beratung, nicht als Nachweis.
- **Holzquerschnitte und Abstände von Klammern, Nägeln und Schrauben** sind Vorgaben, kein statischer Nachweis. Ob sie reichen, prüft das Programm nicht.
- **Gauben** gibt es als Schleppgauben, mit Satteldach und mit Walm. Dreiecksgauben, Krüppelwalme und Gauben über First, Grat oder Kehle hinweg fehlen. Gauben mit First und Nebendächer enden am Hauptdach immer auf Kehlbohlen; Kehlsparren über einem offenen Dachraum gibt es nur in einem Dach mit gemeinsamem Umriss.
- **Dachaufbau:** Ziegel, Gratlatten, Traufbohlen und Konterlatten entlang von Grat und Kehle fehlen. Latten und Bretter, die dort ohne Holz darunter enden, zählt ein Hinweis.
- **Dächer und Decken an geänderten Wänden:** Ändert sich die Wandhöhe, gehen aufliegende Dächer und Decken mit. Die Auflager prüfen, wenn das Programm eine Lücke oder Überschneidung meldet. Der Umriss folgt einer seitlich verschobenen Wand nur auf Wunsch, mit `mitnehmen=ja` oder der Einstellung dazu ([waende.md](waende.md#länger-und-breiter)), beim Drehen nicht. Er lässt sich auch neu von den Wänden holen (`dachdaten von_wänden=ja`<!-- frato: pattern -->, `deckendaten von_wänden=ja`<!-- frato: pattern -->).
- **Decken:** Balken aus mehreren Stücken stoßen stumpf über der Wand, wenn nichts anderes gewählt ist. Nägel, Schrauben und Bolzen für ihren Stoß sind von Hand zu setzen. Unterzüge enden vor den Wänden, in die Wand hinein gehen sie nicht.
- **Carports und Terrassendächer** haben ein Pultdach. Ein Satteldach auf Pfosten, Schalung und Lattung gibt es dort nicht, das macht `dach`. Pfostenträger und die Befestigung am Haus sind von Hand zu setzen ([carport.md](carport.md)).
- **Treppen** gibt es gerade, mit einem Podest oder gewendelt, mit oder ohne Geländer. Das Programm vergleicht mit üblichen Maßen. Was eine Treppe nach den Vorschriften einhalten muss, sagt es nicht ([treppen.md](treppen.md)).
- **Fachwerkwände** haben nur rechtwinklige Ecken. Fenster- und Türöffnungen mit Stielen und Riegeln lassen sich anlegen. Die Fenster und Türen selbst setzt das Programm nicht ein. Decken und Dächer stehen nicht von selbst auf diesen Wänden ([fachwerk.md](fachwerk.md)).
- **BTLx** enthält die Bearbeitungen am Holz, nicht die Verbindung als Ganzes. Bearbeitungen, die sich nicht genau darstellen lassen, und eingelesene Körper können fehlen. Die Meldungen lesen. Geprüft sind die Dateien nur mit FratoCAD, noch mit keinem anderen Programm und an keiner Maschine. Die Teile dort prüfen, bevor gesägt wird. Eingelesen wurden bisher nur Dateien aus FratoCAD. Bei Dateien anderer Programme ein paar Teile mit dem Original vergleichen.
- **STEP und IFC ausgeben:** Bolzen, Schrauben, Stabdübel, Stahlbleche, Balkenschuhe und Winkel sind dabei, aber ohne Gewinde und ohne Nagellöcher. Wie die Eisenteile in anderen Programmen aussehen, ist noch nicht geprüft.
- **IFC einlesen:** Erkannte gerade Hölzer und Platten lassen sich weiterbearbeiten. Andere lesbare Teile können als Körper ankommen. Einzelne Schnitte daran lassen sich nicht mehr ändern. Kegel und Kugeln kommen nicht immer: Es hängt davon ab, wie das andere Programm sie geschrieben hat. Die Meldung zählt, was fehlt. Form und Bearbeitungen mit dem Original vergleichen.
- **cadwork-Dateien:** Auch hier lassen sich erkannte gerade Hölzer und Platten weiterbearbeiten, andere lesbare Teile können als Körper ankommen. Wände, Dächer und Decken kommen als einzelne Hölzer und Platten, nicht als Wand, die sich höher machen lässt. Von Ankern mit einer Mutter mitten im Stoß bleiben nur die Löcher. Schreiben kann das Programm solche Dateien nicht. Was bei einer Datei fehlt, zählen die Meldungen nach dem Einlesen auf ([austausch.md](austausch.md)). Es ist nicht sicher, dass jede Bearbeitung angekommen ist: Auch hier mit dem Original vergleichen.
- **Ausgefachte Fachwerkwände in einer IFC-Datei:** Wird eine Datei wieder eingelesen, die FratoCAD selbst geschrieben hat, stehen die Ausfachungen in der Eisenteilliste. Gewicht und Volumen stimmen.
- **Die Elemente am Kran** sind experimentell. Gewicht, Schwerpunkt, Anschlagpunkte und der Verladeplan helfen beim Planen. Eine Fachperson muss sie prüfen, bevor gehoben oder geladen wird ([kran.md](kran.md)).
- **Maschinen** und **CNC-Nachbearbeitung** gibt es nicht und sind nicht geplant.
- **Das Installationsprogramm** ist bisher nur auf einem Rechner ausprobiert, noch nicht auf einem frisch eingerichteten Windows. Bei Installationsfehlern kann die ZIP-Datei helfen. Auch darin ist das Programm nicht für Windows signiert. Wurde eine Fassung bis 0.6.0 mit dem Installationsprogramm aktualisiert, kann das Programm danach fehlen. Dann die aktuelle Fassung neu installieren. Zeichnungen und Einstellungen bleiben.
- **Das Programm ist neu.** Fehler sind zu erwarten. Besonders Dateien aus anderen Programmen können Dinge enthalten, die das Programm noch nicht kennt.

## Was vor dem Sägen von Hand zu prüfen ist

Das Programm rechnet die Maße aus dem Körper, nicht aus der Darstellung. Trotzdem gilt:

1. **Jedes Maß, das gesägt wird, auf dem Einzelteilblatt prüfen.** Länge, Querschnitt, Zapfen, Kerve, Bohrung. Mit der Skizze oder dem Aufmaß vergleichen.
2. **Stückzahlen:** Die Hölzer der Stückliste gegen den Plan zählen. Stimmt die Zahl je Position?
3. **Meldungen lesen.** Nach `kollision`, `prüfen`, `btlx` und beim Einlesen von Dateien gibt es Meldungen. Jede nennt etwas, das nicht übersehen werden darf. F7 öffnet sie noch einmal.
4. **Verbindungen mit Problemen** zeigen die Listen unter „Funde“. Eine Kerve, die tiefer ist als erlaubt, ist kein Schönheitsfehler.
5. **Blätter aktuell?** Vor dem Ausdruck `blattprüfung`. Es sagt, welche Blätter nach einer Änderung veraltet sind.
6. **Material und Länge zum Bestellen:** Übermaß und Rest im Zuschnittplan stimmen nur, wenn das eingegebene Material und die Stangenlänge stimmen.
7. **Dateien aus anderen Programmen** mit dem Original vergleichen: Anzahl der Teile, Hauptmaße, ein paar Stichproben an den Verbindungen.
8. **Alles, was tragen soll,** gehört von einer dafür zuständigen Fachperson gerechnet und geprüft. Das Programm macht keine Statik.

## Fehler melden

Auf GitHub, gern auf Deutsch: [Fehler oder Wunsch melden](https://github.com/FratoCAD/FratoCAD/issues/new/choose). Dafür ist ein kostenloses Konto nötig.

**Alles, was dort geschrieben und angehängt wird, ist öffentlich.** Keine Zeichnungen, Bilder oder Dateien mit Namen, Adressen oder anderen Daten von Kunden anhängen, und nichts, was nicht weitergegeben werden darf.

Je genauer die Meldung, desto schneller ist der Fehler weg:

1. **Was zu erwarten war und was passiert ist.** Ein Satz je Teil.
2. **Die Schritte,** mit denen es passiert, in der Reihenfolge. Pfeil nach oben in der Befehlszeile holt die getippten Zeilen zum Kopieren zurück. Bei Mausarbeit die Knöpfe aufschreiben.
3. **Die Version und die Grafikkarte.** Der Befehl `angaben` zeigt beides, „Kopieren“ legt es in die Zwischenablage.
4. **Die Meldung im Wortlaut.** Das Programm zeigt sie in der Statuszeile; F7 öffnet die Liste der Meldungen. Ein Bildschirmfoto reicht auch.
5. **Die Zeichnung,** in der es passiert, vor der nächsten Änderung unter einem neuen Namen gespeichert. Am besten ist eine kleine, die nur den Fehler zeigt. GitHub nimmt `.frato`-Dateien nur als ZIP: Rechtsklick, „In ZIP-Datei komprimieren“. Darf sie nicht öffentlich werden, reichen die Maße der beteiligten Hölzer.
6. **Bei einem Absturz:** die Notiz, die das Programm beim nächsten Start anbietet; sie steht später auch unter `angaben`. Vor dem Einfügen durchlesen. Bei „Arbeit wieder aufnehmen?“ nicht „Löschen“ wählen, bevor der Fehler geklärt ist. Die gesicherte Arbeit liegt im Ordner `%LOCALAPPDATA%\FratoCAD\recovery`; vor dem Weiterarbeiten eine Kopie davon anlegen.
7. **Bei einer Datei aus einem anderen Programm:** aus welchem Programm und welcher Version sie kommt. Solche Dateien enthalten oft Namen und Pfade, die nicht zu sehen sind. Nur anhängen, wenn sie öffentlich sein dürfen.

**Sicherheitslücken** gehören nicht in eine öffentliche Meldung, sondern in eine [vertrauliche](https://github.com/FratoCAD/FratoCAD/security/advisories/new), zum Beispiel wenn eine Datei etwas ausführt oder außerhalb der erlaubten Ordner schreibt. Ein falsches Maß ist ein gewöhnlicher Fehler und gehört in eine öffentliche.

## Baustoffe und alte Zeichnungen

Die Tabelle zeigt je Wechsel ein Beispiel. Das Gewicht für 1 m³ und die Wärmeleitfähigkeit λ in W/(m·K) stehen vor und nach dem Wechsel nebeneinander. Eine einzelne Zahl gilt für beide. Ein Strich heißt: Wert nicht bekannt.

U* in W/(m²·K) ist ein Rechenbeispiel zum Vergleich: 100 mm desselben Stoffs zwischen innen und außen, 1 / (0,13 + 0,1 / λ + 0,04). Der U-Wert einer Wand hängt vom ganzen Aufbau ab. Hinter einer belüfteten Schicht zählt die Deckung nur fürs Gewicht. Bei Deckungen und Profilen zählt das gezeichnete Material, nicht der Hohlraum oder eine vermutete Überdeckung. Die Werte sind Richtwerte, keine Zusicherung für ein bestimmtes Erzeugnis.

Beispiel | Früher → jetzt | kg/m³ | λ | U*
---|---|---:|---:|---:
Laminated solid timber C24 | Konstruktionsvollholz C24 → Balkenschichtholz C24 | 420 → 450 | 0,13 | 1,065
BSH GL24c | Brettschichtholz GL24h → Brettschichtholz GL24c | 420 → 400 | 0,13 → 0,12 | 1,065 → 0,997
BSH GL28h | Brettschichtholz GL24h → Brettschichtholz GL28h | 420 → 460 | 0,13 → 0,12 | 1,065 → 0,997
BSH GL32h | Brettschichtholz GL24h → Brettschichtholz GL32h | 420 → 490 | 0,13 | 1,065
BSH GL32c | Brettschichtholz GL24h → Brettschichtholz GL32c | 420 → 440 | 0,13 → 0,12 | 1,065 → 0,997
European silver fir | Konstruktionsvollholz C24 → Weißtanne | 420 → 455 | 0,13 → 0,125 | 1,065 → 1,031
Furnierschichtholz Buche | Furnierschichtholz (LVL) → Buchen-Furnierschichtholz | 510 → 730 | 0,13 → — | 1,065 → —
Thermally modified spruce | Konstruktionsvollholz C24 → Thermofichte | 420 → 409 | 0,13 → — | 1,065 → —
Altholz Eiche | Eiche → Fachwerk-Altholz (Eiche) | 710 | 0,18 → 0,19 | 1,378 → 1,436
3-Schicht-Platte | Massivholzplatte → Dreischichtplatte | 450 → 500 | 0,13 | 1,065
Holzfaser-Unterdeckplatte | Holzfaserplatte → Diffusionsoffene Holzfaser-Unterdeckplatte | 270 → 190 | 0,05 → 0,045 | 0,461 → 0,418
Multiplex Birke | Sperrholz → Birkensperrholz | 460 → 680 | 0,13 → 0,17 | 1,065 → 1,319
Gipsplatte DF | Gipskartonplatte → Feuerschutz-Gipsplatte (Typ DF) | 700 → 800 | 0,25 | 1,754
Gipsplatte imprägniert | Gipskartonplatte → Imprägnierte Gipsplatte (Typ H2) | 700 → 800 | 0,25 | 1,754
Gipsplatte hart | Gipskartonplatte → Hartgipsplatte 15 mm | 700 → 893 | 0,25 | 1,754
Lehmbauplatte | Lehmputz → Lehmbauplatte (leicht) | 1600 → 500 | 0,73 → 0,14 | 3,257 → 1,131
Earth drywall panel | Gipskartonplatte → Lehmbauplatte (leicht) | 700 → 500 | 0,25 → 0,14 | 1,754 → 1,131
Cement-bonded chipboard | Spanplatte → Zementgebundene Spanplatte | 700 → 1200 | 0,13 → 0,23 | 1,065 → 1,653
Holzfaserhartplatte | Holzfaserplatte → Holzfaser-Hartplatte (HB) | 270 → 1000 | 0,05 → 0,22 | 0,461 → 1,601
Glass wool 040 | Floatglas → Leichte Glaswolle 040 | 2500 → 20 | 0,76 → 0,04 | 3,316 → 0,375
Glaswolle 040 | Mineralwolle → Leichte Glaswolle 040 | 30 → 20 | 0,04 | 0,375
Holzfaser-Aufsparrendämmung | Holzfaserplatte → Holzfaser-Aufsparrendämmplatte | 270 → 190 | 0,05 → 0,045 | 0,461 → 0,418
Rigid wood fibre roof insulation | Mineralwolle → Holzfaser-Aufsparrendämmplatte | 30 → 190 | 0,04 → 0,045 | 0,375 → 0,418
Wood fibre render board | Kalkzementputz → Holzfaser-Putzträgerplatte | 1900 → 175 | 1 → 0,042 | 3,704 → 0,392
Holzfaser-Fassadendämmplatte | Holzfaserplatte → Holzfaser-Putzträgerplatte | 270 → 175 | 0,05 → 0,042 | 0,461 → 0,392
Wood fibre floor insulation | Mineralwolle → Holzfaser-Trittschalldämmplatte | 30 → 135 | 0,04 | 0,375
Holzfaser-Trittschalldämmung | Holzfaserplatte → Holzfaser-Trittschalldämmplatte | 270 → 135 | 0,05 → 0,04 | 0,461 → 0,375
Loose-fill wood fibre insulation | Mineralwolle → Holzfaser-Einblasdämmung | 30 → 37,5 | 0,04 | 0,375
Holzfaser lose | Holzfaserplatte → Holzfaser-Einblasdämmung | 270 → 37,5 | 0,05 → 0,04 | 0,461 → 0,375
EPS 032 | EPS 035 → EPS 032 (Graphit-Polystyrol) | 20 → 17 | — → 0,032 | — → 0,303
Graues EPS | EPS 035 → EPS 032 (Graphit-Polystyrol) | 20 → 17 | 0,035 → 0,032 | 0,33 → 0,303
EPS WLG 040 | EPS 035 → EPS 040 | 20 | — → 0,04 | — → 0,375
PIR-Dämmplatte | PUR 025 → PIR-Dämmkern | 30 | 0,025 → 0,026 | 0,24 → 0,249
Phenolic insulation | Mineralwolle → Phenolharz-Hartschaum (PF 022) | 30 → 40 | 0,04 → 0,022 | 0,375 → 0,212
Calcium silicate insulation | Mineralwolle → Kalziumsilikatplatte (Innendämmung) | 30 → 245 | 0,04 → 0,065 | 0,375 → 0,585
Calcium silicate board | Kalksandsteinmauerwerk → Kalziumsilikatplatte (Innendämmung) | 1800 → 245 | 0,99 → 0,065 | 3,69 → 0,585
Glasschaumplatte | Floatglas → Schaumglasplatte | 2500 → 132,5 | 0,76 → 0,036 | 3,316 → 0,339
Glasschaumschotter | Floatglas → Schaumglasschotter | 2500 → 187,5 | 0,76 → 0,0975 | 3,316 → 0,836
Dämmperlit | Mineralwolle → Perlite-Dämmschüttung | 30 → 95 | 0,04 → 0,051 | 0,375 → 0,469
Dämmhanf | Mineralwolle → Hanfdämmung | 30 → 40 | 0,04 → 0,042 | 0,375 → 0,392
Flax insulation | Mineralwolle → Flachsdämmung | 30 → 35 | 0,04 → 0,038 | 0,375 → 0,357
Jute insulation | Mineralwolle → Jutedämmung | 30 → 35 | 0,04 → 0,0385 | 0,375 → 0,361
Schafwolle | Mineralwolle → Schafwolldämmung | 30 → 55 | 0,04 → 0,0395 | 0,375 → 0,37
Cork insulation board | Mineralwolle → Korkdämmplatte (Expandierter Kork) | 30 → 120 | 0,04 | 0,375
Reed insulation panel | Mineralwolle → Schilfrohrplatte | 30 → 150 | 0,04 → 0,06 | 0,375 → 0,544
Dämmstroh | Mineralwolle → Baustrohballen (Wärmestrom quer zum Halm) | 30 → 100 | 0,04 → 0,049 | 0,375 → 0,452
Posidonia insulation | Mineralwolle → Seegras-Dämmung | 30 → 70 | 0,04 → 0,0425 | 0,375 → 0,396
VIP insulation | Mineralwolle → Vakuumdämmplatte | 30 → 165 | 0,04 → — | 0,375 → —
Perforated clay brick 800 | Ziegelmauerwerk → Hochlochziegel (800 kg/m³) | 1800 → 800 | 0,81 → 0,25 | 3,408 → 1,754
Perforated clay brick 1200 | Ziegelmauerwerk → Hochlochziegel (1200 kg/m³) | 1800 → 1200 | 0,81 → 0,44 | 3,408 → 2,517
Vollziegel Altbau | Ziegelmauerwerk → Altbau-Vollziegel | 1800 → 1700 | 0,81 → 0,76 | 3,408 → 3,316
Clinker brick | Ziegelmauerwerk → Klinkermauerwerk | 1800 → 2000 | 0,81 → 1,045 | 3,408 → 3,764
Sand-lime brick 2000 | Ziegelmauerwerk → Kalksandsteinmauerwerk (2000 kg/m³) | 1800 → 2000 | 0,81 → 1,1 | 3,408 → 3,833
Kalksandstein 2000 | Kalksandsteinmauerwerk → Kalksandsteinmauerwerk (2000 kg/m³) | 1800 → 2000 | 0,99 → 1,1 | 3,69 → 3,833
Sand-lime brick 1400 | Ziegelmauerwerk → Kalksandsteinmauerwerk (1400 kg/m³) | 1800 → 1400 | 0,81 → 0,7 | 3,408 → 3,196
Kalksandstein 1400 | Kalksandsteinmauerwerk → Kalksandsteinmauerwerk (1400 kg/m³) | 1800 → 1400 | 0,99 → 0,7 | 3,69 → 3,196
Aerated concrete 350 | Beton → Porenbetonmauerwerk (PP2 / 350) | 2400 → 350 | 2 → 0,09 | 4,545 → 0,781
Porenbeton 350 | Porenbetonmauerwerk → Porenbetonmauerwerk (PP2 / 350) | 500 → 350 | 0,16 → 0,09 | 1,258 → 0,781
Aerated concrete 600 | Beton → Porenbetonmauerwerk (PP4 / 600) | 2400 → 600 | 2 → 0,16 | 4,545 → 1,258
Porenbeton 600 | Porenbetonmauerwerk → Porenbetonmauerwerk (PP4 / 600) | 500 → 600 | 0,16 | 1,258
Pumice masonry | Ziegelmauerwerk → Naturbims-Vollsteinmauerwerk | 1800 → 800 | 0,81 → 0,31 | 3,408 → 2,03
Pumice concrete block | Beton → Naturbims-Vollsteinmauerwerk | 2400 → 800 | 2 → 0,31 | 4,545 → 2,03
Lightweight concrete block | Beton → Leichtbeton-Hohlblockstein | 2400 → 1000 | 2 → 0,49 | 4,545 → 2,673
Sandstone masonry | Ziegelmauerwerk → Sandstein | 1800 → 2375 | 0,81 → 1,95 | 3,408 → 4,519
Limestone masonry | Ziegelmauerwerk → Kalkstein | 1800 → 2250 | 0,81 → 2,5 | 3,408 → 4,762
Granite masonry | Ziegelmauerwerk → Granit | 1800 → 2800 | 0,81 → 3,5 | 3,408 → 5,036
Natural slate masonry | Ziegelmauerwerk → Naturstein Schiefer | 1800 → 2750 | 0,81 → 2 | 3,408 → 4,545
Rubble masonry | Ziegelmauerwerk → Schweres Bruchsteinmauerwerk | 1800 → 2800 | 0,81 → — | 3,408 → —
Lehmflechtwerk | Lehmputz → Strohlehm (Gefach) | 1600 → 1400 | 0,73 → 0,59 | 3,257 → 2,946
Dämmlehm | Mineralwolle → Leichtlehm | 30 → 800 | 0,04 → 0,25 | 0,375 → 1,754
Clay brick masonry | Ziegelmauerwerk → Lehmsteinmauerwerk | 1800 | 0,81 → 0,91 | 3,408 → 3,573
Lehmstein | Lehmputz → Lehmsteinmauerwerk | 1600 → 1800 | 0,73 → 0,91 | 3,257 → 3,573
Anhydrite screed | Zementestrich → Calciumsulfatestrich (Anhydrit) | 2100 → 1975 | 1,4 → 1,2 | 4,142 → 3,947
Asphalt screed | Zementestrich → Gussasphaltestrich | 2100 → 2300 | 1,4 → 0,75 | 4,142 → 3,297
Eichenparkett | Eiche → Massivparkett (Laubholz) | 710 → 745 | 0,18 | 1,378
Dielenboden | Schalung → Holzdielenboden (Nadelholz) | 420 → 500 | 0,13 | 1,065
Steinplatten | Ziegelmauerwerk → Naturstein-Bodenplatten | 1800 → 2600 | 0,81 → 2,3 | 3,408 → 4,684
Betondachpfanne | Beton → Betondachstein | 2400 → 2100 | 2 → 1,4 | 4,545 → 4,142
Stehfalz Aluminium | Aluminium → Stehfalzdeckung Aluminium | 2700 | 160 → 220 | 5,861 → 5,867
Lärchenschindeln | Lärche → Holzschindeln (Lärche) | 600 → 595 | 0,155 → 0,13 | 1,227 → 1,065
Acrylic render | Kalkzementputz → Kunstharzputz | 1900 → 1100 | 1 → 0,7 | 3,704 → 3,196
Stainless steel | Stahl S235 → Chrom-Nickel-Edelstahl | 7850 → 7700 | 50 → 13 | 5,814 → 5,628
Acrylic glass | Floatglas → Acrylglas (PMMA) | 2500 → 1180 | 0,76 → 0,184 | 3,316 → 1,402
Dry screed board (gypsum fibre) | Zementestrich → Gipsfaserplatte | 2100 → 1150 | 1,4 → 0,32 | 4,142 → 2,073
