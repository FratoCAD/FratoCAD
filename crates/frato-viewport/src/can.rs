//! A can of building foam in the hand. While it is there the left button foams and nothing goes to the model; what
//! moves the view does so as always.

use egui::PointerButton::{Middle, Primary, Secondary};
use frato_geom::DVec2;

use crate::camera::Camera;
use crate::foam::{Foam, Nozzle};
use crate::input::{Button, DragAction, MouseScheme};
use crate::scene::Scene;
use crate::widget::ViewportState;

/// What somebody needs to draw the can.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanView {
    /// Where the tube points to, on the screen. None while the pointer is not over the view.
    pub tip: Option<egui::Pos2>,
    pub sprays: bool,
    pub is_empty: bool,
}

#[derive(Default)]
pub(crate) struct Can {
    pub foam: Foam,
    /// When the foam was looked after last.
    time: Option<f64>,
    tip: Option<egui::Pos2>,
    sprays: bool,
    /// The button that moves the view.
    holds: Option<egui::PointerButton>,
}

/// What the pointer does to the view while the can is in the hand.
pub(crate) enum Hold {
    Take(DragAction),
    Go,
    None,
}

fn buttons() -> [(Button, egui::PointerButton); 3] {
    [
        (Button::Left, Primary),
        (Button::Middle, Middle),
        (Button::Right, Secondary),
    ]
}

impl Can {
    /// Looks at the buttons. The view is moved by those that always do.
    pub fn hold(&mut self, ui: &egui::Ui, response: &egui::Response, scheme: &MouseScheme) -> Hold {
        let is_over = response.contains_pointer();
        let moves = |button: Button, alt: bool| {
            let action = scheme.drag_action(button, alt);
            matches!(action, DragAction::Orbit | DragAction::Pan).then_some(action)
        };
        let (tip, begun, held, foams) = ui.input(|input| {
            let (pointer, alt) = (&input.pointer, input.modifiers.alt);
            let begun = buttons().into_iter().find_map(|(button, own)| {
                let action = moves(button, alt)?;
                (is_over && pointer.button_pressed(own)).then_some((own, action))
            });
            let held = self.holds.is_some_and(|own| pointer.button_down(own));
            let foams = pointer.button_down(Primary)
                && response.is_pointer_button_down_on()
                && moves(Button::Left, alt).is_none();
            (pointer.latest_pos(), begun, held, foams)
        });
        self.tip = tip.filter(|_| is_over);
        self.sprays = foams && self.tip.is_some() && self.holds != Some(Primary);
        if let Some((own, action)) = begun.filter(|_| !held) {
            self.holds = Some(own);
            return Hold::Take(action);
        }
        if held {
            return Hold::Go;
        }
        self.holds = None;
        Hold::None
    }

    /// Lets the time since the last picture go by. True as long as something moves.
    pub fn go_on(&mut self, scene: &Scene, camera: &Camera, rect: egui::Rect, now: f64) -> bool {
        let before = self.time.replace(now);
        if !self.sprays && self.foam.is_at_rest() {
            return false;
        }
        let nozzle = self.tip.filter(|_| self.sprays).map(|tip| Nozzle {
            camera,
            size: DVec2::new(rect.width().into(), rect.height().into()),
            at: DVec2::new((tip.x - rect.min.x).into(), (tip.y - rect.min.y).into()),
        });
        let seconds = before.map_or(0.0, |before| now - before);
        self.foam.advance(scene, seconds, nozzle.as_ref());
        true
    }

    fn view(&self) -> CanView {
        CanView {
            tip: self.tip,
            sprays: self.sprays,
            is_empty: self.foam.is_empty(),
        }
    }
}

impl ViewportState {
    /// Gives the pointer a can of building foam. From now on the left button foams.
    pub fn take_can(&mut self) {
        self.stop_zoom_box();
        self.can.get_or_insert_default();
    }

    /// The can is gone and all the foam with it, whatever is going on.
    pub fn put_can_away(&mut self) {
        self.is_spent |= self.can.take().is_some();
    }

    pub fn can(&self) -> Option<CanView> {
        self.can.as_deref().map(Can::view)
    }
}
