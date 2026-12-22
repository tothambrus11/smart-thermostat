//! The content of the list menus: which rows each page has, what they
//! show and what they do.

use crate::format::{self, Text};
use crate::icons;
use crate::lang::Strings;
use crate::model::{ClockHealth, Model, SensorHealth};
use thermo_core::schedule::MAX_INTERVALS;
use thermo_core::settings::{
    BRIGHTNESS_LEVELS, HYSTERESIS_MAX, HYSTERESIS_MIN, SENSOR_OFFSET_LIMIT, SETPOINT_MAX,
    SETPOINT_MIN,
};
use thermo_core::{DimTimeout, IntervalKind, Language, Repeat, Temperature, WeekdaySet};
use thermo_gfx::image::Image;

/// The firmware version shown on the information page.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A list page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    Schedule,
    /// One interval, by position in the schedule.
    Interval(usize),
    Display,
    Heating,
    Security,
    Info,
}

/// A value edited in place by turning the knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    DefaultTemperature,
    Brightness,
    DimTimeout,
    Hysteresis,
    SensorOffset,
    IntervalTemperature(usize),
    IntervalRepeat(usize),
    Language,
}

/// A switch flipped by pressing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggle {
    IntervalEnabled(usize),
    Lock,
}

/// Read-only rows of the information page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Info {
    Version,
    Uptime,
    Room,
    Sensor,
    Clock,
    Storage,
    Relay,
    Cycles,
    HeatingTime,
}

/// One row of a list page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Back,
    Link(Page),
    Field(Field),
    Toggle(Toggle),
    /// An interval in the schedule list.
    Interval(usize),
    AddInterval,
    Days(usize),
    Start(usize),
    End(usize),
    MoveUp(usize),
    MoveDown(usize),
    Delete(usize),
    SetClock,
    ChangePin,
    ResetPin,
    FactoryReset,
    Info(Info),
}

/// The most rows a page can have (the schedule: back, every interval, add).
pub const MAX_ITEMS: usize = MAX_INTERVALS + 2;

/// The rows of a page.
#[derive(Clone, Copy, Debug)]
pub struct Items {
    items: [Item; MAX_ITEMS],
    len: usize,
}

impl Items {
    fn new() -> Items {
        Items {
            items: [Item::Back; MAX_ITEMS],
            len: 0,
        }
    }

    fn push(&mut self, item: Item) {
        if self.len < MAX_ITEMS {
            self.items[self.len] = item;
            self.len += 1;
        }
    }

    pub fn as_slice(&self) -> &[Item] {
        &self.items[..self.len]
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn get(&self, index: usize) -> Option<Item> {
        self.as_slice().get(index).copied()
    }
}

impl Page {
    pub fn title(self, model: &Model) -> Text {
        let s = model.strings();
        match self {
            Page::Interval(i) => match model.thermostat.schedule().get(i) {
                Some(interval) if interval.is_night() => format::text(s.night),
                _ => s.numbered(s.interval, i as u64 + 1),
            },
            page => format::text(page.name(s)),
        }
    }

    /// The page's name, on the row that opens it.
    pub fn name(self, s: &Strings) -> &'static str {
        match self {
            Page::Main => s.menu,
            Page::Schedule => s.schedule,
            Page::Interval(_) => s.interval,
            Page::Display => s.display,
            Page::Heating => s.heating,
            Page::Security => s.security,
            Page::Info => s.information,
        }
    }

    /// The rows of this page as the model is now.
    pub fn items(self, model: &Model) -> Items {
        let mut items = Items::new();
        items.push(Item::Back);
        match self {
            Page::Main => {
                items.push(Item::Link(Page::Schedule));
                items.push(Item::Field(Field::DefaultTemperature));
                items.push(Item::SetClock);
                items.push(Item::Link(Page::Display));
                items.push(Item::Link(Page::Heating));
                items.push(Item::Link(Page::Security));
                items.push(Item::Field(Field::Language));
                items.push(Item::Link(Page::Info));
                items.push(Item::FactoryReset);
            }
            Page::Schedule => {
                for i in 0..model.thermostat.schedule().len() {
                    items.push(Item::Interval(i));
                }
                if !model.thermostat.schedule().is_full() {
                    items.push(Item::AddInterval);
                }
            }
            Page::Interval(i) => {
                let schedule = model.thermostat.schedule();
                if let Some(interval) = schedule.get(i) {
                    items.push(Item::Toggle(Toggle::IntervalEnabled(i)));
                    items.push(Item::Field(Field::IntervalTemperature(i)));
                    if !interval.is_night() {
                        items.push(Item::Field(Field::IntervalRepeat(i)));
                    }
                    if interval.repeat == Repeat::Weekly {
                        items.push(Item::Days(i));
                    }
                    items.push(Item::Start(i));
                    items.push(Item::End(i));
                    if i > 0 {
                        items.push(Item::MoveUp(i));
                    }
                    if i + 1 < schedule.len() {
                        items.push(Item::MoveDown(i));
                    }
                    if !interval.is_night() {
                        items.push(Item::Delete(i));
                    }
                }
            }
            Page::Display => {
                items.push(Item::Field(Field::Brightness));
                items.push(Item::Field(Field::DimTimeout));
            }
            Page::Heating => {
                items.push(Item::Field(Field::Hysteresis));
                items.push(Item::Field(Field::SensorOffset));
            }
            Page::Security => {
                items.push(Item::Toggle(Toggle::Lock));
                if model.thermostat.settings().lock_enabled {
                    items.push(Item::ChangePin);
                    items.push(Item::ResetPin);
                }
            }
            Page::Info => {
                for info in [
                    Info::Version,
                    Info::Uptime,
                    Info::Room,
                    Info::Sensor,
                    Info::Clock,
                    Info::Storage,
                    Info::Relay,
                    Info::Cycles,
                    Info::HeatingTime,
                ] {
                    items.push(Item::Info(info));
                }
            }
        }
        items
    }
}

/// How a row looks.
#[derive(Clone, Copy, Debug)]
pub struct RowView {
    pub icon: Option<&'static Image>,
    pub label: Text,
    pub value: Text,
    /// Whether pressing opens another page or editor.
    pub opens: bool,
    /// Whether pressing goes back, which the row shows with a chevron
    /// pointing back, like the one of rows that open a page.
    pub back: bool,
}

fn row(label: &str, value: Text, opens: bool) -> RowView {
    RowView {
        icon: None,
        label: format::text(label),
        value,
        opens,
        back: false,
    }
}

/// The icon of an interval in the schedule list.
pub fn interval_icon(interval: &thermo_core::Interval) -> &'static Image {
    match (interval.kind(), interval.repeat) {
        (IntervalKind::Night, _) => &icons::MOON,
        (_, Repeat::Daily) => &icons::CLOCK,
        (_, Repeat::Weekly) => &icons::CALENDAR,
        (_, Repeat::Once) => &icons::ONCE,
    }
}

/// "MTWTF··": the letters of the included weekdays.
pub fn days_text(days: WeekdaySet, s: &Strings) -> Text {
    let mut t = Text::new();
    for day in thermo_core::Weekday::ALL {
        t.push_str(if days.contains(day) {
            s.weekday_letter(day)
        } else {
            "·"
        });
    }
    t
}

impl Item {
    pub fn view(self, model: &Model) -> RowView {
        let t = &model.thermostat;
        let s = model.strings();
        let schedule = t.schedule();
        match self {
            Item::Back => RowView {
                back: true,
                ..row(s.back, Text::new(), false)
            },
            Item::Link(page) => row(page.name(s), Text::new(), true),
            Item::Field(field) => {
                let label = match field {
                    Field::DefaultTemperature => s.normal_temperature,
                    Field::Brightness => s.brightness,
                    Field::DimTimeout => s.dim_after,
                    Field::Hysteresis => s.hysteresis,
                    Field::SensorOffset => s.sensor_offset,
                    Field::IntervalTemperature(_) => s.temperature,
                    Field::IntervalRepeat(_) => s.repeat,
                    Field::Language => s.language,
                };
                row(label, field.format(field.get(model), s), false)
            }
            Item::Toggle(Toggle::IntervalEnabled(i)) => row(
                s.enabled,
                format::text(s.on_off(schedule.get(i).is_some_and(|x| x.enabled))),
                false,
            ),
            Item::Toggle(Toggle::Lock) => row(
                s.pin_lock,
                format::text(s.on_off(t.settings().lock_enabled)),
                false,
            ),
            Item::Interval(i) => match schedule.get(i) {
                Some(interval) => {
                    let value = if !interval.enabled {
                        format::text(s.interval_off)
                    } else if model.clock.is_some_and(|now| interval.is_finished(now)) {
                        format::text(s.interval_done)
                    } else {
                        format::temperature(interval.temperature)
                    };
                    RowView {
                        icon: Some(interval_icon(interval)),
                        label: format::interval_window(interval, s),
                        value,
                        opens: true,
                        back: false,
                    }
                }
                None => row("?", Text::new(), false),
            },
            Item::AddInterval => RowView {
                icon: Some(&icons::PLUS),
                label: format::text(s.add_interval),
                value: Text::new(),
                opens: true,
                back: false,
            },
            Item::Days(i) => row(
                s.days,
                schedule
                    .get(i)
                    .map_or(Text::new(), |x| days_text(x.days, s)),
                true,
            ),
            Item::Start(i) | Item::End(i) => {
                let label = if matches!(self, Item::Start(_)) {
                    s.start
                } else {
                    s.end
                };
                let value = match schedule.get(i) {
                    Some(x) => {
                        let (date, time) = if matches!(self, Item::Start(_)) {
                            (x.start_date, x.start)
                        } else {
                            (x.end_date, x.end)
                        };
                        if x.repeat == Repeat::Once {
                            let mut v = format::short_date(date, s);
                            v.push_str(" ");
                            v.push_str(format::time(time).as_str());
                            v
                        } else {
                            format::time(time)
                        }
                    }
                    None => Text::new(),
                };
                row(label, value, true)
            }
            Item::MoveUp(_) => row(s.move_up, Text::new(), false),
            Item::MoveDown(_) => row(s.move_down, Text::new(), false),
            Item::Delete(_) => row(s.delete, Text::new(), true),
            Item::SetClock => row(
                s.clock,
                model
                    .clock
                    .map_or(format::text(s.not_set), |now| format::weekday_time(now, s)),
                true,
            ),
            Item::ChangePin => row(s.change_pin, Text::new(), true),
            Item::ResetPin => row(s.reset_pin, Text::new(), true),
            Item::FactoryReset => row(s.factory_reset, Text::new(), true),
            Item::Info(info) => info_view(info, model),
        }
    }
}

fn info_view(info: Info, model: &Model) -> RowView {
    let hw = &model.hardware;
    let status = model.thermostat.status();
    let s = model.strings();
    // "OK, 3 err".
    let counted = |head: &str, n: u64, unit: &str| {
        let mut v = format::text(head);
        v.push_str(", ");
        v.push_str(format::number(n).as_str());
        v.push_str(" ");
        v.push_str(unit);
        v
    };
    match info {
        Info::Version => row(s.version, format::text(VERSION), false),
        Info::Uptime => row(s.uptime, format::duration(model.now_ms, s), false),
        Info::Room => row(
            s.room,
            status.room.map_or(format::text("--"), format::temperature),
            false,
        ),
        Info::Sensor => {
            let value = match hw.sensor {
                SensorHealth::Starting => format::text(s.starting),
                SensorHealth::Ok if hw.sensor_errors == 0 => format::text(s.ok),
                SensorHealth::Ok => counted(s.ok, hw.sensor_errors as u64, s.errors_unit),
                SensorHealth::Fault => format::text(s.fault),
            };
            row(s.sensor, value, false)
        }
        Info::Clock => {
            let value = match hw.clock {
                ClockHealth::Ok => format::text(s.ok),
                ClockHealth::NotSet => format::text(s.not_set),
                ClockHealth::Fault => format::text(s.fault),
            };
            row(s.clock, value, false)
        }
        Info::Storage => {
            let head = if hw.storage_ok { s.ok } else { s.error };
            row(
                s.storage,
                counted(head, hw.saves as u64, s.saves_unit),
                false,
            )
        }
        Info::Relay => {
            let value = match (status.heating, status.demand) {
                (true, _) => s.relay_on,
                (false, true) => s.relay_waiting,
                (false, false) => s.relay_off,
            };
            row(s.relay, format::text(value), false)
        }
        Info::Cycles => row(
            s.heat_cycles,
            format::number(model.stats.heating_cycles as u64),
            false,
        ),
        Info::HeatingTime => row(
            s.heated_for,
            format::duration(model.stats.heating_ms, s),
            false,
        ),
    }
}

impl Field {
    /// The current value, as an integer the knob steps through.
    pub fn get(self, model: &Model) -> i32 {
        let t = &model.thermostat;
        let s = t.settings();
        match self {
            Field::DefaultTemperature => s.default_temperature.deci_rounded() as i32,
            Field::Brightness => s.brightness as i32,
            Field::DimTimeout => s.dim_timeout.code() as i32,
            Field::Hysteresis => s.hysteresis.deci_rounded() as i32,
            Field::SensorOffset => s.sensor_offset.deci_rounded() as i32,
            Field::IntervalTemperature(i) => t
                .schedule()
                .get(i)
                .map_or(0, |x| x.temperature.deci_rounded() as i32),
            Field::IntervalRepeat(i) => t.schedule().get(i).map_or(0, |x| repeat_code(x.repeat)),
            Field::Language => s.language.code() as i32,
        }
    }

    /// Whether the value is one of a few named choices (rather than a
    /// number), so spinning the knob should not skip any.
    pub fn is_choice(self) -> bool {
        matches!(
            self,
            Field::DimTimeout | Field::IntervalRepeat(_) | Field::Brightness | Field::Language
        )
    }

    /// The value `steps` detents away from `value`, kept within limits.
    pub fn step(self, value: i32, steps: i32) -> i32 {
        let (min, max) = self.range();
        match self {
            // Choices wrap around; numbers stop at their limits.
            Field::DimTimeout | Field::IntervalRepeat(_) | Field::Language => {
                let n = max - min + 1;
                min + (value - min + steps % n + n) % n
            }
            _ => value.saturating_add(steps).clamp(min, max),
        }
    }

    fn range(self) -> (i32, i32) {
        let deci = |t: Temperature| t.deci_rounded() as i32;
        match self {
            Field::DefaultTemperature | Field::IntervalTemperature(_) => {
                (deci(SETPOINT_MIN), deci(SETPOINT_MAX))
            }
            Field::Brightness => (1, BRIGHTNESS_LEVELS as i32),
            Field::DimTimeout => (0, DimTimeout::ALL.len() as i32 - 1),
            Field::Hysteresis => (deci(HYSTERESIS_MIN), deci(HYSTERESIS_MAX)),
            Field::SensorOffset => (-deci(SENSOR_OFFSET_LIMIT), deci(SENSOR_OFFSET_LIMIT)),
            Field::IntervalRepeat(_) => (0, Repeat::ALL.len() as i32 - 1),
            Field::Language => (0, Language::ALL.len() as i32 - 1),
        }
    }

    /// `value` as shown, in the language of `s`.
    pub fn format(self, value: i32, s: &Strings) -> Text {
        let deci = Temperature::from_deci(value as i16);
        match self {
            Field::DefaultTemperature | Field::IntervalTemperature(_) => format::temperature(deci),
            Field::Brightness => {
                let mut t = format::number(value.max(0) as u64);
                t.push_str("/");
                t.push_str(format::number(BRIGHTNESS_LEVELS as u64).as_str());
                t
            }
            Field::DimTimeout => {
                format::text(s.dim_timeout(DimTimeout::from_code(value as u8).unwrap_or_default()))
            }
            Field::Hysteresis => format::band(deci),
            Field::SensorOffset => format::signed_temperature(deci),
            Field::IntervalRepeat(_) => format::text(s.repeat_name(repeat_from_code(value))),
            // Each language by its own name.
            Field::Language => format::text(
                crate::lang::strings(Language::from_code(value as u8).unwrap_or_default()).name,
            ),
        }
    }

    /// Stores `value`. Unchanged values are not written, so they do not
    /// cause a save.
    pub fn set(self, model: &mut Model, value: i32) {
        let (min, max) = self.range();
        let value = value.clamp(min, max);
        if value == self.get(model) {
            return;
        }
        let deci = Temperature::from_deci(value as i16);
        let today = model.today();
        let clock = model.clock;
        let t = &mut model.thermostat;
        match self {
            Field::DefaultTemperature => t.settings_mut().default_temperature = deci,
            Field::Brightness => t.settings_mut().brightness = value as u8,
            Field::DimTimeout => {
                t.settings_mut().dim_timeout =
                    DimTimeout::from_code(value as u8).unwrap_or_default()
            }
            Field::Hysteresis => t.settings_mut().hysteresis = deci,
            Field::SensorOffset => t.settings_mut().sensor_offset = deci,
            Field::Language => {
                t.settings_mut().language = Language::from_code(value as u8).unwrap_or_default()
            }
            Field::IntervalTemperature(i) => {
                if let Some(x) = t.schedule_mut().get_mut(i) {
                    x.temperature = deci;
                }
            }
            Field::IntervalRepeat(i) => {
                if let Some(x) = t.schedule_mut().get_mut(i) {
                    if x.is_night() {
                        return;
                    }
                    x.repeat = repeat_from_code(value);
                    // Make the newly relevant fields valid.
                    if x.repeat == Repeat::Weekly && x.days.is_empty() {
                        x.days = WeekdaySet::WORKDAYS;
                    }
                    // A one-off interval with stale dates would be over
                    // before it starts: move it to today.
                    let stale = clock.is_some_and(|now| x.is_finished(now));
                    if x.repeat == Repeat::Once && (!x.is_valid() || stale) {
                        x.start_date = today;
                        x.end_date = if x.end > x.start {
                            today
                        } else {
                            today.add_days(1)
                        };
                    }
                }
            }
        }
    }
}

fn repeat_code(repeat: Repeat) -> i32 {
    Repeat::ALL.iter().position(|&r| r == repeat).unwrap_or(0) as i32
}

fn repeat_from_code(code: i32) -> Repeat {
    Repeat::ALL
        .get(code.max(0) as usize)
        .copied()
        .unwrap_or(Repeat::Daily)
}

#[cfg(test)]
mod tests {
    use super::*;
    use thermo_core::{CycleLimits, PersistentState, Thermostat};

    fn model() -> Model {
        Model::new(Thermostat::new(
            PersistentState::default(),
            CycleLimits::default(),
        ))
    }

    #[test]
    fn numbers_clamp_and_choices_wrap() {
        assert_eq!(Field::DefaultTemperature.step(299, 5), 300);
        assert_eq!(Field::DefaultTemperature.step(51, -5), 50);
        assert_eq!(Field::Brightness.step(4, 1), 4);
        assert_eq!(Field::DimTimeout.step(3, 1), 0);
        assert_eq!(Field::DimTimeout.step(0, -1), 3);
        assert_eq!(Field::DimTimeout.step(0, -9), 3);
        assert_eq!(Field::IntervalRepeat(1).step(2, 1), 0);
        assert_eq!(Field::SensorOffset.step(0, -100), -50);
    }

    #[test]
    fn setting_an_unchanged_value_does_not_count_as_a_change() {
        let mut m = model();
        let rev = m.thermostat.revision();
        Field::DefaultTemperature.set(&mut m, 215);
        assert_eq!(m.thermostat.revision(), rev);
        Field::DefaultTemperature.set(&mut m, 220);
        assert_ne!(m.thermostat.revision(), rev);
        assert_eq!(
            m.thermostat.settings().default_temperature,
            Temperature::from_deci(220)
        );
    }

    #[test]
    fn switching_to_once_makes_the_dates_valid() {
        let mut m = model();
        let i = m
            .thermostat
            .schedule_mut()
            .add(thermo_core::Date::MIN)
            .unwrap();
        m.clock =
            thermo_core::DateTime::new(thermo_core::Date::new(2026, 12, 21).unwrap(), 9, 0, 0);
        Field::IntervalRepeat(i).set(&mut m, 2);
        let x = m.thermostat.schedule().get(i).unwrap();
        assert_eq!(x.repeat, Repeat::Once);
        assert!(x.is_valid());
        assert_eq!(x.start_date, thermo_core::Date::new(2026, 12, 21).unwrap());
    }

    #[test]
    fn night_cannot_change_repetition() {
        let mut m = model();
        Field::IntervalRepeat(0).set(&mut m, 1);
        assert_eq!(
            m.thermostat.schedule().get(0).unwrap().repeat,
            Repeat::Daily
        );
        assert!(!Page::Interval(0)
            .items(&m)
            .as_slice()
            .contains(&Item::Field(Field::IntervalRepeat(0))));
        assert!(!Page::Interval(0)
            .items(&m)
            .as_slice()
            .contains(&Item::Delete(0)));
    }

    #[test]
    fn schedule_page_lists_every_interval_and_add_until_full() {
        let mut m = model();
        assert_eq!(
            Page::Schedule.items(&m).as_slice(),
            &[Item::Back, Item::Interval(0), Item::AddInterval]
        );
        while m
            .thermostat
            .schedule_mut()
            .add(thermo_core::Date::MIN)
            .is_ok()
        {}
        let items = Page::Schedule.items(&m);
        assert_eq!(items.len(), MAX_INTERVALS + 1);
        assert!(!items.as_slice().contains(&Item::AddInterval));
    }

    #[test]
    fn days_text_marks_missing_days() {
        assert_eq!(
            days_text(WeekdaySet::WORKDAYS, &crate::lang::ENGLISH).as_str(),
            "MTWTF··"
        );
        assert_eq!(
            days_text(WeekdaySet::WEEKEND, &crate::lang::HUNGARIAN).as_str(),
            "·····SzV"
        );
    }

    #[test]
    fn stale_interval_page_has_only_back() {
        let m = model();
        assert_eq!(Page::Interval(5).items(&m).as_slice(), &[Item::Back]);
    }
}
