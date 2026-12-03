use std::{collections::HashSet, time::Duration};

use chrono::{Datelike, Local, Months, NaiveDate, TimeZone};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::{
    locale,
    model::{self, Data, Id, Pillar, Session, TimeFormat, Timestamp},
    widgets::{self, rgb},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalendarView {
    Month,
    Week,
    #[default]
    Day,
}

impl CalendarView {
    pub const ALL: [Self; 3] = [Self::Month, Self::Week, Self::Day];

    pub fn label(self) -> &'static str {
        match self {
            Self::Month => "Month",
            Self::Week => "Week",
            Self::Day => "Day",
        }
    }

    pub fn navigation_label(self, step: i64) -> &'static str {
        match (self, step < 0) {
            (Self::Month, true) => "Previous month",
            (Self::Month, false) => "Next month",
            (Self::Week, true) => "Previous week",
            (Self::Week, false) => "Next week",
            (Self::Day, true) => "Previous day",
            (Self::Day, false) => "Next day",
        }
    }

    pub fn shift(self, date: NaiveDate, step: i64) -> Option<NaiveDate> {
        let next = match self {
            Self::Month if step < 0 => date.checked_sub_months(Months::new(1))?,
            Self::Month => date.checked_add_months(Months::new(1))?,
            Self::Week => model::add_days(date, step * 7),
            Self::Day => model::add_days(date, step),
        };
        supported(next).then_some(next)
    }

    pub fn dates(self, date: NaiveDate, week_start: u8) -> Vec<NaiveDate> {
        let (first, count) = match self {
            Self::Month => {
                let month = date.with_day(1).expect("first of month");
                let next = month + Months::new(1);
                let first = model::week_start(month, week_start);
                (first, ((next - first).num_days() + 6) / 7 * 7)
            }
            Self::Week => (model::week_start(date, week_start), 7),
            Self::Day => (date, 1),
        };
        (0..count)
            .map(|offset| model::add_days(first, offset))
            .collect()
    }

    pub fn period_label(self, date: NaiveDate, week_start: u8) -> String {
        match self {
            Self::Month if locale::rtl() => locale::month_year(date),
            Self::Month => locale::date(date, "%B %Y"),
            Self::Week => {
                let first = model::week_start(date, week_start);
                let last = model::add_days(first, 6);
                format!(
                    "{} – {}",
                    locale::date(
                        first,
                        if first.year() == last.year() {
                            "%-d %b"
                        } else {
                            "%-d %b %Y"
                        }
                    ),
                    locale::date(last, "%-d %b %Y")
                )
            }
            Self::Day => locale::date(date, "%A, %B %-d, %Y"),
        }
    }
}

fn supported(day: NaiveDate) -> bool {
    (1900..=9998).contains(&day.year())
}

pub struct CalendarState {
    pub view: CalendarView,
    pub expanded: bool,
    pub show_breaks: bool,
    pub search_open: bool,
    pub jump_to_now: bool,
    timeline_position: Option<(CalendarView, NaiveDate, f32)>,
    week_position: Option<(NaiveDate, f32)>,
}

impl Default for CalendarState {
    fn default() -> Self {
        Self {
            view: CalendarView::Day,
            expanded: false,
            show_breaks: true,
            search_open: false,
            jump_to_now: false,
            timeline_position: None,
            week_position: None,
        }
    }
}

#[derive(Clone, Copy)]
pub enum CalendarAction {
    Study(Id),
    Break(Id),
    Log(Timestamp),
}

#[derive(Clone, Copy)]
enum EventKind<'a> {
    Study {
        subject: &'a Pillar,
        detail: &'a str,
    },
    Break,
}

#[derive(Clone, Copy)]
struct Event<'a> {
    id: Id,
    kind: EventKind<'a>,
    start: Timestamp,
    end: Timestamp,
}

impl Event<'_> {
    fn title(&self) -> &str {
        match self.kind {
            EventKind::Study { subject, .. } => &subject.name,
            EventKind::Break => locale::translate("Break"),
        }
    }

    fn detail(&self) -> &str {
        match self.kind {
            EventKind::Study { detail, .. } => detail,
            EventKind::Break => "",
        }
    }

    fn color(&self, ui: &Ui) -> Color32 {
        match self.kind {
            EventKind::Study { subject, .. } => widgets::pillar_color(subject),
            EventKind::Break => rgb(widgets::colors(ui).rest.accent),
        }
    }

    fn key(&self) -> (bool, Id) {
        (matches!(self.kind, EventKind::Break), self.id)
    }

    fn action(&self) -> CalendarAction {
        match self.kind {
            EventKind::Study { .. } => CalendarAction::Study(self.id),
            EventKind::Break => CalendarAction::Break(self.id),
        }
    }
}

pub struct CalendarDay<'a> {
    pub date: NaiveDate,
    start: Timestamp,
    end: Timestamp,
    pub sessions: Vec<&'a Session>,
    spans: Vec<Event<'a>>,
    agenda: Vec<Event<'a>>,
}

pub fn events<'a>(
    data: &'a Data,
    dates: Vec<NaiveDate>,
    subjects: &HashSet<Id>,
    query: &str,
    show_breaks: bool,
) -> Vec<CalendarDay<'a>> {
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let mut days: Vec<_> = dates
        .into_iter()
        .map(|date| {
            let (start, end) = model::day_range(date);
            CalendarDay {
                date,
                start,
                end,
                sessions: Vec::new(),
                spans: Vec::new(),
                agenda: Vec::new(),
            }
        })
        .collect();
    let Some((first, last)) = days.first().zip(days.last()) else {
        return days;
    };
    let bounds = (first.start, last.end);
    let day_text: Vec<_> = if words.is_empty() {
        Vec::new()
    } else {
        days.iter().map(|day| search_date(day.date)).collect()
    };

    for session in &data.sessions {
        if session.end <= bounds.0
            || session.start >= bounds.1
            || (!subjects.is_empty() && !subjects.contains(&session.pillar_id))
        {
            continue;
        }
        let Some(subject) = data.pillar(session.pillar_id) else {
            continue;
        };
        let task = data.task_name(session);
        let detail = if task.is_empty() {
            &session.intention
        } else {
            task
        };
        let search = if words.is_empty() {
            String::new()
        } else {
            format!(
                "{} {} {} {} {} {} {}",
                subject.name,
                subject.description,
                session.intention,
                task,
                session.task_title,
                search_date(session.start.with_timezone(&Local).date_naive()),
                search_date(session.end.with_timezone(&Local).date_naive())
            )
            .to_lowercase()
        };
        let first = days.partition_point(|day| day.end <= session.start);
        for (index, day) in days
            .iter_mut()
            .enumerate()
            .skip(first)
            .take_while(|(_, day)| day.start < session.end)
        {
            if day.start >= day.end
                || !words
                    .iter()
                    .all(|word| search.contains(word) || day_text[index].contains(word))
            {
                continue;
            }
            let begin = day.spans.len();
            for span in &session.spans {
                let start = span.start.max(day.start);
                let end = span.end.min(day.end);
                if start < end && span.seconds > 0.0 {
                    day.spans.push(Event {
                        id: session.id,
                        kind: EventKind::Study { subject, detail },
                        start,
                        end,
                    });
                }
            }
            if let Some(event) = day.spans[begin..].iter().min_by_key(|event| event.start) {
                day.sessions.push(session);
                let end = day.spans[begin..]
                    .iter()
                    .map(|event| event.end)
                    .max()
                    .unwrap_or(event.end);
                day.agenda.push(Event { end, ..*event });
            }
        }
    }

    if show_breaks {
        let break_text = format!("break {}", locale::translate("Break")).to_lowercase();
        for entry in &data.breaks {
            if entry.end <= bounds.0 || entry.start >= bounds.1 {
                continue;
            }
            let first = days.partition_point(|day| day.end <= entry.start);
            for (index, day) in days
                .iter_mut()
                .enumerate()
                .skip(first)
                .take_while(|(_, day)| day.start < entry.end)
            {
                let start = entry.start.max(day.start);
                let end = entry.end.min(day.end);
                if start < end
                    && words
                        .iter()
                        .all(|word| break_text.contains(word) || day_text[index].contains(word))
                {
                    let event = Event {
                        id: entry.id,
                        kind: EventKind::Break,
                        start,
                        end,
                    };
                    day.spans.push(event);
                    day.agenda.push(event);
                }
            }
        }
    }

    for day in &mut days {
        day.spans.sort_by_key(|event| (event.start, event.end));
        day.agenda.sort_by_key(|event| (event.start, event.end));
        day.sessions.sort_by_key(|session| session.start);
    }
    days
}

fn search_date(date: NaiveDate) -> String {
    format!(
        "{date} {} {}",
        locale::date(date, "%A %d %B %Y"),
        date.format("%m/%d/%Y")
    )
    .to_lowercase()
}

pub fn show(
    ui: &mut Ui,
    calendar: &mut CalendarState,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    time_format: TimeFormat,
) -> Option<CalendarAction> {
    let now = model::now();
    let today = now.date_naive();
    let height = if calendar.expanded {
        ui.available_height().max(100.0)
    } else {
        (ui.ctx().content_rect().height() * 0.64).clamp(240.0, 650.0)
    };
    if calendar.view == CalendarView::Month {
        let expanded = calendar.expanded;
        let mut draw = |ui: &mut Ui| {
            month_ui(
                ui,
                &mut calendar.view,
                selected,
                days,
                today,
                time_format,
                expanded,
                height,
            )
        };
        if expanded {
            return egui::ScrollArea::vertical()
                .id_salt("fullscreen-month")
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, draw)
                .inner;
        }
        return draw(ui);
    }
    timeline(
        ui,
        calendar,
        selected,
        days,
        today,
        now,
        time_format,
        height,
    )
}

fn day_response(
    ui: &mut Ui,
    rect: Rect,
    day: &CalendarDay<'_>,
    selected: NaiveDate,
    today: NaiveDate,
) -> Response {
    let response = ui.interact(
        rect,
        ui.id().with(("calendar-date", day.date)),
        Sense::click(),
    );
    let full_date = locale::date(day.date, "%A, %B %-d, %Y");
    let label = locale::message("{} · {} events", &[&full_date, &day.agenda.len()]);
    let label = if day.date == today {
        locale::message("Today · {}", &[&label])
    } else {
        label
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            day.date == selected,
            &label,
        )
    });
    response
        .on_hover_text(locale::user_text(label))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn date_fill(ui: &Ui, chosen: bool, today: bool, hovered: bool) -> Color32 {
    let colors = widgets::colors(ui);
    rgb(if hovered {
        colors.control.hover
    } else if chosen {
        colors.selection
    } else if today {
        colors.field
    } else {
        colors.surface
    })
}

fn text_line(ui: &Ui, rect: Rect, text: &str, size: f32, ink: Color32, right: bool) {
    if rect.width() <= 5.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        locale::user_text(text),
        FontId::proportional(size),
        ink,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let x = if right {
        rect.right() - galley.size().x
    } else {
        rect.left()
    };
    ui.painter().with_clip_rect(rect).galley(
        Pos2::new(x, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
}

fn event_button(
    ui: &mut Ui,
    rect: Rect,
    id: egui::Id,
    event: &Event<'_>,
    format: TimeFormat,
    show_detail: bool,
    full_range: bool,
) -> Response {
    let start = model::time_label(event.start, format);
    let end = model::time_label(event.end, format);
    let range = format!("{start} – {end}");
    let response = ui.interact(rect, id, Sense::click());
    let summary = format!("{} · {range}", event.title());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &summary)
    });
    let colors = widgets::colors(ui);
    let painter = ui.painter();
    let color = event.color(ui);
    painter.rect_filled(rect, 5, rgb(colors.surface));
    painter.rect_filled(
        rect,
        5,
        color.gamma_multiply(if response.hovered() { 0.30 } else { 0.16 }),
    );
    let rtl = locale::rtl();
    let edge = if rtl {
        rect.right() - 1.5
    } else {
        rect.left() + 1.5
    };
    painter.line_segment(
        [
            Pos2::new(edge, rect.top() + 3.0),
            Pos2::new(edge, rect.bottom() - 3.0),
        ],
        Stroke::new(3.0_f32, color),
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            5,
            Stroke::new(2.0_f32, rgb(colors.focus)),
            egui::StrokeKind::Inside,
        );
    }
    let inner = rect.shrink2(Vec2::new(7.0, 0.0));
    let time = if full_range { &range } else { &start };
    if rect.height() >= 36.0 {
        let title = Rect::from_min_size(
            inner.min + Vec2::new(0.0, 3.0),
            Vec2::new(inner.width(), 17.0),
        );
        text_line(ui, title, event.title(), 14.0, rgb(colors.text), rtl);
        text_line(
            ui,
            title.translate(Vec2::new(0.0, 17.0)),
            time,
            11.0,
            rgb(colors.muted),
            rtl,
        );
        if show_detail && rect.height() >= 55.0 && !event.detail().is_empty() {
            text_line(
                ui,
                title.translate(Vec2::new(0.0, 33.0)),
                event.detail(),
                12.0,
                rgb(colors.muted),
                rtl,
            );
        }
    } else if rect.height() >= 14.0 {
        let minimum = if format == TimeFormat::Hours12 {
            125.0
        } else {
            94.0
        };
        let label = if rect.width() >= minimum {
            format!("{time} · {}", event.title())
        } else {
            event.title().into()
        };
        text_line(ui, inner, &label, 12.0, rgb(colors.text), rtl);
    }
    response
        .on_hover_ui(|ui| {
            ui.strong(locale::user_text(event.title()));
            ui.label(locale::user_text(format!(
                "{} – {}",
                detailed_time(event.start, format),
                detailed_time(event.end, format)
            )));
            if !event.detail().is_empty() {
                ui.label(locale::user_text(event.detail()));
            }
        })
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn detailed_time(stamp: Timestamp, format: TimeFormat) -> String {
    let local = stamp.with_timezone(&Local);
    let time = model::time_label(stamp, format);
    if matches!(
        Local.from_local_datetime(&local.naive_local()),
        chrono::LocalResult::Ambiguous(_, _)
    ) {
        format!("{time} ({})", local.format("%:z"))
    } else {
        time
    }
}

fn month_ui(
    ui: &mut Ui,
    view: &mut CalendarView,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    today: NaiveDate,
    time_format: TimeFormat,
    expanded: bool,
    height: f32,
) -> Option<CalendarAction> {
    let side_agenda = expanded && ui.available_width() >= 1000.0;
    let mut action = None;
    let mut show_agenda = false;
    widgets::adaptive_panels(
        ui,
        if expanded { 1000.0 } else { f32::INFINITY },
        0.75,
        |ui, grid| {
            if grid {
                let rows = days.len() / 7;
                let row_height = if side_agenda {
                    ((height - 34.0) / rows as f32).clamp(76.0, 150.0)
                } else if ui.available_width() >= 580.0 {
                    92.0
                } else {
                    52.0
                };
                let (clicked, more) =
                    month_grid(ui, selected, days, today, time_format, row_height);
                action = clicked;
                show_agenda = more;
            } else if let Some(day) = days.iter().find(|day| day.date == *selected) {
                if show_agenda && !side_agenda {
                    ui.scroll_to_cursor(Some(egui::Align::Min));
                }
                widgets::title(ui, &locale::date(day.date, "%A, %B %-d"));
                if ui.button(locale::text("Open day view")).clicked() {
                    *view = CalendarView::Day;
                }
                if day.agenda.is_empty() {
                    ui.label(locale::rich("No events on this date.").weak());
                    return;
                }
                let mut draw = |ui: &mut Ui| {
                    for event in &day.agenda {
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 57.0),
                            Sense::hover(),
                        );
                        if ui.is_rect_visible(rect)
                            && event_button(
                                ui,
                                rect,
                                ui.id().with(event.key()),
                                event,
                                time_format,
                                true,
                                true,
                            )
                            .clicked()
                        {
                            action = Some(event.action());
                        }
                    }
                };
                if side_agenda {
                    egui::ScrollArea::vertical()
                        .id_salt(("month-agenda", day.date))
                        .max_height((height - 74.0).max(60.0))
                        .show(ui, draw);
                } else {
                    draw(ui);
                }
            }
        },
    );
    action
}

fn weekday_label(date: NaiveDate, compact: bool) -> String {
    let english = model::DAYS[model::day_index(date)];
    if !compact || locale::rtl() {
        locale::translate(english).to_owned()
    } else {
        date.format("%a").to_string()
    }
}

fn month_grid(
    ui: &mut Ui,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    today: NaiveDate,
    time_format: TimeFormat,
    row_height: f32,
) -> (Option<CalendarAction>, bool) {
    let month = selected.month();
    let rtl = locale::rtl();
    let colors = widgets::colors(ui);
    let border = Stroke::new(1.0_f32, rgb(colors.border));
    let header_height = 29.0;
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(
            ui.available_width(),
            row_height * (days.len() / 7) as f32 + header_height,
        ),
        Sense::hover(),
    );
    let width = area.width() / 7.0;
    let column = |index| {
        let column = index % 7;
        if rtl { 6 - column } else { column }
    };
    for (index, day) in days.iter().take(7).enumerate() {
        let x = area.left() + column(index) as f32 * width;
        let rect = Rect::from_min_size(
            Pos2::new(x + 4.0, area.top()),
            Vec2::new(width - 8.0, header_height),
        );
        text_line(
            ui,
            rect,
            &weekday_label(day.date, width < 104.0),
            12.0,
            rgb(colors.muted),
            rtl,
        );
    }
    let mut action = None;
    let mut more = false;
    for (index, day) in days.iter().enumerate() {
        let x = area.left() + column(index) as f32 * width;
        let y = area.top() + header_height + (index / 7) as f32 * row_height;
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, row_height)).shrink(1.0);
        if !ui.is_rect_visible(rect) {
            continue;
        }
        let is_selected = *selected == day.date;
        let is_today = day.date == today;
        let date = supported(day.date).then(|| day_response(ui, rect, day, *selected, today));
        if date.as_ref().is_some_and(Response::clicked) {
            *selected = day.date;
            if width < 76.0 && !day.agenda.is_empty() {
                more = true;
            }
        }
        let hovered = date.as_ref().is_some_and(Response::hovered);
        let focus = date.as_ref().is_some_and(Response::has_focus);
        ui.painter()
            .rect_filled(rect, 5, date_fill(ui, is_selected, is_today, hovered));
        ui.painter().rect_stroke(
            rect,
            5,
            if focus || is_selected {
                Stroke::new(1.5_f32, rgb(colors.focus))
            } else {
                border
            },
            egui::StrokeKind::Inside,
        );
        let x = if rtl {
            rect.right() - 15.0
        } else {
            rect.left() + 15.0
        };
        let center = Pos2::new(x, y + 15.0);
        if is_today {
            ui.painter()
                .circle_filled(center, 10.5, rgb(colors.primary.fill));
        }
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            day.date.day(),
            FontId::proportional(12.0),
            rgb(if is_today {
                colors.primary.text
            } else if day.date.month() == month {
                colors.text
            } else {
                colors.muted
            }),
        );
        if !supported(day.date) || day.agenda.is_empty() {
            continue;
        }

        if width < 76.0 {
            ui.painter().text(
                Pos2::new(rect.center().x, y + 36.0),
                Align2::CENTER_CENTER,
                day.agenda.len(),
                FontId::proportional(11.0),
                rgb(colors.muted),
            );
            continue;
        }
        let count_x = if rtl {
            rect.left() + 6.0
        } else {
            rect.right() - 6.0
        };
        ui.painter().text(
            Pos2::new(count_x, y + 15.0),
            if rtl {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            day.agenda.len(),
            FontId::proportional(11.0),
            rgb(colors.muted),
        );
        let rows = ((row_height - 30.0) / 22.0) as usize;
        let visible = if day.agenda.len() > rows {
            rows.saturating_sub(1)
        } else {
            day.agenda.len()
        };
        for (n, event) in day.agenda.iter().take(visible).enumerate() {
            let chip = Rect::from_min_size(
                Pos2::new(rect.left() + 3.0, y + 28.0 + n as f32 * 22.0),
                Vec2::new(rect.width() - 6.0, 20.0),
            );
            if event_button(
                ui,
                chip,
                ui.id().with((day.date, event.key())),
                event,
                time_format,
                false,
                false,
            )
            .clicked()
            {
                *selected = day.date;
                action = Some(event.action());
            }
        }
        if day.agenda.len() > visible {
            let chip = Rect::from_min_size(
                Pos2::new(rect.left() + 3.0, y + 28.0 + visible as f32 * 22.0),
                Vec2::new(rect.width() - 6.0, 20.0),
            );
            let label = locale::message("+{} more", &[&(day.agenda.len() - visible)]);
            if ui
                .put(
                    chip,
                    egui::Button::new(locale::text(&label))
                        .small()
                        .wrap_mode(egui::TextWrapMode::Truncate),
                )
                .on_hover_text(locale::text(label))
                .clicked()
            {
                *selected = day.date;
                more = true;
            }
        }
    }
    (action, more)
}

struct Slot {
    event: usize,
    top: f32,
    bottom: f32,
    lane: usize,
}

fn elapsed(start: Timestamp, end: Timestamp, per_hour: f32) -> f32 {
    (model::seconds_between(start, end) / 3600.0) as f32 * per_hour
}

fn layout(events: &[Event<'_>], start: Timestamp, per_hour: f32) -> Vec<Vec<Slot>> {
    let mut groups: Vec<Vec<Slot>> = Vec::new();
    let mut lane_ends = Vec::new();
    let mut group_end = -1.0_f32;
    for (event, entry) in events.iter().enumerate() {
        let top = elapsed(start, entry.start, per_hour);
        let bottom = elapsed(start, entry.end, per_hour).max(top + 18.0);
        if top >= group_end {
            groups.push(Vec::new());
            lane_ends.clear();
            group_end = -1.0;
        }
        let lane = if let Some(lane) = lane_ends.iter().position(|&end| end <= top) {
            lane_ends[lane] = bottom;
            lane
        } else {
            lane_ends.push(bottom);
            lane_ends.len() - 1
        };
        group_end = group_end.max(bottom);
        groups
            .last_mut()
            .expect("each slot belongs to a group")
            .push(Slot {
                event,
                top,
                bottom,
                lane,
            });
    }
    groups
}

fn timeline(
    ui: &mut Ui,
    calendar: &mut CalendarState,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    today: NaiveDate,
    now: Timestamp,
    format: TimeFormat,
    height: f32,
) -> Option<CalendarAction> {
    let first = days.first()?.date;
    let view = calendar.view;
    let week = view == CalendarView::Week;
    let wide = calendar.expanded;
    let ruler = if format == TimeFormat::Hours12 {
        79.0
    } else {
        62.0
    };
    let available = ui.available_width();
    let width = if week {
        available.max(ruler + 7.0 * 115.0)
    } else {
        available
    };
    let day_width = (width - ruler) / days.len() as f32;
    let per_hour = if wide { 70.0 } else { 60.0 };
    let header_height = if week { 41.0 } else { 0.0 };
    let narrow_week = week && width > available;
    let height = (height - header_height - if narrow_week { 12.0 } else { 0.0 }).max(80.0);
    let selected_day = days.iter().find(|day| day.date == *selected)?;
    let jump_now = std::mem::take(&mut calendar.jump_to_now);
    let has_today = days.iter().any(|day| day.date == today);
    if has_today {
        ui.ctx().request_repaint_after(Duration::from_secs(15));
    }
    let offset = if jump_now && has_today {
        let day = days.iter().find(|day| day.date == today)?;
        (elapsed(day.start, now, per_hour) - per_hour).max(0.0)
    } else if let Some((previous_view, previous_first, offset)) = calendar.timeline_position
        && previous_view == view
        && previous_first == first
    {
        // Store hours so expanding the view keeps roughly the same time in sight.
        offset * per_hour
    } else {
        let first_event = selected_day
            .spans
            .first()
            .map(|event| elapsed(selected_day.start, event.start, per_hour));
        let anchor = first_event
            .or_else(|| {
                days.iter()
                    .filter_map(|day| {
                        day.spans
                            .first()
                            .map(|event| elapsed(day.start, event.start, per_hour))
                    })
                    .min_by(f32::total_cmp)
            })
            .unwrap_or_else(|| {
                if selected_day.date == today {
                    elapsed(selected_day.start, now, per_hour)
                } else {
                    8.0 * per_hour
                }
            });
        (anchor - per_hour).max(0.0)
    };

    let active_date = *selected;
    let mut draw = |ui: &mut Ui| {
        ui.set_width(width);
        if week {
            timeline_header(
                ui,
                selected,
                days,
                today,
                width,
                ruler,
                day_width,
                header_height,
            );
        }
        let scroll = egui::ScrollArea::vertical()
            .id_salt(("calendar-timeline", view))
            .max_height(height)
            .auto_shrink([false, false])
            .vertical_scroll_offset(offset)
            .show(ui, |ui| {
                timeline_grid(
                    ui,
                    selected,
                    days,
                    now,
                    TimelineScale {
                        width,
                        ruler,
                        day_width,
                        per_hour,
                        format,
                        expanded: wide,
                        column_times: narrow_week,
                    },
                )
            });
        calendar.timeline_position = Some((view, first, scroll.state.offset.y / per_hour));
        scroll.inner
    };
    if !narrow_week {
        return draw(ui);
    }
    let index = days
        .iter()
        .position(|day| day.date == active_date)
        .unwrap_or(0);
    let index = if locale::rtl() { 6 - index } else { index };
    let horizontal = calendar
        .week_position
        .filter(|&(visible, _)| visible == active_date && !jump_now)
        .map_or_else(
            || (index as f32 * day_width - day_width).max(0.0),
            |(_, x)| x,
        );
    let scroll = egui::ScrollArea::horizontal()
        .id_salt("calendar-week-days")
        .auto_shrink([false, true])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .horizontal_scroll_offset(horizontal)
        .show(ui, draw);
    calendar.week_position = Some((*selected, scroll.state.offset.x));
    scroll.inner
}

fn day_left(left: f32, ruler: f32, day_width: f32, index: usize, count: usize) -> f32 {
    if locale::rtl() {
        left + (count - 1 - index) as f32 * day_width
    } else {
        left + ruler + index as f32 * day_width
    }
}

fn timeline_header(
    ui: &mut Ui,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    today: NaiveDate,
    width: f32,
    ruler: f32,
    day_width: f32,
    height: f32,
) {
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let colors = widgets::colors(ui);
    for (index, day) in days.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(
                day_left(area.left(), ruler, day_width, index, days.len()),
                area.top(),
            ),
            Vec2::new(day_width, height),
        )
        .shrink(1.0);
        if !ui.is_rect_visible(rect) || !supported(day.date) {
            continue;
        }
        let response = day_response(ui, rect, day, *selected, today);
        if response.clicked() {
            *selected = day.date;
        }
        ui.painter().rect_filled(
            rect,
            5,
            date_fill(
                ui,
                day.date == *selected,
                day.date == today,
                response.hovered(),
            ),
        );
        if day.date == today || response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                5,
                Stroke::new(1.5_f32, rgb(colors.focus)),
                egui::StrokeKind::Inside,
            );
        }
        let text = format!("{} {}", weekday_label(day.date, true), day.date.day());
        let clock_change = (day.end - day.start).num_seconds() != 86_400;
        let day_y = rect.center() - Vec2::new(0.0, if clock_change { 7.0 } else { 0.0 });
        ui.painter().text(
            day_y,
            Align2::CENTER_CENTER,
            locale::user_text(text),
            FontId::proportional(13.0),
            rgb(colors.text),
        );
        if clock_change {
            ui.painter().text(
                rect.center() + Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                locale::text("Clock change"),
                FontId::proportional(10.0),
                rgb(colors.muted),
            );
        }
    }
}

struct TimelineScale {
    width: f32,
    ruler: f32,
    day_width: f32,
    per_hour: f32,
    format: TimeFormat,
    expanded: bool,
    column_times: bool,
}

fn timeline_grid(
    ui: &mut Ui,
    selected: &mut NaiveDate,
    days: &[CalendarDay<'_>],
    now: Timestamp,
    scale: TimelineScale,
) -> Option<CalendarAction> {
    let TimelineScale {
        width,
        ruler,
        day_width,
        per_hour,
        format,
        expanded,
        column_times,
    } = scale;
    let today = now.date_naive();
    let colors = widgets::colors(ui);
    let grid_line = Stroke::new(1.0_f32, rgb(colors.border));
    let week = days.len() > 1;
    let rtl = locale::rtl();
    let total_height = days
        .iter()
        .map(|day| elapsed(day.start, day.end, per_hour))
        .fold(per_hour, f32::max);
    let (area, _) = ui.allocate_exact_size(Vec2::new(width, total_height + 21.0), Sense::hover());
    let painter = ui.painter().clone();
    painter.rect_filled(area, 5, rgb(colors.background));
    let ruler_x = if rtl {
        area.right() - 8.0
    } else {
        area.left() + 8.0
    };
    let align = if rtl {
        Align2::RIGHT_TOP
    } else {
        Align2::LEFT_TOP
    };
    let top = area.top() + 3.0;
    if week {
        for hour in 0..24 {
            let y = top + hour as f32 * per_hour;
            if !ui.clip_rect().y_range().contains(y + 8.0) {
                continue;
            }
            let label = clock_hour(hour, format);
            painter.text(
                Pos2::new(ruler_x, y + 4.0),
                align,
                locale::user_text(label),
                FontId::proportional(12.0),
                rgb(colors.muted),
            );
        }
    }

    let mut action = None;
    for (index, day) in days.iter().enumerate() {
        let left = day_left(area.left(), ruler, day_width, index, days.len());
        let day_height = elapsed(day.start, day.end, per_hour);
        let col = Rect::from_min_size(
            Pos2::new(left, top),
            Vec2::new(day_width, day_height + 18.0),
        );
        if !ui.is_rect_visible(col) {
            continue;
        }
        let hours = day_height / per_hour;
        let offset_day = (hours - 24.0).abs() > 0.01;
        let date = locale::date(day.date, "%A %-d %B");
        let column_fill = if day.date == *selected && week {
            colors.field
        } else {
            colors.surface
        };
        painter.rect_filled(
            Rect::from_min_size(col.min, Vec2::new(day_width, day_height)),
            0,
            rgb(column_fill),
        );
        painter.line_segment([col.left_top(), col.left_bottom()], grid_line);
        for hour in 0..hours.ceil() as i64 {
            let stamp = (day.start + chrono::Duration::hours(hour))
                .with_timezone(&Local)
                .fixed_offset();
            let y = top + hour as f32 * per_hour;
            let row = Rect::from_min_max(
                Pos2::new(left, y),
                Pos2::new(left + day_width, (y + per_hour).min(top + day_height)),
            );
            if !ui.is_rect_visible(row) {
                continue;
            }
            painter.line_segment([row.left_top(), row.right_top()], grid_line);
            let time = model::time_label(stamp, format);
            if !week {
                painter.text(
                    Pos2::new(ruler_x, y + 4.0),
                    align,
                    locale::user_text(&time),
                    FontId::proportional(12.0),
                    rgb(colors.muted),
                );
                if offset_day && detailed_time(stamp, format) != time {
                    painter.text(
                        Pos2::new(ruler_x, y + 21.0),
                        align,
                        stamp.format("%:z"),
                        FontId::proportional(10.0),
                        rgb(colors.muted),
                    );
                }
            }
            if supported(day.date) && stamp < now {
                let hit = ui.interact(
                    row,
                    ui.id().with(("calendar-hour", day.date, hour)),
                    Sense::click(),
                );
                let label = locale::message("Log study time at {}", &[&format!("{date} · {time}")]);
                hit.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &label)
                });
                if hit.hovered() {
                    painter.rect_filled(row.shrink(1.0), 4, rgb(colors.control.hover));
                    let label = locale::translate("Log study time");
                    text_line(
                        ui,
                        row.shrink2(Vec2::new(7.0, 0.0)),
                        label,
                        12.0,
                        rgb(colors.text),
                        rtl,
                    );
                }
                if hit.has_focus() {
                    painter.rect_stroke(
                        row,
                        4,
                        Stroke::new(2.0_f32, rgb(colors.focus)),
                        egui::StrokeKind::Inside,
                    );
                }
                let tooltip = if offset_day {
                    format!("{label} ({})", stamp.format("%:z"))
                } else {
                    label
                };
                if hit
                    .on_hover_text(locale::user_text(tooltip))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *selected = day.date;
                    action = Some(CalendarAction::Log(stamp));
                }
            }
            if week && (offset_day || column_times) {
                let x = if rtl {
                    row.right() - 5.0
                } else {
                    row.left() + 5.0
                };
                painter.text(
                    Pos2::new(x, row.top() + 4.0),
                    align,
                    locale::user_text(time),
                    FontId::proportional(10.0),
                    rgb(colors.muted),
                );
            }
        }
        for group in layout(&day.spans, day.start, per_hour) {
            let lanes = group.iter().map(|slot| slot.lane).max().unwrap_or_default() + 1;
            let lane_width = (day_width - 4.0) / lanes as f32;
            for slot in group {
                let event = &day.spans[slot.event];
                let lane = if rtl {
                    lanes - 1 - slot.lane
                } else {
                    slot.lane
                };
                let block = Rect::from_min_size(
                    Pos2::new(left + 2.0 + lane as f32 * lane_width, top + slot.top),
                    Vec2::new((lane_width - 2.0).max(1.0), slot.bottom - slot.top - 1.0),
                );
                if ui.is_rect_visible(block)
                    && event_button(
                        ui,
                        block,
                        ui.id().with((day.date, event.key(), slot.event)),
                        event,
                        format,
                        expanded,
                        !week || lane_width > 160.0,
                    )
                    .clicked()
                {
                    *selected = day.date;
                    action = Some(event.action());
                }
            }
        }
        if day.date == today {
            let y = top + elapsed(day.start, now, per_hour);
            let edge = if rtl { col.right() } else { col.left() };
            painter.line_segment(
                [Pos2::new(col.left(), y), Pos2::new(col.right(), y)],
                Stroke::new(1.5_f32, rgb(colors.error)),
            );
            painter.circle_filled(Pos2::new(edge, y), 3.0, rgb(colors.error));
            if !week {
                let label = locale::user_text(model::time_label(now, format));
                let position = Pos2::new(ruler_x, y);
                let align = if rtl {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::LEFT_CENTER
                };
                let galley =
                    painter.layout_no_wrap(label, FontId::proportional(11.0), rgb(colors.error));
                let rect = align.anchor_size(position, galley.size());
                painter.rect_filled(rect.expand(2.0), 3, rgb(colors.background));
                painter.galley(rect.min, galley, rgb(colors.error));
            }
        }
    }
    action
}

fn clock_hour(hour: u32, format: TimeFormat) -> String {
    match format {
        TimeFormat::Hours24 => format!("{hour:02}:00"),
        TimeFormat::Hours12 => {
            let value = (hour + 11) % 12 + 1;
            let period = match (locale::rtl(), hour < 12) {
                (true, true) => "ص",
                (true, false) => "م",
                (false, true) => "AM",
                (false, false) => "PM",
            };
            format!("{value:02}:00 {period}")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::model::{ActiveSpan, StudyBreak};

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn periods_respect_the_first_weekday_and_leap_days() {
        let first = date(2025, 3, 1);
        let month = CalendarView::Month.dates(first, 0);
        assert_eq!(month.len(), 42);
        assert_eq!(month[0], date(2025, 2, 24));
        assert_eq!(month[41], date(2025, 4, 6));
        assert_eq!(CalendarView::Week.dates(first, 6)[0], date(2025, 2, 23));
        assert_eq!(
            CalendarView::Month.shift(date(2024, 1, 31), 1),
            Some(date(2024, 2, 29))
        );
        assert_eq!(CalendarView::Day.shift(date(1900, 1, 1), -1), None);
    }

    #[test]
    fn range_splits_active_spans_at_midnight_and_counts_each_session_once() {
        let before = date(2025, 6, 12);
        let after = model::add_days(before, 1);
        let midnight = model::day_start(after);
        let minutes = chrono::Duration::minutes;
        let subject = Id::new_v4();
        let session_id = Id::new_v4();
        let data = Data {
            pillars: vec![Pillar {
                id: subject,
                name: "Architecture".into(),
                description: String::new(),
                color: 0,
                custom_color: None,
                folder: String::new(),
                archived: false,
            }],
            sessions: vec![Session {
                id: session_id,
                pillar_id: subject,
                start: midnight - minutes(45),
                end: midnight + minutes(15),
                intention: "Cache project".into(),
                task_id: None,
                task_title: String::new(),
                source: String::new(),
                spans: vec![
                    ActiveSpan {
                        start: midnight - minutes(45),
                        end: midnight - minutes(30),
                        seconds: 900.0,
                    },
                    ActiveSpan {
                        start: midnight - minutes(15),
                        end: midnight + minutes(15),
                        seconds: 1800.0,
                    },
                ],
            }],
            breaks: vec![StudyBreak {
                id: Id::new_v4(),
                start: midnight - minutes(27),
                end: midnight - minutes(20),
            }],
            ..Default::default()
        };
        let days = events(&data, vec![before, after], &HashSet::new(), "", true);
        assert_eq!(days[0].spans.len(), 3);
        assert_eq!(days[0].agenda.len(), 2);
        assert_eq!(days[1].spans[0].start, midnight);
        assert_eq!(days[0].spans.last().unwrap().end, midnight);
        assert_eq!(days[1].agenda[0].id, session_id);
        let searched = events(
            &data,
            vec![before, after],
            &HashSet::from([subject]),
            "cache 2025-06-13",
            false,
        );
        assert!(
            searched
                .iter()
                .all(|day| day.agenda.len() == 1 && day.sessions.len() == 1)
        );
        let filtered = events(
            &data,
            vec![before, after],
            &HashSet::from([Id::new_v4()]),
            "",
            false,
        );
        assert!(filtered.iter().all(|day| day.spans.is_empty()));
    }

    #[test]
    fn overlapping_events_use_distinct_lanes_and_repeated_hours_stay_distinct() {
        let timestamp = |s| Timestamp::parse_from_rfc3339(s).unwrap();
        let start = timestamp("2025-10-26T00:00:00+02:00");
        let event = |from, to| Event {
            id: Id::new_v4(),
            kind: EventKind::Break,
            start: timestamp(from),
            end: timestamp(to),
        };
        let entries = [
            event("2025-10-26T01:30:00+02:00", "2025-10-26T02:30:00+02:00"),
            event("2025-10-26T02:00:00+02:00", "2025-10-26T02:30:00+02:00"),
            event("2025-10-26T02:00:00+01:00", "2025-10-26T02:30:00+01:00"),
            event("2025-10-26T23:59:00+01:00", "2025-10-27T00:00:00+01:00"),
        ];
        let groups = layout(&entries, start, 60.0);
        assert_eq!(groups.len(), 3);
        assert_eq!((groups[0][0].lane, groups[0][1].lane), (0, 1));
        assert_eq!(groups[1][0].top, 180.0);
        assert_eq!(groups[2][0].top, 1499.0);
    }
}
