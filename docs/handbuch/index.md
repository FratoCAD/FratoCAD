# FratoCAD, Handbuch

FratoCAD ist ein freies 3D-CAD für den Holzbau. Es läuft unter Windows. Damit lassen sich Balken, Rundhölzer und Platten zeichnen und mit Holzverbindungen verbinden, Wände, Decken, Dächer und Treppen bauen, die Teile nummerieren und Listen, Einzelteilblätter und Dateien für andere Programme ausgeben.

Dieses Handbuch ist für Zimmerer und Techniker, die schon mit einem Holzbau-CAD gearbeitet haben. Es erklärt, wie sich eine Aufgabe erledigen lässt. Jede Aufgabe steht in nummerierten Schritten, mit dem Knopf, dem Befehl zum Eintippen und einem Beispiel mit Zahlen.

Das Programm ist eine Alpha. Was hier steht, gilt für den Stand, mit dem dieses Handbuch geschrieben wurde. Was fehlt, steht in [diese-alpha.md](diese-alpha.md).

## Was das Programm kann

- **Hölzer zeichnen:** Balken, Rundhölzer, Platten, Platten nach Umriss. Schieben, kopieren, drehen, verteilen, spiegeln, durchschneiden (quer und der Länge nach), in mehrere Teile zerteilen, verschweißen, in der Länge und im Querschnitt ändern, eine Halle breiter oder höher machen. Hilfslinien, Hilfspunkte und Achsraster. Fangen an Kanten, Ecken und Hilfen.
- **Verbindungen:** Stirnschnitt, Kappschnitt, Ausklinkung, Aussparung, Anpassung, Zapfen, Versatz, Schwalbenschwanz, Längsstoß (gerades, schräges Blatt, Hakenblatt), Scherzapfen, Überblattung, Kerve, First, Fremdfeder, Stufenfalz, Gehrung, Bohrung, dazu Fasen, Kantenprofile, Balkenköpfe und Holznägel. Bolzen, Schrauben, Stabdübel, Gewindestangen und eingeschlitzte Stahlbleche. Vorgaben für oft gebrauchte Maße.
- **Dächer:** Satteldach, Walmdach und Pultdach mit Pfetten, Sparren, Graten, Kehlen und Kerven, auf Wänden oder auf einem Umriss. Öffnungen für Dachfenster und Schornstein mit Wechseln, Gauben mit Schleppdach, Satteldach oder Walm, mit Front, Fenster und Wangen. Ein Nebendach endet am Hauptdach, mit Kehlbohlen und Schiftern. Dachaufbau mit Schalung, Konterlattung, Lattung nach Lattmaß, Dämmung und Innenbekleidung. Auch das Dach bleibt ein Dach: Ändert sich die Neigung, rechnet das Programm alle Hölzer neu.
- **Wände:** Holzrahmenwände mit Schwelle, Rähm, Ständern, Sturz, Brüstungsriegel, Platten und Lattung, mit Öffnungen für Fenster und Türen. Giebelwände reichen bis unter das Dach. Die Wand bleibt eine Wand: Ändert sich die Höhe, folgen ihre Hölzer.
- **Detailgruppen:** Ecken, Anschlüsse, Fenster, Türen und Elementstöße, wie der eigene Betrieb sie baut, nach Werten oder selbst gezeichnet. Nach der Wahl einer Gruppe sind nur noch die Wände zu zeichnen.
- **Fenster und Haustüren:** Einbau des bestellten Fensters in die Wand: Öffnung, Fugen, Laibungsbretter, Fensterbänke, Keil und Tragklötze, nach dem Wandaufbau. Dazu die Fensterliste für den Tischler.
- **Elemente:** Wände, Decken und Dächer in Stücke teilen, die in der Halle gebaut und mit dem Kran gesetzt werden, mit Gewicht, Schwerpunkt und Anschlagpunkten.
- **Decken:** Balkenlage mit Platten, auf Wänden oder auf einem Umriss, mit Wechseln um Treppe und Schornstein, Unterzügen auf Stützen, Randbohle, Füllhölzern und Schichten darunter.
- **Treppen:** aus Wangen, Trittstufen und Setzstufen, eingestemmt oder aufgesattelt, gerade, mit Podest oder gewendelt, mit Geländer, eingeteilt nach der Schrittmaßregel.
- **Auswerten:** Positionsnummern, Prüfung der Nummern, Prüfung auf Kollisionen, Stücklisten (Produktion, Bestellung, Platten, Material) mit Preisen, eigene Listen, Zuschnittplan, ganze Platten zum Bestellen, Dämmung und Folien, Eisenteilliste, Listen der Elemente, Räume und Baugruppen, U-Werte, Ausgabe als CSV oder Excel.
- **Zeichnungen:** Einzelteilblätter, Pläne von Bindern, Wänden, Decken, Elementen und Häusern, Grundrisse mit Räumen und alle Pläne für den Bauantrag, als PDF, SVG oder DXF, mit eigenem Schriftfeld.
- **Austausch:** IFC (ausgeben und einlesen), STEP (ausgeben und einlesen), BTLx (ausgeben und einlesen), cadwork-Dateien (einlesen), DXF-Pläne unter das Modell legen.
- **Wiederverwenden:** Teile in andere Zeichnungen mitnehmen, über die Zwischenablage, aus einer Datei oder aus dem eigenen Katalog.
- **Ordnung und Ansichten:** Baugruppen, gekoppelte Hölzer, gemerkte Ansichten, Ausblenden, Schnittansicht, Arbeitsebene, Messen.
- **KI-Zugang:** Ein KI-Agent auf dem eigenen Rechner kann über einen lokalen MCP-Server in der Zeichnung arbeiten. Der Server muss von Hand eingeschaltet werden.

## Was noch fehlt

Was fehlt und was noch nicht verlässlich ist, steht in [diese-alpha.md](diese-alpha.md). Diese Seite lesen, bevor eine Zahl aus dem Programm verwendet wird. Maschinenanbindung, CNC-Nachbearbeitung und Maschinensteuerung gibt es nicht und sind nicht geplant.

## Inhalt

| Datei | Worum es geht |
|---|---|
| [diese-alpha.md](diese-alpha.md) | Was neu ist, was fehlt, was von Hand zu prüfen ist, wie Fehler gemeldet werden |
| [erste-schritte.md](erste-schritte.md) | Die ersten zehn Minuten, Start, Fenster, Maus, Befehlszeile, Rückgängig, Speichern, Wiederherstellen nach einem Absturz |
| [konstruieren.md](konstruieren.md) | Hölzer zeichnen und ändern, Punkte und Fangen, Arbeitsebene, Auswahl, Ausblenden, Hilfen. Mit dem Beispiel eines kleinen Binders |
| [verbindungen.md](verbindungen.md) | Verbindungen, Vorgaben, Verbindungsmittel. Der Binder wird fertig |
| [carport.md](carport.md) | Carport und Terrassendach mit einem Befehl; ein Carport aus einzelnen Hölzern bis zu Listen, Plan und BTLx |
| [waende.md](waende.md) | Wände, Öffnungen, Schichten, Geschosse, Dächer mit Gauben und Dachaufbau, U-Werte |
| [fachwerk.md](fachwerk.md) | Fachwerkwände aus Schwelle, Stielen, Riegeln, Streben und Rähm, mit Öffnungen und Gefachen |
| [fenster.md](fenster.md) | Fenster und Haustüren einbauen: Rahmen und Öffnung, Fuge, Lage in der Wand, Laibung, Fensterbänke, Fensterliste |
| [detailgruppen.md](detailgruppen.md) | Mit eigenen Details bauen: Ecken, Fenster, Elementstöße, selbst gezeichnete Details |
| [decken.md](decken.md) | Decken aus Balken und Platten, Treppe und Schornstein, Decke und Dach |
| [kran.md](kran.md) | Elemente von Wänden, Decken und Dächern: Gewicht, Schwerpunkt, Anschlagpunkte, Elementliste, Verladeplan |
| [treppen.md](treppen.md) | Treppen, gerade, mit Podest oder gewendelt, Stufen, Wangen, Geländer, Grenzwerte |
| [umwehrung.md](umwehrung.md) | Geländer um das Treppenloch, an Galerie, Balkon und Terrasse |
| [wiederverwenden.md](wiederverwenden.md) | Teile in andere Zeichnungen holen: Zwischenablage, Zeichnung einfügen, Katalog |
| [listen.md](listen.md) | Namen, Nummern, Prüfungen, Listen, Preise, eigene Listen, Zuschnittplan, Platten bestellen, Excel |
| [materialien.md](materialien.md) | Die Materialliste: Dichten, Querschnitte, Lagerlängen, Preise, Werte für Wärme und Feuchte, als Datei |
| [zeichnungen.md](zeichnungen.md) | Projekt, Firma und Schriftfeld, Einzelteilblätter, Pläne, Grundrisse und Räume, Pläne für den Bauantrag |
| [bauantrag-plan.md](bauantrag-plan.md) | Bauantrag als Plan: Blätter behalten, ordnen, beschriften, dem Haus folgen lassen und drucken |
| [austausch.md](austausch.md) | IFC, STEP, BTLx, DXF, cadwork-Dateien |
| [baugruppen-ansichten.md](baugruppen-ansichten.md) | Baugruppen, gemerkte Ansichten, Schnittansicht, Darstellung vom Drahtmodell bis zum Körper mit Material, Prüfungen |
| [ki-zugang.md](ki-zugang.md) | Der lokale MCP-Server für KI-Agenten |
| [tasten.md](tasten.md) | Tabelle der Tasten und der Maus |

## Schreibweise in diesem Handbuch

- **Knöpfe** stehen in Anführungszeichen, so wie das Programm sie nennt, zum Beispiel „balken“. Auf dem Knopf steht das Wort, das sich auch in die Befehlszeile tippen lässt. Ist das Fenster schmal, bleibt nur das Symbol. Der Name erscheint, wenn die Maus darauf steht.
- `Befehle` zum Eintippen stehen in Schreibmaschinenschrift. In die Befehlszeile tippen und Enter drücken.
- Maße sind Millimeter. Winkel sind Grad. Z zeigt nach oben.
- Die Tasten heißen wie auf der deutschen Tastatur: Strg, Umschalt, Entf.
- Die Hölzer haben Nummern, die das Programm vergibt (zum Beispiel `#12`). Die Zahlen in den Beispielen gelten, wenn die Beispiele in dieser Reihenfolge in einer neuen, leeren Zeichnung eingetippt werden.
