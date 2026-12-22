//! Drives the whole UI through input events, as a user would.

use thermo_app::screens::Screen;
use thermo_app::*;
use thermo_core::{
    CycleLimits, Date, DateTime, PersistentState, Repeat, Temperature, Thermostat, WeekdaySet,
};
use thermo_gfx::Frame;

struct Ui {
    app: App,
    now: u64,
    clock: Option<DateTime>,
    room: Option<Temperature>,
}

fn deg(deci: i16) -> Temperature {
    Temperature::from_deci(deci)
}

impl Ui {
    fn new() -> Ui {
        let thermostat = Thermostat::new(
            PersistentState::default(),
            CycleLimits {
                min_on_ms: 0,
                min_off_ms: 0,
            },
        );
        let mut ui = Ui {
            app: App::new(thermostat),
            now: 0,
            clock: DateTime::new(Date::new(2026, 12, 21).unwrap(), 12, 0, 0),
            room: Some(deg(200)),
        };
        ui.step(0);
        ui
    }

    fn env(&self) -> Environment {
        Environment {
            now_ms: self.now,
            clock: self.clock,
            room: self.room,
            hardware: HardwareStatus {
                sensor: SensorHealth::Ok,
                clock: ClockHealth::Ok,
                storage_ok: true,
                ..HardwareStatus::default()
            },
        }
    }

    /// Lets `ms` pass in 50 ms steps.
    fn step(&mut self, ms: u64) {
        let end = self.now + ms;
        loop {
            let env = self.env();
            self.app.step(&env);
            if self.now >= end {
                break;
            }
            self.now = (self.now + 50).min(end);
        }
    }

    fn input(&mut self, input: Input) {
        self.app.input(input, self.now);
        self.step(0);
    }

    fn turn(&mut self, detents: i8) {
        // Slow turns, one detent at a time (no acceleration).
        for _ in 0..detents.unsigned_abs() {
            self.input(Input::Rotate(detents.signum()));
            self.step(200);
        }
    }

    fn click(&mut self, button: Button) {
        self.input(Input::Pressed(button));
        self.step(100);
        self.input(Input::Released(button));
        self.step(50);
    }

    fn hold(&mut self, button: Button, ms: u64) {
        self.input(Input::Pressed(button));
        self.step(ms);
        self.input(Input::Released(button));
        self.step(50);
    }

    fn ok(&mut self) {
        self.click(Button::Select);
    }

    fn back(&mut self) {
        self.click(Button::Mode);
    }

    fn model(&self) -> &Model {
        self.app.model()
    }

    fn frame(&self) -> Frame {
        let mut f = Frame::new();
        self.app.render(&mut f);
        f
    }

    fn is_home(&self) -> bool {
        matches!(self.app.screen(), Screen::Home(_))
    }

    /// Opens the main menu and selects row `row`.
    fn menu(&mut self, row: i8) {
        assert!(self.is_home());
        self.ok();
        assert_eq!(self.app.depth(), 2);
        self.turn(row);
    }
}

#[test]
fn turning_the_knob_at_home_changes_the_current_target() {
    let mut ui = Ui::new();
    ui.turn(3);
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(218)
    );
    ui.turn(-5);
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(213)
    );
    assert_eq!(ui.model().thermostat.status().target, deg(213));
}

#[test]
fn fast_turns_take_bigger_steps() {
    let mut ui = Ui::new();
    ui.input(Input::Rotate(1));
    ui.now += 10;
    ui.input(Input::Rotate(1));
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(215 + 1 + 5)
    );
}

#[test]
fn mode_toggles_night_and_says_so() {
    let mut ui = Ui::new();
    ui.back();
    assert!(ui.model().thermostat.status().night);
    assert_eq!(ui.model().thermostat.status().target, deg(180));
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Night mode on");
    ui.back();
    assert!(!ui.model().thermostat.status().night);
}

#[test]
fn without_a_clock_night_cannot_be_toggled() {
    let mut ui = Ui::new();
    ui.clock = None;
    ui.step(50);
    ui.back();
    assert!(!ui.model().thermostat.status().night);
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Set the clock first");
}

#[test]
fn toasts_disappear() {
    let mut ui = Ui::new();
    ui.back();
    assert!(ui.model().toast.is_some());
    ui.step(2000);
    assert!(ui.model().toast.is_none());
}

#[test]
fn default_temperature_is_edited_in_place_and_mode_cancels() {
    let mut ui = Ui::new();
    ui.menu(2); // Back, Schedule, Normal temp
    ui.ok();
    ui.turn(5);
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(215),
        "not saved until pressed"
    );
    ui.back();
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(215)
    );
    assert_eq!(ui.app.depth(), 2, "MODE cancelled the edit, not the menu");
    ui.ok();
    ui.turn(-15);
    ui.ok();
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(200)
    );
}

#[test]
fn back_row_and_mode_both_leave_menus() {
    let mut ui = Ui::new();
    ui.menu(0);
    ui.ok();
    assert!(ui.is_home());
    ui.menu(1);
    ui.ok(); // Schedule
    assert_eq!(ui.app.depth(), 3);
    ui.back();
    assert_eq!(ui.app.depth(), 2);
    ui.hold(Button::Mode, 1000);
    assert!(ui.is_home(), "holding MODE goes home");
    assert!(
        !ui.model().thermostat.status().night,
        "and does not toggle night"
    );
}

#[test]
fn adding_and_configuring_an_interval() {
    let mut ui = Ui::new();
    ui.menu(1);
    ui.ok(); // Schedule: Back, Night, Add
    ui.turn(2);
    ui.ok();
    assert_eq!(ui.model().thermostat.schedule().len(), 2);
    let added = *ui.model().thermostat.schedule().get(1).unwrap();
    assert!(!added.enabled);
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Added, turned off");

    // Interval page: Back, Enabled, Temperature, Repeat, Start, End, Move up, Delete
    ui.turn(1);
    ui.ok(); // enable
    ui.turn(1);
    ui.ok();
    ui.turn(-30); // 23.0 -> 20.0
    ui.ok();
    ui.turn(1);
    ui.ok();
    ui.turn(1); // Daily -> Weekly
    ui.ok();
    let x = *ui.model().thermostat.schedule().get(1).unwrap();
    assert!(x.enabled);
    assert_eq!(x.temperature, deg(200));
    assert_eq!(x.repeat, Repeat::Weekly);

    // Days row appeared after Repeat: deselect Monday, add Saturday.
    ui.turn(1);
    ui.ok();
    assert!(matches!(ui.app.screen(), Screen::Days(_)));
    ui.ok(); // toggle Monday off
    ui.turn(5);
    ui.ok(); // Saturday on
    ui.turn(10); // to OK (clamped)
    ui.ok();
    let x = *ui.model().thermostat.schedule().get(1).unwrap();
    assert_eq!(
        x.days,
        WeekdaySet::WORKDAYS
            .with(thermo_core::Weekday::Monday, false)
            .with(thermo_core::Weekday::Saturday, true)
    );

    // Start time: 10:00 -> 08:30.
    ui.turn(1);
    ui.ok();
    assert!(matches!(ui.app.screen(), Screen::DateTime(_)));
    ui.turn(-2);
    ui.ok();
    ui.turn(30);
    ui.ok();
    let x = *ui.model().thermostat.schedule().get(1).unwrap();
    assert_eq!((x.start.hour(), x.start.minute()), (8, 30));
}

#[test]
fn active_interval_drives_the_target_and_knob_adjusts_it() {
    let mut ui = Ui::new();
    let today = Date::new(2026, 12, 21).unwrap();
    {
        let t = &mut ui.app.model_mut().thermostat;
        let i = t.schedule_mut().add(today).unwrap();
        t.schedule_mut().get_mut(i).unwrap().enabled = true;
    }
    ui.step(50);
    assert_eq!(ui.model().thermostat.status().target, deg(230));
    ui.turn(-2);
    assert_eq!(
        ui.model().thermostat.schedule().get(1).unwrap().temperature,
        deg(228)
    );
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(215)
    );
}

#[test]
fn deleting_an_interval_asks_first() {
    let mut ui = Ui::new();
    ui.app
        .model_mut()
        .thermostat
        .schedule_mut()
        .add(Date::MIN)
        .unwrap();
    ui.menu(1);
    ui.ok();
    ui.turn(2);
    ui.ok(); // interval 2 page
    ui.turn(20); // last row: Delete
    ui.ok();
    assert!(matches!(ui.app.screen(), Screen::Confirm(_)));
    ui.ok(); // "No" is preselected
    assert_eq!(ui.model().thermostat.schedule().len(), 2);
    ui.ok();
    ui.turn(1);
    ui.ok();
    assert_eq!(ui.model().thermostat.schedule().len(), 1);
    assert_eq!(ui.app.depth(), 3, "back on the schedule list");
    // The list still works with fewer rows.
    ui.turn(5);
    ui.ok();
    assert_eq!(
        ui.model().thermostat.schedule().len(),
        2,
        "selection clamped to the Add row"
    );
}

#[test]
fn moving_intervals_changes_priority() {
    let mut ui = Ui::new();
    ui.app
        .model_mut()
        .thermostat
        .schedule_mut()
        .add(Date::MIN)
        .unwrap();
    ui.menu(1);
    ui.ok();
    ui.turn(2);
    ui.ok();
    // Back, Enabled, Temp, Repeat, Start, End, Move up, Delete
    ui.turn(6);
    ui.ok();
    assert!(!ui.model().thermostat.schedule().get(0).unwrap().is_night());
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Priority 1");
    // Now "Move down" is the row under the cursor.
    ui.ok();
    assert!(ui.model().thermostat.schedule().get(0).unwrap().is_night());
}

#[test]
fn setting_the_clock() {
    let mut ui = Ui::new();
    ui.menu(3);
    ui.ok();
    // 2026-12-21 12:00 -> 2027-02-28 13:05
    ui.turn(1);
    ui.ok();
    ui.turn(2);
    ui.ok();
    ui.turn(-30); // 21 -> wraps within 31 days... 21-30 = -9 -> 22? (wraps)
    ui.ok();
    ui.turn(1);
    ui.ok();
    ui.turn(5);
    ui.ok();
    let set = ui.app.take_clock_update().expect("clock update requested");
    assert_eq!((set.date().year(), set.date().month()), (2027, 2));
    assert_eq!((set.hour(), set.minute()), (13, 5));
    assert!(set.date().day() <= 28);
}

#[test]
fn shorter_month_clamps_the_day() {
    let mut ui = Ui::new();
    ui.clock = DateTime::new(Date::new(2026, 1, 31).unwrap(), 12, 0, 0);
    ui.step(50);
    ui.menu(3);
    ui.ok();
    ui.ok(); // year
    ui.turn(1); // Feb
    ui.ok();
    ui.ok();
    ui.ok();
    ui.ok();
    let set = ui.app.take_clock_update().unwrap();
    assert_eq!((set.date().month(), set.date().day()), (2, 28));
}

#[test]
fn one_off_interval_end_must_follow_start() {
    let mut ui = Ui::new();
    {
        let t = &mut ui.app.model_mut().thermostat;
        let i = t
            .schedule_mut()
            .add(Date::new(2026, 12, 21).unwrap())
            .unwrap();
        t.schedule_mut().get_mut(i).unwrap().repeat = Repeat::Once;
    }
    ui.menu(1);
    ui.ok();
    ui.turn(2);
    ui.ok();
    // Back, Enabled, Temp, Repeat, Start, End...
    ui.turn(5);
    ui.ok();
    ui.turn(-1); // year 2025: before the start
    for _ in 0..5 {
        ui.ok();
    }
    assert!(
        matches!(ui.app.screen(), Screen::DateTime(_)),
        "refused, still editing"
    );
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "End must be later");
    ui.hold(Button::Mode, 1000);
    assert!(ui.model().thermostat.schedule().get(1).unwrap().is_valid());
}

#[test]
fn enabling_the_lock_sets_a_pin_and_locks_after_idle() {
    let mut ui = Ui::new();
    ui.menu(6);
    ui.ok(); // Security
    ui.turn(1);
    ui.ok(); // PIN lock -> new PIN
    for digit in [1, 2, 3, 4] {
        ui.turn(digit);
        ui.ok();
    }
    // Repeat, wrongly.
    for _ in 0..4 {
        ui.ok();
    }
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "PINs differ");
    assert!(!ui.model().thermostat.settings().lock_enabled);
    for _ in 0..2 {
        for digit in [1, 2, 3, 4] {
            ui.turn(digit);
            ui.ok();
        }
    }
    assert!(ui.model().thermostat.settings().lock_enabled);
    assert!(ui.model().thermostat.settings().pin.matches(&[1, 2, 3, 4]));
    assert!(
        !ui.model().needs_pin(),
        "the user who set it stays unlocked"
    );

    ui.step(IDLE_MS);
    assert!(ui.is_home());
    assert!(ui.model().needs_pin());
    let before = ui.model().thermostat.settings().default_temperature;
    ui.turn(3);
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        before,
        "locked"
    );
    ui.back();
    assert!(!ui.model().thermostat.status().night, "locked");

    // Unlock: wrong, then right.
    ui.ok();
    assert!(matches!(ui.app.screen(), Screen::Pin(_)));
    for _ in 0..4 {
        ui.ok();
    }
    assert_eq!(ui.model().pin_failures, 1);
    for digit in [1, 2, 3, 4] {
        ui.turn(digit);
        ui.ok();
    }
    assert_eq!(ui.app.depth(), 2, "in the menu");
    assert!(matches!(ui.app.screen(), Screen::List(_)));
}

#[test]
fn three_wrong_pins_block_entry() {
    let mut ui = Ui::new();
    {
        let s = ui.app.model_mut().thermostat.settings_mut();
        s.lock_enabled = true;
        s.pin = thermo_core::Pin::new([9, 9, 9, 9]).unwrap();
    }
    ui.ok();
    for _ in 0..3 {
        for _ in 0..4 {
            ui.ok();
        }
    }
    assert!(ui.model().pin_blocked_for().is_some());
    for digit in [9, 9, 9, 9] {
        ui.turn(-(10 - digit as i8));
        ui.ok();
    }
    assert!(
        matches!(ui.app.screen(), Screen::Pin(_)),
        "blocked: input ignored"
    );
    ui.step(30_000);
    assert!(ui.model().pin_blocked_for().is_none());
    for _ in 0..4 {
        ui.turn(-1);
        ui.ok();
    }
    assert!(matches!(ui.app.screen(), Screen::List(_)));
}

#[test]
fn holding_mode_on_the_pin_screen_resets_the_pin() {
    let mut ui = Ui::new();
    {
        let s = ui.app.model_mut().thermostat.settings_mut();
        s.lock_enabled = true;
        s.pin = thermo_core::Pin::new([4, 2, 4, 2]).unwrap();
    }
    ui.ok();
    ui.input(Input::Pressed(Button::Mode));
    ui.step(5000);
    assert!(matches!(ui.app.screen(), Screen::Pin(_)));
    assert!(format!("{:?}", ui.frame()).contains('#'));
    ui.step(5000);
    ui.input(Input::Released(Button::Mode));
    assert!(!ui.model().thermostat.settings().lock_enabled);
    assert!(ui.model().thermostat.settings().pin.matches(&[0, 0, 0, 0]));
    assert!(
        matches!(ui.app.screen(), Screen::List(_)),
        "opened the menu"
    );
    assert_eq!(ui.app.depth(), 2, "the release did not act as back");
}

#[test]
fn short_mode_hold_on_pin_screen_does_not_reset() {
    let mut ui = Ui::new();
    ui.app.model_mut().thermostat.settings_mut().lock_enabled = true;
    ui.ok();
    ui.hold(Button::Mode, 3000);
    assert!(ui.model().thermostat.settings().lock_enabled);
    assert!(
        matches!(ui.app.screen(), Screen::Pin(_)),
        "a long press is not back either"
    );
}

#[test]
fn factory_reset_restores_defaults_and_requests_a_save() {
    let mut ui = Ui::new();
    ui.turn(10);
    ui.app
        .model_mut()
        .thermostat
        .schedule_mut()
        .add(Date::MIN)
        .unwrap();
    ui.menu(9); // Factory reset
    ui.ok();
    ui.turn(1);
    ui.ok();
    assert!(ui.is_home());
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(215)
    );
    assert_eq!(ui.model().thermostat.schedule().len(), 1);
    assert!(ui.app.take_save_request());
    assert!(!ui.app.take_save_request());
}

#[test]
fn menus_time_out_to_home() {
    let mut ui = Ui::new();
    ui.menu(1);
    ui.ok();
    ui.step(IDLE_MS - 100);
    assert_eq!(ui.app.depth(), 3);
    ui.step(200);
    assert!(ui.is_home());
}

#[test]
fn display_dims_and_first_touch_only_wakes() {
    let mut ui = Ui::new();
    assert_eq!(ui.app.contrast(), CONTRAST_LEVELS[3]);
    ui.step(61_000);
    assert!(ui.app.is_dimmed());
    assert_eq!(ui.app.contrast(), DIMMED_CONTRAST);
    ui.click(Button::Select);
    assert!(!ui.app.is_dimmed());
    assert!(ui.is_home(), "the wake-up press did not open the menu");
    ui.step(1000);
    ui.turn(1);
    assert_eq!(
        ui.model().thermostat.settings().default_temperature,
        deg(216)
    );
}

#[test]
fn brightness_is_previewed_while_editing() {
    let mut ui = Ui::new();
    ui.menu(4);
    ui.ok(); // Display
    ui.turn(1);
    ui.ok();
    ui.turn(-2);
    assert_eq!(ui.app.contrast(), CONTRAST_LEVELS[1]);
    ui.back();
    assert_eq!(ui.app.contrast(), CONTRAST_LEVELS[3], "cancelled");
}

#[test]
fn relay_statistics_are_counted() {
    let mut ui = Ui::new();
    ui.room = Some(deg(150));
    ui.step(10_000);
    ui.room = Some(deg(250));
    ui.step(1000);
    ui.room = Some(deg(150));
    ui.step(1000);
    assert_eq!(ui.model().stats.heating_cycles, 2);
    assert!(
        (10_000..=11_100).contains(&ui.model().stats.heating_ms),
        "{}",
        ui.model().stats.heating_ms
    );
}

#[test]
fn every_screen_renders_something() {
    let mut ui = Ui::new();
    let mut frames = 0;
    let check = |ui: &Ui, frames: &mut i32| {
        let f = ui.frame();
        assert!(f.lit_pixels() > 50, "{:?}", f);
        *frames += 1;
    };
    check(&ui, &mut frames);
    ui.ok();
    for row in 1..9 {
        ui.turn(1);
        check(&ui, &mut frames);
        if row != 2 {
            ui.ok();
            check(&ui, &mut frames);
            for _ in 0..12 {
                ui.turn(1);
                check(&ui, &mut frames);
            }
            ui.hold(Button::Mode, 1000);
            ui.ok();
            ui.turn(row);
        }
    }
    assert!(frames > 50);
}

#[test]
fn heating_time_counts_while_the_knob_is_used() {
    let mut ui = Ui::new();
    ui.room = Some(deg(150));
    ui.step(1000);
    // The firmware hands input over just before each step, at the same time.
    for _ in 0..20 {
        ui.now += 1000;
        ui.app.input(Input::Rotate(1), ui.now);
        let env = ui.env();
        ui.app.step(&env);
    }
    let heated = ui.model().stats.heating_ms;
    assert!((20_000..=21_100).contains(&heated), "{heated}");
}

#[test]
fn a_mode_hold_from_before_the_pin_screen_does_not_count() {
    let mut ui = Ui::new();
    ui.app.model_mut().thermostat.settings_mut().lock_enabled = true;
    ui.input(Input::Pressed(Button::Mode));
    ui.step(9900);
    ui.click(Button::Select);
    assert!(matches!(ui.app.screen(), Screen::Pin(_)));
    ui.step(500);
    assert!(
        ui.model().thermostat.settings().lock_enabled,
        "reset after 0.5 s on the PIN screen"
    );
    // Held on for ten seconds on the PIN screen, it does reset.
    ui.step(9600);
    assert!(!ui.model().thermostat.settings().lock_enabled);
}

#[test]
fn the_language_is_switched_from_the_menu() {
    use thermo_app::pages::{Field, Item, Page};
    use thermo_core::Language;
    let mut ui = Ui::new();
    let language = |ui: &Ui| ui.model().thermostat.settings().language;
    let title = |ui: &Ui| match ui.app.screen() {
        Screen::List(list) => list.page().title(ui.model()),
        _ => panic!("not a list"),
    };
    ui.menu(7);
    let Screen::List(list) = ui.app.screen() else {
        panic!("not a list")
    };
    assert_eq!(
        list.selected_item(ui.model()),
        Some(Item::Field(Field::Language))
    );
    assert_eq!(title(&ui).as_str(), "Menu");

    // Turning only previews the choice, by its own name.
    ui.ok();
    ui.turn(1);
    assert_eq!(language(&ui), Language::English);
    ui.ok();
    assert_eq!(language(&ui), Language::Hungarian);
    assert_eq!(title(&ui).as_str(), "Menü");
    let row = |ui: &Ui, item: Item| item.view(ui.model()).label;
    assert_eq!(row(&ui, Item::Back).as_str(), "Vissza");
    assert_eq!(row(&ui, Item::Link(Page::Schedule)).as_str(), "Ütemezés");
    assert_eq!(
        Item::Field(Field::Language).view(ui.model()).value.as_str(),
        "Magyar"
    );

    // Everything else follows: messages, the home screen.
    ui.back();
    assert!(ui.is_home());
    ui.back(); // MODE at home: night mode
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Éjszakai mód be");

    // A factory reset keeps the language.
    ui.step(2000);
    ui.menu(9);
    ui.ok();
    ui.turn(1);
    ui.ok();
    assert!(ui.is_home());
    assert_eq!(language(&ui), Language::Hungarian);
    assert_eq!(ui.model().toast.unwrap().0.as_str(), "Beállítások törölve");

    // And back, wrapping around the two languages.
    ui.menu(7);
    ui.ok();
    ui.turn(-1);
    ui.ok();
    assert_eq!(language(&ui), Language::English);
    assert_eq!(title(&ui).as_str(), "Menu");
}
