//! Which file holds which commands. A new group of commands is a file with its own [`Module`] and
//! one more line in `MODULES`.

use std::sync::LazyLock;

use frato_command::{CommandError, CommandSpec, Outcome};

use crate::params::Args;
use crate::session::Session;

/// Commands that belong together.
pub(crate) struct Module {
    pub specs: &'static [CommandSpec],
    /// Carries out the command with this id; the parameters are checked.
    pub run: fn(&mut Session, &str, &Args) -> Result<Outcome, CommandError>,
    /// Why the command cannot be used now, if so. With the flag, commands that work on the selection
    /// are also unavailable while nothing is selected.
    pub available: fn(&Session, &str, bool) -> Result<(), CommandError>,
}

/// One line per group, so that two people can each add one.
static MODULES: &[&Module] = &[
    &crate::commands::MODULE,
    &crate::changing::MODULE,
    &crate::converting::MODULE,
    &crate::steel_beams::MODULE,
    &crate::stretching::MODULE,
    &crate::rolling::MODULE,
    &crate::aligning::MODULE,
    &crate::cutting_up::MODULE,
    &crate::reaching::MODULE,
    &crate::body_axes::MODULE,
    &crate::lists::MODULE,
    &crate::boards::MODULE,
    &crate::insulation_list::MODULE,
    &crate::element_screws_list::MODULE,
    &crate::own_lists::MODULE,
    &crate::presets::MODULE,
    &crate::numbers::MODULE,
    &crate::exchange::MODULE,
    &crate::mesh_files::MODULE,
    &crate::btlx_import::MODULE,
    &crate::cadwork::MODULE,
    &crate::step_import::MODULE,
    &crate::bringing_in::MODULE,
    &crate::clipboard::MODULE,
    &crate::catalog::MODULE,
    &crate::checks::MODULE,
    &crate::protractor::MODULE,
    &crate::screw_rules::MODULE,
    &crate::assemblies::MODULE,
    &crate::alike::MODULE,
    &crate::grouping::MODULE,
    &crate::joined::MODULE,
    &crate::views::MODULE,
    &crate::aids::MODULE,
    &crate::aid_timbers::MODULE,
    &crate::fasteners::MODULE,
    &crate::hangers::MODULE,
    &crate::crossings::MODULE,
    &crate::recesses::MODULE,
    &crate::chamfers::MODULE,
    &crate::heads::MODULE,
    &crate::edges::MODULE,
    &crate::braces::MODULE,
    &crate::tongues::MODULE,
    &crate::pegs::MODULE,
    &crate::rebates::MODULE,
    &crate::project::MODULE,
    &crate::title_blocks::MODULE,
    &crate::sheets::MODULE,
    &crate::plan_sheets::MODULE,
    &crate::plan_sheets::look::MODULE,
    &crate::ground_plan::MODULE,
    &crate::permit::MODULE,
    &crate::plan_sheets::renew::MODULE,
    &crate::drawings::MODULE,
    &crate::names::MODULE,
    &crate::inheriting::MODULE,
    &crate::transferring::MODULE,
    &crate::element_labels::MODULE,
    &crate::sheathing_view::MODULE,
    &crate::names_file::MODULE,
    &crate::materials::MODULE,
    &crate::sheathing::MODULE,
    &crate::walls::MODULE,
    &crate::survey::MODULE,
    &crate::details::MODULE,
    &crate::detail_drawing::MODULE,
    &crate::elements::MODULE,
    &crate::roofs::MODULE,
    &crate::roof_elements::MODULE,
    &crate::floors::MODULE,
    &crate::floor_elements::MODULE,
    &crate::along::MODULE,
    &crate::lifting_points::MODULE,
    &crate::loads::MODULE,
    &crate::stairs::MODULE,
    &crate::canopies::MODULE,
    &crate::railings::MODULE,
    &crate::timberwalls::MODULE,
    &crate::storey_names::MODULE,
    &crate::room_names::MODULE,
    &crate::windows::MODULE,
    &crate::constructions::MODULE,
    &crate::u_value::MODULE,
    &crate::envelope::MODULE,
    &crate::building::MODULE,
    &crate::energy::MODULE,
    &crate::envelope_set::MODULE,
    &crate::plans::MODULE,
];

/// Every command of the session.
pub static SPECS: LazyLock<Vec<CommandSpec>> = LazyLock::new(|| {
    let all = MODULES.iter().flat_map(|module| module.specs);
    all.copied().collect()
});

/// The command with this id and the group that carries it out.
pub(crate) fn find(id: &str) -> Result<(&'static Module, &'static CommandSpec), CommandError> {
    let found = MODULES.iter().find_map(|module| {
        let spec = module.specs.iter().find(|spec| spec.id == id)?;
        Some((*module, spec))
    });
    found.ok_or_else(|| CommandError::Unknown(id.to_owned()))
}
