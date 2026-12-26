//! NSF channel-breakdown view (viz): five 2A03 lanes with scrolling
//! note bars. Pitch comes from the APU register shadow in chipbox
//! (Wishbone words 0x50-0x55, mask register 0x56); sounding/volume
//! comes from the real per-channel levels exported by the APU
//! (word 0x57, {DMC,NOI,TRI,SQ2,SQ1} nibbles), so expired length /
//! envelope / linear counters read as silence and gaps match audio.

use crate::ui;

/// History columns kept per lane; one column is sampled per viz tick
/// (~30 Hz from song_loop), so the window covers about 3.5 seconds.
pub const COLS: usize = 104;
pub const LANES: usize = 5;

pub const LABELS: [&str; LANES] = ["SQ1", "SQ2", "TRI", "NOI", "DMC"];
/// RGB565 lane colours.
const COLORS: [u16; LANES] = [0xFBE0, 0x07FF, 0x07E0, 0xF81F, 0xFFE0];

/// Rhythm mode: audio is delayed 72000 samples (1.5 s @ 48 kHz) in
/// chipbox (Wishbone 0x58), notes fly right-to-left and cross the
/// judgment line when heard. Travel = 45 columns at 30 Hz = 1.5 s.
/// Keep in sync with DLY_SAMPLES in chipbox.sv.
pub const RHYTHM_TRAVEL_COLS: usize = 45;

/// Hold-note bridging: NSF drivers often re-articulate a long note
/// every beat (length/envelope reload), so the real level briefly
/// drops between segments of the same pitch. Silent gaps up to this
/// many columns (~130 ms at 30 Hz) between same-pitch segments
/// (+-1 semitone, to tolerate vibrato) are bridged into one hold
/// bar, and only the first segment head counts as an onset for the
/// judgment flash. Longer gaps or pitch changes are real note heads.
const BRIDGE_GAP: usize = 4;
const BRIDGE_PITCH_TOL: i16 = 1;

pub struct Viz {
    pub on: bool,
    pub rhythm: bool,
    flash: [u8; LANES],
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
            rhythm: false,
            flash: [0; LANES],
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

    /// Sample shadow registers + real channel levels, append a column.
    pub fn sample(&mut self, regs: &[u8; 22], levels: u32) {
        let notes = decode(regs, levels);
        for lane in 0..LANES {
            self.hist[lane][self.head] = notes[lane];
        }
        self.head = (self.head + 1) % COLS;
    }

    fn at_age(&self, lane: usize, age: usize) -> (i16, u8) {
        // head points at the next write slot; age 0 = newest sample.
        let idx = (self.head + COLS - 1 - age % COLS) % COLS;
        self.hist[lane][idx]
    }

    /// Nearest sounding column strictly older than `age`, searching
    /// up to BRIDGE_GAP + 1 columns back. Returns (distance, midi).
    fn older_sounding(&self, lane: usize, age: usize) -> Option<(usize, i16)> {
        for d in 1..=BRIDGE_GAP + 1 {
            if age + d >= COLS {
                break; // do not wrap the ring into the newest samples
            }
            let (m, v) = self.at_age(lane, age + d);
            if v > 0 && m >= 0 {
                return Some((d, m));
            }
        }
        None
    }

    /// Effective column for drawing: (midi, volume, is_head).
    /// Silent columns inside a short same-pitch gap are bridged
    /// (see BRIDGE_GAP) so re-articulated long notes draw as one
    /// continuous hold bar. is_head marks a true note head: no
    /// same-pitch sounding column within bridging distance before
    /// it (older side), i.e. first onset after silence, after a
    /// long gap, or at a pitch change.
    fn effective(&self, lane: usize, age: usize) -> (i16, u8, bool) {
        let (midi, vol) = self.at_age(lane, age);
        if vol > 0 && midi >= 0 {
            let is_head = match self.older_sounding(lane, age) {
                Some((_, older_m)) => (older_m - midi).abs() > BRIDGE_PITCH_TOL,
                None => true,
            };
            return (midi, vol, is_head);
        }
        // Silent: bridge if same-pitch segments flank a short gap.
        let mut newer: Option<(usize, i16, u8)> = None;
        for d in 1..=BRIDGE_GAP + 1 {
            if age < d {
                break;
            }
            let (m, v) = self.at_age(lane, age - d);
            if v > 0 && m >= 0 {
                newer = Some((d, m, v));
                break;
            }
        }
        let mut older: Option<(usize, i16, u8)> = None;
        for d in 1..=BRIDGE_GAP + 1 {
            if age + d >= COLS {
                break;
            }
            let (m, v) = self.at_age(lane, age + d);
            if v > 0 && m >= 0 {
                older = Some((d, m, v));
                break;
            }
        }
        if let (Some((dn, mn, vn)), Some((do_, mo, vo))) = (newer, older) {
            // Total silent gap between the flanking segments.
            if dn + do_ - 1 <= BRIDGE_GAP && (mn - mo).abs() <= BRIDGE_PITCH_TOL {
                return ((mn + mo) / 2, vn.min(vo), false);
            }
        }
        (-1, 0, false)
    }

    pub fn draw_rhythm(&mut self, title: &str) {
        ui::viz_begin();
        ui::text(12, 4, "NSF RHYTHM", ui::ACCENT, 1);
        ui::text(96, 4, title, ui::DIM, 1);
        let top = 16usize;
        let lane_h = 36usize;
        let judge_x = 52usize;
        let px = 4usize; // px per column; spawn at judge + 45*4 = 232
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
            ui::rect(judge_x, y0, 208, 1, ui::DIM);
            ui::rect(judge_x, y0 + lane_h - 1, 208, 1, ui::DIM);
            // True note head crossing the judgment line -> hit flash.
            // Re-articulated segments of a hold note are bridged by
            // effective(), so they neither flash nor break the bar;
            // while a hold crosses the line the zone glows steadily.
            let (_, v_now, head_now) = self.effective(lane, RHYTHM_TRAVEL_COLS);
            if v_now > 0 && head_now {
                self.flash[lane] = 6;
            }
            if self.flash[lane] > 0 {
                self.flash[lane] -= 1;
                ui::rect(judge_x - 3, y0 + 1, 7, lane_h - 2, 0xFFFF);
            } else if v_now > 0 && !muted {
                // Hold note on the line: steady dim lane-colour glow.
                let glow = (COLORS[lane] >> 1) & 0x7BEF;
                ui::rect(judge_x - 3, y0 + 1, 7, lane_h - 2, glow);
            }
            for age in 0..RHYTHM_TRAVEL_COLS + 4 {
                let (midi, vol, is_head) = self.effective(lane, age);
                if midi < 0 || vol == 0 {
                    continue;
                }
                let m = midi.clamp(24, 96) as usize;
                let y = y0 + (96 - m) * (lane_h - 8) / 72 + 3;
                // Note heads draw taller so hold starts read clearly.
                let h = if is_head {
                    7
                } else {
                    2 + (vol as usize).min(15) / 4 // 2..5 px
                };
                // age 0 = newest (spawn, right); age = TRAVEL = judgment
                // line; older notes continue left past the line, dimmed.
                let x = (judge_x as i32
                    + (RHYTHM_TRAVEL_COLS as i32 - age as i32) * px as i32)
                    as usize;
                let c = if muted || age > RHYTHM_TRAVEL_COLS {
                    ui::DIM
                } else {
                    COLORS[lane]
                };
                ui::rect(x, y + (7 - h) / 2 - 1, px, h, c);
            }
            // Judgment line on top of notes.
            ui::rect(judge_x, y0, 2, lane_h, ui::ACCENT);
        }
        ui::text(12, ui::H - 14, "X view  L lane  Y mute  ^v song", ui::DIM, 1);
        ui::viz_present();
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
            // Newest column at the left edge (next to the labels, where
            // the eye reads), older columns extending right. Hold
            // notes are bridged the same way as in rhythm view.
            for age in 0..COLS {
                let (midi, vol, is_head) = self.effective(lane, age);
                if midi < 0 || vol == 0 {
                    continue;
                }
                // Map midi 24..=96 onto the lane, high notes up.
                // Bar height capped at 3 px so always-on lanes
                // (triangle) don't merge into a solid block; note
                // heads draw 5 px so hold starts read clearly.
                let m = midi.clamp(24, 96) as usize;
                let y = y0 + (96 - m) * (lane_h - 6) / 72 + 2;
                let h = if is_head {
                    5
                } else {
                    1 + (vol as usize).min(15) / 6 // 1..3 px
                };
                let c = if muted { ui::DIM } else { COLORS[lane] };
                ui::rect(plot_x + age * col_w, y + (5 - h) / 2 - 1, col_w, h, c);
            }
            // Playhead: newest notes appear just right of this line.
            ui::rect(plot_x - 2, y0, 1, lane_h, ui::ACCENT);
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

/// Decode shadow regs $4000-$4015 (pitch) + APU levels word
/// (sounding/volume) into per-lane (midi, volume). A zero level
/// nibble means really silent, whatever the registers say.
pub fn decode(r: &[u8; 22], levels: u32) -> [(i16, u8); LANES] {
    let level = |lane: usize| ((levels >> (lane * 4)) & 0xF) as u8;
    let mut out = [(-1i16, 0u8); LANES];
    // Pulse 1/2: regs +2 period lo, +3 period hi
    for ch in 0..2 {
        let vol = level(ch);
        if vol == 0 {
            continue;
        }
        let base = ch * 4;
        let t = ((r[base + 3] as u16 & 0x07) << 8) | r[base + 2] as u16;
        if t < 8 {
            continue; // ultrasonic / muted by sweep range on hardware
        }
        out[ch] = (pulse_midi(t), vol);
    }
    // Triangle: $400A/B period (half pulse rate)
    if level(2) != 0 {
        let t = ((r[0x0B] as u16 & 0x07) << 8) | r[0x0A] as u16;
        if t >= 2 {
            out[2] = (pulse_midi(t) - 12, level(2));
        }
    }
    // Noise: $400E period index; pitch is a proxy
    if level(3) != 0 {
        let idx = (r[0x0E] & 0x0F) as i16;
        out[3] = (40 + (15 - idx), level(3));
    }
    // DPCM: activity/level from APU, no pitch
    if level(4) != 0 {
        out[4] = (36, level(4));
    }
    out
}
