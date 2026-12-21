//! Models of the chips on the I2C bus.

pub mod htu21d;
pub mod rtc;
pub mod ssd1306;

pub use htu21d::{Htu21dModel, SensorFault};
pub use rtc::RtcModel;
pub use ssd1306::Ssd1306Model;
