# Einzelteilblätter und Pläne

Ein Einzelteilblatt zeigt ein Teil mit allen Seiten, den Maßen und einem Schriftfeld. Es wird für den Abbund und für den Zuschnitt gebraucht. Es gibt ein Blatt je Positionsnummer, nicht je Holz. Acht gleiche Sparren haben also ein Blatt.

Der Knopf „einzelteil“ steht im Reiter „Auswerten“, Gruppe „Ausgeben“.

![Ein Einzelteilblatt](bilder/einzelteilblatt.png)

## Blätter ausgeben

Voraussetzung: Die Hölzer haben Positionsnummern (siehe [listen.md](listen.md)). Fehlen sie, vergibt das Programm sie nicht von allein. Zuerst `nummern` eingeben.

1. Die Hölzer wählen oder nichts wählen, wenn alle drei Positionen des Binders ein Blatt bekommen sollen.
2. Knopf „einzelteil“. Das Programm fragt nach der Datei. Oder tippen:

   <!-- frato: given @binder | nummern purpose=production -->
   ```
   einzelteil blaetter.pdf papier=a3
   ```

   Sollen nur einige Teile ein Blatt bekommen, sie zuerst nennen: `einzelteil #2,#4 blaetter.pdf`<!-- frato: pattern -->.

Beim Binder entstehen drei Blätter: Sparren (Nr. 1), Hängepfosten (Nr. 2), Zerrbalken (Nr. 3). Der Maßstab richtet sich nach Teil und Papier. Auf A4 ist der Zerrbalken 1:10 und der Hängepfosten 1:5, auf A3 sind alle drei 1:5.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `elements` | welche Hölzer | die Auswahl, ohne Auswahl alle |
| `path` | Datei: `.pdf`, `.svg` oder `.dxf` | nötig |
| `paper` | `a4`, `a3`, `a2`, `a1` oder `a0` | `a4` |
| `orientation` | Lage des Papiers: `quer`, `hoch` oder `auto` | `auto`: hoch, wenn das Teil dadurch größer wird und ganz aufs Blatt passt, sonst quer |
| `language` | `de` oder `en`, Sprache der Blätter | Sprache des Programms |
| `only_worked` | `ja`: nur Teile mit Verbindungen, Löchern oder schrägen Schnitten | `nein` |
| `only_stale` | `ja`: nur veraltete Blätter neu drucken | `nein` |

**Nur Teile, an denen etwas zu tun ist.** In einem ganzen Haus sind die meisten Teile nur rechtwinklig abgelängt: Ständer, Riegel, ganze Platten. Dafür genügt die [Stückliste](listen.md). Nach dem Knopf „einzelteil“ auf „Nur Teile mit Verbindungen, Löchern oder schrägen Schnitten“ klicken und `j` tippen, dann bekommen sie kein Blatt. In einer Zeile getippt:

```
einzelteil abbund.pdf only_worked=ja
```

Die Meldung sagt, wie viele Blätter weggelassen sind. Beim Binder bleiben alle drei, denn jedes Holz hat dort eine Verbindung. Ein Teil mit einer Bemerkung behält sein Blatt, ob sie von Hand geschrieben ist oder vom Programm, etwa zu einer fehlerhaften Verbindung. Bei gleichen Teilen genügt eine Bemerkung an einem davon. Eine Platte behält es, wenn sie kein Rechteck ist oder einen Ausschnitt hat.

Die Dateiart bestimmt die Ausgabe:

- **PDF:** eine Datei, eine Seite je Positionsnummer.
- **SVG** und **DXF:** eine Datei je Blatt. Der Name entsteht aus dem eingegebenen Namen und der Nummer, aus `teil.svg` wird `teil-1.svg`, `teil-2.svg`, `teil-3.svg`.
- Das DXF hat die Ebenen `VISIBLE`, `HIDDEN`, `CENTRE`, `DIMENSION`, `FRAME`, `ARROWS` und `TEXT`.
- Die SVG-Datei nennt die Schrift IBM Plex Sans, bettet sie aber nicht ein. Ohne die Schrift auf dem Rechner nimmt der Betrachter eine andere.

## Was auf dem Blatt steht

- Die vier Längsseiten, nummeriert: 1 Vorderseite, 2 Oberseite, 3 Rückseite, 4 Unterseite.
- Die beiden Stirnseiten.
- Eine kleine Übersicht des Teils im Raum.
- Maße für Länge, Querschnitt, Zapfen, Kerven, Bohrungen und Einschnitte.
- Winkel der Endschnitte, gemessen zwischen Schnitt und Längskante, nicht zum rechtwinkligen Schnitt. Ein lotrechter Schnitt an einem Sparren mit 38° Neigung steht also mit 52° auf dem Blatt. An einer Säge, deren Null der rechtwinklige Schnitt ist, 90° weniger diesen Winkel einstellen, hier 38°. Ein rechtwinkliger Schnitt hat keine Angabe. Die schräge Schulter neben einem Zapfen, etwa am Kopfband, ist genauso bemaßt.
- Zapfenlöcher mit schrägem Grund haben neben der größten Tiefe den Winkel jeder Fläche des Grundes zur Seite des Holzes, zum Beispiel „max. 53 tief, Grund links 45°, rechts 45°“. Fehlt dafür der Platz, stehen die kleinste und die größte Tiefe da: „0 bis 53 tief“. Ist der Grund eben und nur ein Ende schräg, wie bei abgestirnten Zapfen, steht da: „50 tief, Enden 45° und 90°, unten 77,3 lang“.
- Kerven, die innen tiefer sind als an der Seite, wie am Gratsparren über einer Hausecke: An der Seite steht die Tiefe zum Anreißen. Dazu kommt ein Hinweis wie „größte Tiefe 62,3, verbleibendes Holz 177,7“. Dort ist der Gratsparren am schwächsten.
- Lange Teile sind in der Mitte gekürzt. Bruchlinien zeigen das an, und im Schriftfeld steht beim Maßstab „gekürzt“.
- Probleme an Verbindungen stehen als Bemerkung auf dem Blatt, zum Beispiel eine Kerve, die tiefer ist als erlaubt.
- Ein Körper aus einem anderen Programm bekommt Ansichten, Außenmaße und die Maße seiner runden Löcher. Hat er sehr viele kleine Flächen, steht das als Bemerkung auf dem Blatt. Dann hat nicht jede Bohrung und jeder Ausschnitt dort Maße. Die fehlenden im Modell abnehmen.

Das Schriftfeld enthält: Nr., Bauteil, Stück, Material, Querschnitt, Länge des fertigen Teils mit Zapfen, Gruppe, Volumen je Stück, Gewicht je Stück, Bemerkung, Projekt, Datei, Datum, Maßstab und Stand. „Stand“ sind zwölf Zeichen. Sie ändern sich, wenn sich am Teil etwas ändert. Projekt, Auftraggeber, Änderungen und die eigene Firma mit Logo kommen dazu, sobald sie eingegeben sind, siehe „Projekt, Firma und Schriftfeld“.

## Projekt, Firma und Schriftfeld

Die vier Knöpfe „projekt“, „planindex“, „firma“ und „schriftfeld“ stehen im Reiter „Auswerten“, Gruppe „Zeichnungen“. Sie öffnen dasselbe Fenster, jeder auf seiner Seite. Änderungen gelten sofort. Alles lässt sich auch tippen.

Was leer ist, fehlt auf dem Blatt, und die Zeile verschwindet. Ohne Angaben sehen die Blätter aus wie bisher. Nur auf Plänen für den Bauantrag bleiben leere Felder stehen, damit sie sich von Hand ausfüllen lassen.

Die Zeichnung geht vor. Kein Maß fällt weg, weil im Schriftfeld viel steht, und der Maßstab wird höchstens eine Stufe kleiner. Reicht der Platz dafür nicht, lässt FratoCAD im Schriftfeld etwas weg: erst leere Zeilen, dann ältere Änderungen, dann Zeilen wie die eigenen, die Anschrift oder den Auftraggeber. Nummer, Bauteil, Stück, Material, Querschnitt, Länge, Projekt, Maßstab und Datum bleiben immer. Eine Meldung nennt die Blätter. Auf A3 steht meistens alles.

### Das Projekt

Die Angaben zum Projekt gehören zur Zeichnung und werden mit ihr gespeichert. `zurück` nimmt eine Eingabe zurück. Bei einer neuen Zeichnung mit einer Vorlage fehlen Projekt, Nummer, Auftraggeber, Bauort, Flurstück, Norden und Änderungen der Vorlage. Von den eigenen Zeilen bleiben die Überschriften.

```
projekt projekt="Carport Lindenallee" nummer=2026-114 auftraggeber="Familie Beispiel" bauort="Lindenallee 12, 99999 Musterstadt" drawn_by="A. Beispiel"
projekt checked_by="B. Muster" bemerkung="Maße am Bau prüfen" lines="Statik: Ingenieurbüro Muster; Windzone: 2"
projekt flurstück="Flur 3, Flurstück 120/4" entwurfsverfasser="C. Entwurf" norden=15
```

Flurstück (`parcel`) und Entwurfsverfasser (`designer`) braucht vor allem der Bauantrag. `north` sagt, wo Norden ist: in Grad im Uhrzeigersinn, 0 ist oben im Plan, 90 rechts.

`lines` gibt bis zu sechs eigene Zeilen aus Überschrift und Text. Name und Nummer des Projekts stehen auch über den [Listen](listen.md). Der Name kommt in STEP-, IFC- und BTLx-Dateien mit, die Baustelle in IFC-Dateien.

### Änderungen

Hat ein Blatt die Werkstatt verlassen und ändert sich noch etwas, die Änderung festhalten:

<!-- frato: expect 2 "Änderung B vom" -->
```
planindex "Erste Ausgabe für die Werkstatt"
planindex "Pfosten 10 cm länger"
```

Die erste Änderung bekommt den Index A, die nächste B. Für Zahlen statt Buchstaben der ersten `index=1`<!-- frato: pattern --> geben, dann geht es mit 2 weiter. Das Datum ist das von heute, mit `date=24.12.2026`<!-- frato: pattern --> ein anderes. Wird ein Index genannt, den es schon gibt, wird diese Änderung berichtigt. Auf dem Plan steht eine kleine Tabelle mit den fünf neuesten Änderungen, die neueste oben. Wie viele ältere es gibt, steht darüber. Das Einzelteilblatt zeigt nur die neueste.

`planindexlöschen B`<!-- frato: run --> nimmt eine Änderung wieder weg.

Der Index sagt, was mitgeteilt werden soll. Ob ein gedrucktes Blatt noch zum Teil passt, sagt weiterhin `blattprüfung`.

### Die Firma

Name, Anschrift und Logo gelten für alle Zeichnungen auf diesem Rechner. Sie kommen erst beim Ausgeben auf das Blatt. In einer weitergegebenen Zeichnung stehen sie nicht, auf den eigenen Blättern schon.

```
firma "Zimmerei Holzwurm GmbH" address="Sägewerkstraße 7; 99999 Musterstadt; Tel. 0000 56789"
logo logo.svg
```

Das Logo ist eine PNG-, JPEG- oder SVG-Datei. FratoCAD behält eine Kopie, die Datei kann danach gelöscht werden. Eine SVG-Datei darf Formen, Linien und Verläufe enthalten. Die Schrift muss in Pfade umgewandelt sein, das können die üblichen Zeichenprogramme. Mit Bildern, Mustern, Masken oder gestrichelten Linien lehnt FratoCAD sie ab und sagt warum. Das Logo dann als PNG speichern. Im DXF steht statt des Logos ein Rahmen mit dem Namen der Firma. `logolöschen`<!-- frato: run --> nimmt das Logo weg.

### Der Fuß für den Bauantrag

Pläne für den Bauantrag haben ein eigenes Schriftfeld. Darin stehen Bauvorhaben, Bauherr, Baugrundstück mit Flurstück, Planinhalt, Blattnummer, Maßstab, Datum, Entwurfsverfasser und die eigene Firma mit Logo. Für die Unterschriften von Bauherr und Entwurfsverfasser bleiben zwei Felder frei.

FratoCAD trägt nur ein, was der Plan selbst weiß: Planinhalt, Blattnummer, Maßstab und Datum. Das Datum ist das der neuesten Änderung im Änderungsindex, sonst das von heute. Alles andere kommt aus den Angaben zu Projekt und Firma. Was nicht eingegeben ist, bleibt frei, nur die Überschrift steht da.

Unter den Plänen des Befehls `bauantrag` steht er von selbst. So kommt er auch unter alle anderen Pläne:

```
blatteinrichtung plans=permit
übersicht bauantrag.pdf
```

Zwei Formen sind dabei: „Mitgeliefert“ hat mehrere Zeilen mit Unterschriften, „Mitgelieferter Streifen“ ist eine niedrige, breite Zeile ohne Unterschriften und ohne Blattnummer. Beide lassen sich als eigenes Schriftfeld kopieren und umbauen, siehe „Ein eigenes Schriftfeld“. Felder der Werkstatt wie Bemerkung, Maße und Stand gibt es hier nicht.

```
blatteinrichtung "Mitgelieferter Streifen"
übersicht streifen.pdf
```

Mit `blatteinrichtung schriftfeld="" plans=plan`<!-- frato: run --> ist alles wieder wie vorher. Im Fenster steht dasselbe auf der Seite „Schriftfeld“ unter „Bauantrag“. Vor dem Einreichen prüfen, was die Bauaufsicht auf dem Plan verlangt.

### Rand zum Lochen

```
blatteinrichtung punch=left
```

Damit bleiben links 20 mm frei. Mit `top` bleiben 20 mm an der langen Seite frei, im Querformat oben, im Hochformat links. Mit `none` sind es ringsum 10 mm. Das gilt für alle Blätter.

### Ein eigenes Schriftfeld

Gefällt das mitgelieferte Schriftfeld nicht, lässt sich ein eigenes machen. Am einfachsten geht das im Fenster auf der Seite „Schriftfeld“:

![Die Seite „Schriftfeld“ mit Bild und Zeilen](bilder/schriftfeld.png)

1. Neben „Kopie anlegen“ einen Namen eingeben und auf den Knopf klicken. Gibt es den Namen schon, wird nichts überschrieben, bis „Das andere ersetzen“ gewählt wird.
2. „Einzelteilblätter“, „Pläne“ oder „Bauantrag“ wählen. Das Bild zeigt das Schriftfeld so, wie es gedruckt wird. Was noch leer ist, zeigt ein Beispiel.
3. Rechts auf ein Feld klicken. Darunter lässt es sich austauschen, nach links, rechts, oben oder unten schieben, mit „↙“ unter das linke Feld stellen oder entfernen. Auch sein Anteil an der Breite wird dort geändert. Das Logo ist ein Feld wie die anderen.
4. Mit „+ Feld“ und „+ Zeile“ kommt etwas dazu.
5. Beim Bauantrag stehen über den Zeilen die beiden mitgelieferten Formen. Ein Klick darauf nimmt eine davon, auch wenn schon etwas geändert ist. Die Änderungen an dieser Form sind dann weg.

Dasselbe als Befehl, hier mit dem Logo rechts:

```
schriftfeld Werkstatt part="Nummer 20, Name 60, Stück 20 @ 11 groß; Material, Abmessung, Länge; Firma 70, Logo 30 @ 16; Datum, Maßstab, Stand"
blatteinrichtung Werkstatt
einzelteil werkstatt.pdf
schriftfeld Werkstatt permit="Projekt 60, Planinhalt 40 @ 13 groß; Bauort/Flurstück 70, Maßstab/Datum 30 @ 20; Unterschrift Bauherr, Unterschrift Entwurfsverfasser @ 20"
```

`part` ist das Schriftfeld für Einzelteilblätter, `plan` das für Pläne und `permit` das für den Bauantrag.

Zeilen trennt ein Semikolon, Felder ein Komma. Hinter einem Feld steht sein Anteil an der Breite in Prozent. Felder ohne Anteil teilen sich den Rest. Hinter `@` steht die Höhe der Zeile in Millimetern. `groß` heißt große Schrift. Mit `/` stehen bis zu vier Felder an einer Stelle untereinander. Eine Zeile mit `daneben` steht links neben den anderen, wenn im Rahmen mindestens zweimal die Schriftfeldbreite plus 110 mm Platz ist. Bei 138 mm Schriftfeldbreite reicht A3 quer, A3 hoch nicht. `schriftfelder`<!-- frato: run --> nennt alle Felder.

Ein langer Name bricht um und wird kleiner, bis er in sein Feld passt. Erst wenn das nicht reicht, endet er mit „…“.

Für einen Kollegen lassen sich die eigenen Schriftfelder in eine Datei schreiben, und er liest sie ein. Firma und Logo sind nicht dabei. Liest er dieselbe Datei noch einmal ein, ändert sich nichts.

```
schriftfelderaus schriftfelder.json
schriftfelderein schriftfelder.json
```

Mit `blatteinrichtung schriftfeld=""`<!-- frato: run --> gilt wieder das mitgelieferte Schriftfeld. `schriftfeldlöschen Werkstatt`<!-- frato: run --> löscht das eigene. Das lässt sich nicht zurücknehmen.

Ein KI-Agent darf die Angaben zum Projekt ändern, Firma, Logo und Schriftfelder nicht. Kein Befehl nennt ihm Namen oder Anschrift der Firma. Blätter, die er ausgibt, tragen aber die Firma wie alle anderen; darf er Dateien lesen, kann er sie dort sehen.

## Sind die Blätter noch aktuell?

Wird nach dem Drucken weitergezeichnet, stimmen die Blätter vielleicht nicht mehr. Das prüft der Knopf „blattprüfung“, Reiter „Auswerten“, Gruppe „Zeichnungen“. Dafür vermerkt die Zeichnung beim Drucken, wie die nummerierten Blätter aussahen. Sie gilt deshalb als geändert, und beim Schließen fragt das Programm nach dem Speichern. Werden dieselben Blätter noch einmal gedruckt, ändert sich nichts.

```
blattprüfung
```

Beispiele mit dem Binder:

<!-- frato: pattern -->
| Lage | Meldung |
|---|---|
| noch nie gedruckt | „Es wurden noch keine Blätter gedruckt.“ |
| gedruckt, nichts geändert | „Alle 3 gedruckten Blätter sind aktuell.“ |
| nach `schieben #1 @0;0;5` | „2 Blätter sind veraltet: 1, 2“ |

Geschoben ist nur der Zerrbalken, veraltet sind aber Sparren und Hängepfosten: Ihre Verbindungen folgen dem Zerrbalken. Er selbst hat noch dieselbe Form, sein Blatt gilt weiter. Mit `zurück` ist alles wieder aktuell. Werden Blätter, die noch stimmen, noch einmal gedruckt, merkt sich das Programm nichts Neues. Gezählt werden die Blätter: Hat eine Nummer zwei, weil ihre Teile verschieden sind, zählen beide.

**Nur das Veraltete neu drucken.** Nicht jeder veraltete Plan muss einzeln gedruckt werden:

```
übersicht binder.pdf
schieben #1 @0;0;5
pläneerneuern neu.pdf
```

`pläneerneuern` zeichnet veraltete Pläne noch einmal, mit denselben Ansichten wie beim letzten Druck, und lässt weg, was noch stimmt. Das Papier wählt das Programm neu, oder `paper` gibt es an. Pläne, deren Hölzer oder Ladungsnummern es nicht mehr gibt, vergisst die Zeichnung und nennt sie. Auch die Sätze auf dem Blatt zählen: Steht dort nach einem Update ein neuer Hinweis, gelten ältere Drucke als veraltet. Die Pläne für den Bauantrag gehören zusammen, die druckt `bauantrag` neu.

**Ladeblätter:** Fällt eine Ladung weg, rücken die nächsten um eine Nummer auf. Deshalb den Verladeplan prüfen und geänderte Blätter mit `ladeblätter` selbst neu drucken, auch wenn sich nur das Gewicht geändert hat.

Für die Einzelteilblätter gibt es dasselbe als Wert: Mit `only_stale=ja` druckt `einzelteil` nur die Nummern neu, die `blattprüfung` als veraltet nennt. Auch wenn nichts gedruckt wird, nennt die Antwort die Zahl der Fertigungsteile ohne Blatt und die ersten zehn Nummern sowie die Zahl der Blätter mit unbekanntem Stand. Nach einem Druck stehen alle fehlenden Nummern in den Einzelheiten. Für den ersten Druck und für Blätter mit unbekanntem Stand den Schalter auslassen.

**Fehlt ein Blatt?** Auch das sagt `blattprüfung`: Hat ein Element aus der [Elementliste](kran.md) noch kein eigenes Blatt, nennt die Meldung es mit Nummer und Namen. Ein Plan des ganzen Geschosses zählt nicht als Blatt des Elements.

**Alle Zeichnungen auf einen Blick:** In den Listen (F4) im Reiter „Stücklisten“ die Zeichnungsliste wählen. Dort steht jeder gedruckte Plan, jeder Plan, der in der Zeichnung liegt, jedes Element ohne Plan und jede Position mit ihrem Stand: aktuell, veraltet, noch nicht gedruckt oder noch nicht gezeichnet. Ein Klick auf die Zeile wählt die Teile. Als Datei entsteht sie so:

```
liste drawings zeichnungen.csv
```

## Pläne von Bindern, Wänden und Häusern

Ein Plan zeigt viele Hölzer zusammen im Maßstab, mit Positionsnummern, Maßen, Schnitten und einer Stückliste. Er hilft beim Zusammenbauen und Prüfen. Auch hier sollten die Hölzer schon Nummern haben.

<!-- frato: table 2 pattern=2 -->
| Knopf | Befehl | Wirkung |
|---|---|---|
| „übersicht“ | `übersicht binder.pdf` | ein Plan der gewählten Hölzer, ohne Auswahl von allen |
| „pläne“ | `pläne group waende.pdf` | ein Plan je Gruppe in einem PDF. Jede Wand und jedes Dach ist eine Gruppe. Eine Wand mit Platten bekommt mehrere Seiten: das Gerüst und jede beplankte Seite. Mit `storey` ein Plan je Geschoss, und was in keinem Geschoss ist, zum Beispiel das Dach, bekommt ein eigenes Blatt, mit `assembly` einer je Element und je Baugruppe, mit `construction` je Konstruktion, das sind Wände, die zusammengehören |
| „ansichtsplan“ | `ansichtsplan ansicht.pdf` | was das Fenster gerade zeigt, im Maßstab: dieselbe Blickrichtung, derselbe Schnitt, die sichtbaren Hölzer |

Welche Ansichten auf das Blatt kommen, sucht das Programm selbst aus, je nachdem, ob es einen Binder, eine Wand, eine Decke oder ein Haus vor sich hat. `views` bestimmt es. `paper` ist das Papier (`a4` bis `a0`). Mit `orientation=hoch` oder `orientation=quer` wird festgelegt, wie es liegt. Ohne Angabe liegt es quer, und hoch nur, wenn der Plan dadurch einen größeren Maßstab bekommt. `hidden=ja` zeichnet auch verdeckte Kanten, `bores=ja` vermaßt die Bohrungen, `name` steht im Schriftfeld und gilt nur für `übersicht`. Bei `pläne` heißt jeder Plan wie seine Gruppe. Ist ein Teil eines [Fensters](fenster.md) gewählt, zeigt `übersicht` den Einbau dieses Fensters: von innen und in zwei Schnitten. Mit `storey=EG` zeichnet `pläne` nur, was in diesem Geschoss ist. Ist etwas gewählt, zeichnet `pläne` nur dessen Pläne: Mit einer gewählten Wand und `assembly` sind es die Elemente dieser Wand. Werden es mehr als 20 Pläne, fragt das Programm nach einem Klick auf den Knopf erst, ob es sie zeichnen soll. Eine getippte Zeile zeichnet sofort, und die Antwort beginnt mit der Anzahl.

Im Schriftfeld steht das Gesamtgewicht. Zeigt der Plan nicht alles, zum Beispiel nur das Ständerwerk ohne Platten und Latten, heißt das Feld „Gewicht gezeichnet / gesamt“ und nennt beides. Fenster vom Tischler zählen im Gesamtgewicht nicht mit. Auf der Übersicht eines Hauses stehen Nummern an den Hölzern nur, wo Platz ist; alle Nummern stehen auf den Plänen der Wände.

**Schnitte.** Was geschnitten ist, hat auf dem Plan ein Muster je Material: Holz, Platte, Dämmung, Beton und Stahl lassen sich auch ohne Farbe unterscheiden. Welches Muster was bedeutet, steht in der Tabelle im Abschnitt „Schnittansicht“ von [baugruppen-ansichten.md](baugruppen-ansichten.md).

**Die Ansicht aufs Blatt.** Das Modell drehen, wie es gezeigt werden soll, ausblenden, was stört, und wenn nötig eine Schnittebene hinein oder einen [Schnittkasten](baugruppen-ansichten.md) darum legen. `ansichtsplan` zeichnet das auf ein Blatt. Mit einem Schnittkasten sind die Hölzer an seinen Seiten abgeschnitten, und die Stückliste nennt nur, was darin liegt, mit den Maßen der ganzen Hölzer. Die Maßketten gehen von Seite zu Seite des Kastens: Schneidet er ein Holz ab, endet das Maß am Schnitt. Die Auswahl zählt dabei nicht. Auf dem Blatt ist die Ansicht immer parallel, und auch das ist darauf, was über den Rand des Fensters hinausgeht. Bei geradem Blick auf eine Seite eines Holzes bekommt das Blatt Maße und Positionsnummern. In einer schrägen Ansicht fehlen beide, weil Längen darin verkürzt sind.

**Elemente.** Mit `assembly` zeichnet „pläne“ für jede Zeile der [Elementliste](kran.md) ein Blatt, auch für Wände und Decken, die nicht geteilt sind, und danach eines für jede andere Baugruppe, die in keiner weiteren steckt. Elemente, die abgebrochen werden, bekommen keines. Die Nummer im Schriftfeld ist die der Elementliste. Zeigt ein Plan mehrere Elemente, stehen deren Nummern im Schriftfeld und darunter, welche Nummer welches Element ist. Vor der Nummer eines Plans ohne Element steht ein Buchstabe: B für Baugruppe, G für Gruppe, K für Konstruktion, S für Geschoss. Zeigt ein Plan genau ein Element, ist das Maß im Schriftfeld das des Elements selbst, auch wenn das Haus schräg steht: Länge der Wand × Dicke × Höhe, bei Decken quer zu den Balken × längs × Dicke, beim Dach entlang der Traufe × die Schräge hinauf × Dicke. Auf allen anderen Plänen, zum Beispiel von mehreren Elementen oder einem ganzen Haus, sind es die Außenmaße in den Achsen der Zeichnung.

**Einzelne Hölzer neben Wänden.** Was von Hand neben Wände oder ein Dach des Programms gestellt wird, hat auf der Übersicht seine Maße: Achsen der Pfosten, Höhen und ab drei Stück den Abstand gleicher Sparren oder Balken. Würde der Plan damit einen kleineren Maßstab brauchen, fehlen diese Maße in der betroffenen Ansicht, und das Blatt nennt die Hölzer ohne Maß; ein größeres Blatt hilft. Stehen sie schräg zum Haus, steht auf dem Blatt, dass Abstände dort verkürzt sind; dann nur diese Hölzer wählen und mit `übersicht` für sich zeichnen. Vier und mehr Bretter, die dicht nebeneinander auf andere Hölzer gelegt sind, zählen wie eine Schalung und fehlen auf dem Plan der Hölzer. Das Programm nennt ihre Zahl, und `layers=all` zeichnet sie mit.

**Bohrungen vermaßen.** Werden die Hölzer gebohrt, wenn sie schon zusammen liegen, `übersicht binder.pdf bores=ja`<!-- frato: run --> nehmen. Jede runde Bohrung, die eine Ansicht gerade von vorn zeigt, bekommt ein Kreuz und steht mit ihrer Mitte in den Maßketten. Dazu steht je Durchmesser die Anzahl, etwa „4× Ø14“, oder „4× Ø50/14“ mit einer Senkung für die Scheibe. Verdeckte Bohrungen zählen nicht mit: Dann von der anderen Seite schauen oder einen Schnitt nehmen. Die Isometrie und die Übersicht eines Hauses mit Wänden bemaßen keine Bohrungen; dort hilft eine einzelne Ansicht wie `views=front`. Blickt keine Ansicht gerade in eine Bohrung hinein, sagt das Programm es. Wie tief eine Bohrung ist, steht auf dem Einzelteilblatt.

**Anschlagpunkte bleiben frei.** Kein Maß und kein Text steht auf dem Ring eines Anschlagpunkts. Ist daneben kein Platz, führt eine dünne Linie zur Last.

**Die Stückliste** hat eine Spalte „Bemerkung“, sobald ein Holz auf dem Plan eine hat, zum Beispiel „Sichtholz“. Passt sie nicht ganz neben das Schriftfeld, wie auf A4 hoch, folgt sie vollständig auf einem eigenen Blatt.

## Pläne, die in der Zeichnung bleiben

`übersicht` schreibt eine Datei, und damit ist der Plan fertig. Soll eine Maßkette woanders stehen, eine Nummer weg oder der Maßstab fest sein, den Plan in der Zeichnung anlegen. Dort bleibt er unter seinem Namen und folgt den Hölzern: Wird ein Pfosten verschoben, stimmen die Maße wieder. Änderungen von Hand bleiben wie gewollt. Beispiel mit dem Binder:

```
planzeichnen #1-4 name=Binder papier=a2
planinhalt find=chain
implanschieben front/chain/below oben=-10
implanausblenden front/overall/width
planeinstellen maßstab=25
plandrucken binder-plan.pdf
```

Das legt von den Hölzern 1 bis 4, dem ersten Binder, einen Plan an und zeigt, welche Maße in den Maßketten stehen. Dann rückt die untere Maßkette der Vorderansicht 10 mm nach unten, das Maß über die ganze Breite verschwindet, der Plan bekommt den Maßstab 1:25 und wird gedruckt. Verschoben wird immer in Millimetern auf dem Papier.

**Schlüssel.** Alles auf dem Plan hat einen Schlüssel. Vorn steht die Ansicht, dahinter, was es ist: `front/chain/below` ist die untere Maßkette der Ansicht `front`, `front/name` ihre Überschrift. `planinhalt` nennt die Schlüssel, mit `find` nur einige. Mehrere werden durch Leerzeichen getrennt. `front` allein verschiebt die ganze Ansicht samt ihren Maßen.

<!-- frato: table 1 -->
| Befehl | Wirkung |
|---|---|
| `planeinstellen ansicht=section maßstab=10` | gibt nur dieser Ansicht einen eigenen Maßstab |
| `plankopie name=Werkstatt` | legt einen zweiten Plan an, mit allen Änderungen von Hand |
| `implanzeigen front/overall/width plan=2` | zeigt wieder, was ausgeblendet war; ohne Schlüssel alles |
| `implanzurück plan=2 alles=ja` | nimmt alle Änderungen von Hand auf diesem Plan zurück; mit Schlüsseln statt `alles=ja` nur diese |
| `plananordnen plan=2` | ordnet die Ansichten neu an, im größten Maßstab, der Platz hat, oder in dem, der mit `planeinstellen` gewählt ist |
| `planeinstellen plan=2 maßstab=0` | überlässt den Maßstab wieder dem Programm |
| `planliste` | nennt alle Pläne mit Nummer, Papier, Maßstab und Änderungen |
| `plandrucken alle.pdf alle=ja` | druckt alle Pläne der Zeichnung in ein PDF |
| `planverwerfen 2` | nimmt den Plan wieder aus der Zeichnung; die Hölzer bleiben |

Hat die Zeichnung nur einen Plan, ist immer er gemeint. Bei mehreren nennt `plan` die Nummer aus der Planliste. Alles lässt sich mit `zurück` rückgängig machen und wird mit der Zeichnung gespeichert.

**Bolzen, Schrauben und Stahlteile.** Ein Plan in der Zeichnung zeigt Verbindungsmittel als Zeichen, auch wenn sie im Holz stecken. Ein Bolzen ist von vorn ein Kreis mit Kreuz und von der Seite eine Achse mit einem Strich für den Kopf und zweien für die Mutter. Eine Schraube ist von vorn nur ein Kreuz und hat von der Seite eine Pfeilspitze. Ein Stabdübel ist ein ausgefüllter Kreis, eine leere Bohrung ein offener. Balkenschuhe, Winkel und Bleche behalten ihre Form, und Schlitzbleche sind im Holz gestrichelt. Daneben steht, was es ist: `6× M12×240`. Liegt vor einigen ein anderes Holz, steht es dabei: `5× M12×240, 2 verdeckt`. Gleiche in einer Reihe auf einem Holz haben zusammen eine Beschriftung. Ein Schnitt zählt nur, was er zeigt. Maßketten und Gesamtmaß gelten für das Holz: Köpfe, Muttern und Bleche, die überstehen, zählen nicht mit.

Rechts bei den Eigenschaften des Plans stehen unter „Verbindungsmittel“ die Darstellung (Zeichen, wahre Form, aus) und die Abstände (keine, Gruppen, jedes). Ist auf dem Plan ein Bolzen oder seine Beschriftung gewählt, gilt die Darstellung für alle Verbindungsmittel seiner Verbindung, also auch für die anderen Bolzen und Bleche darin; die Antwort nennt sie. Wird bei offenem Plan nur „verbindungsmittel“ oder „bolzen“ getippt, fragt das Programm zuerst nach der Darstellung, bei „abstand“ nach den Abständen. Auch „verbindungsmittel aus“ oder „abstand gruppen“ geht in einer Zeile. Mit Punkten dahinter setzt „bolzen“ wie immer einen Bolzen, und „abstand“ bemaßt den Plan. Mit allen Werten geht es so:

```
planeinstellen verbindungsmittel=echt
planeinstellen view=section verbindungsmittel=aus
planeinstellen verbindungsmittel=zeichen abstände=gruppen
```

`echt` zeichnet Kopf und Mutter, wie sie sind, `zeichen` das Zeichen, `aus` nichts. Mit `view` gilt das nur für diese Ansicht, mit `things=front/fastener/j3` nur für die ganze Verbindung 3 in der Vorderansicht. Welche es gibt, zeigt `planinhalt find=fastener`<!-- frato: run -->. Mit `abstände=gruppen` stehen das erste und das letzte Verbindungsmittel jeder Verbindung in einer Maßkette bis zu den Enden des Holzes, mit `jedes` jedes einzelne. Gemessen wird dort, wo angerissen wird: an der Stelle, an der die Achse in das Holz geht, auch bei schrägen Schrauben. Die Kette beginnt an einem Ende, an das sich der Maßstab anlegen lässt, bei einem Zapfen also an der Schulter. Bei Blick längs auf die Verbindungsmittel stehen auch die Abstände zu beiden Rändern da. Fehlt ein Abstand, weil etwas davor liegt oder das Holz schräg zur Ansicht steht, sagt der Plan es. Ob die Abstände reichen, prüft das Programm nicht. Die Beschriftung lässt sich wie jeder andere Text verschieben und auch so ausblenden. Das gilt für die ganze Reihe, auch wenn dort später Schrauben dazukommen oder wegfallen. Findet etwas keinen Platz, nennt der Plan es unten beim Namen und sagt, was hilft. Bei Ansichten von Häusern steht dort nur die Summe: „Verbindungsmittel ohne Beschriftung: 133“. `übersicht` und `pläne` zeichnen Verbindungsmittel weiter in echter Form und ohne Text.

**Einen gedruckten Plan übernehmen.** Ein schon mit `übersicht`, `pläne` oder `grundriss` gedruckter Plan muss nicht noch einmal angelegt werden. `planbehalten` nimmt ihn mit denselben Ansichten in die Zeichnung:

```
übersicht dachbinder.pdf name=Dachbinder
planbehalten Dachbinder
```

**Ein Einzelteilblatt behalten.** Auch das Blatt eines einzelnen Holzes lässt sich als Plan behalten und einrichten. Das Holz wählen und rechts bei den Eigenschaften auf „Blatt als Plan behalten“ klicken. Zum Tippen das Holz nennen oder, wenn das Blatt schon gedruckt ist, seine Positionsnummer:

<!-- frato: given nummern purpose=production -->
```
planzeichnen teile=#1
einzelteil #2 sparren.pdf
planbehalten 1
```

Der Plan sieht aus wie das gedruckte Blatt. Ketten lassen sich verschieben, Maße ausblenden, eigene Maße setzen und Hinweise dazuschreiben. Ist ein langes Holz gekürzt gezeichnet, darf ein Maß über die Unterbrechung gehen: Es nennt die wahre Länge. Welche Ansichten es gibt und was das Programm von sich aus bemaßt, steht fest.

- **Das Blatt gehört zu diesem Holz**, nicht zu seiner Nummer. Es gilt auch für alle Hölzer, die genauso aussehen, und nennt ihre Zahl. Wird eines davon geändert, bleibt das Blatt bei dem Holz, für das es angelegt wurde. Stückzahl und Nummer ändern sich mit, und eine Meldung sagt, welches nicht mehr gleich ist.
- **Wird das Holz gelöscht**, geht das Blatt auf ein gleiches über, und die Antwort nennt es. Was an den Verbindungen des alten Holzes verschoben oder ausgeblendet ist, ruht dann, und der Plan sagt es. Gibt es kein gleiches mehr, wartet das Blatt, bis das Löschen zurückgenommen wird.
- **Was verschoben oder ausgeblendet ist, hängt an seiner Fläche im Holz.** Es bleibt dort, wenn die Kerve tiefer wird, wandert oder das Holz umgedreht wird. Gibt es die Fläche nicht mehr, ruht die Änderung, und der Plan sagt es.
- **Maßstab und Unterbrechungen bleiben**, auch wenn sich das Holz ändert. Kommt eine Kerve in eine Unterbrechung, wird das Stück wieder gezeichnet, und der Plan sagt es. Wird das Holz länger, als das Blatt Platz hat, sagt das eine Meldung. `plananordnen` richtet das Blatt neu ein; die eigenen Maße und Texte bleiben.
- **Eigene Maße an Kerven und Ausnehmungen.** Den Punkt auf eine sichtbare Ecke setzen. Nennt die Antwort die Bearbeitung, geht das Maß mit, wenn die Kerve verschoben oder tiefer gemacht wird. Das gilt auch für eine Ecke am schrägen Anschnitt. Der Anschnitt folgt auch einer geänderten Dachneigung. Fehlt die Ecke oder kommen nach einer Drehung zwei Ecken infrage, ruht das Maß und der Plan nennt die Bearbeitung. Ist die gewünschte Ecke sichtbar, den Punkt neu setzen. Alte Punkte und Punkte ohne eindeutige Ecke gehen nicht mit der Bearbeitung mit. Bei Bedarf neu setzen.

**Viele Einzelteilblätter auf einmal behalten.** Werden mehrere Blätter in einem Schritt behalten, liegen sie zusammen in einem Plansatz „Einzelteile“, nach Positionsnummern geordnet. Jedes heißt nach Nummer und Name des Teils, etwa „12 Sparren“, und der Name geht mit, wenn neu nummeriert wird. Ein selbst vergebener Name bleibt. Im Fenster steht neben „Drucken …“ bei den Einzelteilblättern auch „Als Plan behalten“: Es nimmt die gewählten Teile, ohne Auswahl alle. Sind die Blätter schon gedruckt, behält `planbehalten` sie alle, wenn „teile“ dazugeschrieben wird.

<!-- frato: given nummern purpose=production -->
```
einzelteil teile.pdf
planbehalten teile
plansatz plansatz=Einzelteile nach_nummer=ja
plansatz plansatz=Einzelteile abgleichen=ja
```

Ändert sich das Haus, gleicht die letzte Zeile den Satz ab. Im Fenster geht das mit einem Rechtsklick auf den Satz in der Planliste. Neue Positionsnummern bekommen ein Blatt an ihrem Platz. Blätter, deren Teil es nicht mehr gibt, gehen weg, aber nur, wenn nichts von Hand darauf gemacht ist. Die anderen bleiben, und die Antwort nennt sie. Die Ausrichtung allein schützt ein Blatt nicht, wenn das Holz weg ist. Werden Hölzer gleich, bleiben Kopien erhalten. Blätter in Hoch- und Querformat bleiben getrennt, wenn eines beim gleichen Maßstab anders liegt als vom Programm gewählt. Tragen unterschiedliche Hölzer dieselbe Nummer, zuerst neu nummerieren, auch wenn schon alle ein Blatt haben. Eine von Hand gelegte Reihenfolge bleibt. Fehlen einem Satz mit den meisten Teilen Blätter, sagt es die Planliste, und „Ergänzen“ gleicht ihn ab. Haben neue oder geänderte Teile noch keine eigene Nummer, zuerst nummerieren: Erst dann bekommen sie ein Blatt. Eine Zeichnung hält höchstens 2000 Pläne; ab 501 öffnet FratoCAD 0.7.0 sie nicht mehr. Sind es mehr Teile, ein Geschoss oder eine Gruppe wählen oder die Blätter mit `einzelteil` drucken.

**Der Maßstab bleibt.** Ein Plan in der Zeichnung wechselt weder Maßstab noch Papier von selbst, auch wenn das Bauteil wächst. Passt eine Ansicht nicht mehr aufs Blatt, wird sie trotzdem gezeichnet, und eine Meldung sagt, welche über den Rand läuft.

**Eine Wand bleibt eine Wand.** Beim Anlegen steht fest, ob der Plan eine Wand, einen Binder, eine Decke oder ein Haus zeigt. War nichts gewählt, kommt jedes später gezeichnete Holz mit auf den Plan, und die Ansichten der Wand bleiben. Erst wenn die Wand selbst weg ist, richtet er sich nach dem, was noch da ist, und sagt es. Ist aus der Wand ein Haus geworden, dafür einen neuen Plan anlegen. Ohne `name` heißt der Plan einer einzelnen Wand wie die Wand.

**Wenn ein Holz verschwindet.** Wird ein Holz gelöscht, dessen Nummer verschoben war, sagt der Plan, dass eine Änderung nichts mehr findet. Sie bleibt aufgehoben und gilt wieder, wenn das Löschen zurückgenommen wird. Wird sie nicht mehr gebraucht, verwirft `implanzurück` mit `verlorene=ja` genau solche Änderungen und lässt die anderen stehen. Ein neu gezeichnetes Holz ist für den Plan ein anderes.

**Pläne für den Bauantrag** bleiben zusammen in der Zeichnung, als Plansatz. Wie das geht, steht bei [Pläne für den Bauantrag](#pläne-für-den-bauantrag). Ein Plansatz lässt sich auch von Hand zusammenstellen: `plansatz` fasst Pläne zusammen, die dann der Reihe nach nummeriert und mit einem Befehl gedruckt werden. Auch das Blatt eines einzelnen Teils kann dabei sein: Es behält im Schriftfeld die Nummer des Teils und zählt bei „2 / 4“ der anderen Blätter mit.

**Noch nicht möglich:** Ladepläne lassen sich nicht in der Zeichnung behalten.

## Befestigung der Beplankung

Gerade auf die Seite schauen, von der aus geklammert wird. In den Planeigenschaften neben **Verbindungsmittel** **Beplankung** auf **Reihen** stellen. Die Platten mit auf den Plan nehmen, nicht nur das Ständerwerk. Zum Beispiel:

<!-- frato: new -->
```
wand 0;0;0 1250;0;0 höhe=2500 side=left schichten="platte 15 OSB; ständer 160"
ständerwerk 1 rähme=1
beplankung Wand 1 art=Klammern größe=1,8x65
planzeichnen views=front layers=all beplankung=reihen
planeinstellen scale=20
planinhalt suchen=fixing
```

Vier dünne Strichpunktlinien am Rand und eine auf dem mittleren Ständer zeigen die Reihen. Ein Kreuz steht für eine einzelne Stelle. Größere Lücken bedeuten Arbeit auf der Baustelle. Im Text steht zuerst der Abstand am Rand, dann der im Feld. Das sind Vorgaben, kein Nachweis. Je Schicht eines Elements steht jede Vorgabe einmal. Nennt der Text die Baustelle, zeigt der Punkt auf eine Baustellenreihe. Wird die letzte Reihe ausgeblendet, verschwindet auch der Text. Der lässt sich wie eine Positionsnummer verschieben oder ausblenden. Eine Reihe lässt sich ausblenden, aber nicht verschieben. Von hinten und hinter anderen Teilen sind die Reihen nicht zu sehen.

Wieder ausschalten: `planeinstellen beplankung=ohne`<!-- frato: run -->. Ohne Angabe beginnt ein neuer Plan ohne Reihen. Nur mit Reihen braucht er dafür Dateiversion 8.

## Ansichten auf den Plan holen

Ein Plan ist nicht auf die Ansichten festgelegt, mit denen er angelegt wurde. Es ist möglich, weitere dazuzuholen, einen Schnitt zu legen, eine Stelle größer zu zeigen oder von einer Ansicht nur ein Stück zu behalten. Im Fenster geht das mit den Knöpfen über dem Blatt, siehe unten. Zum Tippen, am Beispiel einer Wand:

<!-- frato: new -->
```
wand 0;0 6000;0
fensteröffnung 1 1500 1200 1200
planzeichnen name=Wand paper=a2 views=front
planansicht top
planansicht section at=900;0;1000 of=front name=Querschnitt
planansicht detail of=front from=500;0;-50 to=900;0;250 scale=5
planansichteinstellen Querschnitt scale=10
plananordnen paper=a1
```

Der Plan beginnt mit der Wand von vorn. Dazu kommen die Wand von oben, ein Querschnitt an der Stelle 900 und ein Detail vom Fuß im Maßstab 1:5. Dann bekommt der Querschnitt den Maßstab 1:10, und alles wird auf einem A1-Blatt neu angeordnet.

**Der Platz.** Eine neue Ansicht kommt auf die erste freie Stelle, nie auf eine andere. Ist nichts mehr frei, liegt sie rechts neben dem Blatt und wird nicht gedruckt; die Meldung nennt das nächste größere Papier. `plananordnen` legt alles neu, mit `paper` auch auf ein größeres Blatt. Verschobene Maße und Nummern bleiben verschoben, und was in Flucht stand, bleibt in Flucht.

**In Flucht.** Die Draufsicht steht unter der Vorderansicht, und jeder Ständer steht in beiden genau übereinander. Das bleibt so, auch wenn die Wand länger wird. Wird eine der beiden nach rechts verschoben, geht die andere mit. `implanschieben front right=20 in_line=nein`<!-- frato: run --> schiebt nur diese eine und löst sie, `planansichteinstellen front in_line=ja`<!-- frato: run --> bringt sie wieder in die Flucht.

**Schnitte und Details** bekommen Buchstaben aus einer gemeinsamen Reihe, und jeder behält seinen. Wird Schnitt A weggenommen, bleibt Schnitt B der Schnitt B. In der Ansicht, aus der ein Detail stammt, steht ein Ring mit seinem Buchstaben. Beide hängen an einem Holz: Wird der Ständer verschoben, zeigt das Detail weiter seinen Fuß. Wird die ganze Wand verschoben oder gedreht, geht der Schnitt mit und bleibt quer zu ihr.

**Wenn die Wand schräg steht.** Eine Ansicht von vorn bleibt eine Ansicht von vorn, auch wenn die Wand danach gedreht wird. Die Längen sind dann kürzer gezeichnet, als sie sind. Das steht auf dem Blatt und in der Zeile darüber. Mit `planansicht front`<!-- frato: run --> kommt die Wand gerade gesehen dazu. Meldungen sagen auch, wenn eine Ansicht oder ein Detail das Holz jetzt aus einer anderen Richtung zeigt oder keine Ansicht mehr die Linie eines Schnitts zeigen kann.

**Wenn nichts mehr zu sehen ist.** Sind alle Teile einer Ansicht gelöscht, verschwindet sie vom Blatt, und eine Meldung nennt sie. Der Plan bleibt. Wird das Löschen rückgängig gemacht, kommt auch die Ansicht wieder. `parts=all` holt keine gelöschten Teile zurück.

<!-- frato: table 1 -->
| Befehl | Wirkung |
|---|---|
| `planansichteinstellen front from=1000;0;-200 to=3000;0;3000` | zeigt von der Ansicht nur dieses Stück; die Maßkette hat dann nur, was darin liegt. Ihre Zahlen zählen weiter vom Ende der ganzen Ansicht, und eine Bemerkung auf dem Blatt sagt das |
| `planansichteinstellen front whole=ja` | zeigt wieder die ganze Ansicht |
| `planansichteinstellen front dimensions=overall` | lässt nur die Gesamtmaße stehen; `none` lässt alle weg, `all` zeigt sie wieder |
| `planansichteinstellen front hidden=ja numbers=nein` | zeichnet verdeckte Kanten und lässt die Nummern weg |
| `planansichteinstellen front parts=hide elements=#1` | blendet Teil #1 nur in dieser Ansicht aus |
| `planansichteinstellen front parts=all` | zeigt die in dieser Ansicht mit `hide` oder `only` ausgeblendeten Teile wieder. Ist keines ausgeblendet, lehnt das Programm die Zeile ab, weil sich nichts ändern würde |
| `planansichteinstellen front name="Ansicht Hof"` | schreibt etwas anderes über die Ansicht; mit leerem Namen den üblichen |
| `planansichtweg Querschnitt` | nimmt die Ansicht vom Plan |
| `planansicht isometric` | zeigt die Wand schräg von oben, ohne Maße |

Mit `selected=ja` zeigt eine neue Ansicht die gewählten Teile statt der Teile des Plans. So stehen zwei Wände auf einem Blatt. Schriftfeld und Stückliste gehören weiter zur ersten. `view=saved saved=Name`<!-- frato: pattern --> holt eine gemerkte Ansicht des Modells auf den Plan. Lässt eine Ansicht Teile weg, sagt es die `planliste`. Heißen zwei Ansichten gleich, statt des Namens den Schlüssel nennen; die Meldung zählt beide auf.

## Einen Plan im Fenster bearbeiten

Pläne, die in der Zeichnung bleiben, stehen als Reiter unter dem Modell. Ein Klick auf den Reiter zeigt den Plan an der Stelle des Modells, weiß wie auf dem Papier. Der Reiter „Modell“ führt zurück. Das `+` hinter den Plänen legt einen neuen an. Ein Rechtsklick auf den Reiter benennt den Plan um, kopiert, druckt oder löscht ihn. Dieselben Pläne stehen in den Listen (F4), Reiter „Ansichten“, oben „Pläne“. Die Blätter eines Plansatzes bekommen erst einen Reiter, wenn sie dort geöffnet werden.

Zum Tippen: `planöffnen`<!-- frato: window --> zeigt den nächsten Plan, mit einem Namen dahinter genau diesen, und `modell`<!-- frato: window --> führt zurück.

**Zoomen und schieben.** Das Rad zoomt an der Maus. Die mittlere oder die rechte Taste schiebt das Blatt. Die Taste für „alles zeigen“ zeigt wieder das ganze Blatt.

**Wählen.** Was unter der Maus liegt, bekommt einen Rahmen. Ein Klick wählt das Innerste, zum Beispiel eine Maßzahl. Ein zweiter Klick an derselben Stelle wählt die Maßkette, zu der sie gehört, ein dritter die ganze Ansicht. Mit Strg wird mehreres gewählt. Ein Rahmen von links nach rechts nimmt, was ganz darin liegt; von rechts nach links nimmt er auch, was er nur berührt. Esc lässt alles los.

**Verschieben.** Am Gewählten ziehen. Eine Ansicht muss nicht vorher gewählt sein: einfach an ihren Hölzern ziehen. Ein Rahmen wird neben den Hölzern aufgezogen, oder mit Strg überall. Eine Maßkette nimmt ihre Zahlen mit. Eine waagerechte Kette geht nur nach oben und unten, eine senkrechte nur nach rechts und links; Zahlen, Texte und ganze Ansichten gehen überallhin. Kommt etwas auf eine Linie mit seinesgleichen, rastet es ein, und eine dünne Linie zeigt woran. Mit Umschalt bleibt der Weg waagerecht oder senkrecht, mit Alt rastet nichts ein. Die Pfeiltasten schieben um 1 mm auf dem Papier, mit Umschalt um 10 mm. Wird eine gedrückt gehalten, ist das ein einziger Schritt. Holzkanten lassen sich nicht verschieben: Sie zeigen das Modell.

**Ausblenden.** Entf blendet aus, was gewählt ist. Selbst gesetzte Maße nimmt es vom Plan. Das Holz im Modell bleibt. Ist nichts gewählt, zählen die Eigenschaften rechts auf, was auf diesem Plan ausgeblendet ist. Von dort lässt es sich zurückholen, einzeln oder mit „Alles wieder zeigen“. Ist eine ganze Ansicht ausgeblendet, steht nur sie in der Liste. Ist etwas Verschobenes gewählt, auch eine Ansicht, lässt es sich dort an seinen eigenen Platz zurückschicken.

**Ansichten.** Rechts über dem Blatt stehen die Werkzeuge. Ist das Fenster schmal, stehen sie alle unter „+ Ansicht“.

- „+ Ansicht“ holt die Teile von einer anderen Seite auf den Plan. Die neue Ansicht ist gleich gewählt und lässt sich beliebig ziehen. Die gemerkten Ansichten stehen auch dort. Sind im Modell Teile gewählt, kann die neue Ansicht nur diese zeigen.
- „Schnitt“: In einer Ansicht eine Linie ziehen, dann auf die Seite klicken, die der Schnitt zeigen soll. Die Linie darf über dem Holz anfangen und darunter aufhören.
- „Detail“: Ein Rechteck um die Stelle ziehen. Sie erscheint größer daneben, wo auf dem Blatt Platz ist; selbst aufs Blatt Gesetztes wird nicht verdeckt. Ist er knapp, nimmt das Programm einen kleineren Maßstab; reicht auch das nicht, nennt es das Papier, auf dem Platz ist. In einem Grundriss für den Bauantrag zeigt ein Detail in 1:20 und größer die Hölzer und Schichten der Wände. Es behält sie, wenn der Plansatz auf geschlossene Wände umgestellt wird, ein kleineres geht mit. Unter „+ Ansicht“ gibt es auch ein rundes.
- „Ausschnitt“: Ein Rechteck um das ziehen, was von der Ansicht bleiben soll. Ist eine Ansicht gewählt, lässt sich auch an den acht Griffen ihres Rahmens ziehen. Ziehen in der Mitte verschiebt die Ansicht immer.
- „Neu anordnen“ verteilt alle Ansichten neu auf dem Blatt. Was in Flucht stand, bleibt in Flucht.
- „Bemaßen“ setzt in alle Ansichten und Schnitte [Höhen und Breiten](#eine-ansicht-auf-einmal-bemaßen). Im Grundriss bemaßt es schräg stehende Wände. Mit einem Rechtsklick auf eine Ansicht gilt es nur für diese.

Eine Ansicht, die mit einer anderen in Flucht steht, hält beim Ziehen die Flucht. Bei kräftigerem Ziehen reißt sie sich los. Name, Maßstab, Maße, Nummern und verdeckte Kanten der gewählten Ansicht werden in den Eigenschaften rechts eingestellt. Dort lässt sie sich auch vom Plan nehmen. Ist ein Holz gewählt, lässt es sich dort in dieser Ansicht weglassen.

**Zum Holz.** Ein Doppelklick auf ein Teil zeigt es im Modell. Auf einer Maßzahl oder einer Kette ist er nichts anderes als zwei Klicks. Wird dort etwas geändert, zeichnet das Programm den Plan neu, und Verschobenes oder Ausgeblendetes bleibt es. Solange es zeichnet, ist der alte Stand zu sehen und unten rechts „wird neu gezeichnet …“.

Strg+Z nimmt auch auf dem Plan den letzten Schritt zurück. Tasten, die am Modell arbeiten, tun hier nichts; unten steht dann warum. Wie Entf wirkt auch `löschen`<!-- frato: window --> auf die Auswahl auf dem Blatt: Eigene Ergänzungen verschwinden, gezeichnete Ansichten und Maße werden ausgeblendet. Ist nichts gewählt, kommt die Aufforderung zum Anklicken. Für Änderungen an den im Modell gewählten Hölzern zuerst ins Modell gehen oder die Hölzer mit # nennen. „Alle“ und „Auswahl“ reichen auf dem Plan nicht. Ist auf dem Plan etwas gewählt, nennen `schieben`<!-- frato: window --> und `ausblenden`<!-- frato: window --> das passende Wort für den Plan, zum Beispiel `implanschieben`<!-- frato: window -->. Ein neuer Plan nimmt die Teile, die im Modell gewählt sind, und sagt, wie viele das waren. Sagt das Programm etwas zum Plan, steht es in einer Zeile über dem Blatt; ein Klick darauf zeigt alles.

## Eigene Maße auf dem Plan

Das Programm bemaßt einen Plan von selbst. Ein fehlendes Maß lässt sich dazusetzen. Jeder Punkt hängt dabei an seinem Holz, an einer Bohrung oder dort, wo sich zwei Kanten kreuzen: Wird später ein Ständer oder die Bohrung gerückt, stimmt die Zahl wieder.

### Eine Ansicht auf einmal bemaßen

„Bemaßen“ über dem Plan setzt links die Höhen vom Gelände bis zum First und unten die Breiten mit den Öffnungen. Im Schnitt messen die Breiten die Wände, an einem Carport die Achsen der Pfosten. Getippt heißt es `ansichtbemaßen`, mit `view=front` nur für diese Ansicht und mit `what=heights` nur für die Höhen. Die Maße sind wie von Hand gesetzte: Sie lassen sich ziehen, ändern und löschen. Rückt ein Fenster, gehen sie mit. Kommt ein Fenster dazu, noch einmal auf „Bemaßen“ klicken: Es ergänzt nur, was fehlt. Ist eine Stelle aus einer Maßkette genommen, lässt es diese Kette in Ruhe und sagt es. Ist auf dem Blatt kein Platz, nennt die Antwort ein Papier oder einen Maßstab mit mehr Platz. Fenster in Dach und Gauben werden gezählt, aber nicht bemaßt.

### Einzelne Maße setzen

**Mit der Maus.** Den Plan öffnen. Ist nichts gewählt, stehen rechts in den Eigenschaften die Knöpfe „Maß“, „Winkel“, „Durchmesser“ und „Höhenkote“.

1. Auf „Maß“ klicken und dann nacheinander die Stellen anklicken, die gemessen werden sollen. Die Maus rastet an Ecken, Mitten und Kreuzungen ein und in der Mitte von Bohrungen, dort mit einem Kreis und einem Kreuz als Zeichen. Neben dem Zeiger steht, was sie gefangen hat: „Öffnung“ oder der Name des Holzes. An einem Fenster im Grundriss geht die Öffnung vor dem Rahmen; für den Rahmen heranzoomen und genau auf ihn gehen. Mit Alt rastet nichts ein.
2. Enter drücken.
3. Dorthin klicken, wo die Maßlinie liegen soll. Bis dahin sind Linie und Zahlen als Vorschau zu sehen.

Liegt die Linie über oder unter den Punkten, misst das Programm waagerecht, daneben senkrecht. Bei „Durchmesser“ und „Höhenkote“ reichen zwei Klicks: die Stelle und der Platz der Zahl. Bei „Winkel“ sagt die Zeile unten, was der nächste Punkt ist und was Enter gerade ergibt.

Alle Punkte eines Maßes liegen in einer Ansicht; nur die Maßlinie darf überall liegen. Eine hohle Raute heißt: Hier ist kein Holz. Der Punkt bleibt dann stehen, wenn sich das Modell ändert. Esc nimmt erst die Punkte zurück, noch einmal Esc beendet. Beim Wechsel des Plans oder beim Zurücknehmen beginnen die Punkte neu.

Enter setzt danach das nächste Maß.

Tippen geht auch: Solange ein Plan offen ist, meinen „maß“, „kette“, „winkel“ und „höhe“ den Plan und nicht das Modell.

**Ändern.** Das Maß oder eine seiner Zahlen anklicken. An seinen Punkten stehen weiße Quadrate. Eines auf eine andere Ecke ziehen, und das Maß misst von dort. Die Maßlinie wird wie jede andere gezogen. Rechts stehen die Werte: Text vor und hinter der Zahl, Rundung, Einheit und ob eine Kette Einzelmaße oder die laufende Summe zeigt. Entf nimmt das Maß vom Plan. Ist nur eine seiner Zahlen gewählt, blendet Entf diese Zahl aus.

**Eine Maßkette des Programms ändern.** Die Kette anklicken, dann rechts „Stellen herausnehmen …“ (oder `stelle` tippen) und auf dem Plan jede Stelle, die wegfallen soll. Am sichersten geht das mit einem Klick auf die weißen Quadrate auf der Kette. Aus zwei Maßen wird eines. „Stellen dazunehmen …“ oder getippt `implankette` geht genauso und kann beides: Ein Klick auf ein weißes Quadrat nimmt die Stelle heraus. Herausgenommenes ist dabei mit einem Kreis markiert und kommt an genau dieselbe Stelle zurück. Esc beendet. Das gilt auch noch, wenn die Wand länger wird.

**Zum Tippen.** Vier Ständer auf einer Schwelle, mit einer Strebe und einer Bohrung:

<!-- frato: new -->
```
balken 0;0;60 z2500 60x160 name=Ständer
kopieren #1 @625;0;0 3
balken 0;0;0 x1935 160x60 name=Schwelle
balken 60;0;1200 625;0;2500 60x60 name=Strebe
bohren #1 30;0;1000 y 14
planzeichnen #1-6 name=Wand views=front paper=a2 bores=ja
implanbemaßen 0;0;60 625;0;60 1250;0;60 1875;0;60 through=900;0;-400 show=both
implanwinkel 60;0;1200 625;0;2500 through=600;0;1400 against=level
implandurchmesser 30;0;1000 through=-300;0;1200 before=Bolzen
implanhöhe 0;0;2560 through=-500;0;2560 before=OK
implanwerte own/1 round=5
implankette own/1 drop=1250;0;60
planinhalt find=own/1
implanentfernen own/2 own/3
```

Die Punkte sind die des Modells. Das erste Maß zeigt dreimal 625 und darüber die Summe von links: 0, 625, 1250, 1875. Dann kommen der Winkel der Strebe gegen die Waagerechte, der Durchmesser der Bohrung und die Höhe über Null. Danach wird das Maß auf 5 mm gerundet und die dritte Stelle herausgenommen. Zuletzt gehen Winkel und Durchmesser wieder vom Plan. `own/1` ist der Schlüssel des ersten eigenen Maßes. Zeigt der Plan mehrere Ansichten, nennt `view`, in welche das Maß gehört.

| Befehl | Werte |
|---|---|
| `implanbemaßen` | `along`: `level` (waagerecht), `upright` (senkrecht), `straight` (vom ersten zum letzten Punkt) oder `square` (rechtwinklig zur Kante durch die ersten beiden Punkte). `show`: `each` (Einzelmaße), `running` (laufende Summe) oder `both`. `kind=overall` misst nur von Ende zu Ende |
| `implanwinkel` | zwei Punkte: eine Kante gegen die Waagerechte (`against=level`) oder das Lot (`against=plumb`); drei: der Scheitel in der Mitte; vier: zwei Kanten |
| `implandurchmesser` | `kind=radius` schreibt den Radius |
| `implankette` | `add` nimmt Stellen dazu, `drop` nimmt sie heraus, auch bei einer Kette des Programms: `front/chain/below` |
| `implanwerte` | alle Werte von oben; `point=2 to=625;0;0` versetzt den zweiten Punkt |

**Die Zahl kommt immer aus dem Modell.** Überschreiben lässt sie sich nicht. Davor oder dahinter lässt sich ein Text setzen, zum Beispiel „ca.“ oder „OK“.

**Runden.** Rundung und Einheit gelten für ein Maß oder für den ganzen Plan. Für den Plan stehen sie rechts, wenn nichts gewählt ist, oder `planeinstellen round=1`<!-- frato: run --> wird getippt. Hat ein Maß eine andere Einheit als der Plan, steht sie hinter der Zahl: „300 cm“. Jedes Maß wird für sich gerundet. Deshalb kann die Summe einer Kette um ein paar Millimeter vom Gesamtmaß abweichen: 623 und 624 werden auf 5 mm gerundet zu 625 und 625, zusammen 1250. Das Gesamtmaß 1247 wird zu 1245. Beide Zahlen stimmen für sich, und das Programm biegt keine zurecht.

**Was mitgeht.** Eine Ecke oder ein Ende am Holz geht beim Strecken und Schneiden mit. Andere Punkte am Holz gehen beim Schieben und Drehen mit, bleiben aber bei einem neuen Schnitt stehen. Wird nur der Querschnitt geändert, folgt der Punkt der näheren Seite und ein Punkt in der Mitte bleibt in der Mitte. Nimmt eine Verbindung die gemessene Seite dort weg, bleibt der Punkt stehen. Auf einer Rasterlinie geht eine echte Ecke oder ein Ende am Holz oder Stahl vor. Sonst bleibt der Punkt auf der Stelle, auch wenn das Raster verschoben wird.

**Wenn ein Holz verschwindet.** Ein Maßpunkt am Holz bleibt dann an seiner Stelle. Die Antwort nennt den Plan und das Maß. Kann sie die Zahlen ermitteln, ohne das Blatt neu zu zeichnen, nennt sie auch die Zahlen vorher und nachher. Verliert ein Punkt seinen Halt und die Zahl bleibt gleich, steht sie nur einmal da. Ändert sich die Zahl später, weil ein anderer Punkt mitgeht, sagt die Antwort das auch. Nur wenn alle Teile gelöscht werden, an denen die Punkte hängen, und kein Punkt frei steht, fällt das Maß weg. Es ruht, wenn die Bohrung oder Kante fehlt, an der es hängt, oder in dieser Ansicht verdeckt ist. Liegt nur der eigene Bolzen davor, bleibt das Maß, und bloß der Durchmesser der Bohrung verschwindet. Auf eine andere Bohrung springt es nie. All das sagt der Plan. Wird das Löschen zurückgenommen, ist alles wieder da.

**In Ansichten und Schnitten** hängt ein Punkt an Brüstung oder Sturz einer Öffnung, an Fuß oder Oberkante einer Wand und an den Flächen von Decke und Dach, auch an einer einzelnen Schicht. Wird ein Fenster von der Brüstung bis zum Sturz gemessen, bleibt das Maß am Fenster, wenn es rückt oder höher sitzt. Ein Maß von Fußboden zu Fußboden wächst mit, wenn der Boden dicker wird. Rückt der Rand einer Decke etwas zurück, bleibt die Höhe bis zu einem Meter über den Rand hinaus erhalten. Ist die Decke nicht mehr zu sehen, liegt sie weiter weg oder liegt dort jetzt eine andere, ruht der Punkt. Der Plan nennt die fehlende Decke. An einer Schräge, etwa am Dach oder an der Oberkante einer Giebelwand, zählt im Schnitt die Höhe dort, wo der Schnitt sie trifft. Trifft er sie nicht mehr, ruht das Maß, und der Plan sagt es. Die Antwort sagt, woran jeder Punkt hängt: „1 Fuß der Wand 1; 2 Brüstung der Öffnung 1 in der Wand 1“. Wird das Fenster gelöscht, nennt der Plan, was fehlt. Wird das Haus gespiegelt, werden die Wände zu einzelnen Hölzern, und solche Maße ruhen.

Mit einem solchen Punkt wird die Zeichnung in Dateiversion 8 gespeichert. FratoCAD 0.7.0 öffnet sie nicht: Es könnte die Nummer eines gelöschten Fensters an ein anderes vergeben.

**Höhenkoten in Bauantragsplänen** zählen ab ±0,00 des Plans, also ab dem fertigen Fußboden des Erdgeschosses. In allen anderen Plänen zählen sie ab Höhe 0 der Zeichnung. In Plänen aus 0.7.0 ändert sich die Zahl, wenn ±0,00 nicht auf Höhe 0 liegt.

**Schräg zur Ansicht.** Ein Maß zeigt, was in der Ansicht zu sehen ist. Liegt eine Wand schräg dazu, ist das kürzer als das Holz. Der Plan sagt es und nennt beide Zahlen, zum Beispiel „Maß 3682, am Holz 4000“. In den Werten des Maßes steht die Länge am Holz auch. Zum Ablängen diese nehmen.

**Noch nicht möglich:** Bogenlängen und Koordinaten.

## Zeichnen und schreiben auf dem Plan

Links neben dem Plan steht eine Leiste mit allem, was sich daraufsetzen lässt: Linie, Pfeil, Rechteck, Kreis, Bogen, Wolke, Fläche, Text, Hinweis, Höhenkote, Nordpfeil, Maßstabsleiste, Bolzen, Bild und Symbol.

**In der Ansicht oder auf dem Blatt.** In einer Ansicht begonnen, gehört das Gezeichnete zu ihr. Es liegt dann an seiner Stelle am Bau, geht mit der Ansicht mit und wird bei einem anderen Maßstab größer oder kleiner. Strichstärken und Schrift bleiben gleich. Neben den Ansichten begonnen, gehört es zum Blatt und bleibt dort stehen. Bei anderem Papier behält es den Abstand zu seiner Ecke. Liegt etwas neben dem Papier, sagt es der Plan.

**Am Holz.** In einer Ansicht Gezeichnetes hält sich an das Holz darunter oder daneben. Wird der Ständer gerückt, geht der Bolzen darauf mit. Wird das Fenster versetzt, geht die Wolke darum mit. Form und Größe bleiben gleich. Eine Gruppe geht zusammen mit. Wird das Holz gelöscht, bleibt das Gezeichnete stehen und hält sich an das nächste. Auf einem Grundriss hält es sich an die nächste Wand, und vor einem Fenster oder einer Tür an diese Öffnung.

**Mit der Maus.** Auf „Linie“ klicken und dann die Punkte anklicken. Enter oder ein Doppelklick beendet. Ein Klick auf den ersten Punkt schließt den Umriss und beendet ihn. Rechteck, Kreis und Wolke sind nach zwei Klicks fertig, der Bogen nach drei. Sie lassen sich auch mit gedrückter Taste aufziehen. Punkte rasten an Kanten des Bauteils, an eigenen Linien und sonst auf ganzen Millimetern des Papiers ein; mit Alt rastet nichts ein. Statt zu klicken, eine Länge tippen, und die Linie geht so weit in Richtung der Maus. Esc bricht ab.

**Text.** Auf „Text“ klicken, dann an die Stelle, und schreiben. Umschalt+Enter beginnt eine neue Zeile, Enter beendet. Ein Doppelklick auf einen Text öffnet ihn wieder.

**Hinweis.** Der erste Klick sagt, worauf der Pfeil zeigt, der zweite, wo der Text steht. Der Pfeil hängt am Teil: Wird der Ständer gerückt, gehen Pfeil und Text mit. Wird er gelöscht, verschwindet der Hinweis, und der Plan sagt es. Wird das Löschen zurückgenommen, ist er wieder da.

**Felder.** In Texten und Hinweisen setzt das Programm ein, was in geschweiften Klammern steht, und hält es aktuell:

| Feld | Wert |
|---|---|
| `{name}`, `{nummer}` | Name und Nummer des Plans |
| `{maßstab}` | Maßstab der Ansicht, auf dem Blatt der des Plans |
| `{datum}`, `{projekt}` | wie im Schriftfeld |
| `{teil}`, `{abmessung}`, `{länge}`, `{material}` | nur im Hinweis: das Teil, auf das er zeigt |

Ein Teil ohne Namen zeigt seine Nummer, etwa `#5`. Kennt das Programm ein Feld nicht oder ist es leer, bleibt es stehen, wie getippt, und der Plan sagt es.

**Ändern.** Gezeichnetes ist gleich gewählt. Rechts werden Linienart, Strichstärke, Pfeile, Füllung, Schrifthöhe, Ausrichtung und Rahmen eingestellt. An einem weißen Quadrat ziehen, um einen Punkt zu versetzen. Entf nimmt es vom Plan. Gezeichnet wird schwarz, Flächen auch grau. Texte unterbrechen die Linien unter sich.

**Gruppen.** Mehreres mit Strg wählen und rechts auf „Gruppieren“ klicken. Von da an nimmt ein Klick alles zusammen. Ein zweiter Klick an derselben Stelle nimmt das eine Ding darin. „Gruppe auflösen“ trennt sie wieder.

**Kopieren.** Strg+C merkt sich, was gewählt ist, Strg+V setzt es ein, daneben oder auf einem anderen Plan an dieselbe Stelle des Baus. Hing ein Punkt an einem Teil, hängt er dort wieder daran, wenn der andere Plan es zeigt. Sonst steht er frei an derselben Stelle, und das Programm sagt es. Wird das Original gelöscht, lässt sich die Kopie nicht mehr einsetzen.

**Symbole.** Was immer wieder gebraucht wird, wählen und auf „Als Symbol merken …“ klicken. Das Symbol gilt für alle Zeichnungen. Gesetzt wird es mit „Symbol“ in der Leiste. `symbollöschen` und der Name löschen es wieder. Ein Bolzen in einem Symbol richtet sich weiter nach dem Maßstab der Ansicht: Sein Durchmesser ist der echte.

**Bolzen, die nicht im Modell sind.** „Bolzen“ in der Leiste zeichnet ein Verbindungsmittel nur auf den Plan. Der erste Klick ist der Kopf, der zweite das andere Ende. Mit Enter statt des zweiten Klicks geht der Blick auf den Kopf, und es entsteht ein offener Kreis. Rechts werden Schraube, Stabdübel, Nagel oder Loch eingestellt, dazu Durchmesser und Text. Das Zeichen ist dünner als bei echten Verbindungsmitteln und zählt in keiner Liste. Soll der Bolzen auf Stückliste und Einzelteilzeichnung, ihn im Modell setzen.

**Zum Tippen,** am Plan von oben:

```
implanhinweis 30;0;1000 through=-700;0;1500 "Ständer {abmessung}" end=dot
implanlinie 0;0;1250 1935;0;1250 like=centre arrows=both
implanform 625;0;60 1250;0;1200 form=cloud
implanfläche 60;0;60 625;0;60 625;0;400 60;0;400 fill=hatch spacing=2
implantext 400;60 "Maßstab {maßstab}" on=sheet height=3.5 frame=ja
implanzeichen 400;45 kind=scale on=sheet
implanzeichen 1250;0;300 to=1400;0;300 kind=bolt diameter=16 text=M16
implanbild detail.png 400;80 on=sheet width=40
implanwerte own/6 pen=0.5 dash=dashed
implangruppe own/9 own/10
implanreihenfolge own/8 to=back
symbolmerken "Maßstab mit Leiste" group/1
implansymbol "Maßstab mit Leiste" 400;150 on=sheet
implankopieren own/5 right=0 up=30
```

Gezeichnetes zählt mit den eigenen Maßen weiter: `own/5` ist der Hinweis, `own/6` die Linie, `own/9` und `own/10` sind Text und Leiste. `group/1` meint alles in der ersten Gruppe.

| Befehl | Werte |
|---|---|
| alle | `on`: `view` (Punkte wie im Modell) oder `sheet` (Millimeter von der linken unteren Ecke des Blatts) |
| `implanlinie` | `closed=ja` schließt den Umriss, `arrows`: `none`, `end`, `start` oder `both` |
| `implanlinie`, `implanform` | `like`: `cut`, `visible`, `edge`, `hidden`, `centre` oder `dimension`, wie das Programm selbst zeichnet; oder `pen` (0.13, 0.18, 0.25, 0.35, 0.5, 0.7) und `dash` (`full`, `dashed`, `dash_dotted`, `dotted`) |
| `implanform` | `form`: `rectangle`, `circle` (Mitte und ein Punkt darauf), `arc` (drei Punkte) oder `cloud` |
| `implanfläche` | `fill`: `hatch`, `cross`, `grey` oder `none`; `grey` von 0 (Weiß) bis 100 (Schwarz), `spacing`, `slope`, `border`. `into=own/8` spart den Umriss aus dieser Fläche aus |
| `implantext`, `implanhinweis` | `height` von 1.8 bis 20 mm, `bold`, `frame`; beim Text auch `side` (`left`, `middle`, `right`) und `upright` |
| `implanzeichen` | `kind`: `north`, `scale`, `bolt`, `screw`, `dowel`, `nail` oder `hole`. Norden kommt aus dem Projekt und braucht eine Ansicht von oben. Ein Verbindungsmittel hat `to` (das andere Ende), `diameter` und `text`, die anderen haben `size` |
| `implanbild` | PNG oder JPEG bis 5 MB und 20 Megapixel, zusammen bis 50 MB |
| `implankopieren` | `to` ist die Nummer des anderen Plans aus der `planliste` |

**Bilder** liegen in der Zeichnung; die Datei wird danach nicht mehr gebraucht. PDF und SVG zeigen sie. Im DXF steht an der Stelle jedes Bildes ein Rahmen, und das Programm sagt es.

## Grundrisse der Geschosse

Ein Grundriss ist ein waagerechter Schnitt durch ein Geschoss, 1000 über dem Fußboden. Danach werden die Wände aufgestellt und Räume, Türen und Fenster geprüft. Der Knopf „grundriss“ steht im Reiter „Auswerten“, Gruppe „Zeichnungen“. Beispiel in einer neuen Zeichnung:

<!-- frato: new -->
```
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
wand 0;2500 8000;2500 aufbau=inner
fensteröffnung 1 3000 2000 1200
tür 5 3700
fenster öffnung=1
fenster öffnung=2
decke alle
grundriss grundriss.pdf
```

Jedes Geschoss bekommt ein Blatt. Haben die Geschosse keine Namen, gilt jede Höhe, auf der Wände stehen, als eines. Haben nur manche Teile ein Geschoss, nennt eine Meldung, was deshalb auf keinem Grundriss ist, zum Beispiel eine Wand oder das Dach. Stehen über einem Geschoss mit Namen nur Wände ohne, etwa die Giebel, bekommt auch diese Höhe ein Blatt. Das Blatt zeigt:

- die Wände im Schnitt mit ihren Schichten. Geschnittenes Holz ist schwarz, so ist jeder Ständer zu sehen;
- Wände, die niedriger sind als der Schnitt, etwa ein Kniestock, von oben gesehen und ohne Füllung;
- Türen, die offen stehen, mit dem Bogen ihres Aufschlags. Er steht nur im Plan, wenn eine Tür in der Öffnung ist (`fenster öffnung=2`<!-- frato: pattern -->);
- an jeder Öffnung Breite / Höhe zwischen den Hölzern, zum Beispiel `2000 / 1200`<!-- frato: pattern -->, und bei Fenstern die Brüstungshöhe, `BRH 900`<!-- frato: pattern -->;
- Treppen mit Lauflinie, Zahl der Steigungen, Steigung und Auftritt. Zwei schräge Striche zeigen, wo der Schnitt sie trifft, die Stufen darüber sind gestrichelt;
- Öffnungen in der Decke, auf der das Geschoss steht: den Rand und, wenn der Blick hindurchgeht, ein Kreuz und die Größe. Kommt die Treppe darin herauf oder steht ein Schornstein darin, ist nur der Rand zu sehen;
- die Balken der Decke darüber, gestrichelt. Frei gezeichnete waagerechte Balken zwischen Schnitt und Deckenunterseite nennt das Programm, statt sie zu zeichnen. Bei ausgeschalteten Deckenbalken und im Bauantrag entfällt der Hinweis;
- jeden Raum mit Name und Fläche. Unter einem Dach zeigen dünne gestrichelte Linien, wo die lichte Höhe 2 m und 1 m beträgt;
- Maße außen auf allen vier Seiten: innen die Öffnungen, dann Vor- und Rücksprünge, ganz außen die ganze Länge. Gemessen wird bis zur äußersten Schicht;
- Maße innen: quer durch die Räume mit der Lage jeder Innenwand, und an jeder Innenwand entlang die Lage ihrer Türen. Endet eine Wand frei im Raum, steht ihre Länge daneben.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `path` | Datei: `.pdf`, `.svg` oder `.dxf` | nötig |
| `storey` | nur dieses Geschoss | alle |
| `cut` | Höhe des Schnitts über dem Fußboden, 200 bis 3000 | 1000 |
| `beams` | Balken der Decke darüber zeichnen | `ja` |
| `paper` | `a4` bis `a0` | A3, oder größer bis A1, damit der Plan 1:50 wird |
| `orientation` | Lage des Papiers: `quer`, `hoch` oder `auto` | `auto`: hoch, wenn der Maßstab dadurch größer wird, sonst quer |
| `units` | `mm` oder `m`: Meter, unter 1 m Zentimeter | `mm` |
| `language` | `de` oder `en` | Sprache des Programms |

**Meter und Zentimeter.** Im Hausbau sind Pläne oft nicht in Millimetern bemaßt. Mit `units=m` stehen Längen ab 1 m in Metern, kürzere in Zentimetern, und übrige Millimeter sind hochgestellt: 2135 ist „2,13⁵“, 885 ist „88⁵“. Unten auf dem Blatt steht, wie die Maße zu lesen sind. Das geht auch bei `bauantrag`; dort haben dann auch die Höhen ihre Millimeter. Listen, Einzelteilblätter und die Pläne von `übersicht` und `pläne` bleiben in Millimetern.

**Den Grundriss als Plan behalten.** `grundriss` druckt nur. Zum Weiterarbeiten am Grundriss legt `grundrissplan` ihn in der Zeichnung an, je Geschoss einen. Ist etwas gewählt, nimmt er nur dessen Geschoss. Im Fenster steht der Befehl auch in der Suche unter „grundriss“ und in der Liste „Ansichten“ als Knopf „Grundriss“; „Als Plan behalten“ steht auch neben den Werten von `grundriss` und nimmt immer alle Geschosse. Diese Grundrisse bleiben mit Absicht einzelne Pläne und bilden keinen Satz; für einen Satz stellt `plansatz` sie zusammen. Mit dem Haus von oben:

```
grundrissplan
implanbemaßen 0;0;1000 3000;0;1000 5000;0;1000 through=2500;900;1000 along=level
fensteröffnung opening=1 position=3200
planinhalt find=own/1
```

Das Maß geht von der Ecke zur linken und zur rechten Leibung des Fensters: 3000 und 2000. Dann rückt das Fenster um 200, und auf dem Plan steht 3200 und 2000. Eigene Maße hängen hier an der Wand: an Ecken, Wandflächen und Schichten, an den Leibungen und der Mitte einer Öffnung und an der Wandachse. Mitte und Achse sind nicht gezeichnet, die Maus rastet dort trotzdem ein. Wird die Wand außen dicker, bleibt ein Maß zur Innenseite, wie es war.

Wird das Fenster gelöscht, fällt eine Schicht weg oder endet die Wand jetzt vorher, fällt der Punkt aus dem Maß, und der Plan sagt, was fehlt. Bleiben zwei Punkte übrig, wird zwischen ihnen gemessen, sonst ruht das Maß. Auf die nächste Öffnung oder Schicht springt es nie. Kommt das Fenster zurück, ist auch der Punkt wieder da. Die Meldung nennt das Maß mit seinen letzten Zahlen, zum Beispiel „Maß 3200 / 2000“.

Wird das Haus gedreht, gehen eigene Maße und verschobene Maßketten mit ihrer Wand mit. Aus einem waagerechten Maß wird nach einer Vierteldrehung ein senkrechtes.

Verschobene Texte bleiben bei ihrem Raum, auch wenn er anders heißt. Ihr Abstand zählt im Haus und nicht auf dem Papier: 18 mm bei 1:50 sind 9 mm bei 1:100, so bleibt der Text in seinem Raum. Alles andere Verschobene behält seine Millimeter auf dem Papier. Wird die Wand zwischen zwei Räumen herausgenommen, gilt die Änderung des Raums weiter, der mehr als die Hälfte des neuen ausmacht. Die des anderen wartet, und der Plan nennt den Raum.

Haben die Geschosse keine Namen, bleibt der Plan trotzdem bei seinen Wänden. Wird später ein Geschoss darunter gezeichnet, wird im Titel aus „Geschoss 1“ „Geschoss 2“. Ein selbst benannter Plan behält seinen Namen.

Liegen die Böden eines Geschosses verschieden hoch, wird jede Wand in der gleichen Höhe über ihrem eigenen Fuß geschnitten. Das steht dann auf dem Blatt.

**Schräge Wände.** Weicht beim Aufmaß eine Diagonale um einen Millimeter ab, kann schon eine Wand schräg zu den anderen stehen. Dann nennt der Grundriss die Wand und lässt ihre Maßkette weg. In diesem Fall den Plan öffnen und auf „Bemaßen“ klicken oder `ansichtbemaßen` tippen. Das geht auch im Bauantrag. Die Kette läuft an der Wand entlang, von Außenecke zu Außenecke über die Laibungen. Zwischen zwei Räumen steht sie im Raum. Lässt sich eine Außenecke nicht genau genug festhalten, misst die Kette von Wandende zu Wandende. Die Antwort sagt es.

Wird die Tür verschoben, gehen die Maße mit. Nach einem neuen Fenster noch einmal auf „Bemaßen“ klicken. Eine herausgenommene Stelle bleibt draußen. Für eine vollständige Kette die alte löschen und neu bemaßen.

### Pläne für den Bauantrag

Der Knopf „bauantrag“ daneben schreibt alle Pläne des Hauses in eine PDF-Datei (bei SVG und DXF je Blatt eine): vier Ansichten, einen Längsschnitt, einen Querschnitt und einen Grundriss je Geschoss. Mehrere Ansichten kommen zusammen auf ein Blatt, wenn sie dort im Maßstab Platz haben, ebenso die Schnitte und die Grundrisse. Die Ansichten folgen dann einem Gang ums Haus: vorn, rechts, hinten, links. Soll jeder Plan sein eigenes Blatt haben, `je_blatt=einzeln` angeben. Mit dem Haus von oben:

```
bauantrag bauantrag.pdf ground=-300
bauantrag ansichten.pdf views=elevations maßstab=50
bauantrag meter.pdf units=m
bauantrag gebaut.pdf views=sections,ground_plans walls=built
bauantrag einzeln.pdf je_blatt=einzeln paper=a4 orientation=quer
```

- **Ansichten** zeigen das fertige Haus von außen: Flächen, Fenster, Türen und Dach, ohne Nummern und verdeckte Kanten. Die äußerste Lattung ist als geschlossene Fläche gezeichnet, denn darauf kommt die Schalung oder Deckung. Rechts stehen die Höhen ab ±0,00, dem fertigen Fußboden im Erdgeschoss: Fußböden (OKFF), Traufe, First und Gelände, ohne Dach die Oberkante. Dazu kommt die Dachneigung. Was unter dem Gelände liegt, ist gestrichelt.
- **Schnitte** laufen längs und quer zum First, durch die Treppe, wenn es eine gibt, sonst durch die Mitte. Sie zeigen lichte Höhen und die Dicke von Decken und Dach.
- **Wände, Decken und Dach** sind in Schnitten und Grundrissen geschlossene Flächen mit gekreuzten Linien, dem Zeichen für geplante Bauteile. Bei einem Dach ohne Hölzer zeigt eine Linie im Schnitt die Dachfläche. Ständer, Platten und Schichten zeigt `walls=built`.
- **Grundrisse** haben außen drei Maßketten: ganz außen die ganze Länge, dann alle Wände auch von innen, dann die Öffnungen. An jeder Öffnung steht die Brüstungshöhe, wenn sie nicht null ist, in jedem Raum Name und Fläche. Dachfenster und Gaubenfenster stehen mit Maß und Unterkante im Geschoss darunter, gestrichelt, wenn sie über dem Schnitt liegen, und mit ihnen die Wände der Gaube. Um das oberste Geschoss läuft gestrichelt der Umriss des Daches. Die Buchstaben A und B zeigen, wo die Schnitte liegen.

**Halle oder Carport aus einzelnen Hölzern:** Auch ohne Wände und Dach des Programms zeichnet `bauantrag` vier Ansichten, einen Längs- und einen Querschnitt, mit den Höhen von Unterkante, Oberkante und Gelände. ±0,00 ist hier die Höhe 0 der Zeichnung. Der Grundriss ist 1000 über dem tiefsten Punkt geschnitten und misst die Pfosten: innen über die Achsen, außen über die Außenflächen. Schräge Hölzer sind gezeichnet, aber nicht bemaßt. Wie viele es sind und wie viele Pfosten erst über dem Schnitt beginnen, steht unten auf dem Blatt. Steht der Bau gedreht, schauen die Ansichten trotzdem gerade auf seine Seiten. Wird dort kein Pfosten geschnitten, fehlt der Grundriss; `übersicht oben.pdf views=top`<!-- frato: run --> zeichnet den Bau von oben.

Unten rechts steht der Fuß für den Bauantrag mit Planinhalt und Blattnummer. Bei mehreren Plänen auf einem Blatt steht dort „Ansichten“, „Schnitte“ oder „Grundrisse“. Den Rest nimmt er aus `projekt`. Steht dort mit `north`, wo Norden ist, heißen die Ansichten nach der Himmelsrichtung („Ansicht Süd“), und die Grundrisse bekommen einen Nordpfeil.

| Wert | Bedeutung | Vorgabe |
|---|---|---|
| `path` | Datei: `.pdf`, `.svg` oder `.dxf` | nötig |
| `views` | nur `elevations` (Ansichten), `sections` (Schnitte) oder `ground_plans` (Grundrisse) | alle |
| `scale` | Maßstab 1 zu 20, 25, 50, 100 oder 200 | 100 |
| `paper` | `a4` bis `a0` | das kleinste ab A3, auf das jeder Plan passt; bei `sheets=einzeln` ab A4 |
| `orientation` | Lage des Papiers: `quer`, `hoch` oder `auto` | `auto`: wie mehr darauf passt, sonst quer |
| `sheets` | Ansichten je Blatt: `zusammen` (so viele wie passen) oder `einzeln` (eine) | `zusammen` |
| `text` | Schrifthöhe in mm, 1,8 bis 5 | 2 |
| `ground` | Höhe des Geländes ab ±0,00, darunter negativ | ±0,00 |
| `walls` | `closed`: Wände, Decken und Dach als geschlossene Flächen; `built`: mit Hölzern und Schichten | `closed` |
| `units` | `mm` oder `m`: Meter, unter 1 m Zentimeter | `mm` |
| `language` | `de` oder `en` | Sprache des Programms |

**An den Blättern arbeiten.** Schritt für Schritt steht das unter [Bauantrag als Plan](bauantrag-plan.md). `bauantrag` schreibt eine Datei, und damit ist er fertig. Soll eine Maßkette gerückt, etwas ausgeblendet oder dazugeschrieben werden, die Pläne mit „Als Plan behalten“ oder mit `bauantragplan` in der Zeichnung anlegen. Er kennt dieselben Werte und macht dieselben Blätter:

```
bauantragplan name=Bauantrag ground=-300
planliste
ansichtbemaßen plan=2
plandrucken satz.pdf set=Bauantrag
bauantragplan plansatz=Bauantrag gelände=-500
```

Das legt einen Plansatz an, nennt seine Blätter mit ihren Nummern, setzt auf das Blatt mit den Ansichten (hier Plan 2) [Höhen und Breiten](#eine-ansicht-auf-einmal-bemaßen), druckt alle in eine Datei und setzt dann das Gelände auf allen Ansichten und Schnitten tiefer. Die Ansichten erst nach der letzten Änderung des Geländes bemaßen: Die Höhenkote folgt dem Gelände, die Maßkette nicht. Jedes Blatt ist ein Plan wie jeder andere: Darauf lässt sich wie oben beschrieben verschieben, ausblenden und bemaßen, und es folgt dem Haus. Wird ein Fenster verschoben, stimmen Ansicht, Schnitt und Grundriss wieder, und die eigenen Änderungen bleiben. Ist der Bauantrag schon gedruckt, nimmt `planbehalten` mit dem Namen eines seiner Pläne den ganzen Satz in die Zeichnung.

- **Aufteilung, Papier und Maßstab** bleiben, wie sie beim Anlegen waren. `plananordnen` ordnet ein Blatt neu an.
- **Die Blattnummer** ist der Platz im Satz, zum Beispiel `2 / 4`. Kommt ein Blatt dazu oder fällt eines weg, zählen alle neu. Eine selbst vergebene Nummer bleibt: `planeinstellen drawing=2 number=B-1`<!-- frato: run -->.
- **Neues im Haus** kommt nie von selbst dazu. Wird das Dachgeschoss ausgebaut, sagt der Satz, dass dessen Grundriss fehlt. `bauantragplan plansatz=Bauantrag`<!-- frato: run --> ergänzt ihn als eigenes Blatt und lässt die anderen, wie sie sind.
- **Was weg ist**, ruht: Wird ein Geschoss gelöscht, sagt sein Blatt das, wird nicht gedruckt und zählt nicht mit. Kommt das Geschoss mit `zurück` wieder, ist auch das Blatt mit allen Änderungen wieder da.
- **Für alle Blätter zugleich** ändert `bauantragplan` mit `set` das Gelände (`ground`), die Schrifthöhe (`text`), die Wände (`walls`) und die Einheit (`units`).

`plansatz` ändert den Satz selbst:

<!-- frato: table 1 -->
| Befehl | Wirkung |
|---|---|
| `plansatz set=Bauantrag drawings=4,2,3` | ordnet seine Pläne; alle nennen, mit ihren Nummern aus der Planliste |
| `plansatz set=Bauantrag add=1` | nimmt einen weiteren Plan auf, auch einen Werkplan |
| `plansatz set=Bauantrag take=1` | nimmt ihn wieder heraus; der Plan bleibt in der Planliste |
| `plansatz set=Bauantrag name=Tektur` | benennt den Satz um |
| `plansatz set=Tektur delete=ja` | löst den Satz auf; mit `plans=ja` gehen auch seine Pläne |

### Räume benennen

Räume werden nicht gezeichnet: Jede Fläche ab 0,1 m², die Wände umschließen, ist einer. Ohne Namen heißen sie „Raum 1“, „Raum 2“ und so weiter, vom untersten Geschoss an, von vorn nach hinten und von links nach rechts.

<!-- frato: expect 2 "Raum 1: Küche" -->
```
raum
raum 1 Küche
raum 2 name="Wohnen und Essen"
liste raum raeume.csv
grundriss grundriss.pdf
```

`raum` allein zählt alle Räume mit Fläche und Volumen auf. Statt der Nummer geht auch ein Punkt im Raum mit `at=`. Der Name bleibt bei seinem Raum, auch wenn Wände oder das ganze Haus verschoben oder gedreht werden. Wird ein Raum geteilt, behält ihn der größere Teil. Werden zwei Räume zu einem, bleibt der Name des größeren, und eine Meldung nennt den anderen. Ein leerer Name nimmt ihn weg.

**Nach dem Ersetzen einer Trennwand** die Namen prüfen. Beim Herausnehmen der Wand meldet das Programm den entfallenen Namen. Nach dem Einsetzen kann ein Raum ohne Namen bleiben. Sind die anderen benannt, zählt er dann von selbst als unbeheizt. Den Raum wieder benennen und in der [Hüllliste](listen.md) prüfen, welche Räume als beheizt zählen.

Die Fläche reicht von Wand zu Wand, mit allen Schichten. Treppen mit mehr als drei Steigungen, Öffnungen im Fußboden sowie Schornsteine und Stützen über 0,1 m² sind abgezogen. Nur lose, aufrechte Stützen zählen, die höchstens 500 mm über dem Boden beginnen und mehr als 1,50 m über ihn reichen. Beim Schornstein zählt der gezeichnete, sonst seine Öffnung in der Decke ohne den Abstand zum Holz. Der Streifen darum ist Fußboden. Unter einem Dach zählt die ganze Bodenfläche; die Raumliste teilt sie nach der Höhe auf.

Das Volumen ist der lichte Raum vom Boden bis zur Decke oder bis unter die Sparren mit ihrer Verkleidung. Schornsteine und dicke Stützen sind abgezogen, Pfetten, Kehlbalken und Unterzüge nicht. Über Treppen und Öffnungen im Fußboden zählt der Raum mit. Gemessen wird ab Oberkante des im Raum gezeichneten Fußbodens, sonst ab Fuß der Wände. Fehlt über mehr als einem Hundertstel des Raums Decke oder Dach, bleibt das Volumen leer. Eine Meldung nennt die offene Fläche und eine Stelle darin. Es hilft beim Planen und ist kein Nachweis.

Auch Fachwerkwände schließen Räume, mit oder ohne Ausfachung. Der Raum reicht bis an die Holzflächen; Tür- und Fensteröffnungen lassen ihn nicht offen. Fehlt am gewählten Punkt ein Raum, nennt die Meldung nach Möglichkeit die Lücke, die Wand im anderen Geschoss oder die beiden Enden einer fehlenden Seite. Lücken werden bis zu einem Meter gemeldet, zwischen zwei Räumen unter 60 cm. Die Modellprüfung meldet Lücken und Wände im anderen Geschoss, keine ganz fehlende Seite.

Ein Dachraum ohne Kniestock ist auch ein Raum: Er reicht bis dahin, wo das Dach auf den Boden trifft, höchstens bis zur Fußpfette. Die Giebel dürfen bis zu 600 mm davor enden. Bleibt es an der Traufe offen, sagt es eine Meldung. Unter einem Walmdach braucht es im Dachraum gar keine Wand, nur eine Decke darunter. Wo die Decke endet, endet auch der Raum. Er heißt dann „Dachraum über EG“ und steht in der Raumliste, aber nicht im Grundriss.

Ein Dachraum, der nirgends höher als 1,50 m ist, zählt nicht als Raum. Liegt die größte Höhe über 50 cm, nennt eine Meldung sie, höchstens aber 1,49 m.
