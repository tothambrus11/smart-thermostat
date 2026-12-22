//! The user interface's text in each language.
//!
//! Every language is one [`Strings`] value, so the compiler checks that none
//! misses a text. The few texts built around a number or a time are made by
//! the methods at the end, which know each language's word order.

use crate::format::{self, Text};
use thermo_core::{DimTimeout, Language, Repeat, Weekday};

/// Every text the screens show.
#[derive(Debug)]
pub struct Strings {
    /// The language's name, in itself.
    pub name: &'static str,

    // Pages and the rows that open them.
    pub back: &'static str,
    pub menu: &'static str,
    pub schedule: &'static str,
    pub display: &'static str,
    pub heating: &'static str,
    pub security: &'static str,
    pub information: &'static str,
    pub language: &'static str,
    /// The word for an interval, as in "Interval 2" (see [`Strings::numbered`]).
    pub interval: &'static str,
    pub night: &'static str,

    // Rows.
    pub normal_temperature: &'static str,
    pub brightness: &'static str,
    pub dim_after: &'static str,
    pub hysteresis: &'static str,
    pub sensor_offset: &'static str,
    pub temperature: &'static str,
    pub repeat: &'static str,
    pub enabled: &'static str,
    pub pin_lock: &'static str,
    pub add_interval: &'static str,
    pub days: &'static str,
    pub start: &'static str,
    pub end: &'static str,
    pub move_up: &'static str,
    pub move_down: &'static str,
    pub delete: &'static str,
    pub clock: &'static str,
    pub change_pin: &'static str,
    pub reset_pin: &'static str,
    pub factory_reset: &'static str,

    // Values.
    pub on: &'static str,
    pub off: &'static str,
    pub not_set: &'static str,
    /// An interval in the schedule list that is turned off.
    pub interval_off: &'static str,
    /// A one-off interval that is over.
    pub interval_done: &'static str,
    /// Indexed like [`Repeat::ALL`].
    pub repeats: [&'static str; 3],
    /// Indexed like [`DimTimeout::ALL`].
    pub dim_timeouts: [&'static str; 4],
    /// Monday first.
    pub weekdays: [&'static str; 7],
    /// The shortest names, for the weekday boxes; Monday first.
    pub weekday_letters: [&'static str; 7],
    /// After the number of days in a duration ("2d 03:10").
    pub days_unit: &'static str,

    // The information page.
    pub version: &'static str,
    pub uptime: &'static str,
    pub room: &'static str,
    pub sensor: &'static str,
    pub storage: &'static str,
    pub relay: &'static str,
    pub heat_cycles: &'static str,
    pub heated_for: &'static str,
    pub starting: &'static str,
    pub ok: &'static str,
    pub fault: &'static str,
    pub error: &'static str,
    /// After a count of sensor errors.
    pub errors_unit: &'static str,
    /// After a count of saves.
    pub saves_unit: &'static str,
    pub relay_on: &'static str,
    pub relay_waiting: &'static str,
    pub relay_off: &'static str,

    // The home screen.
    pub target: &'static str,
    pub set_target: &'static str,
    pub normal: &'static str,
    pub normal_no_clock: &'static str,
    pub sensor_error: &'static str,
    pub clock_error: &'static str,
    pub clock_not_set: &'static str,
    pub save_failed: &'static str,
    /// Before and after the time in "Night until 06:00".
    pub until: (&'static str, &'static str),

    // Editors and questions.
    pub set_clock: &'static str,
    pub hint_change_save: &'static str,
    pub hint_change_next: &'static str,
    pub hint_day_on_off: &'static str,
    pub hint_digit_next: &'static str,
    pub hint_hold_mode: &'static str,
    pub ok_button: &'static str,
    pub no: &'static str,
    pub yes: &'static str,
    pub confirm_factory_reset: [&'static str; 2],
    pub confirm_reset_pin: [&'static str; 2],
    pub confirm_delete: [&'static str; 2],
    pub enter_pin: &'static str,
    pub new_pin: &'static str,
    pub repeat_pin: &'static str,
    pub keep_holding_mode: [&'static str; 2],
    /// Before and after the seconds in "Wait 30 s".
    pub wait: (&'static str, &'static str),
    /// "Wrong PIN, 2 tries left": the text before the count, the word for
    /// one try and for more, and the text after.
    pub tries_left: (&'static str, &'static str, &'static str, &'static str),

    // Messages.
    pub msg_settings_erased: &'static str,
    pub msg_pin_reset: &'static str,
    pub msg_interval_deleted: &'static str,
    pub msg_clock_set: &'static str,
    pub msg_end_moved: &'static str,
    pub msg_end_must_be_later: &'static str,
    pub msg_pick_a_day: &'static str,
    pub msg_locked: &'static str,
    pub msg_night_on: &'static str,
    pub msg_night_off: &'static str,
    pub msg_set_clock_first: &'static str,
    pub msg_night_disabled: &'static str,
    pub msg_lock_off: &'static str,
    pub msg_lock_on: &'static str,
    pub msg_added_off: &'static str,
    pub msg_schedule_full: &'static str,
    /// Before the new position of a moved interval.
    pub msg_priority: &'static str,
    pub msg_too_many_tries: &'static str,
    pub msg_wrong_pin: &'static str,
    pub msg_pins_differ: &'static str,
    pub msg_pin_changed: &'static str,
    pub msg_pin_reset_lock_off: &'static str,
    pub msg_clock_chip_error: &'static str,

    /// Whether a number comes before the word it counts, as in Hungarian
    /// "2. időszak" (otherwise "Interval 2").
    pub number_first: bool,
    /// Whether short dates are month first: "12.24." (otherwise "24.12.").
    pub month_first: bool,
}

pub static ENGLISH: Strings = Strings {
    name: "English",

    back: "Back",
    menu: "Menu",
    schedule: "Schedule",
    display: "Display",
    heating: "Heating",
    security: "Security",
    information: "Information",
    language: "Language",
    interval: "Interval",
    night: "Night",

    normal_temperature: "Normal temp",
    brightness: "Brightness",
    dim_after: "Dim after",
    hysteresis: "Hysteresis",
    sensor_offset: "Sensor offset",
    temperature: "Temperature",
    repeat: "Repeat",
    enabled: "Enabled",
    pin_lock: "PIN lock",
    add_interval: "Add interval",
    days: "Days",
    start: "Start",
    end: "End",
    move_up: "Move up",
    move_down: "Move down",
    delete: "Delete",
    clock: "Clock",
    change_pin: "Change PIN",
    reset_pin: "Reset PIN",
    factory_reset: "Factory reset",

    on: "On",
    off: "Off",
    not_set: "not set",
    interval_off: "off",
    interval_done: "done",
    repeats: ["Daily", "Weekly", "Once"],
    dim_timeouts: ["Never", "30 s", "1 min", "5 min"],
    weekdays: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    weekday_letters: ["M", "T", "W", "T", "F", "S", "S"],
    days_unit: "d",

    version: "Version",
    uptime: "Uptime",
    room: "Room",
    sensor: "Sensor",
    storage: "Storage",
    relay: "Relay",
    heat_cycles: "Heat cycles",
    heated_for: "Heated for",
    starting: "starting",
    ok: "OK",
    fault: "FAULT",
    error: "ERROR",
    errors_unit: "err",
    saves_unit: "saves",
    relay_on: "ON",
    relay_waiting: "waiting",
    relay_off: "off",

    target: "Target",
    set_target: "Set target",
    normal: "Normal",
    normal_no_clock: "Normal (no clock)",
    sensor_error: "SENSOR ERROR - heat off",
    clock_error: "CLOCK ERROR",
    clock_not_set: "Clock not set",
    save_failed: "SAVE FAILED",
    until: ("until ", ""),

    set_clock: "Set clock",
    hint_change_save: "Knob: change  Press: save",
    hint_change_next: "Knob: change  Press: next",
    hint_day_on_off: "Press: on/off",
    hint_digit_next: "Knob: digit  Press: next",
    hint_hold_mode: "Hold MODE 10 s to reset",
    ok_button: "OK",
    no: "No",
    yes: "Yes",
    confirm_factory_reset: ["Erase all settings", "and the schedule?"],
    confirm_reset_pin: ["Forget the PIN and", "turn the lock off?"],
    confirm_delete: ["Delete this", "interval?"],
    enter_pin: "Enter PIN",
    new_pin: "New PIN",
    repeat_pin: "Repeat new PIN",
    keep_holding_mode: ["Keep holding MODE", "to reset the PIN"],
    wait: ("Wait ", " s"),
    tries_left: ("Wrong PIN, ", "try", "tries", " left"),

    msg_settings_erased: "Settings erased",
    msg_pin_reset: "PIN reset",
    msg_interval_deleted: "Interval deleted",
    msg_clock_set: "Clock set",
    msg_end_moved: "End moved",
    msg_end_must_be_later: "End must be later",
    msg_pick_a_day: "Pick at least one day",
    msg_locked: "Locked",
    msg_night_on: "Night mode on",
    msg_night_off: "Night mode off",
    msg_set_clock_first: "Set the clock first",
    msg_night_disabled: "Night is disabled",
    msg_lock_off: "Lock off",
    msg_lock_on: "Lock on",
    msg_added_off: "Added, turned off",
    msg_schedule_full: "Schedule is full",
    msg_priority: "Priority ",
    msg_too_many_tries: "Too many tries",
    msg_wrong_pin: "Wrong PIN",
    msg_pins_differ: "PINs differ",
    msg_pin_changed: "PIN changed",
    msg_pin_reset_lock_off: "PIN reset, lock off",
    msg_clock_chip_error: "Clock chip error",

    number_first: false,
    month_first: false,
};

pub static HUNGARIAN: Strings = Strings {
    name: "Magyar",

    back: "Vissza",
    menu: "Menü",
    schedule: "Ütemezés",
    display: "Kijelző",
    heating: "Fűtés",
    security: "Biztonság",
    information: "Információ",
    language: "Nyelv",
    interval: "időszak",
    night: "Éjszaka",

    normal_temperature: "Normál hőfok",
    brightness: "Fényerő",
    dim_after: "Sötétítés",
    hysteresis: "Hiszterézis",
    sensor_offset: "Kalibráció",
    temperature: "Hőfok",
    repeat: "Ismétlés",
    enabled: "Aktív",
    pin_lock: "PIN-zár",
    add_interval: "Új időszak",
    days: "Napok",
    start: "Kezdete",
    end: "Vége",
    move_up: "Feljebb",
    move_down: "Lejjebb",
    delete: "Törlés",
    clock: "Óra",
    change_pin: "PIN módosítása",
    reset_pin: "PIN törlése",
    factory_reset: "Gyári beállítás",

    on: "Be",
    off: "Ki",
    not_set: "nincs beállítva",
    interval_off: "ki",
    interval_done: "kész",
    repeats: ["Naponta", "Hetente", "Egyszer"],
    dim_timeouts: ["Soha", "30 mp", "1 perc", "5 perc"],
    weekdays: ["H", "K", "Sze", "Cs", "P", "Szo", "V"],
    weekday_letters: ["H", "K", "Sz", "Cs", "P", "Sz", "V"],
    days_unit: "n",

    version: "Verzió",
    uptime: "Üzemidő",
    room: "Szoba",
    sensor: "Érzékelő",
    storage: "Tároló",
    relay: "Relé",
    heat_cycles: "Fűtési ciklus",
    heated_for: "Fűtési idő",
    starting: "indul",
    ok: "OK",
    fault: "HIBA",
    error: "HIBA",
    errors_unit: "hiba",
    saves_unit: "mentés",
    relay_on: "BE",
    relay_waiting: "vár",
    relay_off: "ki",

    target: "Cél",
    set_target: "Célhőfok",
    normal: "Normál",
    normal_no_clock: "Normál (nincs óra)",
    sensor_error: "ÉRZÉKELŐHIBA - fűtés ki",
    clock_error: "ÓRAHIBA",
    clock_not_set: "Az óra nincs beállítva",
    save_failed: "MENTÉSI HIBA",
    until: ("", "-ig"),

    set_clock: "Óra beállítása",
    hint_change_save: "Tekerd: állít  Nyomd: ment",
    hint_change_next: "Tekerd: állít  Nyomd: tovább",
    hint_day_on_off: "Nyomd: be/ki",
    hint_digit_next: "Tekerd: szám  Nyomd: tovább",
    hint_hold_mode: "MODE 10 mp-ig: PIN törlése",
    ok_button: "OK",
    no: "Nem",
    yes: "Igen",
    confirm_factory_reset: ["Minden beállítás és", "az ütemezés törlése?"],
    confirm_reset_pin: ["PIN törlése és", "a zár kikapcsolása?"],
    confirm_delete: ["Biztosan törlöd", "ezt az időszakot?"],
    enter_pin: "PIN megadása",
    new_pin: "Új PIN",
    repeat_pin: "Új PIN még egyszer",
    keep_holding_mode: ["Tartsd a MODE-ot", "a PIN törléséhez"],
    wait: ("Várj ", " mp-et"),
    tries_left: ("Hibás PIN, még ", "próba", "próba", ""),

    msg_settings_erased: "Beállítások törölve",
    msg_pin_reset: "PIN törölve",
    msg_interval_deleted: "Időszak törölve",
    msg_clock_set: "Óra beállítva",
    msg_end_moved: "Vége áthelyezve",
    msg_end_must_be_later: "A vége túl korai",
    msg_pick_a_day: "Válassz egy napot",
    msg_locked: "Zárolva",
    msg_night_on: "Éjszakai mód be",
    msg_night_off: "Éjszakai mód ki",
    msg_set_clock_first: "Állítsd be az órát",
    msg_night_disabled: "Éjszaka letiltva",
    msg_lock_off: "Zár kikapcsolva",
    msg_lock_on: "Zár bekapcsolva",
    msg_added_off: "Hozzáadva, inaktív",
    msg_schedule_full: "Az ütemezés megtelt",
    msg_priority: "Sorrend: ",
    msg_too_many_tries: "Túl sok próbálkozás",
    msg_wrong_pin: "Hibás PIN",
    msg_pins_differ: "A két PIN eltér",
    msg_pin_changed: "PIN módosítva",
    msg_pin_reset_lock_off: "PIN törölve, zár ki",
    msg_clock_chip_error: "Órachip-hiba",

    number_first: true,
    month_first: true,
};

/// The texts of `language`.
pub fn strings(language: Language) -> &'static Strings {
    match language {
        Language::English => &ENGLISH,
        Language::Hungarian => &HUNGARIAN,
    }
}

impl Strings {
    /// "Interval 2", or in Hungarian "2. időszak".
    pub fn numbered(&self, word: &str, n: u64) -> Text {
        let mut t = Text::new();
        if self.number_first {
            t.push_str(format::number(n).as_str());
            t.push_str(". ");
            t.push_str(word);
        } else {
            t.push_str(word);
            t.push_str(" ");
            t.push_str(format::number(n).as_str());
        }
        t
    }

    /// "Night until 06:00", or in Hungarian "Éjszaka 06:00-ig".
    pub fn until(&self, what: &str, time: &str) -> Text {
        let mut t = format::text(what);
        t.push_str(" ");
        t.push_str(self.until.0);
        t.push_str(time);
        t.push_str(self.until.1);
        t
    }

    /// "Wait 30 s".
    pub fn wait(&self, seconds: u64) -> Text {
        let mut t = format::text(self.wait.0);
        t.push_str(format::number(seconds).as_str());
        t.push_str(self.wait.1);
        t
    }

    /// "Wrong PIN, 2 tries left".
    pub fn tries_left(&self, left: u64) -> Text {
        let (before, one, many, after) = self.tries_left;
        let mut t = format::text(before);
        t.push_str(format::number(left).as_str());
        t.push_str(" ");
        t.push_str(if left == 1 { one } else { many });
        t.push_str(after);
        t
    }

    pub fn on_off(&self, on: bool) -> &'static str {
        if on {
            self.on
        } else {
            self.off
        }
    }

    pub fn repeat_name(&self, repeat: Repeat) -> &'static str {
        let i = Repeat::ALL.iter().position(|&r| r == repeat).unwrap_or(0);
        self.repeats[i]
    }

    pub fn dim_timeout(&self, timeout: DimTimeout) -> &'static str {
        self.dim_timeouts[timeout.code() as usize % self.dim_timeouts.len()]
    }

    pub fn weekday(&self, day: Weekday) -> &'static str {
        self.weekdays[day.index() as usize]
    }

    pub fn weekday_letter(&self, day: Weekday) -> &'static str {
        self.weekday_letters[day.index() as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use thermo_gfx::fonts::{MEDIUM, MEDIUM_BOLD, SMALL};

    fn all() -> [&'static Strings; 2] {
        [&ENGLISH, &HUNGARIAN]
    }

    #[test]
    fn every_language_has_strings() {
        for l in Language::ALL {
            assert!(!strings(l).name.is_empty());
        }
    }

    #[test]
    fn numbers_and_times_follow_the_language() {
        assert_eq!(ENGLISH.numbered(ENGLISH.interval, 2).as_str(), "Interval 2");
        assert_eq!(
            HUNGARIAN.numbered(HUNGARIAN.interval, 2).as_str(),
            "2. időszak"
        );
        assert_eq!(
            ENGLISH.until("Night", "06:00").as_str(),
            "Night until 06:00"
        );
        assert_eq!(
            HUNGARIAN.until("Éjszaka", "06:00").as_str(),
            "Éjszaka 06:00-ig"
        );
        assert_eq!(ENGLISH.tries_left(1).as_str(), "Wrong PIN, 1 try left");
        assert_eq!(ENGLISH.tries_left(2).as_str(), "Wrong PIN, 2 tries left");
        assert_eq!(HUNGARIAN.tries_left(2).as_str(), "Hibás PIN, még 2 próba");
        assert_eq!(HUNGARIAN.wait(30).as_str(), "Várj 30 mp-et");
    }

    /// Every character of every text in this file has a glyph in every
    /// font, so nothing shows as '?'.
    #[test]
    fn the_fonts_have_every_letter() {
        let source = include_str!("lang.rs");
        // The tables: the file above its tests.
        let tables = source.split("#[cfg(test)]").next().unwrap_or_default();
        // The text between each pair of quotes (no text there has an
        // escaped quote).
        for (i, text) in tables.split('"').enumerate() {
            if i % 2 == 0 {
                continue;
            }
            for ch in text.chars() {
                for font in [&SMALL, &MEDIUM, &MEDIUM_BOLD] {
                    assert!(font.glyph(ch).is_some(), "{ch:?} in {text:?}");
                }
            }
        }
    }

    /// Texts with a fixed place on screen fit it.
    #[test]
    fn texts_fit_their_places() {
        let width = crate::widgets::WIDTH;
        for s in all() {
            for hint in [
                s.hint_change_save,
                s.hint_change_next,
                s.hint_day_on_off,
                s.hint_digit_next,
                s.hint_hold_mode,
            ] {
                assert!(SMALL.text_width(hint) <= width, "hint {hint:?}");
            }
            let tries = s.tries_left(2);
            assert!(SMALL.text_width(tries.as_str()) <= width, "{tries:?}");
            for line in s
                .confirm_factory_reset
                .iter()
                .chain(&s.confirm_reset_pin)
                .chain(&s.confirm_delete)
            {
                assert!(MEDIUM.text_width(line) <= width, "line {line:?}");
            }
            let [hold, to_reset] = s.keep_holding_mode;
            assert!(MEDIUM_BOLD.text_width(hold) <= width, "{hold:?}");
            assert!(SMALL.text_width(to_reset) <= width, "{to_reset:?}");
            let wait = s.wait(30);
            assert!(MEDIUM_BOLD.text_width(wait.as_str()) <= width, "{wait:?}");
            for title in [
                s.menu,
                s.schedule,
                s.display,
                s.heating,
                s.security,
                s.information,
                s.language,
                s.night,
                s.set_clock,
                s.enter_pin,
                s.new_pin,
                s.repeat_pin,
                s.factory_reset,
                s.reset_pin,
                s.delete,
                s.days,
            ] {
                assert!(
                    MEDIUM_BOLD.text_width(title) <= width - 4,
                    "title {title:?}"
                );
            }
            // Messages: the box leaves 6 pixels of border on each side.
            for msg in [
                s.msg_settings_erased,
                s.msg_pin_reset,
                s.msg_interval_deleted,
                s.msg_clock_set,
                s.msg_end_moved,
                s.msg_end_must_be_later,
                s.msg_pick_a_day,
                s.msg_locked,
                s.msg_night_on,
                s.msg_night_off,
                s.msg_set_clock_first,
                s.msg_night_disabled,
                s.msg_lock_off,
                s.msg_lock_on,
                s.msg_added_off,
                s.msg_schedule_full,
                s.msg_too_many_tries,
                s.msg_wrong_pin,
                s.msg_pins_differ,
                s.msg_pin_changed,
                s.msg_pin_reset_lock_off,
                s.msg_clock_chip_error,
            ] {
                assert!(MEDIUM.text_width(msg) <= width - 2 - 6, "message {msg:?}");
            }
            for no_yes in [s.no, s.yes] {
                assert!(MEDIUM_BOLD.text_width(no_yes) <= 44 - 4, "{no_yes:?}");
            }
            for letter in s.weekday_letters {
                assert!(MEDIUM_BOLD.text_width(letter) <= 15, "{letter:?}");
            }
        }
    }
}
