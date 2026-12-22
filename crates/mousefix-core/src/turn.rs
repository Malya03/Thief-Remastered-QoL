// SPDX-License-Identifier: MPL-2.0
//! The player's turn. Each frame's turn arrives as degrees * -32768 / scale, already divided by
//! 0x6000 / head_speed; the game divides it by 180 and truncates it to whole 16-bit angle units
//! (360/65536 degrees). The mod rounds it and carries the remainder to the next frame (the error stays
//! under half a unit, 0.0028 degrees).
//!
//! Field of View: the game's set_fov turns the option into zoom = 1 / tan(fov / 2): the option is the
//! horizontal FOV of a 4:3 view, and a 16:9 screen shows tan(h / 2) = 4/3 x tan(fov / 2). The mod makes
//! it zoom = 4/3 / tan(fov / 2), so the option is the horizontal FOV across a 16:9 screen.

/// What the mod's set_fov loads in place of the stock 1.0.
pub const FOV_ZOOM_SCALE: f64 = 4.0 / 3.0;
/// The normal head speed: the turn is divided by 0x6000 / head_speed.
pub const FULL_SPEED: i32 = 0x6000;
/// The head speed of a drawn bow: turn / 4.
pub const BOW_PULL_SPEED: i32 = crate::sig::BOW_PULL_SPEED;
/// The head speed of a sword swing or block: turn / 2.
pub const SWORD_SPEED: i32 = 0x3000;

/// The remainder carried from frame to frame, yaw and pitch, in angle units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    carry: [f64; 2],
}

/// One frame's turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Out {
    /// Whole angle units to turn, yaw and pitch.
    pub units: [i32; 2],
    /// The turn asked for, in angle units before rounding.
    pub asked: [f64; 2],
}

impl Turn {
    /// Scales yaw and pitch by `k`, divides them by 180 and rounds them, carrying the remainder.
    pub fn units(&mut self, yaw: f32, pitch: f32, k: f64) -> Out {
        let asked = [f64::from(yaw) * k / 180.0, f64::from(pitch) * k / 180.0];
        let mut units = [0; 2];
        for ((u, c), d) in units.iter_mut().zip(self.carry.iter_mut()).zip(asked) {
            let v = d + *c;
            let r = (v + 0.5).floor();
            *c = v - r;
            *u = crate::conv::f64_to_i32(r);
        }
        Out { units, asked }
    }

    /// The remainders, for the debug log.
    #[must_use]
    pub fn carry(&self) -> [f64; 2] {
        self.carry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_the_remainder() {
        let mut t = Turn::default();
        let mut sum = 0;
        for _ in 0..10 {
            sum += t.units(180.0 * 0.3, 0.0, 1.0).units[0];
        }
        assert_eq!(sum, 3); // stock truncation gives 0
        assert!(t.carry()[0].abs() < 0.5);
    }
}
