use crate::locale;

use eframe::egui::{
    self, Align2, Atom, Button, Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Response, RichText, Ui, Vec2, WidgetInfo, WidgetType,
};

pub const LICENSE: &str = include_str!("../assets/icons/LUCIDE-LICENSE.txt");
const FAMILY: &str = "Lucide";
const SIZE: f32 = 18.0;

// Code points from the lucide-static 0.563.0 icon font.
#[derive(Clone, Copy)]
pub enum Icon {
    Calendar = 0xe2b9,
    Chart = 0,
    Timer = 0xe1e0,
    Book = 0xe05f,
    History = 0xe068,
    Settings = 0xe29a,
    Play = 0xe13c,
    Pause = 0xe12e,
    Stop = 0xe167,
    Break = 0xe096,
    Float = 0xe3af,
    Maximize = 0xe113,
    Minimize = 0xe11b,
    Open = 0xe0b9,
    Add = 0xe13d,
    Previous = 0xe06e,
    Next = 0xe06f,
    Filter = 0xe460,
    Search = 0xe151,
    Close = 0xe1b2,
    Done = 0xe06c,
    Undo = 0xe148,
    Edit = 0xe1f9,
    Archive = 0xe041,
    Restore = 0xe2cd,
    Folder = 0xe247,
    LinkFolder = 0xe0d9,
    File = 0xe0c0,
    Delete = 0xe18e,
    Save = 0xe14d,
    Download = 0xe0b2,
    Upload = 0xe19e,
    Sound = 0xe1ab,
    Plan = 0xe1d0,
    Target = 0xe180,
    Theme = 0xe1dd,
}

pub fn install(fonts: &mut FontDefinitions) {
    fonts.font_data.insert(
        FAMILY.into(),
        FontData::from_static(include_bytes!("../assets/icons/lucide.ttf")).into(),
    );
    fonts
        .families
        .insert(FontFamily::Name(FAMILY.into()), vec![FAMILY.into()]);
}

impl Icon {
    pub fn paint(self, ui: &Ui, center: Pos2, size: f32, color: Color32) {
        if matches!(self, Self::Chart) {
            let stroke = egui::Stroke::new(size * 0.085, color);
            for (x, height) in [(-0.29, 0.31), (0.0, 0.56), (0.29, 0.78)] {
                let bottom = center + Vec2::new(x * size, size * 0.39);
                ui.painter()
                    .line_segment([bottom, bottom - Vec2::new(0.0, height * size)], stroke);
            }
            return;
        }
        let glyph = char::from_u32(self as u32).expect("Lucide code point");
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(size, FontFamily::Name(FAMILY.into())),
            color,
        );
    }

    pub fn draw(self, ui: &Ui, rect: Rect, color: Color32) {
        self.paint(ui, rect.center(), SIZE, color);
    }
}

pub fn action(ui: &mut Ui, icon: Icon, label: impl Into<String>) -> Response {
    button(
        ui,
        icon,
        Some(locale::rich(label.into())),
        Vec2::ZERO,
        false,
    )
}

pub fn only(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let size = ui.spacing().interact_size.y.max(36.0);
    let response = button(ui, icon, None, Vec2::splat(size), false);
    response.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            response.enabled(),
            locale::translate(label),
        )
    });
    response.on_hover_text(locale::text(label))
}

pub fn tab(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    let response = button(ui, icon, Some(locale::rich(label)), Vec2::ZERO, selected);
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            response.enabled(),
            selected,
            locale::translate(label),
        )
    });
    response
}

pub fn button(
    ui: &mut Ui,
    icon: Icon,
    label: Option<RichText>,
    min_size: Vec2,
    selected: bool,
) -> Response {
    let id = egui::Id::new("lucide-glyph");
    let slot = Atom::custom(id, Vec2::splat(SIZE));
    let result = match label {
        Some(label) if locale::rtl() => Button::new((label, slot)),
        Some(label) => Button::new((slot, label)),
        None => Button::new(slot),
    }
    .min_size(min_size)
    .selected(selected)
    .atom_ui(ui);
    if let Some(rect) = result.rect(id) {
        let color = ui
            .style()
            .interact_selectable(&result.response, selected)
            .fg_stroke
            .color;
        icon.draw(ui, rect, color);
    }
    result
        .response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}
