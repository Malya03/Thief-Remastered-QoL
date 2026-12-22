// SPDX-License-Identifier: MPL-2.0
//! The mouse fix's motion bookkeeping, shared by the poll, the look bindings and SDL's raw input thread.
//!
//! The stock path loses mouse motion in three places: SDL3's GetRawInputBuffer loop drops the packet a
//! call that fails with room for exactly one packet dequeued (the hook counts what such a call wrote);
//! the binder takes the virtual cursor offset, clamped to half the window per frame (the mod feeds it
//! the raw SDL deltas instead, from [`Mouse`]); and each frame's turn is truncated (see crate::turn).

use crate::cfmt::{g, g_signed};

/// What a second of mouse input did, for the log's "mouse" line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Tick the second started.
    pub since: i64,
    /// Frames polled.
    pub frames: u32,
    /// Mouse packets read.
    pub packets: u32,
    /// Packets a failed GetRawInputBuffer call wrote, kept.
    pub rescued: u32,
    /// Turn frames with the bow drawn.
    pub bow: u32,
    /// With a sword swing or block.
    pub sword: u32,
    /// With another slowdown.
    pub slowed: u32,
    /// Raw input, as SDL's input thread read it.
    pub raw: [f64; 2],
    /// What SDL_GetRelativeMouseState gave the game.
    pub polled: [f64; 2],
    /// What the look binding took.
    pub look: [f64; 2],
    /// Counts dropped after a polling gap.
    pub gap: f64,
    /// Left unused by mouse look.
    pub unused: f64,
    /// Turn the game asked for, in angle units before rounding.
    pub turn: [f64; 2],
}

/// Raw counts not yet handed to the binder, and what it was handed this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mouse {
    /// Ticks after which polling gaps and unconsumed deltas are not look input (250 ms).
    pub stale_ticks: i64,
    /// Ticks in a second.
    pub idle_ticks: i64,
    acc: [f32; 2],
    acc_since: [i64; 2],
    last_poll: i64,
    last_motion: i64,
    poll_seq: u32,
    latched_seq: [u32; 2],
    latched: [f32; 2],
    /// This second's counts.
    pub stats: Stats,
}

/// A poll's outcome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poll {
    /// Whether the poll followed the last one closely (else its motion is not look input).
    pub fresh: bool,
    /// The second that ended, if the mouse did anything in it.
    pub report: Option<Stats>,
}

impl Mouse {
    /// Bookkeeping for `ticks_per_second`.
    #[must_use]
    pub fn new(ticks_per_second: i64) -> Mouse {
        Mouse { stale_ticks: ticks_per_second * 250 / 1000, idle_ticks: ticks_per_second, ..Mouse::default() }
    }

    /// A frame's poll at tick `t`, which gave `d`. After a polling gap (menu, focus loss, loading) SDL
    /// returns everything since the last poll in one go; the game itself drops that motion, so it is
    /// not look input.
    pub fn poll(&mut self, t: i64, d: [f32; 2]) -> Poll {
        let mut report = None;
        if t - self.stats.since >= self.idle_ticks {
            let s = self.stats;
            if s.packets != 0 || s.polled != [0.0; 2] || s.gap != 0.0 || s.unused != 0.0 {
                report = Some(s);
            }
            self.stats = Stats { since: t, ..Stats::default() };
        }
        self.stats.frames += 1;
        for (p, v) in self.stats.polled.iter_mut().zip(d) {
            *p += f64::from(v);
        }
        let fresh = t - self.last_poll <= self.stale_ticks;
        self.last_poll = t;
        self.poll_seq = self.poll_seq.wrapping_add(1);
        if !fresh {
            self.stats.gap += f64::from(d[0].abs() + d[1].abs());
        }
        for i in 0..2 {
            let (Some(&v), Some(acc), Some(since)) = (d.get(i), self.acc.get_mut(i), self.acc_since.get_mut(i)) else {
                continue;
            };
            if !fresh || v == 0.0 {
                continue;
            }
            // Leftovers the binder never took (menu motion) must not swallow new look input.
            if *acc != 0.0 && t - *since > self.stale_ticks {
                self.stats.unused += f64::from(acc.abs());
                *acc = 0.0;
            }
            if *acc == 0.0 {
                *since = t;
            }
            *acc += v;
            self.last_motion = t;
        }
        Poll { fresh, report }
    }

    /// The binder's value for mouse_axisx (axis 0) or mouse_axisy (1) at tick `t`; `stock` is the
    /// clamped cursor offset the game computed.
    pub fn axis(&mut self, t: i64, stock: i32, axis: usize) -> f32 {
        let (Some(acc), Some(since), Some(seq), Some(latched), Some(look)) = (
            self.acc.get_mut(axis),
            self.acc_since.get(axis),
            self.latched_seq.get_mut(axis),
            self.latched.get_mut(axis),
            self.stats.look.get_mut(axis),
        ) else {
            return crate::conv::f64_to_f32(f64::from(stock));
        };
        // The binder runs every frame in mouse look, so anything older was collected in a menu.
        if t - since > self.stale_ticks {
            self.stats.unused += f64::from(acc.abs());
            *acc = 0.0;
        }
        if t - self.last_motion >= self.idle_ticks {
            // With the mouse idle the cursor can only have moved by other means (gamepad cursor).
            crate::conv::f64_to_f32(f64::from(stock))
        } else if *seq == self.poll_seq {
            // The binder can run twice a frame (it does after the pause menu) and mturn/mlook store, not
            // add: every pass of a frame must see the same value, as with the stock cursor.
            *latched
        } else {
            *latched = *acc;
            *seq = self.poll_seq;
            *acc = 0.0;
            *look += f64::from(*latched);
            *latched
        }
    }

    /// SDL's raw input thread read `packets` mouse packets (`rescued` of them from a failed call)
    /// moving `sum`.
    pub fn raw(&mut self, packets: u32, rescued: u32, sum: [i64; 2]) {
        self.stats.packets = self.stats.packets.wrapping_add(packets);
        self.stats.rescued = self.stats.rescued.wrapping_add(rescued);
        for (r, s) in self.stats.raw.iter_mut().zip(sum) {
            *r += crate::conv::i64_to_f64(s);
        }
    }

    /// A frame's turn: what was asked for, and what slowed it.
    pub fn turned(&mut self, asked: [f64; 2], speed: i32) {
        let (bow, sword) = (speed == crate::turn::BOW_PULL_SPEED, speed == crate::turn::SWORD_SPEED);
        for (t, a) in self.stats.turn.iter_mut().zip(asked) {
            *t += a;
        }
        self.stats.bow += u32::from(bow);
        self.stats.sword += u32::from(sword);
        self.stats.slowed += u32::from(!bow && !sword && speed != crate::turn::FULL_SPEED);
    }
}

/// The log's line for a second of mouse input: raw packets in, what the game polled and handed to mouse
/// look, what got dropped, and the turn that came out as degrees per count (Mouse Sensitivity x 0.022
/// if exact).
#[must_use]
pub fn line(s: &Stats, t: i64, idle_ticks: i64, sword_slowdown: bool) -> String {
    let deg = s.turn.map(|v| v * 360.0 / 65536.0);
    let ratio = |i: usize| match (deg.get(i), s.look.get(i)) {
        (Some(d), Some(&l)) if l != 0.0 => format!("{:.6}", (d / l).abs()),
        _ => "-".into(),
    };
    format!(
        "mouse {:.2}s {} frames: raw {} packets ({} rescued) x {} y {}, polled x {} y {}, look x {} y {}, dropped {} \
         after a pause {} unused, turned yaw {:+.3} pitch {:+.3} deg, deg/count yaw {} pitch {}, slowed frames: bow \
         drawn {}, sword {}{}, other {}",
        crate::conv::i64_to_f64(t - s.since) / crate::conv::i64_to_f64(idle_ticks), s.frames, s.packets, s.rescued,
        g_signed(s.raw[0]), g_signed(s.raw[1]), g_signed(s.polled[0]), g_signed(s.polled[1]), g_signed(s.look[0]),
        g_signed(s.look[1]), g(s.gap), g(s.unused), deg[0], deg[1], ratio(0), ratio(1), s.bow, s.sword,
        if sword_slowdown { "" } else { " (undone)" }, s.slowed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_reach_the_binder_once_a_frame() {
        let mut m = Mouse::new(1000);
        assert!(!m.poll(1000, [0.0, 0.0]).fresh); // the first poll follows no other
        let p = m.poll(1010, [3.0, -2.0]);
        assert!(p.fresh);
        assert_eq!(m.axis(1011, 99, 0), 3.0);
        assert_eq!(m.axis(1011, 99, 0), 3.0); // a second binder pass in the frame: the same value
        assert_eq!(m.axis(1011, 99, 1), -2.0);
        m.poll(1020, [1.0, 0.0]);
        m.poll(1030, [1.0, 0.0]); // two polls before the binder: both count
        assert_eq!(m.axis(1031, 99, 0), 2.0);
        assert_eq!(m.axis(3000, 7, 0), 7.0); // idle mouse: the stock cursor value
        assert_eq!(m.stats.look, [5.0, -2.0]);
    }

    #[test]
    fn gaps_and_leftovers_are_not_look_input() {
        let mut m = Mouse::new(1000);
        m.poll(0, [0.0, 0.0]);
        m.poll(10, [5.0, 0.0]); // menu motion the binder never takes
        m.poll(400, [9.0, 0.0]); // after a gap: dropped
        assert_eq!(m.stats.gap, 9.0);
        m.poll(410, [1.0, 0.0]); // the leftover 5 is stale: unused
        assert_eq!(m.stats.unused, 5.0);
        assert_eq!(m.axis(411, 0, 0), 1.0);
        let r = m.poll(1500, [0.0, 0.0]).report.unwrap();
        assert_eq!(r.frames, 4);
        let text = line(&r, 1500, 1000, false);
        assert!(text.starts_with("mouse 1.50s 4 frames: raw 0 packets (0 rescued) x +0 y +0, polled x +15 y +0"), "{text}");
        assert!(text.ends_with("sword 0 (undone), other 0"), "{text}");
    }
}
