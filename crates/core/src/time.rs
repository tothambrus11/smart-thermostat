//! Calendar dates and times of day, without time zones (the clock keeps
//! local time, as a wall thermostat does).

/// Whether `year` is a leap year in the Gregorian calendar.
pub const fn is_leap_year(year: u16) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days in `month` (1–12) of `year`; 0 for an invalid month.
pub const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// The earliest and latest years a [`Date`] can hold. The range of the
/// DS3231 real-time clock, which stores a two-digit year.
pub const MIN_YEAR: u16 = 2000;
pub const MAX_YEAR: u16 = 2099;

/// A day of the week; Monday is the first day (ISO 8601).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub const ALL: [Weekday; 7] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
    ];

    /// 0 for Monday … 6 for Sunday.
    pub const fn index(self) -> u8 {
        self as u8
    }

    /// The weekday for an index 0–6 (Monday first), taken modulo 7.
    pub const fn from_index(index: u8) -> Weekday {
        Weekday::ALL[(index % 7) as usize]
    }

    /// Three-letter English abbreviation.
    pub const fn short_name(self) -> &'static str {
        match self {
            Weekday::Monday => "Mon",
            Weekday::Tuesday => "Tue",
            Weekday::Wednesday => "Wed",
            Weekday::Thursday => "Thu",
            Weekday::Friday => "Fri",
            Weekday::Saturday => "Sat",
            Weekday::Sunday => "Sun",
        }
    }

    /// One-letter abbreviation (M T W T F S S).
    pub const fn letter(self) -> char {
        match self {
            Weekday::Monday => 'M',
            Weekday::Tuesday | Weekday::Thursday => 'T',
            Weekday::Wednesday => 'W',
            Weekday::Friday => 'F',
            Weekday::Saturday | Weekday::Sunday => 'S',
        }
    }

    pub const fn previous(self) -> Weekday {
        Weekday::from_index(self.index() + 6)
    }
}

/// A set of weekdays, stored as a bit mask (bit 0 = Monday).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WeekdaySet(u8);

impl WeekdaySet {
    pub const EMPTY: WeekdaySet = WeekdaySet(0);
    pub const ALL: WeekdaySet = WeekdaySet(0x7f);
    /// Monday to Friday.
    pub const WORKDAYS: WeekdaySet = WeekdaySet(0x1f);
    /// Saturday and Sunday.
    pub const WEEKEND: WeekdaySet = WeekdaySet(0x60);

    /// The set for a bit mask; bits above the seventh are dropped.
    pub const fn from_bits(bits: u8) -> WeekdaySet {
        WeekdaySet(bits & 0x7f)
    }

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn contains(self, day: Weekday) -> bool {
        self.0 & (1 << day.index()) != 0
    }

    #[must_use]
    pub const fn with(self, day: Weekday, included: bool) -> WeekdaySet {
        if included {
            WeekdaySet(self.0 | (1 << day.index()))
        } else {
            WeekdaySet(self.0 & !(1 << day.index()))
        }
    }

    #[must_use]
    pub const fn toggled(self, day: Weekday) -> WeekdaySet {
        WeekdaySet(self.0 ^ (1 << day.index()))
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }
}

/// A calendar date between [`MIN_YEAR`] and [`MAX_YEAR`]. Always valid: the
/// constructors reject impossible dates such as 30 February.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// Days from 1970-01-01 to the given civil date (Howard Hinnant's algorithm).
const fn days_from_civil(year: i32, month: i32, day: i32) -> i32 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date (year, month, day) `days` after 1970-01-01.
const fn civil_from_days(days: i32) -> (i32, i32, i32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

impl Date {
    /// 2000-01-01, the earliest representable date.
    pub const MIN: Date = Date {
        year: MIN_YEAR,
        month: 1,
        day: 1,
    };
    /// 2099-12-31, the latest representable date.
    pub const MAX: Date = Date {
        year: MAX_YEAR,
        month: 12,
        day: 31,
    };

    /// The date, if it exists and is in range.
    pub const fn new(year: u16, month: u8, day: u8) -> Option<Date> {
        if year < MIN_YEAR
            || year > MAX_YEAR
            || month < 1
            || month > 12
            || day < 1
            || day > days_in_month(year, month)
        {
            None
        } else {
            Some(Date { year, month, day })
        }
    }

    /// Like [`Date::new`], but moves an out-of-range day to the last day of
    /// the month and clamps the year and month into range.
    pub fn new_clamped(year: u16, month: u8, day: u8) -> Date {
        let year = year.clamp(MIN_YEAR, MAX_YEAR);
        let month = month.clamp(1, 12);
        let day = day.clamp(1, days_in_month(year, month));
        Date { year, month, day }
    }

    pub const fn year(self) -> u16 {
        self.year
    }

    pub const fn month(self) -> u8 {
        self.month
    }

    pub const fn day(self) -> u8 {
        self.day
    }

    /// Days since 1970-01-01.
    pub const fn days_since_epoch(self) -> i32 {
        days_from_civil(self.year as i32, self.month as i32, self.day as i32)
    }

    /// The date `days` after 1970-01-01, clamped to the representable range.
    pub const fn from_days_since_epoch(days: i32) -> Date {
        if days < Date::MIN.days_since_epoch() {
            return Date::MIN;
        }
        if days > Date::MAX.days_since_epoch() {
            return Date::MAX;
        }
        let (y, m, d) = civil_from_days(days);
        Date {
            year: y as u16,
            month: m as u8,
            day: d as u8,
        }
    }

    pub const fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday (index 3).
        Weekday::from_index((self.days_since_epoch() + 3).rem_euclid(7) as u8)
    }

    /// The date `days` later (or earlier, if negative), clamped to the range.
    #[must_use]
    pub const fn add_days(self, days: i32) -> Date {
        Date::from_days_since_epoch(self.days_since_epoch() + days)
    }
}

/// A time of day with minute resolution, 00:00–23:59.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeOfDay {
    hour: u8,
    minute: u8,
}

impl TimeOfDay {
    pub const MIDNIGHT: TimeOfDay = TimeOfDay { hour: 0, minute: 0 };

    pub const fn new(hour: u8, minute: u8) -> Option<TimeOfDay> {
        if hour < 24 && minute < 60 {
            Some(TimeOfDay { hour, minute })
        } else {
            None
        }
    }

    /// The time `minutes` after midnight, wrapping around the day.
    pub const fn from_minutes(minutes: i32) -> TimeOfDay {
        let m = minutes.rem_euclid(24 * 60);
        TimeOfDay {
            hour: (m / 60) as u8,
            minute: (m % 60) as u8,
        }
    }

    pub const fn hour(self) -> u8 {
        self.hour
    }

    pub const fn minute(self) -> u8 {
        self.minute
    }

    pub const fn minutes_since_midnight(self) -> u16 {
        self.hour as u16 * 60 + self.minute as u16
    }
}

/// A date and a time of day with second resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    date: Date,
    hour: u8,
    minute: u8,
    second: u8,
}

impl DateTime {
    pub const fn new(date: Date, hour: u8, minute: u8, second: u8) -> Option<DateTime> {
        if hour < 24 && minute < 60 && second < 60 {
            Some(DateTime {
                date,
                hour,
                minute,
                second,
            })
        } else {
            None
        }
    }

    /// The moment `time` starts on `date`.
    pub const fn at(date: Date, time: TimeOfDay) -> DateTime {
        DateTime {
            date,
            hour: time.hour,
            minute: time.minute,
            second: 0,
        }
    }

    pub const fn date(self) -> Date {
        self.date
    }

    pub const fn hour(self) -> u8 {
        self.hour
    }

    pub const fn minute(self) -> u8 {
        self.minute
    }

    pub const fn second(self) -> u8 {
        self.second
    }

    /// The time of day, truncated to the minute.
    pub const fn time_of_day(self) -> TimeOfDay {
        TimeOfDay {
            hour: self.hour,
            minute: self.minute,
        }
    }

    pub const fn weekday(self) -> Weekday {
        self.date.weekday()
    }

    /// Seconds since 1970-01-01 00:00:00.
    pub const fn seconds_since_epoch(self) -> i64 {
        self.date.days_since_epoch() as i64 * 86_400
            + self.hour as i64 * 3600
            + self.minute as i64 * 60
            + self.second as i64
    }

    /// The moment `seconds` after 1970-01-01 00:00:00, clamped to the
    /// representable range.
    pub const fn from_seconds_since_epoch(seconds: i64) -> DateTime {
        let min = DateTime::at(Date::MIN, TimeOfDay::MIDNIGHT).seconds_since_epoch();
        let max = DateTime {
            date: Date::MAX,
            hour: 23,
            minute: 59,
            second: 59,
        }
        .seconds_since_epoch();
        let s = if seconds < min {
            min
        } else if seconds > max {
            max
        } else {
            seconds
        };
        let days = s.div_euclid(86_400);
        let rest = s.rem_euclid(86_400);
        DateTime {
            date: Date::from_days_since_epoch(days as i32),
            hour: (rest / 3600) as u8,
            minute: (rest / 60 % 60) as u8,
            second: (rest % 60) as u8,
        }
    }

    /// The moment `seconds` later (or earlier), clamped to the range.
    #[must_use]
    pub const fn add_seconds(self, seconds: i64) -> DateTime {
        DateTime::from_seconds_since_epoch(self.seconds_since_epoch() + seconds)
    }

    /// The first moment strictly after `self` at which the clock shows `time`.
    pub const fn next_occurrence(self, time: TimeOfDay) -> DateTime {
        let today = DateTime::at(self.date, time);
        if today.seconds_since_epoch() > self.seconds_since_epoch() {
            today
        } else {
            DateTime::at(self.date.add_days(1), time)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: u16, m: u8, day: u8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn leap_years() {
        assert!(is_leap_year(2000));
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2100));
        assert!(!is_leap_year(2023));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2023, 13), 0);
    }

    #[test]
    fn invalid_dates_are_rejected() {
        assert!(Date::new(2023, 2, 29).is_none());
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(Date::new(2024, 4, 31).is_none());
        assert!(Date::new(2024, 0, 1).is_none());
        assert!(Date::new(1999, 12, 31).is_none());
        assert!(Date::new(2100, 1, 1).is_none());
        assert_eq!(Date::new_clamped(2023, 2, 31), d(2023, 2, 28));
        assert_eq!(Date::new_clamped(1990, 0, 0), d(2000, 1, 1));
    }

    #[test]
    fn known_weekdays() {
        assert_eq!(d(2000, 1, 1).weekday(), Weekday::Saturday);
        assert_eq!(d(2026, 12, 21).weekday(), Weekday::Monday);
        assert_eq!(d(2024, 2, 29).weekday(), Weekday::Thursday);
        assert_eq!(d(2099, 12, 31).weekday(), Weekday::Thursday);
    }

    #[test]
    fn day_arithmetic_round_trips_over_the_whole_range() {
        let mut date = Date::MIN;
        let mut days = date.days_since_epoch();
        while date < Date::MAX {
            let next = date.add_days(1);
            assert_eq!(next.days_since_epoch(), days + 1);
            assert_eq!(Date::from_days_since_epoch(days + 1), next);
            assert!(next > date);
            date = next;
            days += 1;
        }
        assert_eq!(date, Date::MAX);
        assert_eq!(Date::MAX.add_days(5), Date::MAX, "clamped");
        assert_eq!(Date::MIN.add_days(-5), Date::MIN, "clamped");
    }

    #[test]
    fn month_and_year_rollover() {
        assert_eq!(d(2023, 12, 31).add_days(1), d(2024, 1, 1));
        assert_eq!(d(2024, 2, 28).add_days(1), d(2024, 2, 29));
        assert_eq!(d(2024, 3, 1).add_days(-1), d(2024, 2, 29));
    }

    #[test]
    fn datetime_seconds_round_trip_and_rollover() {
        let t = DateTime::new(d(2026, 12, 31), 23, 59, 58).unwrap();
        let later = t.add_seconds(3);
        assert_eq!(later, DateTime::new(d(2027, 1, 1), 0, 0, 1).unwrap());
        assert_eq!(later.add_seconds(-3), t);
        assert_eq!(
            DateTime::from_seconds_since_epoch(t.seconds_since_epoch()),
            t
        );
        assert!(DateTime::new(d(2026, 1, 1), 24, 0, 0).is_none());
    }

    #[test]
    fn datetime_ordering_is_chronological() {
        let a = DateTime::new(d(2026, 1, 1), 23, 0, 0).unwrap();
        let b = DateTime::new(d(2026, 1, 2), 1, 0, 0).unwrap();
        assert!(a < b);
        assert!(a.seconds_since_epoch() < b.seconds_since_epoch());
    }

    #[test]
    fn next_occurrence_is_strictly_later() {
        let now = DateTime::new(d(2026, 3, 1), 22, 0, 0).unwrap();
        let t22 = TimeOfDay::new(22, 0).unwrap();
        let t6 = TimeOfDay::new(6, 0).unwrap();
        assert_eq!(now.next_occurrence(t22), DateTime::at(d(2026, 3, 2), t22));
        assert_eq!(now.next_occurrence(t6), DateTime::at(d(2026, 3, 2), t6));
        let t23 = TimeOfDay::new(23, 0).unwrap();
        assert_eq!(now.next_occurrence(t23), DateTime::at(d(2026, 3, 1), t23));
    }

    #[test]
    fn time_of_day_wraps() {
        assert_eq!(TimeOfDay::from_minutes(-1), TimeOfDay::new(23, 59).unwrap());
        assert_eq!(
            TimeOfDay::from_minutes(24 * 60 + 5),
            TimeOfDay::new(0, 5).unwrap()
        );
        assert!(TimeOfDay::new(24, 0).is_none());
        assert!(TimeOfDay::new(0, 60).is_none());
        assert_eq!(TimeOfDay::new(7, 30).unwrap().minutes_since_midnight(), 450);
    }

    #[test]
    fn weekday_sets() {
        let set = WeekdaySet::EMPTY
            .with(Weekday::Monday, true)
            .with(Weekday::Sunday, true);
        assert!(set.contains(Weekday::Monday) && set.contains(Weekday::Sunday));
        assert!(!set.contains(Weekday::Tuesday));
        assert_eq!(set.len(), 2);
        assert_eq!(set.toggled(Weekday::Monday).bits(), 0x40);
        assert_eq!(WeekdaySet::from_bits(0xff), WeekdaySet::ALL);
        assert_eq!(WeekdaySet::WORKDAYS.len() + WeekdaySet::WEEKEND.len(), 7);
        assert_eq!(Weekday::Monday.previous(), Weekday::Sunday);
        let letters: [char; 7] = Weekday::ALL.map(Weekday::letter);
        assert_eq!(letters, ['M', 'T', 'W', 'T', 'F', 'S', 'S']);
    }
}
