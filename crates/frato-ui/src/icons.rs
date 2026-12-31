//! The icons, drawn in code on a grid of 20 by 20.
//!
//! One rule for all of them: the outline is the workpiece, the tinted part is what the command adds,
//! takes away or moves. Dashes show what was there before or comes next.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::PathStroke, pos2};

use crate::theme::{self, stroke};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Beam,
    RoundBeam,
    SteelBeam,
    Panel,
    Body,
    Move,
    Copy,
    Rotate,
    Roll,
    Align,
    Length,
    /// A timber of another section.
    Resize,
    Convert,
    SteelProfile,
    /// A frame of which one side moves out.
    Stretch,
    ToFace,
    BodyAxes,
    EndCut,
    Trim,
    Tenon,
    HalfLap,
    Birdsmouth,
    Ridge,
    Drill,
    Bolt,
    /// Bolts where timbers cross.
    BoltedCrossings,
    Wall,
    /// An outline that is not square, and a diagonal of it.
    TapedOutline,
    /// A wall on a floor.
    WallAbove,
    /// One storey of a house.
    Storey,
    /// A room from above with its door, and its name in it.
    Room,
    /// A window in a wall.
    Opening,
    WallHeight,
    Studs,
    /// A window with its handle.
    Window,
    /// Its size.
    WindowSize,
    WindowList,
    /// The gaps around its frame.
    WindowFit,
    /// The outer sill and the wedge under it.
    WindowOutside,
    /// The inner sill and the boards over it.
    WindowInside,
    WindowGone,
    WallGone,
    /// A wall in two pieces, and the line between them.
    DivideWall,
    WallJoint,
    /// The same of a floor from above.
    DivideFloor,
    FloorJoint,
    /// The same of a slope of a roof.
    DivideRoof,
    RoofJoint,
    LiftingPoint,
    /// A corner of two walls from above, with the studs in it, and what happens to that.
    ChooseDetails,
    KeepDetails,
    ChangeDetail,
    DropDetails,
    DetailsOut,
    DetailsIn,
    /// A piece of wall to draw on, what was drawn there, and one part between two lines.
    SampleDetail,
    DrawDetail,
    HoldPart,
    /// A house whose roof is what is made.
    Roof,
    /// A slope that gets steeper.
    RoofPitch,
    /// Rafters between plate and ridge.
    Rafters,
    RoofGone,
    /// A roof surface with its measures.
    RoofArea,
    /// A layer that warmth goes through.
    HeatFlow,
    /// A house that heat leaves through the wall.
    HeatLoss,
    /// Its arrow with a pencil: what somebody says of it.
    HeatLossSaid,
    /// A house with thick walls and roof.
    HeatedHouse,
    /// The same with a pencil: what somebody says of it.
    HeatedHouseSaid,
    RoofOpening,
    /// A roof from the side, and a flatter one over an upright front.
    Dormer,
    /// A sloping rafter with boards, and battens on them.
    RoofLayers,
    /// A main roof from above, and a side roof that ends at it in two valleys.
    RoofJoin,
    /// A house whose wall has moved, and floor and roof on their way to it.
    Settle,
    /// A floor between two walls.
    Floor,
    /// A square left out, with a header at its end.
    FloorOpening,
    Girder,
    /// Joists that get higher.
    FloorHeight,
    /// The ends of joists under a sheet.
    Joists,
    FloorGone,
    /// Three steps on the way up.
    Stair,
    /// Steps between two heights.
    StairHeight,
    /// A string with its housings.
    StairString,
    StairGone,
    /// A sloping roof on two posts with braces.
    Canopy,
    CanopyHeight,
    CanopyGone,
    /// Posts, a handrail and balusters.
    Railing,
    /// A railing whose height changes.
    RailingHeight,
    RailingGone,
    /// Posts, rails and two braces between a sill and a plate.
    Timberwall,
    TimberwallHeight,
    TimberwallOpening,
    TimberwallGone,
    /// The parts of a wall or a roof, each by itself.
    LooseParts,
    /// A stud that goes back to its place.
    PutBack,
    Change,
    Release,
    Number,
    List,
    /// The list for the timber merchant.
    OrderList,
    /// A bar divided into pieces, the rest is left empty.
    Cutting,
    Boards,
    Insulation,
    Loads,
    LoadMove,
    LoadDelete,
    LoadSheets,
    Hardware,
    New,
    Open,
    Save,
    Export,
    ExportIfc,
    /// A body of triangles.
    ExportMesh,
    /// A beam with its joints, on the way out to a machine.
    ExportBtlx,
    ImportBtlx,
    /// A sheet of paper with a beam and its dimension line.
    Sheet,
    /// The same sheet, ticked.
    SheetCheck,
    /// Four walls seen from above with a section line through them.
    SheetPlan,
    /// Several of them.
    SheetPlans,
    /// A plan that is kept: a sheet with its title block, and what happens to it.
    Drawing,
    NewDrawing,
    GroundDrawing,
    KeepDrawing,
    /// Sheets behind each other: with a house on the first, and with a bracket around them.
    PermitDrawing,
    PlanSet,
    DrawingList,
    DrawingThings,
    EditDrawing,
    CopyDrawing,
    DropDrawing,
    PrintDrawing,
    /// A dimension line on a sheet: moved, hidden, shown again and back at its place.
    MoveOnDrawing,
    HideOnDrawing,
    ShowOnDrawing,
    ResetDrawing,
    /// A view on a plan, a gable between four corners: added, set up, taken away, and several in good order.
    AddPlanView,
    EditPlanView,
    DropPlanView,
    ArrangePlan,
    /// Dimensions for a whole view in one go.
    MeasureView,
    /// What somebody puts on a sheet by hand, and what can be done with it.
    DimensionOnDrawing,
    AngleOnDrawing,
    DiameterOnDrawing,
    HeightOnDrawing,
    LineOnDrawing,
    ArrowOnDrawing,
    ShapeOnDrawing,
    CircleOnDrawing,
    ArcOnDrawing,
    CloudOnDrawing,
    AreaOnDrawing,
    TextOnDrawing,
    NoteOnDrawing,
    SignOnDrawing,
    BarOnDrawing,
    BoltOnDrawing,
    PictureOnDrawing,
    SymbolOnDrawing,
    GroupOnDrawing,
    CopyOnDrawing,
    OrderOnDrawing,
    KeepSymbol,
    PlacesOfChain,
    SetOnDrawing,
    TakeOffDrawing,
    /// A box in space, in front of a sheet.
    BackToModel,
    SheetView,
    /// The corner of a room with a door that stands open.
    GroundPlan,
    /// The front of a house on a sheet over a second one.
    Permit,
    /// A sheet with an arrow back to it.
    SheetRenew,
    /// A house over the lines of a form.
    Project,
    /// The triangle that marks a change on a drawing.
    ProjectChange,
    DropProjectChange,
    /// A sign on two posts.
    Firm,
    Logo,
    DropLogo,
    /// A sheet with the holes of a folder.
    SheetSetup,
    /// The corner of a sheet with its title block, and what happens to that.
    TitleBlock,
    DropTitleBlock,
    TitleBlockList,
    TitleBlocksOut,
    TitleBlocksIn,
    ImportIfc,
    ImportStep,
    ImportCadwork,
    /// Three samples of material one above the other.
    Materials,
    DropMaterial,
    KeepMaterial,
    /// The samples with the bullets of a list.
    MaterialList,
    ExportMaterials,
    ImportMaterials,
    /// A small table with a plus: a list of one's own.
    OwnList,
    DropOwnList,
    OwnLists,
    ExportLists,
    ImportLists,
    /// The ribbon of a preset with an arrow.
    ExportPresets,
    ImportPresets,
    ExportNames,
    ImportNames,
    StepJoint,
    /// A brace between a post and a purlin.
    Brace,
    Tongue,
    /// A tenon in its timber with a peg.
    Pegs,
    Rebate,
    Dovetail,
    Splice,
    /// An open tenon in its slot at the corner of two timbers.
    Bridle,
    /// The end of a timber in its shoe of sheet steel.
    Hanger,
    /// A sheet with fasteners along its edges and on the stud in its middle.
    Sheathing,
    /// A fastened sheet beside the lines of a list.
    SheathingList,
    /// Two studs side by side with two screws through both.
    ElementScrews,
    /// Screws beside the lines of a list.
    ElementScrewsList,
    /// A bent sheet in the corner of post and sill.
    Bracket,
    KeepPreset,
    ForgetPreset,
    Measure,
    MeasureAngle,
    PlaneOfFace,
    PlaneOfView,
    PlaneOfPoints,
    PlaneOff,
    Agents,
    /// The manual of the program.
    Manual,
    /// Lessons in the program.
    Lessons,
    Stand,
    StepOn,
    StepBack,
    LookLeft,
    LookRight,
    Viewpoint,
    Undo,
    Redo,
    Select,
    Delete,
    Attributes,
    /// A name plate with its settings under it.
    Names,
    DropName,
    /// A timber, and around it what is added in the list.
    Oversize,
    /// A table with one column of its own.
    Field,
    /// A floor plan with a timber on it.
    Plan,
    MovePlan,
    EditPlan,
    DropPlan,
    /// A panel out of a line of the plan.
    PlanOutline,
    /// The marks of the points that the pointer snaps to, as the view draws them.
    SnapEnd,
    SnapMiddle,
    SnapCrossing,
    SnapSquare,
    SnapEdge,
    SnapAxis,
    PartAxes,
    Mouse,
    /// A timber with a plate that has words on it.
    PartLabels,
    BuildingState,
    ShowSheathing,
    /// Something is written into that column.
    FieldValue,
    DropField,
    Eye,
    EyeOff,
    /// One is left, the others are gone.
    Isolate,
    /// What was shown before, and after.
    ShownBefore,
    ShownAfter,
    SelectLike,
    ByAttribute,
    /// What is written on one tag goes over to another.
    Inherit,
    /// What sits on one timber sits on another one too.
    Transfer,
    Divide,
    Mirror,
    Split,
    CutUp,
    Merge,
    PlaneCut,
    Notch,
    Recess,
    Chamfer,
    Head,
    EdgeProfile,
    Outline,
    RectangleByPoints,
    /// A house seen from above, and so on. What one looks from is marked where it needs to be.
    FromTop,
    FromBottom,
    FromFront,
    FromBack,
    FromLeft,
    FromRight,
    FromSpace,
    Fit,
    Projection,
    Display,
    /// A box as lines, without the hidden ones, in one colour, and of wood.
    Wireframe,
    HiddenLines,
    InColour,
    OfMaterial,
    Search,
    Sun,
    SidePanel,
    LowerPanel,
    Arrange,
    /// A wheel with teeth.
    Settings,
    Close,
    Check,
    Error,
    Remark,
    Up,
    Down,
    Target,
    CheckNumbers,
    AssignNumber,
    /// Two bodies in the same place.
    Clash,
    /// Something done with an assembly, which is drawn as a small truss.
    NewAssembly,
    /// Several beside each other.
    NewAssemblies,
    AddToAssembly,
    TakeFromAssembly,
    Dissolve,
    EditAssembly,
    /// One is as the other.
    AlikeAssemblies,
    SelectAssembly,
    NumberAssemblies,
    ListAssemblies,
    /// Two parts that stay together, or no longer do.
    Together,
    Apart,
    KeepTogether,
    KeepView,
    KeepViews,
    RecallView,
    RenameView,
    DropView,
    AidLine,
    AidPoint,
    AidRectangle,
    AidGrid,
    AidTimber,
    AidDimension,
    DropAid,
    DropAids,
    /// The model cut open, with the near half taken away.
    Section,
    SectionBox,
    SectionInwards,
    SectionOutwards,
    SectionTurned,
    SectionAtAxis,
    SectionSlab,
    SectionOff,
    LookAtFace,
    ZoomBox,
    LookBefore,
    LookAfter,
    LookCloser,
    /// The model as a drawing on paper.
    OnPaper,
    /// The model with its shadow.
    Look,
    SmallParts,
    Globe,
    Messages,
    /// A clipboard that takes something, and one that gives it.
    ClipIn,
    ClipOut,
    /// A part that comes into the drawing from above, and one with its base point.
    InsertDrawing,
    BasePoint,
    /// A shelf with parts, and what happens to it.
    Shelf,
    ShelfIn,
    ShelfOut,
    ShelfName,
    ShelfGone,
    ShelfRead,
    ShelfPutMaterials,
    ShelfGetMaterials,
    ShelfPutDetails,
    ShelfGetDetails,
    ShelfPutPresets,
    ShelfGetPresets,
    ShelfPutTemplate,

    /// The folder it lies in.
    ShelfFolder,
    /// A row of a tree with more behind it, and one that shows it.
    Folded,
    Unfolded,
    Structure,
    House,
    Evaluate,
    Exchange,
    /// Stands in for a command without an icon of its own.
    Letter(char),
}

impl Icon {
    /// The icon of a command. Unknown ones get the first letter of their word.
    pub fn of(id: &str, word: &str) -> Self {
        match id {
            "beam.create" => Self::Beam,
            "beam.round" => Self::RoundBeam,
            "beam.steel" => Self::SteelBeam,
            "panel.create" => Self::Panel,
            "modify.move" => Self::Move,
            "modify.copy" => Self::Copy,
            "modify.rotate" => Self::Rotate,
            "modify.roll" => Self::Roll,
            "modify.align" => Self::Align,
            "modify.length" => Self::Length,
            "modify.section" => Self::Resize,
            "modify.convert" => Self::Convert,
            "modify.profile" => Self::SteelProfile,
            "modify.stretch" => Self::Stretch,
            "modify.reach" => Self::ToFace,
            "modify.axes" => Self::BodyAxes,
            "modify.divide" => Self::Divide,
            "modify.transfer" => Self::Transfer,
            "modify.mirror" => Self::Mirror,
            "modify.split" => Self::Split,
            "modify.cut_up" => Self::CutUp,
            "modify.merge" => Self::Merge,
            "panel.outline" => Self::Outline,
            "panel.rectangle" => Self::RectangleByPoints,
            "joint.plane_cut" => Self::PlaneCut,
            "joint.notch" => Self::Notch,
            "joint.recess" => Self::Recess,
            "joint.chamfer" => Self::Chamfer,
            "joint.head" => Self::Head,
            "joint.edge_profile" => Self::EdgeProfile,
            "joint.brace" => Self::Brace,
            "joint.tongue" => Self::Tongue,
            "joint.pegs" => Self::Pegs,
            "joint.rebate" => Self::Rebate,
            "joint.end_cut" => Self::EndCut,
            "joint.trim" => Self::Trim,
            "joint.tenon" => Self::Tenon,
            "joint.half_lap" => Self::HalfLap,
            "joint.birdsmouth" => Self::Birdsmouth,
            "joint.ridge" => Self::Ridge,
            "joint.drill" => Self::Drill,
            "fastener.create" => Self::Bolt,
            "fastener.crossings" => Self::BoltedCrossings,
            "wall.create" => Self::Wall,
            "survey.outline" => Self::TapedOutline,
            "wall.above" => Self::WallAbove,
            "storey.name" => Self::Storey,
            "house.settle" => Self::Settle,
            "room.name" => Self::Room,
            "wall.opening" => Self::Opening,
            "wall.edit" => Self::WallHeight,
            "wall.frame" => Self::Studs,
            "wall.delete" => Self::WallGone,
            "wall.divide" => Self::DivideWall,
            "wall.joint" => Self::WallJoint,
            "detail.choose" => Self::ChooseDetails,
            "detail.save" => Self::KeepDetails,
            "detail.rule" => Self::ChangeDetail,
            "detail.delete" => Self::DropDetails,
            "detail.sample" => Self::SampleDetail,
            "detail.draw" => Self::DrawDetail,
            "detail.part" => Self::HoldPart,
            "file.export_details" => Self::DetailsOut,
            "file.import_details" => Self::DetailsIn,
            "windows.create" => Self::Window,
            "windows.edit" => Self::WindowSize,
            "windows.fit" => Self::WindowFit,
            "windows.outside" => Self::WindowOutside,
            "windows.inside" => Self::WindowInside,
            "windows.delete" => Self::WindowGone,
            "roof.create" => Self::Roof,
            "roof.edit" => Self::RoofPitch,
            "roof.frame" => Self::Rafters,
            "roof.delete" => Self::RoofGone,
            "floor.create" => Self::Floor,
            "floor.opening" => Self::FloorOpening,
            "floor.girder" => Self::Girder,
            "roof.opening" => Self::RoofOpening,
            "roof.dormer" => Self::Dormer,
            "roof.layers" => Self::RoofLayers,
            "roof.join" => Self::RoofJoin,
            "floor.edit" => Self::FloorHeight,
            "floor.frame" => Self::Joists,
            "floor.divide" => Self::DivideFloor,
            "floor.joint" => Self::FloorJoint,
            "roof.divide" => Self::DivideRoof,
            "roof.joint" => Self::RoofJoint,
            "element.lift" => Self::LiftingPoint,
            "floor.delete" => Self::FloorGone,
            "stair.create" => Self::Stair,
            "stair.edit" => Self::StairHeight,
            "stair.parts" => Self::StairString,
            "stair.delete" => Self::StairGone,
            "canopy.create" => Self::Canopy,
            "canopy.edit" => Self::CanopyHeight,
            "canopy.delete" => Self::CanopyGone,
            "railing.create" => Self::Railing,
            "railing.edit" => Self::RailingHeight,
            "railing.delete" => Self::RailingGone,
            "timberwall.create" => Self::Timberwall,
            "timberwall.edit" => Self::TimberwallHeight,
            "timberwall.opening" => Self::TimberwallOpening,
            "timberwall.delete" => Self::TimberwallGone,
            "list.roof" => Self::RoofArea,
            "list.windows" => Self::WindowList,
            "list.u_value" => Self::HeatFlow,
            "list.energy" => Self::HeatLoss,
            "building.mark" => Self::BuildingState,
            "energy.set" => Self::HeatLossSaid,
            "list.envelope" => Self::HeatedHouse,
            "envelope.set" => Self::HeatedHouseSaid,
            "construction.dissolve" => Self::LooseParts,
            "construction.reset" => Self::PutBack,
            "joint.edit" => Self::Change,
            "joint.delete" => Self::Release,
            "list.number" => Self::Number,
            "list.export" if matches!(word, "order list" | "bestellliste") => Self::OrderList,
            "list.export" => Self::List,
            "load.plan" => Self::Loads,
            "load.move" => Self::LoadMove,
            "load.delete" => Self::LoadDelete,
            "load.sheets" => Self::LoadSheets,
            "list.cutting" => Self::Cutting,
            "list.boards" => Self::Boards,
            "list.insulation" => Self::Insulation,
            "list.hardware" => Self::Hardware,
            "list.element_screws" => Self::ElementScrewsList,
            "wall.screws" => Self::ElementScrews,
            "list.sheathing_fasteners" => Self::SheathingList,
            "file.new" => Self::New,
            "file.open" => Self::Open,
            "file.save" | "window.save_as" => Self::Save,
            "file.export_step" => Self::Export,
            "file.export_ifc" => Self::ExportIfc,
            "file.export_mesh" => Self::ExportMesh,
            "file.export_btlx" => Self::ExportBtlx,
            "file.import_btlx" => Self::ImportBtlx,
            "sheet.part" => Self::Sheet,
            "sheet.plan" => Self::SheetPlan,
            "sheet.plans" => Self::SheetPlans,
            "window.drawing" => Self::Drawing,
            "window.model" => Self::BackToModel,
            "drawing.new" => Self::NewDrawing,
            "drawing.ground_plan" => Self::GroundDrawing,
            "drawing.keep" => Self::KeepDrawing,
            "drawing.permit" => Self::PermitDrawing,
            "drawing.plan_set" => Self::PlanSet,
            "drawing.list" => Self::DrawingList,
            "drawing.things" => Self::DrawingThings,
            "drawing.edit" => Self::EditDrawing,
            "drawing.copy" => Self::CopyDrawing,
            "drawing.delete" => Self::DropDrawing,
            "drawing.print" => Self::PrintDrawing,
            "drawing.move" => Self::MoveOnDrawing,
            "drawing.hide" => Self::HideOnDrawing,
            "drawing.show" => Self::ShowOnDrawing,
            "drawing.reset" => Self::ResetDrawing,
            "drawing.view_add" => Self::AddPlanView,
            "drawing.view_edit" => Self::EditPlanView,
            "drawing.view_delete" => Self::DropPlanView,
            "drawing.arrange" => Self::ArrangePlan,
            "drawing.measure" => Self::MeasureView,
            "drawing.dimension" => Self::DimensionOnDrawing,
            "drawing.angle" => Self::AngleOnDrawing,
            "drawing.diameter" => Self::DiameterOnDrawing,
            "drawing.level" => Self::HeightOnDrawing,
            "drawing.line" => Self::LineOnDrawing,
            "drawing.shape" => Self::ShapeOnDrawing,
            "drawing.area" => Self::AreaOnDrawing,
            "drawing.text" => Self::TextOnDrawing,
            "drawing.note" => Self::NoteOnDrawing,
            "drawing.sign" => Self::SignOnDrawing,
            "drawing.picture" => Self::PictureOnDrawing,
            "drawing.symbol_put" => Self::SymbolOnDrawing,
            "drawing.group" => Self::GroupOnDrawing,
            "drawing.copy_things" => Self::CopyOnDrawing,
            "drawing.order" => Self::OrderOnDrawing,
            "drawing.symbol_save" => Self::KeepSymbol,
            "drawing.chain" | "window.drop_places" => Self::PlacesOfChain,
            "drawing.set" => Self::SetOnDrawing,
            "drawing.remove" => Self::TakeOffDrawing,
            "sheet.view" => Self::SheetView,
            "sheet.ground_plan" => Self::GroundPlan,
            "sheet.renew" => Self::SheetRenew,
            "sheet.permit" => Self::Permit,
            "sheet.check" => Self::SheetCheck,
            "project.data" => Self::Project,
            "project.change" => Self::ProjectChange,
            "project.change_delete" => Self::DropProjectChange,
            "sheet.firm" => Self::Firm,
            "sheet.logo" => Self::Logo,
            "sheet.logo_delete" => Self::DropLogo,
            "sheet.setup" => Self::SheetSetup,
            "sheet.title" => Self::TitleBlock,
            "sheet.title_delete" => Self::DropTitleBlock,
            "sheet.titles" => Self::TitleBlockList,
            "file.export_titles" => Self::TitleBlocksOut,
            "file.import_titles" => Self::TitleBlocksIn,
            "file.import_ifc" => Self::ImportIfc,
            "file.import_step" => Self::ImportStep,
            "file.import_cadwork" => Self::ImportCadwork,
            "agents.connect" => Self::Agents,
            "help.manual" => Self::Manual,
            "help.lessons" => Self::Lessons,
            "view.turn" => Self::Viewpoint,
            "view.stand" => Self::Stand,
            "view.walk_on" => Self::StepOn,
            "view.walk_back" => Self::StepBack,
            "view.look_left" => Self::LookLeft,
            "view.look_right" => Self::LookRight,
            "joint.step" => Self::StepJoint,
            "joint.dovetail" => Self::Dovetail,
            "joint.hanger" => Self::Hanger,
            "sheathing.fasten" => Self::Sheathing,
            "joint.bracket" => Self::Bracket,
            "joint.splice" => Self::Splice,
            "joint.bridle" => Self::Bridle,
            "preset.save" => Self::KeepPreset,
            "preset.delete" => Self::ForgetPreset,
            "view.measure" => Self::Measure,
            "measure.angle" => Self::MeasureAngle,
            "view.plane_face" => Self::PlaneOfFace,
            "view.plane_view" => Self::PlaneOfView,
            "view.plane_points" => Self::PlaneOfPoints,
            "view.plane_off" => Self::PlaneOff,
            "edit.undo" => Self::Undo,
            "edit.redo" => Self::Redo,
            "edit.select" => Self::Select,
            "edit.delete" => Self::Delete,
            "edit.attributes" => Self::Attributes,
            "edit.inherit" => Self::Inherit,
            "material.set" => Self::Materials,
            "material.delete" => Self::DropMaterial,
            "material.keep" => Self::KeepMaterial,
            "material.list" => Self::MaterialList,
            "list.layout" => Self::OwnList,
            "list.layout_delete" => Self::DropOwnList,
            "list.layouts" => Self::OwnLists,
            "file.export_layouts" => Self::ExportLists,
            "file.import_layouts" => Self::ImportLists,
            "file.export_presets" => Self::ExportPresets,
            "file.import_presets" => Self::ImportPresets,
            "file.export_materials" => Self::ExportMaterials,
            "file.import_materials" => Self::ImportMaterials,
            "file.export_names" => Self::ExportNames,
            "file.import_names" => Self::ImportNames,
            "name.set" => Self::Names,
            "name.delete" => Self::DropName,
            "name.oversize" => Self::Oversize,
            "view.labels" => Self::PartLabels,
            "view.sheathing" => Self::ShowSheathing,
            "field.set" => Self::Field,
            "field.value" => Self::FieldValue,
            "field.delete" => Self::DropField,
            "file.import_dxf" => Self::Plan,
            "plan.move" => Self::MovePlan,
            "plan.edit" => Self::EditPlan,
            "plan.delete" => Self::DropPlan,
            "plan.outline" => Self::PlanOutline,
            "snap.end" => Self::SnapEnd,
            "snap.mid" => Self::SnapMiddle,
            "snap.intersection" => Self::SnapCrossing,
            "snap.perpendicular" => Self::SnapSquare,
            "snap.edge" => Self::SnapEdge,
            "snap.axis" => Self::SnapAxis,
            "view.mouse" => Self::Mouse,
            "edit.select_like" => Self::SelectLike,
            "window.attributes" => Self::ByAttribute,
            "edit.show" | "window.show_all" => Self::Eye,
            "window.hide" => Self::EyeOff,
            "window.isolate" => Self::Isolate,
            "window.show_before" => Self::ShownBefore,
            "window.show_after" => Self::ShownAfter,
            "view.top" => Self::FromTop,
            "view.bottom" => Self::FromBottom,
            "view.front" => Self::FromFront,
            "view.back" => Self::FromBack,
            "view.left" => Self::FromLeft,
            "view.right" => Self::FromRight,
            "view.space" => Self::FromSpace,
            "view.fit" => Self::Fit,
            "view.projection" => Self::Projection,
            "view.display" => Self::Display,
            "view.wireframe" => Self::Wireframe,
            "view.hidden_lines" => Self::HiddenLines,
            "view.colour" => Self::InColour,
            "view.material" => Self::OfMaterial,
            "window.palette" => Self::Search,
            "window.shade" => Self::Sun,
            "window.inspector" => Self::SidePanel,
            "window.lists" => Self::LowerPanel,
            "window.answer" => Self::Remark,
            "window.layout" => Self::Arrange,
            "window.settings" | "window.keys" => Self::Settings,
            "list.check" => Self::CheckNumbers,
            "list.assign" => Self::AssignNumber,
            "model.check" => Self::Clash,
            "assembly.create" => Self::NewAssembly,
            "assembly.create_by" => Self::NewAssemblies,
            "assembly.add" => Self::AddToAssembly,
            "assembly.remove" => Self::TakeFromAssembly,
            "assembly.dissolve" => Self::Dissolve,
            "assembly.edit" => Self::EditAssembly,
            "assembly.alike" => Self::AlikeAssemblies,
            "assembly.select" => Self::SelectAssembly,
            "assembly.number" => Self::NumberAssemblies,
            "list.assemblies" => Self::ListAssemblies,
            "edit.join" => Self::Together,
            "edit.separate" => Self::Apart,
            "edit.join_mode" => Self::KeepTogether,
            "view.save" => Self::KeepView,
            "view.save_each" => Self::KeepViews,
            "view.restore" => Self::RecallView,
            "view.rename" => Self::RenameView,
            "view.delete" => Self::DropView,
            "aid.line" => Self::AidLine,
            "aid.point" => Self::AidPoint,
            "aid.rectangle" => Self::AidRectangle,
            "aid.grid" => Self::AidGrid,
            "aid.timber" => Self::AidTimber,
            "aid.dimension" => Self::AidDimension,
            "aid.delete" => Self::DropAid,
            "aid.clear" => Self::DropAids,
            "view.section" => Self::Section,
            "view.section_box" => Self::SectionBox,
            "view.section_in" => Self::SectionInwards,
            "view.section_out" => Self::SectionOutwards,
            "view.section_turn" => Self::SectionTurned,
            "view.section_axis" => Self::SectionAtAxis,
            "view.section_slab" => Self::SectionSlab,
            "view.section_off" => Self::SectionOff,
            "view.face" | "view.along_length" | "view.along_width" | "view.along_height" => {
                Self::LookAtFace
            }
            "view.zoom" => Self::ZoomBox,
            "view.look_before" => Self::LookBefore,
            "view.look_after" => Self::LookAfter,
            "view.near" => Self::LookCloser,
            "view.paper" => Self::OnPaper,
            "view.look" => Self::Look,
            "view.axis_colours" => Self::SnapAxis,
            "view.part_axes" => Self::PartAxes,
            "view.fasteners" => Self::SmallParts,
            "window.language" => Self::Globe,
            "window.messages" => Self::Messages,
            "window.list" => Self::LowerPanel,
            "clipboard.copy" => Self::ClipIn,
            "clipboard.paste" => Self::ClipOut,
            "file.insert" => Self::InsertDrawing,
            "file.part" => Self::BasePoint,
            "window.catalog" => Self::Shelf,
            "catalog.save" => Self::ShelfIn,
            "catalog.insert" => Self::ShelfOut,
            "catalog.edit" => Self::ShelfName,
            "catalog.delete" => Self::ShelfGone,
            "catalog.put_materials" => Self::ShelfPutMaterials,
            "catalog.get_materials" => Self::ShelfGetMaterials,
            "catalog.put_details" => Self::ShelfPutDetails,
            "catalog.get_details" => Self::ShelfGetDetails,
            "catalog.put_presets" => Self::ShelfPutPresets,
            "catalog.get_presets" => Self::ShelfGetPresets,
            "catalog.put_template" => Self::ShelfPutTemplate,
            "catalog.list" => Self::ShelfRead,
            "catalog.folder" => Self::ShelfFolder,
            "window.assemblies" => Self::Structure,
            "window.design" => Self::Beam,
            "window.connect" => Self::Tenon,
            "window.parts" => Self::House,
            "window.evaluate" => Self::Evaluate,
            "window.exchange" => Self::Exchange,
            _ => Self::Letter(word.chars().next().unwrap_or('?')),
        }
    }
}

type Points<'a> = &'a [(f32, f32)];

struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    scale: f32,
    stroke: Stroke,
    tint: Color32,
}

/// Draws the icon as large as fits into the rectangle.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let corner = rect.center() - Vec2::splat(side / 2.0);
    let pixels = painter.pixels_per_point();
    let snap = |value: f32| (value * pixels).round() / pixels;
    let pen = Pen {
        painter,
        origin: pos2(snap(corner.x), snap(corner.y)),
        scale: side / 20.0,
        stroke: Stroke::new((stroke::ICON * side / 20.0).max(1.0), color),
        tint: color.gamma_multiply(0.38),
    };
    pen.icon(icon, color);
}

impl Pen<'_> {
    fn at(&self, (x, y): (f32, f32)) -> Pos2 {
        self.origin + Vec2::new(x, y) * self.scale
    }

    fn points(&self, points: Points<'_>) -> Vec<Pos2> {
        points.iter().map(|point| self.at(*point)).collect()
    }

    fn line(&self, points: Points<'_>) {
        self.painter
            .add(Shape::line(self.points(points), self.stroke));
    }

    fn dashes(&self, points: Points<'_>) {
        self.painter.extend(Shape::dashed_line(
            &self.points(points),
            self.stroke,
            2.2 * self.scale,
            1.8 * self.scale,
        ));
    }

    /// A closed outline.
    fn outline(&self, points: Points<'_>) {
        self.painter
            .add(Shape::closed_line(self.points(points), self.stroke));
    }

    /// Tint without an outline. Convex shapes only.
    fn tint(&self, points: Points<'_>) {
        self.painter.add(Shape::convex_polygon(
            self.points(points),
            self.tint,
            PathStroke::NONE,
        ));
    }

    /// A closed, tinted outline. Convex shapes only.
    fn solid(&self, points: Points<'_>) {
        self.tint(points);
        self.outline(points);
    }

    fn circle(&self, centre: (f32, f32), radius: f32) {
        self.painter
            .circle_stroke(self.at(centre), radius * self.scale, self.stroke);
    }

    fn dot(&self, centre: (f32, f32), radius: f32) {
        self.painter
            .circle_filled(self.at(centre), radius * self.scale, self.stroke.color);
    }

    /// From one angle to another in degrees, clockwise from three o'clock.
    fn arc(&self, centre: (f32, f32), radius: f32, from: f32, to: f32) {
        let steps = 20_u8;
        let points: Vec<_> = (0..=steps)
            .map(|step| {
                let share = f32::from(step) / f32::from(steps);
                let angle = (from + (to - from) * share).to_radians();
                (
                    centre.0 + radius * angle.cos(),
                    centre.1 + radius * angle.sin(),
                )
            })
            .collect();
        self.line(&points);
    }

    /// A small truss, and below it what happens to it.
    fn assembly(&self, icon: Icon) {
        let truss = [(1.5, 10.0), (10.0, 2.0), (18.5, 10.0)];
        if icon == Icon::Dissolve {
            self.dashes(&[(1.5, 10.0), (10.0, 2.0), (18.5, 10.0), (1.5, 10.0)]);
        } else {
            self.solid(&truss);
            self.line(&[(10.0, 2.0), (10.0, 10.0)]);
        }
        match icon {
            Icon::NewAssembly => {
                self.line(&[(7.0, 15.5), (13.0, 15.5)]);
                self.line(&[(10.0, 12.5), (10.0, 18.5)]);
            }
            Icon::NewAssemblies => {
                for x in [1.5_f32, 7.5, 13.5] {
                    self.solid(&[(x, 18.0), (x + 2.5, 13.0), (x + 5.0, 18.0)]);
                }
            }
            Icon::AddToAssembly => {
                self.line(&[(10.0, 19.0), (10.0, 12.5)]);
                self.line(&[(7.2, 15.3), (10.0, 12.5), (12.8, 15.3)]);
            }
            Icon::TakeFromAssembly => {
                self.line(&[(10.0, 12.5), (10.0, 19.0)]);
                self.line(&[(7.2, 16.2), (10.0, 19.0), (12.8, 16.2)]);
            }
            Icon::Dissolve => {
                self.line(&[(7.5, 13.0), (12.5, 18.0)]);
                self.line(&[(12.5, 13.0), (7.5, 18.0)]);
            }
            Icon::EditAssembly => {
                self.line(&[(2.5, 15.5), (17.5, 15.5)]);
                self.dot((7.0, 15.5), 2.4);
            }
            Icon::AlikeAssemblies => {
                self.line(&[(5.0, 14.0), (15.0, 14.0)]);
                self.line(&[(5.0, 17.5), (15.0, 17.5)]);
            }
            Icon::SelectAssembly => {
                self.outline(&[(8.0, 11.5), (15.0, 16.0), (11.3, 16.4), (8.0, 19.0)]);
            }
            Icon::NumberAssemblies => {
                self.line(&[(5.7, 14.0), (7.5, 12.9), (7.5, 18.5)]);
                self.line(&[
                    (11.0, 14.0),
                    (12.5, 12.9),
                    (14.3, 14.0),
                    (11.0, 18.5),
                    (14.5, 18.5),
                ]);
            }
            _ => {
                self.line(&[(2.5, 14.0), (17.5, 14.0)]);
                self.line(&[(2.5, 18.0), (17.5, 18.0)]);
            }
        }
    }

    /// Two boards with parts on them, or with what happens to them.
    fn shelf(&self, icon: Icon) {
        self.line(&[(2.0, 2.5), (2.0, 18.0)]);
        self.line(&[(18.0, 2.5), (18.0, 18.0)]);
        self.line(&[(2.0, 9.0), (18.0, 9.0)]);
        self.line(&[(2.0, 17.0), (18.0, 17.0)]);
        let above = [(4.5, 4.0), (8.5, 4.0), (8.5, 9.0), (4.5, 9.0)];
        match icon {
            Icon::ShelfIn => {
                self.solid(&[(6.0, 12.5), (14.0, 12.5), (14.0, 17.0), (6.0, 17.0)]);
                self.line(&[(10.0, 0.5), (10.0, 7.0)]);
                self.line(&[(7.5, 4.5), (10.0, 7.0), (12.5, 4.5)]);
            }
            Icon::ShelfOut => {
                self.solid(&[(6.0, 4.5), (14.0, 4.5), (14.0, 9.0), (6.0, 9.0)]);
                self.line(&[(6.0, 13.0), (14.0, 13.0)]);
                self.line(&[(11.7, 10.8), (14.0, 13.0), (11.7, 15.2)]);
            }
            Icon::ShelfName => {
                self.solid(&above);
                self.line(&[(4.5, 11.8), (15.5, 11.8)]);
                self.line(&[(4.5, 14.4), (12.0, 14.4)]);
            }
            Icon::ShelfGone => {
                self.solid(&above);
                self.line(&[(7.5, 10.8), (12.5, 15.4)]);
                self.line(&[(12.5, 10.8), (7.5, 15.4)]);
            }
            Icon::ShelfPutMaterials
            | Icon::ShelfGetMaterials
            | Icon::ShelfPutDetails
            | Icon::ShelfGetDetails
            | Icon::ShelfPutPresets
            | Icon::ShelfGetPresets
            | Icon::ShelfPutTemplate => {
                if matches!(
                    icon,
                    Icon::ShelfGetMaterials | Icon::ShelfGetDetails | Icon::ShelfGetPresets
                ) {
                    self.line(&[(10.0, 7.0), (10.0, 1.0)]);
                    self.line(&[(7.0, 4.0), (10.0, 1.0), (13.0, 4.0)]);
                } else {
                    self.line(&[(10.0, 1.0), (10.0, 7.0)]);
                    self.line(&[(7.0, 4.0), (10.0, 7.0), (13.0, 4.0)]);
                }
                match icon {
                    Icon::ShelfPutMaterials | Icon::ShelfGetMaterials => {
                        self.line(&[(5.0, 14.5), (10.0, 11.0), (15.0, 14.5)]);
                        self.line(&[(5.0, 11.0), (15.0, 11.0)]);
                    }
                    Icon::ShelfPutDetails | Icon::ShelfGetDetails => {
                        self.line(&[(6.0, 11.0), (6.0, 15.0), (14.0, 15.0)])
                    }
                    Icon::ShelfPutPresets | Icon::ShelfGetPresets => {
                        for (y, x) in [(11.5, 7.0), (14.5, 13.0)] {
                            self.line(&[(5.0, y), (15.0, y)]);
                            self.line(&[(x, y - 1.0), (x, y + 1.0)]);
                        }
                    }
                    _ => self.outline(&[(6.0, 11.0), (14.0, 11.0), (14.0, 15.0), (6.0, 15.0)]),
                }
            }
            Icon::ShelfRead => {
                self.line(&[(5.0, 6.0), (15.0, 6.0)]);
                self.line(&[(5.0, 13.0), (15.0, 13.0)]);
            }
            _ => {
                self.solid(&above);
                self.outline(&[(11.0, 5.5), (15.5, 5.5), (15.5, 9.0), (11.0, 9.0)]);
                self.outline(&[(4.5, 13.0), (9.0, 13.0), (9.0, 17.0), (4.5, 17.0)]);
                self.solid(&[(11.0, 12.0), (15.5, 12.0), (15.5, 17.0), (11.0, 17.0)]);
            }
        }
    }

    /// A corner of two walls, and beside it what happens to the way it is built.
    fn details(&self, icon: Icon) {
        let walls = [
            (1.5, 1.5),
            (18.5, 1.5),
            (18.5, 6.5),
            (6.5, 6.5),
            (6.5, 18.5),
            (1.5, 18.5),
        ];
        if icon == Icon::DropDetails {
            let [first, ..] = walls;
            let closed: Vec<_> = walls.into_iter().chain([first]).collect();
            self.dashes(&closed);
        } else {
            self.outline(&walls);
            self.solid(&[(1.5, 1.5), (6.5, 1.5), (6.5, 6.5), (1.5, 6.5)]);
        }
        match icon {
            Icon::ChooseDetails => self.line(&[(9.5, 14.0), (12.5, 17.0), (18.0, 10.5)]),
            Icon::KeepDetails => {
                self.line(&[(10.0, 14.0), (18.0, 14.0)]);
                self.line(&[(14.0, 10.0), (14.0, 18.0)]);
            }
            Icon::ChangeDetail => {
                self.line(&[(9.5, 14.0), (18.5, 14.0)]);
                self.dot((12.5, 14.0), 2.4);
            }
            Icon::DropDetails => {
                self.line(&[(11.0, 11.0), (17.0, 17.0)]);
                self.line(&[(17.0, 11.0), (11.0, 17.0)]);
            }
            // It stands on the ground.
            Icon::SampleDetail => {
                self.line(&[(9.5, 18.0), (18.5, 18.0)]);
                self.line(&[(14.0, 9.5), (14.0, 18.0)]);
                self.line(&[(11.0, 12.5), (14.0, 9.5), (17.0, 12.5)]);
            }
            // A pencil.
            Icon::DrawDetail => {
                self.line(&[(9.5, 18.5), (10.5, 15.0), (16.0, 9.5), (18.5, 12.0)]);
                self.line(&[(18.5, 12.0), (13.0, 17.5), (9.5, 18.5)]);
            }
            Icon::DetailsOut => {
                self.line(&[(9.5, 14.0), (18.0, 14.0)]);
                self.line(&[(15.0, 11.0), (18.0, 14.0), (15.0, 17.0)]);
            }
            _ => {
                self.line(&[(10.0, 14.0), (18.5, 14.0)]);
                self.line(&[(13.0, 11.0), (10.0, 14.0), (13.0, 17.0)]);
            }
        }
    }

    fn icon(&self, icon: Icon, color: Color32) {
        match icon {
            Icon::ChooseDetails
            | Icon::KeepDetails
            | Icon::ChangeDetail
            | Icon::DropDetails
            | Icon::DetailsOut
            | Icon::DetailsIn
            | Icon::SampleDetail
            | Icon::DrawDetail => self.details(icon),
            Icon::ClipIn => {
                self.outline(&[(3.5, 4.0), (16.5, 4.0), (16.5, 18.0), (3.5, 18.0)]);
                self.solid(&[(7.0, 2.0), (13.0, 2.0), (13.0, 5.5), (7.0, 5.5)]);
                self.line(&[(10.0, 7.5), (10.0, 15.0)]);
                self.line(&[(7.2, 12.2), (10.0, 15.0), (12.8, 12.2)]);
            }
            Icon::ClipOut => {
                self.line(&[
                    (8.0, 17.0),
                    (2.0, 17.0),
                    (2.0, 4.0),
                    (13.5, 4.0),
                    (13.5, 7.5),
                ]);
                self.outline(&[(5.0, 2.0), (10.5, 2.0), (10.5, 5.5), (5.0, 5.5)]);
                self.solid(&[(10.0, 10.0), (18.0, 10.0), (18.0, 18.0), (10.0, 18.0)]);
            }
            Icon::InsertDrawing => {
                self.line(&[
                    (6.5, 5.0),
                    (2.0, 5.0),
                    (2.0, 18.0),
                    (18.0, 18.0),
                    (18.0, 5.0),
                    (13.5, 5.0),
                ]);
                self.solid(&[(6.5, 11.0), (13.5, 11.0), (13.5, 15.5), (6.5, 15.5)]);
                self.line(&[(10.0, 1.5), (10.0, 8.5)]);
                self.line(&[(7.5, 6.0), (10.0, 8.5), (12.5, 6.0)]);
            }
            Icon::BasePoint => {
                self.solid(&[(5.5, 3.0), (17.0, 3.0), (17.0, 14.5), (5.5, 14.5)]);
                self.circle((5.5, 14.5), 3.0);
                self.line(&[(1.5, 14.5), (5.5, 14.5), (5.5, 18.5)]);
            }
            Icon::Shelf
            | Icon::ShelfIn
            | Icon::ShelfOut
            | Icon::ShelfName
            | Icon::ShelfGone
            | Icon::ShelfPutMaterials
            | Icon::ShelfGetMaterials
            | Icon::ShelfPutDetails
            | Icon::ShelfGetDetails
            | Icon::ShelfPutPresets
            | Icon::ShelfGetPresets
            | Icon::ShelfPutTemplate
            | Icon::ShelfRead => self.shelf(icon),
            Icon::Folded => self.line(&[(7.5, 4.5), (13.0, 10.0), (7.5, 15.5)]),
            Icon::Unfolded => self.line(&[(4.5, 7.5), (10.0, 13.0), (15.5, 7.5)]),
            Icon::ShelfFolder => {
                self.outline(&[
                    (2.0, 4.0),
                    (7.5, 4.0),
                    (9.5, 6.5),
                    (18.0, 6.5),
                    (18.0, 17.0),
                    (2.0, 17.0),
                ]);
                self.solid(&[(5.5, 11.5), (9.5, 11.5), (9.5, 17.0), (5.5, 17.0)]);
                self.outline(&[(11.5, 9.5), (15.0, 9.5), (15.0, 17.0), (11.5, 17.0)]);
            }
            Icon::HoldPart => {
                self.line(&[(2.5, 2.0), (2.5, 18.0)]);
                self.line(&[(17.5, 2.0), (17.5, 18.0)]);
                self.outline(&[(6.5, 3.5), (13.5, 3.5), (13.5, 8.5), (6.5, 8.5)]);
                self.line(&[(2.5, 14.0), (17.5, 14.0)]);
                self.line(&[(5.5, 11.5), (2.5, 14.0), (5.5, 16.5)]);
                self.line(&[(14.5, 11.5), (17.5, 14.0), (14.5, 16.5)]);
            }
            Icon::Beam => {
                self.solid(&[(2.0, 11.0), (7.0, 11.0), (7.0, 17.5), (2.0, 17.5)]);
                self.line(&[(2.0, 11.0), (13.0, 2.5), (18.0, 2.5), (7.0, 11.0)]);
                self.line(&[(18.0, 2.5), (18.0, 9.0), (7.0, 17.5)]);
            }
            Icon::RoundBeam => {
                self.circle((6.0, 13.5), 4.0);
                self.painter
                    .circle_filled(self.at((6.0, 13.5)), 4.0 * self.scale, self.tint);
                self.line(&[(3.1, 10.8), (11.1, 2.9)]);
                self.line(&[(8.9, 16.2), (16.9, 8.3)]);
                self.arc((14.0, 5.6), 4.0, -137.0, 43.0);
            }
            Icon::SteelBeam => {
                // The end of an I-beam, and its top going back.
                self.solid(&[
                    (2.0, 7.0),
                    (11.0, 7.0),
                    (11.0, 9.0),
                    (7.5, 9.0),
                    (7.5, 15.5),
                    (11.0, 15.5),
                    (11.0, 17.5),
                    (2.0, 17.5),
                    (2.0, 15.5),
                    (5.5, 15.5),
                    (5.5, 9.0),
                    (2.0, 9.0),
                ]);
                self.line(&[(2.0, 7.0), (9.0, 2.0), (18.0, 2.0), (11.0, 7.0)]);
                self.line(&[(18.0, 2.0), (18.0, 4.0), (11.0, 9.0)]);
                self.line(&[(18.0, 12.5), (11.0, 17.5)]);
            }
            Icon::SteelProfile => {
                self.solid(&[
                    (3.5, 3.0),
                    (16.5, 3.0),
                    (16.5, 5.5),
                    (11.2, 5.5),
                    (11.2, 14.5),
                    (16.5, 14.5),
                    (16.5, 17.0),
                    (3.5, 17.0),
                    (3.5, 14.5),
                    (8.8, 14.5),
                    (8.8, 5.5),
                    (3.5, 5.5),
                ]);
            }
            Icon::Panel => {
                self.solid(&[(1.5, 10.5), (8.5, 4.5), (18.5, 7.5), (11.5, 13.5)]);
                self.line(&[
                    (1.5, 10.5),
                    (1.5, 13.0),
                    (11.5, 16.0),
                    (18.5, 10.0),
                    (18.5, 7.5),
                ]);
                self.line(&[(11.5, 13.5), (11.5, 16.0)]);
            }
            Icon::Body => {
                // A block with one corner cut away.
                self.tint(&[
                    (2.0, 7.0),
                    (8.0, 7.0),
                    (11.0, 11.0),
                    (11.0, 17.5),
                    (2.0, 17.5),
                ]);
                self.outline(&[
                    (2.0, 7.0),
                    (8.0, 7.0),
                    (11.0, 11.0),
                    (11.0, 17.5),
                    (2.0, 17.5),
                ]);
                self.line(&[(2.0, 7.0), (8.0, 2.5), (14.0, 2.5), (8.0, 7.0)]);
                self.line(&[(14.0, 2.5), (18.0, 6.0), (11.0, 11.0)]);
                self.line(&[(18.0, 6.0), (18.0, 12.5), (11.0, 17.5)]);
            }
            Icon::Move => {
                self.solid(&[(1.5, 6.5), (8.0, 6.5), (8.0, 13.5), (1.5, 13.5)]);
                self.line(&[(10.0, 10.0), (18.0, 10.0)]);
                self.line(&[(14.8, 6.8), (18.0, 10.0), (14.8, 13.2)]);
            }
            Icon::Copy => {
                self.solid(&[(2.0, 3.5), (5.5, 3.5), (5.5, 16.5), (2.0, 16.5)]);
                self.outline(&[(8.3, 3.5), (11.8, 3.5), (11.8, 16.5), (8.3, 16.5)]);
                self.outline(&[(14.6, 3.5), (18.1, 3.5), (18.1, 16.5), (14.6, 16.5)]);
            }
            Icon::Rotate => {
                self.solid(&[(7.0, 8.0), (13.0, 8.0), (13.0, 14.0), (7.0, 14.0)]);
                self.arc((10.0, 11.0), 7.6, -215.0, -28.0);
                self.line(&[(16.9, 3.2), (16.9, 7.6), (12.5, 7.6)]);
            }
            Icon::Roll => {
                self.dashes(&[(3.0, 3.0), (8.0, 3.0), (8.0, 17.5), (3.0, 17.5)]);
                self.solid(&[(5.0, 12.5), (18.5, 12.5), (18.5, 17.5), (5.0, 17.5)]);
                self.arc((9.0, 11.5), 7.6, -75.0, -5.0);
                self.line(&[(13.6, 8.4), (16.6, 11.0), (18.6, 7.4)]);
            }
            Icon::Align => {
                self.line(&[(1.5, 3.0), (18.5, 3.0)]);
                self.outline(&[(2.5, 3.0), (7.5, 3.0), (7.5, 17.5), (2.5, 17.5)]);
                self.solid(&[(12.0, 3.0), (17.0, 3.0), (17.0, 9.0), (12.0, 9.0)]);
                self.line(&[(14.5, 18.0), (14.5, 11.5)]);
                self.line(&[(12.2, 13.8), (14.5, 11.5), (16.8, 13.8)]);
            }
            Icon::Length => {
                self.solid(&[(1.5, 5.0), (11.0, 5.0), (11.0, 11.0), (1.5, 11.0)]);
                self.dashes(&[(11.0, 5.0), (18.0, 5.0), (18.0, 11.0), (11.0, 11.0)]);
                self.line(&[(2.0, 15.5), (18.0, 15.5)]);
                self.line(&[(15.5, 13.2), (18.0, 15.5), (15.5, 17.8)]);
            }
            Icon::Resize => {
                self.solid(&[(1.5, 6.5), (13.5, 6.5), (13.5, 18.5), (1.5, 18.5)]);
                self.dashes(&[
                    (4.5, 9.5),
                    (10.5, 9.5),
                    (10.5, 15.5),
                    (4.5, 15.5),
                    (4.5, 9.5),
                ]);
                self.line(&[(13.5, 6.5), (18.5, 1.5)]);
                self.line(&[(14.5, 1.5), (18.5, 1.5), (18.5, 5.5)]);
            }
            // A timber from its end, and the sheet that it becomes.
            Icon::Convert => {
                self.solid(&[(1.5, 1.5), (9.5, 1.5), (9.5, 9.5), (1.5, 9.5)]);
                self.outline(&[(1.5, 14.5), (18.5, 14.5), (18.5, 18.0), (1.5, 18.0)]);
                self.line(&[(12.0, 5.5), (15.5, 5.5), (15.5, 11.5)]);
                self.line(&[(13.0, 9.0), (15.5, 11.5), (18.0, 9.0)]);
            }
            Icon::Stretch => {
                self.line(&[(1.5, 18.0), (1.5, 3.0), (11.0, 3.0), (11.0, 18.0)]);
                self.line(&[(4.5, 18.0), (4.5, 6.0), (8.0, 6.0), (8.0, 18.0)]);
                self.tint(&[(8.0, 6.0), (11.0, 6.0), (11.0, 18.0), (8.0, 18.0)]);
                self.dashes(&[(11.0, 3.0), (18.5, 3.0), (18.5, 7.0)]);
                self.line(&[(13.0, 12.0), (18.5, 12.0)]);
                self.line(&[(15.7, 9.2), (18.5, 12.0), (15.7, 14.8)]);
            }
            Icon::ToFace => {
                self.line(&[(12.0, 1.5), (18.5, 18.5)]);
                self.solid(&[(1.5, 4.0), (7.0, 4.0), (7.0, 7.5), (1.5, 7.5)]);
                self.solid(&[(1.5, 12.0), (7.0, 12.0), (7.0, 15.5), (1.5, 15.5)]);
                self.dashes(&[(7.0, 4.0), (13.0, 4.0), (14.3, 7.5), (7.0, 7.5)]);
                self.dashes(&[(7.0, 12.0), (16.0, 12.0), (17.4, 15.5), (7.0, 15.5)]);
            }
            Icon::BodyAxes => {
                self.solid(&[(5.5, 9.0), (15.0, 4.0), (18.0, 7.0), (8.5, 12.5)]);
                self.line(&[(3.0, 15.0), (18.0, 15.0)]);
                self.line(&[(15.5, 12.7), (18.0, 15.0), (15.5, 17.3)]);
                self.line(&[(3.0, 15.0), (3.0, 2.0)]);
                self.line(&[(0.8, 4.5), (3.0, 2.0), (5.2, 4.5)]);
            }
            Icon::EndCut => {
                self.outline(&[(1.5, 6.0), (17.0, 6.0), (10.0, 14.5), (1.5, 14.5)]);
                self.tint(&[(17.0, 6.0), (17.0, 14.5), (10.0, 14.5)]);
                self.dashes(&[(17.0, 7.5), (17.0, 14.5), (11.0, 14.5)]);
            }
            Icon::Trim => {
                self.outline(&[(12.5, 1.5), (18.0, 1.5), (18.0, 18.5), (12.5, 18.5)]);
                self.solid(&[(1.5, 14.0), (12.5, 5.0), (12.5, 11.0), (4.5, 17.5)]);
            }
            Icon::Tenon => {
                self.outline(&[(12.0, 1.5), (18.0, 1.5), (18.0, 18.5), (12.0, 18.5)]);
                self.line(&[
                    (8.0, 8.0),
                    (8.0, 5.0),
                    (1.5, 5.0),
                    (1.5, 15.0),
                    (8.0, 15.0),
                    (8.0, 12.0),
                ]);
                self.solid(&[(8.0, 8.0), (15.5, 8.0), (15.5, 12.0), (8.0, 12.0)]);
            }
            Icon::HalfLap => {
                self.solid(&[(7.0, 7.0), (13.0, 7.0), (13.0, 13.0), (7.0, 13.0)]);
                self.outline(&[(1.5, 7.0), (18.5, 7.0), (18.5, 13.0), (1.5, 13.0)]);
                self.line(&[(7.0, 7.0), (7.0, 1.5), (13.0, 1.5), (13.0, 7.0)]);
                self.line(&[(7.0, 13.0), (7.0, 18.5), (13.0, 18.5), (13.0, 13.0)]);
            }
            Icon::Birdsmouth => {
                self.solid(&[(6.0, 11.0), (12.0, 11.0), (12.0, 18.5), (6.0, 18.5)]);
                self.outline(&[
                    (1.5, 16.7),
                    (6.0, 14.0),
                    (6.0, 11.0),
                    (11.0, 11.0),
                    (18.5, 6.5),
                    (18.5, 1.0),
                    (1.5, 11.1),
                ]);
            }
            Icon::Ridge => {
                self.outline(&[(10.0, 3.0), (10.0, 9.5), (4.5, 16.5), (1.0, 13.5)]);
                self.solid(&[(10.0, 3.0), (19.0, 13.5), (15.5, 16.5), (10.0, 9.5)]);
            }
            Icon::Drill => {
                self.outline(&[(1.5, 6.0), (18.5, 6.0), (18.5, 14.0), (1.5, 14.0)]);
                self.solid(&[(7.5, 6.0), (12.5, 6.0), (12.5, 14.0), (7.5, 14.0)]);
                self.dashes(&[(10.0, 1.5), (10.0, 18.5)]);
            }
            Icon::Bolt => {
                self.line(&[(8.5, 6.0), (1.5, 6.0), (1.5, 14.0), (8.5, 14.0)]);
                self.line(&[(11.5, 6.0), (18.5, 6.0), (18.5, 14.0), (11.5, 14.0)]);
                self.line(&[(1.5, 10.0), (8.5, 10.0)]);
                self.line(&[(11.5, 10.0), (18.5, 10.0)]);
                self.solid(&[(8.5, 6.0), (11.5, 6.0), (11.5, 18.5), (8.5, 18.5)]);
                self.solid(&[(6.0, 2.5), (14.0, 2.5), (14.0, 6.0), (6.0, 6.0)]);
                self.solid(&[(6.0, 14.0), (14.0, 14.0), (14.0, 17.0), (6.0, 17.0)]);
            }
            Icon::Wall => {
                self.solid(&[(1.5, 3.5), (18.5, 3.5), (18.5, 16.5), (1.5, 16.5)]);
                for y in [6.0, 14.0] {
                    self.line(&[(1.5, y), (18.5, y)]);
                }
                for x in [7.2, 12.8] {
                    self.line(&[(x, 6.0), (x, 14.0)]);
                }
            }
            Icon::TapedOutline => {
                self.outline(&[(2.5, 17.0), (17.5, 18.0), (16.0, 2.0), (3.5, 4.5)]);
                self.dashes(&[(2.5, 17.0), (16.0, 2.0)]);
            }
            Icon::WallAbove => {
                self.solid(&[(3.5, 2.0), (16.5, 2.0), (16.5, 8.5), (3.5, 8.5)]);
                self.line(&[(1.0, 11.0), (19.0, 11.0)]);
                self.outline(&[(3.5, 13.5), (16.5, 13.5), (16.5, 18.5), (3.5, 18.5)]);
            }
            Icon::Storey => {
                self.outline(&[
                    (3.0, 8.0),
                    (10.0, 1.5),
                    (17.0, 8.0),
                    (17.0, 18.5),
                    (3.0, 18.5),
                ]);
                self.solid(&[(3.0, 8.0), (17.0, 8.0), (17.0, 13.0), (3.0, 13.0)]);
            }
            Icon::Room => {
                self.line(&[
                    (12.0, 17.5),
                    (18.0, 17.5),
                    (18.0, 2.5),
                    (2.0, 2.5),
                    (2.0, 17.5),
                    (6.0, 17.5),
                ]);
                self.line(&[(6.0, 17.5), (6.0, 11.5)]);
                self.solid(&[(6.0, 5.5), (14.0, 5.5), (14.0, 8.5), (6.0, 8.5)]);
            }
            Icon::Opening => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.solid(&[(5.5, 6.0), (14.5, 6.0), (14.5, 12.5), (5.5, 12.5)]);
                self.line(&[(10.0, 6.0), (10.0, 12.5)]);
            }
            Icon::Window => {
                self.outline(&[(3.0, 1.5), (17.0, 1.5), (17.0, 18.5), (3.0, 18.5)]);
                self.solid(&[(5.8, 4.3), (14.2, 4.3), (14.2, 15.7), (5.8, 15.7)]);
                self.line(&[(15.6, 8.5), (15.6, 11.5)]);
            }
            Icon::WindowSize => {
                self.outline(&[(1.5, 1.5), (12.5, 1.5), (12.5, 12.5), (1.5, 12.5)]);
                self.tint(&[(4.0, 4.0), (10.0, 4.0), (10.0, 10.0), (4.0, 10.0)]);
                self.line(&[(1.5, 16.5), (12.5, 16.5)]);
                self.line(&[(3.7, 14.5), (1.5, 16.5), (3.7, 18.5)]);
                self.line(&[(10.3, 14.5), (12.5, 16.5), (10.3, 18.5)]);
                self.line(&[(16.8, 1.5), (16.8, 12.5)]);
                self.line(&[(14.8, 3.7), (16.8, 1.5), (18.8, 3.7)]);
                self.line(&[(14.8, 10.3), (16.8, 12.5), (18.8, 10.3)]);
            }
            Icon::WindowList => {
                self.outline(&[(1.5, 1.5), (9.0, 1.5), (9.0, 11.0), (1.5, 11.0)]);
                self.tint(&[(3.8, 3.8), (6.7, 3.8), (6.7, 8.7), (3.8, 8.7)]);
                for y in [3.0, 6.3, 9.6] {
                    self.line(&[(12.0, y), (18.5, y)]);
                }
                self.line(&[(1.5, 14.5), (18.5, 14.5)]);
                self.line(&[(1.5, 17.8), (18.5, 17.8)]);
            }
            Icon::WindowFit => {
                self.outline(&[(1.5, 1.5), (18.5, 1.5), (18.5, 18.5), (1.5, 18.5)]);
                self.solid(&[(5.5, 5.5), (14.5, 5.5), (14.5, 14.5), (5.5, 14.5)]);
                for (from, to) in [
                    ((10.0, 1.5), (10.0, 5.5)),
                    ((10.0, 14.5), (10.0, 18.5)),
                    ((1.5, 10.0), (5.5, 10.0)),
                    ((14.5, 10.0), (18.5, 10.0)),
                ] {
                    self.line(&[from, to]);
                }
            }
            Icon::WindowOutside => {
                // The frame from the side, and the sill that falls away from it.
                self.outline(&[(1.5, 1.5), (7.0, 1.5), (7.0, 9.5), (1.5, 9.5)]);
                self.line(&[(4.0, 10.5), (18.5, 13.5), (18.5, 16.0)]);
                self.solid(&[(7.0, 13.0), (15.0, 14.7), (15.0, 18.5), (7.0, 18.5)]);
            }
            Icon::WindowInside => {
                self.outline(&[(13.0, 1.5), (18.5, 1.5), (18.5, 9.5), (13.0, 9.5)]);
                self.solid(&[(1.5, 9.5), (13.0, 9.5), (13.0, 12.0), (1.5, 12.0)]);
                self.outline(&[(5.0, 12.0), (12.0, 12.0), (12.0, 18.5), (5.0, 18.5)]);
                self.line(&[(5.0, 1.5), (5.0, 9.5)]);
            }
            Icon::WindowGone => {
                self.dashes(&[
                    (3.0, 1.5),
                    (17.0, 1.5),
                    (17.0, 18.5),
                    (3.0, 18.5),
                    (3.0, 1.5),
                ]);
                self.line(&[(7.0, 7.0), (13.0, 13.0)]);
                self.line(&[(13.0, 7.0), (7.0, 13.0)]);
            }
            Icon::WallHeight => {
                self.outline(&[(1.5, 9.0), (12.0, 9.0), (12.0, 17.5), (1.5, 17.5)]);
                self.tint(&[(1.5, 3.0), (12.0, 3.0), (12.0, 9.0), (1.5, 9.0)]);
                self.dashes(&[(1.5, 9.0), (1.5, 3.0), (12.0, 3.0), (12.0, 9.0)]);
                self.line(&[(16.5, 17.5), (16.5, 3.0)]);
                self.line(&[(14.2, 5.5), (16.5, 3.0), (18.8, 5.5)]);
            }
            Icon::Studs => {
                for y in [2.5, 14.5] {
                    self.outline(&[(1.5, y), (18.5, y), (18.5, y + 3.0), (1.5, y + 3.0)]);
                }
                for x in [2.5, 8.7, 14.9] {
                    self.solid(&[(x, 5.5), (x + 2.6, 5.5), (x + 2.6, 14.5), (x, 14.5)]);
                }
            }
            Icon::WallGone => {
                self.dashes(&[
                    (1.5, 3.5),
                    (18.5, 3.5),
                    (18.5, 16.5),
                    (1.5, 16.5),
                    (1.5, 3.5),
                ]);
                self.line(&[(7.0, 7.0), (13.0, 13.0)]);
                self.line(&[(13.0, 7.0), (7.0, 13.0)]);
            }
            Icon::DivideWall => {
                for x in [1.0, 12.0] {
                    self.solid(&[(x, 4.0), (x + 7.0, 4.0), (x + 7.0, 16.0), (x, 16.0)]);
                    self.line(&[(x + 3.5, 4.0), (x + 3.5, 16.0)]);
                }
                self.dashes(&[(10.0, 1.5), (10.0, 18.5)]);
            }
            Icon::WallJoint => {
                self.outline(&[(1.5, 6.5), (18.5, 6.5), (18.5, 18.0), (1.5, 18.0)]);
                for x in [7.0, 10.5] {
                    self.solid(&[(x, 6.5), (x + 2.5, 6.5), (x + 2.5, 18.0), (x, 18.0)]);
                }
                self.line(&[(8.0, 1.5), (10.0, 4.0), (12.0, 1.5)]);
            }
            Icon::Roof => {
                self.solid(&[(5.0, 3.0), (14.5, 3.0), (10.5, 10.5), (1.0, 10.5)]);
                self.line(&[(14.5, 3.0), (19.0, 10.5), (10.5, 10.5)]);
                self.line(&[(2.2, 10.5), (2.2, 17.0), (17.8, 17.0), (17.8, 10.5)]);
                self.line(&[(10.5, 10.5), (10.5, 17.0)]);
            }
            Icon::RoofPitch => {
                self.tint(&[(1.5, 16.5), (18.0, 10.0), (13.5, 3.0)]);
                self.line(&[(18.5, 16.5), (1.5, 16.5), (13.5, 3.0)]);
                self.dashes(&[(1.5, 16.5), (18.0, 10.0)]);
                self.line(&[(12.6, 7.2), (11.9, 4.8), (9.6, 5.6)]);
            }
            Icon::Rafters => {
                self.line(&[(5.0, 3.0), (19.0, 3.0)]);
                self.line(&[(1.0, 17.0), (15.0, 17.0)]);
                for x in [1.5, 6.4, 11.3] {
                    self.solid(&[(x + 4.0, 3.0), (x + 7.0, 3.0), (x + 3.0, 17.0), (x, 17.0)]);
                }
            }
            Icon::RoofGone => {
                self.dashes(&[(1.0, 14.5), (10.0, 3.5), (19.0, 14.5), (1.0, 14.5)]);
                self.line(&[(7.5, 8.5), (12.5, 13.0)]);
                self.line(&[(12.5, 8.5), (7.5, 13.0)]);
            }
            Icon::HeatFlow => {
                self.solid(&[(7.0, 1.5), (13.0, 1.5), (13.0, 18.5), (7.0, 18.5)]);
                self.line(&[(1.0, 10.0), (5.0, 10.0)]);
                self.line(&[(15.0, 10.0), (19.0, 10.0)]);
                self.line(&[(16.5, 7.5), (19.0, 10.0), (16.5, 12.5)]);
            }
            Icon::HeatLoss => {
                self.outline(&[
                    (0.5, 8.5),
                    (7.5, 2.0),
                    (14.5, 8.5),
                    (12.5, 8.5),
                    (12.5, 18.0),
                    (2.5, 18.0),
                    (2.5, 8.5),
                ]);
                self.line(&[(6.0, 13.0), (19.0, 13.0)]);
                self.line(&[(16.0, 10.0), (19.0, 13.0), (16.0, 16.0)]);
            }
            Icon::HeatLossSaid => {
                self.line(&[(1.0, 5.0), (15.0, 5.0)]);
                self.line(&[(12.0, 2.0), (15.0, 5.0), (12.0, 8.0)]);
                self.line(&[(3.0, 1.5), (3.0, 18.5)]);
                self.solid(&[(16.5, 9.5), (19.0, 12.0), (13.5, 17.5), (11.0, 15.0)]);
                self.line(&[(11.0, 15.0), (10.0, 18.5), (13.5, 17.5)]);
            }
            Icon::HeatedHouse => {
                self.solid(&[(2.0, 9.0), (4.5, 9.0), (4.5, 18.0), (2.0, 18.0)]);
                self.solid(&[(15.5, 9.0), (18.0, 9.0), (18.0, 18.0), (15.5, 18.0)]);
                self.solid(&[(1.0, 8.5), (10.0, 1.5), (10.0, 4.5), (3.5, 9.5)]);
                self.solid(&[(19.0, 8.5), (10.0, 1.5), (10.0, 4.5), (16.5, 9.5)]);
                self.line(&[(7.0, 13.5), (13.0, 13.5)]);
            }
            Icon::HeatedHouseSaid => {
                self.line(&[(1.0, 9.0), (8.5, 2.0), (16.0, 9.0)]);
                self.line(&[(3.0, 7.5), (3.0, 18.0), (8.0, 18.0)]);
                self.solid(&[(16.5, 8.5), (19.0, 11.0), (12.5, 17.5), (10.0, 15.0)]);
                self.line(&[(10.0, 15.0), (9.0, 18.5), (12.5, 17.5)]);
            }
            Icon::RoofArea => {
                self.solid(&[(6.5, 2.0), (18.5, 2.0), (14.0, 11.5), (2.0, 11.5)]);
                self.line(&[(2.0, 16.0), (14.0, 16.0)]);
                self.line(&[(2.0, 14.0), (2.0, 18.0)]);
                self.line(&[(14.0, 14.0), (14.0, 18.0)]);
            }
            // Rafters, and headers around a window.
            Icon::RoofOpening => {
                for x in [0.5, 14.0] {
                    let bar = [(x + 3.0, 1.5), (x + 5.5, 1.5), (x + 2.5, 18.5), (x, 18.5)];
                    self.outline(&bar);
                }
                self.solid(&[(5.4, 5.0), (16.3, 5.0), (15.8, 7.5), (4.9, 7.5)]);
                self.solid(&[(4.1, 12.5), (15.0, 12.5), (14.6, 15.0), (3.7, 15.0)]);
                self.outline(&[(10.3, 1.5), (12.8, 1.5), (12.2, 5.0), (9.7, 5.0)]);
            }
            Icon::Dormer => {
                self.line(&[(1.0, 18.5), (17.5, 2.0)]);
                self.solid(&[(5.5, 14.0), (5.5, 6.5), (14.6, 4.9)]);
                self.line(&[(3.0, 6.9), (14.6, 4.9)]);
            }
            Icon::RoofLayers => {
                self.outline(&[(1.5, 15.0), (16.5, 6.0), (18.5, 9.4), (3.5, 18.4)]);
                self.line(&[(0.7, 13.0), (15.7, 4.0)]);
                for x in [1.5, 6.8, 12.1] {
                    let y = 12.2 - 0.6 * (x - 1.5);
                    self.solid(&[
                        (x - 1.6, y - 2.7),
                        (x + 1.4, y - 4.5),
                        (x + 2.9, y - 2.0),
                        (x - 0.1, y - 0.2),
                    ]);
                }
            }
            Icon::RoofJoin => {
                self.outline(&[(1.5, 2.0), (18.5, 2.0), (18.5, 11.0), (1.5, 11.0)]);
                self.solid(&[
                    (10.0, 4.5),
                    (15.0, 11.0),
                    (15.0, 18.5),
                    (5.0, 18.5),
                    (5.0, 11.0),
                ]);
            }
            Icon::Settle => {
                self.solid(&[(1.0, 8.0), (6.5, 2.5), (12.0, 8.0)]);
                self.line(&[(2.5, 8.0), (2.5, 18.5)]);
                self.line(&[(2.5, 13.0), (10.5, 13.0)]);
                self.dashes(&[(10.5, 8.0), (10.5, 18.5)]);
                self.line(&[(17.5, 4.0), (17.5, 18.5)]);
                self.line(&[(12.5, 13.0), (15.5, 13.0)]);
                self.line(&[(13.5, 11.0), (15.5, 13.0), (13.5, 15.0)]);
            }
            Icon::Floor => {
                self.solid(&[(2.5, 7.5), (17.5, 7.5), (17.5, 12.5), (2.5, 12.5)]);
                for x in [2.5, 17.5] {
                    self.line(&[(x, 1.5), (x, 18.5)]);
                }
            }
            Icon::FloorOpening => {
                for x in [2.0, 15.0] {
                    self.outline(&[(x, 1.5), (x + 3.0, 1.5), (x + 3.0, 18.5), (x, 18.5)]);
                }
                self.outline(&[(8.5, 1.5), (11.5, 1.5), (11.5, 6.0), (8.5, 6.0)]);
                self.solid(&[(5.0, 6.0), (15.0, 6.0), (15.0, 9.0), (5.0, 9.0)]);
                self.dashes(&[(5.0, 9.0), (5.0, 18.5), (15.0, 18.5), (15.0, 9.0)]);
            }
            Icon::Girder => {
                for x in [2.0, 8.5, 15.0] {
                    self.outline(&[(x, 1.5), (x + 3.0, 1.5), (x + 3.0, 6.5), (x, 6.5)]);
                }
                self.solid(&[(1.5, 6.5), (18.5, 6.5), (18.5, 10.5), (1.5, 10.5)]);
                for x in [3.5, 13.5] {
                    self.outline(&[(x, 10.5), (x + 3.0, 10.5), (x + 3.0, 18.5), (x, 18.5)]);
                }
            }
            Icon::FloorHeight => {
                self.line(&[(1.5, 17.5), (12.0, 17.5)]);
                for x in [1.5, 9.0] {
                    self.dashes(&[(x, 17.5), (x, 12.5), (x + 3.0, 12.5), (x + 3.0, 17.5)]);
                    self.solid(&[(x, 4.0), (x + 3.0, 4.0), (x + 3.0, 9.0), (x, 9.0)]);
                }
                self.line(&[(16.5, 17.5), (16.5, 3.0)]);
                self.line(&[(14.2, 5.5), (16.5, 3.0), (18.8, 5.5)]);
            }
            Icon::Joists => {
                self.outline(&[(1.5, 4.0), (18.5, 4.0), (18.5, 6.5), (1.5, 6.5)]);
                for x in [2.0, 8.5, 15.0] {
                    self.solid(&[(x, 6.5), (x + 3.0, 6.5), (x + 3.0, 16.0), (x, 16.0)]);
                }
            }
            // Two elements from above, each with its joists, and the joint between them.
            Icon::DivideFloor => {
                for x in [1.0, 12.0] {
                    self.outline(&[(x, 3.0), (x + 7.0, 3.0), (x + 7.0, 17.0), (x, 17.0)]);
                    for x in [x + 0.8, x + 4.2] {
                        self.solid(&[(x, 3.0), (x + 2.0, 3.0), (x + 2.0, 17.0), (x, 17.0)]);
                    }
                }
                self.dashes(&[(10.0, 0.5), (10.0, 19.5)]);
            }
            // A sheet on two joists with the joint between them, from the front.
            Icon::FloorJoint => {
                for (from, to) in [(1.0, 9.5), (10.5, 19.0)] {
                    self.outline(&[(from, 7.0), (to, 7.0), (to, 9.5), (from, 9.5)]);
                }
                for x in [6.5, 10.5] {
                    self.solid(&[(x, 9.5), (x + 3.0, 9.5), (x + 3.0, 18.5), (x, 18.5)]);
                }
                self.line(&[(8.0, 1.5), (10.0, 4.5), (12.0, 1.5)]);
            }
            // Two pieces of a slope with their rafters, and the joint between them.
            Icon::DivideRoof => {
                for x in [0.5, 11.0] {
                    self.outline(&[(x + 3.0, 3.0), (x + 8.0, 3.0), (x + 5.0, 17.0), (x, 17.0)]);
                    for x in [x + 0.4, x + 3.2] {
                        self.solid(&[(x + 3.0, 3.0), (x + 4.4, 3.0), (x + 1.4, 17.0), (x, 17.0)]);
                    }
                }
                self.dashes(&[(11.9, 0.5), (7.9, 19.5)]);
            }
            // Boards on two rafters with the joint between them, under a ridge.
            Icon::RoofJoint => {
                self.line(&[(1.0, 8.5), (10.0, 1.5), (19.0, 8.5)]);
                for (from, to) in [(1.0, 9.5), (10.5, 19.0)] {
                    self.outline(&[(from, 10.5), (to, 10.5), (to, 12.5), (from, 12.5)]);
                }
                for x in [6.5, 10.5] {
                    self.solid(&[(x, 12.5), (x + 3.0, 12.5), (x + 3.0, 19.0), (x, 19.0)]);
                }
            }
            // Two slings from a hook to an element, with its centre of gravity.
            Icon::LiftingPoint => {
                self.circle((10.0, 2.5), 1.5);
                self.line(&[(4.0, 12.0), (10.0, 4.0), (16.0, 12.0)]);
                self.outline(&[(1.5, 12.0), (18.5, 12.0), (18.5, 18.5), (1.5, 18.5)]);
                self.line(&[(10.0, 13.5), (10.0, 17.0)]);
                self.line(&[(8.2, 15.25), (11.8, 15.25)]);
            }
            Icon::FloorGone => {
                for y in [5.5, 14.5] {
                    self.dashes(&[(2.5, y), (17.5, y)]);
                }
                for x in [2.5, 17.5] {
                    self.line(&[(x, 1.5), (x, 18.5)]);
                }
                self.line(&[(7.5, 7.5), (12.5, 12.5)]);
                self.line(&[(12.5, 7.5), (7.5, 12.5)]);
            }
            Icon::Stair => {
                self.solid(&[
                    (1.5, 18.5),
                    (1.5, 13.5),
                    (7.0, 13.5),
                    (7.0, 8.5),
                    (12.5, 8.5),
                    (12.5, 3.5),
                    (18.5, 3.5),
                    (18.5, 9.0),
                    (9.0, 18.5),
                ]);
            }
            Icon::StairHeight => {
                self.line(&[
                    (1.5, 17.5),
                    (1.5, 13.5),
                    (5.5, 13.5),
                    (5.5, 9.5),
                    (9.5, 9.5),
                    (9.5, 5.5),
                    (13.0, 5.5),
                ]);
                self.line(&[(16.5, 17.5), (16.5, 3.0)]);
                self.line(&[(14.2, 5.5), (16.5, 3.0), (18.8, 5.5)]);
                self.line(&[(14.2, 15.0), (16.5, 17.5), (18.8, 15.0)]);
            }
            Icon::StairString => {
                self.outline(&[
                    (1.5, 18.5),
                    (1.5, 11.5),
                    (13.0, 1.5),
                    (18.5, 1.5),
                    (18.5, 7.0),
                    (5.5, 18.5),
                ]);
                for (x, y) in [(3.0, 14.0), (7.5, 10.0), (12.0, 6.0)] {
                    self.solid(&[(x, y), (x + 5.0, y), (x + 5.0, y + 1.8), (x, y + 1.8)]);
                }
            }
            Icon::Canopy => {
                self.solid(&[(1.0, 7.5), (19.0, 2.5), (19.0, 5.5), (1.0, 10.5)]);
                self.line(&[(4.5, 9.5), (4.5, 18.5)]);
                self.line(&[(15.5, 6.5), (15.5, 18.5)]);
                self.line(&[(4.5, 13.5), (8.5, 8.5)]);
                self.line(&[(15.5, 11.5), (12.0, 7.5)]);
            }
            Icon::CanopyHeight => {
                self.solid(&[(1.0, 6.5), (13.5, 3.0), (13.5, 5.5), (1.0, 9.0)]);
                self.line(&[(3.5, 8.5), (3.5, 18.5)]);
                self.line(&[(11.0, 6.0), (11.0, 18.5)]);
                self.line(&[(17.0, 18.0), (17.0, 3.0)]);
                self.line(&[(14.9, 5.3), (17.0, 3.0), (19.1, 5.3)]);
                self.line(&[(14.9, 15.7), (17.0, 18.0), (19.1, 15.7)]);
            }
            Icon::CanopyGone => {
                self.dashes(&[(1.0, 8.0), (19.0, 3.0)]);
                self.dashes(&[(3.5, 8.0), (3.5, 18.5)]);
                self.dashes(&[(16.5, 4.5), (16.5, 18.5)]);
                self.line(&[(7.0, 10.0), (13.0, 16.0)]);
                self.line(&[(13.0, 10.0), (7.0, 16.0)]);
            }
            Icon::StairGone => {
                self.dashes(&[
                    (1.5, 17.5),
                    (1.5, 13.5),
                    (6.5, 13.5),
                    (6.5, 8.5),
                    (11.5, 8.5),
                    (11.5, 3.5),
                    (18.5, 3.5),
                ]);
                self.line(&[(12.5, 12.5), (17.5, 17.5)]);
                self.line(&[(17.5, 12.5), (12.5, 17.5)]);
            }
            Icon::Railing => {
                self.solid(&[(1.5, 3.0), (18.5, 3.0), (18.5, 5.5), (1.5, 5.5)]);
                for x in [2.5, 15.0] {
                    self.outline(&[(x, 5.5), (x + 2.5, 5.5), (x + 2.5, 18.5), (x, 18.5)]);
                }
                for x in [7.5, 10.0, 12.5] {
                    self.line(&[(x, 5.5), (x, 15.5)]);
                }
                self.line(&[(5.0, 15.5), (15.0, 15.5)]);
            }
            Icon::RailingHeight => {
                self.solid(&[(1.5, 5.5), (12.5, 5.5), (12.5, 8.0), (1.5, 8.0)]);
                for x in [2.5, 7.0, 11.5] {
                    self.line(&[(x, 8.0), (x, 17.5)]);
                }
                self.line(&[(16.5, 17.5), (16.5, 3.0)]);
                self.line(&[(14.2, 5.5), (16.5, 3.0), (18.8, 5.5)]);
                self.line(&[(14.2, 15.0), (16.5, 17.5), (18.8, 15.0)]);
            }
            Icon::RailingGone => {
                self.dashes(&[(1.5, 4.0), (18.5, 4.0)]);
                for x in [2.5, 7.0] {
                    self.dashes(&[(x, 4.0), (x, 18.5)]);
                }
                self.line(&[(12.0, 11.0), (17.5, 16.5)]);
                self.line(&[(17.5, 11.0), (12.0, 16.5)]);
            }
            Icon::Timberwall => {
                self.outline(&[(1.5, 2.5), (18.5, 2.5), (18.5, 17.5), (1.5, 17.5)]);
                for x in [7.2, 12.8] {
                    self.line(&[(x, 2.5), (x, 17.5)]);
                }
                self.line(&[(7.2, 10.0), (12.8, 10.0)]);
                self.line(&[(1.5, 17.5), (7.2, 2.5)]);
                self.line(&[(18.5, 17.5), (12.8, 2.5)]);
            }
            Icon::TimberwallHeight => {
                self.outline(&[(1.0, 3.0), (13.5, 3.0), (13.5, 18.0), (1.0, 18.0)]);
                self.line(&[(7.2, 3.0), (7.2, 18.0)]);
                self.line(&[(7.2, 10.5), (13.5, 10.5)]);
                self.line(&[(1.0, 18.0), (7.2, 3.0)]);
                self.line(&[(17.0, 18.0), (17.0, 3.0)]);
                self.line(&[(14.9, 5.3), (17.0, 3.0), (19.1, 5.3)]);
                self.line(&[(14.9, 15.7), (17.0, 18.0), (19.1, 15.7)]);
            }
            Icon::TimberwallOpening => {
                self.outline(&[(1.5, 2.5), (18.5, 2.5), (18.5, 17.5), (1.5, 17.5)]);
                self.line(&[(1.5, 17.5), (6.5, 2.5)]);
                self.line(&[(6.5, 2.5), (6.5, 17.5)]);
                self.line(&[(15.5, 2.5), (15.5, 17.5)]);
                self.solid(&[(6.5, 5.5), (15.5, 5.5), (15.5, 12.5), (6.5, 12.5)]);
            }
            Icon::TimberwallGone => {
                self.dashes(&[
                    (1.5, 2.5),
                    (18.5, 2.5),
                    (18.5, 17.5),
                    (1.5, 17.5),
                    (1.5, 2.5),
                ]);
                self.dashes(&[(1.5, 17.5), (6.5, 2.5)]);
                self.line(&[(8.5, 7.0), (14.5, 13.0)]);
                self.line(&[(14.5, 7.0), (8.5, 13.0)]);
            }
            Icon::LooseParts => {
                self.outline(&[(1.5, 1.5), (18.5, 1.5), (18.5, 4.5), (1.5, 4.5)]);
                self.outline(&[(1.5, 15.5), (18.5, 15.5), (18.5, 18.5), (1.5, 18.5)]);
                for x in [3.0, 13.8] {
                    self.outline(&[(x, 7.0), (x + 3.2, 7.0), (x + 3.2, 13.0), (x, 13.0)]);
                }
            }
            Icon::PutBack => {
                self.line(&[(1.5, 3.5), (18.5, 3.5)]);
                self.line(&[(1.5, 16.5), (18.5, 16.5)]);
                self.solid(&[(3.0, 3.5), (6.5, 3.5), (6.5, 16.5), (3.0, 16.5)]);
                self.dashes(&[(14.0, 3.5), (14.0, 16.5)]);
                self.dashes(&[(17.5, 3.5), (17.5, 16.5)]);
                self.line(&[(13.0, 10.0), (8.5, 10.0)]);
                self.line(&[(10.8, 7.7), (8.5, 10.0), (10.8, 12.3)]);
            }
            Icon::Change => {
                for (y, x) in [(5.0, 13.0), (10.0, 6.5), (15.0, 11.0)] {
                    self.line(&[(2.0, y), (18.0, y)]);
                    self.dot((x, y), 2.4);
                }
            }
            Icon::Release => {
                self.outline(&[(1.0, 6.5), (6.5, 6.5), (6.5, 13.5), (1.0, 13.5)]);
                self.outline(&[(13.5, 6.5), (19.0, 6.5), (19.0, 13.5), (13.5, 13.5)]);
                self.line(&[(8.4, 8.4), (11.6, 11.6)]);
                self.line(&[(11.6, 8.4), (8.4, 11.6)]);
            }
            Icon::Number => {
                self.outline(&[(1.5, 4.5), (18.5, 4.5), (18.5, 15.5), (1.5, 15.5)]);
                self.line(&[(5.2, 8.4), (7.2, 7.0), (7.2, 13.0)]);
                self.line(&[
                    (10.6, 8.6),
                    (11.4, 7.2),
                    (13.4, 7.2),
                    (14.2, 8.8),
                    (10.6, 13.0),
                    (14.6, 13.0),
                ]);
            }
            Icon::List => {
                self.solid(&[(2.5, 2.5), (17.5, 2.5), (17.5, 6.5), (2.5, 6.5)]);
                self.outline(&[(2.5, 2.5), (17.5, 2.5), (17.5, 17.5), (2.5, 17.5)]);
                self.line(&[(2.5, 12.0), (17.5, 12.0)]);
                self.line(&[(7.5, 2.5), (7.5, 17.5)]);
            }
            Icon::OrderList => {
                // A trolley with timbers on it.
                self.line(&[(1.5, 3.0), (4.5, 3.0), (4.5, 14.0), (18.5, 14.0)]);
                self.solid(&[(6.5, 4.5), (17.0, 4.5), (17.0, 7.5), (6.5, 7.5)]);
                self.outline(&[(6.5, 9.0), (17.0, 9.0), (17.0, 12.0), (6.5, 12.0)]);
                self.dot((7.5, 16.8), 1.5);
                self.dot((15.5, 16.8), 1.5);
            }
            Icon::Cutting => {
                self.solid(&[(1.5, 3.5), (8.0, 3.5), (8.0, 8.0), (1.5, 8.0)]);
                self.solid(&[(8.0, 3.5), (14.5, 3.5), (14.5, 8.0), (8.0, 8.0)]);
                self.outline(&[(14.5, 3.5), (18.5, 3.5), (18.5, 8.0), (14.5, 8.0)]);
                self.solid(&[(1.5, 12.0), (12.0, 12.0), (12.0, 16.5), (1.5, 16.5)]);
                self.outline(&[(12.0, 12.0), (18.5, 12.0), (18.5, 16.5), (12.0, 16.5)]);
            }
            Icon::Boards => {
                // A board with two pieces on it and the rest beside them.
                self.solid(&[(1.5, 3.0), (11.5, 3.0), (11.5, 9.0), (1.5, 9.0)]);
                self.solid(&[(1.5, 10.5), (11.5, 10.5), (11.5, 17.0), (1.5, 17.0)]);
                self.outline(&[(11.5, 3.0), (18.5, 3.0), (18.5, 17.0), (11.5, 17.0)]);
            }
            Icon::Insulation => {
                // Two studs and what is stuffed between them.
                self.solid(&[(1.5, 2.5), (4.5, 2.5), (4.5, 17.5), (1.5, 17.5)]);
                self.solid(&[(15.5, 2.5), (18.5, 2.5), (18.5, 17.5), (15.5, 17.5)]);
                self.line(&[
                    (6.0, 3.0),
                    (14.0, 5.8),
                    (6.0, 8.6),
                    (14.0, 11.4),
                    (6.0, 14.2),
                    (14.0, 17.0),
                ]);
            }
            Icon::Loads | Icon::LoadMove | Icon::LoadDelete | Icon::LoadSheets => {
                // A lorry with its cab at the left, and over the platform what is done with the load.
                self.line(&[(6.0, 14.0), (19.0, 14.0)]);
                self.outline(&[
                    (1.0, 14.0),
                    (1.0, 10.0),
                    (3.0, 7.0),
                    (5.5, 7.0),
                    (5.5, 14.0),
                ]);
                self.circle((4.0, 16.5), 1.8);
                self.circle((15.5, 16.5), 1.8);
                match icon {
                    Icon::LoadMove => {
                        self.line(&[(7.5, 7.5), (18.0, 7.5)]);
                        self.line(&[(14.5, 4.0), (18.0, 7.5), (14.5, 11.0)]);
                    }
                    Icon::LoadDelete => {
                        self.line(&[(9.0, 4.0), (16.5, 11.5)]);
                        self.line(&[(16.5, 4.0), (9.0, 11.5)]);
                    }
                    Icon::LoadSheets => {
                        self.outline(&[(8.0, 1.5), (18.0, 1.5), (18.0, 12.0), (8.0, 12.0)]);
                        self.line(&[(10.0, 5.0), (16.0, 5.0)]);
                        self.line(&[(10.0, 8.5), (16.0, 8.5)]);
                    }
                    _ => {
                        self.solid(&[(7.5, 9.5), (18.5, 9.5), (18.5, 12.5), (7.5, 12.5)]);
                        self.solid(&[(7.5, 5.0), (15.0, 5.0), (15.0, 8.0), (7.5, 8.0)]);
                    }
                }
            }
            Icon::Hardware => {
                for y in [4.5, 10.0, 15.5] {
                    self.line(&[(11.5, y), (18.5, y)]);
                }
                self.solid(&[
                    (3.3, 2.5),
                    (7.2, 2.5),
                    (9.2, 6.0),
                    (7.2, 9.5),
                    (3.3, 9.5),
                    (1.3, 6.0),
                ]);
                self.circle((5.25, 6.0), 1.6);
                self.line(&[(5.25, 12.0), (5.25, 18.5)]);
                self.line(&[(2.5, 12.0), (8.0, 12.0)]);
            }
            Icon::New => {
                self.outline(&[
                    (4.0, 1.5),
                    (11.5, 1.5),
                    (16.0, 6.0),
                    (16.0, 18.5),
                    (4.0, 18.5),
                ]);
                self.line(&[(11.5, 1.5), (11.5, 6.0), (16.0, 6.0)]);
            }
            Icon::Open => {
                self.line(&[
                    (17.0, 8.0),
                    (17.0, 5.5),
                    (9.5, 5.5),
                    (7.5, 3.0),
                    (1.5, 3.0),
                    (1.5, 16.5),
                ]);
                self.solid(&[(1.5, 16.5), (4.8, 8.0), (19.0, 8.0), (16.0, 16.5)]);
            }
            Icon::Save => {
                self.line(&[(1.8, 11.0), (1.8, 17.5), (18.2, 17.5), (18.2, 11.0)]);
                self.line(&[(10.0, 2.0), (10.0, 12.8)]);
                self.line(&[(5.8, 8.8), (10.0, 13.0), (14.2, 8.8)]);
            }
            Icon::Export | Icon::ImportStep => {
                self.outline(&[
                    (1.5, 7.0),
                    (7.5, 4.0),
                    (13.5, 7.0),
                    (13.5, 14.5),
                    (7.5, 17.5),
                    (1.5, 14.5),
                ]);
                self.line(&[(1.5, 7.0), (7.5, 10.0), (13.5, 7.0)]);
                self.line(&[(7.5, 10.0), (7.5, 17.5)]);
                if icon == Icon::Export {
                    self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                } else {
                    self.line(&[(13.0, 3.3), (13.0, 7.3), (17.0, 7.3)]);
                }
                self.line(&[(18.5, 2.0), (13.0, 7.3)]);
            }
            Icon::ExportIfc | Icon::ImportIfc => {
                self.solid(&[(1.0, 11.0), (7.5, 5.5), (14.0, 11.0)]);
                self.line(&[(3.0, 11.0), (3.0, 18.0), (12.0, 18.0), (12.0, 11.0)]);
                if icon == Icon::ExportIfc {
                    self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                } else {
                    self.line(&[(13.0, 3.3), (13.0, 7.3), (17.0, 7.3)]);
                }
                self.line(&[(18.5, 2.0), (13.0, 7.3)]);
            }
            Icon::ExportMesh => {
                self.outline(&[(7.5, 4.0), (13.5, 11.0), (8.5, 17.5), (1.5, 13.0)]);
                self.line(&[(7.5, 4.0), (8.5, 17.5)]);
                self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                self.line(&[(18.5, 2.0), (13.0, 7.3)]);
            }
            Icon::ExportBtlx | Icon::ImportBtlx => {
                // A beam with a notch and a saw cut at its end.
                self.solid(&[
                    (1.0, 9.0),
                    (7.0, 9.0),
                    (7.0, 12.0),
                    (10.0, 12.0),
                    (10.0, 9.0),
                    (13.0, 9.0),
                    (13.0, 16.0),
                    (1.0, 16.0),
                ]);
                self.line(&[(13.0, 9.0), (10.5, 16.0)]);
                if icon == Icon::ExportBtlx {
                    self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                } else {
                    self.line(&[(13.0, 3.3), (13.0, 7.3), (17.0, 7.3)]);
                }
                self.line(&[(18.5, 2.0), (13.0, 7.3)]);
            }
            Icon::Sheet | Icon::SheetCheck => {
                self.outline(&[(3.5, 1.5), (16.5, 1.5), (16.5, 18.5), (3.5, 18.5)]);
                self.solid(&[(6.0, 5.0), (14.0, 5.0), (14.0, 8.0), (6.0, 8.0)]);
                self.line(&[(6.0, 11.0), (14.0, 11.0)]);
                self.line(&[(6.0, 9.8), (6.0, 12.2)]);
                self.line(&[(14.0, 9.8), (14.0, 12.2)]);
                if icon == Icon::SheetCheck {
                    self.line(&[(6.0, 15.5), (8.5, 17.0), (13.5, 13.8)]);
                } else {
                    self.line(&[(6.0, 15.0), (11.0, 15.0)]);
                }
            }
            Icon::SheetPlan | Icon::SheetPlans => {
                if icon == Icon::SheetPlans {
                    self.line(&[(4.0, 1.0), (19.0, 1.0), (19.0, 15.0)]);
                }
                self.outline(&[(2.0, 3.0), (18.0, 3.0), (18.0, 17.0), (2.0, 17.0)]);
                self.line(&[(2.0, 10.0), (9.0, 10.0)]);
                self.line(&[(9.0, 3.0), (9.0, 17.0)]);
                self.line(&[(9.0, 12.0), (18.0, 12.0)]);
                self.line(&[(5.0, 1.0), (5.0, 19.0)]);
                self.solid(&[(3.5, 1.0), (6.5, 1.0), (5.0, 3.0)]);
            }
            Icon::Drawing
            | Icon::NewDrawing
            | Icon::GroundDrawing
            | Icon::KeepDrawing
            | Icon::DrawingList
            | Icon::DrawingThings
            | Icon::EditDrawing
            | Icon::DropDrawing => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.solid(&[(11.5, 13.0), (18.5, 13.0), (18.5, 17.0), (11.5, 17.0)]);
                match icon {
                    Icon::NewDrawing => {
                        self.line(&[(7.0, 5.5), (7.0, 13.5)]);
                        self.line(&[(3.0, 9.5), (11.0, 9.5)]);
                    }
                    Icon::GroundDrawing => {
                        self.outline(&[(3.5, 5.5), (10.0, 5.5), (10.0, 14.5), (3.5, 14.5)]);
                        self.line(&[(3.5, 10.0), (7.0, 10.0)]);
                    }
                    Icon::KeepDrawing => {
                        self.solid(&[(4.5, 3.0), (9.5, 3.0), (9.5, 12.0), (7.0, 9.5), (4.5, 12.0)]);
                    }
                    Icon::DrawingList => {
                        for y in [6.5_f32, 9.5, 12.5] {
                            self.line(&[(4.0, y), (9.5, y)]);
                        }
                    }
                    Icon::DrawingThings => {
                        self.outline(&[(4.0, 5.5), (8.0, 5.5), (8.0, 9.0), (4.0, 9.0)]);
                        self.line(&[(4.0, 13.0), (9.0, 13.0)]);
                        self.line(&[(4.0, 11.5), (4.0, 14.5)]);
                        self.line(&[(9.0, 11.5), (9.0, 14.5)]);
                    }
                    Icon::EditDrawing => {
                        self.line(&[(4.0, 14.0), (4.8, 11.2), (11.5, 4.8), (13.5, 6.8)]);
                        self.line(&[(13.5, 6.8), (6.8, 13.2), (4.0, 14.0)]);
                    }
                    Icon::DropDrawing => {
                        self.line(&[(4.0, 5.8), (10.0, 11.8)]);
                        self.line(&[(10.0, 5.8), (4.0, 11.8)]);
                    }
                    _ => {
                        self.outline(&[(4.0, 6.0), (9.0, 6.0), (9.0, 12.0), (4.0, 12.0)]);
                        self.line(&[(11.5, 6.0), (16.0, 6.0)]);
                    }
                }
            }
            Icon::CopyDrawing => {
                self.line(&[
                    (4.5, 4.5),
                    (4.5, 1.5),
                    (18.5, 1.5),
                    (18.5, 13.0),
                    (15.5, 13.0),
                ]);
                self.outline(&[(1.5, 4.5), (15.5, 4.5), (15.5, 17.5), (1.5, 17.5)]);
                self.solid(&[(9.5, 14.0), (15.5, 14.0), (15.5, 17.5), (9.5, 17.5)]);
            }
            Icon::PrintDrawing => {
                self.line(&[(5.0, 7.0), (5.0, 1.5), (15.0, 1.5), (15.0, 7.0)]);
                self.outline(&[(1.5, 7.0), (18.5, 7.0), (18.5, 14.0), (1.5, 14.0)]);
                self.solid(&[(5.0, 11.0), (15.0, 11.0), (15.0, 18.5), (5.0, 18.5)]);
            }
            Icon::MoveOnDrawing
            | Icon::HideOnDrawing
            | Icon::ShowOnDrawing
            | Icon::ResetDrawing => {
                self.line(&[(2.0, 6.0), (18.0, 6.0)]);
                self.line(&[(4.0, 3.0), (4.0, 9.0)]);
                self.line(&[(16.0, 3.0), (16.0, 9.0)]);
                match icon {
                    Icon::MoveOnDrawing => {
                        self.line(&[(10.0, 8.5), (10.0, 18.0)]);
                        self.line(&[(6.8, 14.8), (10.0, 18.0), (13.2, 14.8)]);
                    }
                    Icon::HideOnDrawing => {
                        self.line(&[(6.5, 11.5), (13.5, 18.5)]);
                        self.line(&[(13.5, 11.5), (6.5, 18.5)]);
                    }
                    Icon::ShowOnDrawing => {
                        self.line(&[(5.5, 14.5), (8.8, 18.0), (15.0, 11.5)]);
                    }
                    _ => {
                        self.line(&[(15.0, 18.0), (15.0, 13.5), (5.0, 13.5)]);
                        self.line(&[(8.2, 10.6), (5.0, 13.5), (8.2, 16.6)]);
                    }
                }
            }
            Icon::AddPlanView | Icon::EditPlanView | Icon::DropPlanView => {
                self.line(&[(1.5, 4.5), (1.5, 1.5), (4.5, 1.5)]);
                self.line(&[(10.5, 1.5), (13.5, 1.5), (13.5, 4.5)]);
                self.line(&[(1.5, 10.5), (1.5, 13.5), (4.5, 13.5)]);
                self.outline(&[
                    (4.0, 10.5),
                    (4.0, 7.5),
                    (7.5, 4.0),
                    (11.0, 7.5),
                    (11.0, 10.5),
                ]);
                match icon {
                    Icon::AddPlanView => {
                        self.line(&[(14.5, 11.0), (14.5, 18.5)]);
                        self.line(&[(10.7, 14.7), (18.3, 14.7)]);
                    }
                    Icon::EditPlanView => {
                        self.line(&[(8.5, 14.0), (18.5, 14.0)]);
                        self.line(&[(8.5, 17.5), (18.5, 17.5)]);
                        self.solid(&[(14.5, 12.5), (16.5, 12.5), (16.5, 15.5), (14.5, 15.5)]);
                        self.solid(&[(10.5, 16.0), (12.5, 16.0), (12.5, 19.0), (10.5, 19.0)]);
                    }
                    _ => {
                        self.line(&[(11.5, 12.0), (18.0, 18.5)]);
                        self.line(&[(18.0, 12.0), (11.5, 18.5)]);
                    }
                }
            }
            Icon::ArrangePlan => {
                self.outline(&[(1.5, 2.0), (11.0, 2.0), (11.0, 9.0), (1.5, 9.0)]);
                self.outline(&[(14.0, 2.0), (18.5, 2.0), (18.5, 9.0), (14.0, 9.0)]);
                self.outline(&[(1.5, 12.0), (11.0, 12.0), (11.0, 18.0), (1.5, 18.0)]);
                self.solid(&[(14.0, 12.0), (18.5, 12.0), (18.5, 18.0), (14.0, 18.0)]);
            }
            Icon::MeasureView => {
                self.outline(&[
                    (7.0, 12.5),
                    (7.0, 6.5),
                    (12.75, 1.5),
                    (18.5, 6.5),
                    (18.5, 12.5),
                ]);
                self.line(&[(2.5, 1.5), (2.5, 12.5)]);
                for y in [1.5_f32, 6.5, 12.5] {
                    self.line(&[(1.0, y + 1.0), (4.0, y - 1.0)]);
                }
                self.line(&[(7.0, 17.0), (18.5, 17.0)]);
                for x in [7.0_f32, 18.5] {
                    self.line(&[(x - 1.0, 18.5), (x + 1.0, 15.5)]);
                }
            }
            Icon::DimensionOnDrawing
            | Icon::PlacesOfChain
            | Icon::SetOnDrawing
            | Icon::TakeOffDrawing => {
                self.line(&[(1.5, 5.0), (18.5, 5.0)]);
                for x in [3.5_f32, 10.0, 16.5] {
                    self.line(&[(x - 1.5, 6.5), (x + 1.5, 3.5)]);
                }
                match icon {
                    Icon::DimensionOnDrawing => {
                        for x in [3.5_f32, 10.0, 16.5] {
                            self.line(&[(x, 8.0), (x, 14.0)]);
                        }
                        self.solid(&[(2.0, 14.0), (18.0, 14.0), (18.0, 17.5), (2.0, 17.5)]);
                    }
                    Icon::PlacesOfChain => {
                        self.line(&[(3.0, 13.5), (9.0, 13.5)]);
                        self.line(&[(6.0, 10.5), (6.0, 16.5)]);
                        self.line(&[(12.0, 13.5), (18.0, 13.5)]);
                    }
                    Icon::SetOnDrawing => {
                        self.line(&[(5.0, 18.0), (5.8, 15.2), (12.5, 8.8), (14.5, 10.8)]);
                        self.line(&[(14.5, 10.8), (7.8, 17.2), (5.0, 18.0)]);
                    }
                    _ => {
                        self.line(&[(4.5, 10.5), (15.5, 10.5)]);
                        self.solid(&[(5.5, 10.5), (14.5, 10.5), (13.5, 18.5), (6.5, 18.5)]);
                    }
                }
            }
            Icon::LineOnDrawing => {
                self.line(&[(3.0, 15.0), (9.0, 6.0), (17.0, 11.0)]);
                for end in [(3.0, 15.0), (9.0, 6.0), (17.0, 11.0)] {
                    self.dot(end, 1.6);
                }
            }
            Icon::ArrowOnDrawing => {
                self.line(&[(3.0, 17.0), (16.5, 3.5)]);
                self.line(&[(9.5, 4.0), (16.5, 3.5), (16.0, 10.5)]);
            }
            Icon::ShapeOnDrawing => {
                self.outline(&[(2.5, 5.0), (17.5, 5.0), (17.5, 15.0), (2.5, 15.0)]);
            }
            Icon::CircleOnDrawing => {
                self.circle((10.0, 10.0), 7.0);
                self.dot((10.0, 10.0), 1.2);
            }
            Icon::ArcOnDrawing => {
                self.arc((10.0, 14.5), 7.5, 180.0, 360.0);
                self.dot((2.5, 14.5), 1.6);
                self.dot((17.5, 14.5), 1.6);
            }
            Icon::CloudOnDrawing => {
                for (x, from) in [(6.0_f32, 180.0_f32), (14.0, 180.0)] {
                    self.arc((x, 7.0), 4.0, from, from + 180.0);
                    self.arc((x, 13.0), 4.0, from - 180.0, from);
                }
                self.arc((2.5, 10.0), 3.0, 60.0, 300.0);
                self.arc((17.5, 10.0), 3.0, -120.0, 120.0);
            }
            Icon::AreaOnDrawing => {
                self.solid(&[(2.5, 4.0), (17.5, 4.0), (17.5, 16.0), (2.5, 16.0)]);
                self.line(&[(2.5, 11.0), (9.5, 4.0)]);
                self.line(&[(4.0, 16.0), (16.0, 4.0)]);
                self.line(&[(10.5, 16.0), (17.5, 9.0)]);
            }
            Icon::TextOnDrawing => {
                self.line(&[(4.0, 6.0), (4.0, 3.5), (16.0, 3.5), (16.0, 6.0)]);
                self.line(&[(10.0, 3.5), (10.0, 16.5)]);
                self.line(&[(7.5, 16.5), (12.5, 16.5)]);
            }
            Icon::NoteOnDrawing => {
                self.line(&[(3.0, 17.0), (9.0, 8.0), (11.0, 8.0)]);
                self.line(&[(3.5, 12.5), (3.0, 17.0), (7.0, 15.0)]);
                self.line(&[(12.5, 4.5), (18.5, 4.5)]);
                self.line(&[(12.5, 8.0), (18.5, 8.0)]);
                self.line(&[(12.5, 11.5), (16.5, 11.5)]);
            }
            Icon::SignOnDrawing => {
                self.circle((10.0, 11.5), 6.5);
                self.solid(&[(10.0, 1.5), (13.0, 14.5), (7.0, 14.5)]);
            }
            Icon::BarOnDrawing => {
                self.outline(&[(1.5, 9.0), (18.5, 9.0), (18.5, 13.0), (1.5, 13.0)]);
                self.solid(&[(1.5, 9.0), (7.0, 9.0), (7.0, 13.0), (1.5, 13.0)]);
                self.solid(&[(12.5, 9.0), (18.5, 9.0), (18.5, 13.0), (12.5, 13.0)]);
                self.line(&[(1.5, 6.0), (1.5, 9.0)]);
                self.line(&[(18.5, 6.0), (18.5, 9.0)]);
            }
            Icon::BoltOnDrawing => {
                self.line(&[(1.0, 13.5), (19.0, 13.5)]);
                self.line(&[(4.0, 9.5), (4.0, 17.5)]);
                self.line(&[(16.0, 9.5), (16.0, 17.5)]);
                self.circle((10.0, 5.0), 3.0);
            }
            Icon::SymbolOnDrawing | Icon::KeepSymbol => {
                self.solid(&[(3.0, 9.0), (8.0, 1.5), (13.0, 9.0)]);
                self.circle((13.0, 12.5), 4.5);
                if icon == Icon::KeepSymbol {
                    self.line(&[(2.0, 12.0), (2.0, 18.5), (18.5, 18.5), (18.5, 12.0)]);
                }
            }
            Icon::GroupOnDrawing => {
                self.line(&[(2.0, 6.0), (2.0, 2.0), (6.0, 2.0)]);
                self.line(&[(14.0, 18.0), (18.0, 18.0), (18.0, 14.0)]);
                self.outline(&[(5.0, 5.0), (11.0, 5.0), (11.0, 10.0), (5.0, 10.0)]);
                self.circle((12.5, 12.5), 3.0);
            }
            Icon::CopyOnDrawing => {
                self.line(&[(2.0, 11.0), (9.0, 2.0)]);
                self.line(&[(11.0, 18.0), (18.0, 9.0)]);
                self.line(&[(6.5, 10.0), (11.0, 13.5)]);
                self.line(&[(7.5, 13.8), (11.0, 13.5), (10.5, 10.0)]);
            }
            Icon::OrderOnDrawing => {
                self.solid(&[(2.0, 7.0), (12.0, 7.0), (12.0, 17.0), (2.0, 17.0)]);
                self.outline(&[(7.0, 2.0), (18.0, 2.0), (18.0, 12.0), (7.0, 12.0)]);
            }
            Icon::PictureOnDrawing => {
                self.outline(&[(2.0, 4.0), (18.0, 4.0), (18.0, 16.0), (2.0, 16.0)]);
                self.line(&[
                    (2.0, 14.0),
                    (7.5, 8.5),
                    (12.0, 13.0),
                    (14.0, 11.0),
                    (18.0, 14.5),
                ]);
                self.circle((13.5, 7.5), 1.5);
            }
            Icon::AngleOnDrawing => {
                self.line(&[(16.5, 3.0), (2.0, 17.0), (18.5, 17.0)]);
                self.line(&[(9.8, 9.5), (12.0, 12.8), (12.6, 17.0)]);
            }
            Icon::DiameterOnDrawing => {
                self.circle((10.0, 10.0), 6.0);
                self.line(&[(2.0, 18.0), (18.0, 2.0)]);
            }
            Icon::HeightOnDrawing => {
                self.line(&[(1.5, 16.0), (18.5, 16.0)]);
                self.solid(&[(5.0, 9.5), (12.0, 9.5), (8.5, 16.0)]);
                self.line(&[(8.5, 9.5), (8.5, 4.0), (18.0, 4.0)]);
            }
            Icon::BackToModel => {
                self.outline(&[
                    (10.0, 1.5),
                    (17.5, 5.5),
                    (17.5, 14.5),
                    (10.0, 18.5),
                    (2.5, 14.5),
                    (2.5, 5.5),
                ]);
                self.line(&[(2.5, 5.5), (10.0, 9.5), (17.5, 5.5)]);
                self.line(&[(10.0, 9.5), (10.0, 18.5)]);
            }
            Icon::GroundPlan => {
                self.solid(&[(1.5, 2.0), (18.5, 2.0), (18.5, 4.5), (1.5, 4.5)]);
                self.solid(&[(1.5, 4.5), (4.0, 4.5), (4.0, 18.0), (1.5, 18.0)]);
                self.solid(&[(4.0, 15.5), (7.0, 15.5), (7.0, 18.0), (4.0, 18.0)]);
                self.solid(&[(16.0, 4.5), (18.5, 4.5), (18.5, 18.0), (16.0, 18.0)]);
                self.line(&[(7.0, 16.0), (7.0, 7.5)]);
                self.line(&[
                    (7.0, 7.5),
                    (10.4, 8.2),
                    (13.2, 10.0),
                    (15.1, 12.7),
                    (15.8, 16.0),
                ]);
            }
            Icon::SheetView => {
                self.outline(&[(1.5, 2.0), (18.5, 2.0), (18.5, 18.0), (1.5, 18.0)]);
                self.line(&[(4.0, 9.0), (7.0, 6.0), (13.0, 6.0), (16.0, 9.0)]);
                self.line(&[(4.0, 9.0), (7.0, 12.0), (13.0, 12.0), (16.0, 9.0)]);
                self.solid(&[(8.7, 7.7), (11.3, 7.7), (11.3, 10.3), (8.7, 10.3)]);
                self.line(&[(10.5, 15.0), (18.5, 15.0)]);
            }
            Icon::Permit => {
                self.outline(&[(1.5, 4.5), (15.5, 4.5), (15.5, 18.5), (1.5, 18.5)]);
                self.line(&[(4.5, 1.5), (18.5, 1.5), (18.5, 15.5)]);
                self.line(&[(3.5, 11.0), (8.5, 7.0), (13.5, 11.0)]);
                self.line(&[(5.0, 10.0), (5.0, 15.5), (12.0, 15.5), (12.0, 10.0)]);
            }
            Icon::PermitDrawing => {
                self.outline(&[(1.5, 4.5), (15.5, 4.5), (15.5, 18.5), (1.5, 18.5)]);
                self.line(&[(4.5, 1.5), (18.5, 1.5), (18.5, 15.5)]);
                self.line(&[(3.5, 11.5), (7.0, 8.0), (10.5, 11.5)]);
                self.line(&[(4.5, 10.5), (4.5, 15.0), (9.5, 15.0), (9.5, 10.5)]);
                self.solid(&[
                    (11.0, 4.5),
                    (14.0, 4.5),
                    (14.0, 11.0),
                    (12.5, 9.5),
                    (11.0, 11.0),
                ]);
            }
            Icon::PlanSet => {
                self.outline(&[(1.5, 6.5), (11.5, 6.5), (11.5, 18.5), (1.5, 18.5)]);
                self.line(&[(4.5, 4.0), (14.5, 4.0), (14.5, 15.5)]);
                self.line(&[(7.5, 1.5), (18.0, 1.5), (18.0, 12.5)]);
                self.line(&[(4.0, 10.0), (9.0, 10.0)]);
                self.line(&[(4.0, 13.0), (9.0, 13.0)]);
            }
            Icon::SheetRenew => {
                self.outline(&[(2.0, 2.0), (13.0, 2.0), (13.0, 18.0), (2.0, 18.0)]);
                self.line(&[(4.5, 6.0), (10.5, 6.0)]);
                self.line(&[(18.0, 14.0), (18.0, 9.0), (8.0, 9.0)]);
                self.line(&[(10.4, 6.8), (8.0, 9.0), (10.4, 11.4)]);
            }
            Icon::Project => {
                self.outline(&[(4.0, 7.5), (16.0, 7.5), (10.0, 1.5)]);
                self.line(&[(5.5, 7.5), (5.5, 11.0), (14.5, 11.0), (14.5, 7.5)]);
                self.line(&[(2.0, 14.0), (18.0, 14.0)]);
                self.line(&[(2.0, 17.5), (12.0, 17.5)]);
            }
            Icon::ProjectChange | Icon::DropProjectChange => {
                self.outline(&[(10.0, 2.0), (18.5, 17.0), (1.5, 17.0)]);
                if icon == Icon::ProjectChange {
                    self.line(&[(10.0, 8.0), (10.0, 14.5)]);
                    self.line(&[(6.8, 11.3), (13.2, 11.3)]);
                } else {
                    self.line(&[(7.5, 9.5), (12.5, 14.5)]);
                    self.line(&[(12.5, 9.5), (7.5, 14.5)]);
                }
            }
            Icon::Firm => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 12.0), (1.5, 12.0)]);
                self.line(&[(4.5, 6.2), (15.5, 6.2)]);
                self.line(&[(4.5, 9.0), (11.5, 9.0)]);
                self.line(&[(5.0, 12.0), (5.0, 18.5)]);
                self.line(&[(15.0, 12.0), (15.0, 18.5)]);
            }
            Icon::Logo | Icon::DropLogo => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                if icon == Icon::Logo {
                    self.solid(&[(4.0, 14.5), (8.5, 7.0), (13.0, 14.5)]);
                    self.dot((14.2, 7.0), 1.7);
                } else {
                    self.line(&[(6.5, 6.5), (13.5, 13.5)]);
                    self.line(&[(13.5, 6.5), (6.5, 13.5)]);
                }
            }
            Icon::SheetSetup => {
                self.outline(&[(3.0, 1.5), (17.0, 1.5), (17.0, 18.5), (3.0, 18.5)]);
                self.circle((6.0, 6.5), 1.2);
                self.circle((6.0, 13.5), 1.2);
                self.dashes(&[(9.0, 1.5), (9.0, 18.5)]);
            }
            Icon::TitleBlock
            | Icon::DropTitleBlock
            | Icon::TitleBlockList
            | Icon::TitleBlocksOut
            | Icon::TitleBlocksIn => {
                self.line(&[(1.5, 18.5), (18.5, 18.5), (18.5, 1.5)]);
                self.outline(&[(4.5, 10.0), (18.5, 10.0), (18.5, 18.5), (4.5, 18.5)]);
                self.line(&[(4.5, 14.2), (18.5, 14.2)]);
                self.line(&[(11.0, 14.2), (11.0, 18.5)]);
                match icon {
                    Icon::DropTitleBlock => {
                        self.line(&[(4.0, 2.0), (9.0, 7.0)]);
                        self.line(&[(9.0, 2.0), (4.0, 7.0)]);
                    }
                    Icon::TitleBlockList => {
                        self.line(&[(4.5, 2.5), (14.0, 2.5)]);
                        self.line(&[(4.5, 6.0), (14.0, 6.0)]);
                    }
                    Icon::TitleBlocksOut => {
                        self.line(&[(5.5, 2.0), (9.5, 2.0), (9.5, 6.0)]);
                        self.line(&[(9.5, 2.0), (4.0, 7.3)]);
                    }
                    Icon::TitleBlocksIn => {
                        self.line(&[(4.0, 3.3), (4.0, 7.3), (8.0, 7.3)]);
                        self.line(&[(9.5, 2.0), (4.0, 7.3)]);
                    }
                    _ => {}
                }
            }
            Icon::ImportCadwork => {
                self.solid(&[(1.5, 11.0), (9.0, 11.0), (9.0, 18.0), (1.5, 18.0)]);
                self.line(&[(1.5, 11.0), (5.0, 8.0), (10.0, 8.0)]);
                self.line(&[(9.0, 18.0), (13.0, 14.8), (13.0, 10.5)]);
                self.line(&[(13.0, 3.3), (13.0, 7.3), (17.0, 7.3)]);
                self.line(&[(18.5, 2.0), (13.0, 7.3)]);
            }
            Icon::StepJoint => {
                // A strut set into the notch of a sill.
                self.line(&[(8.0, 15.7), (6.0, 12.5), (1.2, 12.5), (1.2, 18.5)]);
                self.line(&[(1.2, 18.5), (18.8, 18.5), (18.8, 12.5), (14.0, 12.5)]);
                self.solid(&[
                    (6.0, 12.5),
                    (12.2, 1.8),
                    (18.2, 5.3),
                    (14.0, 12.5),
                    (8.0, 15.7),
                ]);
            }
            Icon::BoltedCrossings => {
                // One beam across two others, with a bolt head at both crossings.
                self.outline(&[(1.5, 7.0), (18.5, 7.0), (18.5, 13.0), (1.5, 13.0)]);
                for x in [3.5, 11.5] {
                    self.line(&[(x, 7.0), (x, 1.5), (x + 5.0, 1.5), (x + 5.0, 7.0)]);
                    self.line(&[(x, 13.0), (x, 18.5), (x + 5.0, 18.5), (x + 5.0, 13.0)]);
                    self.solid(&[
                        (x + 1.0, 8.5),
                        (x + 4.0, 8.5),
                        (x + 4.0, 11.5),
                        (x + 1.0, 11.5),
                    ]);
                }
            }
            Icon::Brace => {
                self.outline(&[(1.5, 1.5), (18.5, 1.5), (18.5, 6.0), (1.5, 6.0)]);
                self.line(&[(3.0, 6.0), (3.0, 18.5), (8.0, 18.5), (8.0, 6.0)]);
                self.solid(&[(8.0, 11.5), (13.5, 6.0), (18.5, 6.0), (8.0, 16.5)]);
            }
            Icon::Tongue => {
                self.line(&[(9.2, 5.0), (1.5, 5.0), (1.5, 15.0), (9.2, 15.0)]);
                self.line(&[(9.2, 5.0), (9.2, 8.0)]);
                self.line(&[(9.2, 12.0), (9.2, 15.0)]);
                self.line(&[(10.8, 5.0), (18.5, 5.0), (18.5, 15.0), (10.8, 15.0)]);
                self.line(&[(10.8, 5.0), (10.8, 8.0)]);
                self.line(&[(10.8, 12.0), (10.8, 15.0)]);
                self.solid(&[(5.0, 8.0), (15.0, 8.0), (15.0, 12.0), (5.0, 12.0)]);
            }
            Icon::Pegs => {
                self.line(&[(1.5, 9.0), (1.5, 18.5), (18.5, 18.5), (18.5, 9.0)]);
                self.line(&[(1.5, 9.0), (6.0, 9.0)]);
                self.line(&[(14.0, 9.0), (18.5, 9.0)]);
                self.line(&[(6.0, 1.5), (6.0, 15.5), (14.0, 15.5), (14.0, 1.5)]);
                self.solid(&[(8.5, 10.0), (11.5, 10.0), (11.5, 13.0), (8.5, 13.0)]);
            }
            Icon::Rebate => {
                self.tint(&[(1.5, 5.0), (6.5, 5.0), (6.5, 15.0), (1.5, 15.0)]);
                self.tint(&[(6.5, 5.0), (13.5, 5.0), (13.5, 10.0), (6.5, 10.0)]);
                self.outline(&[(1.5, 5.0), (18.5, 5.0), (18.5, 15.0), (1.5, 15.0)]);
                self.line(&[(13.5, 5.0), (13.5, 10.0), (6.5, 10.0), (6.5, 15.0)]);
            }
            Icon::Dovetail => {
                self.line(&[(8.0, 1.5), (18.5, 1.5), (18.5, 18.5), (8.0, 18.5)]);
                self.line(&[(8.0, 1.5), (8.0, 8.0)]);
                self.line(&[(8.0, 12.0), (8.0, 18.5)]);
                self.line(&[(8.0, 6.0), (1.2, 6.0), (1.2, 14.0), (8.0, 14.0)]);
                self.solid(&[(8.0, 8.0), (14.5, 5.0), (14.5, 15.0), (8.0, 12.0)]);
            }
            Icon::Sheathing => {
                self.solid(&[(3.0, 1.5), (17.0, 1.5), (17.0, 18.5), (3.0, 18.5)]);
                for y in [4.0, 8.0, 12.0, 16.0] {
                    self.dot((5.5, y), 0.8);
                    self.dot((14.5, y), 0.8);
                }
                for y in [4.0, 10.0, 16.0] {
                    self.dot((10.0, y), 0.8);
                }
            }
            Icon::ElementScrews => {
                self.solid(&[(3.5, 1.5), (10.0, 1.5), (10.0, 18.5), (3.5, 18.5)]);
                self.solid(&[(10.0, 1.5), (16.5, 1.5), (16.5, 18.5), (10.0, 18.5)]);
                for y in [6.0, 14.0] {
                    self.line(&[(1.5, y - 2.0), (1.5, y + 2.0)]);
                    self.line(&[(1.5, y), (14.5, y)]);
                }
            }
            Icon::ElementScrewsList => {
                for y in [4.5, 10.0, 15.5] {
                    self.line(&[(1.5, y - 2.0), (1.5, y + 2.0)]);
                    self.line(&[(1.5, y), (9.0, y)]);
                    self.line(&[(12.0, y), (18.5, y)]);
                }
            }
            Icon::SheathingList => {
                self.solid(&[(1.5, 1.5), (9.5, 1.5), (9.5, 18.5), (1.5, 18.5)]);
                for y in [4.5, 10.0, 15.5] {
                    self.dot((3.5, y), 0.8);
                    self.dot((7.5, y), 0.8);
                    self.line(&[(12.0, y), (18.5, y)]);
                }
            }
            Icon::Hanger => {
                self.line(&[(6.0, 7.0), (6.0, 1.5), (14.0, 1.5), (14.0, 7.0)]);
                self.tint(&[(1.5, 7.0), (6.0, 7.0), (6.0, 18.5), (1.5, 18.5)]);
                self.tint(&[(6.0, 15.5), (14.0, 15.5), (14.0, 18.5), (6.0, 18.5)]);
                self.tint(&[(14.0, 7.0), (18.5, 7.0), (18.5, 18.5), (14.0, 18.5)]);
                self.outline(&[
                    (1.5, 7.0),
                    (6.0, 7.0),
                    (6.0, 15.5),
                    (14.0, 15.5),
                    (14.0, 7.0),
                    (18.5, 7.0),
                    (18.5, 18.5),
                    (1.5, 18.5),
                ]);
                for (x, y) in [(3.7, 10.5), (3.7, 15.0), (16.3, 10.5), (16.3, 15.0)] {
                    self.dot((x, y), 0.9);
                }
            }
            Icon::Bracket => {
                self.line(&[(2.5, 14.0), (2.5, 1.5), (8.5, 1.5), (8.5, 14.0)]);
                self.outline(&[(1.0, 14.0), (19.0, 14.0), (19.0, 18.5), (1.0, 18.5)]);
                self.tint(&[(8.5, 4.5), (11.5, 4.5), (11.5, 14.0), (8.5, 14.0)]);
                self.tint(&[(11.5, 11.0), (18.0, 11.0), (18.0, 14.0), (11.5, 14.0)]);
                self.outline(&[
                    (8.5, 4.5),
                    (11.5, 4.5),
                    (11.5, 11.0),
                    (18.0, 11.0),
                    (18.0, 14.0),
                    (8.5, 14.0),
                ]);
            }
            Icon::Splice => {
                self.tint(&[(1.0, 6.0), (6.0, 6.0), (6.0, 14.0), (1.0, 14.0)]);
                self.tint(&[(6.0, 10.0), (14.0, 10.0), (14.0, 14.0), (6.0, 14.0)]);
                self.outline(&[(1.0, 6.0), (19.0, 6.0), (19.0, 14.0), (1.0, 14.0)]);
                self.line(&[(6.0, 6.0), (6.0, 10.0), (14.0, 10.0), (14.0, 14.0)]);
            }
            Icon::Bridle => {
                // Drawn a little apart, so that the slot shows.
                self.tint(&[(1.0, 5.0), (6.0, 5.0), (6.0, 15.0), (1.0, 15.0)]);
                self.tint(&[(6.0, 8.5), (12.0, 8.5), (12.0, 11.5), (6.0, 11.5)]);
                self.line(&[(1.0, 5.0), (6.0, 5.0), (6.0, 8.5), (12.0, 8.5)]);
                self.line(&[(1.0, 15.0), (6.0, 15.0), (6.0, 11.5), (12.0, 11.5)]);
                self.line(&[(12.0, 8.5), (12.0, 11.5)]);
                self.outline(&[
                    (9.0, 5.0),
                    (19.0, 5.0),
                    (19.0, 15.0),
                    (9.0, 15.0),
                    (9.0, 11.5),
                    (14.5, 11.5),
                    (14.5, 8.5),
                    (9.0, 8.5),
                ]);
            }
            Icon::KeepPreset | Icon::ForgetPreset => {
                // A ribbon that marks a page.
                self.tint(&[(4.5, 2.0), (15.5, 2.0), (15.5, 14.0), (4.5, 14.0)]);
                self.outline(&[
                    (4.5, 2.0),
                    (15.5, 2.0),
                    (15.5, 18.5),
                    (10.0, 14.0),
                    (4.5, 18.5),
                ]);
                self.line(&[(7.3, 8.0), (12.7, 8.0)]);
                if icon == Icon::KeepPreset {
                    self.line(&[(10.0, 5.3), (10.0, 10.7)]);
                }
            }
            Icon::MeasureAngle => {
                self.line(&[(15.5, 3.0), (2.5, 16.0), (18.5, 16.0)]);
                self.arc((2.5, 16.0), 9.5, -45.0, 0.0);
            }
            Icon::Measure => {
                self.line(&[(2.0, 4.0), (2.0, 16.0)]);
                self.line(&[(18.0, 4.0), (18.0, 16.0)]);
                self.line(&[(2.0, 10.0), (18.0, 10.0)]);
                self.line(&[(5.2, 7.2), (2.4, 10.0), (5.2, 12.8)]);
                self.line(&[(14.8, 7.2), (17.6, 10.0), (14.8, 12.8)]);
            }
            Icon::PlaneOfFace => {
                self.tint(&[(10.0, 10.0), (17.5, 6.0), (17.5, 14.5), (10.0, 18.5)]);
                self.outline(&[
                    (2.5, 6.0),
                    (10.0, 2.0),
                    (17.5, 6.0),
                    (17.5, 14.5),
                    (10.0, 18.5),
                    (2.5, 14.5),
                ]);
                self.line(&[(2.5, 6.0), (10.0, 10.0), (17.5, 6.0)]);
                self.line(&[(10.0, 10.0), (10.0, 18.5)]);
            }
            Icon::PlaneOfView => {
                self.solid(&[(1.5, 3.5), (18.5, 3.5), (18.5, 16.5), (1.5, 16.5)]);
                self.line(&[(5.5, 6.5), (5.5, 13.0), (13.5, 13.0)]);
                self.dot((5.5, 13.0), 1.4);
            }
            Icon::PlaneOfPoints => {
                self.tint(&[(6.5, 4.0), (18.5, 4.0), (13.5, 16.0), (1.5, 16.0)]);
                self.outline(&[(6.5, 4.0), (18.5, 4.0), (13.5, 16.0), (1.5, 16.0)]);
                for point in [(4.0, 13.5), (12.0, 13.5), (11.0, 6.5)] {
                    self.dot(point, 1.6);
                }
            }
            Icon::PlaneOff => {
                self.dashes(&[
                    (1.5, 3.5),
                    (18.5, 3.5),
                    (18.5, 16.5),
                    (1.5, 16.5),
                    (1.5, 3.5),
                ]);
                self.line(&[(5.0, 13.7), (15.0, 6.3)]);
            }
            Icon::Agents => {
                self.solid(&[(3.8, 7.0), (16.2, 7.0), (16.2, 17.0), (3.8, 17.0)]);
                self.line(&[(10.0, 7.0), (10.0, 3.8)]);
                self.dot((10.0, 2.8), 1.5);
                self.dot((7.3, 11.0), 1.3);
                self.dot((12.7, 11.0), 1.3);
                self.line(&[(7.3, 14.3), (12.7, 14.3)]);
                self.line(&[(1.3, 10.5), (1.3, 13.5)]);
                self.line(&[(18.7, 10.5), (18.7, 13.5)]);
            }
            Icon::Undo | Icon::Redo => {
                let mirrored = icon == Icon::Redo;
                let flip = |points: &[(f32, f32)]| -> Vec<(f32, f32)> {
                    points
                        .iter()
                        .map(|(x, y)| if mirrored { (20.0 - x, *y) } else { (*x, *y) })
                        .collect()
                };
                self.line(&flip(&[(6.8, 3.0), (2.5, 7.3), (6.8, 11.6)]));
                let bow = [
                    (2.5, 7.3),
                    (11.5, 7.3),
                    (14.4, 8.1),
                    (16.5, 10.0),
                    (17.3, 12.4),
                    (16.5, 14.8),
                    (14.4, 16.7),
                    (11.5, 17.3),
                    (8.5, 17.3),
                ];
                self.line(&flip(&bow));
            }
            Icon::Select => {
                self.outline(&[
                    (4.0, 1.5),
                    (16.5, 11.0),
                    (10.6, 11.8),
                    (13.2, 17.2),
                    (10.8, 18.4),
                    (8.2, 13.0),
                    (4.0, 16.8),
                ]);
            }
            Icon::Delete => {
                self.outline(&[(4.2, 5.5), (15.8, 5.5), (14.8, 18.5), (5.2, 18.5)]);
                self.line(&[(2.0, 5.5), (18.0, 5.5)]);
                self.line(&[(7.5, 5.5), (7.5, 2.5), (12.5, 2.5), (12.5, 5.5)]);
                self.line(&[(8.2, 9.0), (8.5, 15.0)]);
                self.line(&[(11.8, 9.0), (11.5, 15.0)]);
            }
            Icon::Attributes => {
                self.outline(&[
                    (1.5, 2.5),
                    (9.5, 2.5),
                    (18.5, 11.0),
                    (10.5, 18.5),
                    (1.5, 10.0),
                ]);
                self.circle((6.0, 6.8), 1.6);
            }
            Icon::Materials
            | Icon::DropMaterial
            | Icon::KeepMaterial
            | Icon::MaterialList
            | Icon::ExportMaterials
            | Icon::ImportMaterials => {
                // Three samples: a solid one, an outlined one and a tinted one.
                self.solid(&[(1.5, 2.5), (11.5, 2.5), (11.5, 6.0), (1.5, 6.0)]);
                self.outline(&[(1.5, 8.25), (11.5, 8.25), (11.5, 11.75), (1.5, 11.75)]);
                self.tint(&[(1.5, 14.0), (11.5, 14.0), (11.5, 17.5), (1.5, 17.5)]);
                self.line(&[(1.5, 14.0), (11.5, 14.0)]);
                match icon {
                    Icon::DropMaterial => {
                        self.line(&[(13.5, 8.0), (18.5, 13.0)]);
                        self.line(&[(18.5, 8.0), (13.5, 13.0)]);
                    }
                    Icon::KeepMaterial => {
                        self.line(&[(13.0, 10.5), (15.5, 13.0), (19.0, 7.5)]);
                    }
                    Icon::MaterialList => {
                        for y in [4.25, 10.0, 15.75] {
                            self.line(&[(14.0, y), (18.5, y)]);
                        }
                    }
                    Icon::ExportMaterials => {
                        self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                        self.line(&[(18.5, 2.0), (13.0, 7.3)]);
                    }
                    Icon::ImportMaterials => {
                        self.line(&[(13.0, 3.3), (13.0, 7.3), (17.0, 7.3)]);
                        self.line(&[(18.5, 2.0), (13.0, 7.3)]);
                    }
                    _ => {}
                }
            }
            Icon::OwnList
            | Icon::DropOwnList
            | Icon::OwnLists
            | Icon::ExportLists
            | Icon::ImportLists => {
                self.solid(&[(1.5, 5.0), (11.5, 5.0), (11.5, 8.5), (1.5, 8.5)]);
                self.outline(&[(1.5, 5.0), (11.5, 5.0), (11.5, 17.5), (1.5, 17.5)]);
                self.line(&[(1.5, 13.0), (11.5, 13.0)]);
                self.line(&[(5.0, 5.0), (5.0, 17.5)]);
                match icon {
                    Icon::OwnList => {
                        self.line(&[(16.0, 2.0), (16.0, 8.0)]);
                        self.line(&[(13.0, 5.0), (19.0, 5.0)]);
                    }
                    Icon::DropOwnList => {
                        self.line(&[(13.5, 2.5), (18.5, 7.5)]);
                        self.line(&[(18.5, 2.5), (13.5, 7.5)]);
                    }
                    Icon::OwnLists => {
                        // A second one behind it.
                        self.line(&[(5.0, 2.0), (15.0, 2.0), (15.0, 14.5)]);
                    }
                    Icon::ExportLists => {
                        self.line(&[(14.5, 2.0), (18.5, 2.0), (18.5, 6.0)]);
                        self.line(&[(18.5, 2.0), (13.5, 7.0)]);
                    }
                    _ => {
                        self.line(&[(13.5, 3.0), (13.5, 7.0), (17.5, 7.0)]);
                        self.line(&[(18.5, 2.0), (13.5, 7.0)]);
                    }
                }
            }
            Icon::ExportPresets | Icon::ImportPresets => {
                self.tint(&[(1.5, 2.0), (10.5, 2.0), (10.5, 14.0), (1.5, 14.0)]);
                self.outline(&[
                    (1.5, 2.0),
                    (10.5, 2.0),
                    (10.5, 18.5),
                    (6.0, 14.0),
                    (1.5, 18.5),
                ]);
                if icon == Icon::ExportPresets {
                    self.line(&[(14.5, 5.0), (18.5, 5.0), (18.5, 9.0)]);
                    self.line(&[(18.5, 5.0), (13.0, 10.5)]);
                } else {
                    self.line(&[(13.0, 6.5), (13.0, 10.5), (17.0, 10.5)]);
                    self.line(&[(18.5, 5.0), (13.0, 10.5)]);
                }
            }
            Icon::ExportNames | Icon::ImportNames => {
                self.solid(&[(1.5, 2.5), (12.0, 2.5), (12.0, 7.5), (1.5, 7.5)]);
                for y in [10.5, 13.5, 16.5] {
                    self.line(&[(1.5, y), (9.5, y)]);
                }
                self.line(&[(18.5, 9.0), (13.0, 14.5)]);
                if icon == Icon::ExportNames {
                    self.line(&[(14.5, 9.0), (18.5, 9.0), (18.5, 13.0)]);
                } else {
                    self.line(&[(13.0, 10.5), (13.0, 14.5), (17.0, 14.5)]);
                }
            }
            Icon::Names | Icon::DropName => {
                self.solid(&[(1.5, 2.5), (18.5, 2.5), (18.5, 8.5), (1.5, 8.5)]);
                self.line(&[(4.5, 5.5), (10.5, 5.5)]);
                if icon == Icon::Names {
                    self.line(&[(3.0, 12.0), (17.0, 12.0)]);
                    self.line(&[(3.0, 15.0), (13.0, 15.0)]);
                } else {
                    self.line(&[(3.0, 12.0), (9.0, 12.0)]);
                    self.line(&[(3.0, 15.0), (9.0, 15.0)]);
                    self.line(&[(12.5, 12.5), (18.0, 18.0)]);
                    self.line(&[(18.0, 12.5), (12.5, 18.0)]);
                }
                self.line(&[(3.0, 18.0), (9.0, 18.0)]);
            }
            Icon::Plan => {
                // The thin lines of a plan, and a timber on it.
                self.outline(&[(1.5, 4.0), (18.5, 4.0), (18.5, 16.0), (1.5, 16.0)]);
                self.line(&[(7.0, 4.0), (7.0, 16.0)]);
                self.line(&[(1.5, 10.0), (7.0, 10.0)]);
                self.solid(&[(9.5, 7.5), (17.0, 7.5), (17.0, 12.5), (9.5, 12.5)]);
            }
            Icon::SnapEnd => {
                self.line(&[(2.0, 18.0), (11.0, 9.0)]);
                self.outline(&[(9.0, 2.5), (17.5, 2.5), (17.5, 11.0), (9.0, 11.0)]);
            }
            Icon::SnapMiddle => {
                self.line(&[(1.5, 15.0), (18.5, 15.0)]);
                self.solid(&[(10.0, 4.5), (15.5, 15.0), (4.5, 15.0)]);
            }
            Icon::SnapCrossing => {
                self.line(&[(3.0, 3.0), (17.0, 17.0)]);
                self.line(&[(3.0, 17.0), (17.0, 3.0)]);
            }
            Icon::SnapSquare => {
                self.line(&[(2.5, 16.5), (17.5, 16.5)]);
                self.line(&[(10.0, 16.5), (10.0, 2.5)]);
                self.line(&[(10.0, 12.0), (14.5, 12.0), (14.5, 16.5)]);
            }
            Icon::SnapEdge => {
                self.line(&[(2.0, 17.0), (7.3, 12.2)]);
                self.circle((10.0, 9.8), 3.6);
                self.line(&[(12.7, 7.4), (18.0, 2.6)]);
            }
            Icon::SnapAxis => {
                self.line(&[(8.0, 12.0), (8.0, 1.5)]);
                self.line(&[(8.0, 12.0), (18.5, 15.0)]);
                self.line(&[(8.0, 12.0), (2.0, 18.0)]);
            }
            Icon::PartAxes => {
                // A bar with two short arrows at its start.
                self.outline(&[(6.0, 10.0), (18.5, 10.0), (18.5, 15.0), (6.0, 15.0)]);
                self.line(&[(6.0, 10.0), (6.0, 2.0)]);
                self.line(&[(4.2, 4.4), (6.0, 2.0), (7.8, 4.4)]);
                self.line(&[(6.0, 15.0), (1.5, 18.5)]);
            }
            Icon::Mouse => {
                self.outline(&[
                    (5.0, 8.0),
                    (5.8, 4.5),
                    (8.0, 2.4),
                    (12.0, 2.4),
                    (14.2, 4.5),
                    (15.0, 8.0),
                    (15.0, 13.0),
                    (13.6, 16.3),
                    (11.2, 17.8),
                    (8.8, 17.8),
                    (6.4, 16.3),
                    (5.0, 13.0),
                ]);
                self.tint(&[
                    (10.0, 2.4),
                    (12.0, 2.4),
                    (14.2, 4.5),
                    (15.0, 8.0),
                    (10.0, 8.0),
                ]);
                self.line(&[(5.0, 8.0), (15.0, 8.0)]);
                self.line(&[(10.0, 2.4), (10.0, 8.0)]);
            }
            Icon::PlanOutline => {
                self.outline(&[(1.5, 4.0), (18.5, 4.0), (18.5, 16.0), (1.5, 16.0)]);
                self.line(&[(7.0, 4.0), (7.0, 16.0)]);
                self.solid(&[(9.5, 6.5), (16.0, 6.5), (16.0, 13.5), (9.5, 13.5)]);
                for corner in [(9.5, 6.5), (16.0, 6.5), (16.0, 13.5), (9.5, 13.5)] {
                    self.dot(corner, 1.3);
                }
            }
            Icon::MovePlan | Icon::EditPlan | Icon::DropPlan => {
                // The plan with its lower right corner free for what happens to it.
                self.line(&[
                    (9.0, 14.0),
                    (1.5, 14.0),
                    (1.5, 2.5),
                    (18.5, 2.5),
                    (18.5, 8.5),
                ]);
                self.line(&[(7.0, 2.5), (7.0, 14.0)]);
                self.line(&[(1.5, 8.0), (7.0, 8.0)]);
                match icon {
                    Icon::MovePlan => {
                        self.line(&[(10.5, 13.5), (18.5, 13.5)]);
                        self.line(&[(15.5, 10.5), (18.5, 13.5), (15.5, 16.5)]);
                    }
                    Icon::EditPlan => {
                        self.line(&[(11.0, 12.0), (18.5, 12.0)]);
                        self.dot((13.5, 12.0), 1.5);
                        self.line(&[(11.0, 16.5), (18.5, 16.5)]);
                        self.dot((16.5, 16.5), 1.5);
                    }
                    _ => {
                        self.line(&[(12.5, 11.5), (18.0, 17.0)]);
                        self.line(&[(18.0, 11.5), (12.5, 17.0)]);
                    }
                }
            }
            Icon::Oversize => {
                self.solid(&[(5.0, 7.5), (15.0, 7.5), (15.0, 12.5), (5.0, 12.5)]);
                self.dashes(&[
                    (1.5, 3.5),
                    (18.5, 3.5),
                    (18.5, 16.5),
                    (1.5, 16.5),
                    (1.5, 3.5),
                ]);
            }
            Icon::ShowSheathing => {
                self.solid(&[(8.0, 1.5), (18.5, 1.5), (18.5, 18.5), (8.0, 18.5)]);
                for y in [4.0, 8.0, 12.0, 16.0] {
                    self.dot((16.0, y), 0.8);
                    self.dot((10.5, y), 0.8);
                }
                self.outline(&[(1.0, 10.0), (5.0, 7.0), (9.0, 10.0), (5.0, 13.0)]);
                self.dot((5.0, 10.0), 1.2);
            }
            Icon::BuildingState => {
                self.solid(&[(1.5, 6.0), (6.0, 6.0), (6.0, 17.0), (1.5, 17.0)]);
                self.line(&[(8.0, 6.0), (12.0, 17.0)]);
                self.line(&[(8.0, 17.0), (12.0, 6.0)]);
                self.outline(&[(14.0, 3.0), (18.5, 3.0), (18.5, 17.0), (14.0, 17.0)]);
                for y in [7.0, 11.0, 15.0] {
                    self.line(&[(14.0, y), (18.5, y - 3.0)]);
                }
            }
            Icon::PartLabels => {
                self.solid(&[(1.5, 13.0), (18.5, 13.0), (18.5, 18.0), (1.5, 18.0)]);
                self.outline(&[(4.0, 2.0), (16.0, 2.0), (16.0, 9.0), (4.0, 9.0)]);
                self.line(&[(6.5, 4.5), (13.5, 4.5)]);
                self.line(&[(6.5, 6.7), (11.0, 6.7)]);
                self.line(&[(10.0, 9.0), (10.0, 13.0)]);
            }
            Icon::Field | Icon::FieldValue => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.tint(&[(11.0, 3.0), (18.5, 3.0), (18.5, 17.0), (11.0, 17.0)]);
                self.line(&[(1.5, 8.0), (18.5, 8.0)]);
                self.line(&[(11.0, 3.0), (11.0, 17.0)]);
                if icon == Icon::FieldValue {
                    self.line(&[(13.2, 12.5), (14.4, 14.2), (16.6, 10.8)]);
                }
            }
            Icon::DropField => {
                self.line(&[
                    (9.0, 17.0),
                    (1.5, 17.0),
                    (1.5, 3.0),
                    (18.5, 3.0),
                    (18.5, 9.5),
                ]);
                self.line(&[(1.5, 8.0), (18.5, 8.0)]);
                self.line(&[(10.0, 3.0), (10.0, 10.0)]);
                self.line(&[(12.5, 12.5), (18.0, 18.0)]);
                self.line(&[(18.0, 12.5), (12.5, 18.0)]);
            }
            Icon::Eye | Icon::EyeOff => {
                let lid = [
                    (1.0, 10.0),
                    (4.0, 6.6),
                    (7.0, 4.9),
                    (10.0, 4.4),
                    (13.0, 4.9),
                    (16.0, 6.6),
                    (19.0, 10.0),
                    (16.0, 13.4),
                    (13.0, 15.1),
                    (10.0, 15.6),
                    (7.0, 15.1),
                    (4.0, 13.4),
                ];
                self.outline(&lid);
                self.dot((10.0, 10.0), 2.7);
                if icon == Icon::EyeOff {
                    self.line(&[(3.0, 17.5), (17.0, 2.5)]);
                }
            }
            Icon::Isolate => {
                self.solid(&[(7.2, 2.5), (12.8, 2.5), (12.8, 17.5), (7.2, 17.5)]);
                self.dashes(&[(4.8, 4.5), (1.5, 4.5), (1.5, 15.5), (4.8, 15.5)]);
                self.dashes(&[(15.2, 4.5), (18.5, 4.5), (18.5, 15.5), (15.2, 15.5)]);
            }
            Icon::ShownBefore | Icon::ShownAfter => {
                self.outline(&[
                    (2.5, 5.8),
                    (6.0, 2.8),
                    (10.0, 1.7),
                    (14.0, 2.8),
                    (17.5, 5.8),
                    (14.0, 8.8),
                    (10.0, 9.9),
                    (6.0, 8.8),
                ]);
                self.dot((10.0, 5.8), 1.9);
                self.line(&[(3.0, 15.5), (17.0, 15.5)]);
                if icon == Icon::ShownBefore {
                    self.line(&[(5.8, 12.7), (3.0, 15.5), (5.8, 18.3)]);
                } else {
                    self.line(&[(14.2, 12.7), (17.0, 15.5), (14.2, 18.3)]);
                }
            }
            Icon::ByAttribute => {
                for y in [4.0, 10.0, 16.0] {
                    self.line(&[(9.0, y), (18.0, y)]);
                    self.line(&[(1.5, y), (3.4, y + 1.9), (6.5, y - 2.0)]);
                }
            }
            Icon::SelectLike => {
                for (x, y) in [(1.8, 1.8), (11.2, 1.8), (11.2, 11.2)] {
                    let (right, low) = (x + 7.0, y + 7.0);
                    self.solid(&[(x, y), (right, y), (right, low), (x, low)]);
                }
                self.circle((5.3, 14.7), 3.6);
            }
            Icon::Inherit => {
                self.outline(&[(1.5, 1.5), (8.5, 1.5), (8.5, 8.5), (1.5, 8.5)]);
                self.circle((5.0, 5.0), 1.4);
                self.solid(&[(11.5, 11.5), (18.5, 11.5), (18.5, 18.5), (11.5, 18.5)]);
                self.line(&[(11.0, 5.0), (15.0, 5.0), (15.0, 9.3)]);
                self.line(&[(13.0, 7.3), (15.0, 9.3), (17.0, 7.3)]);
            }
            Icon::Transfer => {
                self.outline(&[(1.5, 12.0), (8.5, 12.0), (8.5, 18.0), (1.5, 18.0)]);
                self.solid(&[(3.0, 7.0), (6.0, 7.0), (6.0, 12.0), (3.0, 12.0)]);
                self.outline(&[(11.5, 12.0), (18.5, 12.0), (18.5, 18.0), (11.5, 18.0)]);
                self.outline(&[(13.0, 7.0), (16.0, 7.0), (16.0, 12.0), (13.0, 12.0)]);
                self.arc((9.5, 6.0), 4.5, -170.0, -10.0);
            }
            Icon::Divide => {
                self.line(&[(1.5, 2.5), (1.5, 17.5)]);
                self.line(&[(18.5, 2.5), (18.5, 17.5)]);
                for x in [4.5_f32, 8.9, 13.3] {
                    let right = x + 2.2;
                    self.solid(&[(x, 2.5), (right, 2.5), (right, 11.5), (x, 11.5)]);
                }
                self.line(&[(1.5, 15.0), (18.5, 15.0)]);
            }
            Icon::Mirror => {
                self.outline(&[(7.5, 3.5), (7.5, 16.5), (1.5, 16.5)]);
                self.solid(&[(12.5, 3.5), (18.5, 16.5), (12.5, 16.5)]);
                self.dashes(&[(10.0, 1.0), (10.0, 19.0)]);
            }
            Icon::Split => {
                self.outline(&[(1.5, 6.0), (10.0, 6.0), (7.0, 14.0), (1.5, 14.0)]);
                self.solid(&[(13.0, 6.0), (18.5, 6.0), (18.5, 14.0), (10.0, 14.0)]);
                self.dashes(&[(13.4, 1.0), (6.6, 19.0)]);
            }
            Icon::CutUp => {
                self.outline(&[(1.5, 6.5), (5.5, 6.5), (5.5, 13.5), (1.5, 13.5)]);
                self.solid(&[(8.0, 6.5), (12.0, 6.5), (12.0, 13.5), (8.0, 13.5)]);
                self.outline(&[(14.5, 6.5), (18.5, 6.5), (18.5, 13.5), (14.5, 13.5)]);
                self.dashes(&[(6.75, 2.0), (6.75, 18.0)]);
                self.dashes(&[(13.25, 2.0), (13.25, 18.0)]);
            }
            Icon::Merge => {
                self.outline(&[(1.5, 9.5), (18.5, 9.5), (18.5, 17.5), (1.5, 17.5)]);
                self.solid(&[(7.8, 9.5), (12.2, 9.5), (12.2, 17.5), (7.8, 17.5)]);
                self.line(&[(1.5, 4.5), (8.2, 4.5)]);
                self.line(&[(5.7, 2.0), (8.2, 4.5), (5.7, 7.0)]);
                self.line(&[(18.5, 4.5), (11.8, 4.5)]);
                self.line(&[(14.3, 2.0), (11.8, 4.5), (14.3, 7.0)]);
            }
            Icon::PlaneCut => {
                self.line(&[(10.0, 7.0), (1.5, 7.0), (1.5, 13.0), (10.0, 13.0)]);
                self.solid(&[(10.0, 5.0), (14.0, 1.5), (14.0, 15.0), (10.0, 18.5)]);
                self.dashes(&[(14.5, 7.0), (18.5, 7.0), (18.5, 13.0), (14.5, 13.0)]);
            }
            Icon::Notch => {
                self.outline(&[
                    (1.5, 8.0),
                    (5.8, 8.0),
                    (5.8, 13.5),
                    (14.2, 13.5),
                    (14.2, 8.0),
                    (18.5, 8.0),
                    (18.5, 18.0),
                    (1.5, 18.0),
                ]);
                self.solid(&[(7.8, 1.5), (12.2, 1.5), (12.2, 11.5), (7.8, 11.5)]);
            }
            Icon::Recess => {
                self.outline(&[
                    (1.5, 3.0),
                    (18.5, 3.0),
                    (18.5, 14.0),
                    (15.0, 14.0),
                    (11.5, 8.5),
                    (6.0, 14.0),
                    (1.5, 14.0),
                ]);
                self.dashes(&[(6.0, 14.0), (15.0, 14.0)]);
                self.dot((11.5, 8.5), 1.7);
            }
            Icon::Chamfer => {
                self.outline(&[
                    (3.0, 17.0),
                    (3.0, 3.0),
                    (10.5, 3.0),
                    (17.0, 9.5),
                    (17.0, 17.0),
                ]);
                self.dashes(&[(10.5, 3.0), (17.0, 3.0), (17.0, 9.5)]);
            }
            Icon::Head => {
                self.outline(&[
                    (17.0, 4.0),
                    (3.0, 4.0),
                    (3.0, 9.0),
                    (6.5, 10.0),
                    (8.0, 12.5),
                    (9.5, 15.0),
                    (13.0, 16.0),
                    (17.0, 16.0),
                ]);
                self.dashes(&[(3.0, 9.0), (3.0, 16.0), (13.0, 16.0)]);
            }
            Icon::EdgeProfile => {
                self.outline(&[
                    (3.0, 17.0),
                    (3.0, 3.0),
                    (8.0, 3.0),
                    (12.5, 4.2),
                    (15.8, 7.5),
                    (17.0, 12.0),
                    (17.0, 17.0),
                ]);
                self.dashes(&[(8.0, 3.0), (17.0, 3.0), (17.0, 12.0)]);
            }
            Icon::Outline => {
                let corners = [
                    (3.0, 16.5),
                    (3.0, 8.0),
                    (9.5, 3.0),
                    (17.0, 6.5),
                    (15.5, 16.5),
                ];
                self.solid(&corners);
                for corner in corners {
                    self.dot(corner, 1.7);
                }
            }
            Icon::RectangleByPoints => {
                self.solid(&[(2.5, 17.0), (12.5, 17.0), (17.5, 4.0), (7.5, 4.0)]);
                for corner in [(2.5, 17.0), (12.5, 17.0), (12.5, 4.0)] {
                    self.dot(corner, 1.7);
                }
            }
            Icon::FromTop => {
                self.outline(&[(1.5, 4.0), (18.5, 4.0), (18.5, 16.0), (1.5, 16.0)]);
                self.tint(&[(1.5, 4.0), (18.5, 4.0), (18.5, 10.0), (1.5, 10.0)]);
                self.line(&[(1.5, 10.0), (18.5, 10.0)]);
            }
            Icon::FromBottom => {
                self.outline(&[(1.5, 4.0), (18.5, 4.0), (18.5, 16.0), (1.5, 16.0)]);
                self.solid(&[(4.5, 7.0), (15.5, 7.0), (15.5, 13.0), (4.5, 13.0)]);
            }
            Icon::FromFront | Icon::FromBack => {
                self.outline(&[(4.0, 9.0), (16.0, 9.0), (16.0, 18.0), (4.0, 18.0)]);
                self.solid(&[(1.5, 9.0), (10.0, 2.0), (18.5, 9.0)]);
                if icon == Icon::FromFront {
                    self.line(&[(8.0, 18.0), (8.0, 12.5), (12.0, 12.5), (12.0, 18.0)]);
                }
            }
            Icon::FromLeft | Icon::FromRight => {
                self.outline(&[(4.0, 9.5), (18.0, 9.5), (18.0, 17.0), (4.0, 17.0)]);
                self.solid(&[(4.0, 3.0), (18.0, 3.0), (18.0, 9.5), (4.0, 9.5)]);
                self.line(&[(6.0, 13.2), (15.0, 13.2)]);
                if icon == Icon::FromLeft {
                    self.line(&[(12.2, 10.9), (15.0, 13.2), (12.2, 15.5)]);
                } else {
                    self.line(&[(8.8, 10.9), (6.0, 13.2), (8.8, 15.5)]);
                }
            }
            Icon::FromSpace => {
                self.outline(&[
                    (1.5, 10.0),
                    (5.0, 5.0),
                    (8.5, 10.0),
                    (8.5, 17.5),
                    (1.5, 17.5),
                ]);
                self.solid(&[(5.0, 5.0), (15.0, 3.0), (18.5, 8.0), (8.5, 10.0)]);
                self.line(&[(18.5, 8.0), (18.5, 15.0), (8.5, 17.5)]);
            }
            Icon::Fit => {
                self.solid(&[(6.0, 7.5), (14.0, 7.5), (14.0, 12.5), (6.0, 12.5)]);
                for (x, y, along, down) in [
                    (1.5, 2.5, 4.0, 4.0),
                    (18.5, 2.5, -4.0, 4.0),
                    (18.5, 17.5, -4.0, -4.0),
                    (1.5, 17.5, 4.0, -4.0),
                ] {
                    self.line(&[(x + along, y), (x, y), (x, y + down)]);
                }
            }
            Icon::Projection => {
                self.solid(&[(1.5, 2.5), (8.0, 5.5), (8.0, 14.5), (1.5, 17.5)]);
                self.dashes(&[(8.0, 5.5), (18.5, 10.0), (8.0, 14.5)]);
            }
            Icon::Display => {
                self.solid(&[(1.5, 5.0), (10.0, 5.0), (10.0, 15.0), (1.5, 15.0)]);
                self.outline(&[(10.0, 5.0), (18.5, 5.0), (18.5, 15.0), (10.0, 15.0)]);
                self.line(&[(10.0, 5.0), (18.5, 15.0)]);
                self.line(&[(18.5, 5.0), (10.0, 15.0)]);
            }
            Icon::Wireframe | Icon::HiddenLines | Icon::InColour | Icon::OfMaterial => {
                let front = [(1.5, 7.0), (12.5, 7.0), (12.5, 18.0), (1.5, 18.0)];
                let back = front.map(|(x, y)| (x + 6.0, y - 5.0));
                let [corner, _, _, foot] = front;
                let [far, right, below, hidden] = back;
                self.outline(&front);
                self.line(&[corner, far, right, below, front[2]]);
                self.line(&[front[1], right]);
                match icon {
                    Icon::Wireframe => {
                        self.line(&[far, hidden, below]);
                        self.line(&[hidden, foot]);
                    }
                    Icon::InColour => {
                        self.tint(&front);
                        self.tint(&front);
                        self.tint(&[corner, far, right, front[1]]);
                    }
                    Icon::OfMaterial => {
                        for y in [9.8, 12.5, 15.2] {
                            self.line(&[(3.5, y), (10.5, y)]);
                        }
                    }
                    _ => {}
                }
            }
            Icon::Search => {
                self.circle((8.5, 8.5), 6.0);
                self.line(&[(12.9, 12.9), (18.0, 18.0)]);
            }
            Icon::Sun => {
                self.circle((10.0, 10.0), 3.8);
                for step in 0_u8..8 {
                    let (sin, cos) = (f32::from(step) * 45.0).to_radians().sin_cos();
                    self.line(&[
                        (10.0 + cos * 6.2, 10.0 + sin * 6.2),
                        (10.0 + cos * 8.6, 10.0 + sin * 8.6),
                    ]);
                }
            }
            Icon::Manual => {
                // An open book.
                self.solid(&[(10.0, 5.0), (10.0, 17.0), (2.0, 15.0), (2.0, 3.0)]);
                self.solid(&[(10.0, 5.0), (18.0, 3.0), (18.0, 15.0), (10.0, 17.0)]);
                self.line(&[(4.5, 7.0), (7.7, 7.8)]);
                self.line(&[(4.5, 10.5), (7.7, 11.3)]);
                self.line(&[(12.3, 7.8), (15.5, 7.0)]);
                self.line(&[(12.3, 11.3), (15.5, 10.5)]);
            }
            Icon::Lessons => {
                // A list of steps, the first ones done.
                self.line(&[(2.0, 4.0), (3.8, 6.0), (7.0, 2.5)]);
                self.line(&[(2.0, 10.0), (3.8, 12.0), (7.0, 8.5)]);
                self.circle((4.4, 16.4), 1.8);
                for y in [4.5, 10.5, 16.4] {
                    self.line(&[(9.5, y), (18.0, y)]);
                }
            }
            Icon::Stand | Icon::StepOn | Icon::StepBack => {
                // Somebody on the floor, and which way the step goes.
                self.circle((10.0, 4.0), 2.3);
                self.line(&[(10.0, 6.3), (10.0, 12.0)]);
                self.line(&[(7.0, 17.0), (10.0, 12.0), (13.0, 17.0)]);
                self.line(&[(6.5, 9.0), (13.5, 9.0)]);
                match icon {
                    Icon::StepOn => self.line(&[(15.0, 6.0), (17.0, 3.5), (19.0, 6.0)]),
                    Icon::StepBack => self.line(&[(15.0, 14.0), (17.0, 16.5), (19.0, 14.0)]),
                    _ => self.line(&[(2.5, 18.5), (17.5, 18.5)]),
                }
            }
            Icon::LookLeft | Icon::LookRight => {
                // An eye, and the way it turns.
                let side = if icon == Icon::LookLeft { -1.0 } else { 1.0 };
                let at = |x: f32, y: f32| (10.0 + side * x, y);
                self.line(&[at(-8.0, 12.5), at(-3.5, 9.0), at(3.5, 9.0), at(8.0, 12.5)]);
                self.line(&[at(-8.0, 12.5), at(-3.5, 16.0), at(3.5, 16.0), at(8.0, 12.5)]);
                self.circle((10.0, 12.5), 2.0);
                self.line(&[at(-6.0, 4.0), at(6.0, 4.0)]);
                self.line(&[at(3.5, 1.5), at(6.5, 4.0), at(3.5, 6.5)]);
            }
            Icon::Viewpoint => {
                // The model, and the way round it to both sides.
                let corners = [
                    (10.0, 1.5),
                    (14.5, 4.0),
                    (14.5, 9.0),
                    (10.0, 11.5),
                    (5.5, 9.0),
                    (5.5, 4.0),
                ];
                self.solid(&corners);
                self.line(&[(5.5, 4.0), (10.0, 6.5), (14.5, 4.0)]);
                self.line(&[(10.0, 6.5), (10.0, 11.5)]);
                self.arc((10.0, 7.5), 10.0, 35.0, 145.0);
                self.line(&[(17.9, 17.2), (18.2, 13.2), (14.3, 13.5)]);
                self.line(&[(2.1, 17.2), (1.8, 13.2), (5.7, 13.5)]);
            }
            Icon::SidePanel => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.solid(&[(12.0, 3.0), (18.5, 3.0), (18.5, 17.0), (12.0, 17.0)]);
            }
            Icon::LowerPanel => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.solid(&[(1.5, 11.0), (18.5, 11.0), (18.5, 17.0), (1.5, 17.0)]);
            }
            Icon::Settings => {
                self.circle((10.0, 10.0), 2.6);
                self.circle((10.0, 10.0), 6.2);
                for step in 0_u8..8 {
                    let (sin, cos) = (f32::from(step) * 45.0 + 22.5).to_radians().sin_cos();
                    self.line(&[
                        (10.0 + cos * 6.2, 10.0 + sin * 6.2),
                        (10.0 + cos * 8.8, 10.0 + sin * 8.8),
                    ]);
                }
            }
            Icon::Arrange => {
                self.outline(&[(1.5, 3.0), (18.5, 3.0), (18.5, 17.0), (1.5, 17.0)]);
                self.solid(&[(1.5, 3.0), (7.0, 3.0), (7.0, 17.0), (1.5, 17.0)]);
                self.line(&[(7.0, 11.5), (18.5, 11.5)]);
            }
            Icon::Close => {
                self.line(&[(4.5, 4.5), (15.5, 15.5)]);
                self.line(&[(15.5, 4.5), (4.5, 15.5)]);
            }
            Icon::Check => self.line(&[(3.5, 10.5), (8.0, 15.0), (16.5, 5.0)]),
            Icon::Error => {
                self.solid(&[
                    (6.5, 1.5),
                    (13.5, 1.5),
                    (18.5, 6.5),
                    (18.5, 13.5),
                    (13.5, 18.5),
                    (6.5, 18.5),
                    (1.5, 13.5),
                    (1.5, 6.5),
                ]);
                self.line(&[(10.0, 5.5), (10.0, 11.0)]);
                self.dot((10.0, 14.2), 1.1);
            }
            Icon::Remark => {
                self.circle((10.0, 10.0), 8.3);
                self.line(&[(10.0, 9.0), (10.0, 14.5)]);
                self.dot((10.0, 5.9), 1.1);
            }
            Icon::Up => self.line(&[(5.0, 12.5), (10.0, 7.5), (15.0, 12.5)]),
            Icon::Down => self.line(&[(5.0, 7.5), (10.0, 12.5), (15.0, 7.5)]),
            Icon::Target => {
                self.circle((10.0, 10.0), 5.0);
                for ends in [
                    [(10.0, 1.0), (10.0, 7.5)],
                    [(10.0, 12.5), (10.0, 19.0)],
                    [(1.0, 10.0), (7.5, 10.0)],
                    [(12.5, 10.0), (19.0, 10.0)],
                ] {
                    self.line(&ends);
                }
            }
            Icon::CheckNumbers => {
                self.outline(&[(1.5, 2.0), (18.5, 2.0), (18.5, 11.0), (1.5, 11.0)]);
                self.line(&[(5.0, 5.4), (6.6, 4.3), (6.6, 8.8)]);
                self.line(&[(10.0, 6.5), (15.0, 6.5)]);
                self.line(&[(6.5, 15.0), (9.5, 18.0), (15.0, 12.8)]);
            }
            Icon::AssignNumber => {
                self.outline(&[(8.0, 1.5), (18.5, 1.5), (18.5, 9.5), (8.0, 9.5)]);
                self.line(&[(11.9, 4.6), (13.6, 3.5), (13.6, 7.6)]);
                self.solid(&[(1.5, 13.0), (18.5, 13.0), (18.5, 18.0), (1.5, 18.0)]);
                self.line(&[(8.0, 5.5), (4.5, 5.5), (4.5, 13.0)]);
            }
            Icon::Clash => {
                self.outline(&[(1.5, 1.5), (12.5, 1.5), (12.5, 12.5), (1.5, 12.5)]);
                self.outline(&[(7.5, 7.5), (18.5, 7.5), (18.5, 18.5), (7.5, 18.5)]);
                self.solid(&[(7.5, 7.5), (12.5, 7.5), (12.5, 12.5), (7.5, 12.5)]);
            }
            Icon::NewAssembly
            | Icon::NewAssemblies
            | Icon::AddToAssembly
            | Icon::TakeFromAssembly
            | Icon::Dissolve
            | Icon::EditAssembly
            | Icon::AlikeAssemblies
            | Icon::SelectAssembly
            | Icon::NumberAssemblies
            | Icon::ListAssemblies => self.assembly(icon),
            Icon::Together | Icon::Apart | Icon::KeepTogether => {
                let (y, below) = if icon == Icon::KeepTogether {
                    (2.0, 8.5)
                } else {
                    (6.5, 13.5)
                };
                self.outline(&[(1.5, y), (7.0, y), (7.0, below), (1.5, below)]);
                self.outline(&[(13.0, y), (18.5, y), (18.5, below), (13.0, below)]);
                let middle = f32::midpoint(y, below);
                if icon == Icon::Apart {
                    self.dashes(&[(10.0, 2.5), (10.0, 17.5)]);
                } else {
                    let (top, low) = (middle - 1.2, middle + 1.2);
                    self.solid(&[(4.3, top), (15.7, top), (15.7, low), (4.3, low)]);
                }
                if icon == Icon::KeepTogether {
                    // A switch.
                    self.arc((6.5, 15.0), 3.0, 90.0, 270.0);
                    self.arc((13.5, 15.0), 3.0, -90.0, 90.0);
                    self.line(&[(6.5, 12.0), (13.5, 12.0)]);
                    self.line(&[(6.5, 18.0), (13.5, 18.0)]);
                    self.dot((13.5, 15.0), 1.7);
                }
            }
            Icon::KeepView | Icon::RecallView | Icon::RenameView | Icon::DropView => {
                self.outline(&[(1.5, 1.5), (18.5, 1.5), (18.5, 12.0), (1.5, 12.0)]);
                self.solid(&[(5.0, 9.3), (10.0, 4.3), (15.0, 9.3)]);
                match icon {
                    Icon::KeepView => {
                        self.line(&[(7.5, 16.5), (12.5, 16.5)]);
                        self.line(&[(10.0, 14.0), (10.0, 19.0)]);
                    }
                    Icon::RecallView => {
                        self.line(&[(14.0, 16.5), (6.0, 16.5)]);
                        self.line(&[(8.4, 14.1), (6.0, 16.5), (8.4, 18.9)]);
                    }
                    // Where one writes: the stroke behind a word.
                    Icon::RenameView => {
                        self.line(&[(4.0, 16.5), (10.5, 16.5)]);
                        self.line(&[(12.2, 14.0), (15.8, 14.0)]);
                        self.line(&[(14.0, 14.0), (14.0, 19.0)]);
                        self.line(&[(12.2, 19.0), (15.8, 19.0)]);
                    }
                    _ => {
                        self.line(&[(8.0, 14.5), (12.0, 18.5)]);
                        self.line(&[(12.0, 14.5), (8.0, 18.5)]);
                    }
                }
            }
            Icon::KeepViews => {
                self.outline(&[(1.5, 5.0), (14.5, 5.0), (14.5, 13.0), (1.5, 13.0)]);
                self.line(&[
                    (4.5, 5.0),
                    (4.5, 1.8),
                    (18.5, 1.8),
                    (18.5, 10.0),
                    (14.5, 10.0),
                ]);
                self.solid(&[(4.5, 11.0), (8.0, 7.5), (11.5, 11.0)]);
                self.line(&[(7.5, 17.0), (12.5, 17.0)]);
                self.line(&[(10.0, 14.6), (10.0, 19.4)]);
            }
            Icon::AidLine => {
                self.dashes(&[(2.5, 16.5), (17.5, 3.5)]);
                self.dot((2.5, 16.5), 1.8);
                self.dot((17.5, 3.5), 1.8);
            }
            Icon::AidPoint => {
                self.dashes(&[(10.0, 1.5), (10.0, 18.5)]);
                self.dashes(&[(1.5, 10.0), (18.5, 10.0)]);
                self.dot((10.0, 10.0), 2.4);
            }
            Icon::AidRectangle => {
                let corners = [(2.5, 5.0), (17.5, 5.0), (17.5, 15.0), (2.5, 15.0)];
                self.dashes(&[
                    (2.5, 5.0),
                    (17.5, 5.0),
                    (17.5, 15.0),
                    (2.5, 15.0),
                    (2.5, 5.0),
                ]);
                for corner in corners {
                    self.dot(corner, 1.6);
                }
            }
            Icon::AidDimension => {
                self.line(&[(3.0, 3.0), (3.0, 17.0)]);
                self.line(&[(17.0, 3.0), (17.0, 17.0)]);
                self.line(&[(3.0, 7.0), (17.0, 7.0)]);
                self.solid(&[(3.0, 7.0), (7.0, 5.2), (7.0, 8.8)]);
                self.solid(&[(17.0, 7.0), (13.0, 5.2), (13.0, 8.8)]);
            }
            Icon::AidGrid => {
                for x in [9.0_f32, 15.5] {
                    self.circle((x, 3.2), 2.0);
                    self.dashes(&[(x, 5.4), (x, 18.5)]);
                }
                for y in [9.0_f32, 15.0] {
                    self.circle((3.2, y), 2.0);
                    self.dashes(&[(5.4, y), (18.5, y)]);
                }
            }
            Icon::AidTimber => {
                let beam = [(4.0, 11.2), (13.2, 4.6), (16.0, 8.8), (6.8, 15.4)];
                self.solid(&beam);
                self.dashes(&[(1.5, 16.0), (18.5, 4.0)]);
            }
            Icon::DropAid | Icon::DropAids => {
                self.dashes(&[(1.5, 12.5), (15.0, 1.5)]);
                if icon == Icon::DropAids {
                    self.dashes(&[(1.5, 5.0), (12.0, 16.0)]);
                }
                self.line(&[(13.0, 13.0), (18.5, 18.5)]);
                self.line(&[(18.5, 13.0), (13.0, 18.5)]);
            }
            Icon::Section | Icon::SectionOff => {
                self.outline(&[(10.0, 2.5), (10.0, 17.5), (2.0, 17.5), (2.0, 9.0)]);
                if icon == Icon::Section {
                    self.tint(&[(10.0, 2.5), (10.0, 17.5), (2.0, 17.5), (2.0, 9.0)]);
                    self.dashes(&[(10.0, 2.5), (18.0, 9.0), (18.0, 17.5), (10.0, 17.5)]);
                    self.line(&[(10.0, 1.0), (10.0, 19.0)]);
                } else {
                    self.line(&[(10.0, 2.5), (18.0, 9.0), (18.0, 17.5), (10.0, 17.5)]);
                }
            }
            Icon::SectionBox => {
                self.dashes(&[
                    (1.5, 6.0),
                    (13.0, 6.0),
                    (13.0, 18.5),
                    (1.5, 18.5),
                    (1.5, 6.0),
                ]);
                self.dashes(&[(1.5, 6.0), (7.0, 1.5), (18.5, 1.5), (13.0, 6.0)]);
                self.dashes(&[(18.5, 1.5), (18.5, 14.0), (13.0, 18.5)]);
                self.solid(&[(4.5, 9.5), (10.0, 9.5), (10.0, 15.0), (4.5, 15.0)]);
            }
            Icon::SectionInwards | Icon::SectionOutwards => {
                self.dashes(&[(8.5, 4.0), (1.5, 4.0), (1.5, 10.5), (8.5, 10.5)]);
                self.line(&[(11.5, 4.0), (18.5, 4.0), (18.5, 10.5), (11.5, 10.5)]);
                self.solid(&[(8.5, 1.5), (11.5, 1.5), (11.5, 13.0), (8.5, 13.0)]);
                self.line(&[(3.5, 16.5), (16.5, 16.5)]);
                if icon == Icon::SectionInwards {
                    self.line(&[(14.0, 14.0), (16.5, 16.5), (14.0, 19.0)]);
                } else {
                    self.line(&[(6.0, 14.0), (3.5, 16.5), (6.0, 19.0)]);
                }
            }
            Icon::SectionTurned => {
                self.solid(&[(8.5, 1.5), (11.5, 1.5), (11.5, 18.5), (8.5, 18.5)]);
                self.line(&[(8.5, 6.0), (2.0, 6.0)]);
                self.line(&[(4.4, 3.6), (2.0, 6.0), (4.4, 8.4)]);
                self.line(&[(11.5, 14.0), (18.0, 14.0)]);
                self.line(&[(15.6, 11.6), (18.0, 14.0), (15.6, 16.4)]);
            }
            Icon::SectionAtAxis => {
                self.circle((10.0, 3.6), 2.6);
                self.line(&[(10.0, 6.2), (10.0, 19.0)]);
                self.solid(&[(10.0, 9.0), (18.0, 9.0), (18.0, 17.0), (10.0, 17.0)]);
                self.dashes(&[(10.0, 9.0), (2.0, 9.0), (2.0, 17.0), (10.0, 17.0)]);
            }
            Icon::SectionSlab => {
                self.solid(&[(7.0, 4.0), (13.0, 4.0), (13.0, 16.0), (7.0, 16.0)]);
                self.line(&[(7.0, 1.0), (7.0, 19.0)]);
                self.line(&[(13.0, 1.0), (13.0, 19.0)]);
                self.dashes(&[(7.0, 4.0), (1.5, 4.0), (1.5, 16.0), (7.0, 16.0)]);
                self.dashes(&[(13.0, 4.0), (18.5, 4.0), (18.5, 16.0), (13.0, 16.0)]);
            }
            Icon::LookAtFace => {
                self.solid(&[(1.5, 4.0), (7.5, 1.5), (7.5, 16.0), (1.5, 18.5)]);
                self.line(&[(19.0, 10.0), (10.5, 10.0)]);
                self.line(&[(13.3, 7.2), (10.5, 10.0), (13.3, 12.8)]);
            }
            Icon::LookBefore | Icon::LookAfter => {
                let side = |x: f32| {
                    if icon == Icon::LookBefore {
                        x
                    } else {
                        20.0 - x
                    }
                };
                self.outline(&[
                    (side(6.5), 5.5),
                    (side(18.5), 5.5),
                    (side(18.5), 16.5),
                    (side(6.5), 16.5),
                ]);
                self.line(&[(side(14.5), 11.0), (side(1.5), 11.0)]);
                self.line(&[(side(5.5), 7.5), (side(1.5), 11.0), (side(5.5), 14.5)]);
            }
            Icon::LookCloser => {
                self.solid(&[(7.0, 8.0), (13.0, 8.0), (13.0, 12.0), (7.0, 12.0)]);
                for (x, y, along, down) in [
                    (5.0, 6.0, -3.5, -3.5),
                    (15.0, 6.0, 3.5, -3.5),
                    (15.0, 14.0, 3.5, 3.5),
                    (5.0, 14.0, -3.5, 3.5),
                ] {
                    self.line(&[(x + along, y + down), (x, y)]);
                    self.line(&[(x + along * 0.75, y), (x, y), (x, y + down * 0.75)]);
                }
            }
            Icon::ZoomBox => {
                self.dashes(&[(1.5, 1.5), (12.5, 1.5), (12.5, 9.5), (1.5, 9.5), (1.5, 1.5)]);
                self.circle((12.0, 12.0), 4.2);
                self.line(&[(15.2, 15.2), (18.7, 18.7)]);
            }
            Icon::OnPaper => {
                self.outline(&[(1.5, 2.5), (18.5, 2.5), (18.5, 17.5), (1.5, 17.5)]);
                self.line(&[(5.0, 9.5), (10.0, 5.5), (15.0, 9.5)]);
                self.line(&[(6.5, 8.5), (6.5, 14.0), (13.5, 14.0), (13.5, 8.5)]);
                self.dashes(&[(6.5, 11.3), (13.5, 11.3)]);
            }
            Icon::Look => {
                self.outline(&[
                    (2.0, 7.5),
                    (7.0, 2.5),
                    (12.0, 7.5),
                    (12.0, 14.0),
                    (2.0, 14.0),
                ]);
                self.tint(&[(7.0, 2.5), (12.0, 7.5), (12.0, 14.0), (7.0, 14.0)]);
                self.tint(&[(2.0, 14.0), (12.0, 14.0), (18.5, 18.0), (8.5, 18.0)]);
                self.tint(&[(2.0, 14.0), (12.0, 14.0), (18.5, 18.0), (8.5, 18.0)]);
            }
            Icon::SmallParts => {
                self.outline(&[
                    (2.5, 5.0),
                    (6.0, 2.2),
                    (10.0, 1.2),
                    (14.0, 2.2),
                    (17.5, 5.0),
                    (14.0, 7.8),
                    (10.0, 8.8),
                    (6.0, 7.8),
                ]);
                self.dot((10.0, 5.0), 1.8);
                self.solid(&[(2.0, 11.5), (5.0, 11.5), (5.0, 18.5), (2.0, 18.5)]);
                self.solid(&[(5.0, 13.6), (18.0, 13.6), (18.0, 16.4), (5.0, 16.4)]);
            }
            Icon::Globe => {
                self.circle((10.0, 10.0), 8.3);
                self.line(&[(1.7, 10.0), (18.3, 10.0)]);
                self.arc((16.0, 10.0), 10.2, 126.0, 234.0);
                self.arc((4.0, 10.0), 10.2, -54.0, 54.0);
            }
            Icon::Messages => {
                self.outline(&[
                    (1.5, 2.5),
                    (18.5, 2.5),
                    (18.5, 14.0),
                    (9.0, 14.0),
                    (5.0, 18.0),
                    (5.0, 14.0),
                    (1.5, 14.0),
                ]);
                self.line(&[(5.0, 6.5), (15.0, 6.5)]);
                self.line(&[(5.0, 10.0), (12.0, 10.0)]);
            }
            Icon::Structure => {
                self.solid(&[(1.5, 1.5), (8.5, 1.5), (8.5, 6.0), (1.5, 6.0)]);
                self.line(&[(5.0, 6.0), (5.0, 16.0), (10.5, 16.0)]);
                self.line(&[(5.0, 10.0), (10.5, 10.0)]);
                self.outline(&[(10.5, 8.0), (18.5, 8.0), (18.5, 12.0), (10.5, 12.0)]);
                self.outline(&[(10.5, 14.0), (18.5, 14.0), (18.5, 18.0), (10.5, 18.0)]);
            }
            Icon::House => {
                self.outline(&[(3.5, 9.0), (16.5, 9.0), (16.5, 18.0), (3.5, 18.0)]);
                self.solid(&[(1.0, 9.0), (10.0, 2.0), (19.0, 9.0)]);
                self.line(&[(8.0, 9.0), (8.0, 18.0)]);
                self.line(&[(12.0, 9.0), (12.0, 18.0)]);
            }
            Icon::Evaluate => {
                self.outline(&[(3.0, 1.5), (17.0, 1.5), (17.0, 18.5), (3.0, 18.5)]);
                for y in [6.0_f32, 13.5] {
                    self.line(&[(5.5, y), (7.0, y + 1.5), (9.5, y - 1.5)]);
                    self.line(&[(11.5, y), (14.5, y)]);
                }
            }
            Icon::Exchange => {
                self.line(&[(2.0, 6.5), (17.5, 6.5)]);
                self.line(&[(14.0, 3.0), (17.5, 6.5), (14.0, 10.0)]);
                self.line(&[(18.0, 13.5), (2.5, 13.5)]);
                self.line(&[(6.0, 10.0), (2.5, 13.5), (6.0, 17.0)]);
            }
            Icon::Letter(letter) => {
                self.outline(&[(2.0, 2.0), (18.0, 2.0), (18.0, 18.0), (2.0, 18.0)]);
                self.painter.text(
                    self.at((10.0, 10.0)),
                    egui::Align2::CENTER_CENTER,
                    letter.to_uppercase(),
                    theme::strong(12.0 * self.scale),
                    color,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use frato_session::SPECS;

    use super::*;

    #[test]
    fn every_command_has_an_icon_that_no_other_one_has() {
        let mut taken: HashMap<String, &str> = HashMap::new();
        for spec in SPECS.iter() {
            let icon = Icon::of(spec.id, spec.word.en);
            assert!(!matches!(icon, Icon::Letter(_)), "{} has no icon", spec.id);
            let other = taken.insert(format!("{icon:?}"), spec.id);
            assert_eq!(other, None, "the icon of {}", spec.id);
        }
    }
}
