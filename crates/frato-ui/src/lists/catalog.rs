//! The catalogue: its groups, a picture of every part, and the name, group and remark of the one that was
//! clicked last. Specification: `docs/specs/catalogue.md`, section 5.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use egui::{
    Align2, ColorImage, ScrollArea, StrokeKind, TextureHandle, TextureOptions, UiBuilder, epaint,
};
use frato_command::{CatalogPartView, CatalogView};

use super::*;

const SAVE: &str = "catalog.save";
const INSERT: &str = "catalog.insert";
const EDIT: &str = "catalog.edit";
const DELETE: &str = "catalog.delete";
/// The least width for the groups beside the parts; below it they stand above them.
const BESIDE: f32 = 620.0;
const GROUPS: f32 = 230.0;
/// A picture, and the card around it with a line of text below.
const PICTURE: f32 = 132.0;
const CARD: f32 = PICTURE + 2.0 * space::S;
const NAME: f32 = 30.0;
/// The smallest picture, so that a low list shows the names of its first row whole.
const LEAST_PICTURE: f32 = 40.0;
/// Files that are larger are no pictures of ours.
const LARGEST_FILE: u64 = 4 << 20;
const LARGEST_SIDE: u32 = 1024;
/// How many pictures are read in one frame, and how many are kept.
const AT_ONCE: usize = 4;
const MOST_KEPT: usize = 400;

#[derive(Default)]
pub(super) struct Catalog {
    grid: Grid,
    /// The group that is shown, all of them without one.
    group: Option<String>,
    search: String,
    /// The part whose values are open.
    part: Option<String>,
    /// What it will be called, once the session has renamed it.
    awaited: Option<String>,
    /// The remark of a part and the state of its file.
    remark: Option<(String, u64, String)>,
    of_part: Fields,
    /// By their file and its state. A picture that cannot be read is none.
    pictures: HashMap<(PathBuf, u64), Option<TextureHandle>>,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("Catalog");
        shown.field("group", &self.group).field("part", &self.part);
        shown.finish_non_exhaustive()
    }
}

impl Lists {
    pub(super) fn catalog_list(
        &mut self,
        ui: &mut Ui,
        snapshot: &mut Snapshot,
        host: &dyn CommandHost,
        theme: &Theme,
        language: Language,
    ) -> Done {
        let view = snapshot.catalog(host);
        let own = &mut self.catalog;
        let is_there = |name: &String| view.parts.iter().any(|part| part.part == *name);
        if let Some(name) = own.awaited.take_if(|name| is_there(name)) {
            own.part = Some(name);
        }
        own.part.take_if(|name| !is_there(name));

        let mut done = Done::default();
        own.head(ui, snapshot, &view, &mut done, theme, language);
        if let Some(trouble) = &view.trouble {
            widgets::empty_state(ui, trouble.get(language), theme);
        }
        if view.parts.is_empty() {
            if view.trouble.is_none() {
                widgets::empty_state(ui, texts::EMPTY_CATALOG.get(language), theme);
            }
            return done;
        }
        let area = ui.available_rect_before_wrap();
        let is_beside = area.width() >= BESIDE;
        let (of_groups, of_parts) = if is_beside {
            area.split_left_right_at_x(area.left() + GROUPS)
        } else {
            area.split_top_bottom_at_y(area.top() + (area.height() * 0.3).min(120.0))
        };
        let part = |ui: &mut Ui, rect: Rect| {
            let mut part = ui.new_child(UiBuilder::new().max_rect(rect));
            part.set_clip_rect(rect.intersect(ui.clip_rect()));
            part
        };
        own.groups(&mut part(ui, of_groups), &view, theme, language);
        let line = Stroke::new(stroke::LINE, theme.line);
        if is_beside {
            ui.painter()
                .vline(of_parts.left(), of_parts.y_range(), line);
        } else {
            ui.painter().hline(of_parts.x_range(), of_parts.top(), line);
        }
        let open = own.part.as_ref();
        let open = view.parts.iter().find(|part| Some(&part.part) == open);
        let room = if open.is_some() {
            own.of_part.height
        } else {
            0.0
        };
        let below = (of_parts.bottom() - room).max(of_parts.top());
        let (of_cards, of_values) = of_parts.split_top_bottom_at_y(below);
        let clicked = own.cards(&mut part(ui, of_cards), &view, theme, language);
        if let Some(open) = open {
            let ui = &mut part(ui, of_values);
            let request = own.values(ui, snapshot, host, open, theme, language);
            done.requests.extend(request);
        }
        if let Some(clicked) = clicked {
            done.requests.push(Request {
                id: INSERT,
                params: json!({"part": clicked}),
            });
            own.part = Some(clicked);
        }
        ui.advance_cursor_after_rect(area);
        done
    }
}

impl Catalog {
    /// The field to search, and what can be done with the whole catalogue.
    fn head(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        view: &CatalogView,
        done: &mut Done,
        theme: &Theme,
        language: Language,
    ) {
        bar(ui, |ui| {
            let label = texts::PART_NAME.get(language);
            let look = widgets::FieldLook {
                name: label,
                hint: label,
                unit: "",
                failed: false,
            };
            ui.horizontal(|ui| widgets::text_field(ui, &mut self.search, 180.0, look, theme));
            for id in [SAVE, "catalog.folder", "catalog.list"] {
                let Some(spec) = snapshot.spec(id) else {
                    continue;
                };
                let button = widgets::text_button(ui, theme, spec.label.get(language), None, false);
                let folder = view.folder.as_ref().filter(|_| id != SAVE);
                let help = match folder {
                    Some(folder) => format!("{}\n{}", spec.help.get(language), folder),
                    None => spec.help.get(language).to_owned(),
                };
                if button.on_hover_text(help).clicked() {
                    done.begins = Some(spec.id);
                }
            }
        });
        let line = Stroke::new(stroke::LINE, theme.line);
        let top = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), top, line);
    }

    fn groups(&mut self, ui: &mut Ui, view: &CatalogView, theme: &Theme, language: Language) {
        let mut groups: Vec<(&str, usize)> = Vec::new();
        for part in &view.parts {
            match groups.iter_mut().find(|(name, _)| *name == part.group) {
                Some((_, count)) => *count += 1,
                None => groups.push((&part.group, 1)),
            }
        }
        // The one that is shown may have lost its last part.
        let shown = self.group.take();
        self.group = shown.filter(|name| groups.iter().any(|(own, _)| own == name));
        let all = texts::ALL_GROUPS.get(language);
        let mut rows = vec![(None, all, view.parts.len())];
        rows.extend(groups.iter().map(|(name, count)| {
            let title = if name.is_empty() {
                texts::NO_GROUP.get(language)
            } else {
                name
            };
            (Some(*name), title, *count)
        }));
        let column = |key, label: Text, least, grow, right| Column {
            key,
            label: label.get(language),
            unit: "",
            least,
            grow,
            right,
        };
        let columns = [
            column("group", texts::GROUP, 120.0, 1.0, false),
            column("parts", texts::PARTS_IN_GROUP, 54.0, 0.0, true),
        ];
        let grid = &mut self.grid;
        grid.header(ui, &columns, theme, language);
        // All of them stay on top.
        grid.arrange(rows.len(), |a, b, key| match (rows.get(a), rows.get(b)) {
            (Some((Some(_), a, more)), Some((Some(_), b, less))) => match key {
                "parts" => more.cmp(less),
                _ => compare_texts(a, b),
            },
            _ => Ordering::Equal,
        });
        let row_of = |grid: &Grid, row: usize| rows.get(*grid.order.get(row)?);
        let shown = self.group.clone();
        let look = |grid: &Grid, row: usize| {
            let row = row_of(grid, row);
            RowLook {
                selected: row.is_some_and(|(name, ..)| *name == shown.as_deref()),
                label: row.map_or_else(String::new, |(_, title, _)| (*title).to_owned()),
                ..RowLook::default()
            }
        };
        let table = TableView {
            name: ListTab::Catalog.name(),
            label: texts::CATALOG.get(language),
            columns: &columns,
            footer: 0.0,
            theme,
            language,
        };
        let act = table.show(ui, grid, look, |grid, row, cell| {
            if let Some((_, title, count)) = row_of(grid, row) {
                match cell.column.key {
                    "group" => cell.text(title),
                    _ => cell.text(&count.to_string()),
                }
            }
        });
        if let Some(Act::Go { row, .. } | Act::Toggle(row) | Act::Open(row)) = act {
            grid.go(row, false);
            let name = row_of(grid, row).and_then(|(name, ..)| *name);
            self.group = name.map(str::to_owned);
            self.search.clear();
        }
    }

    /// A card for every part of the group, or for all whose name was searched. Returns the one that was
    /// clicked.
    fn cards(
        &mut self,
        ui: &mut Ui,
        view: &CatalogView,
        theme: &Theme,
        language: Language,
    ) -> Option<String> {
        let search = self.search.trim().to_lowercase();
        let fits = |part: &&CatalogPartView| {
            if search.is_empty() {
                self.group.as_ref().is_none_or(|group| part.group == *group)
            } else {
                part.part.to_lowercase().contains(&search)
            }
        };
        let parts: Vec<&CatalogPartView> = view.parts.iter().filter(fits).collect();
        if parts.is_empty() {
            widgets::empty_state(ui, texts::NO_PART_FOUND.get(language), theme);
            return None;
        }
        let mut clicked = None;
        let mut budget = AT_ONCE;
        // What the row keeps free above and below.
        let room = ui.available_height() - NAME - 12.0;
        let side = room.floor().clamp(LEAST_PICTURE, PICTURE);
        ScrollArea::vertical()
            .id_salt("parts of the catalogue")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                bar(ui, |ui| {
                    for part in parts {
                        if self.card(ui, part, side, &mut budget, theme).clicked() {
                            clicked = Some(part.part.clone());
                        }
                    }
                });
            });
        clicked
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        part: &CatalogPartView,
        side: f32,
        budget: &mut usize,
        theme: &Theme,
    ) -> egui::Response {
        if CARD > ui.available_size_before_wrap().x {
            ui.end_row();
        }
        let (rect, response) = ui.allocate_exact_size(vec2(CARD, side + NAME), Sense::click());
        let is_open = self.part.as_ref() == Some(&part.part);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_open, &part.part));
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let painter = ui.painter_at(rect);
        let ground = if is_open {
            theme.selection
        } else if response.hovered() {
            theme.raised
        } else {
            theme.panel
        };
        painter.rect_filled(rect, size::CORNER, ground);
        let (width, color) = if response.has_focus() {
            (stroke::FOCUS, theme.rule_ink)
        } else if is_open {
            (stroke::FOCUS, theme.selection_mark)
        } else {
            (stroke::LINE, theme.line)
        };
        let edge = Stroke::new(width, color);
        painter.rect_stroke(rect, size::CORNER, edge, StrokeKind::Inside);
        let place = Rect::from_min_size(rect.min + Vec2::splat(space::S), vec2(PICTURE, side));
        painter.rect_filled(place, 0, theme.field);
        let picture = part.picture.as_ref();
        let picture = picture.and_then(|path| self.picture(ui, path, part.stamp, budget));
        match picture {
            Some(texture) => {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                let size = texture.resolution_vec2();
                let size = size * (side / size.max_elem().max(1.0));
                let inside = Rect::from_center_size(place.center(), size);
                painter.add(
                    epaint::RectShape::filled(inside, 0, Color32::WHITE)
                        .with_texture(texture.id(), whole),
                );
            }
            None => {
                let ink = theme.ink_quiet;
                let room = PICTURE - 2.0 * space::M;
                let words = painter.layout(part.name.clone(), theme::body(), ink, room);
                let corner = Align2::CENTER_CENTER.align_size_within_rect(words.size(), place);
                let painter = painter.with_clip_rect(place);
                painter.galley(corner.min, words, ink);
            }
        }
        let line = Rect::from_min_max(
            pos2(rect.left() + space::M, place.bottom() + space::HAIR),
            pos2(rect.right() - space::S, rect.bottom() - space::HAIR),
        );
        let strong = theme::strong(theme::text::BODY);
        widgets::text_in(
            &painter,
            line,
            Align2::LEFT_CENTER,
            &part.name,
            strong,
            theme.ink,
        );
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        response.on_hover_text(&part.part)
    }

    /// The picture of a file in this state. A few are read in each frame, the others follow.
    fn picture(
        &mut self,
        ui: &Ui,
        path: &Path,
        stamp: u64,
        budget: &mut usize,
    ) -> Option<TextureHandle> {
        let key = (path.to_path_buf(), stamp);
        if let Some(known) = self.pictures.get(&key) {
            return known.clone();
        }
        let Some(left) = budget.checked_sub(1) else {
            ui.ctx().request_repaint();
            return None;
        };
        *budget = left;
        if self.pictures.len() >= MOST_KEPT {
            self.pictures.clear();
        }
        let image = read_picture(path);
        let texture = image.map(|image| {
            let name = path.to_string_lossy();
            ui.ctx().load_texture(name, image, TextureOptions::LINEAR)
        });
        self.pictures.insert(key, texture.clone());
        texture
    }

    /// Name, group and remark of the part that is open, and the way out of the catalogue.
    fn values(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        host: &dyn CommandHost,
        part: &CatalogPartView,
        theme: &Theme,
        language: Language,
    ) -> Option<Request> {
        let is_known =
            |(name, stamp, _): &&(String, u64, String)| *name == part.part && *stamp == part.stamp;
        let remark = match self.remark.as_ref().filter(is_known) {
            Some((.., remark)) => remark.clone(),
            None => {
                let remark = host.catalog_remark(&part.part).unwrap_or_default();
                self.remark = Some((part.part.clone(), part.stamp, remark.clone()));
                remark
            }
        };
        let fields = [
            fields::text("name", texts::NAME, 170.0, &part.name),
            fields::text("group", texts::GROUP, 140.0, &part.group),
            fields::text("remark", texts::REMARK_OF_PART, 260.0, &remark),
        ];
        let owner = (texts::CATALOG.get(language), &part.part);
        let mut wanted = None;
        let awaited = &mut self.awaited;
        self.of_part.below(ui, theme, |of_part, ui| {
            if let Some((key, text)) = of_part.show(ui, owner, &fields, theme, language) {
                let [name, group] = match key {
                    "name" => [text.as_str(), &part.group],
                    "group" => [&part.name, text.as_str()],
                    _ => [part.name.as_str(), &part.group],
                };
                *awaited = Some(if group.is_empty() {
                    name.to_owned()
                } else {
                    format!("{group}/{name}")
                });
                // What is refused goes back to what it was.
                of_part.forget();
                let mut params = Map::new();
                params.insert("part".to_owned(), json!(part.part));
                params.insert(key.to_owned(), json!(text));
                let params = Value::Object(params);
                wanted = Some(Request { id: EDIT, params });
            }
            if let Some(delete) = snapshot.spec(DELETE) {
                let button =
                    widgets::text_button(ui, theme, delete.label.get(language), None, false);
                if button.on_hover_text(delete.help.get(language)).clicked() {
                    let params = json!({"part": part.part});
                    wanted = Some(Request { id: DELETE, params });
                }
            }
        });
        wanted
    }
}

/// A picture out of the folder of the catalogue, which is as foreign as any file.
fn read_picture(path: &Path) -> Option<ColorImage> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(LARGEST_FILE + 1).read_to_end(&mut bytes).ok()?;
    if u64::try_from(bytes.len()).ok()? > LARGEST_FILE {
        return None;
    }
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !(1..=LARGEST_SIDE).contains(&width) || !(1..=LARGEST_SIDE).contains(&height) {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut data).ok()?;
    let data = data.get(..frame.buffer_size())?;
    let pixels: Vec<Color32> = match frame.color_type {
        png::ColorType::Rgba => {
            let pixels = data.as_chunks::<4>().0.iter();
            let pixel = |[r, g, b, a]: &[u8; 4]| Color32::from_rgba_unmultiplied(*r, *g, *b, *a);
            pixels.map(pixel).collect()
        }
        png::ColorType::Rgb => {
            let pixels = data.as_chunks::<3>().0.iter();
            pixels
                .map(|[r, g, b]| Color32::from_rgb(*r, *g, *b))
                .collect()
        }
        _ => return None,
    };
    let size = [usize::try_from(width).ok()?, usize::try_from(height).ok()?];
    (pixels.len() == size[0] * size[1]).then(|| ColorImage::new(size, pixels))
}
