//! The mouse scheme as data, and the idle hint that is derived from it, so that the hint can never
//! disagree with what the buttons do.

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// What a short press does to the set of active elements. The window applies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    /// Only the clicked element is active (empty space: nothing is active).
    Replace,
    /// The clicked element joins the active ones.
    Add,
    /// The clicked element leaves the active ones.
    Remove,
}

/// What holding a button and dragging does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragAction {
    None,
    /// Turn the view about the point under the cursor.
    Orbit,
    Pan,
    /// Draw a selection lasso.
    Lasso,
    /// Draw a box that then fills the view.
    ZoomBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonRole {
    /// A short press without movement.
    pub press: Option<SelectMode>,
    pub drag: DragAction,
    /// The drag while Alt is held; `None` means the same as `drag`.
    pub alt_drag: Option<DragAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    German,
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseScheme {
    pub name: &'static str,
    pub left: ButtonRole,
    pub middle: ButtonRole,
    pub right: ButtonRole,
}

impl MouseScheme {
    /// Short press: left selects, right adds, middle removes. Hold and drag: left draws a
    /// lasso, right orbits, middle pans.
    pub const fn carpenter() -> Self {
        Self {
            name: "carpenter",
            left: ButtonRole {
                press: Some(SelectMode::Replace),
                drag: DragAction::Lasso,
                alt_drag: None,
            },
            middle: ButtonRole {
                press: Some(SelectMode::Remove),
                drag: DragAction::Pan,
                alt_drag: None,
            },
            right: ButtonRole {
                press: Some(SelectMode::Add),
                drag: DragAction::Orbit,
                alt_drag: None,
            },
        }
    }

    /// Left selects, middle orbits, right pans; Alt and left also orbits.
    pub const fn classic() -> Self {
        Self {
            name: "classic",
            left: ButtonRole {
                press: Some(SelectMode::Replace),
                drag: DragAction::None,
                alt_drag: Some(DragAction::Orbit),
            },
            middle: ButtonRole {
                press: None,
                drag: DragAction::Orbit,
                alt_drag: None,
            },
            right: ButtonRole {
                press: None,
                drag: DragAction::Pan,
                alt_drag: None,
            },
        }
    }

    pub fn role(&self, button: Button) -> &ButtonRole {
        match button {
            Button::Left => &self.left,
            Button::Middle => &self.middle,
            Button::Right => &self.right,
        }
    }

    /// The action of a drag with `button`, with or without Alt.
    pub fn drag_action(&self, button: Button, alt: bool) -> DragAction {
        let role = self.role(button);
        if alt { role.alt_drag } else { None }.unwrap_or(role.drag)
    }

    /// What the button does while nothing is running, for the command line.
    pub fn idle_hint(&self, button: Button, language: Language) -> String {
        let role = self.role(button);
        let de = language == Language::German;
        let name = match (button, de) {
            (Button::Left, true) => "Links",
            (Button::Middle, true) => "Mitte",
            (Button::Right, true) => "Rechts",
            (Button::Left, false) => "Left",
            (Button::Middle, false) => "Middle",
            (Button::Right, false) => "Right",
        };
        let mut parts: Vec<String> = Vec::new();
        if let Some(press) = role.press {
            parts.push(
                match (press, de) {
                    (SelectMode::Replace, true) => "Klick wählt aus",
                    (SelectMode::Add, true) => "Klick fügt hinzu",
                    (SelectMode::Remove, true) => "Klick nimmt heraus",
                    (SelectMode::Replace, false) => "click selects",
                    (SelectMode::Add, false) => "click adds",
                    (SelectMode::Remove, false) => "click removes",
                }
                .to_owned(),
            );
        }
        if let Some(text) = drag_text(role.drag, de) {
            parts.push(format!("{}{text}", if de { "Ziehen " } else { "drag " }));
        }
        if let Some(alt) = role.alt_drag
            && let Some(text) = drag_text(alt, de)
        {
            parts.push(format!(
                "Alt+{}{text}",
                if de { "Ziehen " } else { "drag " }
            ));
        }
        if parts.is_empty() {
            parts.push(if de { "keine Funktion" } else { "unused" }.to_owned());
        }
        format!("{name}: {}", parts.join(", "))
    }

    /// The wheel zooms at the cursor in every scheme.
    pub fn wheel_hint(language: Language) -> &'static str {
        match language {
            Language::German => "Rad: zoomt zum Zeiger",
            Language::English => "Wheel: zooms at the cursor",
        }
    }
}

fn drag_text(action: DragAction, de: bool) -> Option<&'static str> {
    Some(match (action, de) {
        (DragAction::None, _) => return None,
        (DragAction::Orbit, true) => "dreht die Ansicht",
        (DragAction::Pan, true) => "verschiebt die Ansicht",
        (DragAction::Lasso, true) => "wählt im Rahmen",
        (DragAction::ZoomBox, true) => "zoomt in ein Rechteck",
        (DragAction::Orbit, false) => "orbits",
        (DragAction::Pan, false) => "pans",
        (DragAction::Lasso, false) => "selects in a frame",
        (DragAction::ZoomBox, false) => "zooms to a box",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_hints_follow_the_scheme() {
        use Button::{Left, Middle, Right};
        use Language::{English, German};
        let carpenter = MouseScheme::carpenter();
        let classic = MouseScheme::classic();
        let cases = [
            (carpenter, Right, English, "Right: click adds, drag orbits"),
            (
                carpenter,
                Middle,
                German,
                "Mitte: Klick nimmt heraus, Ziehen verschiebt die Ansicht",
            ),
            (
                classic,
                Left,
                English,
                "Left: click selects, Alt+drag orbits",
            ),
            (classic, Middle, English, "Middle: drag orbits"),
        ];
        for (scheme, button, language, expected) in cases {
            assert_eq!(scheme.idle_hint(button, language), expected);
        }
    }

    #[test]
    fn alt_changes_only_buttons_that_define_it() {
        let classic = MouseScheme::classic();
        assert_eq!(classic.drag_action(Button::Left, false), DragAction::None);
        assert_eq!(classic.drag_action(Button::Left, true), DragAction::Orbit);
        assert_eq!(classic.drag_action(Button::Right, true), DragAction::Pan);
    }
}
