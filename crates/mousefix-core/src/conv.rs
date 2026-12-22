// SPDX-License-Identifier: MPL-2.0
//! The only lossy numeric conversions in the mod, each one saturating, and named for what it does.
#![allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

/// C's `(int)` of a whole value: saturates instead of the C undefined behaviour, NaN gives 0.
#[must_use]
pub fn f64_to_i32(v: f64) -> i32 {
    v as i32
}

/// As [`f64_to_i32`], to 64 bits.
#[must_use]
pub fn f64_to_i64(v: f64) -> i64 {
    v as i64
}

/// C's `(float)` of a double: rounds to nearest.
#[must_use]
pub fn f64_to_f32(v: f64) -> f32 {
    v as f32
}

/// C's `(float)` of an unsigned int: rounds to nearest.
#[must_use]
pub fn u32_to_f32(v: u32) -> f32 {
    v as f32
}

/// A tick count as a double, for ratios of ticks.
#[must_use]
pub fn i64_to_f64(v: i64) -> f64 {
    v as f64
}

/// C's `lround`: half away from zero, saturating.
#[must_use]
pub fn lround(v: f64) -> i64 {
    v.round() as i64
}

/// C's `lroundf`, to an int.
#[must_use]
pub fn lroundf(v: f32) -> i32 {
    v.round() as i32
}
