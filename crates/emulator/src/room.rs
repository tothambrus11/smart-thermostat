//! A room heated by a radiator, losing heat to the outside.
//!
//! Two first-order stages: the radiator heats up toward its supply
//! temperature while the relay is on and cools toward the room otherwise;
//! the room exchanges heat with the radiator and the outside. The default
//! constants give about 0.7 °C of overshoot after the relay
//! opens, like a real hydronic system.

#[derive(Clone, Copy, Debug)]
pub struct RoomModel {
    pub room: f64,
    pub radiator: f64,
    pub outside: f64,
    /// Radiator temperature with the boiler running.
    pub supply: f64,
    /// Radiator heating rate toward the supply temperature, per second.
    pub radiator_heat_rate: f64,
    /// Radiator cooling rate toward the room, per second.
    pub radiator_cool_rate: f64,
    /// Room heating by the radiator, per second per degree.
    pub coupling: f64,
    /// Room heat loss to the outside, per second per degree.
    pub loss: f64,
}

impl RoomModel {
    pub fn new(room: f64, outside: f64) -> RoomModel {
        RoomModel {
            room,
            radiator: room,
            outside,
            supply: 50.0,
            radiator_heat_rate: 1.0 / 300.0,
            radiator_cool_rate: 1.0 / 400.0,
            coupling: 1.0 / 6000.0,
            loss: 1.0 / 14_400.0,
        }
    }

    /// Advances by `dt` seconds with the heating `on` or off.
    pub fn step(&mut self, dt: f64, on: bool) {
        let target = if on { self.supply } else { self.room };
        let rate = if on {
            self.radiator_heat_rate
        } else {
            self.radiator_cool_rate
        };
        self.radiator += (target - self.radiator) * (rate * dt).min(1.0);
        self.room += ((self.radiator - self.room) * self.coupling
            - (self.room - self.outside) * self.loss)
            * dt;
    }
}
