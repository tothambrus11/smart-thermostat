//! The heating schedule: an ordered list of intervals, each with its own
//! set point. When several intervals are active at once, the one earliest in
//! the list wins, so the list order is the priority order.

use crate::temperature::Temperature;
use crate::time::{Date, DateTime, TimeOfDay, WeekdaySet};

/// The most intervals a schedule holds, including the night interval.
pub const MAX_INTERVALS: usize = 12;

/// What an interval is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalKind {
    /// The night (setback) interval. There is exactly one; it repeats daily
    /// and can be started early or ended early with the mode button.
    Night,
    /// An interval the user added.
    Custom,
}

/// How an interval repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    /// Every day between `start` and `end`.
    Daily,
    /// On the selected weekdays between `start` and `end`.
    Weekly,
    /// Once, from `start` on `start_date` until `end` on `end_date`.
    Once,
}

impl Repeat {
    pub const ALL: [Repeat; 3] = [Repeat::Daily, Repeat::Weekly, Repeat::Once];

    pub const fn name(self) -> &'static str {
        match self {
            Repeat::Daily => "Daily",
            Repeat::Weekly => "Weekly",
            Repeat::Once => "Once",
        }
    }
}

/// One entry of the schedule.
///
/// Every field is kept whatever the repetition, so switching an interval from
/// weekly to daily and back does not lose its weekdays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
    kind: IntervalKind,
    pub enabled: bool,
    pub temperature: Temperature,
    pub repeat: Repeat,
    /// Start time of day (inclusive).
    pub start: TimeOfDay,
    /// End time of day (exclusive). An end at or before the start means the
    /// window crosses midnight; equal start and end mean the whole day.
    pub end: TimeOfDay,
    /// The weekdays of a weekly interval. A window that crosses midnight
    /// belongs to the day it starts on.
    pub days: WeekdaySet,
    /// First day of a one-off interval.
    pub start_date: Date,
    /// Last day of a one-off interval (the day `end` applies to).
    pub end_date: Date,
}

/// Whether `t` falls in the daily window [`start`, `end`), which crosses
/// midnight when `end <= start` and covers the whole day when they are equal.
pub fn in_daily_window(start: TimeOfDay, end: TimeOfDay, t: TimeOfDay) -> bool {
    if start < end {
        start <= t && t < end
    } else if start > end {
        t >= start || t < end
    } else {
        true
    }
}

impl Interval {
    /// The default night interval: 22:00–06:00 at 18 °C, enabled.
    pub fn night() -> Interval {
        Interval {
            kind: IntervalKind::Night,
            enabled: true,
            temperature: Temperature::from_deci(180),
            repeat: Repeat::Daily,
            start: TimeOfDay::new(22, 0).unwrap_or(TimeOfDay::MIDNIGHT),
            end: TimeOfDay::new(6, 0).unwrap_or(TimeOfDay::MIDNIGHT),
            days: WeekdaySet::ALL,
            start_date: Date::MIN,
            end_date: Date::MIN,
        }
    }

    /// A new custom interval, like the original firmware's: disabled, daily
    /// 10:00–14:00 at 23 °C, so adding one never changes the heating until
    /// the user enables it. One-off dates default to `today`.
    pub fn custom(today: Date) -> Interval {
        Interval {
            kind: IntervalKind::Custom,
            enabled: false,
            temperature: Temperature::from_deci(230),
            repeat: Repeat::Daily,
            start: TimeOfDay::new(10, 0).unwrap_or(TimeOfDay::MIDNIGHT),
            end: TimeOfDay::new(14, 0).unwrap_or(TimeOfDay::MIDNIGHT),
            days: WeekdaySet::WORKDAYS,
            start_date: today,
            end_date: today,
        }
    }

    /// Rebuilds an interval from stored fields (used by the persistence
    /// layer). The night interval is forced to repeat daily.
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        kind: IntervalKind,
        enabled: bool,
        temperature: Temperature,
        repeat: Repeat,
        start: TimeOfDay,
        end: TimeOfDay,
        days: WeekdaySet,
        start_date: Date,
        end_date: Date,
    ) -> Interval {
        let repeat = if kind == IntervalKind::Night {
            Repeat::Daily
        } else {
            repeat
        };
        Interval {
            kind,
            enabled,
            temperature,
            repeat,
            start,
            end,
            days,
            start_date,
            end_date,
        }
    }

    pub const fn kind(&self) -> IntervalKind {
        self.kind
    }

    pub const fn is_night(&self) -> bool {
        matches!(self.kind, IntervalKind::Night)
    }

    /// The moment a one-off interval starts.
    pub const fn start_moment(&self) -> DateTime {
        DateTime::at(self.start_date, self.start)
    }

    /// The moment a one-off interval ends.
    pub const fn end_moment(&self) -> DateTime {
        DateTime::at(self.end_date, self.end)
    }

    /// Whether a one-off interval ends after it starts (otherwise it can
    /// never be active; the UI flags it).
    pub fn is_valid(&self) -> bool {
        match self.repeat {
            Repeat::Once => self.end_moment() > self.start_moment(),
            Repeat::Weekly => !self.days.is_empty(),
            Repeat::Daily => true,
        }
    }

    /// Whether the interval's time window covers `now`, ignoring `enabled`
    /// and, for the night interval, any manual override.
    pub fn covers(&self, now: DateTime) -> bool {
        let t = now.time_of_day();
        match self.repeat {
            Repeat::Daily => in_daily_window(self.start, self.end, t),
            Repeat::Weekly => {
                if !in_daily_window(self.start, self.end, t) {
                    return false;
                }
                // The part of a midnight-crossing window after midnight
                // belongs to the previous day.
                let crosses_midnight = self.end <= self.start && self.start != self.end;
                let day = if crosses_midnight && t < self.end {
                    now.weekday().previous()
                } else {
                    now.weekday()
                };
                self.days.contains(day)
            }
            Repeat::Once => self.start_moment() <= now && now < self.end_moment(),
        }
    }

    /// Whether a one-off interval is over for good at `now`.
    pub fn is_finished(&self, now: DateTime) -> bool {
        self.repeat == Repeat::Once && now >= self.end_moment()
    }
}

/// Why a schedule operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleError {
    /// The schedule already holds [`MAX_INTERVALS`] intervals.
    Full,
    /// No interval at that position.
    OutOfRange,
    /// The night interval cannot be removed.
    NightIsPermanent,
    /// The interval is already first or last.
    CannotMove,
}

/// The ordered list of intervals. It always holds exactly one night
/// interval; the API keeps that invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    items: [Interval; MAX_INTERVALS],
    len: usize,
}

impl Default for Schedule {
    fn default() -> Self {
        Schedule::new()
    }
}

impl Schedule {
    /// A schedule with only the default night interval.
    pub fn new() -> Schedule {
        let mut items = [Interval::night(); MAX_INTERVALS];
        items[0] = Interval::night();
        Schedule { items, len: 1 }
    }

    /// Builds a schedule from intervals in priority order; `None` unless
    /// there is exactly one night interval and at most [`MAX_INTERVALS`].
    pub fn from_intervals(intervals: &[Interval]) -> Option<Schedule> {
        if intervals.len() > MAX_INTERVALS || intervals.iter().filter(|i| i.is_night()).count() != 1
        {
            return None;
        }
        let mut items = [Interval::night(); MAX_INTERVALS];
        items[..intervals.len()].copy_from_slice(intervals);
        Some(Schedule {
            items,
            len: intervals.len(),
        })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    /// Never true: the night interval is always there.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        self.len == MAX_INTERVALS
    }

    pub fn as_slice(&self) -> &[Interval] {
        &self.items[..self.len]
    }

    pub fn get(&self, index: usize) -> Option<&Interval> {
        self.as_slice().get(index)
    }

    /// Mutable access to one interval. Its kind cannot be changed through
    /// this reference, so the night invariant holds.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut Interval> {
        let len = self.len;
        let item = self.items[..len].get_mut(index)?;
        Some(item)
    }

    /// Position of the night interval.
    pub fn night_index(&self) -> usize {
        self.as_slice()
            .iter()
            .position(Interval::is_night)
            .unwrap_or(0)
    }

    pub fn night(&self) -> &Interval {
        &self.items[self.night_index()]
    }

    /// Appends a new custom interval at the lowest priority; returns its
    /// position.
    pub fn add(&mut self, today: Date) -> Result<usize, ScheduleError> {
        if self.is_full() {
            return Err(ScheduleError::Full);
        }
        self.items[self.len] = Interval::custom(today);
        self.len += 1;
        Ok(self.len - 1)
    }

    /// Removes a custom interval.
    pub fn remove(&mut self, index: usize) -> Result<Interval, ScheduleError> {
        let removed = *self.get(index).ok_or(ScheduleError::OutOfRange)?;
        if removed.is_night() {
            return Err(ScheduleError::NightIsPermanent);
        }
        self.items.copy_within(index + 1..self.len, index);
        self.len -= 1;
        Ok(removed)
    }

    /// Swaps an interval with the one before it (raising its priority);
    /// returns its new position.
    pub fn move_up(&mut self, index: usize) -> Result<usize, ScheduleError> {
        if index >= self.len {
            return Err(ScheduleError::OutOfRange);
        }
        if index == 0 {
            return Err(ScheduleError::CannotMove);
        }
        self.items.swap(index, index - 1);
        Ok(index - 1)
    }

    /// Swaps an interval with the one after it (lowering its priority);
    /// returns its new position.
    pub fn move_down(&mut self, index: usize) -> Result<usize, ScheduleError> {
        if index >= self.len {
            return Err(ScheduleError::OutOfRange);
        }
        if index + 1 >= self.len {
            return Err(ScheduleError::CannotMove);
        }
        self.items.swap(index, index + 1);
        Ok(index + 1)
    }

    /// The highest-priority interval in effect at `now`. `night_active` is the
    /// night interval's state after manual overrides (see
    /// [`crate::night::NightMode`]); the night interval's own window is not
    /// consulted here.
    pub fn active_index(&self, now: DateTime, night_active: bool) -> Option<usize> {
        self.as_slice().iter().position(|interval| {
            if interval.is_night() {
                night_active
            } else {
                interval.enabled && interval.covers(now)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Weekday;

    fn date(y: u16, m: u8, d: u8) -> Date {
        Date::new(y, m, d).unwrap()
    }
    fn t(h: u8, m: u8) -> TimeOfDay {
        TimeOfDay::new(h, m).unwrap()
    }
    fn at(y: u16, mo: u8, d: u8, h: u8, mi: u8) -> DateTime {
        DateTime::new(date(y, mo, d), h, mi, 0).unwrap()
    }

    #[test]
    fn daily_windows() {
        assert!(in_daily_window(t(8, 0), t(10, 0), t(8, 0)));
        assert!(in_daily_window(t(8, 0), t(10, 0), t(9, 59)));
        assert!(!in_daily_window(t(8, 0), t(10, 0), t(10, 0)));
        assert!(!in_daily_window(t(8, 0), t(10, 0), t(7, 59)));
        // Crossing midnight.
        assert!(in_daily_window(t(22, 0), t(6, 0), t(23, 0)));
        assert!(in_daily_window(t(22, 0), t(6, 0), t(0, 0)));
        assert!(in_daily_window(t(22, 0), t(6, 0), t(5, 59)));
        assert!(!in_daily_window(t(22, 0), t(6, 0), t(6, 0)));
        assert!(!in_daily_window(t(22, 0), t(6, 0), t(12, 0)));
        // Equal: the whole day.
        assert!(in_daily_window(t(7, 0), t(7, 0), t(3, 0)));
    }

    #[test]
    fn weekly_window_crossing_midnight_belongs_to_its_start_day() {
        let mut i = Interval::custom(Date::MIN);
        i.repeat = Repeat::Weekly;
        i.start = t(22, 0);
        i.end = t(2, 0);
        i.days = WeekdaySet::EMPTY.with(Weekday::Friday, true);
        // 2026-12-25 is a Friday.
        assert!(i.covers(at(2026, 12, 25, 23, 0)));
        assert!(
            i.covers(at(2026, 12, 26, 1, 0)),
            "Saturday 01:00 continues Friday night"
        );
        assert!(
            !i.covers(at(2026, 12, 25, 1, 0)),
            "Friday 01:00 belongs to Thursday"
        );
        assert!(!i.covers(at(2026, 12, 26, 23, 0)));
    }

    #[test]
    fn weekly_window_checks_the_weekday() {
        let mut i = Interval::custom(Date::MIN);
        i.repeat = Repeat::Weekly;
        i.days = WeekdaySet::WEEKEND;
        // 10:00–14:00; 2026-12-26 is a Saturday, 2026-12-28 a Monday.
        assert!(i.covers(at(2026, 12, 26, 12, 0)));
        assert!(!i.covers(at(2026, 12, 28, 12, 0)));
        i.days = WeekdaySet::EMPTY;
        assert!(!i.is_valid());
        assert!(!i.covers(at(2026, 12, 26, 12, 0)));
    }

    #[test]
    fn once_interval_bounds() {
        let mut i = Interval::custom(date(2026, 12, 24));
        i.repeat = Repeat::Once;
        i.start = t(18, 0);
        i.end_date = date(2026, 12, 26);
        i.end = t(9, 30);
        assert!(i.is_valid());
        assert!(!i.covers(at(2026, 12, 24, 17, 59)));
        assert!(i.covers(at(2026, 12, 24, 18, 0)));
        assert!(i.covers(at(2026, 12, 25, 3, 0)));
        assert!(i.covers(at(2026, 12, 26, 9, 29)));
        assert!(!i.covers(at(2026, 12, 26, 9, 30)));
        assert!(i.is_finished(at(2026, 12, 26, 9, 30)));
        i.end_date = date(2026, 12, 23);
        assert!(!i.is_valid());
        assert!(!i.covers(at(2026, 12, 24, 20, 0)));
    }

    #[test]
    fn new_schedule_has_one_night_interval() {
        let s = Schedule::new();
        assert_eq!(s.len(), 1);
        assert!(s.night().is_night());
        assert!(!s.is_empty());
    }

    #[test]
    fn add_fills_up_to_capacity() {
        let mut s = Schedule::new();
        for i in 1..MAX_INTERVALS {
            assert_eq!(s.add(Date::MIN), Ok(i));
        }
        assert!(s.is_full());
        assert_eq!(s.add(Date::MIN), Err(ScheduleError::Full));
        let added = s.get(1).unwrap();
        assert!(!added.enabled, "new intervals start disabled");
        assert_eq!(added.kind(), IntervalKind::Custom);
    }

    #[test]
    fn night_cannot_be_removed_but_custom_can() {
        let mut s = Schedule::new();
        s.add(Date::MIN).unwrap();
        s.get_mut(1).unwrap().temperature = Temperature::from_deci(250);
        s.add(Date::MIN).unwrap();
        assert_eq!(s.remove(0), Err(ScheduleError::NightIsPermanent));
        assert_eq!(s.remove(5), Err(ScheduleError::OutOfRange));
        let removed = s.remove(1).unwrap();
        assert_eq!(removed.temperature, Temperature::from_deci(250));
        assert_eq!(s.len(), 2);
        assert_eq!(s.get(1).unwrap().temperature, Temperature::from_deci(230));
    }

    #[test]
    fn moving_changes_priority() {
        let mut s = Schedule::new();
        s.add(Date::MIN).unwrap();
        assert_eq!(s.move_up(0), Err(ScheduleError::CannotMove));
        assert_eq!(s.move_down(1), Err(ScheduleError::CannotMove));
        assert_eq!(s.move_down(7), Err(ScheduleError::OutOfRange));
        assert_eq!(s.move_up(1), Ok(0));
        assert_eq!(s.night_index(), 1);
        assert_eq!(s.move_down(0), Ok(1));
        assert_eq!(s.night_index(), 0);
    }

    #[test]
    fn earliest_active_interval_wins() {
        let mut s = Schedule::new();
        let a = s.add(Date::MIN).unwrap();
        let b = s.add(Date::MIN).unwrap();
        for i in [a, b] {
            let iv = s.get_mut(i).unwrap();
            iv.enabled = true;
            iv.start = t(8, 0);
            iv.end = t(12, 0);
        }
        let now = at(2026, 12, 21, 9, 0);
        assert_eq!(s.active_index(now, false), Some(a));
        assert_eq!(s.active_index(now, true), Some(0), "night is first");
        s.get_mut(a).unwrap().enabled = false;
        assert_eq!(s.active_index(now, false), Some(b));
        assert_eq!(s.active_index(at(2026, 12, 21, 13, 0), false), None);
    }

    #[test]
    fn from_intervals_enforces_one_night() {
        let night = Interval::night();
        let custom = Interval::custom(Date::MIN);
        assert!(Schedule::from_intervals(&[custom]).is_none());
        assert!(Schedule::from_intervals(&[night, night]).is_none());
        let s = Schedule::from_intervals(&[custom, night]).unwrap();
        assert_eq!(s.night_index(), 1);
        assert!(Schedule::from_intervals(&[night; MAX_INTERVALS + 1]).is_none());
    }

    #[test]
    fn night_from_parts_is_always_daily() {
        let n = Interval::night();
        let rebuilt = Interval::from_parts(
            IntervalKind::Night,
            true,
            n.temperature,
            Repeat::Once,
            n.start,
            n.end,
            n.days,
            n.start_date,
            n.end_date,
        );
        assert_eq!(rebuilt.repeat, Repeat::Daily);
    }
}
