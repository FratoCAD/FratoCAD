use std::collections::HashMap;
use std::sync::LazyLock;

use frato_command::{CommandSpec, Language, ParamKind};

use super::value::names_choices;

/// The letters in lower case and with `ß` as `ss`. An umlaut is written out, or it loses its dots.
fn letters(text: &str, written_out: bool) -> impl Iterator<Item = char> + '_ {
    let lower = text.chars().flat_map(char::to_lowercase);
    lower.flat_map(move |c| {
        let (first, second) = match c {
            'ä' => ('a', written_out.then_some('e')),
            'ö' => ('o', written_out.then_some('e')),
            'ü' => ('u', written_out.then_some('e')),
            'ß' => ('s', Some('s')),
            other => (other, None),
        };
        std::iter::once(first).chain(second)
    })
}

/// Lower case, with `ä`, `ö`, `ü` and `ß` written out, so that `loeschen` finds `löschen`.
pub fn fold(text: &str) -> String {
    letters(text, true).collect()
}

/// Without the hyphens behind letters, so that `uwert` is `U-Wert`. The minus of `l-625` stays.
pub(super) fn unhyphened(text: &str) -> String {
    let mut before = None;
    let mut rest = text.chars().peekable();
    let mut joined = String::with_capacity(text.len());
    while let Some(c) = rest.next() {
        let is_inside = before.is_some_and(char::is_alphabetic)
            && rest.peek().is_none_or(|next| next.is_alphabetic());
        if c != '-' || !is_inside {
            joined.push(c);
        }
        before = Some(c);
    }
    joined
}

/// Whether the word begins with what was typed, with the umlauts written out or with their dots left
/// off, so that `loeschen` and `loschen` both find `löschen`, and with or without its hyphens.
pub fn matches_start(word: &str, typed: &str) -> bool {
    let (word, typed) = (&unhyphened(word), &unhyphened(typed));
    [true, false].into_iter().any(|written_out| {
        let mut word = letters(word, written_out);
        letters(typed, written_out).all(|c| word.next() == Some(c))
    })
}

/// Like [`matches_start`], for the whole word.
pub fn same(word: &str, typed: &str) -> bool {
    let (word, typed) = (&unhyphened(word), &unhyphened(typed));
    let mut spellings = [true, false].into_iter();
    spellings.any(|written_out| letters(word, written_out).eq(letters(typed, written_out)))
}

/// Words that people type for a command besides its own, which stands on the button. A word that a
/// command has itself wins. The views belong to the program around the window.
///
/// Whoever says `tür` has said the kind of opening as well: such a word stands for the command
/// and one of its values.
///
/// No word begins with `j` and none is `holz` alone: the key J would wait for the rest of the word, and
/// `Holz 12` is the timber with that number.
pub const FURTHER: &[(&str, &str)] = &[
    ("beschriftung", "view.labels"),
    ("anfasen", "joint.chamfer"),
    ("kante brechen", "joint.chamfer"),
    ("kanten brechen", "joint.chamfer"),
    ("break edges", "joint.chamfer"),
    ("nut und feder", "joint.tongue"),
    ("tongue and groove", "joint.tongue"),
    ("eckverbindung", "joint.half_lap"),
    ("ecküberblattung", "joint.half_lap"),
    ("corner joint", "joint.half_lap"),
    ("stoßen", "joint.splice"),
    ("umlegen", "modify.roll"),
    ("roll", "modify.roll"),
    ("wenden", "modify.roll angle=180"),
    ("turn over", "modify.roll angle=180"),
    ("bis zur fläche", "modify.reach"),
    ("up to face", "modify.reach"),
    ("steghölzer", "beam.create name=Stegholz"),
    ("blocking", "beam.create name=Blocking"),
    ("pinsel", "edit.inherit"),
    ("eigenschaften übernehmen", "edit.inherit"),
    ("format painter", "edit.inherit"),
    ("match properties", "edit.inherit"),
    ("etikett", "view.labels"),
    ("sticker", "view.labels"),
    ("formel", "list.layout"),
    ("formula", "list.layout"),
    ("binder", "assembly.create name=Binder"),
    ("truss", "assembly.create name=Truss"),
    ("nummernkreis", "list.assign"),
    ("number range", "list.assign"),
    ("füllen", "field.set"),
    ("fill", "field.set"),
    ("bohrungen", "joint.drill"),
    ("bores", "joint.drill"),
    ("obj", "file.export_mesh"),
    ("label parts", "view.labels"),
    ("namensliste einlesen", "file.import_names"),
    ("read names", "file.import_names"),
    ("rückgängig", "edit.undo"),
    ("wiederherstellen", "edit.redo"),
    ("wiederholen", "edit.redo"),
    ("entfernen", "edit.delete"),
    ("remove", "edit.delete"),
    ("erase", "edit.delete"),
    ("auswählen", "edit.select"),
    ("nach attribut", "window.attributes"),
    ("by attribute", "window.attributes"),
    ("wählen nach attribut", "window.attributes"),
    ("wählen nach eigenschaften", "window.attributes"),
    ("nach eigenschaften", "window.attributes"),
    ("select by attribute", "window.attributes"),
    ("select by properties", "window.attributes"),
    ("by properties", "window.attributes"),
    ("markieren", "edit.select"),
    ("alles wählen", "edit.select mode=all"),
    ("alles auswählen", "edit.select mode=all"),
    ("select all", "edit.select mode=all"),
    ("nichts wählen", "edit.select mode=none"),
    ("auswahl aufheben", "edit.select mode=none"),
    ("select none", "edit.select mode=none"),
    ("vorige auswahl", "edit.select mode=last"),
    ("letzte auswahl", "edit.select mode=last"),
    ("last selection", "edit.select mode=last"),
    ("sichern", "file.save"),
    ("speichern unter", "window.save_as"),
    ("sichern unter", "window.save_as"),
    ("save as", "window.save_as"),
    ("laden", "file.open"),
    ("load", "file.open"),
    ("hilfe", "window.palette"),
    ("help", "window.palette"),
    ("verstecken", "window.hide"),
    ("verbergen", "window.hide"),
    ("isolieren", "window.isolate"),
    ("alles zeigen", "window.show_all"),
    ("show all", "window.show_all"),
    // The names of the lists: whoever types what stands on a tab wants to see it.
    ("hölzer", "window.list tab=elements"),
    // What these were called before; whoever learned them, and what was written with them, goes on.
    ("tabellen", "window.lists"),
    ("tables", "window.lists"),
    ("gruppendaten", "assembly.edit"),
    ("baugruppen angleichen", "assembly.alike"),
    ("containerblock", "assembly.alike"),
    ("update copies", "assembly.alike"),
    ("gruppeganz", "assembly.select"),
    ("wholegroup", "assembly.select"),
    ("gruppennummern", "assembly.number"),
    ("elementnummern", "assembly.number"),
    ("element numbers", "assembly.number"),
    ("montagereihenfolge", "assembly.number renumber=yes"),
    ("montagefolge", "assembly.number renumber=yes"),
    ("order of erection", "assembly.number renumber=yes"),
    ("groupnumbers", "assembly.number"),
    ("gruppenliste", "list.assemblies"),
    ("stücklisten", "window.list tab=parts"),
    ("part lists", "window.list tab=parts"),
    ("gliederung", "window.list tab=structure"),
    ("structure", "window.list tab=structure"),
    ("baugruppen", "window.list tab=assemblies"),
    ("assemblies", "window.list tab=assemblies"),
    ("konstruktionen", "window.list tab=walls"),
    ("constructions", "window.list tab=walls"),
    ("detailgruppen", "window.list tab=details"),
    ("detail groups", "window.list tab=details"),
    ("ansichten", "window.list tab=views"),
    ("views", "window.list tab=views"),
    ("hilfen", "window.list tab=aids"),
    ("aids", "window.list tab=aids"),
    ("namen", "window.list tab=names"),
    ("names", "window.list tab=names"),
    ("funde", "window.list tab=findings"),
    ("findings", "window.list tab=findings"),
    ("kantholz", "beam.create"),
    ("stahlbalken", "beam.steel"),
    ("doppel-t-träger", "beam.steel"),
    ("i-beam", "beam.steel"),
    ("timber", "beam.create"),
    // The usual names of single timbers: the word makes a beam of that name.
    ("pfosten", "beam.create name=Pfosten"),
    ("post", "beam.create name=Post"),
    ("stütze", "beam.create name=Stütze"),
    ("column", "beam.create name=Column"),
    ("pfette", "beam.create name=Pfette"),
    ("purlin", "beam.create name=Purlin"),
    ("fußpfette", "beam.create name=Fußpfette"),
    ("mittelpfette", "beam.create name=Mittelpfette"),
    ("firstpfette", "beam.create name=Firstpfette"),
    ("ridge purlin", "beam.create name=Ridge purlin"),
    ("schwelle", "beam.create name=Schwelle"),
    ("sill", "beam.create name=Sill"),
    ("rähm", "beam.create name=Rähm"),
    ("top plate", "beam.create name=Top plate"),
    ("riegel", "beam.create name=Riegel"),
    ("nogging", "beam.create name=Nogging"),
    ("zange", "beam.create name=Zange"),
    ("paired ties", "beam.create name=Zange"),
    ("kehlbalken", "beam.create name=Kehlbalken"),
    ("collar tie", "beam.create name=Collar tie"),
    ("ständer", "beam.create name=Ständer"),
    ("stud", "beam.create name=Stud"),
    ("stiel", "beam.create name=Stiel"),
    ("verschieben", "modify.move"),
    ("bewegen", "modify.move"),
    ("duplizieren", "modify.copy"),
    ("duplicate", "modify.copy"),
    ("rotieren", "modify.rotate"),
    ("teilen", "modify.split"),
    ("trennen", "modify.split"),
    ("verlängern", "modify.length"),
    ("kürzen", "modify.length"),
    ("extend", "modify.length"),
    ("shorten", "modify.length"),
    ("holzmaße", "modify.section"),
    ("dicke", "modify.section"),
    ("thickness", "modify.section"),
    ("dehnen", "modify.stretch"),
    ("verbreitern", "modify.stretch"),
    ("widen", "modify.stretch"),
    ("stirnschnitt", "joint.end_cut"),
    ("abschneiden", "joint.plane_cut"),
    ("ausklinkung", "joint.notch"),
    ("aussparung", "joint.recess"),
    ("balkenkopf", "joint.head"),
    ("sparrenkopf", "joint.head"),
    ("pfettenkopf", "joint.head"),
    ("karnies", "joint.head"),
    ("ogee", "joint.head"),
    ("nut", "joint.recess"),
    ("fase", "joint.chamfer"),
    ("abfasen", "joint.chamfer"),
    ("abrunden", "joint.edge_profile"),
    ("hohlkehle", "joint.edge_profile"),
    ("kante runden", "joint.edge_profile"),
    ("round over", "joint.edge_profile"),
    ("cove", "joint.edge_profile"),
    ("groove", "joint.recess"),
    ("anpassung", "joint.trim"),
    ("zapfenloch", "joint.tenon"),
    ("schwalbenschwanz", "joint.dovetail"),
    ("längsstoß", "joint.splice"),
    ("gerades blatt", "joint.splice kind=half_lap"),
    ("schräges blatt", "joint.splice kind=scarf"),
    ("scarf", "joint.splice kind=scarf"),
    ("hakenblatt", "joint.splice kind=hooked"),
    ("hooked lap", "joint.splice kind=hooked"),
    ("schräges hakenblatt", "joint.splice kind=hooked_scarf"),
    ("hooked scarf", "joint.splice kind=hooked_scarf"),
    ("stirnversatz", "joint.step kind=toe"),
    ("fersenversatz", "joint.step kind=heel"),
    ("doppelter versatz", "joint.step kind=double"),
    ("überblattung", "joint.half_lap"),
    ("eckblatt", "joint.half_lap"),
    ("corner lap", "joint.half_lap"),
    ("klaue", "joint.birdsmouth"),
    ("falz", "joint.rebate"),
    ("falzen", "joint.rebate"),
    ("shiplap", "joint.rebate"),
    ("feder", "joint.tongue"),
    ("deckbrett", "joint.tongue"),
    ("loose tongue", "joint.tongue"),
    ("spline", "joint.tongue"),
    ("cover strip", "joint.tongue"),
    ("rundzapfen", "joint.tenon"),
    ("abgestirnter zapfen", "joint.tenon tenon_direction=flat"),
    ("verstiften", "joint.pegs"),
    ("ziehnagel", "joint.pegs"),
    ("treenail", "joint.pegs"),
    ("kopfbänder", "joint.brace"),
    ("strebe", "joint.brace"),
    ("verstrebung", "joint.brace"),
    ("knee brace", "joint.brace"),
    ("strut", "joint.brace"),
    ("bohrung", "joint.drill"),
    ("loch", "joint.drill"),
    ("drill", "joint.drill"),
    ("bolt", "fastener.create kind=bolt"),
    ("schraube", "fastener.create kind=screw"),
    ("holzschraube", "fastener.create kind=screw"),
    ("screw", "fastener.create kind=screw"),
    ("stabdübel", "fastener.create kind=dowel"),
    ("holznagel", "fastener.create kind=peg"),
    ("dowel", "fastener.create kind=dowel"),
    ("peg", "fastener.create kind=peg"),
    ("gewindestange", "fastener.create kind=rod"),
    ("threaded rod", "fastener.create kind=rod"),
    ("langloch", "fastener.create"),
    ("slotted hole", "fastener.create"),
    ("verbolzen", "fastener.crossings kind=bolt"),
    ("balkenträger", "joint.hanger"),
    ("stahlschuh", "joint.hanger"),
    ("einhängen", "joint.hanger"),
    ("winkeleisen", "joint.bracket"),
    ("blechwinkel", "joint.bracket"),
    ("angle plate", "joint.bracket"),
    ("nummerieren", "list.number"),
    ("stückliste", "list.export"),
    ("produktionsliste", "list.export layout=production"),
    ("bestellliste", "list.export layout=order"),
    ("order list", "list.export layout=order"),
    ("plattenliste", "list.export layout=sheets"),
    ("panel list", "list.export layout=sheets"),
    ("elementliste", "list.export layout=elements"),
    ("element list", "list.export layout=elements"),
    ("verladeliste", "list.export layout=loads"),
    ("load list", "list.export layout=loads"),
    ("verladeplan", "load.plan"),
    ("ladeplan", "load.plan"),
    ("transportplan", "load.plan"),
    ("transport", "load.plan"),
    ("ladung", "load.plan"),
    ("lkw", "load.plan"),
    ("lorry", "load.plan"),
    ("truck", "load.plan"),
    ("raumliste", "list.export layout=rooms"),
    ("room list", "list.export layout=rooms"),
    ("raumbuch", "list.export layout=rooms"),
    ("zuschnittplan", "list.cutting"),
    ("plattenplan", "list.boards"),
    ("ganze platten", "list.boards"),
    ("platten bestellen", "list.boards"),
    ("board plan", "list.boards"),
    ("dämmung bestellen", "list.insulation"),
    ("dämmstoffliste", "list.insulation"),
    ("folienliste", "list.insulation"),
    ("insulation list", "list.insulation"),
    ("membranes", "list.insulation"),
    ("liste nach elementen", "list.export by_element=yes"),
    ("list by elements", "list.export by_element=yes"),
    ("liste nach baugruppen", "list.export by_assembly=yes"),
    ("list by assemblies", "list.export by_assembly=yes"),
    ("kollisionen", "model.check"),
    ("außenwand", "wall.create build_up=outer"),
    ("outer wall", "wall.create build_up=outer"),
    ("innenwand", "wall.create build_up=inner"),
    ("inner wall", "wall.create build_up=inner"),
    ("giebelwand", "wall.above"),
    ("gable wall", "wall.above"),
    ("stockwerk", "storey.name"),
    ("fensteröffnung", "wall.opening kind=window"),
    ("window opening", "wall.opening kind=window"),
    ("fenster alle", "windows.create all=yes"),
    ("alle fenster", "windows.create all=yes"),
    ("window all", "windows.create all=yes"),
    ("all windows", "windows.create all=yes"),
    ("tür alle", "windows.create all_doors=yes"),
    ("türen alle", "windows.create all_doors=yes"),
    ("alle türen", "windows.create all_doors=yes"),
    ("door all", "windows.create all_doors=yes"),
    ("all doors", "windows.create all_doors=yes"),
    ("fenster entfernen", "windows.delete"),
    ("tür entfernen", "windows.delete"),
    ("remove window", "windows.delete"),
    ("remove door", "windows.delete"),
    ("fensterbank", "windows.outside"),
    ("rollladen", "windows.fit"),
    ("sprossen", "windows.edit"),
    ("glazing bars", "windows.edit"),
    ("schiebefenster", "windows.create opens=slide"),
    ("sliding window", "windows.create opens=slide"),
    ("schiebetür", "windows.edit opens=slide"),
    ("sliding door", "windows.edit opens=slide"),
    ("hebeschiebetür", "windows.edit opens=lift_slide"),
    ("terrassentür", "windows.edit"),
    ("terrace door", "windows.edit"),
    ("stulpfenster", "windows.edit"),
    ("sicherheitsglas", "windows.edit safety=yes"),
    ("safety glass", "windows.edit safety=yes"),
    ("shutter", "windows.fit"),
    ("tür", "wall.opening kind=door"),
    ("door", "wall.opening kind=door"),
    ("treppenloch", "floor.opening kind=stairs"),
    ("treppenöffnung", "floor.opening kind=stairs"),
    ("stairwell", "floor.opening kind=stairs"),
    ("schornstein", "floor.opening kind=chimney"),
    ("kamin", "floor.opening kind=chimney"),
    ("chimney", "floor.opening kind=chimney"),
    ("deckenöffnung", "floor.opening"),
    ("deckenträger", "floor.girder"),
    ("deckengleicher unterzug", "floor.girder place=flush"),
    ("flush girder", "floor.girder place=flush"),
    ("stiege", "stair.create"),
    ("stairs", "stair.create"),
    ("wangentreppe", "stair.create"),
    ("offene treppe", "stair.create risers=no"),
    ("open stair", "stair.create risers=no"),
    ("aufgesattelte treppe", "stair.create strings=cut"),
    ("cut stair", "stair.create strings=cut"),
    ("l-treppe", "stair.create form=quarter_landing"),
    ("l-stair", "stair.create form=quarter_landing"),
    ("u-treppe", "stair.create form=half_landing"),
    ("u-stair", "stair.create form=half_landing"),
    ("geländer", "stair.parts railing=both"),
    ("railing", "stair.parts railing=both"),
    ("geländer links", "stair.parts railing=left"),
    ("railing left", "stair.parts railing=left"),
    ("geländer rechts", "stair.parts railing=right"),
    ("railing right", "stair.parts railing=right"),
    ("absturzsicherung", "railing.create"),
    ("brüstung", "railing.create"),
    ("brüstungsgeländer", "railing.create"),
    ("balkongeländer", "railing.create"),
    ("galerie", "railing.create"),
    ("galeriegeländer", "railing.create"),
    ("terrassengeländer", "railing.create"),
    ("geländer treppenloch", "railing.create"),
    ("balustrade", "railing.create"),
    ("balcony railing", "railing.create"),
    ("gallery", "railing.create"),
    ("railing stairwell", "railing.create"),
    ("gewendelte treppe", "stair.create form=quarter_winding"),
    (
        "viertelgewendelte treppe",
        "stair.create form=quarter_winding",
    ),
    ("winding stair", "stair.create form=quarter_winding"),
    ("halbgewendelte treppe", "stair.create form=half_winding"),
    ("half winding stair", "stair.create form=half_winding"),
    ("vordach", "canopy.create stand=wall"),
    ("terrassendach", "canopy.create stand=wall"),
    ("terrassenüberdachung", "canopy.create stand=wall"),
    ("terrace roof", "canopy.create stand=wall"),
    ("porch roof", "canopy.create stand=wall"),
    ("überdachung", "canopy.create"),
    ("pultdach auf pfosten", "canopy.create"),
    ("canopy", "canopy.create"),
    ("dachfenster", "roof.opening kind=window"),
    ("dachflächenfenster", "roof.opening kind=window"),
    ("roof window", "roof.opening kind=window"),
    ("skylight", "roof.opening kind=window"),
    ("dachöffnung", "roof.opening"),
    ("schleppgaube", "roof.dormer kind=shed"),
    ("satteldachgaube", "roof.dormer kind=gable"),
    ("giebelgaube", "roof.dormer kind=gable"),
    ("walmgaube", "roof.dormer kind=hip"),
    ("walmdachgaube", "roof.dormer kind=hip"),
    ("dachgaube", "roof.dormer"),
    ("shed dormer", "roof.dormer kind=shed"),
    ("gable dormer", "roof.dormer kind=gable"),
    ("gabled dormer", "roof.dormer kind=gable"),
    ("hip dormer", "roof.dormer kind=hip"),
    ("hipped dormer", "roof.dormer kind=hip"),
    ("dachlattung", "roof.layers"),
    ("dachschalung", "roof.layers"),
    ("ziegeldach", "roof.layers build_up=tiles"),
    ("dachdämmung", "roof.layers build_up=insulated"),
    ("roof battens", "roof.layers"),
    ("verschneidung", "roof.join"),
    ("dachkehle", "roof.join"),
    ("valley", "roof.join"),
    ("satteldach", "roof.create shape=gable"),
    ("gable roof", "roof.create shape=gable"),
    ("walmdach", "roof.create shape=hip"),
    ("hip roof", "roof.create shape=hip"),
    ("hipped roof", "roof.create shape=hip"),
    ("pultdach", "roof.create shape=shed"),
    ("shed roof", "roof.create shape=shed"),
    ("ansicht speichern", "view.save"),
    ("save view", "view.save"),
    ("ansicht je geschoss", "view.save_each by=storey"),
    ("views by storey", "view.save_each by=storey"),
    ("ansicht dazu", "view.restore mode=add"),
    ("add view", "view.restore mode=add"),
    ("ansicht laden", "view.restore"),
    ("ansicht löschen", "view.delete"),
    ("ansicht umbenennen", "view.rename"),
    ("rename view", "view.rename"),
    ("einpassen", "view.fit"),
    ("alles einpassen", "view.fit"),
    ("zoom", "view.fit"),
    ("zoom alles", "view.fit"),
    ("zoom all", "view.fit"),
    ("zoom extents", "view.fit"),
    ("extents", "view.fit"),
    ("fit", "view.fit"),
    ("fit all", "view.fit"),
    ("ausschnitt", "view.zoom"),
    ("vergrößern", "view.zoom"),
    ("zoom ausschnitt", "view.zoom"),
    ("zoom fenster", "view.zoom"),
    ("zoom window", "view.zoom"),
    ("von oben", "view.top"),
    ("draufsicht", "view.top"),
    ("top view", "view.top"),
    ("von vorne", "view.front"),
    ("von vorn", "view.front"),
    ("vorderansicht", "view.front"),
    ("front view", "view.front"),
    ("von hinten", "view.back"),
    ("rückansicht", "view.back"),
    ("back view", "view.back"),
    ("von rechts", "view.right"),
    ("right view", "view.right"),
    ("von links", "view.left"),
    ("left view", "view.left"),
    ("von unten", "view.bottom"),
    ("untersicht", "view.bottom"),
    ("bottom", "view.bottom"),
    ("raumansicht", "view.space"),
    ("isometrie", "view.space"),
    ("isometric", "view.space"),
    ("3d", "view.space"),
    ("perspektive", "view.projection"),
    ("perspective", "view.projection"),
    ("surfaces", "view.display"),
    ("flächen", "view.display"),
    ("drahtgitter", "view.wireframe"),
    ("wire frame", "view.wireframe"),
    ("ohne verdeckte", "view.hidden_lines"),
    ("verdeckte linien", "view.hidden_lines"),
    ("hidden lines", "view.hidden_lines"),
    ("in farbe", "view.colour"),
    ("mit material", "view.material"),
    ("materialtextur", "view.material"),
    ("strichzeichnung", "view.paper"),
    ("papier", "view.paper"),
    ("schatten", "view.look"),
    ("shadows", "view.look"),
    ("arbeitsebene", "view.plane_face"),
    ("work plane", "view.plane_face"),
    ("drei punkte", "view.plane_points"),
    ("three points", "view.plane_points"),
    ("ohne arbeitsebene", "view.plane_off"),
    ("schnittansicht", "view.section"),
    ("schnitt an achse", "view.section_axis"),
    ("section at axis", "view.section_axis"),
    ("schnitttiefe", "view.section_slab"),
    ("section depth", "view.section_slab"),
    ("section view", "view.section"),
    ("ohne schnitt", "view.section_off"),
    ("abstand", "view.measure"),
    ("winkelmaß", "measure.angle"),
    ("winkelmesser", "measure.angle"),
    ("neigung", "measure.angle"),
    ("angle", "measure.angle"),
    ("slope", "measure.angle"),
    ("distance", "view.measure"),
    ("maustasten", "view.mouse"),
    // What people typed or would type and nothing came.
    ("anzeigen", "edit.show"),
    ("sichtbar machen", "edit.show"),
    ("alles anzeigen", "window.show_all"),
    ("alles einblenden", "window.show_all"),
    ("unhide", "window.show_all"),
    ("unsichtbar machen", "window.hide"),
    ("invisible", "window.hide"),
    ("nur diese", "window.isolate"),
    ("only these", "window.isolate"),
    ("wegnehmen", "edit.delete"),
    ("wegmachen", "edit.delete"),
    ("ähnliche", "edit.select_like"),
    ("gleiche wählen", "edit.select_like"),
    ("similar", "edit.select_like"),
    ("select similar", "edit.select_like"),
    ("bestand alles", "building.mark all=yes"),
    ("existing all", "building.mark all=yes"),
    ("bestand", "building.mark mark=existing"),
    ("existing", "building.mark mark=existing"),
    ("abbruch", "building.mark mark=demolished"),
    ("demolish", "building.mark mark=demolished"),
    ("neubau", "building.mark mark=new"),
    ("new work", "building.mark mark=new"),
    ("umbenennen", "edit.attributes"),
    ("rename", "edit.attributes"),
    ("farbe", "edit.attributes"),
    ("einfärben", "edit.attributes"),
    ("color", "edit.attributes"),
    ("holzart", "edit.attributes"),
    ("wood species", "edit.attributes"),
    ("attribute übernehmen", "edit.inherit"),
    ("vererben", "edit.inherit"),
    ("copy attributes", "edit.inherit"),
    ("match attributes", "edit.inherit"),
    ("rückgängig machen", "edit.undo"),
    ("gruppieren", "edit.join"),
    ("zusammenhalten", "edit.join"),
    ("group", "edit.join"),
    ("gruppierung aufheben", "edit.separate"),
    ("ungroup", "edit.separate"),
    ("neue zeichnung", "file.new"),
    ("new drawing", "file.new"),
    ("importieren", "file.import_ifc"),
    ("exportieren", "file.export_ifc"),
    ("abbund", "file.export_btlx"),
    ("stl", "file.export_mesh"),
    ("gltf", "file.export_mesh"),
    ("modell drucken", "file.export_mesh"),
    ("print model", "file.export_mesh"),
    ("cnc", "file.export_btlx"),
    ("grundriss unterlegen", "file.import_dxf"),
    ("hinterlegen", "file.import_dxf"),
    ("underlay", "file.import_dxf"),
    ("versetzen", "modify.move"),
    ("verrücken", "modify.move"),
    ("shift", "modify.move"),
    ("vervielfältigen", "modify.copy"),
    ("mehrfach kopieren", "modify.copy"),
    ("array", "modify.copy"),
    ("hochkant", "modify.roll"),
    ("flach legen", "modify.roll"),
    ("lay flat", "modify.roll"),
    ("bündig", "modify.align"),
    ("flush", "modify.align"),
    ("anlegen", "modify.align"),
    ("neigen", "modify.rotate"),
    ("tilt", "modify.rotate"),
    ("umklappen", "modify.mirror"),
    ("spiegelbild", "modify.mirror"),
    ("flip", "modify.mirror"),
    ("ablängen", "modify.length"),
    ("verkürzen", "modify.length"),
    ("länger machen", "modify.length"),
    ("lengthen", "modify.length"),
    ("auftrennen", "modify.split"),
    ("längs durchschneiden", "modify.split"),
    ("cut through", "modify.split"),
    ("split", "modify.split"),
    ("durchtrennen", "modify.split"),
    ("zersägen", "modify.split"),
    ("saw", "modify.split"),
    ("sägen", "modify.split"),
    ("in teile schneiden", "modify.cut_up"),
    ("teilen und schneiden", "modify.cut_up"),
    ("divide and cut", "modify.cut_up"),
    ("cut into parts", "modify.cut_up"),
    ("zusammenfügen", "modify.merge"),
    ("vereinigen", "modify.merge"),
    ("combine", "modify.merge"),
    ("unite", "modify.merge"),
    ("stärke", "modify.section"),
    ("cross section", "modify.section"),
    ("kopieren nach bezug", "modify.transfer"),
    ("bezugskopie", "modify.transfer"),
    ("copy by reference", "modify.transfer"),
    ("gleichmäßig verteilen", "modify.divide"),
    ("aufteilen", "modify.divide"),
    ("distribute", "modify.divide"),
    ("space evenly", "modify.divide"),
    ("heranführen", "modify.reach"),
    ("reach", "modify.reach"),
    ("maßachsen", "modify.axes"),
    ("box axes", "modify.axes"),
    ("stauchen", "modify.stretch"),
    ("ziehen", "modify.stretch"),
    ("holz zeichnen", "beam.create"),
    ("latte", "beam.create name=Latte"),
    ("batten", "beam.create name=Batten"),
    ("sturz", "beam.create name=Sturz"),
    ("lintel", "beam.create name=Lintel"),
    ("stamm", "beam.round"),
    ("pfahl", "beam.round"),
    ("log", "beam.round"),
    ("pole", "beam.round"),
    ("schräge platte", "panel.rectangle"),
    ("sloping panel", "panel.rectangle"),
    ("osb", "panel.create"),
    ("sperrholz", "panel.create"),
    ("plywood", "panel.create"),
    ("brettsperrholz", "panel.create"),
    ("clt", "panel.create"),
    ("verzapfen", "joint.tenon"),
    ("zapfenverbindung", "joint.tenon"),
    ("mortise", "joint.tenon"),
    ("kreuzblatt", "joint.half_lap"),
    ("blattverbindung", "joint.half_lap"),
    ("cross lap", "joint.half_lap"),
    ("kerben", "joint.birdsmouth"),
    ("aufklauung", "joint.birdsmouth"),
    ("seat cut", "joint.birdsmouth"),
    ("bohrloch", "joint.drill"),
    ("löcher", "joint.drill"),
    ("hole", "joint.drill"),
    ("absägen", "joint.plane_cut"),
    ("saw off", "joint.plane_cut"),
    ("gehrung", "joint.ridge"),
    ("schmiege", "joint.end_cut"),
    ("schrägschnitt", "joint.end_cut"),
    ("abschrägen", "joint.end_cut"),
    ("mitre", "joint.ridge"),
    ("miter", "joint.ridge"),
    ("bevel", "joint.end_cut"),
    ("fräsen", "joint.recess"),
    ("schlitz", "joint.recess"),
    ("tasche", "joint.recess"),
    ("slot", "joint.recess"),
    ("pocket", "joint.recess"),
    ("einkerben", "joint.notch"),
    ("balkenstoß", "joint.splice"),
    ("scherblatt", "joint.bridle"),
    ("schlitz und zapfen", "joint.bridle"),
    ("schlitzzapfen", "joint.bridle"),
    ("open tenon", "joint.bridle"),
    ("open mortise", "joint.bridle"),
    ("anstückeln", "joint.splice"),
    ("firststoß", "joint.ridge"),
    ("firstverbindung", "joint.ridge"),
    ("verbindung lösen", "joint.delete"),
    ("verbindung löschen", "joint.delete"),
    ("remove joint", "joint.delete"),
    ("verbindung ändern", "joint.edit"),
    ("edit joint", "joint.edit"),
    ("verschraubung", "fastener.create kind=screw"),
    ("befestigen", "fastener.create"),
    ("nagel", "fastener.create"),
    ("nail", "fastener.create"),
    ("befestigung", "fastener.create"),
    ("dübel", "fastener.create kind=dowel"),
    ("durchnummerieren", "list.number"),
    ("positionsnummern", "list.number"),
    ("nummer ändern", "list.assign"),
    ("positionsnummer", "list.assign"),
    ("holzliste", "list.export"),
    ("materialliste", "list.export"),
    ("excel", "list.export"),
    // There are no prices here, but the amounts that a bill is written from.
    ("rechnung", "list.export"),
    ("invoice", "list.export"),
    ("angebot", "list.export"),
    ("quote", "list.export"),
    ("parts list", "list.export"),
    ("bill of materials", "list.export"),
    ("zuschnittliste", "list.cutting"),
    ("zuschneiden", "list.cutting"),
    ("verschnitt", "list.cutting"),
    ("cut list", "list.cutting"),
    ("beschläge", "list.hardware"),
    ("eisenteile", "list.hardware"),
    ("stahlteile", "list.hardware"),
    ("fittings", "list.hardware"),
    ("klammerliste", "list.sheathing_fasteners"),
    ("nagelliste", "list.sheathing_fasteners"),
    ("staple list", "list.sheathing_fasteners"),
    ("klammern anzeigen", "view.sheathing"),
    ("show staples", "view.sheathing"),
    ("nail list", "list.sheathing_fasteners"),
    ("schraubenliste elemente", "list.element_screws"),
    ("elementschraubenliste", "list.element_screws"),
    ("screws between elements", "list.element_screws"),
    ("elemente verschrauben", "wall.screws"),
    ("wände verschrauben", "wall.screws"),
    ("ecken verschrauben", "wall.screws"),
    ("screw elements together", "wall.screws"),
    ("screw walls together", "wall.screws"),
    ("dachfläche", "list.roof"),
    ("wärmeschutz", "list.u_value"),
    ("dämmwert", "list.u_value"),
    ("insulation value", "list.u_value"),
    ("energieberatung", "list.envelope"),
    ("bauteilliste", "list.envelope"),
    ("hüllfläche", "list.envelope"),
    ("wärmespeicher", "list.envelope"),
    ("energy advice", "list.envelope"),
    ("building envelope", "list.envelope"),
    ("heat capacity", "list.envelope"),
    ("beheizt", "envelope.set heated=yes"),
    ("unbeheizt", "envelope.set heated=no"),
    ("nachbarhaus", "envelope.set neighbour=heated"),
    ("speichermasse", "envelope.set"),
    ("heated", "envelope.set heated=yes"),
    ("not heated", "envelope.set heated=no"),
    ("house next door", "envelope.set neighbour=heated"),
    ("überschneidung", "model.check"),
    ("durchdringung", "model.check"),
    ("fehler suchen", "model.check"),
    ("collision", "model.check"),
    ("overlap", "model.check"),
    ("preis", "material.set"),
    ("price", "material.set"),
    ("baustoffe", "material.list"),
    ("einzelteilzeichnung", "sheet.part"),
    ("werkstattzeichnung", "sheet.part"),
    ("shop drawing", "sheet.part"),
    ("drucken", "sheet.plan"),
    ("print", "sheet.plan"),
    ("ansicht drucken", "sheet.view"),
    ("print view", "sheet.view"),
    ("floor plan", "sheet.ground_plan"),
    ("ground plan", "sheet.ground_plan"),
    ("raumplan", "sheet.ground_plan"),
    ("plan behalten", "drawing.keep"),
    ("keep plan", "drawing.keep"),
    ("nachdrucken", "sheet.renew"),
    ("reprint", "sheet.renew"),
    ("baugesuch", "sheet.permit"),
    ("elevations", "sheet.permit"),
    ("baugenehmigung", "sheet.permit"),
    ("schnitte", "sheet.permit"),
    ("plansatz", "drawing.plan_set"),
    ("plan set", "drawing.plan_set"),
    ("pläne ordnen", "drawing.plan_set"),
    ("alle pläne", "sheet.plans"),
    ("elementplan", "sheet.plans"),
    ("elementpläne", "sheet.plans"),
    ("elementzeichnung", "sheet.plans"),
    ("element plan", "sheet.plans"),
    ("element drawings", "sheet.plans"),
    ("bauvorhaben", "project.data"),
    ("bauherr", "project.data"),
    ("client", "project.data"),
    ("revision", "project.change"),
    ("änderungsindex", "project.change"),
    ("planstand", "project.change"),
    ("firmenlogo", "sheet.logo"),
    ("firmendaten", "sheet.firm"),
    ("plankopf", "sheet.title"),
    ("heftrand", "sheet.setup punch=left"),
    ("lochrand", "sheet.setup punch=left"),
    ("all plans", "sheet.plans"),
    ("werkplan", "drawing.new"),
    // Not the first word of `zeichnung einfügen`.
    ("zeichnung", "drawing.new"),
    ("linie", "drawing.line"),
    ("line", "drawing.line"),
    ("pfeil", "drawing.line arrows=end"),
    ("arrow", "drawing.line arrows=end"),
    ("rechteck", "drawing.shape form=rectangle"),
    ("rectangle", "drawing.shape form=rectangle"),
    ("kreis", "drawing.shape form=circle"),
    ("circle", "drawing.shape form=circle"),
    ("bogen", "drawing.shape form=arc"),
    ("arc", "drawing.shape form=arc"),
    ("wolke", "drawing.shape form=cloud"),
    ("revisionswolke", "drawing.shape form=cloud"),
    ("symbollöschen", "drawing.symbol_save remove=yes"),
    ("deletesymbol", "drawing.symbol_save remove=yes"),
    ("änderungswolke", "drawing.shape form=cloud"),
    ("cloud", "drawing.shape form=cloud"),
    ("schraffur", "drawing.area"),
    ("hatching", "drawing.area"),
    ("text", "drawing.text"),
    ("hinweis", "drawing.note"),
    ("note", "drawing.note"),
    ("höhenkote", "drawing.level"),
    ("nordpfeil", "drawing.sign kind=north"),
    ("north arrow", "drawing.sign kind=north"),
    ("maßstabsleiste", "drawing.sign kind=scale"),
    ("scale bar", "drawing.sign kind=scale"),
    ("bolzenzeichen", "drawing.sign kind=bolt"),
    ("bolzen zeichnen", "drawing.sign kind=bolt"),
    ("bolt sign", "drawing.sign kind=bolt"),
    ("draw bolt", "drawing.sign kind=bolt"),
    ("schraubenzeichen", "drawing.sign kind=screw"),
    ("schraube zeichnen", "drawing.sign kind=screw"),
    ("screw sign", "drawing.sign kind=screw"),
    ("dübelzeichen", "drawing.sign kind=dowel"),
    ("dowel sign", "drawing.sign kind=dowel"),
    ("nagelzeichen", "drawing.sign kind=nail"),
    ("nail sign", "drawing.sign kind=nail"),
    ("lochzeichen", "drawing.sign kind=hole"),
    ("hole sign", "drawing.sign kind=hole"),
    ("bild einfügen", "drawing.picture"),
    ("insert picture", "drawing.picture"),
    ("zeichnung einfügen", "file.insert"),
    ("insert drawing", "file.insert"),
    ("foto", "drawing.picture"),
    ("photo", "drawing.picture"),
    ("symbol", "drawing.symbol_put"),
    ("fachwerkwand", "timberwall.create"),
    ("riegelwand", "timberwall.create"),
    ("sichtbares ständerwerk", "timberwall.create"),
    ("ständerwerk sichtbar", "timberwall.create"),
    ("gefache", "timberwall.edit"),
    ("ausfachung", "timberwall.edit"),
    ("half-timbering", "timberwall.create"),
    ("half-timbered wall", "timberwall.create"),
    ("timber-framed wall", "timberwall.create"),
    ("fachwerktür", "timberwall.opening kind=door"),
    ("fachwerkfenster", "timberwall.opening kind=window"),
    ("holzrahmenwand", "wall.create"),
    ("ständerwand", "wall.create"),
    ("holzrahmenbau", "wall.create"),
    ("stud wall", "wall.create"),
    ("raum aus maßen", "survey.outline"),
    ("raum zeichnen", "survey.outline"),
    ("grundriss aus maßen", "survey.outline"),
    ("bestandsaufnahme", "survey.outline"),
    ("maßband", "survey.outline"),
    ("schiefer raum", "survey.outline"),
    ("room from lengths", "survey.outline"),
    ("draw room", "survey.outline"),
    ("survey", "survey.outline"),
    ("tape measure", "survey.outline"),
    ("crooked room", "survey.outline"),
    ("wandhöhe", "wall.edit"),
    ("wandstärke", "wall.edit"),
    ("wand schieben", "modify.move"),
    ("wand verschieben", "modify.move"),
    ("move wall", "modify.move"),
    ("wall height", "wall.edit"),
    ("wall thickness", "wall.edit"),
    ("ständerabstand", "wall.frame"),
    ("stud spacing", "wall.frame"),
    ("wandöffnung", "wall.opening"),
    ("durchgang", "wall.opening"),
    ("wall opening", "wall.opening"),
    ("beplankung befestigen", "sheathing.fasten"),
    ("klammern", "sheathing.fasten kind=staple"),
    ("nagelabstand", "sheathing.fasten"),
    ("klammerabstand", "sheathing.fasten"),
    ("staples", "sheathing.fasten kind=staple"),
    ("nail spacing", "sheathing.fasten"),
    ("elementieren", "wall.divide"),
    ("wandelemente", "wall.divide"),
    ("wall panels", "wall.divide"),
    ("räume", "room.name"),
    ("rooms", "room.name"),
    ("zimmer", "room.name"),
    ("raumname", "room.name"),
    ("wohnfläche", "room.name"),
    ("mitnehmen", "house.settle"),
    ("mitziehen", "house.settle"),
    ("bring along", "house.settle"),
    ("haus verlängern", "house.settle"),
    ("etage", "storey.name"),
    ("obergeschoss", "storey.name"),
    ("story", "storey.name"),
    ("floor level", "storey.name"),
    ("fenster einsetzen", "windows.create"),
    ("geschossdecke", "floor.create"),
    ("holzbalkendecke", "floor.create"),
    ("fußboden", "floor.create"),
    ("ceiling", "floor.create"),
    ("deckenbalken", "floor.frame"),
    ("balkenabstand", "floor.frame"),
    ("spacing of joists", "floor.frame"),
    ("stufen", "stair.parts"),
    ("steps", "stair.parts"),
    ("handlauf", "stair.parts railing=both"),
    ("handrail", "stair.parts railing=both"),
    ("dachstuhl", "roof.create"),
    ("sparrendach", "roof.create"),
    ("pfettendach", "roof.create"),
    ("sparrenabstand", "roof.frame"),
    ("gratsparren", "roof.frame"),
    ("rafter spacing", "roof.frame"),
    ("hip rafter", "roof.frame"),
    ("dachneigung", "roof.edit"),
    ("dachüberstand", "roof.edit"),
    ("traufe", "roof.edit"),
    ("eaves", "roof.edit"),
    ("roof pitch", "roof.edit"),
    ("overhang", "roof.edit"),
    ("eindeckung", "roof.layers"),
    ("lattung", "roof.layers"),
    ("konterlattung", "roof.layers"),
    ("counterbattens", "roof.layers"),
    ("dachziegel", "roof.layers build_up=tiles"),
    ("roof tiles", "roof.layers build_up=tiles"),
    ("roofing", "roof.layers"),
    ("baugruppe löschen", "assembly.dissolve"),
    ("baugruppen bilden", "assembly.create_by"),
    ("make assemblies", "assembly.create_by"),
    ("hebepunkt", "element.lift"),
    ("kranpunkt", "element.lift"),
    ("crane", "element.lift"),
    ("schlinge", "element.lift"),
    ("sling", "element.lift"),
    ("schnur", "aid.line"),
    ("schnurschlag", "aid.line"),
    ("chalk line", "aid.line"),
    ("guide line", "aid.line"),
    ("raster", "aid.grid"),
    ("maß", "aid.dimension"),
    ("bemaßen", "aid.dimension"),
    ("maßlinie", "aid.dimension"),
    ("maßkette", "aid.dimension show=both"),
    ("dimension chain", "aid.dimension show=both"),
    ("grid", "aid.grid"),
    ("holz aus hilfslinie", "aid.timber"),
    ("balken auf achse", "aid.timber"),
    ("beam from line", "aid.timber"),
    ("zugabe", "name.oversize"),
    ("allowance", "name.oversize"),
    ("standardwerte", "preset.save"),
    ("zentrieren", "view.fit"),
    ("alles sehen", "view.fit"),
    ("zoom to fit", "view.fit"),
    ("voriger blick", "view.look_before"),
    ("zoom zurück", "view.look_before"),
    ("previous view", "view.look_before"),
    ("zoom previous", "view.look_before"),
    ("next view", "view.look_after"),
    ("auswahl zoomen", "view.near"),
    ("zoom auswahl", "view.near"),
    ("zoom to selection", "view.near"),
    ("zoom selection", "view.near"),
    ("maserung", "view.look"),
    ("grain", "view.look"),
    ("holzoptik", "view.material"),
    ("realistic", "view.material"),
    ("maß nehmen", "view.measure"),
    ("nachmessen", "view.measure"),
    ("abmessen", "view.measure"),
    ("ruler", "view.measure"),
    ("aufschneiden", "view.section"),
    ("section box", "view.section_box"),
    ("schnittbox", "view.section_box"),
    ("schnitt aus", "view.section_off"),
    ("begehen", "view.stand"),
    ("rundgang", "view.stand"),
    ("walk", "view.stand"),
    ("mausbelegung", "view.mouse"),
    ("mouse buttons", "view.mouse"),
    ("schrauben ausblenden", "view.fasteners"),
    ("hide bolts", "view.fasteners"),
    ("optionen", "window.settings"),
    ("preferences", "window.settings"),
    ("options", "window.settings"),
    ("dunkel", "window.shade"),
    ("dark mode", "window.shade"),
    ("light mode", "window.shade"),
    ("stelle", "window.drop_places"),
    ("stelle herausnehmen", "window.drop_places"),
    ("stellen herausnehmen", "window.drop_places"),
    ("take out places", "window.drop_places"),
    ("tastenkürzel", "window.keys"),
    ("shortcuts", "window.keys"),
    ("schwarzes bild", "settings.graphics"),
    ("grafikkarte", "settings.graphics"),
    ("graphics card", "settings.graphics"),
    ("direct3d", "settings.graphics"),
    ("vulkan", "settings.graphics"),
    // The word of this command until version 0.2.0; the ways to show the model are called so now.
    ("darstellung", "view.look"),
    ("display", "view.look"),
    ("achsenfarben", "view.axis_colours"),
    ("farbenblind", "view.axis_colours"),
    ("colour blind", "view.axis_colours"),
    ("bauteilachsen", "view.part_axes"),
    ("version", "help.about"),
    ("info", "help.about"),
    ("über", "help.about"),
    ("absturz", "help.about"),
    ("crash", "help.about"),
    ("update", "help.versions"),
    ("aktualisieren", "help.versions"),
    ("neue version", "help.versions"),
    ("release notes", "help.news"),
    ("neuerungen", "help.news"),
    ("anleitung", "help.manual"),
    ("bedienungsanleitung", "help.manual"),
    ("guide", "help.manual"),
    ("instructions", "help.manual"),
    ("übung", "help.lessons"),
    ("übungen", "help.lessons"),
    ("lernen", "help.lessons"),
    ("lektion", "help.lessons"),
    ("tutorial", "help.lessons"),
    ("learn", "help.lessons"),
    ("lesson", "help.lessons"),
    ("lessons", "help.lessons"),
    ("ki", "agents.connect"),
    ("künstliche intelligenz", "agents.connect"),
    ("ai", "agents.connect"),
];

/// What else somebody may mean by a word that already has a command. The search offers these below it.
const ALSO: &[(&str, &str)] = &[
    ("verlängern", "modify.reach"),
    ("extend", "modify.reach"),
    ("dachneigung", "measure.angle"),
    ("roof pitch", "measure.angle"),
    ("floor plan", "drawing.ground_plan"),
    ("ground plan", "drawing.ground_plan"),
    ("raumplan", "drawing.ground_plan"),
    ("baugesuch", "drawing.permit"),
    ("baugenehmigung", "drawing.permit"),
    ("building permit", "drawing.permit"),
    ("elevations", "drawing.permit"),
    ("schnitte", "drawing.permit"),
    ("gartenhaus", "wall.create"),
    ("gartenhaus", "roof.create"),
    ("gartenhütte", "wall.create"),
    ("gartenhütte", "roof.create"),
    ("gerätehaus", "wall.create"),
    ("gerätehaus", "roof.create"),
    ("geräteschuppen", "wall.create"),
    ("geräteschuppen", "roof.create"),
    ("schuppen", "wall.create"),
    ("schuppen", "roof.create"),
    ("holzhaus", "wall.create"),
    ("holzhaus", "roof.create"),
    ("garage", "wall.create"),
    ("garage", "roof.create"),
    ("garden house", "wall.create"),
    ("garden house", "roof.create"),
    ("garden shed", "wall.create"),
    ("garden shed", "roof.create"),
    ("summer house", "wall.create"),
    ("summer house", "roof.create"),
    ("carport", "canopy.create"),
    ("schuppen", "canopy.create"),
    ("unterstand", "canopy.create"),
    ("gartenlaube", "canopy.create"),
    ("pergola", "canopy.create"),
    ("garden shed", "canopy.create"),
    ("dachneigung", "roof.create"),
    ("roof pitch", "roof.create"),
    ("neigung", "roof.edit"),
    ("neigung", "roof.create"),
    ("slope", "roof.edit"),
    ("slope", "roof.create"),
    ("bohrungen", "fastener.create"),
    ("bohrungen", "fastener.crossings"),
    ("bores", "fastener.create"),
    ("bores", "fastener.crossings"),
    ("anleitung", "help.lessons"),
    ("flach", "modify.roll"),
    ("flip", "modify.roll"),
    ("kopieren", "clipboard.copy"),
    ("copy", "clipboard.copy"),
    ("einfügen", "clipboard.paste"),
    ("insert", "clipboard.paste"),
    ("plan", "sheet.plans"),
    ("element", "sheet.plans"),
    ("element", "assembly.number"),
    ("element", "list.element_screws"),
    ("montageplan", "sheet.plans"),
    ("montageplan", "assembly.number"),
    ("montagezeichnung", "sheet.plans"),
    ("erection plan", "sheet.plans"),
    ("erection plan", "assembly.number"),
    ("erection plan", "list.element_screws"),
    ("zeichnungen", "sheet.plans"),
    ("zeichnungen", "sheet.part"),
    ("drawings", "sheet.plans"),
    ("drawings", "sheet.part"),
];

/// Which command stands for the word `einfügen` alone. The key Ctrl+V says it of the clipboard, and so do people. With a
/// file behind it, or while the clipboard is empty, it brings in a drawing.
pub fn is_pasting(typed: &str) -> bool {
    same("einfügen", typed.trim())
}

/// The words of [`ALSO`] for the command.
fn also(command: &str) -> impl Iterator<Item = &'static str> + '_ {
    WORDS
        .by_command
        .get(command)
        .into_iter()
        .flat_map(|bucket| bucket.also.iter().copied())
}

/// Whether people mean this command too by just this word.
pub(crate) fn is_called(spec: &CommandSpec, typed: &str) -> bool {
    also(spec.id).any(|word| same(word, typed.trim()))
}

/// The commands that go first among those that a beginning of a word fits equally well: what people draw and
/// look at every day. The others stand in the order of the command list.
pub const USUAL: &[&str] = &[
    "beam.create",
    "panel.create",
    "wall.create",
    "windows.create",
    "floor.create",
    "roof.create",
    "stair.create",
    "modify.copy",
    "modify.move",
    "modify.rotate",
    "edit.delete",
    "view.measure",
    "sheet.ground_plan",
    "sheet.plans",
    "drawing.new",
];

/// What these words mean while a plan is open: there it is the plan that somebody wants to measure.
pub(crate) const ON_PLAN: [(&str, &str); 28] = [
    ("maß", "drawing.dimension"),
    ("bemaßen", "drawing.dimension"),
    ("maßlinie", "drawing.dimension"),
    ("messen", "drawing.dimension"),
    ("dimension", "drawing.dimension"),
    ("measure", "drawing.dimension"),
    ("distance", "drawing.dimension"),
    ("kette", "drawing.chain"),
    ("maßkette", "drawing.chain"),
    ("chain", "drawing.chain"),
    ("winkel", "drawing.angle"),
    ("angle", "drawing.angle"),
    ("durchmesser", "drawing.diameter"),
    ("diameter", "drawing.diameter"),
    ("höhe", "drawing.level"),
    ("höhenkote", "drawing.level"),
    ("height", "drawing.level"),
    // These say how the plan shows its fasteners, alone or with a value for that. See `line_on_plan`.
    ("verbindungsmittel", "drawing.edit"),
    ("bolzen", "drawing.edit"),
    ("beschriftung", "drawing.edit"),
    ("abstand", "drawing.edit"),
    ("fasteners", "drawing.edit"),
    ("bolts", "drawing.edit"),
    ("labels", "drawing.edit"),
    ("lochdurchmesser", "drawing.diameter"),
    ("hole diameter", "drawing.diameter"),
    ("bild", "drawing.picture"),
    ("picture", "drawing.picture"),
];

/// The commands of a plan that a word means while one is open, that with exactly this word first, and whether it is
/// one. Of fewer than three letters any command can be the beginning.
pub fn on_plan(specs: &[CommandSpec], typed: &str) -> (Vec<CommandSpec>, bool) {
    let typed = typed.trim();
    let is_long = typed.chars().count() >= 3;
    let begun = ON_PLAN
        .iter()
        .filter(|(word, _)| is_long && matches_start(word, typed));
    let mut found: Vec<(bool, &str)> = Vec::new();
    for (word, id) in begun {
        let is_other = !same(word, typed);
        match found.iter_mut().find(|(_, own)| own == id) {
            Some((own, _)) => *own &= is_other,
            None => found.push((is_other, id)),
        }
    }
    found.sort_by_key(|(is_other, _)| *is_other);
    let is_exact = found.first().is_some_and(|(is_other, _)| !is_other);
    let specs = found.iter().filter_map(|(_, id)| {
        let mut specs = specs.iter();
        specs.find(|spec| spec.id == *id).copied()
    });
    (specs.collect(), is_exact)
}

/// An exact name of a sheet command, including names with more than one word.
pub(crate) fn plan_word(typed: &str) -> Option<(&'static str, &'static str)> {
    let typed = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    ON_PLAN.iter().copied().find(|(word, _)| same(word, &typed))
}

/// Which value of the command is meant by a word that says how a plan shows its fasteners.
pub fn asked_on_plan(id: &str, typed: &str) -> Option<&'static str> {
    let typed = typed.trim();
    let mut words = ON_PLAN.iter().filter(|(_, own)| *own == "drawing.edit");
    let (word, _) = words.find(|(word, _)| {
        id == "drawing.edit" && typed.chars().count() >= 3 && matches_start(word, typed)
    })?;
    Some(if *word == "abstand" {
        "fasteners_measured"
    } else {
        "fasteners"
    })
}

/// The line that a word with something behind it stands for while a plan is open. None if it is the command of the model, as
/// without a plan: `bolzen aus` is for the plan, and `bolzen 1000;0;100` makes a bolt. `has_other` says that there is one.
pub fn line_on_plan(
    spec: &CommandSpec,
    (word, rest): (&str, &str),
    has_other: bool,
    specs: &[CommandSpec],
    language: Language,
) -> Option<String> {
    let rest = rest.trim();
    let Some(name) = asked_on_plan(spec.id, word) else {
        return Some(format!("{} {rest}", spec.word.get(language)));
    };
    let param = spec.params.iter().find(|param| param.name == name)?;
    let is_value = match param.kind {
        ParamKind::Choice(choices) => !rest.contains([',', ';']) && names_choices(choices, rest),
        _ => false,
    };
    // Between two points it is a dimension.
    let dimension = specs.iter().find(|own| own.id == "drawing.dimension");
    if let Some(own) = dimension.filter(|_| !is_value && same(word, "abstand")) {
        return Some(format!("{} {rest}", own.word.get(language)));
    }
    (is_value || !has_other).then(|| format!("{} {name}={rest}", spec.word.get(language)))
}

/// A value that a word says besides the command: the name of the parameter and the key of the choice, or
/// `yes` or `no`.
type Said = (&'static str, &'static str);

type Further = (&'static str, Option<Said>);

#[derive(Default)]
struct Bucket {
    further: Vec<Further>,
    also: Vec<&'static str>,
}

#[derive(Default)]
struct Words {
    by_command: HashMap<&'static str, Bucket>,
    exact: [HashMap<String, Vec<(usize, &'static str)>>; 2],
}

fn spellings(word: &str) -> [String; 2] {
    let word = unhyphened(word);
    [true, false].map(|written_out| letters(&word, written_out).collect())
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let mut words = Words::default();
    for (place, &(word, meaning)) in FURTHER.iter().enumerate() {
        let (id, value) = meaning.split_once(' ').unwrap_or((meaning, ""));
        let said = value.split_once('=');
        words
            .by_command
            .entry(id)
            .or_default()
            .further
            .push((word, said));
        for (index, word) in words.exact.iter_mut().zip(spellings(word)) {
            index.entry(word).or_default().push((place, id));
        }
    }
    for &(word, id) in ALSO {
        words.by_command.entry(id).or_default().also.push(word);
    }
    words
});

/// The further words of the command, and what each of them says as well.
fn further(command: &str) -> impl Iterator<Item = Further> + '_ {
    WORDS
        .by_command
        .get(command)
        .into_iter()
        .flat_map(|bucket| bucket.further.iter().copied())
}

/// What the word says about the command besides its name.
pub fn said(spec: &CommandSpec, word: &str) -> Option<Said> {
    variant(spec, word).map(|(_, said)| said)
}

/// The exact trade word and the value it sets. A prefix never supplies a value here.
pub(crate) fn variant(spec: &CommandSpec, word: &str) -> Option<(&'static str, Said)> {
    let word = word.trim();
    let spaced;
    let word = if word.contains(char::is_whitespace) {
        spaced = word.split_whitespace().collect::<Vec<_>>().join(" ");
        &spaced
    } else {
        word
    };
    let (own, said) = further(spec.id).find(|(own, _)| same(own, word))?;
    Some((own, said?))
}

/// The word to list the command by for what was typed: its own, or the further one that was begun if
/// that one says a value as well, which would be lost otherwise.
pub fn listed(spec: &CommandSpec, typed: &str, language: Language) -> &'static str {
    let own = spec.word.get(language);
    let mut saying = further(spec.id).filter(|(_, said)| said.is_some());
    match saying.find(|(word, _)| matches_start(word, typed)) {
        Some((word, _)) if !matches_start(own, typed) => word,
        _ => own,
    }
}

/// Whether one of the further words of the command begins with what was typed.
pub fn further_starts(spec: &CommandSpec, typed: &str) -> bool {
    let mut words = further(spec.id).map(|(word, _)| word).chain(also(spec.id));
    words.any(|word| matches_start(word, typed))
}

/// Like [`further_starts`], letter by letter: `sä` is the beginning of `sägen` and not of `save`.
pub fn further_begins(spec: &CommandSpec, typed: &str) -> bool {
    further(spec.id).any(|(word, _)| word.starts_with(typed))
}

/// The command with exactly this word or id, or one of the further words people have for it. The
/// given language goes first, because a word may mean different things in two languages.
pub fn find<'a>(
    specs: &'a [CommandSpec],
    typed: &str,
    language: Language,
) -> Option<&'a CommandSpec> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let other = match language {
        Language::English => Language::German,
        Language::German => Language::English,
    };
    let spelled = spellings(typed);
    let with_word = |language| {
        specs.iter().find(|spec| {
            let word = unhyphened(spec.word.get(language));
            [true, false]
                .into_iter()
                .zip(&spelled)
                .any(|(written_out, typed)| letters(&word, written_out).eq(typed.chars()))
        })
    };
    with_word(language)
        .or_else(|| with_word(other))
        .or_else(|| specs.iter().find(|spec| spec.id == typed))
        .or_else(|| {
            let spelled = if typed.contains(char::is_whitespace) {
                spellings(&typed.split_whitespace().collect::<Vec<_>>().join(" "))
            } else {
                spelled
            };
            // Either spelling may find a word, but the first alias in the list wins between them.
            WORDS
                .exact
                .iter()
                .zip(&spelled)
                .filter_map(|(index, typed)| index.get(typed))
                .flatten()
                .filter_map(|(place, id)| {
                    specs
                        .iter()
                        .find(|spec| spec.id == *id)
                        .map(|spec| (place, spec))
                })
                .min_by_key(|(place, _)| *place)
                .map(|(_, spec)| spec)
        })
}

/// Whether the command takes something apart or away, leaves the drawing or writes over a file. Nobody gets one of
/// these by a word that is not its own, or by a beginning that others share.
pub fn is_final(spec: &CommandSpec) -> bool {
    const LEAVE_OR_WRITE: [&str; 5] = [
        "edit.undo",
        "file.new",
        "file.open",
        "file.save",
        "window.save_as",
    ];
    let action = spec.id.split_once('.').map_or("", |(_, action)| action);
    let ends = ["delete", "dissolve", "remove", "reset", "separate", "clear"];
    LEAVE_OR_WRITE.contains(&spec.id) || ends.iter().any(|end| action.ends_with(end))
}

/// How many words the longest of [`FURTHER`] has.
const LONGEST: usize = 3;

/// The command a line starts with, and where its word ends. `speichern unter` is one word here, and so is
/// `zoom to fit`: the longest that is known counts.
pub fn command<'a>(
    specs: &'a [CommandSpec],
    line: &str,
    language: Language,
) -> Option<(&'a CommandSpec, usize)> {
    let mut end = line.len() - line.trim_start().len();
    let mut found = None;
    for word in line.split_whitespace().take(LONGEST) {
        let rest = line.get(end..)?;
        end += rest.len() - rest.trim_start().len() + word.len();
        found = find(specs, line.get(..end)?, language)
            .map(|spec| (spec, end))
            .or(found);
    }
    found
}

/// The command words that are most like an unknown one. Only what is close: a slip of the finger, or
/// a word with a known one in it. What `dachbalken` is about stands at its end, so it means `balken`
/// before `dach`.
pub fn nearest(specs: &[CommandSpec], typed: &str, language: Language) -> Vec<&'static str> {
    const SHOWN: usize = 3;
    /// Shorter words are in too many others.
    const LEAST: usize = 4;
    let typed = fold(typed);
    let length = typed.chars().count();
    let allowed = match length {
        0..=2 => return Vec::new(),
        3..=5 => 1,
        6..=9 => 2,
        _ => 3,
    };
    /// As near as a word with this many slips.
    const AT_END: usize = 2;
    let nearness = |word: &str| {
        let word = fold(word);
        let is_as_long = word.chars().count().abs_diff(length) <= allowed;
        let distance = is_as_long.then(|| distance(&word, &typed));
        let holds = if word.len() < LEAST {
            None
        } else if typed.ends_with(&word) {
            Some(AT_END)
        } else {
            typed.starts_with(&word).then_some(AT_END + 1)
        };
        let slips = distance.filter(|distance| *distance <= allowed);
        slips.into_iter().chain(holds).min()
    };
    let of_command = |spec: &CommandSpec| {
        let own = spec.word.get(language);
        let words = [(spec.word.de, own), (spec.word.en, own)].into_iter();
        let words = words.chain(further(spec.id).map(|(word, said)| {
            let shown = if said.is_some() { word } else { own };
            (word, shown)
        }));
        let nearest = words.filter_map(|(word, shown)| Some((nearness(word)?, shown)));
        nearest.min_by_key(|(nearness, _)| *nearness)
    };
    let found: Vec<_> = specs.iter().filter_map(of_command).collect();
    let best = found.iter().map(|(nearness, _)| *nearness).min();
    let words = found.into_iter();
    let words = words.filter(|(nearness, _)| Some(*nearness) == best);
    words.map(|(_, word)| word).take(SHOWN).collect()
}

/// How many letters have to be added, removed, replaced or swapped with their neighbour.
fn distance(first: &str, second: &str) -> usize {
    let second: Vec<char> = second.chars().take(32).collect();
    let mut before: Vec<usize> = Vec::new();
    let mut row: Vec<usize> = (0..=second.len()).collect();
    let mut previous = None;
    for (index, a) in first.chars().enumerate() {
        let mut next = Vec::with_capacity(row.len());
        next.push(index + 1);
        let mut previous_b = None;
        for (column, b) in second.iter().copied().enumerate() {
            let cell = |row: &[usize], at: usize| row.get(at).copied().unwrap_or(usize::MAX - 1);
            let mut best = (cell(&row, column + 1) + 1)
                .min(cell(&next, column) + 1)
                .min(cell(&row, column) + usize::from(a != b));
            if column > 0 && previous == Some(b) && previous_b == Some(a) {
                best = best.min(cell(&before, column - 1) + 1);
            }
            next.push(best);
            previous_b = Some(b);
        }
        before = std::mem::replace(&mut row, next);
        previous = Some(a);
    }
    row.last().copied().unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use frato_command::ParamKind;

    use super::*;

    /// A word that belongs to another command would never be found here. The commands of the program
    /// around the window are not known; their words must only be free. A value that is said as well
    /// has to be one that the command knows.
    #[test]
    fn further_words_lead_to_their_command_in_both_languages() {
        let specs = [&frato_session::SPECS[..], &crate::window::COMMANDS].concat();
        for (word, meaning) in FURTHER {
            let (id, value) = meaning.split_once(' ').unwrap_or((meaning, ""));
            let known = specs.iter().find(|spec| spec.id == id);
            for language in [Language::German, Language::English] {
                let found = find(&specs, word, language).map(|spec| spec.id);
                assert_eq!(found, known.map(|spec| spec.id), "{word}");
                // At the beginning of a line the same, with nothing of the word taken for a value.
                if let Some(known) = known {
                    let line = format!("{word} 1");
                    let typed = command(&specs, &line, language).map(|(spec, end)| (spec.id, end));
                    assert_eq!(typed, Some((known.id, word.len())), "{line}");
                }
            }
            let params = known.into_iter().flat_map(|spec| spec.params);
            let mut values = params.clone().flat_map(|param| match param.kind {
                ParamKind::Choice(choices) => choices.iter().map(|c| (param.name, c.key)).collect(),
                ParamKind::Flag => ["yes", "no"].map(|key| (param.name, key)).to_vec(),
                _ => Vec::new(),
            });
            // A text is any text, as the name of a timber.
            let mut texts = params.filter(|param| param.kind == ParamKind::Text);
            // The angle of a turn is a number: `wenden` is by 180°.
            let turns = |value: &str| {
                let said = value.split_once('=');
                let angle = said.filter(|(name, _)| *name == "angle");
                angle.is_some_and(|(_, angle)| angle.parse::<f64>().is_ok())
            };
            assert!(
                value.is_empty()
                    || turns(value)
                    || values.any(|(name, key)| value == format!("{name}={key}"))
                    || texts.any(|param| value.starts_with(&format!("{}=", param.name))),
                "{word}: {value}"
            );
        }
    }
}
