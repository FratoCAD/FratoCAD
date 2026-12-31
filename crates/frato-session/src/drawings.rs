//! Plans that are kept in the drawing: what they show, how they lie on their paper, and what was moved or hidden by hand.
//! The behaviour is in `docs/specs/drawings.md`.
//!
//! A plan is drawn anew from the parts whenever it is asked for, and what was changed by hand hangs on the keys of the
//! things (`frato_drawing::Thing`), never on lines. So it follows the parts.

mod anchor;
mod by_wall;
mod commands;
pub(crate) mod fasteners;
mod fixings;
mod hold;
mod in_line;
mod kept;
mod loose;
mod measuring;
mod of_part;
mod on_side;
mod on_wall;
mod own;
mod own_commands;
mod own_specs;
mod picture;
mod pictures;
mod places;
mod plan_sets;
mod seen;
mod settling;
mod shortened;
mod shown;
mod specs;
mod stored;
mod storey;
pub(crate) use storey::storeys_now;
mod turned;
mod views;
mod words;

use frato_command::CommandError;

use crate::commands::not_available;
use crate::modules::Module;
use crate::session::Session;

pub(crate) use own::symbols::Symbols;
pub(crate) use picture::Pictures;
pub(crate) use settling::PlanChanges;
pub(crate) use stored::Drawings;
pub(crate) use words::said_unlabelled;

pub(crate) static MODULE: Module = Module {
    specs: specs::SPECS,
    run: |session, id, args| match id {
        "drawing.new" => session.drawing_new(args),
        "drawing.ground_plan" => session.drawing_ground_plan(args),
        "drawing.permit" => session.drawing_permit(args),
        "drawing.plan_set" => session.drawing_plan_set(args),
        "drawing.keep" => session.drawing_keep(args),
        "drawing.list" => Ok(session.drawing_list()),
        "drawing.things" => session.drawing_things(args),
        "drawing.edit" => session.drawing_edit(args),
        "drawing.copy" => session.drawing_copy(args),
        "drawing.delete" => session.drawing_delete(args),
        "drawing.print" => session.drawing_print(args),
        "drawing.move" => session.drawing_move(args),
        "drawing.hide" => session.drawing_hide(args),
        "drawing.show" => session.drawing_show(args),
        "drawing.reset" => session.drawing_reset(args),
        "drawing.view_add" => session.drawing_view_add(args),
        "drawing.view_edit" => session.drawing_view_edit(args),
        "drawing.view_delete" => session.drawing_view_delete(args),
        "drawing.arrange" => session.drawing_arrange(args),
        "drawing.measure" => session.drawing_measure(args),
        "drawing.dimension" => session.drawing_dimension(args),
        "drawing.angle" => session.drawing_angle(args),
        "drawing.diameter" => session.drawing_diameter(args),
        "drawing.level" => session.drawing_level(args),
        "drawing.chain" => session.drawing_chain(args),
        "drawing.line" => session.drawing_line(args),
        "drawing.shape" => session.drawing_shape(args),
        "drawing.area" => session.drawing_area(args),
        "drawing.text" => session.drawing_text(args),
        "drawing.note" => session.drawing_note(args),
        "drawing.sign" => session.drawing_sign(args),
        "drawing.picture" => session.drawing_picture(args),
        "drawing.set" => session.drawing_set(args),
        "drawing.group" => session.drawing_group(args),
        "drawing.copy_things" => session.drawing_copy_things(args),
        "drawing.order" => session.drawing_order(args),
        "drawing.symbol_save" => session.drawing_symbol_save(args),
        "drawing.symbol_put" => session.drawing_symbol_put(args),
        "drawing.remove" => session.drawing_remove(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available,
};

fn available(session: &Session, id: &str, _: bool) -> Result<(), CommandError> {
    let doc = session.history.state();
    match id {
        "drawing.new" | "drawing.ground_plan" | "drawing.permit" => session.need_elements(),
        "drawing.list" => Ok(()),
        "drawing.keep" if doc.printed_plans.is_empty() && doc.printed.is_empty() => {
            Err(not_available(
                "No plan has been printed from this drawing yet. drawplan makes one that is kept.",
                "Aus dieser Zeichnung wurde noch kein Plan gedruckt. „planzeichnen“ legt einen an, der erhalten bleibt.",
            ))
        }
        "drawing.keep" => Ok(()),
        _ if doc.drawings.is_empty() => Err(not_available(
            "There is no plan in this drawing yet. drawplan makes one.",
            "In dieser Zeichnung gibt es noch keinen Plan. „planzeichnen“ legt einen an.",
        )),
        _ => Ok(()),
    }
}
