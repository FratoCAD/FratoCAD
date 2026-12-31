//! The contract between the session, which owns the model and runs commands, and its front ends:
//! window, command line, scripts and tests. It holds descriptions, read-only views and how numbers,
//! texts and colours are written, no logic.

pub mod colour;
pub mod coverage;
mod drawing;
mod names;
mod sheet;
mod spec;
mod text;
mod view;

use serde_json::Value;

pub use drawing::{
    DrawingState, DrawingView, DrawnCircle, DrawnFill, DrawnLine, DrawnNumber, DrawnPiece,
    DrawnSheet, DrawnText, DrawnThing, DrawnView, PlanSetView, ViewShows,
};
pub use names::{former_name, german_name, typed_name};
pub use sheet::{
    ChangeView, ProjectView, SheetImage, SheetPicture, SheetText, SheetView, TitleBlockView,
    TitleFieldView, TitleFormView, TitleKind, TitleRowView,
};
pub use spec::{Choice, CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec, PathAccess};
pub use text::{Language, Message, Next, Text, group_notes, number, plural};
pub use view::{
    AidView, Among, AssemblyView, BalanceView, ByRuleView, CatalogPartView, CatalogView, Cell,
    Column, ConstructionView, CuttingChoice, DetailGroupView, DetailPartView, DetailPicture,
    DetailView, DocumentState, ElementKind, ElementView, FieldView, InsulationBy, InsulationChoice,
    JointView, LayoutColumn, LayoutField, LayoutView, LiftView, ListColumn, ListKind, ListRow,
    ListView, MaterialView, NameView, ObjectRef, PartFilter, PictureShape, PlaceView,
    PlanLayerView, PlanView, PresetView, SavedViewView, Table,
};

/// A column offered by the selection panel. Keys are canonical, labels in the host language.
#[derive(Clone, Debug)]
pub struct SelectionAttribute {
    pub key: String,
    pub label: String,
    pub measure: bool,
}

/// One tick in the active column. Send the key unchanged in the array under `where`.
#[derive(Clone, Debug)]
pub struct SelectionValue {
    pub key: Value,
    pub label: String,
    pub colour: Option<[u8; 3]>,
    pub count: usize,
}

/// The selection if all nonempty rounds were applied now. Includes hidden joined companions.
#[derive(Clone, Debug, Default)]
pub struct SelectionPreview {
    pub attributes: Vec<SelectionAttribute>,
    pub values: Vec<SelectionValue>,
    pub selected: Vec<u64>,
    pub refusal: Option<Message>,
}

/// What a front end needs from the session.
///
/// `execute` never opens a dialog. If it fails, the model is unchanged; if it changes the model,
/// one undo step takes it back.
pub trait CommandHost {
    fn specs(&self) -> &[CommandSpec];

    /// The language of the person at the window. Names of parts, lists, sheets and files come out in it,
    /// unless a command says another one.
    fn speak(&mut self, language: Language) {
        let _ = language;
    }

    /// `Err` holds the reason shown next to a disabled command.
    fn available(&self, id: &str) -> Result<(), CommandError>;

    fn execute(&mut self, id: &str, params: &Value) -> Result<Outcome, CommandError>;

    /// Works beside the caller on what this command would let it wait for. True as long as that goes on; ask
    /// again until it is false, then [`Self::execute`] with the same parameters answers at once. If the drawing
    /// changes meanwhile, the work starts anew by itself. Who does not call this waits, and gets the same answer.
    fn prepare(&mut self, id: &str, params: &Value) -> bool {
        let _ = (id, params);
        false
    }

    /// What a person should hear before this command runs, such as that it will draw very many sheets. The window asks it
    /// after a click, not for a typed line. [`Self::execute`] never asks: it says the same in its answer.
    fn question(&mut self, id: &str, params: &Value) -> Option<Message> {
        let _ = (id, params);
        None
    }

    /// Ends what [`Self::prepare`] works on; nothing is kept of it.
    fn stop_preparing(&mut self) {}

    fn document(&self) -> DocumentState;

    /// Folder of the last drawing saved or opened, also while starting a new one.
    fn drawing_folder(&self) -> Option<std::path::PathBuf> {
        self.document().path?.parent().map(std::path::PathBuf::from)
    }

    fn elements(&self) -> Vec<ElementView>;

    /// Pass the `rounds` object of `edit.select`. A final empty `where` only asks for counts.
    /// Use an empty active key to get the attributes alone.
    fn selection_preview(&self, rounds: &Value, active: &str) -> SelectionPreview {
        let _ = (rounds, active);
        SelectionPreview::default()
    }

    /// The selected elements in the order in which they were chosen.
    fn chosen(&self) -> Vec<u64> {
        let elements = self.elements().into_iter();
        let selected = elements.filter(|element| element.selected);
        selected.map(|element| element.id).collect()
    }

    /// Where an element lies in the world. `None` if there is no such element.
    fn place(&self, element: u64) -> Option<PlaceView> {
        let _ = element;
        None
    }

    /// How long the finished timber is from its first to its last point, tenons included, not rounded. What has no
    /// finished length of its own, such as a panel, is as long as drawn. None while its solid is still being
    /// worked out, and if there is no such element.
    fn finished_length(&self, element: u64) -> Option<f64> {
        let _ = element;
        None
    }

    /// From where to where the finished element goes along its axis, tenons and cuts included: millimetres from
    /// [`PlaceView::start`]. None for a panel, and as long as it is not worked out. Never waits.
    fn reaches(&self, element: u64) -> Option<(f64, f64)> {
        let _ = element;
        None
    }

    fn joints(&self) -> Vec<JointView>;

    /// Whether the joints and the lengths to saw are those of the drawing as it is now. While this is false they may
    /// still be those from before the last change. Never waits.
    fn is_worked_out(&self) -> bool {
        true
    }

    /// The lists the session can make, the most usual one first.
    fn lists(&self) -> Vec<ListKind> {
        Vec::new()
    }

    /// How the lists are made up that have columns to choose, the delivered ones first.
    fn layouts(&self) -> Vec<LayoutView> {
        Vec::new()
    }

    /// The fields that a column of them can show.
    fn layout_fields(&self) -> Vec<LayoutField> {
        Vec::new()
    }

    /// One of [`Self::lists`] with the exact volumes of the solids, for all parts or for those whose
    /// group fits the pattern (`*` stands for any text). Waits until the solids are built.
    fn list(&self, id: &str, group: Option<&str>) -> Result<ListView, CommandError> {
        let only = PartFilter {
            group,
            ..PartFilter::default()
        };
        self.list_of(id, only)
    }

    /// The same for the parts that a filter leaves.
    fn list_of(&self, id: &str, only: PartFilter<'_>) -> Result<ListView, CommandError> {
        let _ = only;
        Err(CommandError::Unknown(id.to_owned()))
    }

    /// The plan that `list.cutting` or `list.boards` would write, bars or boards of one kind in a row. Waits until the solids are built.
    fn cutting_plan(
        &self,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        let _ = (choice, only);
        Err(CommandError::Unknown("list.cutting".to_owned()))
    }

    /// The list that `list.insulation` would write. Waits until the solids are built.
    fn insulation_list(
        &self,
        choice: &InsulationChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        let _ = (choice, only);
        Err(CommandError::Unknown("list.insulation".to_owned()))
    }

    /// What of a choice for a plan cannot be, by the name of the parameter, with the reason that the command gives.
    fn check_cutting(&self, choice: &CuttingChoice) -> Vec<(&'static str, Message)> {
        let _ = choice;
        Vec::new()
    }

    /// Whether a text is good for this parameter of a command, with the reason that the command gives. What nothing is
    /// known about is good.
    fn check_text(&self, command: &str, param: &str, text: &str) -> Result<(), Message> {
        let _ = (command, param, text);
        Ok(())
    }

    /// The names of the storeys, from the lowest one up.
    fn storeys(&self) -> Vec<String> {
        Vec::new()
    }

    /// The names of the symbols for plans that the user keeps.
    fn symbols(&self) -> Vec<String> {
        Vec::new()
    }

    /// The presets of the drawing, by command and name.
    fn presets(&self) -> Vec<PresetView> {
        Vec::new()
    }

    /// The assemblies of the drawing, in id order.
    fn assemblies(&self) -> Vec<AssemblyView> {
        Vec::new()
    }

    /// What was copied last, as the text that goes into the clipboard of the system.
    fn clipboard(&self) -> Option<String> {
        None
    }

    /// Takes a text from the clipboard of the system. Refused if there are no parts in it.
    fn set_clipboard(&mut self, text: &str) -> Result<(), Message> {
        let _ = text;
        Err(no_parts())
    }

    /// The parts that the user keeps for all drawings. Read once, after every change
    /// and by `catalog.list`; see [`Self::look_at_catalog`] for what others change.
    fn catalog(&self) -> CatalogView {
        CatalogView::default()
    }

    /// Has the catalogue read anew if somebody else changed its folder. For when somebody comes back to it.
    fn look_at_catalog(&mut self) {}

    /// The remark of a part of the catalogue. Opens its file.
    fn catalog_remark(&self, part: &str) -> Option<String> {
        let _ = part;
        None
    }

    /// The names of the steel profiles that go by their size, for choosing one.
    fn steel_profiles(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether elements that are joined move, copy and are selected together.
    fn joins(&self) -> bool {
        false
    }

    /// The walls of the drawing and whatever else follows a few values, in id order.
    fn constructions(&self) -> Vec<ConstructionView> {
        Vec::new()
    }

    /// How the element of a wall or floor hangs at the crane whose parts are selected. None if anything else is
    /// selected, or as long as its solids are not built.
    fn balance(&self) -> Option<BalanceView> {
        None
    }

    /// The groups of construction details: those of the drawing, then those kept for all drawings, then
    /// those that come with the program.
    fn detail_groups(&self) -> Vec<DetailGroupView> {
        Vec::new()
    }

    /// A picture of each detail of the group with this id, in the order of its details.
    fn detail_pictures(&self, group: &str) -> Vec<DetailPicture> {
        let _ = group;
        Vec::new()
    }

    /// The assemblies with their parts, volume and weight.
    fn assembly_list(&self) -> Result<Table, CommandError> {
        Ok(Table::default())
    }

    /// The saved views of the drawing, in the order they were saved.
    fn saved_views(&self) -> Vec<SavedViewView> {
        Vec::new()
    }

    /// The plans that are kept in the drawing, in the order of their tabs.
    fn drawings(&self) -> Vec<DrawingView> {
        Vec::new()
    }

    /// The sets that plans are put together in.
    fn plan_sets(&self) -> Vec<PlanSetView> {
        Vec::new()
    }

    /// The picture of a plan. Never waits: while it is worked out, the last one stands there. None if there is no such
    /// plan.
    fn drawing_sheet(&mut self, drawing: u64) -> Option<DrawingState> {
        let _ = drawing;
        None
    }

    /// The part that is seen at this place of the paper, in front of all others.
    fn drawing_part_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<u64> {
        let _ = (drawing, place);
        None
    }

    /// How the part is called whose edge a plan shows at a place on the paper.
    fn drawing_name_at(&mut self, drawing: u64, place: [f64; 2]) -> Option<String> {
        let _ = (drawing, place);
        None
    }

    /// How a plan writes a number that a command is about to put on it, so that a look at it beforehand says the same.
    /// `says` are the values of that command, as far as there are any.
    fn drawing_number(
        &mut self,
        drawing: u64,
        number: DrawnNumber,
        says: &serde_json::Value,
    ) -> Option<String> {
        let _ = (drawing, number, says);
        None
    }

    /// The construction aids of the drawing.
    fn aids(&self) -> Vec<AidView> {
        Vec::new()
    }

    /// The plans that lie under the model.
    fn plans(&self) -> Vec<PlanView> {
        Vec::new()
    }

    /// The table of names: the rows of the user, then the built-in ones.
    fn names(&self) -> Vec<NameView> {
        Vec::new()
    }

    /// The list of materials: the rows of the drawing, then of the profile, then those that ship.
    fn materials(&self) -> Vec<MaterialView> {
        Vec::new()
    }

    /// The project, the firm and the title blocks: what every sheet says besides what is drawn on it.
    fn sheet_view(&self) -> SheetView {
        SheetView::default()
    }

    /// The title block of this name as it comes onto a sheet of this kind. An empty name means the delivered one.
    fn title_picture(&self, name: &str, kind: TitleKind) -> Option<SheetPicture> {
        let _ = (name, kind);
        None
    }

    /// The own fields of the drawing with their titles and the values in use.
    fn fields(&self) -> Vec<FieldView> {
        Vec::new()
    }
}

/// The end of a timber nearer to a click or goal. All three stations are along the drawn axis;
/// the two ends are those of the finished wood. At the middle the far end wins.
pub fn nearer_start((from, to): (f64, f64), at: f64) -> bool {
    at < from.midpoint(to)
}

/// How the text begins that parts lie in the clipboard as.
pub const CLIPBOARD_HEAD: &str = "FratoCAD 1";

/// What to say of a clipboard without parts.
pub fn no_parts() -> Message {
    Message::new(
        "There are no parts in the clipboard. Copy some with Ctrl+C first.",
        "In der Zwischenablage sind keine Teile. Erst welche mit Strg+C kopieren.",
    )
}

/// What a command did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub created: Vec<ObjectRef>,
    pub changed: Vec<ObjectRef>,
    pub removed: Vec<ObjectRef>,
    /// The answer of a command that asks something, otherwise null.
    pub value: Value,
    /// Remarks for the user, such as a joint that lost its partner.
    pub notes: Vec<Message>,
    /// What the remarks leave out to stay short. The window shows it among its messages only.
    pub details: Vec<Message>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CommandError {
    #[error("unknown command: {0}")]
    Unknown(String),
    #[error("{name}: {message}")]
    BadParameter { name: String, message: Message },
    /// The command exists but cannot run now, for example because nothing is selected.
    #[error("{0}")]
    NotAvailable(Message),
    /// The command ran and was refused; the model is unchanged.
    #[error("{0}")]
    Refused(Message),
}
