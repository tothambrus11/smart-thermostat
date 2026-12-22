//! A scrolling list page, with values edited in place.

use super::{
    is_back, Confirm, ConfirmAction, DateTimeEditor, DaysEditor, EditTarget, Nav, PinEntry,
    PinPurpose, Screen,
};
use crate::format;
use crate::icons;
use crate::input::{Button, Gesture};
use crate::model::Model;
use crate::pages::{Field, Item, Page, Toggle};
use crate::widgets::{self, TITLE_HEIGHT, WIDTH};
use thermo_gfx::fonts::MEDIUM;
use thermo_gfx::text::{draw_text_in, Align};
use thermo_gfx::{draw, Canvas, Color, Frame, Point, Rect};

/// Rows visible at once.
pub const VISIBLE_ROWS: usize = 4;
pub const ROW_HEIGHT: i32 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListScreen {
    page: Page,
    selected: usize,
    top: usize,
    /// The field being edited and its draft value.
    editing: Option<(Field, i32)>,
}

impl ListScreen {
    pub const fn new(page: Page) -> ListScreen {
        ListScreen {
            page,
            selected: 0,
            top: 0,
            editing: None,
        }
    }

    /// A list that opens with `item` selected (if it is there).
    pub fn with_selected(page: Page, model: &Model, item: Item) -> ListScreen {
        let mut list = ListScreen::new(page);
        if let Some(i) = page.items(model).as_slice().iter().position(|&x| x == item) {
            list.select(i, page.items(model).len());
        }
        list
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn selected_item(&self, model: &Model) -> Option<Item> {
        self.page.items(model).get(self.selected)
    }

    pub fn brightness_preview(&self) -> Option<u8> {
        match self.editing {
            Some((Field::Brightness, value)) => Some(value as u8),
            _ => None,
        }
    }

    fn select(&mut self, index: usize, len: usize) {
        self.selected = index.min(len.saturating_sub(1));
        if self.selected < self.top {
            self.top = self.selected;
        } else if self.selected >= self.top + VISIBLE_ROWS {
            self.top = self.selected + 1 - VISIBLE_ROWS;
        }
        self.top = self.top.min(len.saturating_sub(VISIBLE_ROWS));
    }

    // Not inlined: each screen's handling in its own stack frame keeps the
    // dispatcher's small (the ESP8266's compiler fails on large frames).
    #[inline(never)]
    pub fn gesture(&mut self, gesture: Gesture, model: &mut Model) -> Nav {
        let items = self.page.items(model);
        // The model can change under the list (an interval deleted from
        // another screen): keep the selection in range.
        self.select(self.selected, items.len());

        if let Some((field, value)) = self.editing {
            match gesture {
                Gesture::Turn(turn) => {
                    let steps = if field.is_choice() {
                        turn.steps
                    } else {
                        turn.accelerated()
                    };
                    self.editing = Some((field, field.step(value, steps)));
                }
                Gesture::Click(Button::Select) => {
                    field.set(model, value);
                    self.editing = None;
                }
                Gesture::Click(Button::Mode) => self.editing = None,
                Gesture::LongPress(Button::Mode) => {
                    self.editing = None;
                    return Nav::Home;
                }
                Gesture::LongPress(Button::Select) => {}
            }
            return Nav::Stay;
        }

        match gesture {
            Gesture::Turn(turn) => {
                let target =
                    (self.selected as i64 + turn.steps as i64).clamp(0, items.len() as i64 - 1);
                self.select(target as usize, items.len());
                Nav::Stay
            }
            Gesture::Click(Button::Select) => match items.get(self.selected) {
                Some(item) => self.activate(item, model),
                None => Nav::Stay,
            },
            Gesture::LongPress(Button::Mode) => Nav::Home,
            g if is_back(g) => Nav::Pop(1),
            _ => Nav::Stay,
        }
    }

    fn activate(&mut self, item: Item, model: &mut Model) -> Nav {
        match item {
            Item::Back => Nav::Pop(1),
            Item::Link(page) => Nav::Push(Screen::List(ListScreen::new(page))),
            Item::Field(field) => {
                self.editing = Some((field, field.get(model)));
                Nav::Stay
            }
            Item::Toggle(Toggle::IntervalEnabled(i)) => {
                if let Some(x) = model.thermostat.schedule_mut().get_mut(i) {
                    x.enabled = !x.enabled;
                }
                Nav::Stay
            }
            Item::Toggle(Toggle::Lock) => {
                if model.thermostat.settings().lock_enabled {
                    model.thermostat.settings_mut().lock_enabled = false;
                    model.show_toast(model.strings().msg_lock_off);
                    Nav::Stay
                } else {
                    Nav::Push(Screen::Pin(PinEntry::new(PinPurpose::NewPin {
                        enable_lock: true,
                    })))
                }
            }
            Item::Interval(i) => Nav::Push(Screen::List(ListScreen::new(Page::Interval(i)))),
            Item::AddInterval => {
                let today = model.today();
                match model.thermostat.schedule_mut().add(today) {
                    Ok(i) => {
                        model.show_toast(model.strings().msg_added_off);
                        Nav::Push(Screen::List(ListScreen::new(Page::Interval(i))))
                    }
                    Err(_) => {
                        model.show_toast(model.strings().msg_schedule_full);
                        Nav::Stay
                    }
                }
            }
            Item::Days(i) => match model.thermostat.schedule().get(i) {
                Some(x) => Nav::Push(Screen::Days(DaysEditor::new(i, x.days))),
                None => Nav::Stay,
            },
            Item::Start(i) => editor(model, EditTarget::IntervalStart(i)),
            Item::End(i) => editor(model, EditTarget::IntervalEnd(i)),
            Item::SetClock => editor(model, EditTarget::Clock),
            Item::MoveUp(i) | Item::MoveDown(i) => {
                let schedule = model.thermostat.schedule_mut();
                let moved = if matches!(item, Item::MoveUp(_)) {
                    schedule.move_up(i)
                } else {
                    schedule.move_down(i)
                };
                if let Ok(new) = moved {
                    self.page = Page::Interval(new);
                    let mut msg = format::text(model.strings().msg_priority);
                    msg.push_str(format::number(new as u64 + 1).as_str());
                    model.show_toast(msg.as_str());
                    // Keep the cursor on a move row if there still is one.
                    let items = self.page.items(model);
                    let same = if matches!(item, Item::MoveUp(_)) {
                        Item::MoveUp(new)
                    } else {
                        Item::MoveDown(new)
                    };
                    let other = if matches!(item, Item::MoveUp(_)) {
                        Item::MoveDown(new)
                    } else {
                        Item::MoveUp(new)
                    };
                    let pos = items
                        .as_slice()
                        .iter()
                        .position(|&x| x == same || x == other);
                    self.select(pos.unwrap_or(self.selected), items.len());
                }
                Nav::Stay
            }
            Item::Delete(i) => Nav::Push(Screen::Confirm(Confirm::new(
                ConfirmAction::DeleteInterval(i),
            ))),
            Item::ChangePin => Nav::Push(Screen::Pin(PinEntry::new(PinPurpose::NewPin {
                enable_lock: false,
            }))),
            Item::ResetPin => Nav::Push(Screen::Confirm(Confirm::new(ConfirmAction::ResetPin))),
            Item::FactoryReset => {
                Nav::Push(Screen::Confirm(Confirm::new(ConfirmAction::FactoryReset)))
            }
            Item::Info(_) => Nav::Stay,
        }
    }

    pub fn render(&self, f: &mut Frame, model: &Model) {
        let items = self.page.items(model);
        let title = self.page.title(model);
        widgets::title_bar(f, title.as_str());

        let selected = self.selected.min(items.len().saturating_sub(1));
        let top = self.top.min(items.len().saturating_sub(VISIBLE_ROWS));
        let scrollbar = items.len() > VISIBLE_ROWS;
        let right = if scrollbar { WIDTH - 4 } else { WIDTH };

        for (row, item) in items
            .as_slice()
            .iter()
            .enumerate()
            .skip(top)
            .take(VISIBLE_ROWS)
        {
            let y = TITLE_HEIGHT + 1 + (row - top) as i32 * ROW_HEIGHT;
            let r = Rect::new(0, y, right, ROW_HEIGHT - 1);
            let is_selected = row == selected;
            let editing = self.editing.filter(|_| is_selected);
            let view = item.view(model);
            let fg = if is_selected && editing.is_none() {
                f.fill_rect(r, Color::On);
                Color::Off
            } else {
                Color::On
            };

            let mut x = 2;
            // Both chevrons stand on the same line.
            let chevron_y = y + 3;
            if view.back {
                widgets::icon(f, &icons::BACK, Point::new(x, chevron_y), fg);
                x += icons::BACK.width as i32 + 4;
            }
            if let Some(icon) = view.icon {
                widgets::icon(f, icon, Point::new(x, y + 1), fg);
                x += icon.width as i32 + 3;
            }

            // The value: the draft while editing, boxed and with arrows.
            let value = match editing {
                Some((field, draft)) => field.format(draft, model.strings()),
                None => view.value,
            };
            let mut value_width = MEDIUM.text_width(value.as_str());
            if editing.is_some() {
                let box_width = value_width + 12;
                let vr = Rect::new(right - box_width - 1, y, box_width, ROW_HEIGHT - 1);
                draw::fill_round_rect(f, vr, 2, Color::On);
                draw_text_in(f, &MEDIUM, vr, value.as_str(), Align::Center, Color::Off);
                draw::fill_triangle(
                    f,
                    Point::new(vr.x + 2, y + 5),
                    Point::new(vr.x + 4, y + 3),
                    Point::new(vr.x + 4, y + 7),
                    Color::Off,
                );
                let rx = vr.right() - 3;
                draw::fill_triangle(
                    f,
                    Point::new(rx, y + 5),
                    Point::new(rx - 2, y + 3),
                    Point::new(rx - 2, y + 7),
                    Color::Off,
                );
                value_width = box_width + 1;
            } else if view.opens {
                widgets::icon(f, &icons::CHEVRON, Point::new(right - 7, chevron_y), fg);
                if !value.is_empty() {
                    draw_text_in(
                        f,
                        &MEDIUM,
                        Rect::new(x, y, right - 10 - x, ROW_HEIGHT - 1),
                        value.as_str(),
                        Align::Right,
                        fg,
                    );
                }
                value_width += 10;
            } else if !value.is_empty() {
                draw_text_in(
                    f,
                    &MEDIUM,
                    Rect::new(x, y, right - 2 - x, ROW_HEIGHT - 1),
                    value.as_str(),
                    Align::Right,
                    fg,
                );
                value_width += 2;
            }

            let label_width = (right - value_width - 4 - x).max(0);
            draw_text_in(
                f,
                &MEDIUM,
                Rect::new(x, y, label_width, ROW_HEIGHT - 1),
                view.label.as_str(),
                Align::Left,
                fg,
            );
        }

        if scrollbar {
            let track = Rect::new(
                WIDTH - 2,
                TITLE_HEIGHT + 1,
                2,
                VISIBLE_ROWS as i32 * ROW_HEIGHT - 1,
            );
            for yy in (track.y..track.bottom()).step_by(2) {
                f.set_pixel(WIDTH - 1, yy, Color::On);
            }
            let len = items.len() as i32;
            let thumb_h = (track.height * VISIBLE_ROWS as i32 / len).max(4);
            let thumb_y = track.y
                + (track.height - thumb_h) * top as i32 / (len - VISIBLE_ROWS as i32).max(1);
            f.fill_rect(Rect::new(track.x, thumb_y, 2, thumb_h), Color::On);
        }
    }
}

fn editor(model: &Model, target: EditTarget) -> Nav {
    match DateTimeEditor::open(model, target) {
        Some(e) => Nav::Push(Screen::DateTime(e)),
        None => Nav::Stay,
    }
}
