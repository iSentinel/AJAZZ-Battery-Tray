//! The program window: devices, their charge and every setting.
//!
//! It runs as a process of its own (see [`super::window_host`]), draws
//! what the tray sent and sends back the id of what was clicked.

use super::language_of;
use super::pages::{Item, Page, Row};
use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::BatteryState;
use ajazz_tray::bluetooth::LINE_START;
use ajazz_tray::icon::{badge_style, render, IconColor, SIZE};
use ajazz_tray::names::{cleaned, split_line, Names, MAX_LENGTH};
use ajazz_tray::own_choice::OwnChoice;
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, with_number, Language, Text, COLOR_TEXTS};
use ajazz_tray::view::{describe_state, Badge};
use ajazz_tray::window_link::{Snapshot, TO_FRONT};
use eframe::egui;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

/// Size of the window when it opens, in points.
const START_SIZE: [f32; 2] = [560.0, 640.0];
/// The smallest size at which everything can be read.
const LEAST_SIZE: [f32; 2] = [420.0, 320.0];
/// Space between groups of lines.
const GAP: f32 = 10.0;

/// Width of the list with reading intervals, in points.
const LIST_WIDTH: f32 = 260.0;
/// The own reading intervals to choose from, in seconds.
const OWN_INTERVALS: [u32; 6] = [60, 120, 300, 600, 1800, 3600];

/// The latest block from the tray; `None` until the first one.
type Latest = Arc<Mutex<Option<Snapshot>>>;

/// Read blocks from the tray until it closes the pipe; then close the
/// window, because nobody would answer a click any more.
fn follow_tray(input: impl BufRead, latest: &Latest, window: &egui::Context) {
    let mut block = String::new();
    for line in input.lines().map_while(Result::ok) {
        block += &line;
        block.push('\n');
        if !line.is_empty() {
            continue;
        }
        if block == TO_FRONT {
            window.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            window.send_viewport_cmd(egui::ViewportCommand::Focus);
        } else if let Ok(mut latest) = latest.lock() {
            *latest = Some(Snapshot::parse(&block));
        }
        block.clear();
        window.request_repaint();
    }
    window.send_viewport_cmd(egui::ViewportCommand::Close);
}

/// Tell the tray what was clicked or which name was given.
fn send_line(id: &str) {
    let mut output = std::io::stdout();
    // Without the tray the window is about to close anyway.
    let _ = writeln!(output, "{id}").and_then(|()| output.flush());
}

/// The bar and its color for a device; an empty gray bar without a value.
fn charge(state: BatteryState, fine: IconColor) -> (f32, egui::Color32) {
    let (badge, percent) = match state {
        BatteryState::Fresh { percent } => (Badge::Fresh(percent), percent),
        BatteryState::Cached { percent } => (Badge::Cached(percent), percent),
        BatteryState::Unknown | BatteryState::Disconnected => (Badge::Unknown, 0),
    };
    let (_, [red, green, blue]) = badge_style(badge, fine);
    let color = egui::Color32::from_rgb(red, green, blue);
    (f32::from(percent) / 100.0, color)
}

/// Draw every device with its charge, then the notes.
fn draw_devices(ui: &mut egui::Ui, now: &Snapshot, language: Language) {
    for (name, state) in &now.devices {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(name).strong());
            let (part, color) = charge(*state, now.settings.icon_color);
            ui.add(
                egui::ProgressBar::new(part)
                    .fill(color)
                    .desired_height(12.0),
            );
            ui.label(describe_state(*state, language));
        });
    }
    for note in &now.notes {
        ui.label(note);
    }
}

/// Draw a heading.
fn draw_title(ui: &mut egui::Ui, title: &str) {
    ui.add_space(GAP);
    ui.label(egui::RichText::new(title).strong().size(16.0));
}

/// Draw one line. Returns the item when it was clicked.
fn draw_row(ui: &mut egui::Ui, row: Row) -> Option<Item> {
    let (response, item) = match row {
        Row::Title(title) => {
            draw_title(ui, title);
            return None;
        }
        // The mark changes when the tray sends the new state, so the
        // window never shows a choice the tray did not take.
        Row::Switch(item) => {
            let mut on = item.on;
            (ui.checkbox(&mut on, &item.label), item)
        }
        Row::Pick(item) => (ui.radio(item.on, &item.label), item),
        Row::Button(item) => (ui.button(&item.label), item),
    };
    response.clicked().then_some(item)
}

/// Draw a switch that is `on` now. Returns true when it was clicked.
/// The mark changes when the tray sends the new state.
fn draw_switch(ui: &mut egui::Ui, mut on: bool, label: &str) -> bool {
    ui.checkbox(&mut on, label).clicked()
}

/// Draw the switch for `device` on the tray icon. Returns a new choice.
fn draw_on_icon(
    ui: &mut egui::Ui,
    device: &str,
    own: &Names,
    language: Language,
) -> Option<OwnChoice> {
    let on = !own.off_icon().contains(device);
    let clicked = draw_switch(ui, on, text(language, Text::OnIcon));
    clicked.then_some(OwnChoice::OnIcon(!on))
}

/// Draw the own notification levels: a switch, and the levels when it is
/// on. They start as the levels of the program, `usual`.
fn draw_levels(
    ui: &mut egui::Ui,
    own: Option<Thresholds>,
    (usual, language): (Thresholds, Language),
) -> Option<OwnChoice> {
    let clicked = draw_switch(ui, own.is_some(), text(language, Text::OwnLevels));
    let Some(levels) = own else {
        return clicked.then_some(OwnChoice::Alerts(Some(usual)));
    };
    let mut chosen = clicked.then_some(OwnChoice::Alerts(None));
    ui.horizontal(|ui| {
        ui.add_space(2.0 * GAP);
        for limit in Thresholds::LIMITS {
            let on = levels.is_enabled(limit);
            if draw_switch(ui, on, &format!("{limit}%")) {
                chosen = Some(OwnChoice::Alerts(Some(levels.with(limit, !on))));
            }
        }
    });
    chosen
}

/// Draw a list to choose one of `all` from; `chosen` is marked. Returns
/// the entry that was clicked.
fn draw_list<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    chosen: T,
    (mut all, label): (impl Iterator<Item = T>, impl Fn(T) -> String),
) -> Option<T> {
    let list = egui::ComboBox::from_id_salt(id)
        .selected_text(label(chosen))
        .width(LIST_WIDTH);
    let opened = list.show_ui(ui, |ui| {
        all.find(|entry| {
            let line = ui.selectable_label(chosen == *entry, label(*entry));
            line.clicked()
        })
    });
    opened.inner.flatten()
}

/// Draw the list with the own reading intervals. Only longer ones than
/// `usual` are offered, because a device is never read more often than
/// the program reads.
fn draw_interval(
    ui: &mut egui::Ui,
    own: Option<u32>,
    (usual, language): (u32, Language),
) -> Option<OwnChoice> {
    let label = |own: Option<u32>| match own {
        Some(seconds) => with_number(language, Text::ReadEvery, seconds),
        None => text(language, Text::UsualInterval).to_owned(),
    };
    let longer = OWN_INTERVALS.into_iter().filter(|seconds| *seconds > usual);
    let all = std::iter::once(None).chain(longer.map(Some));
    draw_list(ui, "interval", own, (all, label)).map(OwnChoice::Interval)
}

/// Draw the list with the icon colors for one device.
fn draw_color(ui: &mut egui::Ui, own: Option<IconColor>, language: Language) -> Option<OwnChoice> {
    let known = || IconColor::ALL.into_iter().map(|(color, _, _)| color);
    let label = |own: Option<IconColor>| {
        let mut named = known().zip(COLOR_TEXTS);
        let found = named.find(|(color, _)| Some(*color) == own);
        let name = found.map_or(Text::UsualColor, |(_, name)| name);
        let title = text(language, Text::ColorMenu);
        format!("{title}: {}", text(language, name))
    };
    let all = std::iter::once(None).chain(known().map(Some));
    draw_list(ui, "color", own, (all, label)).map(OwnChoice::Color)
}

/// Draw what the program does for `device` when it reads it: warnings
/// and the interval. Returns a new choice.
fn draw_reading(
    ui: &mut egui::Ui,
    device: &str,
    own: &Names,
    settings: Settings,
) -> Option<OwnChoice> {
    let language = language_of(settings);
    let levels = own.alerts().get(device).copied();
    let levels = draw_levels(ui, levels, (settings.alerts, language));
    // Without the notification of the program there is nothing to turn
    // off for one device.
    let mut unplug = None;
    if settings.unplug_alert {
        let on = !own.quiet_unplug().contains(device);
        let clicked = draw_switch(ui, on, text(language, Text::NotifyUnplugged));
        unplug = clicked.then_some(OwnChoice::UnplugAlert(!on));
    }
    let interval = own.intervals().get(device).copied();
    let interval = draw_interval(ui, interval, (settings.interval, language));
    levels.or(unplug).or(interval)
}

/// Draw every choice for `device` except its name. Returns a new choice.
fn draw_own(ui: &mut egui::Ui, device: &str, own: &Names, settings: Settings) -> Option<OwnChoice> {
    let language = language_of(settings);
    let on_icon = draw_on_icon(ui, device, own, language);
    let color = own.colors().get(device).copied();
    let color = draw_color(ui, color, language);
    // The system reads Bluetooth devices, so there is nothing to choose
    // about reading them.
    let is_read_here = !device.starts_with(LINE_START);
    let reading = is_read_here.then(|| draw_reading(ui, device, own, settings));
    on_icon.or(color).or(reading.flatten())
}

/// What the window remembers.
struct Window {
    latest: Latest,
    page: Page,
    /// Names being typed, or sent and not yet back from the tray, by
    /// device.
    typed: BTreeMap<String, TypedName>,
}

/// A device name as it stands in its field.
struct TypedName {
    name: String,
    /// The tray was told. Leaving a field is reported twice in a row, so
    /// this keeps the name from being sent twice.
    sent: bool,
}

impl Window {
    /// Draw the row with the names of the pages.
    fn draw_tabs(&mut self, ui: &mut egui::Ui, language: Language) {
        ui.add_space(GAP / 2.0);
        ui.horizontal(|ui| {
            for page in Page::ALL {
                let title = egui::RichText::new(text(language, page.title())).size(17.0);
                ui.selectable_value(&mut self.page, page, title);
            }
        });
        ui.add_space(GAP / 2.0);
    }

    /// Draw the choices that belong to one device each.
    fn draw_each_device(&mut self, ui: &mut egui::Ui, now: &Snapshot, language: Language) {
        if now.own_lines.is_empty() {
            return;
        }
        draw_title(ui, text(language, Text::EachDeviceTitle));
        for line in &now.own_lines {
            let Some((device, _)) = split_line(line) else {
                continue;
            };
            let own = Names::parse(line);
            ui.label(device);
            self.draw_name(ui, (device, own.own(device)), language);
            let choices = ui.push_id(device, |ui| draw_own(ui, device, &own, now.settings));
            if let Some(choice) = choices.inner {
                send_line(&choice.to_line(device));
            }
            ui.add_space(GAP);
        }
    }

    /// Draw the field for the own name of a device. The name is sent
    /// when the field is left, for example with Enter.
    fn draw_name(&mut self, ui: &mut egui::Ui, named: (&str, &str), language: Language) {
        let (device, own) = named;
        if self
            .typed
            .get(device)
            .is_some_and(|typed| typed.name == own)
        {
            self.typed.remove(device);
        }
        let typed = self.typed.get(device);
        let mut name = typed.map_or(own, |typed| &typed.name).to_owned();
        let field = egui::TextEdit::singleline(&mut name)
            .id_salt(device)
            .char_limit(MAX_LENGTH)
            .hint_text(text(language, Text::NameHint));
        let field = ui.add(field);
        if field.changed() {
            let typed = TypedName { name, sent: false };
            self.typed.insert(device.to_owned(), typed);
        }
        let typed = self.typed.get_mut(device).filter(|typed| !typed.sent);
        if let Some(typed) = typed.filter(|_| field.lost_focus()) {
            typed.name = cleaned(&typed.name);
            typed.sent = true;
            send_line(&OwnChoice::Name(typed.name.clone()).to_line(device));
        }
    }

    /// Draw the open page. Returns the item that was clicked.
    fn draw_page(&mut self, ui: &mut egui::Ui, now: &Snapshot, language: Language) -> Option<Item> {
        // Room for the scroll bar.
        ui.set_width(ui.available_width() - GAP);
        if self.page == Page::Battery {
            draw_devices(ui, now, language);
            ui.add_space(GAP);
        }
        let mut clicked = None;
        for row in self.page.rows(now) {
            clicked = draw_row(ui, row).or(clicked);
        }
        if self.page == Page::Battery {
            self.draw_each_device(ui, now, language);
        }
        if self.page == Page::Program {
            ui.add_space(GAP);
            let version = env!("CARGO_PKG_VERSION");
            let experiment = text(language, Text::Experiment);
            ui.weak(format!("ajazz-tray {version} ({experiment})"));
        }
        clicked
    }
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let latest = self.latest.lock().ok().and_then(|latest| latest.clone());
        // Empty until the first block arrives, a moment after the start.
        let Some(now) = latest else {
            return;
        };
        let language = language_of(now.settings);
        egui::Panel::top("pages").show(ui, |ui| self.draw_tabs(ui, language));
        egui::CentralPanel::default().show(ui, |ui| {
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink(false)
                .id_salt(self.page.title() as usize);
            let clicked = scroll.show(ui, |ui| self.draw_page(ui, &now, language));
            if let Some(item) = clicked.inner {
                send_line(&item.id);
            }
        });
    }
}

/// Larger letters and more space than usual, for easy reading.
fn set_look(window: &egui::Context) {
    window.all_styles_mut(|style| {
        for (kind, font) in &mut style.text_styles {
            if matches!(kind, egui::TextStyle::Body | egui::TextStyle::Button) {
                font.size = 14.5;
            }
        }
        let colors = &mut style.visuals;
        let shade = if colors.dark_mode { 200 } else { 50 };
        colors.widgets.noninteractive.fg_stroke.color = egui::Color32::from_gray(shade);
        // An outline, so an empty box is easy to see.
        let outline = egui::Stroke::new(1.0, egui::Color32::from_gray(120));
        colors.widgets.inactive.bg_stroke = outline;
        style.spacing.item_spacing = egui::vec2(8.0, 7.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
    });
}

/// Open the window and run it until it is closed. Returns false when
/// this system cannot show it.
pub(crate) fn run() -> bool {
    let side = u32::try_from(SIZE).unwrap_or_default();
    let icon = egui::IconData {
        rgba: render(Badge::Fresh(100), IconColor::Green),
        width: side,
        height: side,
    };
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size(START_SIZE)
        .with_min_inner_size(LEAST_SIZE)
        .with_icon(icon);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let title = text(Language::English, Text::ProgramName);
    let opened = eframe::run_native(
        title,
        options,
        Box::new(|creation| {
            let window = creation.egui_ctx.clone();
            set_look(&window);
            let latest = Latest::default();
            let shared = Arc::clone(&latest);
            std::thread::spawn(move || follow_tray(std::io::stdin().lock(), &shared, &window));
            let page = Page::Battery;
            let typed = BTreeMap::new();
            Ok(Box::new(Window {
                latest,
                page,
                typed,
            }))
        }),
    );
    opened.is_ok()
}
