# Verbindungen

Die Knöpfe zu den Verbindungen stehen im Reiter „Verbinden“ der Werkzeuge. Die Schnitte („schnitt“, „kappen“, „ausklinken“, „aussparen“, „fasen“, „kopf“, „kantenprofil“, „anpassen“) stehen im Reiter „Konstruieren“ in der Gruppe „Schneiden“. „anpassen“ steht zusätzlich hier bei den Verbindungen.

Eine Verbindung im Programm ist mehr als ein Schnitt im Holz. Sie bleibt mit den Hölzern verknüpft und kennt ihre Werte. Wird ein Holz geschoben, folgt die Verbindung. Ändert sich etwas so, dass sie nicht mehr passt, meldet sie das, statt still zu verschwinden. Jede Verbindung hat eine Nummer.

## Der Binder, zweiter Teil

In [konstruieren.md](konstruieren.md) sind vier Hölzer gezeichnet:

| Nr. | Holz | Querschnitt |
|---|---|---|
| 1 | Zerrbalken | 120 × 200 |
| 2 | Sparren links | 80 × 180 |
| 3 | Sparren rechts | 80 × 180 |
| 4 | Hängepfosten | 100 × 100 |

Jetzt werden sie verbunden. Die Befehle der Reihe nach tippen.

1. **Kerve links.** Der linke Sparren sitzt mit einer Kerve auf dem Zerrbalken. Die Kerve soll höchstens 60 mm tief werden.

   <!-- frato: given @binder4 -->
   ```
   kerve #2 #1 60
   ```

   Die Werte sind der Sparren (`#2`), der Balken, auf dem er sitzt (`#1`), und die größte erlaubte Tiefe. Die Kerve hat einen Sitz und eine Ferse. Das Programm bestimmt beide aus der Lage der Hölzer. Die Kerve wird Verbindung 1.

2. **Kerve rechts.**

   ```
   kerve #3 #1 60
   ```

   Verbindung 2.

3. **First.** Die beiden Sparren treffen sich oben und werden dort zugeschnitten.

   ```
   first #2 #3
   ```

   Verbindung 3.

4. **Hängepfosten an die Sparren anpassen.** Sein oberes Ende wird an die Flächen der beiden Sparren angeschnitten.

   ```
   anpassen #4 #2
   anpassen #4 #3
   ```

   Verbindungen 4 und 5. Zuerst kommt das Holz, das angepasst wird (der Hängepfosten), dann das Holz, an dessen Fläche es trifft.

5. **Zapfen unten.** Der Hängepfosten bekommt unten einen Zapfen, der Zerrbalken das Zapfenloch.

   ```
   zapfen #4 #1 zapfendicke=40 zapfenbreite=60 zapfenlänge=60 play=1
   ```

   Zapfen 40 dick, 60 breit, 60 lang, mit 1 mm Spiel im Loch. Verbindung 6. Ohne diese Werte gilt: 40 dick, 80 lang, die Breite folgt aus dem Holz. Bleibt hinter dem Zapfenloch weniger als ein Drittel des Holzes stehen, sagt es eine Meldung und nennt die Zeile für einen kürzeren Zapfen.

6. **Bohrung für den Holznagel.** Durch Zerrbalken und Zapfen geht ein Loch von 20 mm. Es beginnt vor dem Zerrbalken bei `0;-100;170` und geht in Y-Richtung.

   ```
   bohren #1,#4 0;-100;170 y 20
   ```

   Verbindung 7. Ohne Tiefe geht das Loch durch alles.

Jetzt sind es sieben Verbindungen. Den Binder prüfen:

```
kollision
```

Die Antwort heißt „Nichts gefunden.“ Das Programm hat alle Paare von Hölzern verglichen, die sich berühren könnten. Es hat keine Überschneidung und keine Verbindung mit Problemen gefunden.

Eine Probe, was die Verbindungen tun: den Zerrbalken um 50 mm nach oben schieben.

```
schieben #1 @0;0;50
kollision
```

Jetzt meldet das Programm zwei Warnungen: Die beiden Kerven sind nun 86,7 mm tief, erlaubt sind 60,0 mm. Alles andere ist mitgegangen. Der Hängepfosten ist um 50 mm kürzer, und die Bohrung für den Holznagel sitzt weiter in Zerrbalken und Zapfen. Die Kerven sind noch da und folgen dem Holz, aber sie sagen, dass sie nicht mehr passen. Strg+Z nimmt das Schieben zurück (in der Befehlszeile `zurück`<!-- frato: run -->), und alles stimmt wieder.

7. **Binder vervielfältigen.** Vier Binder im Abstand von 1250 mm in Y-Richtung. Zuerst allen vier Hölzern die Gruppe „Binder 1“ geben und dann die Hölzer kopieren. Die Verbindungen werden mitkopiert.

   <!-- frato: expect 2 elements=16 -->
   ```
   attribute #1-4 gruppe="Binder 1"
   kopieren #1-4 @0;1250;0 3
   ```

   Die drei Kopien sind die Hölzer 5 bis 16 und haben die Verbindungen 8 bis 28 (je Binder sieben). Die Statuszeile sagt „16 Hölzer“.

Weiter geht es in [listen.md](listen.md) mit den Nummern und der Stückliste dieses Binders.

## Die Partner angeben

Die Verbindungen aus einem Paar (Zapfen, Versatz, Schwalbe, Längsstoß, Scherzapfen, Blatt, Kerve, First, Anpassen) nehmen zwei Hölzer in einer festen Rolle. Die Rolle steht im Namen des Wertes:

| Befehl | erstes Holz | zweites Holz |
|---|---|---|
| `anpassen` | der Balken, der angepasst wird | der Balken, auf den er trifft |
| `zapfen` | der Balken mit dem Zapfen | der Balken mit dem Zapfenloch |
| `versatz` | das schräge Holz (Strebe, Sparren) | das Holz mit der Kerbe (Schwelle, Pfette) |
| `schwalbe` | der Balken mit dem Schwalbenschwanz (Nebenträger) | der Balken mit der Tasche (Hauptträger) |
| `stoß` | der erste Balken, seine Hälfte liegt unten | der zweite Balken, seine Hälfte liegt oben |
| `scherzapfen` | der Balken mit dem Zapfen | der Balken mit dem Schlitz |
| `blatt` | der erste Balken | der zweite Balken |
| `kerve` | der Sparren | die Pfette oder der Balken |
| `first` | erster Sparren | zweiter Sparren |

Bei genau zwei Hölzern, die sich berühren, geht auch `zapfen #1,#2`<!-- frato: pattern -->: Das Programm sieht dann selbst, welches den Zapfen bekommt.

Es gibt einen zweiten Weg, bei dem das Programm die Paare selbst über die Berührung findet. Dazu die Hölzer wählen und den Befehl ohne Paar aufrufen (oder `kerve hölzer=#1,#2,#3`<!-- frato: pattern --> eingeben; bei nur `kerve #1,#2,#3`<!-- frato: pattern --> sagt das Programm, welche beiden Wege es gibt).

Das Programm bildet nur Verbindungen, die für die Art Sinn ergeben. Eine Kerve braucht einen waagerechten Balken, auf dem der Sparren sitzt. Ein First braucht zwei Sparren, die gegeneinander ansteigen. Zapfen und Schwalbenschwanz brauchen Balken, die einigermaßen rechtwinklig aufeinandertreffen (mindestens etwa 45°). Ein Scherzapfen braucht Hölzer, die sich mit ihren Enden treffen. Werden beim Binder die Hölzer 1, 2 und 3 gewählt und `kerve` aufgerufen, entstehen die Kerven 2 auf 1 und 3 auf 1. Die Kerve des einen Sparrens in den anderen entsteht nicht. Beim `first` entsteht nur der First zwischen den beiden Sparren.

> **Meldung.** Die erste Meldung sagt, wie viele Verbindungen entstanden sind und wie viele sich berührende Paare ausgelassen wurden, mit einem Beispiel und dem Grund: „2 Verbindungen wurden angelegt. 1 sich berührendes Paar wurde ausgelassen, zum Beispiel 2 und 3: der Balken, auf dem es sitzen würde, liegt nicht waagerecht.“ Darunter steht jedes ausgelassene Paar einzeln. Hölzer, die als Paar genannt sind, prüft das Programm so nicht: Dort entscheidet der Anwender.

Mit falsch verteilten Rollen (`kerve #1 #2`<!-- frato: pattern -->, der Zerrbalken als Sparren) lehnt das Programm ab: „Der Sparren ist waagerecht oder senkrecht; Auflager und Fersenseite lassen sich nicht bestimmen.“ Berühren sich die Hölzer nicht, lehnt es ebenfalls ab. Der Befehl sagt, warum es nicht geht, und ändert nichts.

Dieselbe Verbindung lässt sich nicht zweimal auf dasselbe Paar an derselben Stelle legen. Das Programm lehnt es ab und nennt die Verbindung, die schon da ist. Die vorhandene mit `ändern` ändern oder zuerst lösen. An einer anderen Stelle (anderes Ende oder andere Fläche des Holzes) ist eine zweite Verbindung erlaubt.

## Die einzelnen Verbindungen

### Stirnschnitt

Knopf „schnitt“. Befehl `schnitt Holz Ende Neigung`<!-- frato: pattern -->, dazu `turn` (Drehung, Vorgabe 0). Schneidet das Balkenende schräg. Die Neigung kippt den Schnitt zum Balken hin, die Drehung schwenkt ihn zur Seite. „Ende“ ist `anfang` oder `ende`.

```
schnitt #2 ende 30
```

### Kappschnitt

Siehe [konstruieren.md](konstruieren.md), Abschnitt „Durchschneiden, Verschweißen, Kappen“. Der Kappschnitt bleibt eine Verbindung und folgt dem Holz.

### Ausklinkung

Knopf „ausklinken“. Befehl `ausklinken Hölzer Gäste`<!-- frato: pattern -->, dazu `clearance` (Spiel, 0). Die „Hölzer“ (aufnehmend) verlieren die Form der „Gäste“ zuzüglich des Spiels. Die Ausklinkung bleibt verknüpft und folgt, wenn ein Gast bewegt wird.

```
ausklinken #3 #4
```

Hier wird der Hauptträger 3 um den Nebenträger 4 ausgeklinkt.

### Aussparung

Knopf „aussparen“. Befehl `aussparen Hölzer`<!-- frato: pattern -->, dazu die Maße. Hier gehört kein zweites Holz dazu: eine Kerve für eine Pfette, die nicht gezeichnet ist, ein Absatz am Ende, eine Nut quer zum Holz.

| Wert | Bedeutung |
|---|---|
| `side` | Seite, zu der die Aussparung offen ist: `bottom` = Unterseite (Vorgabe), `top` = Oberseite, `front` = Vorderseite, `back` = Rückseite |
| `end` | von welchem Ende gemessen wird: `anfang` (Vorgabe) oder `ende` |
| `at` | Abstand von diesem Ende (0) |
| `length` | Länge am Holz entlang |
| `depth` | Tiefe; ohne Angabe geht sie ganz durch |
| `corner` | für eine Kerve: so weit hinter dem Anfang liegt die innere Ecke; ohne Angabe ist der Grund eben |
| `from`, `breadth` | Abstand von der Kante und Breite quer über die Seite; ohne Angabe die ganze Breite |

```
aussparen #2 stelle=1000 länge=120 tiefe=40 corner=90
aussparen #2 seite=top end=ende länge=100 tiefe=50
```

Nötig ist nur die Länge. Für alles, was nicht getippt wird, gilt die Vorgabe. Mit dem Knopf fragt das Programm nach jedem Wert; Enter nimmt die Vorgabe, Strg+Enter („Fertig“) nimmt sie für alle, die noch offen sind.

Die erste Zeile schneidet eine Kerve in die Unterseite, 1000 mm vom Anfang, 120 mm lang und 40 mm tief. Die zweite schneidet am Ende einen Absatz in die Oberseite. Statt der Maße lassen sich auch die Ecken anklicken: vom Rand nach innen und wieder hinaus.

Die Aussparung bewegt sich mit dem Holz. Wird das Holz länger, geht ein Absatz am Ende mit dem Ende mit. Eine Kerve mitten im Holz bleibt, wo sie ist, denn dort liegt ja die Pfette. Wird das Holz dicker oder dünner, bleibt die Aussparung so tief wie angegeben, gemessen von der Seite, zu der sie offen ist. Wurde vom Ende aus gemessen (`end=ende`), zählt auch jede spätere Änderung von `at` vom Ende aus, bis ein anderes Ende angegeben wird.

**Am Sparren**, wenn danach Neigung oder Überstand des Dachs geändert werden: Eine Aussparung, bei der `end` angegeben ist oder die am Ende Holz wegnimmt, bleibt an diesem Ende. Jede andere bleibt an ihrem Platz im Haus, also gleich weit von der Wand oder vom First. Schnitte am Fuß behalten ihre Maße, Schnitte am First bleiben beim First. Reicht der Sparren nicht mehr bis dorthin oder gibt es den First nicht mehr, nennt eine Meldung die Stelle.

### Fase

Knopf „fasen“. Befehl `fasen Hölzer`<!-- frato: pattern -->. Bricht die langen Kanten von rechteckigen Hölzern. Ohne weitere Angabe bekommen alle vier Kanten eine Fase 10 × 10 auf ganzer Länge.

| Wert | Bedeutung |
|---|---|
| `edges` | `four` = alle vier (Vorgabe), `top` = beide oben, `bottom` = beide unten, `front` = beide vorn, `back` = beide hinten, oder eine einzelne: `top_front`, `top_back`, `bottom_front`, `bottom_back` |
| `size` | Größe der Fase, auf der Ober- oder Unterseite gemessen (10) |
| `angle` | Winkel zur Ober- oder Unterseite (45°), von 5° bis 85° |
| `from_start`, `from_end` | so viel der Kante bleibt am Anfang und am Ende stehen (0) |

```
fasen #4 size=15 from_start=200 from_end=150
```

Jede Kante ist eine Verbindung für sich, sie lässt sich also einzeln ändern oder löschen. Wird das Holz länger, dicker oder dünner, behält die Fase ihre Größe und ihren Abstand von beiden Enden. Der Auslauf ist rechtwinklig zum Holz. Rundhölzer und Platten lassen sich nicht fasen.

### Balkenkopf

Knopf „kopf“. Befehl `kopf Hölzer`<!-- frato: pattern -->. Gibt freien Enden von Sparren und Pfetten ein Profil. Es nimmt die Ecke zwischen der Stirnfläche und einer Seite weg. Ohne weitere Angabe bekommt ein Sparren sein Profil am unteren Ende, ein waagerechtes Holz an beiden Enden.

| Wert | Bedeutung |
|---|---|
| `shape` | `slope` = Schräge, `step` = Stufe, `cove` = Hohlkehle, `round` = Rundung, `ogee` = Karnies, an der Stirnfläche gerundet und zur Seite hin gekehlt (Vorgabe) |
| `length` | Länge an der Seite entlang (halbe Höhe des Holzes) |
| `depth` | Höhe an der Stirnfläche entlang (halbe Höhe des Holzes) |
| `end` | `free` = unteres Ende, bei einem waagerechten Holz beide (Vorgabe), oder `anfang`, `ende`, `both` = beide |
| `side` | Seite, zu der das Profil offen ist: `bottom` = Unterseite (Vorgabe), `top` = Oberseite, `front` = Vorderseite, `back` = Rückseite |

```
kopf #4 form=cove länge=120 depth=80
```

Ist das Ende lotrecht geschnitten, wie am Fuß eines Sparrens, misst `depth` an diesem Schnitt, sonst rechtwinklig zum Holz. Das Ende also zuerst schneiden und danach profilieren. Wird das Holz länger, dicker oder bekommt das Dach eine andere Neigung, geht das Profil mit. Wird das fertige Holz gedreht, gespiegelt oder übertragen, behält es seine Form. Jedes Ende ist eine Verbindung für sich. `ändern` tauscht Form und Maße. Bögen bestehen aus kurzen geraden Stücken, die höchstens 0,1 mm vom Bogen abweichen.



### Kantenprofil

Knopf „kantenprofil“. Befehl `kantenprofil Hölzer`<!-- frato: pattern -->. Rundet die langen Kanten von rechteckigen Hölzern oder gibt ihnen ein anderes Profil. Ohne weitere Angabe bekommen alle vier Kanten eine Rundung mit 10 mm Radius auf ganzer Länge.

| Wert | Bedeutung |
|---|---|
| `edges` | welche Kanten, wie bei der Fase |
| `shape` | `round` = Rundung (Vorgabe), `cove` = Hohlkehle, `ogee` = Karnies, `step` = Falz |
| `size` | Größe, auf der Ober- oder Unterseite gemessen (10) |
| `depth` | Tiefe an der Seite (so viel wie `size`) |
| `from_start`, `from_end` | so viel der Kante bleibt am Anfang und am Ende stehen (0) |

```
kantenprofil #4 kanten=front form=cove size=20
```

Jede Kante ist eine Verbindung für sich. Wird das Holz länger, dicker oder dünner, behält das Profil seine Maße. Rundungen bestehen aus kurzen geraden Stücken, die höchstens 0,1 mm vom Bogen abweichen. Eine Schräge an der Kante ist eine Fase. In BTLx-Dateien fehlen Profile mit Rundungen, die Meldung beim Speichern nennt sie.

### Anpassung

Knopf „anpassen“. Siehe oben beim Binder. Das Ende des einen Balkens wird bündig an die Fläche des anderen geschnitten, auf den er trifft.

Der Balken darf auch durch den anderen hindurchlaufen, egal wie weit. Wird er nach dem Knopf im Modell angeklickt, bleibt die angeklickte Seite stehen. Ohne Klick bleibt der längere Teil. Es zählt, was vom Holz zu sehen ist, nicht wie lang es gezeichnet ist. Auf einer Zeile nennt ein Punkt auf dem Teil, der bleibt, die Seite:

<!-- frato: new -->
```
balken 0;0;0 x5000 80x180
balken 3000;-1000;20 y2000 100x140
anpassen #1 #2 near=500;0;90
```

Geht mehr als 1000 vom Holz weg, wird es auch kürzer gezeichnet. Was in dem Stück saß, das weggeht, entfällt: Schnitte, Bohrungen und Verbindungen dort. Eine Meldung nennt sie, und einmal Rückgängig holt alles zurück. Von einer Reihe Bolzen, Schrauben oder Stabdübel bleiben die, die noch halten.

Hört der Balken vor dem anderen auf, wird er bis zu 1000 verlängert. Ist die Lücke größer, sagt die Meldung, wie weit es ist, und bietet „Verlängern“ zum Anklicken an. „Treffen sich nicht“ heißt: Der Balken geht am anderen vorbei, Verlängern hilft dort nicht.

Zapfen, Versatz, Schwalbe und Balkenschuh sitzen am gezeichneten Ende des Holzes. Es darf höchstens 1000 vor oder hinter dem anderen liegen. Sonst nennt die Meldung das Maß und die Zeile, mit der es passt.

### Zapfen

Knopf „zapfen“. Befehl `zapfen Zapfenbalken Lochbalken`<!-- frato: pattern -->. Werte: `thickness` Zapfendicke (40), `width` Zapfenbreite (ohne Angabe folgt sie aus dem Holz), `length` Zapfenlänge (80, an einem schrägen Holz 55 tief, mit `längs` auch dort 80), `play` Spiel im Zapfenloch (0), `zapfenrichtung` `abgestirnt` (Vorgabe), `längs` oder `rechtwinklig`. Beispiel siehe oben.

Die Zahlen für Dicke, Länge und Spiel sind die ausgelieferten. Sind in den Einstellungen unter „Zeichnen“ eigene eingetragen, gelten die. Die eingestellte Länge zählt am geraden Anschluss und mit `längs`. Am schrägen Holz bleibt es sonst bei 55, und die Meldung sagt es, wenn die eigene Einstellung dort nicht galt.

Bei einem schrägen Holz, etwa einer Strebe oder einem Kopfband, gibt es drei Arten:

- `zapfenrichtung=abgestirnt`: Der Zapfen läuft in der Richtung des Holzes, aber sein Ende liegt gleichlaufend zum anderen Holz. Das Zapfenloch ist überall gleich tief. Eine schmale Seite bleibt in der Flucht des Holzes, dort ist die Wand des Lochs schräg. Die andere ist rechtwinklig zum anderen Holz geschnitten, dort geht sie gerade hinunter. `length` ist hier die Tiefe im anderen Holz.
- `zapfenrichtung=längs`: Der Zapfen läuft in der Richtung des Holzes und endet rechtwinklig zu ihm. Das Zapfenloch ist dann auch am Boden geneigt. `length` wird in der Richtung des Holzes gemessen.
- `zapfenrichtung=rechtwinklig`: Der Zapfen steht rechtwinklig auf dem anderen Holz, und das Loch geht gerade hinein. Er ist schmaler, weil er sonst aus dem schrägen Holz herausragen würde, und das Holz wird länger gesägt.

**Neu seit 0.6.0:** Bisher war `längs` die Vorgabe. Zapfen in älteren Zeichnungen bleiben, wie sie sind, auch wenn sie bearbeitet, kopiert oder gespiegelt werden. Sollen sie abgestirnt sein, hilft die Zeile unter [Kopfbänder](#kopfbänder). Lehnt sich ein Holz zu zwei Seiten zugleich, setzt das Programm den Zapfen ohne Angabe längs, denn abgestirnt gibt es ihn dort nicht.

Ein abgestirnter Zapfen wird zum Ende hin schmaler. Mindestens 10 mm bleiben dort stehen, sonst sagt die Meldung, wie tief es geht. Das Einzelteilblatt nennt am Zapfenloch die Tiefe, die Winkel der Enden und die Länge unten: „50 tief, Enden 45° und 90°, unten 77,3 lang“. Bei einem Zapfen längs steht dort „max. 67,2 tief, Grund links 45°, rechts 45°“.

Mit `shape=round` bekommt der Zapfen runde Kanten, wie ihn viele Maschinen fräsen, und das Zapfenloch dieselbe Form. Ohne weitere Angabe sind beide Schmalseiten halbrund; mit `radius=10` wird nur die Kante so weit gerundet. Ein runder Zapfen steht immer rechtwinklig auf dem anderen Holz, auch wenn etwas anderes gewählt ist.

`offset_z` rückt den Zapfen aus der Mitte seines Holzes nach oben, `offset_y` nach hinten, mit Minus nach unten und nach vorn. Gemeint sind die Seiten des Holzes mit dem Zapfen, wie bei der Aussparung. So wird die Schulter auf einer Seite breiter als auf der anderen.

Eine angegebene Breite bleibt stehen. Hat das Holz weniger Platz, wird der Zapfen so breit, wie es geht, und die Meldung sagt es: „Zapfen 61 statt 70 breit, mehr gibt das Holz nicht her.“ Wird das Holz später höher, bekommt er seine volle Breite. Offene Werte rechnet das Programm einmal aus, wenn die Verbindung entsteht. Danach bleibt der Wert, bis er geändert wird.

### Holznägel

Knopf „vernageln“. Befehl `vernageln Hölzer`<!-- frato: pattern -->. Die Hölzer zusammen wählen. Das Programm setzt in jeden Zapfen zwischen ihnen einen Holznagel, quer durch das Zapfenloch. Ist nur ein Holz gewählt, bekommen alle seine Zapfen einen.

Beispiel in einer neuen Zeichnung: ein Pfosten auf einer Schwelle, mit zwei Nägeln.

<!-- frato: new -->
```
balken 0;0;0 0;2000;0 140x140 name=Schwelle
balken -140;1000;140 -140;1000;1140 140x140 name=Pfosten
zapfen #2 #1 zapfendicke=40 zapfenbreite=100
vernageln #1,#2 2
```

| Wert | Bedeutung |
|---|---|
| `count` | Anzahl je Zapfen (1) |
| `diameter` | Durchmesser. Ohne Angabe 20, und 16 in Zapfen, in denen 20 keinen Platz hat. Die Meldung sagt, in wie vielen. Ist in den Einstellungen ein anderer Durchmesser eingetragen, gilt der. Er wird nicht kleiner, ein angegebener auch nicht. |
| `spacing` | Abstand. Ohne Angabe vier Durchmesser, oder weniger, wenn der Zapfen schmaler ist. |
| `kind` | `peg` Holznagel (Vorgabe) oder `bore` nur die Bohrung |

Leere Bohrungen quer durch Zapfen nennt die Eisenteilliste. „vernageln“ füllt sie an Ort und Stelle mit passenden Holznägeln. Bohrungen über 20 mm und Bohrreihen, die den Zapfen nur zum Teil treffen, bleiben leer. Neue Zapfen gleicher Art in derselben Konstruktion bekommen beim Ändern dieselben Nägel, wenn alle bisherigen gleich vernagelt sind. Wird ein Zapfen entfernt, gehen seine Nägel mit. Von Hand entfernte Nägel bleiben weg.

Um jeden Nagel bleibt so viel Holz stehen, wie er dick ist. Ein Nagel von 20 braucht also einen Zapfen, der mindestens 60 breit ist, zwei brauchen 100. Ist in der Mitte des Zapfens kein Platz, etwa weil dort schon ein anderer Nagel sitzt, rückt er zur Seite. Geht auch das nicht, bleibt der Zapfen ohne Nagel, und die Meldung nennt ihn mit dem Grund. Das gilt auch, wenn die breite Seite des Zapfens quer zum Holz mit dem Zapfenloch liegt, denn der Nagel liefe dann längs durch dieses Holz. Dann in den Eigenschaften des Zapfens Dicke und Breite vertauschen, etwa Dicke 90 und Breite 40. Das Holz muss dafür breit genug sein. Wo sich Hölzer kreuzen oder überblattet sind, setzt `verschrauben … art=peg`<!-- frato: pattern --> die Nägel.

### Kopfbänder

Knopf „kopfband“. Befehl `kopfband Hölzer Schenkel Winkel Breite Höhe`<!-- frato: pattern -->. Pfosten und Pfetten zusammen wählen. Das Programm setzt in jede Ecke, wo ein Pfosten unter einer Pfette endet, ein Kopfband mit Zapfen an beiden Enden, auf beiden Seiten des Pfostens.

Der **Schenkel** (700) wird vom inneren Eck am Pfosten entlang gemessen, bis zur **Außenkante** des Kopfbands, also bis zu seiner unteren Kante. Bei 45° ist er an der Pfette genauso lang. Der **Winkel** ist der zwischen Kopfband und Pfette.

Beispiel in einer neuen Zeichnung: eine Pfette 140 × 240 (Nr. 1) auf zwei Pfosten 140 × 140 (Nr. 2 und 3), die 3000 auseinander stehen.

<!-- frato: new -->
```
balken -600;-70;2250 x4200 140x240 name=Pfette material=C24
balken -70;-70;0 z2250 140x140 name=Pfosten
kopieren #2 @3000;0;0
kopfband #1-3 600
```

Schenkel, Querschnitt und die Maße der Zapfen kommen aus den Einstellungen unter „Zeichnen“. Die Zahlen hier sind die ausgelieferten. Das Material ist das aus dem Streifen „Neue Hölzer“, wenn dort eines steht. Sonst ist es das der Pfette, dann das des Pfostens, und zuletzt das aus den Einstellungen.

Das Programm setzt zwei Kopfbänder 100 × 100 zwischen die Pfosten. Außen geht die Pfette nur 530 mm weiter, dort ist kein Platz. Die Meldung sagt es: „2 Ecken bleiben frei: zum Beispiel neben #2 Pfosten endet #1 Pfette nach 530 mm, nötig sind 600 mm.“

| Wert | Bedeutung |
|---|---|
| `schenkel` | vom inneren Eck am Pfosten entlang bis zur Außenkante (700) |
| `winkel` | zwischen Kopfband und Pfette (45°) |
| `breite`, `höhe` | Querschnitt (100 × 100) |
| `seiten` | `beide` (Vorgabe) oder `innen`: nur dort, wo auf dieser Seite noch ein Pfosten unter der Pfette steht |
| `richtung` | nur in diese Richtung vom Pfosten weg, etwa `x` oder `-x` |
| `schenkel_bis` | `außenkante` (Vorgabe) oder `achse`: Der Schenkel geht dann bis zur Achse des Kopfbands. |
| `zapfenlänge`, `zapfendicke`, `spiel` | die Zapfen (55 tief, mit `längs` 80 lang; 40; 0). Mit `zapfenlänge=0` werden die Enden nur angeschnitten, etwa zum Verschrauben. |
| `zapfenrichtung` | `abgestirnt` (Vorgabe): in der Richtung des Kopfbands, und das Zapfenloch ist überall gleich tief. `längs`: ebenso, aber der Boden des Zapfenlochs ist geneigt. `rechtwinklig`: gerade in Pfosten und Pfette, und schmaler, wenn das Holz sonst nicht reicht |

Jedes Zapfenloch ist 55 tief, von einem Ende bis zum anderen. So tief kam bei 45° bisher ein Zapfen, der 80 längs im Holz lief. Die Kopfbänder werden 896,3 lang gesägt. Bei einem flachen Kopfband liefe der Zapfen am Ende spitz zu. Er wird dann so weit kürzer, dass dort 10 mm stehen bleiben, und die Meldung sagt, wie lang er ist. Ist das Holz selbst dafür zu dünn, bleibt die Ecke frei, und die Meldung nennt `längs` und `rechtwinklig` als Ausweg.

**Gerade Zapfenlöcher.** Die beiden Kopfbänder zurücknehmen und mit Zapfen setzen, die rechtwinklig in Pfosten und Pfette gehen:

<!-- frato: expect 2 "914,7 mm lang" -->
```
rückgängig
kopfband #1-3 600 zapfenrichtung=rechtwinklig
```

Die Zapfen stehen jetzt 27,5 neben der Achse, die Kopfbänder werden 914,7 statt 896,3 lang gesägt.

**Zapfen ändern, die es schon gibt.** Mit `vorhandene=ändern` nehmen alle Zapfen zwischen den genannten Hölzern die Werte an, die in der Zeile stehen. Alles andere bleibt, und `rückgängig` nimmt es in einem Schritt zurück:

<!-- frato: expect 2 "896,3 mm lang" -->
```
zapfen hölzer=#1-5 vorhandene=ändern zapfenrichtung=abgestirnt
```

So lassen sich auch die Kopfbänder einer älteren Zeichnung umstellen. Dort `zapfenlänge=55` dazunehmen, denn die alten 80 waren längs gemessen und wären jetzt die Tiefe. Die Meldung zählt die geänderten Zapfen. Kann einer den Wert nicht annehmen, bleibt er, wie er ist, und sie sagt, warum. Das gilt auch, wenn nach der Änderung zwischen zwei Zapfen im selben Holz weniger als 10 mm blieben.

**Zapfen von zwei Seiten.** Kommen an einem Pfosten zwei Kopfbänder an, liegen ihre Zapfen im Holz gegenüber. In einem Pfosten von 140 bleiben mit den üblichen 55 dazwischen 30 mm. Wären es weniger als 10 mm, kürzt das Programm beide gleich weit und sagt, wie lang sie jetzt sind.

**Andere Ecken.** Bei genau zwei genannten Hölzern setzt das Programm ein Kopfband in jede Ecke zwischen ihnen, auch am Fuß eines Pfostens auf der Schwelle.

Ein Kopfband ist ein gewöhnliches Holz. Wird der Pfosten dicker, passen sich die Enden an. Mit `strecken` geht es mit seinem Pfosten mit. Soll der Schenkel ein anderer werden, das Kopfband löschen und neu setzen.

### Versatz

Knopf „versatz“. Das Ende eines schrägen Holzes sitzt in einer Kerbe des Holzes, gegen das es drückt, etwa eine Strebe auf der Schwelle.

| Wert | Bedeutung |
|---|---|
| `kind` | `toe` = Stirnversatz (Vorgabe), `heel` = Fersenversatz, `double` = doppelter Versatz |
| `depth` | Tiefe. Ohne Angabe ein Fünftel der Höhe des eingeschnittenen Holzes. Eine Faustregel, kein Nachweis. |
| `heel_depth` | beim doppelten Versatz die Tiefe an der Ferse. Ohne Angabe ein Viertel mehr als `depth`. |
| `gap` | Luft an der Fläche, die nicht trägt (0) |
| `full_width` | Kerbe über die ganze Breite des tragenden Holzes (nein) |

Beispiel in einer neuen Zeichnung: eine Schwelle 120 × 200 (Nr. 1) und eine Strebe 100 × 100 (Nr. 2), die mit 45° von der Schwelle ansteigt.

<!-- frato: new -->
```
balken 0;-60;0 4000;-60;0 120x200 name=Schwelle
balken 1500;-50;100 @1000;0;1000 100x100 name=Strebe
versatz #2 #1
```

Für einen Fersenversatz von 30 mm Tiefe zuerst den ersten Versatz lösen:

```
lösen 1
versatz #2 #1 art=heel versatztiefe=30
```

Das Programm lehnt ab, wenn Holz und Strebe parallel liegen, wenn der Winkel unter 10° oder über 80° liegt oder wenn die Kerbe nicht ins Holz passt.

### Schwalbenschwanz

Knopf „schwalbe“. Ein Nebenträger hängt mit einem Schwalbenschwanz im Hauptträger.

| Wert | Bedeutung |
|---|---|
| `length` | Länge in den anderen Balken hinein (30) |
| `width` | Breite vorn. Ohne Angabe 70 % des Balkens, auf 10 mm abgerundet. |
| `height` | Höhe ab Oberkante. Ohne Angabe drei Viertel, auf 10 mm abgerundet. |
| `flank` | Flankenwinkel (15°) |
| `clearance` | Luft an den Flanken und vorn (0) |
| `entry` | die Seite des Nebenträgers, die beim Einlegen offen liegt: `top` = Oberseite, `bottom` = Unterseite, `front` = Vorderseite, `back` = Rückseite |

Beispiel in einer neuen Zeichnung: ein Hauptträger 120 × 240 (Nr. 1) und ein Nebenträger 100 × 200 (Nr. 2), der von der Seite ankommt.

<!-- frato: new -->
<!-- frato: refused=4 -->
```
balken 0;1000;0 4000;1000;0 120x240 name=Hauptträger
balken 1800;-1500;0 @0;2500;0 100x200 name=Nebenträger
schwalbe #2 #1
schwalbe #2 #1 länge=40 flankenwinkel=12
```

Das zweite `schwalbe` auf dasselbe Paar lehnt das Programm ab (siehe oben). Für andere Werte die Verbindung mit `ändern` ändern.

Die Tasche ist zu einer Seite des Hauptträgers offen. Dort wird der Nebenträger eingelassen und steht auf dem Fuß des Schwalbenschwanzes. Bei einem liegenden Hauptträger ist das die Oberseite. Zwischen Sparren oder Pfosten, etwa bei einem Kehlbalken, ist es die Vorderseite des Kehlbalkens, und zwar an beiden Enden, sonst ließe er sich nicht einlegen. Hat das andere Ende schon einen Schwalbenschwanz, richtet sich das zweite danach. Von der anderen Seite geht es mit `entry=back`. Wird die Seite später an einem Ende geändert, dreht das Programm das andere mit um und sagt es. Liegt der Nebenträger zwischen zwei Pfosten auf der Seite, schaut seine Vorderseite nach oben oder unten. Dann nimmt das Programm eine der beiden anderen Seiten. Welche, steht im Feld `entry`.

Trifft das Holz schräg auf, passt ein breiter Schwalbenschwanz nicht mehr. Dann nennt die Meldung Breite und Länge, mit denen es geht. Die Flanken laufen gerade, nicht verjüngt.

### Längsstoß

Knopf „stoß“. Zwei Balken in einer Linie werden so verlängert, dass sie sich überdecken. Jeder behält die Hälfte der Überdeckung, der zweite liegt oben.

| Wert | Bedeutung |
|---|---|
| `kind` | `half_lap` = gerades Blatt (Vorgabe), `scarf` = schräges Blatt, `hooked` = Hakenblatt, `hooked_scarf` = schräges Hakenblatt |
| `length` | Blattlänge. Ohne Angabe die doppelte Höhe. |
| `clearance` | Luft vor beiden Enden (0) |
| `step` | Höhe der stumpfen Enden am schrägen Blatt und des Hakens. Ohne Angabe ein Sechstel der Balkenhöhe. |
| `face_clearance` | Luft zwischen den Flächen, die aufeinanderliegen (0) |
| `wedge` | Platz für Keile am Haken, in Richtung der Balken gemessen (0). Die Keile selbst werden keine Bauteile. |

Beispiel in einer neuen Zeichnung: zwei Pfetten 120 × 200, jede 3000 lang, Ende an Ende (Nr. 1 und 2).

<!-- frato: new -->
```
balken 0;3000;0 3000;3000;0 120x200 name=Pfette1
balken 3000;3000;0 6000;3000;0 120x200 name=Pfette2
stoß #1 #2
lösen 1
stoß #1 #2 art=hooked blattlänge=600
```

Das Programm lehnt Balken ab, die nicht in einer Linie liegen oder verschiedene Querschnitte haben, und eine Überdeckung, die länger als einer der Balken ist. Ein Stoß trägt weniger als ein ganzer Balken und gehört über oder nahe an ein Auflager. Das prüft das Programm nicht.

### Scherzapfen

Knopf „scherzapfen“. Zwei Balken treffen sich mit ihren Enden im Winkel, etwa an der Ecke eines Rahmens oder an einem First ohne Pfette. Der erste bekommt einen offenen Zapfen, der zweite einen Schlitz, der am Ende und an beiden Seiten offen ist. Beide werden bis zur Außenseite des anderen verlängert oder gekürzt.

| Wert | Bedeutung |
|---|---|
| `thickness` | Dicke des Zapfens. Ohne Angabe ein Drittel des Holzes, das beide gemeinsam haben, mit Wangen in ganzen Millimetern: bei 80 also 26 mit Wangen von 27. |
| `clearance` | Luft neben dem Zapfen und am Grund des Schlitzes (0) |

Beispiel in einer neuen Zeichnung: zwei Sparren 80 × 180, die sich oben treffen (Nr. 1 und 2).

<!-- frato: new -->
```
balken 0;0;0 3000;0;2000 80x180 name=Sparren1
balken 3000;0;2000 6000;0;0 80x180 name=Sparren2
scherzapfen #1 #2
```

Die Balken dürfen verschieden dick sein und seitlich versetzt liegen; der Zapfen steht in der Mitte des gemeinsamen Holzes. Ihre Seiten müssen parallel sein. Hatten die Hölzer dort schon einen Firstschnitt oder eigene Schnitte, tritt der Scherzapfen an deren Stelle, und eine Meldung sagt es. Den Bolzen oder Holznagel durch den Zapfen setzen `bolzen` oder `bohren`.

### Überblattung

Knopf „blatt“. Zwei sich kreuzende Balken klinken ineinander. `ratio` sagt, welchen Anteil der Überdeckung der erste verliert (0,5). `clearance` ist die Luft am Grund und an den Seiten (0), mit `side_clearance` haben die Seiten eine eigene.

Endet ein Balken am anderen, als T oder an einer Ecke, bleibt sein Ende, wie es gezeichnet ist. Mit `back_cut=0` endet er bündig mit der Außenseite des anderen: Das Programm verlängert oder kürzt ihn. Mit `back_cut=20` bleibt er 20 dahinter zurück, und das Blatt im anderen Balken hört dort auf. Ein Balken, der über den anderen hinausgeht, bleibt so lang, wie er ist.

Beispiel in einer neuen Zeichnung: ein Riegel und ein Pfosten, beide 120 × 160, die sich in der Mitte kreuzen (Nr. 1 und 2).

<!-- frato: new -->
```
balken 0;5000;0 3000;5000;0 120x160 name=Riegel
balken 1500;4500;0 @0;1000;0 120x160 name=Pfosten
blatt #1 #2
```

### Kerve und First

Siehe beim Binder. Die Kerve reicht von der Ferse bis dorthin, wo der Sitz aus dem Sparren läuft, höchstens aber bis zur anderen Seite der Pfette. Bei einem flachen Dach ist sie also so breit wie die Pfette und hat auf der anderen Seite eine zweite, niedrigere Schulter. `depth` ist die größte erlaubte Tiefe. Wird sie später tiefer, etwa weil ein Holz verschoben wird, bleibt die Verbindung bestehen und meldet das Problem.

### Fremdfeder

Knopf „fremdfeder“. Befehl `fremdfeder Platten`<!-- frato: pattern -->. Verbindet Platten, die in einer Ebene nebeneinander liegen, höchstens 20 mm auseinander. In jede Fuge kommt eine Feder als eigenes Holz, und beide Platten bekommen die Nut dafür. Beliebig viele Platten wählen; das Programm findet die Fugen.

| Angabe | Bedeutung |
|---|---|
| `width` | Breite der Feder, halb in jeder Platte (100) |
| `thickness` | Dicke der Feder (20) |
| `count` | Federn in jeder Fuge, 1 (Vorgabe) oder 2 |
| `position` | `middle` = in der Mitte (Vorgabe), `top` = an der Oberseite, `bottom` = an der Unterseite |
| `offset` | Abstand von dieser Seite (0); bei zwei Federn von beiden Seiten |
| `clearance` | Luft rings um die Feder (0) |
| `inset` | Abstand der Feder von beiden Enden der Fuge (0) |
| `material` | Material der Feder (Sperrholz) |

<!-- frato: new -->
```
platte 0;0;0 3000 1250 100
platte 0;1250;0 3000 1250 100
fremdfeder #1,#2 breite=80 dicke=27 clearance=1
```

Mit `position=top` liegt die Feder bündig in der Oberseite und wird zum **Deckbrett**. Bei stehenden Platten ist oben die Seite, zu der ihre Dicke wächst.

Die Nuten sind Ausklinkungen, die an der Feder hängen: Bekommt die Feder einen anderen Querschnitt oder wird sie bewegt, gehen sie mit. Wird eine Platte allein verschoben, bleibt die Feder liegen. Stoßen mehrere Platten an einer Ecke zusammen, läuft die Feder der längsten Fuge durch, und die anderen enden davor.

Neben der Nut soll mindestens die halbe Dicke der Feder an Holz stehen bleiben. Ist es weniger, sagt es eine Meldung, auch wenn die Platten später dünner oder die Feder dicker gemacht werden. Eine Feder, die so dick ist wie die Platten, lehnt das Programm ab. Ebenso eine Feder oder einen Stufenfalz, der durch eine Feder ginge, die schon in der Fuge liegt. Die Meldung nennt deren Verbindung und was hilft. Sollen Federn und Stufenfalze an einer Ecke zusammenkommen, zuerst die Federn legen und ihnen mit `inset` die halbe Breite des Falzes als Abstand von den Enden geben.

### Stufenfalz

Knopf „stufenfalz“. Befehl `stufenfalz Platten`<!-- frato: pattern -->. Verbindet Platten, die in einer Ebene nebeneinander liegen, höchstens 20 mm auseinander. Beide Platten wachsen über die Fuge und überdecken sich dort, jede mit einem Teil ihrer Dicke. Von zwei Platten liegt die zuerst gewählte oben. Das Programm findet die Fugen selbst.

| Angabe | Bedeutung |
|---|---|
| `width` | Breite der Überdeckung (50) |
| `depth` | Dicke des oberen Teils (ohne Angabe die Hälfte) |
| `clearance` | Fuge vor beiden Kanten (0) |
| `base` | Fuge zwischen dem oberen und dem unteren Teil (0) |
| `shift` | Versatz gegen die alte Fuge, zur unteren Platte hin (0), höchstens die halbe Breite |
| `swap` | `yes` = die zuerst gewählte Platte liegt unten |

<!-- frato: new -->
```
platte 0;0;0 3000 1250 100
platte 0;1250;0 3000 1250 100
stufenfalz #1,#2 breite=60 clearance=2
```

Die Platten sind danach um die halbe Überdeckung größer, auch in den Listen. Der Falz selbst besteht aus einer Aussparung in jeder Platte. Wird später eine Platte verschoben, gehen ihre Aussparungen mit, die der anderen bleiben. Für andere Maße den Falz mit Strg+Z zurücknehmen und neu schneiden.

Stoßen mehrere Platten an einer Ecke zusammen, läuft der Falz der längsten Fuge durch. In seiner Breite stoßen die anderen Platten stumpf aneinander.

### Gehrung

Der Knopf „first“ schneidet nicht nur Sparren, sondern jede Ecke aus zwei Hölzern auf Gehrung, zum Beispiel einen Rahmen. Der Schnitt halbiert den Winkel. Mit `gap` bleibt Luft dazwischen, jedes Holz gibt die Hälfte.

Beispiel in einer neuen Zeichnung: zwei Rahmenhölzer 100 × 120 mit 4 mm Luft.

<!-- frato: new -->
```
balken 0;0;0 900;0;0 100x120 name=Rahmen
balken 1000;60;0 1000;800;0 100x120 name=Rahmen
first #1 #2 gap=4
```

### Bohrung

Knopf „bohren“. Befehl `bohren Hölzer Anfang Richtung Durchmesser Tiefe`<!-- frato: pattern -->. Ein rundes Loch entlang einer Linie durch die Hölzer, zum Beispiel für einen Holznagel. Vorgabe 16 mm Durchmesser, ohne Tiefe durch alles. Die Richtung ist `x`, `y`, `z`, `-x` und so weiter oder `x;y;z`.

Die Bohrung gehört zu dem Holz, in dem sie anfängt, und bleibt darin an ihrer Stelle. Wird das Holz kürzer gesägt oder länger, breiter oder höher, kommt nur Holz dazu oder fällt weg, die Bohrungen wandern nicht. Eine Reihe bleibt also beisammen, und eine Bohrung durch zwei Hölzer trifft weiter beide. Neu gesucht wird nur, wo sie anfängt: Von einer Seite aus gebohrt, geht sie mit dieser Seite mit, vom Ende aus mit dem Ende. Sie bleibt so tief wie gebohrt. Blätter, Kerven und Aussparungen verschieben sie nicht.

Ist dort kein Holz mehr, bohrt sie nichts, und eine Meldung nennt sie. Kommt das Holz wieder, ist auch die Bohrung wieder da. Baut das Programm eine Wand, eine Decke oder ein Dach neu auf, sagt an Schwellen, Rähmen, Deckenbalken, Sparren und Latten der Bezug, womit eine Bohrung mitgeht (nächster Abschnitt). In den übrigen Hölzern, etwa in einem Ständer, zählt in der Länge das Maß von dem Ende, das beim Bohren näher war.

### Bezug

Schwellen, Rähme, Deckenbalken, Sparren und Latten werden mit der Wand, der Decke oder dem Dach neu gebaut. Der Bezug sagt, womit eine Bearbeitung daran dann mitgeht:

| Bezug | Bedeutung |
|---|---|
| „frei“ | Die Bearbeitung bleibt an ihrer Stelle im Haus. |
| „Holzende“ | Sie bleibt gleich weit vom äußeren Ende entfernt. |
| „Öffnung 1“, „Unterzug 2“, „Gaube 1“, „Stoß“ | Das Holz ist dort unterbrochen, und die Bearbeitung geht mit dieser Stelle mit. |

Das Wort steht in den Eigenschaften bei der Verbindung und lässt sich dort ändern. In der Befehlszeile heißt der Wert `bezug`: `frei`, `anfang` oder `ende`. Gemeint sind Anfang und Ende dieses Stücks; wozu das Ende gehört, findet das Programm selbst. Ein neuer Bezug verschiebt nichts.

<!-- frato: new -->
```
wand 0;0 6000;0
tür 1 2000 breite=1000
aussparen #1 seite=top stelle=1500 länge=60 tiefe=12
ändern 1 bezug=ende
tür öffnung=1 position=2300
```

Die Schwelle endet links von der Tür bei 2000. Die Aussparung beginnt bei 1500, also 500 vor der Tür, und gehört nach der vierten Zeile zu „Öffnung 1“. Rückt die Tür auf 2300, beginnt die Aussparung bei 1800. Mit `bezug=frei` bliebe sie bei 1500.

Ohne Angabe sind Bohrungen, Schrauben und Aussparungen mitten im Holz frei; mit `end` gemessene Aussparungen gehören zu diesem Ende. Eine Fase und eine Aussparung über das ganze Stück haben zwei Werte, `bezug_anfang` und `bezug_ende`. Wird später der Rest am Anfang oder am Ende einer Fase geändert, gehört diese Seite wieder zum Ende des Stücks. Wird eine Aussparung über das ganze Stück verlängert, bekommt auch sie die zwei Werte. Fällt die Öffnung oder die Gaube weg, bleibt die Bearbeitung liegen und ist frei.

Keinen Bezug haben Verbindungen und Bohrungen durch mehrere Hölzer, Bearbeitungen an anderen Hölzern und solche an einem Holz, das von Hand umgedreht ist. Dort fehlt die Zeile in den Eigenschaften. Reicht eine Bearbeitung gerade über das Stück hinaus und würde ein anderer Bezug das Holz anders schneiden, lehnt das Programm ihn ab; erst sind dann die Maße zu ändern. Eine Vorlage merkt sich keinen Bezug. Schnitte und Absätze am Ende gehen immer mit diesem Ende. Bei Bearbeitungen aus älteren Zeichnungen fehlt die Zeile in den Eigenschaften, bis ein Bezug mit `ändern` gesetzt ist.

## Verbindungsmittel

Knopf „bolzen“ (Gruppe „Bohren und verschrauben“). Befehl `bolzen`. Ein Bolzen, eine Schraube, ein Stabdübel, ein Holznagel, eine Gewindestange oder nur eine Bohrung geht durch alle Hölzer, die auf einer Linie liegen, jedes bekommt das passende Loch. Das Programm rechnet Länge, Unterlegscheiben und Mutter selbst aus und zählt alles in der Eisenteilliste mit.

Einen Punkt auf der Kopfseite angeben und entweder einen zweiten Punkt oder eine Richtung. Eine Achse wie `y` ist immer eine Richtung:

<!-- frato: drawing main -->
```
bolzen 0;-100;1000 y durchmesser=16
```

Das ist ein Bolzen M16 quer durch den Hängepfosten (Holz 4). Das Programm wählt die Länge 130 mm (100 mm Holz, zwei Unterlegscheiben 56 × 5, Mutter, ein Gewindegang). Die Eisenteilliste (Befehl `eisen`) nennt ihn: 1 Bolzen 16 × 130, 1 Mutter, 2 Unterlegscheiben.

Stören die Bolzen, Schrauben und Bleche im Bild, blendet `kleinteile` (Gruppe „Sicht“, unter „mehr“: „Verbindungsmittel ein und aus“) sie aus. Derselbe Befehl holt sie zurück. An der Zeichnung und an den Listen ändert das nichts.

| Wert | Bedeutung |
|---|---|
| `kind` | `bolt` Bolzen mit Mutter (Vorgabe), `screw` Holzschraube, `dowel` Stabdübel, `peg` Holznagel, `rod` Gewindestange, `bore` nur die Bohrung |
| `diameter` | Durchmesser. Ohne Angabe der aus den Einstellungen, ausgeliefert Bolzen 16, Schraube 8, Stabdübel 12. |
| `length` | Länge. Ohne Angabe passend zu den Hölzern, bei Bolzen und Gewindestangen für jeden Platz einer Reihe einzeln. |
| `count`, `spacing` | Anzahl in einer Reihe und Abstand. Ohne Abstand nimmt das Programm fünf Durchmesser, bei Schrauben ohne Vorbohrung zwölf. Das ersetzt keinen Nachweis. |
| `reihenrichtung` | Richtung der Reihe, etwa `z`. Ohne Angabe längs des ersten Holzes. |
| `rows`, `row_spacing` | Anzahl der Reihen und Abstand der Reihen |
| `washers` | Unterlegscheiben: `both`, `head`, `nut`, `none` |
| `head_depth`, `nut_depth` | Tiefe der Senkung für Kopf und Mutter |
| `slot_length` | Länge eines Langlochs insgesamt, von Rundung zu Rundung. Das Verbindungsmittel sitzt in seiner Mitte. |
| `slot_in` | Hölzer mit dem Langloch: `all` alle (Vorgabe), `head` das erste, am Kopf, `nut` das letzte, an der Mutter, `middle` die dazwischen |
| `slot_along` | Richtung des Langlochs. Ohne Angabe die der Reihe, also längs des ersten Holzes. |
| `plate`, `plate_width`, `plate_depth` | Stahlblech, das in Schlitze der Hölzer eingelassen ist: Dicke, Breite, Tiefe (siehe unten) |
| `plate_at` | Lage des Blechs: von der Holzseite, an der der Kopf sitzt, bis zur Mitte des Blechs. Ohne Angabe sitzt das Blech in der Mitte aller Hölzer, durch die das Verbindungsmittel geht. |
| `only_selected` | nur durch die gewählten Hölzer (ja oder nein) |

Die Durchmesser, die immer gelten sollen, einmal in den Einstellungen (Strg+,) auf der Seite „Zeichnen“ einstellen, oder mit `bolzenüblich bolzen=12 schraube=6`. Gewindestangen und Bohrungen richten sich nach dem Bolzen. Was schon sitzt, bleibt. Detailgruppen, Schraubpläne und Carports haben eigene Durchmesser.

Ohne Länge sucht das Programm eine übliche Schraube, die mit 6 Durchmessern im letzten Holz sitzt und nicht herauskommt. Gibt es keine, nimmt es die längste, die passt, wenn sie noch mit 4 Durchmessern sitzt, und sagt es in der Meldung. Das reicht nur gegen Abscheren, nicht gegen Herausziehen. Bei weniger setzt es keine. Es nennt jedes Mal eine übliche Schraube, die mit 6 Durchmessern hält, wenn es eine gibt. Eine selbst angegebene Länge gilt; ist es zu wenig Gewinde, steht auch das in der Meldung.

Ein Langloch lässt den Hölzern Platz, wenn sie schwinden oder sich setzen. `bolzen … durchmesser=16 langloch=60 slot_in=head`<!-- frato: pattern --> macht es im ersten Holz 17 breit und 60 lang, die übrigen Hölzer bekommen ihre runde Bohrung. Eine Senkung wird mit länger, damit die Scheibe mitwandern kann. Wo das Gewinde einer Schraube hält, bleibt das Loch rund, ebenso die Löcher im Stahlblech.

Reicht ein Langloch von einer Seite des Holzes zur anderen, sägt es das Holz durch. Das lehnt das Programm ab. Wird das Holz später schmaler, bleibt die Verbindung und meldet das Problem. Läuft ein Langloch nur an einer Kante hinaus oder gehen zwei in einer Reihe ineinander über, steht es in der Meldung.

Ein Stahlblech braucht von jedem Verbindungsmittel bis zu jedem Rand zwei Durchmesser. Ist es kleiner, nennt das Programm das Maß, das reicht. Geht ein Bolzen ganz am Blech vorbei, etwa weil der Pfosten neben dem Blech endet, steht das an der Verbindung und in der Prüfung.

Es ist immer ein einziges Blech für alle Hölzer. Was `plate_depth` heißt, hängt davon ab, wie sie sich treffen:

- **In einem Holz**, und wenn **zwei Hölzer in einer Flucht aneinanderstoßen**, ist es die Tiefe vom Ende des Holzes aus. Am Stoß wird das Blech mit `plate_depth=150` also 300 lang. Das gilt auch, wenn die Hölzer dort bis zu 10° abknicken.
- **Überall sonst**, etwa beim Pfosten auf der Schwelle, am First oder am Fuß eines Binders, ist `plate_depth` die Länge des ganzen Blechs und `plate_width` seine Breite. Ohne Angabe wird es so klein, wie die Bolzen es erlauben. Es liegt längs an einem der Hölzer, und jedes Holz bekommt genau den Schlitz, den dieses Blech braucht.

Beispiel in einer neuen Zeichnung: ein Pfosten auf einer Schwelle, je ein Bolzen in jedem Holz.

<!-- frato: new -->
```
balken -1000;0;0 1000;0;0 120x200
balken 50;10;200 50;10;1500 100x100 oben=-1;0;0
bolzen 0;-200;110 y reihenrichtung=z durchmesser=12 count=2 abstand=190 plate=8
eisen bleche.csv
```

Das Blech ist 240 × 50 × 8 groß und steckt 115 tief in der Schwelle und 125 tief im Pfosten. Der Bolzen in der Schwelle ist 150 lang, der im Pfosten 130.

In einer Zeichnung aus Alpha 0.4.0 oder früher behält ein Blech seine Form, bis die Verbindung geändert wird. Damals angegebene Maße rechnet das Programm dabei so um, dass das Blech gleich groß bleibt.

Schrauben bis 6 mm Durchmesser werden nicht vorgebohrt. Dickere bekommen ein Loch für den Schaft und ein engeres für das Gewinde. Bolzen und Gewindestangen bekommen ein Loch, das 1 mm weiter ist als sie, Stabdübel ein Loch in ihrer Größe. Mit `hole` und `thread_hole` lassen sich die Löcher selbst bestimmen, 0 heißt kein Loch.

<!-- frato: drawing main -->
```
schraube -1000;0;100 y durchmesser=8 länge=120 count=3 abstand=60
```

Das sind drei Holzschrauben 8 × 120 im Abstand 60.

Das Programm nimmt die Linie wörtlich: Es geht durch jedes Holz, auf das sie trifft. Ein in Faserrichtung durch den Hängepfosten gesetzter Stabdübel geht deshalb auch durch den Zerrbalken darunter. Ab drei Hölzern nennt die Meldung sie alle. Geht es durch mehr als fünf oder liegt mehr Luft als Holz dazwischen, sagt sie auch das. Dann mit `end` auch den Punkt angeben, wo es enden soll.

Seine Hölzer sucht ein Verbindungsmittel beim Setzen. Kommt später ein Holz oder ein Zapfen dazu, bekommt es nicht von selbst ein Loch. `kollision` meldet das und nennt die Zeile, mit der das Holz sein Loch bekommt, oder sagt, dass eins von beiden weichen muss. Auch ein Holz, durch das ein Stahlblech geht, wird genannt. Beispiel in einer neuen Zeichnung: ein Balken mit einem Bolzen, danach ein zweiter Balken daneben.

<!-- frato: new -->
```
balken 0;0;0 2600;0;0 120x200
bolzen 700;-30;100 y durchmesser=12
balken 0;120;0 2600;120;0 60x200
kollision
ändern 1 kind=bolt
kollision
bohren 1 300;-30;100 y 14
ändern 2 add=2
```

Die letzten zwei Zeilen zeigen es an einer Bohrung: Sie geht erst nur durch den ersten Balken, mit `add` und der Nummer des zweiten dann durch beide.

**Eine Reihe durch viele Hölzer**, etwa eine Bohrung für die Leitung durch alle Ständer einer Wand, gehört allen Hölzern zusammen. Wird eines gelöscht, oder braucht die Wand es nach einer Änderung nicht mehr, bleibt sie in den anderen, auf derselben Linie. Neue Ständer auf der Linie bohrt das Programm nicht von selbst: Eine Meldung nennt sie mit der Zeile, die sie dazunimmt, und `kollision` erinnert daran. Sind die Hölzer der Reihe selbst ausgewählt, bleibt es bei der Meldung. Auch wenn die Wand höher wird, bleibt die Reihe auf ihrer Höhe; muss sie doch mit ihren Hölzern mit, nennt eine Meldung die Millimeter. Ganz entfällt eine Verbindung erst, wenn der Rest keinen Sinn mehr hat, etwa ein Bolzen mit nur noch einem Holz, oder eine Schraube, deren Kopf oder Spitze in dem Holz saß, das wegfällt: Das Programm setzt sie nicht von selbst tiefer. Dann steht in der Meldung, in welchen Hölzern ihre Bohrungen und Schnitte fehlen.

### An jeder Kreuzung

Knopf „verschrauben“. Befehl `verschrauben Hölzer Art Durchmesser Länge`<!-- frato: pattern -->. Sparren und Pfetten zusammen wählen. Das Programm setzt an jede Stelle, wo sich zwei der gewählten Hölzer kreuzen, ein Verbindungsmittel, von oben durch beide. Die Länge rechnet es für jede Stelle aus.

Beispiel in einer neuen Zeichnung: zwei Pfetten 140 × 240, die eine auf einem Pfosten, und vier Sparren 80 × 200 darauf.

<!-- frato: new -->
```
balken 0;0;2250 x4200 140x240 name=Pfette
kopieren #1 @0;3000;0
balken 530;0;0 z2250 140x140 name=Pfosten
balken 140;-500;2490 y4140 80x200 name=Sparren
verteilen #4 0;0;0 1500;0;0 3 letzte=ja
verschrauben #1-7 bolzen 12
```

Die Meldung: „7 Bolzen wurden gesetzt: M12 × 480 mm. 1 Kreuzung bleibt frei: Für die Mutter ist kein Platz, dort sitzt #3 Pfosten.“ Der zweite Sparren liegt genau über dem Pfosten. Holzschrauben brauchen keine Mutter. Derselbe Befehl mit anderer Art füllt, was frei geblieben ist, und lässt die Bolzen in Ruhe:

```
verschrauben #1-7 holzschraube 8
eisen eisenteile.csv
```

Die Länge der Bolzen 1 bis 3 und 7 zusammen ändern. Alle Verbindungen müssen von derselben Art sein. Scheitert eine, bleibt alles wie zuvor.

```
ändern 1-3;7 länge=500
```

| Wert | Bedeutung |
|---|---|
| `art`, `durchmesser`, `länge` | wie beim Bolzen, ohne Angabe Bolzen in passender Länge, ausgeliefert M16 |
| `richtung` | `rechtwinklig` zum unteren Holz (Vorgabe) oder `lotrecht` |
| `unterlegscheiben` | wie beim Bolzen |
| `kopfsenkung`, `muttersenkung` | Tiefe der Senkung. Auf einem schrägen Sparren liegt der Kopf nicht flach, die Meldung nennt dann die Tiefe, die ihm einen Sitz gibt. |

Eine **Kreuzung** ist da, wo beide Hölzer weitergehen. Wo eines am anderen endet, wie ein Pfosten unter der Pfette, setzt der Befehl nichts, dort gehört eine Verbindung hin. Auf der Firstpfette bekommt jeder Sparren seine eigene Schraube, in der Mitte seiner Auflage, nicht in der Fuge zwischen beiden. Bleibt neben der Lochmitte weniger Holz als der Durchmesser, etwa bei steilen Sparren auf einer schmalen Firstpfette, setzt der Befehl dort keine und nennt die Sparren. Dann hilft eine breitere Pfette oder eine Lasche am First. Steht ein Pfosten zwischen zwei Zangen, geht ein Bolzen durch alle drei.

**Wenn sich das Dach ändert.** Wird das Dach länger, oder stehen die Sparren danach in einem anderen Abstand, wandern Schrauben, Bolzen und Bohrungen mit ihrer Kreuzung. Kommen Sparren dazu und waren vorher alle Kreuzungen auf der Pfette gleich verschraubt, setzt das Programm dort die gleichen Schrauben, und eine Meldung zählt sie. Das gilt auch für selbst gezeichnete Pfetten und Unterzüge. Wurde eine gelöscht, sind sie verschieden oder sitzen an den anderen Kreuzungen zwei statt einer, setzt es nichts: Die Meldung nennt dann die freien Kreuzungen mit der Zeile, die sie verschraubt. Bei Decken, Wänden, Treppen und Carports ist es ebenso.

**Was stehen bleibt.** Selbst gezeichnete Hölzer, etwa Zangen an den Sparren, gehen mit dem Dach nicht mit. Eine Meldung zählt sie auf, und der Knopf „Zeigen“ wählt sie aus. Liegt danach Luft zwischen Hölzern, die ein Bolzen vorher dicht zusammenhielt, steht auch das in den Meldungen, und `kollision` nennt es, bis es wieder passt.

**Zu nah am Rand.** `kollision` nennt Löcher und Senkungen, die seitlich aus dem Holz kommen, und solche, neben denen weniger Holz bleibt, als das Loch breit ist. Sitzt eine Schraube oder ein Bolzen näher als das Dreifache des Durchmessers am Rand, ist es ein Hinweis. Haben mindestens vier Kreuzungen auf einem Holz das gleiche Verbindungsmittel und andere keins, steht auch das dort, mit der Zeile zum Nachholen. Hölzer, die an der Kreuzung kein Holz dafür haben, nennt eine eigene Warnung. Das gilt auch für Sparren auf einem Rähm. Fehlt einem neuen Sparren die Kerve seiner Nachbarn, sie vor dem Verschrauben schneiden.

**Doppeltes Rähm.** Die Schraubenspitze darf in ein zweites Holz reichen, wenn es an der Schraube dicht am ersten liegt. Das ändert nur die Warnung vor einer überstehenden Spitze, nicht die Berechnung des haltenden Gewindes.

**Kopieren und verteilen.** Ein Sparren nimmt nicht nur seine Kerven mit, sondern auch seine Bolzen, wenn unter der Kopie die Pfette genauso liegt.

**Eisenteilliste.** Knopf „eisen“ (Reiter „Auswerten“, Gruppe „Listen“), Befehl `eisen Datei.csv`<!-- frato: pattern -->. Sie zählt Bolzen, Schrauben, Holznägel, Stabdübel, Gewindestangen, Muttern, Scheiben, Stahlbleche, Balkenschuhe und Winkel nach Größe. Bei den Blechteilen steht das Gewicht dabei, ohne Abzug der Löcher. Bolzen, Stangen und Muttern stehen als `M12` darin, mit ihren Scheiben. Bohrungen zählen nicht als Eisenteile. Kaufteile stehen mit Name, Maß und Bauteilnummer in der Liste, außer sie sind schon in der Fensterliste enthalten.

## Balkenschuhe und Winkel

Beide sind aus Blech gekantet und sitzen außen am Holz. Sie gehören zu zwei Hölzern und gehen mit, wenn diese geschoben, gedreht, verlängert, geteilt, kopiert oder im Querschnitt geändert werden. Sie stehen in der Eisenteilliste mit Maßen und Gewicht, sind in der Ansicht zu sehen und gehen mit nach IFC und STEP.

**Wie viel ein Balkenschuh oder Winkel trägt, sagt das Programm nicht.** Das steht in den Unterlagen des Herstellers. Von dort kommt auch, wie viele Nägel hineingehören. Die Maße hier sind Vorgaben zum Zeichnen und kein Produkt.

### Balkenschuh

Knopf „balkenschuh“. Erst das Holz, das eingehängt wird, dann das tragende. Das tragende darf auch eine Platte oder eine Wandfläche sein.

| Wert | Bedeutung |
|---|---|
| `width` | Breite innen. Ohne Angabe die des Holzes |
| `height` | Höhe der Seiten. Ohne Angabe drei Viertel des Holzes, auf ganze 10 mm, mindestens 90, aber nie mehr als das Holz. Erlaubt sind 30 bis zur Höhe des Holzes |
| `depth` | Tiefe des Bodens (80), 30 bis 200 |
| `flange` | Breite eines Flansches (40, nach innen bei schmalen Hölzern weniger), 10 bis 200 |
| `sheet` | Blechdicke (2), 0,5 bis 6 |
| `flanges` | `outside` = Flansche nach außen (Vorgabe), `inside` = nach innen, hinter das Balkenende, wo daneben kein Platz ist |
| `let_in` | mit `ja` ist der Boden in die Unterseite eingelassen. Sonst schneidet ein Balkenschuh nichts |
| `nails_host`, `nails_guest` | Nägel im tragenden und im eingehängten Holz. Ohne Angabe steht in der Liste „Nägel nach Angabe des Herstellers“ |

Beispiel in einer neuen Zeichnung: ein Wechsel (Nr. 1) und ein Stichbalken (Nr. 2), der an seiner Seite endet.

<!-- frato: new -->
```
balken 0;1000;0 4000;1000;0 120x240 name=Wechsel
balken 1800;-1500;0 @0;2500;0 80x240 name=Stichbalken
balkenschuh #2 #1
ändern 1 nails_host=12 nails_guest=6
```

Der Balkenschuh ist innen 80 breit und 180 hoch. Für viele Stellen auf einmal alle Hölzer wählen und den Befehl ohne Paar aufrufen. Kommt ein Holz schräg an, wird der Balkenschuh bis 45° mitgekantet, der Winkel steht in der Liste. In der Höhe muss das Holz rechtwinklig auf die Fläche treffen, sonst lehnt das Programm ab.

**Flansche nach innen** stehen zwischen dem Balkenende und dem tragenden Holz und brauchen dort die Dicke des Blechs. Gekürzt wird das Holz dafür nicht: es um die Blechdicke (Vorgabe 2 mm) kürzer sägen oder sein Ende selbst zurückziehen. Das gilt auch in einer Decke, dort zählt eine Meldung diese Enden.

Wird ein eingehängtes Holz auf die Seite gedreht, dreht sich der Balkenschuh mit. Zeigt sein Boden dann nicht mehr nach unten, trägt er nicht. Das Programm sagt es bei der Änderung und in der Prüfung. Den Balkenschuh dann löschen und neu setzen.

Bei einer Decke mit `joint=hanger` setzt das Programm die Balkenschuhe selbst, siehe [decken.md](decken.md).

### Winkel

Knopf „winkel“. Erst das Holz, das gehalten wird, dann das andere. Der Winkel sitzt in der Ecke, wo zwei Flächen der beiden rechtwinklig aufeinandertreffen.

| Wert | Bedeutung |
|---|---|
| `side` | die Seite des gehaltenen Holzes: `top`, `bottom`, `front`, `back`, `start` oder `end`. Ohne Angabe die, an der beide Schenkel am meisten Holz haben |
| `leg_guest`, `leg_host` | Schenkel am gehaltenen und am anderen Holz (90 und 90) |
| `width` | Breite (65) |
| `sheet` | Blechdicke (2,5) |
| `count`, `spacing` | Anzahl die Ecke entlang (1) und Abstand der Mitten. Ohne Abstand sind sie gleichmäßig verteilt |
| `offset` | verschoben die Ecke entlang (0) |
| `both` | mit `ja` auch auf der Gegenseite |
| `nails` | Nägel je Winkel |

In derselben Zeichnung ein Pfosten (Nr. 4) auf einer Schwelle (Nr. 3), mit einem Winkel auf jeder Seite. Danach bekommt der Balkenschuh einen Preis, und beide stehen in der Liste:

```
balken 6000;0;0 9000;0;0 100x100 name=Schwelle
balken 7000;0;100 @0;0;2000 100x100 name=Pfosten
winkel #4 #3 both=ja
materialzeile "Balkenschuh 80 x 180" density=7850 price=4 unit=stück
eisen eisenteile.csv
```

Für den Preis sucht das Programm in der [Materialliste](materialien.md) eine Zeile, die so heißt wie das Teil mit seinen Maßen, und sonst eine, die nur „Balkenschuh“ oder „Winkelverbinder“ heißt. Der Preis muss je Stück gelten.

**Was nicht mehr passt,** steht an der Verbindung und in der Prüfung: Das Holz endet vor der Fläche, es ist breiter als der Balkenschuh, die Flächen stehen nicht mehr rechtwinklig, oder ein Flansch oder Schenkel liegt zu weniger als drei Vierteln an. Sitzen Winkel auf beiden Seiten und eine Seite verliert ihr Holz, etwa weil die Schwelle geteilt wird, bleibt der andere Winkel. Eine Meldung nennt den, der fehlt. `kollision` nennt außerdem ein anderes Holz, das im Blech steckt.

## Verbindungen ändern und lösen

Genau ein Holz wählen. In den Eigenschaften steht unter „Verbindungen“ jede Verbindung des Holzes mit Nummer, Art, den Werten, dem Schalter „Aktiv“ und einem Knopf „Löschen“ (auch Entf).

- Einen **Wert ändern:** Ihn in das Feld schreiben und bestätigen. Dasselbe macht der Befehl `ändern`. Allein getippt fragt er nach der Verbindung und dann nach ihren Werten. Die Tabulatortaste geht zum nächsten Wert, Enter auf dem leeren Feld ist fertig. In einer Zeile steht zuerst die Nummer der Verbindung und dann, was sich ändert:

  <!-- frato: drawing main -->
  ```
  ändern 6 thickness=50 length=70
  ```

- Eine Verbindung **ausschalten:** „Aktiv“ abwählen, oder `ändern 6 aktiv=nein`<!-- frato: pattern -->. Die Werte bleiben. Das Holz ist dann so, als gäbe es die Verbindung nicht.
- Eine Verbindung **lösen:** „Löschen“ oder `lösen 6`<!-- frato: pattern -->. Die Balken bleiben, nur ohne die Bearbeitung.
- **Mehrere** auf einmal lösen: `lösen 97-104;110`<!-- frato: pattern --> nimmt die Verbindungen 97 bis 104 und 110 weg. `lösen Dach 1 art=screw`<!-- frato: pattern --> löst alle Holzschrauben zwischen den Hölzern von Dach 1, ebenso `bolt`, `rod`, `peg` und `dowel`. Es ist ein Schritt für „Rückgängig“, und die Antwort sagt, wie viele es waren.

Hat eine Verbindung ein Problem, steht es in Worten unter ihr, zum Beispiel „Die Kerve ist 86,7 mm tief, erlaubt sind 60,0 mm.“. Bei einer Änderung der Hölzer, die die Verbindung braucht, rechnet das Programm sie neu aus.

## Vorgaben

Oft gleiche Zapfen oder Sparrenquerschnitte lassen sich als Werte unter einem Namen merken. Eine Vorgabe gehört zur Zeichnung und kann für diese Befehle gelten: Balken, Platte, Stirnschnitt, Zapfen, Versatz, Schwalbenschwanz, Längsstoß, Scherzapfen, Überblattung, Kerve, Ausklinkung, Bohrung, Kopfband, Balkenschuh, Winkel, Bolzen, Wand, Öffnung in der Wand, Ständerwerk, Dach, Hölzer des Daches, Fenster mit seinem Einbau.

1. Knopf „vorgabe“ (Reiter „Verbinden“). Die Befehlszeile fragt, wofür („Wofür“), nach dem Namen und dann nach den Werten dieses Befehls. Was offen bleibt, bleibt auch in der Vorgabe offen. In einer Zeile geht es auch:

   ```
   vorgabe zapfen "Zapfen 60" thickness=60 length=60
   ```

2. Später wird beim Befehl `preset="Name"` angegeben. Selbst Angegebenes geht vor, dann kommt die Vorgabe, dann `like`, dann die Grundeinstellung.

Der Hängepfosten hat schon einen Zapfen (Verbindung 6). Zuerst diesen lösen, dann setzt die Vorgabe einen neuen:

```
lösen 6
zapfen #4 #1 vorgabe="Zapfen 60"
vorgabenaus vorgaben.json
vergessen zapfen "Zapfen 60"
vorgabenein vorgaben.json
```

**Was wo gilt:** Eine Vorgabe gilt in der Zeichnung, in der sie gemerkt wurde, und geht mit ihr zum Kollegen. In eine andere Zeichnung kommt sie mit einer Datei: `vorgabenaus` schreibt alle Vorgaben, `vorgabenein` liest sie dort ein. Eine gleichen Namens wird dabei ersetzt, und eine Meldung nennt sie. Immer gebrauchte Vorgaben in der Zeichnung merken, die als Vorlage für neue Zeichnungen eingestellt ist. [Eigene Listen](listen.md) gelten dagegen für alle Zeichnungen auf dem Rechner. Eine [Materialzeile](materialien.md) gilt in ihrer Zeichnung, bis sie mit `materialmerken` für alle gemerkt wird.

Eine Vorgabe ist ein Satz Werte und keine Verknüpfung. Was damit angelegt wurde, behält seine Werte, auch wenn die Vorgabe geändert oder gelöscht wird. „vergessen“ löscht eine Vorgabe. Eine Vorgabe gleichen Namens ersetzt die alte, und eine Meldung sagt es.
