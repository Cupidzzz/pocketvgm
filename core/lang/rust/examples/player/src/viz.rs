//! NSF channel-breakdown view (viz): five 2A03 lanes with scrolling
//! note bars, decoded from the APU register shadow in chipbox
//! (Wishbone words 0x50-0x55, mask register 0x56).
//!
//! The shadow only sees register writes, so envelope decay and length
//! counters are approximated: a channel shows as sounding while its
//! $4015 enable bit is set and its volume field is non-zero (constant
//! volume) or an envelope is running (shown at a fixed level). This
//! matches the web prototype the view is modelled on.

use crate::ui;

/// History columns kept per lane; one column is sampled per viz tick
/// (~30 Hz from song_loop), so the window covers about 3.5 seconds.
pub const COLS: usize = 104;
pub const LANES: usize = 5;

pub const LABELS: [&str; LANES] = ["SQ1", "SQ2", "TRI", "NOI", "DMC"];
/// RGB565 lane colours.
const COLORS: [u16; LANES] = [0xFBE0, 0x07FF, 0x07E0, 0xF81F, 0xFFE0];

pub struct Viz {
    pub on: bool,
    pub selected: usize,
    /// Channel enable mask, bit per lane (1 = audible), mirrors
    /// chipbox register 0x56.
    pub mask: u32,
    /// Ring of (midi, volume); midi < 0 means silent that tick.
    hist: [[(i16, u8); COLS]; LANES],
    head: usize,
}

impl Viz {
    pub fn new() -> Viz {
        Viz {
            on: false,
            selected: 0,
            mask: 0x1F,
            hist: [[(-1, 0); COLS]; LANES],
            head: 0,
        }
    }

    pub fn clear_history(&mut self) {
        self.hist = [[(-1, 0); COLS]; LANES];
        self.head = 0;
    }

    /// Sample the shadow registers once and append a column.
    pub fn sample(&mut self, regs: &[u8; 22]) {
        let notes = decode(regs);
        for lane in 0..LANES {
            self.hist[lane][self.head] = notes[lane];
        }
        self.head = (self.head + 1) % COLS;
    }

    pub fn draw(&self, title: &str) {
        ui::viz_begin();
        ui::text(12, 4, "NSF VIZ", ui::ACCENT, 1);
        ui::text(76, 4, title, ui::DIM, 1);
        // Layout: header 4..12, lanes 16..211, footer at H-14.
        // Label column reserves cursor space so nothing clips at the
        // left edge: cursor x=6, label x=16 (3 glyphs end at 40),
        // plot starts at 44.
        let top = 16usize;
        let lane_h = 36usize;
        let plot_x = 44usize;
        let plot_w = COLS * 2; // 2 px per column, ends at 252
        let col_w = 2usize;
        for lane in 0..LANES {
            let y0 = top + lane * (lane_h + 3);
            let muted = self.mask >> lane & 1 == 0;
            let label_color = if muted { ui::DIM } else { COLORS[lane] };
            if lane == self.selected {
                ui::text(6, y0 + lane_h / 2 - 9, ">", ui::ACCENT, 1);
            }
            ui::text(16, y0 + lane_h / 2 - 9, LABELS[lane], label_color, 1);
            if muted {
                ui::text(10, y0 + lane_h / 2 + 1, "MUTE", ui::DIM, 1);
            }
            // lane frame + centre line
            ui::rect(plot_x, y0, plot_w, 1, ui::DIM);
            ui::rect(plot_x, y0 + lane_h - 1, plot_w, 1, ui::DIM);
            ui::rect(plot_x, y0 + lane_h / 2, plot_w, 1, 0x2104);
            for col in 0..COLS {
                let idx = (self.head + col) % COLS;
                let (midi, vol) = self.hist[lane][idx];
                if midi < 0 || vol == 0 {
                    continue;
                }
                // Map midi 24..=96 onto the lane, high notes up.
                // Bar height capped at 3 px so always-on lanes
                // (triangle) don't merge into a solid block.
                let m = midi.clamp(24, 96) as usize;
                let y = y0 + (96 - m) * (lane_h - 6) / 72 + 2;
                let h = 1 + (vol as usize).min(15) / 6; // 1..3 px
                let c = if muted { ui::DIM } else { COLORS[lane] };
                ui::rect(plot_x + col * col_w, y + (3 - h) / 2, col_w, h, c);
            }
        }
        ui::text(
            12,
            ui::H - 14,
            "X view  L lane  Y mute  ^v song",
            ui::DIM,
            1,
        );
        ui::viz_present();
    }
}

/// Period thresholds for pulse midi 24..=108: t = CPU/(16*f) - 1.
/// Pulse period is 11 bits, so notes below ~33 clamp.
const PULSE_T: [u16; 85] = [
    3419, 3228, 3046, 2875, 2714, 2561, 2418, 2282, 2154, 2033, 1919, 1811,
    1709, 1613, 1523, 1437, 1356, 1280, 1208, 1140, 1076, 1016, 959, 905,
    854, 806, 761, 718, 678, 640, 604, 570, 538, 507, 479, 452, 427, 403,
    380, 359, 338, 319, 301, 284, 268, 253, 239, 225, 213, 201, 189, 179,
    169, 159, 150, 142, 134, 126, 119, 112, 106, 100, 94, 89, 84, 79, 75,
    70, 66, 63, 59, 56, 52, 49, 47, 44, 41, 39, 37, 35, 33, 31, 29, 27,
    26,
];

fn pulse_midi(t: u16) -> i16 {
    // Nearest threshold; table is descending.
    let mut best = 0usize;
    let mut best_err = u32::MAX;
    for (i, &th) in PULSE_T.iter().enumerate() {
        let err = (th as i32 - t as i32).unsigned_abs();
        if err < best_err {
            best_err = err;
            best = i;
        }
    }
    24 + best as i16
}

fn env_volume(r0: u8) -> u8 {
    if r0 & 0x10 != 0 {
        r0 & 0x0F // constant volume
    } else {
        10 // envelope running: fixed display level
    }
}

/// Decode shadow regs $4000-$4015 into per-lane (midi, volume).
pub fn decode(r: &[u8; 22]) -> [(i16, u8); LANES] {
    let enable = r[0x15];
    let mut out = [(-1i16, 0u8); LANES];
    // Pulse 1/2: regs +0 duty/env, +2 period lo, +3 period hi
    for ch in 0..2 {
        if enable >> ch & 1 == 0 {
            continue;
        }
        let base = ch * 4;
        let vol = env_volume(r[base]);
        if vol == 0 {
            continue;
        }
        let t = ((r[base + 3] as u16 & 0x07) << 8) | r[base + 2] as u16;
        if t < 8 {
            continue; // ultrasonic / muted by sweep range on hardware
        }
        out[ch] = (pulse_midi(t), vol);
    }
    // Triangle: $4008 linear counter, $400A/B period (half pulse rate)
    if enable & 0x04 != 0 && r[0x08] & 0x7F != 0 {
        let t = ((r[0x0B] as u16 & 0x07) << 8) | r[0x0A] as u16;
        if t >= 2 {
            // Triangle has no volume control; display level 9 keeps
            // its bar in line with the pulse lanes.
            out[2] = (pulse_midi(t) - 12, 9);
        }
    }
    // Noise: $400C env, $400E period index; pitch is a proxy
    if enable & 0x08 != 0 {
        let vol = env_volume(r[0x0C]);
        if vol != 0 {
            let idx = (r[0x0E] & 0x0F) as i16;
            out[3] = (40 + (15 - idx), vol);
        }
    }
    // DPCM: $4011 direct level; activity from enable bit
    if enable & 0x10 != 0 {
        let level = r[0x11] & 0x7F;
        out[4] = (36, (level / 8).max(4));
    }
    out
}
