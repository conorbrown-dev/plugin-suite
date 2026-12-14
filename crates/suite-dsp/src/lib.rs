//! Shared sound-processing building blocks for the plugin suite.
//!
//! Every plugin (bus compressor now; FET, opto and tape later) is assembled from
//! these parts. Nothing in here knows about nih-plug, so each part can be tested
//! with plain unit tests and offline renders.

pub mod ballistics;
pub mod delay;
pub mod filter;
pub mod gain_computer;
pub mod oversampling;
pub mod saturation;
pub mod util;

pub use ballistics::{AutoReleaseSmoother, GainSmoother};
pub use delay::DelayLine;
pub use filter::{Biquad, DcBlocker};
pub use gain_computer::GainComputer;
pub use oversampling::{Oversampler, OversamplingFactor};
pub use saturation::Colour;
