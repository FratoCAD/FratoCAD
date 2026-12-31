//! The Energy window uses the same project inputs and calculation as the typed commands.

mod host;
mod stage;

use egui::{Event, Key, Modifiers};
use frato_command::CommandHost;
use serde_json::json;

use host::Host;
use stage::Stage;

#[test]
fn the_energy_tool_opens_and_applies_project_inputs() {
    let mut host = Host::drawn();
    let corners = [
        [170, 170, 0],
        [9830, 170, 0],
        [9830, 7830, 0],
        [170, 7830, 0],
    ];
    for (index, (start, end)) in corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .enumerate()
    {
        assert!(host.execute("wall.create", &json!({
            "start": start, "end": end, "height": 3000, "layers": "sheet 170", "language": "en"
        })).is_ok());
        assert!(
            host.execute(
                "envelope.set",
                &json!({"wall": index + 1, "u_value": "0.25"})
            )
            .is_ok()
        );
    }
    let mut stage = Stage::new(host);
    stage.click("Auswerten");
    let open = |stage: &mut Stage| {
        let tool = "Wärmeverlust des Gebäudes";
        if !stage.shows(tool) {
            stage.click("Listen: mehr");
        }
        stage.click(tool);
    };
    open(&mut stage);
    assert!(stage.shows("Heizlast: —"));
    assert!(stage.shows("Bitte eintragen: Beheiztes Bruttovolumen"));

    let type_value = |stage: &mut Stage, label: &str, input: &str| {
        stage.field(label).click();
        stage.run();
        stage.press_with(Modifiers::COMMAND, Key::A);
        stage.harness.event(Event::Text(input.to_owned()));
        stage.run();
        assert_eq!(stage.field(label).value().as_deref(), Some(input));
    };
    let outside = "Auslegungs-Außentemperatur";
    stage.click("Bitte eintragen: Beheiztes Bruttovolumen");
    stage.harness.event(Event::Text("240".to_owned()));
    stage.run();
    assert_eq!(
        stage.field("Beheiztes Bruttovolumen").value().as_deref(),
        Some("240")
    );
    type_value(&mut stage, outside, "-31");
    stage.click("Übernehmen");
    assert!(stage.shows("Auslegungs-Außentemperatur: Zahl von"));
    open(&mut stage);
    assert!(stage.shows("Auslegungs-Außentemperatur: Zahl von"));
    type_value(&mut stage, outside, "-12");
    assert!(!stage.shows("Auslegungs-Außentemperatur: Zahl von"));
    stage.click("Übernehmen");
    // Even with all the inputs, the 108 m² of walls × (0.25 + 0.1) are only a subtotal.
    assert!(stage.shows("Heizlast: —"));
    assert!(stage.shows("Bekannte Transmission: 37,80 W/K"));
    assert!(stage.shows("Boden fehlt unter beheiztem Raum 1"));
    assert!(stage.shows("Decke oder Dach fehlt über beheiztem Raum 1"));
    for (index, z) in [-180, 3000].into_iter().enumerate() {
        let outline = [[0, 0, z], [10000, 0, z], [10000, 8000, z], [0, 8000, z]];
        assert!(
            stage
                .host()
                .execute(
                    "floor.create",
                    &json!({
                        "outline":outline, "joist_height":180, "above":"none","lift_above":false
                    })
                )
                .is_ok()
        );
        assert!(
            stage
                .host()
                .execute("envelope.set", &json!({"floor":index+1,"u_value":"0.25"}))
                .is_ok()
        );
    }
    stage.run();
    // Add 80 × (0.25 × 1.6 + 0.2) and 240 × 0.190; with 32 K that is 4.2048 kW.
    assert!(stage.shows("Heizlast: 4,20 kW"));
    assert!(!stage.shows("Boden fehlt"));
    assert!(!stage.shows("Bitte eintragen: Beheiztes Bruttovolumen"));
    let values = stage.host().execute("energy.set", &json!({}));
    assert!(values.is_ok_and(|answer| {
        matches!(
            answer
                .value
                .pointer("/values/outside")
                .and_then(serde_json::Value::as_f64),
            Some(-12.0)
        )
    }));
}
