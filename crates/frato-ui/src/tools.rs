use std::ops::Range;

use egui::{
    Align2, Color32, CursorIcon, FontId, Popup, Rect, Role, ScrollArea, Sense, Ui, Vec2,
    WidgetInfo, pos2, scroll_area::ScrollBarVisibility, vec2,
};
use frato_command::{CommandSpec, Language};

use crate::{
    icons::{self, Icon},
    layout::{Buttons, ToolGroup, WorkArea},
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space},
    widgets::{self, CORNER},
    window,
};

/// Around the icon and the word of a tool in a column.
const AROUND: f32 = 13.0;
const HEADING: f32 = 17.0;
/// The least part of the tools that has to be in sight for them to have words.
const MOST_IN_SIGHT: f32 = 0.8;
/// A lower column shows its first pictures instead of a few words.
const LEAST_NAMED: f32 = HEADING + 4.0 * size::TOOL_NARROW;
/// The sign that something opens.
const CHEVRON: f32 = 7.0;
const BELOW_GROUP: f32 = space::S;
/// The row with the working areas.
const TABS: f32 = 28.0;

/// Commands as buttons. Beside each icon stands the word that starts the same command in the
/// command bar, so that the buttons teach the faster way. Without room for all words, the commands of every
/// day keep theirs and the others stand behind "more"; without room for those either, icons remain.
#[derive(Clone, Copy)]
pub(crate) struct Tools<'a> {
    pub snapshot: &'a Snapshot,
    pub groups: &'a [ToolGroup],
    /// Of tools for several areas, those for this one are shown.
    pub area: WorkArea,
    /// The command that is asking for its values.
    pub running: Option<&'static str>,
    /// The commands whose switch is on.
    pub switched: &'a [&'static str],
    pub buttons: Buttons,
    pub theme: &'a Theme,
    pub language: Language,
}

/// A group with its commands.
type Group = (ToolGroup, Vec<CommandSpec>);

/// What the buttons show in one try to find room for them, and what stands behind "more".
struct Shelf {
    groups: Vec<Group>,
    more: Vec<Vec<CommandSpec>>,
    look: Look,
    /// Among pictures, whether what is handed out keeps its words: two lists and the sheets look alike.
    has_named: bool,
    /// A short column with full rows for the plane and the two measures.
    compact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Both,
    Words,
    Pictures,
}

impl Shelf {
    fn new(groups: &[Group], (look, is_short, has_named): (Look, bool, bool)) -> Self {
        let mut shelf = Self {
            groups: Vec::new(),
            more: Vec::new(),
            look,
            has_named,
            compact: is_short && look == Look::Pictures,
        };
        for (group, tools) in groups {
            // A single picture is narrower than the name of its group and "more".
            let hides = is_short || (group.is_always_short() && look != Look::Pictures);
            let (more, shown): (Vec<_>, Vec<_>) = tools
                .iter()
                .partition(|spec| hides && group.is_rare(spec.id));
            // Without a command of every day, or for a single other one, "more" would only be a detour.
            let (more, shown) = if shown.is_empty() || more.len() < 2 {
                (Vec::new(), tools.clone())
            } else {
                (more, shown)
            };
            shelf.groups.push((*group, shown));
            shelf.more.push(more);
        }
        shelf
    }

    /// The best one first; the last one is taken when none has room.
    fn all(groups: &[Group], buttons: Buttons) -> Vec<Self> {
        let tries: &[(Look, bool, bool)] = match buttons {
            Buttons::Both => &[
                (Look::Both, false, false),
                (Look::Both, true, false),
                (Look::Pictures, false, true),
                (Look::Pictures, false, false),
            ],
            Buttons::Words => &[(Look::Words, false, false), (Look::Words, true, false)],
            Buttons::Pictures => &[(Look::Pictures, false, false)],
        };
        tries.iter().map(|own| Self::new(groups, *own)).collect()
    }

    fn look_of(&self, group: ToolGroup) -> Look {
        if (self.has_named && group == ToolGroup::Output)
            || (self.compact && group == ToolGroup::Plane)
        {
            Look::Both
        } else {
            self.look
        }
    }
}

/// A command in a menu, with its picture and its word.
pub(crate) fn entry(
    ui: &mut Ui,
    spec: &CommandSpec,
    snapshot: &Snapshot,
    theme: &Theme,
    language: Language,
) -> bool {
    let blocked = snapshot.blocked(spec);
    let width = 300.0_f32.min(ui.ctx().content_rect().width() - 40.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, size::BUTTON), Sense::click());
    let painter = ui.painter();
    if response.hovered() && blocked.is_none() {
        painter.rect_filled(rect, CORNER, theme.raised);
    }
    if response.has_focus() || snapshot.pointed == Some(spec.id) {
        widgets::focus_frame(painter, rect, theme);
    }
    let ink = if blocked.is_some() {
        theme.ink_quiet.gamma_multiply(0.75)
    } else {
        theme.ink
    };
    let word = spec.word.get(language);
    let centre = pos2(rect.left() + space::S + size::ICON / 2.0, rect.center().y);
    let square = Rect::from_center_size(centre, Vec2::splat(size::ICON));
    icons::paint(painter, square, Icon::of(spec.id, word), ink);
    let words = rect
        .with_min_x(square.right() + space::M)
        .with_max_x(rect.right() - space::M);
    let (font, quiet) = (theme::small(), theme.ink_quiet);
    let shown = widgets::text_in(painter, words, Align2::RIGHT_CENTER, word, font, quiet);
    let label = spec.label.get(language);
    let words = words.with_max_x((shown.left() - space::M).max(words.left()));
    let (align, font) = (Align2::LEFT_CENTER, theme::body());
    widgets::text_in(painter, words, align, label, font, ink);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, blocked.is_none(), label));
    let clicked = response.clicked();
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            widgets::command_tip(ui, spec, label, snapshot, blocked, theme, language);
        });
    clicked
}

impl Tools<'_> {
    /// Returns the command that was clicked, and how high a column would like to be, the best height first.
    pub fn show(self, ui: &mut Ui, column: bool) -> (Option<CommandSpec>, Vec<f32>) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let groups: Vec<Group> = self
            .groups
            .iter()
            .map(|group| {
                let specs = self.snapshot.specs.iter();
                let own = specs.filter(|spec| {
                    let places = [ToolGroup::of(spec), ToolGroup::also(spec)];
                    places.contains(&Some(*group))
                });
                let mut own: Vec<CommandSpec> = own.map(|spec| group.named(spec)).collect();
                group.arrange(&mut own);
                // Angles stand beside distances, though one of them is a command of the caller.
                let place = |id: &str| own.iter().position(|spec| spec.id == id);
                if let Some((at, distance)) = place("measure.angle").zip(place(window::MEASURE)) {
                    let angle = own.remove(at);
                    let is_before = at < distance;
                    own.insert(distance + usize::from(!is_before), angle);
                }
                (*group, own)
            })
            .filter(|(_, tools)| !tools.is_empty())
            .collect();
        let has_tools = |area: &WorkArea| {
            let mut areas = groups.iter().filter_map(|(group, _)| group.area());
            areas.any(|other| other == *area)
        };
        let tabs: Vec<WorkArea> = WorkArea::ALL.into_iter().filter(has_tools).collect();
        let here = if tabs.contains(&self.area) {
            Some(self.area)
        } else {
            tabs.first().copied()
        };
        let tabs = here.map(|here| (tabs, here));
        let tabs = tabs.filter(|(tabs, _)| tabs.len() > 1);
        let mut groups = groups;
        if let Some((_, here)) = &tabs {
            groups.retain(|(group, _)| group.area().is_none_or(|area| area == *here));
        }
        let tabs = tabs.as_ref().map(|(tabs, here)| (tabs.as_slice(), *here));
        if column {
            let chosen = tabs.and_then(|(tabs, here)| self.tabs(ui, tabs, here));
            let above = if tabs.is_some() { TABS } else { 0.0 };
            let (tool, heights) = self.column(ui, &groups);
            let heights = heights.into_iter().map(|height| above + height);
            (chosen.or(tool), heights.collect())
        } else {
            (self.strip(ui, &groups, tabs), Vec::new())
        }
    }

    /// The working areas in one row above the tools. The words if there is room, else icons.
    fn tabs(self, ui: &mut Ui, tabs: &[WorkArea], here: WorkArea) -> Option<CommandSpec> {
        let width = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(width, TABS), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(row, 0, self.theme.ground);
        let widths = |font: &FontId| -> Vec<f32> {
            let width = |area: &WorkArea| {
                let word = area.title().get(self.language);
                let ink = self.theme.ink;
                let word = widgets::cut_text(painter, word, font.clone(), ink, f32::INFINITY);
                word.size().x.ceil()
            };
            tabs.iter().map(width).collect()
        };
        let count = f32::from(u8::try_from(tabs.len()).unwrap_or(u8::MAX));
        let spare = |widths: &[f32]| (row.width() - widths.iter().sum::<f32>()) / count;
        let fonts = [theme::text::BODY, theme::text::SMALL].map(theme::narrow);
        let words = fonts.into_iter().find_map(|font| {
            let widths = widths(&font);
            let spare = spare(&widths);
            let widths: Vec<f32> = widths.iter().map(|width| width + spare).collect();
            (spare >= space::S).then_some((font, widths))
        });
        let (font, widths) = match words {
            Some((font, widths)) => (Some(font), widths),
            None => (None, vec![row.width() / count; tabs.len()]),
        };
        let mut left = row.left();
        let mut chosen = None;
        for (area, width) in tabs.iter().zip(widths) {
            let rect = Rect::from_min_size(pos2(left, row.top()), vec2(width, row.height()));
            left += width;
            let tab = self.tab(ui, *area, *area == here, rect, font.clone());
            chosen = tab.or(chosen);
        }
        chosen
    }

    fn tab(
        self,
        ui: &Ui,
        area: WorkArea,
        here: bool,
        rect: Rect,
        words: Option<FontId>,
    ) -> Option<CommandSpec> {
        let Self {
            theme, language, ..
        } = self;
        let spec = self.snapshot.spec(area.command())?;
        let response = ui.interact(rect, ui.scope_id().with(area.command()), Sense::click());
        let painter = ui.painter();
        if here {
            painter.rect_filled(rect, 0, theme.panel);
            let bar = rect.with_max_y(rect.top() + space::HAIR);
            painter.rect_filled(bar, 0, theme.ink);
        } else if response.hovered() {
            painter.rect_filled(rect, 0, theme.raised);
        }
        if response.has_focus() || (!here && self.is_pointed_in(area)) {
            widgets::focus_frame(painter, rect.shrink(1.0), theme);
        }
        let ink = if here { theme.ink } else { theme.ink_quiet };
        let word = area.title().get(language);
        if let Some(font) = words {
            widgets::text_in(painter, rect, Align2::CENTER_CENTER, word, font, ink);
        } else {
            let square = Rect::from_center_size(rect.center(), Vec2::splat(size::ICON - 2.0));
            icons::paint(painter, square, Icon::of(spec.id, word), ink);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Tab, true, here, word));
        let clicked = response.clicked();
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                widgets::command_tip(ui, spec, word, self.snapshot, None, theme, language)
            });
        clicked.then_some(*spec)
    }

    /// Whether the button that a lesson points to stands in this area, and not in the one that is open.
    fn is_pointed_in(self, area: WorkArea) -> bool {
        let Some(spec) = self.snapshot.pointed.and_then(|id| self.snapshot.spec(id)) else {
            return false;
        };
        let places = [ToolGroup::of(spec), ToolGroup::also(spec)];
        let own = || {
            places
                .iter()
                .flatten()
                .filter(|own| self.groups.contains(own))
        };
        // Without an area it is always in sight.
        let is_in_sight = own().any(|group| group.area().is_none_or(|own| own == self.area));
        !is_in_sight && own().any(|group| group.area() == Some(area))
    }

    /// Returns also how high the column would like to be, so that nothing has to be scrolled.
    fn column(self, ui: &mut Ui, groups: &[Group]) -> (Option<CommandSpec>, Vec<f32>) {
        let height = ui.available_height() + 0.5;
        // Without a scroll bar, or it would keep itself alive by the room it takes.
        let width = ui.available_width() - 2.0 * space::HAIR;
        let mut shelves = Shelf::all(groups, self.buttons);
        // Keep the short grouping even when there is no room to name every view.
        // Strips and an explicit choice of pictures still show the full set.
        if self.buttons == Buttons::Both
            && groups.iter().any(|(group, _)| *group == ToolGroup::Plane)
            && let Some(at) = shelves.iter().position(|shelf| shelf.has_named)
        {
            shelves.insert(at, Shelf::new(groups, (Look::Pictures, true, true)));
        }
        let needs: Vec<Vec<Vec<f32>>> = shelves.iter().map(|shelf| self.needs(ui, shelf)).collect();
        let mut wishes: Vec<f32> = shelves
            .iter()
            .zip(&needs)
            .map(|(shelf, needs)| Grid::new(shelf, width, needs).height(needs))
            .collect();
        let fitting = wishes.iter().position(|wish| *wish <= height);
        // The words are worth a little scrolling, as long as most of them are in sight.
        let has_most = |(shelf, wish): (&Shelf, &f32)| {
            shelf.look != Look::Pictures && height >= MOST_IN_SIGHT * *wish
        };
        let nearly = || shelves.iter().zip(&wishes).rposition(has_most);
        let last = shelves.len().saturating_sub(1);
        let is_words = |shelf: &Shelf| shelf.look != Look::Pictures;
        let words = fitting.filter(|at| shelves.get(*at).is_some_and(is_words));
        // If the pictures have to be scrolled anyway, some words among them cost nothing.
        let named = shelves
            .iter()
            .zip(&wishes)
            .position(|(shelf, wish)| shelf.has_named && (!shelf.compact || *wish <= height));
        let named = named.filter(|_| height >= LEAST_NAMED);
        let taken = words.or_else(nearly).or(named).or(fitting).unwrap_or(last);
        let has_all = wishes.get(taken).is_some_and(|wish| *wish <= height);
        // Pictures are for want of room, so a column does not ask for the little that they need.
        let with_words = shelves.iter().take_while(|shelf| is_words(shelf)).count();
        wishes.truncate(with_words.max(1));
        let (Some(needs), true) = (needs.get(taken), taken < shelves.len()) else {
            return (None, wishes);
        };
        let shelf = shelves.swap_remove(taken);
        let (groups, more) = (&shelf.groups, &shelf.more);
        let bar = if has_all {
            ScrollBarVisibility::AlwaysHidden
        } else {
            ScrollBarVisibility::VisibleWhenNeeded
        };
        let mut chosen = None;
        ScrollArea::vertical()
            .id_salt("tools")
            .scroll_bar_visibility(bar)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                // Otherwise every line is as high as a button.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.add_space(space::S);
                let grid = Grid::new(&shelf, ui.available_width() - 2.0 * space::HAIR, needs);
                for line in grid.lines(needs) {
                    let (line_start, line_len) = (line.start, line.len());
                    let line = groups.iter().zip(more).zip(needs);
                    let line = line.skip(line_start).take(line_len);
                    ui.horizontal(|ui| {
                        ui.add_space(space::HAIR);
                        let last = line.len().saturating_sub(1);
                        for (order, (((group, _), more), needs)) in line.clone().enumerate() {
                            let own = needs.iter().map(|need| f32::from(grid.cells(*need)));
                            let own = grid.cell.x * own.sum::<f32>();
                            let rest = ui.available_width();
                            let width = if order == last { rest } else { own };
                            chosen = self.heading(ui, *group, more, width).or(chosen);
                        }
                    });
                    let tools = line.flat_map(|(((group, tools), _), needs)| {
                        let look = shelf.look_of(*group);
                        let tools = tools.iter().zip(needs);
                        tools.map(move |(spec, need)| (spec, *need, look))
                    });
                    let tools: Vec<(&CommandSpec, f32, Look)> = tools.collect();
                    let needs: Vec<f32> = tools.iter().map(|(_, need, _)| *need).collect();
                    let is_pair = grid.is_pair(&needs);
                    for row in grid.rows(&needs) {
                        ui.horizontal(|ui| {
                            ui.add_space(space::HAIR);
                            let row = tools.iter().skip(row.start).take(row.len());
                            for (spec, need, look) in row {
                                let cells = f32::from(grid.cells(*need));
                                let width = grid.cell.x * if is_pair { 1.5 } else { cells };
                                let cell = vec2(width, grid.cell.y);
                                chosen = self.button(ui, spec, cell, *look).or(chosen);
                            }
                        });
                    }
                    ui.add_space(grid.below_group());
                }
            });
        (chosen, wishes)
    }

    /// How wide each button has to be.
    fn needs(self, ui: &Ui, shelf: &Shelf) -> Vec<Vec<f32>> {
        let need = |look: Look, spec: &CommandSpec| match look {
            // Reserve a row even for a short word: measuring and drawing use the same grid.
            Look::Both if shelf.compact => f32::INFINITY,
            Look::Both => size::ICON + self.word_width(ui, spec) + AROUND,
            Look::Words => self.word_width(ui, spec) + AROUND,
            Look::Pictures => size::TOOL_NARROW,
        };
        let of_group = |(group, tools): &Group| {
            let look = shelf.look_of(*group);
            tools.iter().map(|spec| need(look, spec)).collect()
        };
        shelf.groups.iter().map(of_group).collect()
    }

    fn word_width(self, ui: &Ui, spec: &CommandSpec) -> f32 {
        let word = spec.word.get(self.language);
        let (font, ink) = (theme::body(), self.theme.ink);
        let word = widgets::cut_text(ui.painter(), word, font, ink, f32::INFINITY);
        word.size().x.ceil()
    }

    fn strip(
        self,
        ui: &mut Ui,
        groups: &[Group],
        tabs: Option<(&[WorkArea], WorkArea)>,
    ) -> Option<CommandSpec> {
        const BETWEEN: f32 = 17.0;
        let mut shelves = Shelf::all(groups, self.buttons);
        // Room between the words, which stand in one row here.
        let all_widths: Vec<Vec<Vec<f32>>> = shelves
            .iter()
            .map(|shelf| {
                let mut needs = self.needs(ui, shelf);
                for ((group, _), needs) in shelf.groups.iter().zip(&mut needs) {
                    if shelf.look_of(*group) != Look::Pictures {
                        let all = needs.iter_mut();
                        all.for_each(|need| *need += 3.0 * space::M - AROUND);
                    }
                }
                needs
            })
            .collect();
        let of_group = |group: ToolGroup, more: &[CommandSpec], widths: &[f32]| {
            let least = if more.is_empty() {
                64.0
            } else {
                self.heading_width(ui, group)
            };
            widths.iter().sum::<f32>().max(least)
        };
        let for_tabs = tabs.map_or(0.0, |(tabs, _)| {
            BETWEEN + size::TOOL_NARROW * f32::from(u8::try_from(tabs.len()).unwrap_or(u8::MAX))
        });
        let room = ui.available_width() - for_tabs - space::M;
        let fits = |(shelf, widths): (&Shelf, &Vec<Vec<f32>>)| {
            let groups = shelf.groups.iter().zip(&shelf.more).zip(widths);
            let widths =
                groups.map(|(((group, _), more), widths)| BETWEEN + of_group(*group, more, widths));
            widths.sum::<f32>() <= room
        };
        let taken = shelves.iter().zip(&all_widths).position(fits);
        let taken = taken.unwrap_or(shelves.len().saturating_sub(1));
        let (Some(widths), true) = (all_widths.get(taken), taken < shelves.len()) else {
            return None;
        };
        let shelf = shelves.swap_remove(taken);
        let (groups, more) = (&shelf.groups, &shelf.more);

        let mut chosen = None;
        let height = ui.available_height();
        ScrollArea::horizontal()
            .id_salt("tools")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.horizontal(|ui| {
                    ui.add_space(space::S);
                    if let Some((tabs, here)) = tabs {
                        let size = vec2(size::TOOL_NARROW, height);
                        for area in tabs {
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            let rect = rect.shrink2(vec2(0.0, space::M));
                            chosen = self.tab(ui, *area, *area == here, rect, None).or(chosen);
                        }
                        ui.add_space(BETWEEN);
                    }
                    for (((group, tools), more), widths) in groups.iter().zip(more).zip(widths) {
                        let look = shelf.look_of(*group);
                        ui.vertical(|ui| {
                            let width = widths.iter().sum::<f32>().max(if more.is_empty() {
                                64.0
                            } else {
                                self.heading_width(ui, *group)
                            });
                            ui.set_width(width);
                            chosen = self.heading(ui, *group, more, width).or(chosen);
                            ui.horizontal(|ui| {
                                for (spec, width) in tools.iter().zip(widths) {
                                    let size = vec2(*width, 29.0);
                                    chosen = self.button(ui, spec, size, look).or(chosen);
                                }
                            });
                        });
                        let (gap, _) =
                            ui.allocate_exact_size(vec2(BETWEEN, height), Sense::hover());
                        ui.painter().vline(
                            gap.center().x,
                            gap.shrink2(vec2(0.0, 7.0)).y_range(),
                            egui::Stroke::new(theme::stroke::LINE, self.theme.line),
                        );
                    }
                });
            });
        chosen
    }

    fn heading_width(self, ui: &Ui, group: ToolGroup) -> f32 {
        let font = theme::narrow(theme::text::SMALL);
        let words = [group.title(), texts::MORE].map(|text| {
            let text = text.get(self.language);
            let ink = self.theme.ink_quiet;
            widgets::cut_text(ui.painter(), text, font.clone(), ink, f32::INFINITY)
                .size()
                .x
        });
        words.iter().sum::<f32>() + 4.0 * space::M + CHEVRON
    }

    /// The name of a group and the way to what has no button in sight.
    fn heading(
        self,
        ui: &mut Ui,
        group: ToolGroup,
        more: &[CommandSpec],
        width: f32,
    ) -> Option<CommandSpec> {
        let (rect, _) = ui.allocate_exact_size(vec2(width.max(0.0), HEADING), Sense::hover());
        let font = theme::narrow(theme::text::SMALL);
        let mut place = rect.with_min_x(rect.left() + space::M);
        let mut chosen = None;
        if !more.is_empty() {
            let ink = self.theme.ink;
            let word = texts::MORE.get(self.language);
            let word = widgets::cut_text(ui.painter(), word, font.clone(), ink, f32::INFINITY);
            let room = word.size().x + CHEVRON + 3.0 * space::S;
            let button = rect.with_min_x((rect.right() - room - space::S).max(rect.left()));
            let button = button.with_max_x(rect.right() - space::S);
            place = place.with_max_x((button.left() - space::HAIR).max(place.left()));
            chosen = self.more(ui, group, more, button, &word);
        }
        widgets::text_in(
            ui.painter(),
            place,
            Align2::LEFT_CENTER,
            group.title().get(self.language),
            font,
            self.theme.ink_quiet,
        );
        chosen
    }

    /// The other commands of a group in a menu, each with its picture, name and word.
    fn more(
        self,
        ui: &Ui,
        group: ToolGroup,
        more: &[CommandSpec],
        rect: Rect,
        word: &std::sync::Arc<egui::Galley>,
    ) -> Option<CommandSpec> {
        let Self {
            theme, language, ..
        } = self;
        let id = ui.scope_id().with(("more", group.title().en));
        let response = ui.interact(rect, id, Sense::click());
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        let is_active =
            |spec: &CommandSpec| self.running == Some(spec.id) || self.switched.contains(&spec.id);
        let painter = ui.painter();
        let ink = if more.iter().any(is_active) {
            // One of them is at work.
            painter.rect_filled(rect, CORNER, theme.rule);
            theme.on_rule
        } else {
            if response.hovered() || is_open {
                painter.rect_filled(rect, CORNER, theme.raised);
            }
            theme.ink
        };
        let is_pointed = |spec: &CommandSpec| self.snapshot.pointed == Some(spec.id);
        if response.has_focus() || (!is_open && more.iter().any(is_pointed)) {
            widgets::focus_frame(painter, rect, theme);
        }
        let place = pos2(
            rect.left() + space::S,
            rect.center().y - word.size().y / 2.0,
        );
        painter.galley_with_override_text_color(place, word.clone(), ink);
        let tip = pos2(
            rect.right() - space::S - CHEVRON / 2.0,
            rect.center().y + 1.5,
        );
        let line = egui::Stroke::new(theme::stroke::ICON, ink);
        for side in [-1.0, 1.0] {
            let end = pos2(tip.x + side * CHEVRON / 2.0, tip.y - CHEVRON / 2.0);
            painter.line_segment([end, tip], line);
        }
        let title = group.title().get(language);
        let says = format!("{title}: {}", texts::MORE.get(language));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &says));
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let mut chosen = None;
        Popup::menu(&response)
            .align(egui::RectAlign::BOTTOM_END)
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for spec in more {
                    if entry(ui, spec, self.snapshot, self.theme, language) {
                        chosen = Some(*spec);
                    }
                }
            });
        if !is_open && more.len() > 1 {
            let names: Vec<&str> = more.iter().map(|spec| spec.word.get(language)).collect();
            response.on_hover_text(names.join(", "));
        }
        chosen
    }

    fn button(
        self,
        ui: &mut Ui,
        spec: &CommandSpec,
        size: Vec2,
        look: Look,
    ) -> Option<CommandSpec> {
        let Self {
            snapshot,
            running,
            switched,
            theme,
            language,
            ..
        } = self;
        let blocked = snapshot.blocked(spec);
        let is_running = running == Some(spec.id);
        let joins = (spec.id == window::JOIN_MODE).then_some(snapshot.joins);
        let is_on = joins.or(switched.contains(&spec.id).then_some(true));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let ground = rect.shrink(1.0);
        let painter = ui.painter();
        let ink = if is_running {
            theme.on_rule
        } else if blocked.is_some() || is_on == Some(false) {
            theme.ink_quiet.gamma_multiply(0.75)
        } else {
            theme.ink
        };
        let fill = if is_running {
            theme.rule
        } else if response.hovered() && blocked.is_none() {
            theme.raised
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(ground, CORNER, fill);
        if is_on == Some(true) {
            // The same sign as under the switches in the title.
            let bar = ground.with_min_y(ground.bottom() - space::HAIR);
            painter.rect_filled(bar, 0, ink);
        }
        if response.has_focus() || snapshot.pointed == Some(spec.id) {
            widgets::focus_frame(painter, ground, theme);
        }
        let word = spec.word.get(language);
        let mut left = ground.left() + space::S;
        if look != Look::Words {
            let centre = if look == Look::Both {
                pos2(left + size::ICON / 2.0, ground.center().y)
            } else {
                ground.center()
            };
            let square = Rect::from_center_size(centre, Vec2::splat(size::ICON));
            icons::paint(painter, square, Icon::of(spec.id, word), ink);
            left = square.right() + space::S + space::HAIR;
        }
        if look != Look::Pictures {
            let place = ground.with_min_x(left).with_max_x(ground.right().max(left));
            let align = Align2::LEFT_CENTER;
            widgets::text_in(painter, place, align, word, theme::body(), ink);
        }
        let label = spec.label.get(language);
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, blocked.is_none(), label);
            info.selected = is_on.or(is_running.then_some(true));
            info
        });
        let clicked = response.clicked();
        let cursor = if blocked.is_none() {
            CursorIcon::PointingHand
        } else {
            CursorIcon::NotAllowed
        };
        response.on_hover_cursor(cursor).on_hover_ui(|ui| {
            widgets::command_tip(ui, spec, label, self.snapshot, blocked, theme, language)
        });
        clicked.then_some(*spec)
    }
}

/// How the tools of a column stand side by side.
struct Grid {
    across: u8,
    cell: Vec2,
    /// Without room for words, icons remain.
    words: bool,
    compact: bool,
}

impl Grid {
    /// As many columns as nearly all words allow: one long word must not cost everybody a column.
    fn new(shelf: &Shelf, width: f32, needs: &[Vec<f32>]) -> Self {
        if shelf.look == Look::Pictures {
            return Self::icons(width, shelf.compact);
        }
        let needs = || needs.iter().flatten();
        let fits = |across: &u8| {
            let cell = width / f32::from(*across);
            needs().filter(|need| **need > cell).count() * 6 <= needs().count()
        };
        let across = (1..=8).rev().find(fits).unwrap_or(1);
        Self {
            across,
            cell: vec2(width / f32::from(across), size::TOOL),
            words: true,
            compact: false,
        }
    }

    fn icons(width: f32, compact: bool) -> Self {
        let mut across = (1..=12).rev();
        let fits = |across: &u8| size::TOOL_NARROW * f32::from(*across) <= width;
        let across = across.find(fits).unwrap_or(1);
        Self {
            across,
            cell: vec2(
                width / f32::from(across),
                if compact {
                    size::TOOL
                } else {
                    size::TOOL_NARROW
                },
            ),
            words: false,
            compact,
        }
    }

    /// A long word takes two cells, and a word among pictures as many as it needs.
    fn cells(&self, need: f32) -> u8 {
        if need <= self.cell.x {
            1
        } else if self.words {
            self.across.min(2)
        } else {
            let holds = |cells: &u8| f32::from(*cells) * self.cell.x >= need;
            (2..self.across).find(holds).unwrap_or(self.across)
        }
    }

    /// Puts things one after the other into rows; `cells` says how many each one takes.
    fn wrap(&self, cells: impl Iterator<Item = usize>) -> Vec<Range<usize>> {
        let across = usize::from(self.across);
        let mut rows: Vec<Range<usize>> = Vec::new();
        let mut used = 0;
        for (index, cells) in cells.enumerate() {
            match rows.last_mut().filter(|_| used + cells <= across) {
                Some(row) => {
                    row.end += 1;
                    used += cells;
                }
                None => {
                    rows.push(index..index + 1);
                    used = cells;
                }
            }
        }
        rows
    }

    /// Whether these two share a row of three cells, because each needs a little more than one.
    fn is_pair(&self, needs: &[f32]) -> bool {
        let takes_half = |need: &f32| self.cells(*need) == 2 && *need <= 1.5 * self.cell.x;
        self.across == 3 && needs.len() == 2 && needs.iter().all(takes_half)
    }

    fn rows(&self, needs: &[f32]) -> Vec<Range<usize>> {
        if self.is_pair(needs) {
            return std::iter::once(0..2).collect();
        }
        self.wrap(needs.iter().map(|need| usize::from(self.cells(*need))))
    }

    /// Small groups share a line, so that all tools can be seen at once.
    fn lines(&self, needs: &[Vec<f32>]) -> Vec<Range<usize>> {
        // A shared heading could leave less room than the button for "more".
        if self.compact {
            return (0..needs.len()).map(|i| i..i + 1).collect();
        }
        let cells = |needs: &Vec<f32>| {
            let cells = needs.iter().map(|need| usize::from(self.cells(*need)));
            cells.sum()
        };
        self.wrap(needs.iter().map(cells))
    }

    fn below_group(&self) -> f32 {
        if self.compact {
            space::HAIR
        } else {
            BELOW_GROUP
        }
    }

    fn height(&self, needs: &[Vec<f32>]) -> f32 {
        let lines = self.lines(needs);
        let line = |line: &Range<usize>| {
            let needs: Vec<f32> = needs
                .iter()
                .skip(line.start)
                .take(line.len())
                .flatten()
                .copied()
                .collect();
            let rows = self
                .rows(&needs)
                .iter()
                .fold(0.0, |sum, _| sum + self.cell.y);
            HEADING + rows + self.below_group()
        };
        (space::S + lines.iter().map(line).sum::<f32>()).ceil()
    }
}
