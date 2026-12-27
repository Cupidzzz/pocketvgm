//! NSF channel-breakdown view (viz): 2A03 lanes plus expansion-chip
//! lanes (VRC6/FDS/Sunsoft 5B/VRC7) with scrolling note bars, layout A
//! (dynamic compression: all lanes visible, lane height shrinks as
//! the lane count grows). Pitch comes from register shadows in
//! chipbox (APU words 0x50-0x55, expansion bytes words 0x5C-0x66);
//! sounding/volume comes from real channel state: APU levels word
//! 0x57 and expansion peak levels words 0x5A/0x5B (peak since last
//! read, so duty/phase gating cannot alias a sounding note to
//! silence, and expired envelopes read as silence). VRC7 has no
//! per-channel hardware output (shared OPL3), so its level is
//! synthesized from shadow key/volume with a short release decay;
//! percussive patches decaying under a held key will overhang.
//! Note style: editor blocks (solid block, light top edge, head
//! highlight), FamiStudio-style chrome.

use crate::ui;

/// History columns kept per lane; one column is sampled per viz tick
/// (~30 Hz from song_loop), so the window covers about 3.5 seconds.
pub const COLS: usize = 104;
/// 5 APU + 3 VRC6 + 1 FDS + 3 5B + 6 VRC7.
pub const MAX_LANES: usize = 18;

// Lane kinds. 0-4: APU SQ1/SQ2/TRI/NOI/DMC. 5-7: VRC6 pulse1/pulse2/
// saw. 8: FDS. 9-11: 5B A/B/C. 12-17: VRC7 ch0-5. Expansion kind-5
// is the channel's bit in chipbox mask/level register 0x59/0x5A.
const LABELS: [&str; MAX_LANES] = [
    "SQ1", "SQ2", "TRI", "NOI", "DMC", "V61", "V62", "V6S", "FDS", "5BA",
    "5BB", "5BC", "V71", "V72", "V73", "V74", "V75", "V76",
];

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
/// Channel colours per lane kind.
const COLORS: [u16; MAX_LANES] = [
    rgb(0xF5, 0x9E, 0x3C), // SQ1 orange
    rgb(0x3C, 0xC8, 0xF0), // SQ2 cyan
    rgb(0x58, 0xD0, 0x68), // TRI green
    rgb(0xC8, 0x68, 0xE8), // NOI purple
    rgb(0xF0, 0xD8, 0x48), // DMC yellow
    rgb(0xF0, 0x50, 0x60), // VRC6 pulse1 red-pink
    rgb(0xE8, 0x50, 0xB0), // VRC6 pulse2 magenta
    rgb(0xA8, 0xE0, 0x40), // VRC6 saw lime
    rgb(0x30, 0xD8, 0xB8), // FDS teal
    rgb(0xF0, 0xB0, 0x30), // 5B A amber
    rgb(0xE0, 0x78, 0x30), // 5B B burnt orange
    rgb(0xC8, 0x98, 0x48), // 5B C tan
    rgb(0x50, 0x90, 0xF0), // VRC7 ch0 blue
    rgb(0x60, 0x70, 0xF0), // VRC7 ch1 indigo
    rgb(0x90, 0x60, 0xE8), // VRC7 ch2 violet
    rgb(0xB0, 0x58, 0xD8), // VRC7 ch3 purple
    rgb(0x40, 0xB8, 0xE0), // VRC7 ch4 sky
    rgb(0x70, 0xA8, 0xF8), // VRC7 ch5 light blue
];
/// Lighter top-edge / note-head variant per channel.
const COLORS_HI: [u16; MAX_LANES] = [
    rgb(0xFF, 0xC8, 0x78),
    rgb(0x90, 0xE4, 0xFF),
    rgb(0x98, 0xF0, 0xA4),
    rgb(0xE4, 0xA8, 0xFF),
    rgb(0xFF, 0xF0, 0x90),
    rgb(0xFF, 0x98, 0xA4),
    rgb(0xFF, 0x98, 0xD8),
    rgb(0xD0, 0xF8, 0x90),
    rgb(0x90, 0xF8, 0xE0),
    rgb(0xFF, 0xD8, 0x88),
    rgb(0xF8, 0xB0, 0x78),
    rgb(0xE8, 0xC8, 0x90),
    rgb(0x98, 0xC0, 0xFF),
    rgb(0xA8, 0xB0, 0xFF),
    rgb(0xC0, 0xA8, 0xFF),
    rgb(0xD8, 0xA0, 0xF0),
    rgb(0x98, 0xE0, 0xF8),
    rgb(0xB0, 0xD0, 0xFF),
];
const MUTED_NOTE: u16 = rgb(0x55, 0x55, 0x66);
/// Dark bottom-edge variant per channel (editor block border).
const COLORS_DARK: [u16; MAX_LANES] = [
    rgb(0x8A, 0x4E, 0x14), // SQ1
    rgb(0x16, 0x5E, 0x78), // SQ2
    rgb(0x24, 0x6E, 0x30), // TRI
    rgb(0x5E, 0x2E, 0x72), // NOI
    rgb(0x7A, 0x66, 0x14), // DMC
    rgb(0x7A, 0x24, 0x30), // VRC6 pulse1
    rgb(0x72, 0x24, 0x54), // VRC6 pulse2
    rgb(0x4E, 0x6E, 0x18), // VRC6 saw
    rgb(0x14, 0x6E, 0x5C), // FDS
    rgb(0x7A, 0x54, 0x10), // 5B A
    rgb(0x72, 0x3A, 0x12), // 5B B
    rgb(0x64, 0x4A, 0x1E), // 5B C
    rgb(0x24, 0x44, 0x7A), // VRC7 ch0
    rgb(0x2C, 0x34, 0x7A), // VRC7 ch1
    rgb(0x44, 0x2C, 0x72), // VRC7 ch2
    rgb(0x56, 0x28, 0x6A), // VRC7 ch3
    rgb(0x1C, 0x58, 0x70), // VRC7 ch4
    rgb(0x34, 0x50, 0x7C), // VRC7 ch5
];

/// Layout shared by breakdown and rhythm views.
const TOP: usize = 18; // first lane y (below toolbar)
const LANE_GAP: usize = 2;
const PANEL_W: usize = 42; // left channel panel width
const PLOT_X: usize = 44; // piano-roll area starts here

/// Layout A: every lane visible; height compresses with lane count.
/// 5 lanes keep the original 38 px; 6-8 lanes (VRC6/FDS/5B) barely
/// compress (32/27/23), 11 lanes (VRC7) get 16 px.
fn lane_h(count: usize) -> usize {
    if count <= 5 {
        return 38;
    }
    let avail = ui::H - 17 - TOP; // above footer hint bar
    (avail - (count - 1) * LANE_GAP) / count
}

fn lane_y(lane: usize, h: usize) -> usize {
    TOP + lane * (h + LANE_GAP)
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
fn channel_panel(viz: &Viz, lane: usize, h: usize) {
    let kind = viz.lanes[lane] as usize;
    let y0 = lane_y(lane, h);
    let muted = viz.mask >> lane & 1 == 0;
    let selected = lane == viz.selected;
    let bg = if selected { FS_PANEL_SEL } else { FS_PANEL };
    ui::rect(0, y0, PANEL_W, h, bg);
    if selected {
        ui::rect(0, y0, 3, h, COLORS[kind]);
    }
    // Channel colour chip (grey when muted); shrinks with the lane.
    let chip_h = if h >= 24 { 9 } else { h - 4 };
    let chip_y = y0 + h / 2 - chip_h / 2;
    let chip = if muted { MUTED_NOTE } else { COLORS[kind] };
    ui::rect(6, chip_y, 9, chip_h, chip);
    ui::rect(6, chip_y, 9, 2, if muted { FS_TEXT_DIM } else { COLORS_HI[kind] });
    let label_color = if muted { FS_TEXT_DIM } else { FS_TEXT };
    ui::text(18, y0 + h / 2 - 4, LABELS[kind], label_color, 1);
    if muted {
        // Strikethrough over the name, editor-style disabled channel.
        ui::rect(18, y0 + h / 2, 24, 1, FS_TEXT_DIM);
    }
}

/// Piano-roll lane backdrop: alternating band, vertical beat grid
/// every 15 columns, horizontal octave lines (midi % 12 == 0),
/// centre (midi 60) line brighter.
fn lane_grid(lane: usize, h: usize, plot_w: usize, col_px: usize, cols: usize) {
    let y0 = lane_y(lane, h);
    let band = if lane % 2 == 0 { FS_LANE_A } else { FS_LANE_B };
    ui::rect(PLOT_X, y0, plot_w, h, band);
    for c in (0..=cols).step_by(15) {
        ui::rect(PLOT_X + c * col_px, y0, 1, h, FS_GRID);
    }
    for oct in 0..=6usize {
        let midi = 24 + oct * 12; // 24,36,...,96
        let y = pitch_y(y0, h, midi as i16);
        let c = if midi == 60 { FS_GRID_OCT } else { FS_GRID };
        ui::rect(PLOT_X, y, plot_w, 1, c);
    }
    ui::rect(PLOT_X, y0 + h - 1, plot_w, 1, FS_GRID);
}

/// Y of a midi note's block centre inside a lane (24..=96 range).
fn pitch_y(y0: usize, h: usize, midi: i16) -> usize {
    let m = midi.clamp(24, 96) as usize;
    let pad = if h >= 24 { 4 } else { 2 };
    y0 + (96 - m) * (h - 2 * pad) / 72 + pad
}

/// Editor-block note column: solid channel-colour block with a
/// light top edge and dark bottom edge; heads are brighter/taller
/// with a small white highlight dash near the top. No texture, so
/// long notes read as one clean bar at any lane height.
fn note_block(
    x: usize,
    y_center: usize,
    w: usize,
    kind: usize,
    lane_h_px: usize,
    vol: u8,
    is_head: bool,
    muted: bool,
) {
    let max_h = lane_h_px.saturating_sub(2).max(3);
    let h = if is_head {
        8.min(max_h)
    } else {
        (5 + (vol as usize).min(15) / 6).min(max_h) // 5..7 px
    };
    let y = y_center + (8 - h.min(8)) / 2 - 3;
    let (body, edge, border) = if muted {
        (MUTED_NOTE, FS_TEXT_DIM, rgb(0x2E, 0x2E, 0x3A))
    } else if is_head {
        (COLORS_HI[kind], 0xFFFF, COLORS_DARK[kind])
    } else {
        (COLORS[kind], COLORS_HI[kind], COLORS_DARK[kind])
    };
    ui::rect(x, y, w, h, body);
    ui::rect(x, y, w, 1, edge);
    ui::rect(x, y + h - 1, w, 1, border);
    if is_head && w >= 2 && h >= 5 {
        // Highlight dash near the top of the head block.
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
    flash: [u8; MAX_LANES],
    pub selected: usize,
    /// Channel enable mask, bit per display lane (1 = audible).
    /// Firmware mirrors it to chipbox 0x56 (APU) and 0x59 (expansion).
    pub mask: u32,
    /// Lane kinds in display order (see LABELS), lane_count used.
    lanes: [u8; MAX_LANES],
    pub lane_count: usize,
    /// Ring of (midi, volume); midi < 0 means silent that tick.
    hist: [[(i16, u8); COLS]; MAX_LANES],
    head: usize,
    /// Synthesized VRC7 levels (release decay after key-off).
    vrc7_level: [u8; 6],
}

impl Viz {
    /// Lane set follows the NSF expansion byte (0x7B): plain 2A03
    /// files keep the five-lane look; each expansion chip appends
    /// its channels (VRC6 3, FDS 1, 5B 3, VRC7 6).
    pub fn new(expansion: u8) -> Viz {
        let mut lanes = [0u8; MAX_LANES];
        let mut n = 0usize;
        for k in 0..5u8 {
            lanes[n] = k;
            n += 1;
        }
        if expansion & 0x01 != 0 {
            for k in 5..8u8 {
                lanes[n] = k;
                n += 1;
            }
        }
        if expansion & 0x04 != 0 {
            lanes[n] = 8;
            n += 1;
        }
        if expansion & 0x20 != 0 {
            for k in 9..12u8 {
                lanes[n] = k;
                n += 1;
            }
        }
        if expansion & 0x02 != 0 {
            for k in 12..18u8 {
                lanes[n] = k;
                n += 1;
            }
        }
        Viz {
            on: false,
            rhythm: false,
            flash: [0; MAX_LANES],
            selected: 0,
            mask: (1u32 << n) - 1,
            lanes,
            lane_count: n,
            hist: [[(-1, 0); COLS]; MAX_LANES],
            head: 0,
            vrc7_level: [0; 6],
        }
    }

    /// APU mask for chipbox 0x56 (display lanes 0-4 are the APU).
    pub fn apu_mask(&self) -> u32 {
        self.mask & 0x1F
    }

    /// Expansion mask for chipbox 0x59 (kind-5 = channel bit).
    pub fn exp_mask(&self) -> u32 {
        // Absent chips stay enabled so viz mutes never leak into
        // VGM playback of AY/FDS/VRC6/VRC7 after an NSF.
        let mut m = 0x1FFFu32;
        for lane in 5..self.lane_count {
            if self.mask >> lane & 1 == 0 {
                m &= !(1 << (self.lanes[lane] - 5));
            }
        }
        m
    }

    pub fn clear_history(&mut self) {
        self.hist = [[(-1, 0); COLS]; MAX_LANES];
        self.head = 0;
        self.vrc7_level = [0; 6];
    }

    /// Sample shadow registers + real channel levels, append a column.
    /// `exp` is the 44-byte expansion shadow (words 0x5C-0x66),
    /// `exp_peaks` the 13 peak levels (words 0x5A/0x5B).
    pub fn sample(
        &mut self,
        regs: &[u8; 22],
        levels: u32,
        exp: &[u8; 44],
        exp_peaks: &[u8; 13],
    ) {
        let apu = decode(regs, levels);
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane];
            self.hist[lane][self.head] = if kind < 5 {
                apu[kind as usize]
            } else {
                self.decode_exp(kind, exp, exp_peaks)
            };
        }
        self.head = (self.head + 1) % COLS;
    }

    fn decode_exp(
        &mut self,
        kind: u8,
        s: &[u8; 44],
        peaks: &[u8; 13],
    ) -> (i16, u8) {
        let peak = peaks[(kind - 5) as usize];
        match kind {
            // VRC6 pulse1/2: shadow {ctrl, per_lo, per_hi|en}
            5 | 6 => {
                let b = (kind - 5) as usize * 3;
                let ctrl = s[b];
                let t = ((s[b + 2] as u16 & 0x0F) << 8) | s[b + 1] as u16;
                // Silent if disabled, volume 0, DC mode (ctrl bit7,
                // constant level, not a note), ultrasonic, or the
                // real output peak says nothing sounded.
                if s[b + 2] & 0x80 == 0 || ctrl & 0x0F == 0 || ctrl & 0x80 != 0
                    || t < 8 || peak == 0
                {
                    return (-1, 0);
                }
                (pulse_midi(t), peak)
            }
            // VRC6 saw: shadow {rate, per_lo, per_hi|en}, divider 14
            // (pulse table is divider 16, so scale t by 7/8).
            7 => {
                let rate = s[6] & 0x3F;
                let t = ((s[8] as u16 & 0x0F) << 8) | s[7] as u16;
                if s[8] & 0x80 == 0 || rate < 2 || t < 8 || peak == 0 {
                    return (-1, 0);
                }
                (pulse_midi(t * 7 / 8), peak)
            }
            // FDS: shadow {$4080, $4082, $4083, $4089}. Peak is the
            // real wavetable output, so envelope decay to zero,
            // halt/DC and silent tables all read as silence.
            8 => {
                let p = ((s[11] as u16 & 0x0F) << 8) | s[10] as u16;
                if s[11] & 0x80 != 0 || s[12] & 0x80 != 0 || p == 0 || peak == 0 {
                    return (-1, 0);
                }
                (fds_midi(p), peak)
            }
            // Sunsoft 5B A/B/C: AY regs in shadow[13..26]. Tone must
            // be enabled in the mixer (bit clear) and the real
            // channel peak nonzero (envelope end = silence).
            9..=11 => {
                let c = (kind - 9) as usize;
                let period =
                    ((s[14 + 2 * c] as u16 & 0x0F) << 8) | s[13 + 2 * c] as u16;
                let tone_disabled = s[13 + 7] >> c & 1 != 0;
                if tone_disabled || period < 2 || peak == 0 {
                    return (-1, 0);
                }
                // f = CPU/(32*P); pulse table t: 16*(t+1) = 32*P.
                (pulse_midi(2 * period - 1), peak)
            }
            // VRC7 ch0-5: shadow $10-15, $20-25, $30-35 at 26/32/38.
            // No per-channel hardware level: key + volume, with a
            // short release decay after key-off.
            _ => {
                let c = (kind - 12) as usize;
                let fnum = s[26 + c] as u16 | ((s[32 + c] as u16 & 1) << 8);
                let block = (s[32 + c] >> 1) & 7;
                let key = s[32 + c] & 0x10 != 0;
                let att = s[38 + c] & 0x0F;
                if key && fnum > 0 {
                    // att 15 is quiet, not silent: keep a floor.
                    self.vrc7_level[c] = ((15 - att) * 14 / 15 + 1) as u8;
                } else {
                    self.vrc7_level[c] = self.vrc7_level[c].saturating_sub(2);
                }
                let vol = self.vrc7_level[c];
                if vol == 0 || fnum == 0 {
                    return (-1, 0);
                }
                (vrc7_midi((fnum as u32) << block), vol)
            }
        }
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
        let h = lane_h(self.lane_count);
        let judge_x = 56usize;
        let px = 4usize; // px per column; spawn at judge + 45*4 = 236
        let plot_w = ui::W - PLOT_X - 2;
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane] as usize;
            let y0 = lane_y(lane, h);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane, h);
            lane_grid(lane, h, plot_w, px, RHYTHM_TRAVEL_COLS + 4);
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
                ui::rect(judge_x - 3, y0 + 1, 7, h - 2, 0xFFFF);
            } else if v_now > 0 && !muted {
                // Hold note on the line: steady dim lane-colour glow.
                let glow = (COLORS[kind] >> 1) & 0x7BEF;
                ui::rect(judge_x - 3, y0 + 1, 7, h - 2, glow);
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
                    pitch_y(y0, h, midi),
                    px,
                    kind,
                    h,
                    vol,
                    is_head,
                    muted || age > RHYTHM_TRAVEL_COLS,
                );
            }
            // Judgment line on top of notes.
            ui::rect(judge_x, y0, 2, h, FS_PLAYHEAD);
        }
        ui::viz_present();
    }

    pub fn draw(&self, title: &str) {
        ui::viz_begin_bg(FS_BG);
        chrome(title, "PIANO ROLL");
        let h = lane_h(self.lane_count);
        let plot_w = COLS * 2; // 2 px per column, ends at 252
        let col_w = 2usize;
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane] as usize;
            let y0 = lane_y(lane, h);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane, h);
            lane_grid(lane, h, plot_w, col_w, COLS);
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
                    pitch_y(y0, h, midi),
                    col_w,
                    kind,
                    h,
                    vol,
                    is_head,
                    muted,
                );
            }
        }
        // Playhead: bright line + triangle marker at the top,
        // spanning all lanes like an editor cursor.
        let lanes_h = self.lane_count * (h + LANE_GAP) - LANE_GAP;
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

/// FDS freq register thresholds for midi 24..=96: f = CPU*p/4194304,
/// p = 1031 at A440 (midi 69). Table is ascending.
const FDS_P: [u16; 73] = [
    77, 81, 86, 91, 97, 102, 108, 115, 122, 129, 137, 145, 153, 162, 172,
    182, 193, 205, 217, 230, 243, 258, 273, 289, 307, 325, 344, 365, 386,
    409, 433, 459, 487, 516, 546, 579, 613, 649, 688, 729, 772, 818, 867,
    919, 973, 1031, 1092, 1157, 1226, 1299, 1376, 1458, 1545, 1637, 1734,
    1837, 1946, 2062, 2185, 2315, 2452, 2598, 2752, 2916, 3090, 3273,
    3468, 3674, 3893, 4124, 4369, 4629, 4904,
];

fn fds_midi(p: u16) -> i16 {
    let mut best = 0usize;
    let mut best_err = u32::MAX;
    for (i, &th) in FDS_P.iter().enumerate() {
        let err = (th as i32 - p as i32).unsigned_abs();
        if err < best_err {
            best_err = err;
            best = i;
        }
    }
    24 + best as i16
}

/// VRC7 (fnum << block) thresholds for midi 24..=108:
/// f = (3579545/72) * fnum / 2^(19-block), fnum<<block = 4640 at
/// A440 (fnum 290, block 4). Table is ascending.
const VRC7_V: [u32; 85] = [
    345, 365, 387, 410, 435, 460, 488, 517, 547, 580, 614, 651, 690, 731,
    774, 820, 869, 921, 975, 1033, 1095, 1160, 1229, 1302, 1379, 1462,
    1548, 1640, 1738, 1841, 1951, 2067, 2190, 2320, 2458, 2604, 2759,
    2923, 3097, 3281, 3476, 3683, 3902, 4134, 4380, 4640, 4916, 5208,
    5518, 5846, 6194, 6562, 6952, 7366, 7804, 8268, 8759, 9280, 9832,
    10416, 11036, 11692, 12387, 13124, 13904, 14731, 15607, 16535,
    17518, 18560, 19664, 20833, 22072, 23384, 24775, 26248, 27809,
    29462, 31214, 33070, 35037, 37120, 39327, 41666, 44143,
];

fn vrc7_midi(v: u32) -> i16 {
    let mut best = 0usize;
    let mut best_err = u32::MAX;
    for (i, &th) in VRC7_V.iter().enumerate() {
        let err = th.abs_diff(v);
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
pub fn decode(r: &[u8; 22], levels: u32) -> [(i16, u8); 5] {
    let level = |lane: usize| ((levels >> (lane * 4)) & 0xF) as u8;
    let mut out = [(-1i16, 0u8); 5];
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

#[cfg(test)]
mod tests {
    use super::*;

    fn exp_sample(expansion: u8, shadow: [u8; 44], peaks: [u8; 13]) -> Viz {
        let mut viz = Viz::new(expansion);
        viz.sample(&[0; 22], 0, &shadow, &peaks);
        viz
    }

    #[test]
    fn lane_sets_follow_expansion() {
        assert_eq!(Viz::new(0).lane_count, 5);
        assert_eq!(Viz::new(0x01).lane_count, 8); // VRC6
        assert_eq!(Viz::new(0x04).lane_count, 6); // FDS
        assert_eq!(Viz::new(0x20).lane_count, 8); // 5B
        assert_eq!(Viz::new(0x02).lane_count, 11); // VRC7
        assert_eq!(Viz::new(0x27).lane_count, 18); // all
        assert_eq!(lane_h(5), 38);
        assert_eq!(lane_h(6), 32);
        assert_eq!(lane_h(8), 23);
        assert_eq!(lane_h(11), 16);
        // Every lane fits above the footer at any count.
        for n in 5..=18 {
            assert!(TOP + n * lane_h(n) + (n - 1) * LANE_GAP <= ui::H - 17);
        }
    }

    #[test]
    fn masks_map_to_chipbox_bits() {
        let mut viz = Viz::new(0x02); // VRC7 lanes 5..11
        viz.mask &= !(1 << 5); // mute VRC7 ch0
        viz.mask &= !(1 << 0); // mute SQ1
        assert_eq!(viz.apu_mask(), 0x1E);
        assert_eq!(viz.exp_mask(), 0x1FFF & !(1 << 7));
    }

    #[test]
    fn vrc6_pulse_a440_and_silence_rules() {
        let mut s = [0u8; 44];
        let mut peaks = [0u8; 13];
        // Pulse1: vol 15 duty 2, period 253 (A440), enabled.
        s[0] = 0x2F;
        s[1] = 253;
        s[2] = 0x80;
        peaks[0] = 15;
        let viz = exp_sample(0x01, s, peaks);
        assert_eq!(viz.at_age(5, 0), (69, 15));
        // Peak zero (nothing really sounded) = silent.
        peaks[0] = 0;
        let viz = exp_sample(0x01, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
        // DC mode is not a note even with output peak.
        s[0] = 0xAF;
        peaks[0] = 15;
        let viz = exp_sample(0x01, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
    }

    #[test]
    fn vrc6_saw_a440() {
        let mut s = [0u8; 44];
        let mut peaks = [0u8; 13];
        s[6] = 20; // rate
        s[7] = (290u16 & 0xFF) as u8;
        s[8] = 0x80 | (290 >> 8) as u8;
        peaks[2] = 10;
        let viz = exp_sample(0x01, s, peaks);
        assert_eq!(viz.at_age(7, 0).0, 69);
    }

    #[test]
    fn fds_a440_and_halt() {
        let mut s = [0u8; 44];
        let mut peaks = [0u8; 13];
        s[10] = (1031u16 & 0xFF) as u8;
        s[11] = (1031 >> 8) as u8;
        peaks[3] = 12;
        let viz = exp_sample(0x04, s, peaks);
        assert_eq!(viz.at_age(8 - 3, 0), (69, 12)); // lane 5 = FDS
        s[11] |= 0x80; // halt
        let viz = exp_sample(0x04, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
    }

    #[test]
    fn five_b_a440_and_mixer() {
        let mut s = [0u8; 44];
        let mut peaks = [0u8; 13];
        // Tone A period 127 (A440), mixer: tone A on, noise off.
        s[13] = 127;
        s[13 + 7] = 0b0011_1110;
        peaks[4] = 15;
        let viz = exp_sample(0x20, s, peaks);
        assert_eq!(viz.at_age(5, 0), (69, 15));
        // Tone A disabled in mixer = no pitched note (DC/noise only).
        s[13 + 7] = 0b0011_1111;
        let viz = exp_sample(0x20, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
    }

    #[test]
    fn vrc7_a440_key_and_release() {
        let mut s = [0u8; 44];
        let peaks = [0u8; 13];
        // ch0: fnum 290, block 4, key on, volume att 0.
        s[26] = (290u16 & 0xFF) as u8;
        s[32] = 0x10 | (4 << 1) | 1;
        s[38] = 0x10;
        let mut viz = Viz::new(0x02);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.at_age(5, 0), (69, 15));
        // Key off: release tail decays, then silence (no false sustain).
        s[32] = (4 << 1) | 1;
        for _ in 0..3 {
            viz.sample(&[0; 22], 0, &s, &peaks);
        }
        assert!(viz.at_age(5, 0).1 > 0 && viz.at_age(5, 0).1 < 15);
        for _ in 0..10 {
            viz.sample(&[0; 22], 0, &s, &peaks);
        }
        assert_eq!(viz.at_age(5, 0), (-1, 0));
    }

    #[test]
    fn bridged_hold_and_true_head() {
        // Synthetic history: note, 3 silent cols, same note again
        // (re-articulated hold: bridged, second segment not a head),
        // then a long gap and a pitch change (true head).
        let mut viz = Viz::new(0);
        let mut push = |viz: &mut Viz, midi: i16, vol: u8| {
            viz.hist[0][viz.head] = (midi, vol);
            viz.head = (viz.head + 1) % COLS;
        };
        for _ in 0..6 {
            push(&mut viz, 69, 12);
        }
        for _ in 0..3 {
            push(&mut viz, -1, 0);
        }
        for _ in 0..6 {
            push(&mut viz, 69, 12);
        }
        // Newest segment head is at age 5: bridged, not a head.
        let (_, _, head) = viz.effective(0, 5);
        assert!(!head);
        // Gap column age 7 is bridged into the hold.
        assert_eq!(viz.effective(0, 7).0, 69);
        for _ in 0..8 {
            push(&mut viz, -1, 0);
        }
        push(&mut viz, 72, 12);
        let (_, _, head) = viz.effective(0, 0);
        assert!(head);
    }
}
