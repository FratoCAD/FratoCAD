//! The way back to where one looked from before: the last ten places at which the view has rested.

use frato_command::{Message, Text};
use frato_viewport::Camera;

use crate::views::view;

/// How many steps back there are.
const MOST: usize = 10;
/// A view counts once it has stood still for so long, in seconds.
const REST: f64 = 0.6;

pub const BEFORE: frato_command::CommandSpec = view(
    "view.look_before",
    Text::new("lookback", "blickzurück"),
    Text::new("Previous view", "Voriger Blick"),
    Text::new(
        "Goes back to where the view was before it was turned, moved or zoomed, up to ten steps.",
        "Geht dahin zurück, wo die Ansicht vor dem Drehen, Verschieben oder Zoomen war, bis zu zehn Schritte.",
    ),
    Some("Alt+Left"),
);

pub const AFTER: frato_command::CommandSpec = view(
    "view.look_after",
    Text::new("lookon", "blickvor"),
    Text::new("Next view", "Nächster Blick"),
    Text::new(
        "Goes on again after steps back.",
        "Geht nach Schritten zurück wieder vor.",
    ),
    Some("Alt+Right"),
);

pub const NEAR: frato_command::CommandSpec = view(
    "view.near",
    Text::new("closer", "heran"),
    Text::new("Closer to what is chosen", "Heran an das Ausgewählte"),
    Text::new(
        "Fills the view with what is chosen, the next time with the face that was clicked, then goes back.",
        "Füllt die Ansicht mit dem Ausgewählten, beim nächsten Mal mit der angeklickten Fläche, dann geht es zurück.",
    ),
    Some("Alt+Up"),
);

#[derive(Debug, Default)]
pub struct Looks {
    /// The oldest first.
    kept: Vec<Camera>,
    /// Which of them is shown or was shown last.
    at: usize,
    /// Where the view stands and since when.
    now: Option<(Camera, f64)>,
}

impl Looks {
    /// Takes in what is seen at a time in seconds. While the view flies from one place to another it rests nowhere.
    pub fn see(&mut self, camera: &Camera, is_flying: bool, time: f64) {
        if let Some((there, since)) = self.now
            && !there.is_like(camera)
        {
            // Nothing is drawn while nothing moves, so a rest is known only when it ends.
            if time - since >= REST {
                self.keep(there);
            }
            self.now = None;
        }
        if is_flying {
            self.now = None;
        } else if self.now.is_none() {
            self.now = Some((*camera, time));
        }
    }

    /// Another drawing has other places.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// A place comes after the one shown last, and what was before it by steps back is gone.
    fn keep(&mut self, camera: Camera) {
        if self
            .kept
            .get(self.at)
            .is_some_and(|own| own.is_like(&camera))
        {
            return;
        }
        self.kept.truncate(self.at + 1);
        self.kept.push(camera);
        if self.kept.len() > MOST + 1 {
            self.kept.remove(0);
        }
        self.at = self.kept.len() - 1;
    }

    /// Where to go for one of the two commands. `camera` is what is seen now.
    pub fn go(&mut self, id: &str, camera: &Camera, is_flying: bool) -> Result<Camera, Message> {
        if !is_flying {
            self.keep(*camera);
        }
        let place = if id == BEFORE.id {
            self.at.checked_sub(1)
        } else {
            Some(self.at + 1)
        };
        let found = place.and_then(|place| Some((place, *self.kept.get(place)?)));
        let (place, camera) = found.ok_or_else(|| {
            if id == BEFORE.id {
                Message::new("There is no earlier look.", "Weiter zurück geht es nicht.")
            } else {
                Message::new("There is no later look.", "Weiter vor geht es nicht.")
            }
        })?;
        self.at = place;
        self.now = None;
        Ok(camera)
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    fn turned(yaw: f64) -> Camera {
        Camera {
            yaw,
            ..Camera::default()
        }
    }

    #[test]
    fn steps_back_lead_to_the_places_where_the_view_has_rested() {
        let mut looks = Looks::default();
        // (time, angle, flying): it rests at 0, is turned by hand to 1 with a short stop on the way, and flies to 2.
        for (time, yaw, is_flying) in [
            (0.0, 0.0, false),
            (5.0, 0.3, false),
            (5.2, 0.6, false),
            (5.3, 1.0, false),
            (9.0, 1.0, false),
            (9.1, 1.5, true),
            (12.0, 1.7, true),
            (12.1, 2.0, false),
        ] {
            looks.see(&turned(yaw), is_flying, time);
        }
        let step = |looks: &mut Looks, spec: &str, from: f64, is_flying| {
            let to = looks.go(spec, &turned(from), is_flying);
            to.ok().map(|camera| camera.yaw)
        };
        assert_eq!(step(&mut looks, BEFORE.id, 2.0, false), Some(1.0));
        // Pressed again on the way there, and then once too often.
        assert_eq!(step(&mut looks, BEFORE.id, 1.8, true), Some(0.0));
        assert_eq!(step(&mut looks, BEFORE.id, 0.0, false), None);
        // The same place, once round.
        assert_eq!(step(&mut looks, AFTER.id, TAU, false), Some(1.0));
        // From here another way is taken: 2 is no longer ahead, 1 is behind.
        looks.see(&turned(1.0), false, 20.0);
        looks.see(&turned(7.0), false, 25.0);
        assert_eq!(step(&mut looks, AFTER.id, 7.0, false), None);
        assert_eq!(step(&mut looks, BEFORE.id, 7.0, false), Some(1.0));

        // Ten steps and no more.
        for place in 10..40 {
            looks.keep(turned(f64::from(place)));
        }
        let back = |looks: &mut Looks| step(looks, BEFORE.id, 39.0, true);
        let all: Vec<f64> = std::iter::from_fn(|| back(&mut looks)).collect();
        assert_eq!((all.len(), all.last()), (10, Some(&29.0)));
    }
}
