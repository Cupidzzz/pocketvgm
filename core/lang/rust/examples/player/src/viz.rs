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

/// FamiStudio-style dark editor palette (RGB565).
const fn rgb(r: u16, g: u16, b: u16) -> u16 {
    ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
}
const FS_BG: u16 = rgb(0x1B, 0x1B, 0x22); // piano-roll backdrop
const FS_LANE_A: u16 = rgb(0x21, 0x21, 0x2A); // lane band, even
const FS_LANE_B: u16 = rgb(0x1E, 0x1E, 0x26); // lane band, odd
const FS_PANEL: u16 = rgb(0x2C, 0x2C, 0x38); // channel panel / toolbar
const FS_PANEL_SEL: u16 = rgb(0x3D, 0x3D, 0x52); // selected channel panel
const FS_GRID: u16 = rgb(0x30, 0x30, 0x3E); // beat grid lines
const FS_GRID_OCT: u16 = rgb(0x42, 0x42, 0x56); // octave lines
const FS_TEXT: u16 = rgb(0xD8, 0xD8, 0xE2);
const FS_TEXT_DIM: u16 = rgb(0x7A, 0x7A, 0x8C);
const FS_PLAYHEAD: u16 = rgb(0xFF, 0xC8, 0x40);
/// Channel colours, FamiStudio-like hues per 2A03 channel.
const COLORS: [u16; LANES] = [
    rgb(0xF5, 0x9E, 0x3C), // SQ1 orange
    rgb(0x3C, 0xC8, 0xF0), // SQ2 cyan
    rgb(0x58, 0xD0, 0x68), // TRI green
    rgb(0xC8, 0x68, 0xE8), // NOI purple
    rgb(0xF0, 0xD8, 0x48), // DMC yellow
];
/// Lighter top-edge / note-head variant per channel.
const COLORS_HI: [u16; LANES] = [
    rgb(0xFF, 0xC8, 0x78),
    rgb(0x90, 0xE4, 0xFF),
    rgb(0x98, 0xF0, 0xA4),
    rgb(0xE4, 0xA8, 0xFF),
    rgb(0xFF, 0xF0, 0x90),
];
const MUTED_NOTE: u16 = rgb(0x55, 0x55, 0x66);
/// Dark mortar / bottom-edge variant per channel (pixel bricks).
const COLORS_DARK: [u16; LANES] = [
    rgb(0x8A, 0x4E, 0x14), // SQ1
    rgb(0x16, 0x5E, 0x78), // SQ2
    rgb(0x24, 0x6E, 0x30), // TRI
    rgb(0x5E, 0x2E, 0x72), // NOI
    rgb(0x7A, 0x66, 0x14), // DMC
];
const MUTED_MORTAR: u16 = rgb(0x2E, 0x2E, 0x3A);

/// Layout shared by breakdown and rhythm views.
const TOP: usize = 18; // first lane y (below toolbar)
const LANE_H: usize = 38;
const LANE_GAP: usize = 2;
const PANEL_W: usize = 42; // left channel panel width
const PLOT_X: usize = 44; // piano-roll area starts here

fn lane_y(lane: usize) -> usize {
    TOP + lane * (LANE_H + LANE_GAP)
}

/// Toolbar header + footer hint bar, editor style.
fn chrome(title: &str, mode: &str) {
    ui::rect(0, 0, ui::W, 16, FS_PANEL);
    ui::rect(0, 16, ui::W, 1, FS_GRID_OCT);
    ui::rect(4, 4, 8, 8, FS_PLAYHEAD);
    ui::text(16, 4, mode, FS_TEXT, 1);
    ui::text(16 + mode.len() * 8 + 8, 4, title, FS_TEXT_DIM, 1);
    ui::rect(0, ui::H - 16, ui::W, 16, FS_PANEL);
    ui::rect(0, ui::H - 17, ui::W, 1, FS_GRID_OCT);
    ui::text(8, ui::H - 12, "X view  L lane  Y mute  ^v song", FS_TEXT_DIM, 1);
}

/// Left channel panel: colour chip, name, mute dimming +
/// strikethrough, selected channel highlighted.
fn channel_panel(viz: &Viz, lane: usize) {
    let y0 = lane_y(lane);
    let muted = viz.mask >> lane & 1 == 0;
    let selected = lane == viz.selected;
    let bg = if selected { FS_PANEL_SEL } else { FS_PANEL };
    ui::rect(0, y0, PANEL_W, LANE_H, bg);
    if selected {
        ui::rect(0, y0, 3, LANE_H, COLORS[lane]);
    }
    // Channel colour chip (grey when muted).
    let chip = if muted { MUTED_NOTE } else { COLORS[lane] };
    ui::rect(6, y0 + LANE_H / 2 - 5, 9, 9, chip);
    ui::rect(6, y0 + LANE_H / 2 - 5, 9, 2, if muted { FS_TEXT_DIM } else { COLORS_HI[lane] });
    // Brick mortar on the chip, matching the note style.
    let chip_mortar = if muted { MUTED_MORTAR } else { COLORS_DARK[lane] };
    ui::rect(10, y0 + LANE_H / 2 - 5, 1, 9, chip_mortar);
    ui::rect(6, y0 + LANE_H / 2 + 3, 9, 1, chip_mortar);
    let label_color = if muted { FS_TEXT_DIM } else { FS_TEXT };
    ui::text(18, y0 + LANE_H / 2 - 4, LABELS[lane], label_color, 1);
    if muted {
        // Strikethrough over the name, editor-style disabled channel.
        ui::rect(18, y0 + LANE_H / 2, 24, 1, FS_TEXT_DIM);
    }
}

/// Piano-roll lane backdrop: alternating band, vertical beat grid
/// every 15 columns, horizontal octave lines (midi % 12 == 0),
/// centre (midi 60) line brighter.
fn lane_grid(lane: usize, plot_w: usize, col_px: usize, cols: usize) {
    let y0 = lane_y(lane);
    let band = if lane % 2 == 0 { FS_LANE_A } else { FS_LANE_B };
    ui::rect(PLOT_X, y0, plot_w, LANE_H, band);
    for c in (0..=cols).step_by(15) {
        ui::rect(PLOT_X + c * col_px, y0, 1, LANE_H, FS_GRID);
    }
    for oct in 0..=6usize {
        let midi = 24 + oct * 12; // 24,36,...,96
        let y = pitch_y(y0, midi as i16);
        let c = if midi == 60 { FS_GRID_OCT } else { FS_GRID };
        ui::rect(PLOT_X, y, plot_w, 1, c);
    }
    ui::rect(PLOT_X, y0 + LANE_H - 1, plot_w, 1, FS_GRID);
}

/// Y of a midi note's block centre inside a lane (24..=96 range).
fn pitch_y(y0: usize, midi: i16) -> usize {
    let m = midi.clamp(24, 96) as usize;
    y0 + (96 - m) * (LANE_H - 8) / 72 + 4
}

/// Pixel-brick note column (design 3): chunky solid channel-colour
/// block with a dark bottom edge and dark vertical mortar lines
/// segmenting long notes into ~12 px bricks. Mortar phase is keyed
/// to the sample's age, so the brick pattern is attached to the
/// note samples and travels with them while scrolling instead of
/// sliding through the note. Heads are brighter/taller and carry a
/// small light highlight dash near the top, like the mockup.
fn note_block(
    x: usize,
    y_center: usize,
    w: usize,
    lane: usize,
    vol: u8,
    is_head: bool,
    muted: bool,
    age: usize,
) {
    // Chunkier than the old bars; volume adds at most 2 px so
    // adjacent pitch rows are not buried.
    let h = if is_head {
        8
    } else {
        5 + (vol as usize).min(15) / 6 // 5..7 px
    };
    let y = y_center + (8 - h) / 2 - 3;
    let (body, edge, mortar) = if muted {
        (MUTED_NOTE, FS_TEXT_DIM, MUTED_MORTAR)
    } else if is_head {
        (COLORS_HI[lane], 0xFFFF, COLORS_DARK[lane])
    } else {
        (COLORS[lane], COLORS_HI[lane], COLORS_DARK[lane])
    };
    ui::rect(x, y, w, h, body);
    // Light top edge + dark bottom edge give the brick its bevel.
    ui::rect(x, y, w, 1, edge);
    ui::rect(x, y + h - 1, w, 1, mortar);
    // Mortar line every ~12 px: breakdown columns are 2 px
    // (6 cols/brick), rhythm columns 4 px (3 cols/brick).
    let seg_cols = (12 / w).max(1);
    if age % seg_cols == seg_cols - 1 {
        let mw = if w >= 4 { 2 } else { 1 };
        ui::rect(x + w - mw, y, mw, h, mortar);
    }
    if is_head && w >= 2 {
        // Highlight dash near the top of the head brick.
        ui::rect(x, y + 2, w.min(4), 2, 0xFFFF);
    }
}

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
        ui::viz_begin_bg(FS_BG);
        chrome(title, "RHYTHM");
        let judge_x = 56usize;
        let px = 4usize; // px per column; spawn at judge + 45*4 = 236
        let plot_w = ui::W - PLOT_X - 2;
        for lane in 0..LANES {
            let y0 = lane_y(lane);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane);
            lane_grid(lane, plot_w, px, RHYTHM_TRAVEL_COLS + 4);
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
                ui::rect(judge_x - 3, y0 + 1, 7, LANE_H - 2, 0xFFFF);
            } else if v_now > 0 && !muted {
                // Hold note on the line: steady dim lane-colour glow.
                let glow = (COLORS[lane] >> 1) & 0x7BEF;
                ui::rect(judge_x - 3, y0 + 1, 7, LANE_H - 2, glow);
            }
            for age in 0..RHYTHM_TRAVEL_COLS + 4 {
                let (midi, vol, is_head) = self.effective(lane, age);
                if midi < 0 || vol == 0 {
                    continue;
                }
                // age 0 = newest (spawn, right); age = TRAVEL =
                // judgment line; older notes continue left, dimmed.
                let x = (judge_x as i32
                    + (RHYTHM_TRAVEL_COLS as i32 - age as i32) * px as i32)
                    as usize;
                if x < PLOT_X {
                    continue;
                }
                note_block(
                    x,
                    pitch_y(y0, midi),
                    px,
                    lane,
                    vol,
                    is_head,
                    muted || age > RHYTHM_TRAVEL_COLS,
                    age,
                );
            }
            // Judgment line on top of notes.
            ui::rect(judge_x, y0, 2, LANE_H, FS_PLAYHEAD);
        }
        ui::viz_present();
    }

    pub fn draw(&self, title: &str) {
        ui::viz_begin_bg(FS_BG);
        chrome(title, "PIANO ROLL");
        let plot_w = COLS * 2; // 2 px per column, ends at 252
        let col_w = 2usize;
        for lane in 0..LANES {
            let y0 = lane_y(lane);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane);
            lane_grid(lane, plot_w, col_w, COLS);
            // Newest column at the playhead (left edge of the roll,
            // next to the channel panel), older columns extending
            // right. Hold notes bridged as in rhythm view.
            for age in 0..COLS {
                let (midi, vol, is_head) = self.effective(lane, age);
                if midi < 0 || vol == 0 {
                    continue;
                }
                note_block(
                    PLOT_X + age * col_w,
                    pitch_y(y0, midi),
                    col_w,
                    lane,
                    vol,
                    is_head,
                    muted,
                    age,
                );
            }
        }
        // Playhead: bright line + triangle marker at the top,
        // spanning all lanes like an editor cursor.
        let lanes_h = LANES * (LANE_H + LANE_GAP) - LANE_GAP;
        ui::rect(PLOT_X - 1, TOP, 2, lanes_h, FS_PLAYHEAD);
        for i in 0..5usize {
            ui::rect(PLOT_X - 4 + i, TOP - 1 + i, 9 - 2 * i, 1, FS_PLAYHEAD);
        }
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
