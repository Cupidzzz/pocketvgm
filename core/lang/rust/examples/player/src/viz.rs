//! NSF channel-breakdown view (viz): 2A03 lanes plus expansion-chip
//! lanes (VRC6/FDS/Sunsoft 5B/VRC7/MMC5/N163) with scrolling note
//! bars, layout A (dynamic compression: all lanes visible, lane
//! height shrinks as the lane count grows). Pitch comes from
//! register shadows in chipbox (APU words 0x50-0x55, expansion
//! shadow 119 bytes at words 0x5C-0x79); sounding/volume comes from
//! real channel state: APU levels word 0x57 and expansion peak
//! levels words 0x5A/0x5B/0x7A (24 channels, peak since last
//! read, so duty/phase gating cannot alias a sounding note to
//! silence, and expired envelopes read as silence). VRC7 has no
//! per-channel hardware output (shared OPL3), so its level is
//! synthesized from shadow key/volume with a short release decay;
//! percussive patches decaying under a held key will overhang.
//! Note style: editor blocks (solid block, light top edge, head
//! highlight). Jungle theme (Camila-approved preview, no pitch
//! labels): left channel panel with waveform glyph + real level
//! bar, each lane a dark jungle scenery layer scrolling with the
//! notes, and a small pixel soldier at the playhead/judgment line
//! who fires on note onsets. Scenery turns off above 8 lanes so
//! compressed lanes stay readable; panel and soldier remain while
//! they fit. Level bars are mono (one bar per channel): the
//! hardware exposes one level per channel, no L/R split.

use crate::ui;

/// History columns kept per lane; one column is sampled per viz tick
/// (~30 Hz from song_loop), so the window covers about 3.5 seconds.
pub const COLS: usize = 104;
/// 5 APU + 3 VRC6 + 1 FDS + 3 5B + 6 VRC7 + 3 MMC5 + 8 N163.
pub const MAX_LANES: usize = 29;

// Lane kinds. 0-4: APU SQ1/SQ2/TRI/NOI/DMC. 5-7: VRC6 pulse1/pulse2/
// saw. 8: FDS. 9-11: 5B A/B/C. 12-17: VRC7 ch0-5. 18-20: MMC5
// pulse1/pulse2/PCM. 21-28: N163 slots 0-7. Expansion kind-5 is the
// channel's bit in chipbox mask register 0x59 (24 bits) and its
// index into the peak levels (words 0x5A/0x5B/0x7A).
const LABELS: [&str; MAX_LANES] = [
    "SQ1", "SQ2", "TRI", "NOI", "DMC", "V61", "V62", "V6S", "FDS", "5BA",
    "5BB", "5BC", "V71", "V72", "V73", "V74", "V75", "V76", "M51", "M52",
    "M5P", "N61", "N62", "N63", "N64", "N65", "N66", "N67", "N68",
];

/// FamiStudio-style dark editor palette (RGB565).
const fn rgb(r: u16, g: u16, b: u16) -> u16 {
    ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)
}
const FS_BG: u16 = rgb(0x1B, 0x1B, 0x22); // piano-roll backdrop
const FS_LANE_A: u16 = rgb(0x21, 0x21, 0x2A); // lane band, even
const FS_LANE_B: u16 = rgb(0x1E, 0x1E, 0x26); // lane band, odd
const FS_PANEL: u16 = rgb(0x2C, 0x2C, 0x38); // channel panel / toolbar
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
    rgb(0xD8, 0x30, 0x40), // MMC5 pulse1 crimson
    rgb(0xF0, 0x58, 0x78), // MMC5 pulse2 rose
    rgb(0xE8, 0xE0, 0xD0), // MMC5 PCM warm white
    rgb(0x98, 0xE8, 0x38), // N163 slot0 chartreuse
    rgb(0x68, 0xE0, 0x48), // N163 slot1
    rgb(0x40, 0xD8, 0x60), // N163 slot2
    rgb(0x30, 0xD0, 0x80), // N163 slot3
    rgb(0x28, 0xC8, 0xA0), // N163 slot4
    rgb(0x30, 0xC0, 0xC0), // N163 slot5
    rgb(0x38, 0xB8, 0xD8), // N163 slot6
    rgb(0x48, 0xA8, 0xE8), // N163 slot7 azure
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
    rgb(0xEA, 0x8D, 0x96), // MMC5 pulse1
    rgb(0xF7, 0xA3, 0xB5), // MMC5 pulse2
    rgb(0xF2, 0xEE, 0xE5), // MMC5 PCM
    rgb(0xC6, 0xF2, 0x92), // N163 slot0
    rgb(0xAC, 0xEE, 0x9A), // N163 slot1
    rgb(0x96, 0xEA, 0xA8), // N163 slot2
    rgb(0x8D, 0xE5, 0xB9), // N163 slot3
    rgb(0x89, 0xE1, 0xCB), // N163 slot4
    rgb(0x8D, 0xDC, 0xDC), // N163 slot5
    rgb(0x92, 0xD8, 0xEA), // N163 slot6
    rgb(0x9A, 0xCF, 0xF2), // N163 slot7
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
    rgb(0x61, 0x16, 0x1D), // MMC5 pulse1
    rgb(0x6C, 0x28, 0x36), // MMC5 pulse2
    rgb(0x68, 0x65, 0x5E), // MMC5 PCM
    rgb(0x44, 0x68, 0x19), // N163 slot0
    rgb(0x2F, 0x65, 0x20), // N163 slot1
    rgb(0x1D, 0x61, 0x2B), // N163 slot2
    rgb(0x16, 0x5E, 0x3A), // N163 slot3
    rgb(0x12, 0x5A, 0x48), // N163 slot4
    rgb(0x16, 0x56, 0x56), // N163 slot5
    rgb(0x19, 0x53, 0x61), // N163 slot6
    rgb(0x20, 0x4C, 0x68), // N163 slot7
];

/// Layout shared by breakdown and rhythm views.
const TOP: usize = 18; // first lane y (below toolbar)
const LANE_GAP: usize = 2;
const PANEL_W: usize = 50; // left channel panel (label/wave/level)
const PLOT_X: usize = 52; // note area starts here; breakdown roll
                          // is COLS*2 = 208 px, ending at x=260

/// Jungle theme palette: dark scenery so bright channel-colour
/// notes keep their contrast. Lane base cycles like the preview
/// (green, teal, green, violet, brown).
const JUNGLE_BASE: [u16; 5] = [
    rgb(0x17, 0x3D, 0x24),
    rgb(0x17, 0x33, 0x3D),
    rgb(0x1D, 0x3D, 0x1E),
    rgb(0x2A, 0x24, 0x40),
    rgb(0x3D, 0x2F, 0x17),
];
const JUNGLE_CANOPY: u16 = rgb(0x0E, 0x2A, 0x16);
const JUNGLE_CANOPY_HI: u16 = rgb(0x1E, 0x4A, 0x2A);
const JUNGLE_TRUNK: u16 = rgb(0x0A, 0x1F, 0x10);
const JUNGLE_GROUND: u16 = rgb(0x24, 0x1D, 0x0E);
const JUNGLE_GRID: u16 = rgb(0x2E, 0x4A, 0x34);
const PANEL_BG: u16 = rgb(0x14, 0x1A, 0x22);
const PANEL_BG_SEL: u16 = rgb(0x26, 0x30, 0x3E);
const LEVEL_TRACK: u16 = rgb(0x2A, 0x32, 0x3E);

/// Scenery only while lanes are tall enough to read notes over
/// it. Above 8 lanes (VRC7 11, N163 13, multi-chip) lanes fall
/// back to the plain editor bands; the panel keeps label + level
/// bar (waveform shrinks away under 16 px lane height) and the
/// soldier stays while the top lane is at least 14 px.
fn jungle_on(lane_count: usize) -> bool {
    lane_count <= 8
}

/// Layout A: every lane visible; height compresses with lane count.
/// 5 lanes keep the original 38 px; 6-8 lanes (VRC6/FDS/5B/MMC5)
/// barely compress (32/27/23), 11 lanes (VRC7) get 16 px, 13 lanes
/// (N163 x8) 13 px, and the all-chips 29-lane worst case 5 px.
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

/// Waveform glyph shape per channel kind, for the panel.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Wave {
    Square,
    Triangle,
    Saw,
    Noise,
    Sample,
    Wavetable,
    Fm,
}

fn wave_of(kind: usize) -> Wave {
    match kind {
        2 => Wave::Triangle,
        3 => Wave::Noise,
        4 | 20 => Wave::Sample,       // DMC, MMC5 PCM
        7 => Wave::Saw,               // VRC6 saw
        8 | 21..=28 => Wave::Wavetable, // FDS, N163
        12..=17 => Wave::Fm,          // VRC7
        _ => Wave::Square,            // pulses, 5B
    }
}

/// Panel content by lane height: (waveform height, level bar
/// height). Full panel at 5-8 lanes; 9-11 lanes keep a small
/// waveform beside the label; 12-13 lanes label + bar only;
/// below that just the label.
fn panel_layout(h: usize) -> (usize, usize) {
    if h >= 32 {
        (h - 24, 3)
    } else if h >= 23 {
        (h - 16, 3)
    } else if h >= 16 {
        (8, 3)
    } else if h >= 13 {
        (0, 2)
    } else {
        (0, 0)
    }
}

/// Draw a waveform glyph in a w x h box. Shape is static per
/// channel kind; brightness follows whether the channel is
/// sounding right now (real level), dim when silent/muted.
fn waveform(kind: usize, x: usize, y: usize, w: usize, h: usize, color: u16) {
    if w < 8 || h < 4 {
        return;
    }
    // Vertical position 0..=h-1 for each column, from small
    // precomputed patterns (no per-pixel math beyond indexing).
    let top = 0usize;
    let bot = h - 1;
    let mut prev: Option<usize> = None;
    for i in 0..w {
        let ph = i * 16 / w; // phase 0..16 across the box
        let yy = match wave_of(kind) {
            Wave::Square => {
                if ph % 8 < 4 { top } else { bot }
            }
            Wave::Triangle => {
                let t = ph % 8;
                if t < 4 { bot - t * bot / 4 } else { (t - 4) * bot / 4 }
            }
            Wave::Saw => bot - (ph % 8) * bot / 8,
            Wave::Noise => {
                // Deterministic hash jitter, fixed shape.
                let v = (i as u32).wrapping_mul(2654435761) >> 24;
                (v as usize * h / 256).min(bot)
            }
            Wave::Sample => {
                // Smooth blob: two humps.
                const S: [usize; 16] = [2, 1, 0, 1, 2, 3, 2, 1, 1, 0, 0, 1, 2, 3, 3, 2];
                S[ph] * bot / 3
            }
            Wave::Wavetable => {
                const S: [usize; 16] = [2, 1, 1, 0, 0, 1, 1, 2, 3, 3, 3, 2, 2, 3, 3, 2];
                S[ph] * bot / 3
            }
            Wave::Fm => {
                const S: [usize; 16] = [2, 0, 1, 2, 3, 1, 0, 1, 2, 3, 2, 1, 0, 2, 3, 2];
                S[ph] * bot / 3
            }
        };
        // Connect to the previous column so square/saw edges read.
        let (lo, hi) = match prev {
            Some(p) if p < yy => (p, yy),
            Some(p) => (yy, p),
            None => (yy, yy),
        };
        ui::rect(x + i, y + lo, 1, hi - lo + 1, color);
        prev = Some(yy);
    }
}

/// Left channel panel: colour strip, abbreviation, waveform
/// glyph, and one mono level bar from the channel's real newest
/// level (hardware gives one level per channel, no L/R split, so
/// a single bar instead of a faked stereo pair). Selected lane
/// panel is lighter with a wider strip; muted lanes dim with a
/// strikethrough label.
fn channel_panel(viz: &Viz, lane: usize, h: usize) {
    let kind = viz.lanes[lane] as usize;
    let y0 = lane_y(lane, h);
    let muted = viz.mask >> lane & 1 == 0;
    let selected = lane == viz.selected;
    let bg = if selected { PANEL_BG_SEL } else { PANEL_BG };
    ui::rect(0, y0, PANEL_W, h, bg);
    let strip = if muted { MUTED_NOTE } else { COLORS[kind] };
    ui::rect(0, y0, if selected { 4 } else { 2 }, h, strip);
    // N163 lanes are labelled by their order among the active
    // channels (N61..), not by hardware slot: a 4-channel game
    // uses slots 4-7 but its lanes read N61-N64.
    let label = if kind >= 21 {
        let order = lane - (viz.lane_count - viz.n163_count);
        LABELS[21 + order]
    } else {
        LABELS[kind]
    };
    let level = viz.level_hold[lane]; // real level, peak-held
    let (wave_h, bar_h) = panel_layout(h);
    if h >= 23 {
        // Stacked: label, waveform, level bar. Content width 32
        // leaves the right strip of the top lane for the soldier.
        let label_color = if muted { FS_TEXT_DIM } else { COLORS[kind] };
        ui::text(6, y0 + 2, label, label_color, 1);
        if muted {
            ui::rect(6, y0 + 6, 24, 1, FS_TEXT_DIM);
        }
        let wave_color = if muted {
            FS_TEXT_DIM
        } else if level == 0 {
            COLORS_DARK[kind]
        } else {
            COLORS[kind]
        };
        waveform(kind, 6, y0 + 12, 32, wave_h, wave_color);
        let bar_y = y0 + h - bar_h - 2;
        ui::rect(6, bar_y, 32, bar_h, LEVEL_TRACK);
        let fill = level as usize * 32 / 15;
        if fill > 0 {
            ui::rect(6, bar_y, fill, bar_h, strip);
        }
    } else if h >= 13 {
        // Compressed: label left, small waveform right (16+ px
        // lanes), level bar along the bottom.
        let label_color = if muted { FS_TEXT_DIM } else { COLORS[kind] };
        ui::text(6, y0 + 1, label, label_color, 1);
        if muted {
            ui::rect(6, y0 + 5, 24, 1, FS_TEXT_DIM);
        }
        if wave_h > 0 {
            let wave_color = if muted {
                FS_TEXT_DIM
            } else if level == 0 {
                COLORS_DARK[kind]
            } else {
                COLORS[kind]
            };
            waveform(kind, 32, y0 + 1, 16, wave_h, wave_color);
        }
        let bar_y = y0 + h - bar_h - 1;
        ui::rect(6, bar_y, 40, bar_h, LEVEL_TRACK);
        let fill = level as usize * 40 / 15;
        if fill > 0 {
            ui::rect(6, bar_y, fill, bar_h, strip);
        }
    } else {
        // Tiny lanes: label only, centred.
        let label_color = if muted { FS_TEXT_DIM } else { FS_TEXT };
        ui::text(6, y0 + h / 2 - 4, label, label_color, 1);
        if muted {
            ui::rect(6, y0 + h / 2, 24, 1, FS_TEXT_DIM);
        }
    }
}

/// Lane backdrop. Jungle theme (<= 8 lanes): dark scenery layer
/// per lane — canopy silhouettes and trunks scrolling at parallax
/// speed tied to the note scroll, ground strip at the bottom,
/// faint beat grid. Above 8 lanes: plain editor bands with beat
/// grid and octave lines, for readability. `phase` is the scroll
/// offset in px (sign follows note movement); `col_px`/`cols`
/// describe the note columns for the beat grid.
fn lane_backdrop(
    viz: &Viz,
    lane: usize,
    h: usize,
    plot_w: usize,
    col_px: usize,
    cols: usize,
    phase: i32,
) {
    let y0 = lane_y(lane, h);
    if !jungle_on(viz.lane_count) {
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
        return;
    }
    ui::rect(PLOT_X, y0, plot_w, h, JUNGLE_BASE[lane % 5]);
    // Canopy trees: centres every 38 px, offset per lane so layers
    // differ; ellipse spans from a normalized table (no sqrt).
    const SPAN: [usize; 9] = [4, 9, 13, 15, 16, 15, 13, 9, 4]; // half-widths
    let spacing = 38i32;
    let ry = (h / 3).clamp(4, 9); // canopy half-height
    let cy = y0 + h - ry - 3; // canopy centre, above ground strip
    let off = (phase + lane as i32 * 17).rem_euclid(spacing);
    let mut cx = PLOT_X as i32 - spacing + off;
    while cx < (PLOT_X + plot_w) as i32 + spacing {
        // Trunk first, canopy over it.
        if cx >= PLOT_X as i32 && cx + 3 < (PLOT_X + plot_w) as i32 {
            ui::rect(cx as usize, cy, 3, y0 + h - cy, JUNGLE_TRUNK);
        }
        for dy in -(ry as i32)..=(ry as i32) {
            let i = ((dy + ry as i32) * 8 / (2 * ry as i32)) as usize;
            let hw = SPAN[i.min(8)];
            let y = cy as i32 + dy;
            if y < y0 as i32 || y >= (y0 + h) as i32 {
                continue;
            }
            let x0 = (cx - hw as i32).max(PLOT_X as i32);
            let x1 = (cx + hw as i32).min((PLOT_X + plot_w) as i32);
            if x1 > x0 {
                let c = if i <= 2 { JUNGLE_CANOPY_HI } else { JUNGLE_CANOPY };
                ui::rect(x0 as usize, y as usize, (x1 - x0) as usize, 1, c);
            }
        }
        cx += spacing;
    }
    // Ground strip + faint beat grid over the scenery.
    ui::rect(PLOT_X, y0 + h - 3, plot_w, 3, JUNGLE_GROUND);
    for c in (0..=cols).step_by(15) {
        ui::rect(PLOT_X + c * col_px, y0, 1, h - 3, JUNGLE_GRID);
    }
}

/// Pixel soldier (original 8x15 sprite) standing at the left of
/// the playhead/judgment line in the top lane, gun pointing
/// right. `flash` > 0 draws the muzzle flash and tracer; it is
/// set from real note onsets (see sample()/draw_rhythm).
const SOLDIER: [&str; 15] = [
    ".GGGGG..",
    "GGGGGGG.",
    ".SSSSS..",
    ".SSSSS..",
    "..SSS...",
    ".GGGGG..",
    "GGGGGGGA",
    "GGGGGG..",
    ".GGGG...",
    ".DDDD...",
    ".DD.DD..",
    ".DD.DD..",
    ".DD.DD..",
    ".DD.DD..",
    "BB...BB.",
];

fn draw_soldier(playhead_x: usize, y0: usize, lane_h_px: usize, flash: u8) {
    if lane_h_px < 14 || playhead_x < 12 {
        return;
    }
    let height = (lane_h_px - 2).min(30);
    let width = 10usize;
    let x0 = playhead_x - width - 2;
    let feet = y0 + lane_h_px - 1;
    let top = feet - height;
    for dy in 0..height {
        let row = SOLDIER[dy * 15 / height].as_bytes();
        for dx in 0..width {
            let c = match row[dx * 8 / width] {
                b'G' => rgb(0x3F, 0x7A, 0x34),
                b'S' => rgb(0xE8, 0xB0, 0x88),
                b'D' => rgb(0x2C, 0x3E, 0x5A),
                b'B' => rgb(0x1A, 0x1A, 0x1A),
                b'A' => rgb(0xE8, 0xB0, 0x88),
                _ => continue,
            };
            ui::rect(x0 + dx, top + dy, 1, 1, c);
        }
    }
    // Gun: from the arm row to the playhead.
    let gun_y = top + height * 6 / 15;
    ui::rect(x0 + width - 3, gun_y, playhead_x - (x0 + width - 3), 2, rgb(0x22, 0x22, 0x22));
    if flash > 0 {
        // Muzzle flash diamond at the gun tip + tracer into the
        // note area; longer while the flash is fresh.
        let fx = playhead_x;
        ui::rect(fx, gun_y - 1, 3, 4, rgb(0xFF, 0xC8, 0x40));
        ui::rect(fx + 1, gun_y, 2, 2, 0xFFFF);
        let tracer = if flash > 2 { 9 } else { 5 };
        ui::rect(fx + 3, gun_y, tracer, 1, rgb(0xFF, 0x9E, 0x3C));
    }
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

/// Note segmentation: beat pulses vs re-articulated holds.
///
/// Columns are ~33 ms (30 Hz) and expansion levels are peak-since-
/// last-read, so a gated beat pulse (e.g. Megami Tensei II N163:
/// envelope 6,6,6,4,2,0 over 6 frames, verified offline against
/// the NSF) often leaves no silent column at all, and a 7-frame
/// gate gap leaves only ~3. Bridging every short same-pitch gap
/// (the old BRIDGE_GAP = 4) therefore drew beat-by-beat pulses as
/// one long bar. The rules below split on real articulation
/// evidence while still bridging a true hold whose driver reloads
/// length/envelope with a brief level drop:
/// - silent gap >= 3 cols (~100 ms of true silence): separate
///   notes, never bridged;
/// - silent gap of 1-2 cols: bridged only for a sustained hold
///   (segment longer than 6 cols whose level had not decayed to
///   <= 60% of its peak before the gap); a short segment or a
///   decayed envelope before the gap is a gated pulse: split;
/// - no silent column: a decay dip (level falls over >= 2 cols to
///   <= 2/3 of the segment peak) followed by an attack rise of
///   >= 1.5x the dip back to >= 80% of the peak is a retrigger:
///   the dip column is notched out as the gap and the attack is a
///   new head. A gradual swell fails the attack-vs-peak test and
///   stays one note; constant-volume holds have no dip.
/// Pitch tolerance +-1 semitone throughout (vibrato).
const BRIDGE_GAP: usize = 2;
const BRIDGE_PITCH_TOL: i16 = 1;
/// Segment length (cols) at or below which a following brief gap
/// is a gated pulse, not a hold reload (~200 ms).
const PULSE_SEG_MAX: usize = 6;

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
    /// NSF expansion byte (0x7B), kept to rebuild lanes when the
    /// N163 channel count changes.
    expansion: u8,
    /// N163 lanes currently shown (0 without N163). The active
    /// slots are the top `n163_count` of 0-7; the count itself is
    /// only known from the shadow at sample time.
    n163_count: usize,
    /// Mutes of N163 slots currently absent (bit per lane kind), so
    /// a slot muted before a count dip is still muted when it
    /// returns. Absent slots stay enabled in exp_mask() regardless.
    absent_muted: u32,
    /// Sample tick counter; drives scenery parallax scroll.
    tick: u32,
    /// Panel level-bar peak hold per lane (decays 1/tick), so
    /// gated channels do not flicker the bar to empty between
    /// beats. Still the channel's real level, just held.
    level_hold: [u8; MAX_LANES],
    /// Soldier muzzle-flash countdown (frames), set on note
    /// onsets at the playhead (breakdown) or judgment line
    /// (rhythm).
    soldier_flash: u8,
}

/// Lane kinds in display order for an expansion byte and an N163
/// channel count: APU, then VRC6, FDS, 5B, VRC7, MMC5, and the top
/// `n163_count` N163 slots last (so a count change only touches
/// the tail lanes).
fn build_lanes(expansion: u8, n163_count: usize) -> ([u8; MAX_LANES], usize) {
    let mut lanes = [0u8; MAX_LANES];
    let mut n = 0usize;
    let mut push = |k: u8| {
        lanes[n] = k;
        n += 1;
    };
    for k in 0..5u8 {
        push(k);
    }
    if expansion & 0x01 != 0 {
        for k in 5..8u8 {
            push(k);
        }
    }
    if expansion & 0x04 != 0 {
        push(8);
    }
    if expansion & 0x20 != 0 {
        for k in 9..12u8 {
            push(k);
        }
    }
    if expansion & 0x02 != 0 {
        for k in 12..18u8 {
            push(k);
        }
    }
    if expansion & 0x08 != 0 {
        for k in 18..21u8 {
            push(k);
        }
    }
    if expansion & 0x10 != 0 {
        for s in (8 - n163_count)..8 {
            push(21 + s as u8);
        }
    }
    (lanes, n)
}

impl Viz {
    /// Lane set follows the NSF expansion byte (0x7B): plain 2A03
    /// files keep the five-lane look; each expansion chip appends
    /// its channels (VRC6 3, FDS 1, 5B 3, VRC7 6, MMC5 3, N163 up
    /// to 8). N163 starts at 8 slots; the first sample() shrinks
    /// it to the driver's channel count before anything is drawn.
    pub fn new(expansion: u8) -> Viz {
        let n163_count = if expansion & 0x10 != 0 { 8 } else { 0 };
        let (lanes, n) = build_lanes(expansion, n163_count);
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
            expansion,
            n163_count,
            absent_muted: 0,
            tick: 0,
            level_hold: [0; MAX_LANES],
            soldier_flash: 0,
        }
    }

    /// Adjust the N163 lane set to a new channel count, preserving
    /// history, flash, mutes and selection by slot. Slots that
    /// disappear stash their mute in absent_muted (their history is
    /// dropped as stale); slots that appear start silent, with any
    /// stashed mute restored.
    fn set_n163_count(&mut self, count: usize) {
        let old = self.n163_count;
        if count == old || self.expansion & 0x10 == 0 {
            return;
        }
        let base = self.lane_count - old; // first N163 lane
        let common = old.min(count);
        // Slots present before and after: 8-common..8. Their lane
        // shifts by (count - old); copy in the direction that does
        // not clobber a row still to be moved.
        let mut new_mask = self.mask & ((1u32 << base) - 1);
        let slot_lane = |cnt: usize, s: usize| base + (s - (8 - cnt));
        if count < old {
            for s in (8 - common)..8 {
                let (from, to) = (slot_lane(old, s), slot_lane(count, s));
                self.hist[to] = self.hist[from];
                self.flash[to] = self.flash[from];
                self.level_hold[to] = self.level_hold[from];
            }
            // Slots 8-old..8-count disappear: stash their mutes.
            for s in (8 - old)..(8 - count) {
                if self.mask >> slot_lane(old, s) & 1 == 0 {
                    self.absent_muted |= 1 << (21 + s);
                }
            }
        } else {
            for s in ((8 - common)..8).rev() {
                let (from, to) = (slot_lane(old, s), slot_lane(count, s));
                self.hist[to] = self.hist[from];
                self.flash[to] = self.flash[from];
                self.level_hold[to] = self.level_hold[from];
            }
            // Slots 8-count..8-old appear: fresh history, mute
            // restored from the stash (audible if never muted).
            for s in (8 - count)..(8 - old) {
                let lane = slot_lane(count, s);
                self.hist[lane] = [(-1, 0); COLS];
                self.flash[lane] = 0;
                self.level_hold[lane] = 0;
                if self.absent_muted >> (21 + s) & 1 == 0 {
                    new_mask |= 1 << lane;
                }
                self.absent_muted &= !(1 << (21 + s));
            }
        }
        for s in (8 - common)..8 {
            if self.mask >> slot_lane(old, s) & 1 != 0 {
                new_mask |= 1 << slot_lane(count, s);
            }
        }
        self.mask = new_mask;
        if self.selected >= base {
            let s = 8 - old + (self.selected - base);
            self.selected = if s >= 8 - count {
                slot_lane(count, s)
            } else {
                base + count - 1 // selected slot gone: clamp to tail
            };
        }
        let (lanes, n) = build_lanes(self.expansion, count);
        self.lanes = lanes;
        self.lane_count = n;
        self.n163_count = count;
    }

    /// APU mask for chipbox 0x56 (display lanes 0-4 are the APU).
    pub fn apu_mask(&self) -> u32 {
        self.mask & 0x1F
    }

    /// Expansion mask for chipbox 0x59 (kind-5 = channel bit).
    pub fn exp_mask(&self) -> u32 {
        // Absent chips (and absent N163 slots) stay enabled so viz
        // mutes never leak into VGM playback after an NSF.
        let mut m = 0xFFFFFFu32;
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
        self.soldier_flash = 0;
        self.flash = [0; MAX_LANES];
        self.level_hold = [0; MAX_LANES];
    }

    /// Sample shadow registers + real channel levels, append a column.
    /// `exp` is the 119-byte expansion shadow (words 0x5C-0x79):
    /// [0..44] VRC6/FDS/5B/VRC7, [44..52] MMC5 $5000-$5007,
    /// [52] $5010, [53] $5011, [54] $5015, [55..119] N163 sound
    /// RAM $40-$7F. `exp_peaks` is the 24 peak levels (words
    /// 0x5A/0x5B/0x7A), indexed by kind-5.
    pub fn sample(
        &mut self,
        regs: &[u8; 22],
        levels: u32,
        exp: &[u8; 119],
        exp_peaks: &[u8; 24],
    ) {
        // N163 channel count lives in RAM $7F (shadow[118]) high
        // nibble; active slots are the top numch. Rebuild the tail
        // lanes before decoding so this tick lands in the new set.
        if self.expansion & 0x10 != 0 {
            let numch = (((exp[118] >> 4) & 7) + 1) as usize;
            self.set_n163_count(numch);
        }
        let apu = decode(regs, levels);
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane];
            self.hist[lane][self.head] = if kind < 5 {
                apu[kind as usize]
            } else {
                self.decode_exp(kind, exp, exp_peaks)
            };
        }
        for lane in 0..self.lane_count {
            let v = self.hist[lane][self.head].1;
            self.level_hold[lane] =
                v.max(self.level_hold[lane].saturating_sub(1));
        }
        self.head = (self.head + 1) % COLS;
        self.tick = self.tick.wrapping_add(1);
        // Soldier fires on a true note onset at the playhead
        // (newest column, breakdown view). Rhythm view fires at
        // the judgment line instead (draw_rhythm), 1.5 s later,
        // so it must not trigger here at spawn. Muted lanes make
        // no sound and do not fire. Beat pulses split by
        // effective() each produce a head, so he fires per beat;
        // bridged holds produce one head, one shot.
        if !self.rhythm {
            let onset = (0..self.lane_count).any(|lane| {
                if self.mask >> lane & 1 == 0 {
                    return false;
                }
                let (_, vol, is_head) = self.effective(lane, 0);
                vol > 0 && is_head
            });
            if onset {
                self.soldier_flash = 4;
            } else {
                self.soldier_flash = self.soldier_flash.saturating_sub(1);
            }
        }
    }

    fn decode_exp(
        &mut self,
        kind: u8,
        s: &[u8; 119],
        peaks: &[u8; 24],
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
            12..=17 => {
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
            // MMC5 pulse1/2: shadow $5000-$5003 / $5004-$5007, same
            // layout as APU pulse (ctrl, sweep, period lo, period
            // hi + length). The real output peak gates sounding, so
            // length-counter expiry and volume 0 read as silence.
            18 | 19 => {
                let b = 44 + (kind - 18) as usize * 4;
                let t = ((s[b + 3] as u16 & 0x07) << 8) | s[b + 2] as u16;
                if t < 8 || peak == 0 {
                    return (-1, 0);
                }
                (pulse_midi(t), peak)
            }
            // MMC5 PCM ($5011): activity/level from the peak, no
            // pitch (proxy like DMC).
            20 => {
                if peak == 0 {
                    return (-1, 0);
                }
                (36, peak)
            }
            // N163 slot s: sound RAM $40+8s at shadow 55+8s.
            // freq is 18 bits split over bytes 0/2/4, byte 4 high
            // bits encode waveform length, byte 7 low nibble is
            // volume (byte 7 of slot 7 also carries the channel
            // count in its high nibble). Phase bytes in the shadow
            // may be stale; freq/length/volume are CPU-written.
            21..=28 => {
                let b = 55 + (kind - 21) as usize * 8;
                let freq = s[b] as u32
                    | (s[b + 2] as u32) << 8
                    | ((s[b + 4] & 3) as u32) << 16;
                let length = 256 - (s[b + 4] & 0xFC) as u32;
                let vol = s[b + 7] & 0x0F;
                if vol == 0 || freq == 0 || peak == 0 {
                    return (-1, 0);
                }
                let numch = (((s[118] >> 4) & 7) + 1) as u32;
                // f_out = CPU/15 * freq/(numch*65536*length);
                // scaled value for the threshold table (see N163_V).
                let v = freq * 1024 / (numch * length);
                (n163_midi(v), peak)
            }
            _ => (-1, 0),
        }
    }

    fn at_age(&self, lane: usize, age: usize) -> (i16, u8) {
        // head points at the next write slot; age 0 = newest sample.
        let idx = (self.head + COLS - 1 - age % COLS) % COLS;
        self.hist[lane][idx]
    }

    /// Segment ending at `age` (a sounding column): scan older
    /// while sounding at (nearly) the same pitch, up to 24 cols.
    /// Returns (peak volume, run length, volume at `age`).
    fn segment(&self, lane: usize, age: usize) -> (u8, usize, u8) {
        let (midi, vol) = self.at_age(lane, age);
        let mut peak = vol;
        let mut run = 0usize;
        while run < 24 && age + run < COLS {
            let (m, v) = self.at_age(lane, age + run);
            if v == 0 || m < 0 || (m - midi).abs() > BRIDGE_PITCH_TOL {
                break;
            }
            peak = peak.max(v);
            run += 1;
        }
        (peak, run, vol)
    }

    /// Is the sounding column at `age` the decay dip just before a
    /// same-pitch retrigger attack (see segmentation rules above)?
    fn is_dip(&self, lane: usize, age: usize) -> bool {
        let (midi, vol) = self.at_age(lane, age);
        if vol == 0 || midi < 0 || age == 0 || age + 2 >= COLS {
            return false;
        }
        // Attack: next newer column, allowing a two-column rise.
        let (m1, v1) = self.at_age(lane, age - 1);
        if v1 == 0 || (m1 - midi).abs() > BRIDGE_PITCH_TOL {
            return false;
        }
        let mut attack = v1;
        if age >= 2 {
            let (m2, v2) = self.at_age(lane, age - 2);
            if v2 > 0 && (m2 - midi).abs() <= BRIDGE_PITCH_TOL {
                attack = attack.max(v2);
            }
        }
        // Decay run into the dip: two older columns, non-increasing
        // towards it, same pitch (guards tremolo alternation).
        let (ma, va) = self.at_age(lane, age + 1);
        let (mb, vb) = self.at_age(lane, age + 2);
        if va == 0 || vb == 0 || vb < va || va < vol
            || (ma - midi).abs() > BRIDGE_PITCH_TOL
            || (mb - midi).abs() > BRIDGE_PITCH_TOL
        {
            return false;
        }
        let (peak, _, _) = self.segment(lane, age);
        vol as u16 * 3 <= attack as u16 * 2 // attack >= 1.5x dip
            && vol as u16 * 3 <= peak as u16 * 2 // dip <= 2/3 peak
            && attack as u16 * 5 >= peak as u16 * 4 // back to >= 80%
    }

    /// Does a silent gap split two same-pitch segments, or is it a
    /// hold reload to bridge? `older_age` is the first sounding
    /// column on the older side of the gap.
    fn gap_splits(
        &self,
        lane: usize,
        older_age: usize,
        gap_len: usize,
        attack_vol: u8,
    ) -> bool {
        if gap_len > BRIDGE_GAP {
            return true; // >= ~100 ms of true silence
        }
        let (peak, run, last) = self.segment(lane, older_age);
        if run <= PULSE_SEG_MAX {
            return true; // short gated pulse segment
        }
        // Envelope had decayed before the gap and the next segment
        // attacks back at or above the pre-gap level: gated pulse.
        last as u16 * 5 <= peak as u16 * 3 && attack_vol >= last
    }

    /// Effective column for drawing: (midi, volume, is_head).
    /// Silent columns inside a bridged hold gap are filled; the
    /// decay-dip column before a retrigger is notched out so beat
    /// pulses draw as separate blocks with a visible gap. is_head
    /// marks a true note head (first onset, pitch change, split
    /// gap, or dip-retrigger attack) for the judgment flash.
    fn effective(&self, lane: usize, age: usize) -> (i16, u8, bool) {
        let (midi, vol) = self.at_age(lane, age);
        if vol > 0 && midi >= 0 {
            if self.is_dip(lane, age) {
                return (-1, 0, false);
            }
            let is_head = if age + 1 >= COLS {
                true
            } else {
                let (mo, vo) = self.at_age(lane, age + 1);
                if vo > 0 && mo >= 0 {
                    // Adjacent older column sounding.
                    (mo - midi).abs() > BRIDGE_PITCH_TOL
                        || self.is_dip(lane, age + 1)
                } else {
                    // Silent gap on the older side: find the next
                    // sounding column (gap >= 3 splits regardless,
                    // so searching 4 deep is enough to decide).
                    let mut head = true;
                    for d in 2..=BRIDGE_GAP + 2 {
                        if age + d >= COLS {
                            break;
                        }
                        let (m, v) = self.at_age(lane, age + d);
                        if v > 0 && m >= 0 {
                            head = (m - midi).abs() > BRIDGE_PITCH_TOL
                                || self.gap_splits(lane, age + d, d - 1, vol);
                            break;
                        }
                    }
                    head
                }
            };
            return (midi, vol, is_head);
        }
        // Silent: bridge only a brief same-pitch hold gap.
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
        let mut older: Option<(usize, i16)> = None;
        for d in 1..=BRIDGE_GAP + 1 {
            if age + d >= COLS {
                break;
            }
            let (m, v) = self.at_age(lane, age + d);
            if v > 0 && m >= 0 {
                older = Some((d, m));
                break;
            }
        }
        if let (Some((dn, mn, vn)), Some((do_, mo))) = (newer, older) {
            let gap_len = dn + do_ - 1;
            if gap_len <= BRIDGE_GAP
                && (mn - mo).abs() <= BRIDGE_PITCH_TOL
                && !self.gap_splits(lane, age + do_, gap_len, vn)
            {
                let (_, _, vo) = self.segment(lane, age + do_);
                return ((mn + mo) / 2, vn.min(vo), false);
            }
        }
        (-1, 0, false)
    }

    pub fn draw_rhythm(&mut self, title: &str) {
        ui::viz_begin_bg(FS_BG);
        chrome(title, "RHYTHM");
        let h = lane_h(self.lane_count);
        let judge_x = 64usize;
        let px = 4usize; // px per column; spawn at judge + 45*4 = 244
        let plot_w = ui::W - PLOT_X - 2;
        let mut soldier_onset = false;
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane] as usize;
            let y0 = lane_y(lane, h);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane, h);
            // Scenery scrolls left with the flying notes, slower
            // (parallax): notes move 4 px/col, jungle 2 px/frame.
            lane_backdrop(
                self,
                lane,
                h,
                plot_w,
                px,
                RHYTHM_TRAVEL_COLS + 4,
                -(self.tick as i32 * 2),
            );
            // True note head crossing the judgment line -> hit flash.
            // Re-articulated segments of a hold note are bridged by
            // effective(), so they neither flash nor break the bar;
            // while a hold crosses the line the zone glows steadily.
            let (_, v_now, head_now) = self.effective(lane, RHYTHM_TRAVEL_COLS);
            if v_now > 0 && head_now {
                self.flash[lane] = 6;
                if !muted {
                    soldier_onset = true;
                }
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
        // Soldier at the judgment line fires on the same onsets
        // that flash the lane (per beat for gated pulses).
        if soldier_onset {
            self.soldier_flash = 4;
        }
        draw_soldier(judge_x, TOP, h, self.soldier_flash);
        if !soldier_onset {
            self.soldier_flash = self.soldier_flash.saturating_sub(1);
        }
        ui::viz_present();
    }

    pub fn draw(&self, title: &str) {
        ui::viz_begin_bg(FS_BG);
        chrome(title, "JUNGLE");
        let h = lane_h(self.lane_count);
        let plot_w = COLS * 2; // 2 px per column, ends at 252
        let col_w = 2usize;
        for lane in 0..self.lane_count {
            let kind = self.lanes[lane] as usize;
            let y0 = lane_y(lane, h);
            let muted = self.mask >> lane & 1 == 0;
            channel_panel(self, lane, h);
            // History flows right from the playhead at 2 px/col;
            // scenery drifts right at half that (parallax).
            lane_backdrop(self, lane, h, plot_w, col_w, COLS, self.tick as i32);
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
        // Soldier in the top lane at the playhead; flash state
        // is driven by onsets in sample().
        draw_soldier(PLOT_X, TOP, h, self.soldier_flash);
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

/// N163 scaled-frequency thresholds for midi 24..=108, where the
/// scaled value is v = freq*1024/(numch*length). Output frequency
/// f = (1789773/15) * freq/(numch*65536*length), so
/// v = f * 15*65536*1024/1789773, i.e. v = 247472 at A440.
/// Table is ascending.
const N163_V: [u32; 85] = [
    18393, 19487, 20646, 21874, 23174, 24552, 26012, 27559, 29198, 30934,
    32773, 34722, 36787, 38974, 41292, 43747, 46349, 49105, 52025, 55118,
    58396, 61868, 65547, 69444, 73574, 77949, 82584, 87495, 92697, 98209,
    104049, 110236, 116791, 123736, 131094, 138889, 147148, 155898, 165168,
    174989, 185394, 196419, 208098, 220472, 233582, 247472, 262187, 277778,
    294295, 311795, 330335, 349978, 370789, 392837, 416196, 440945, 467165,
    494944, 524375, 555556, 588591, 623590, 660671, 699956, 741578, 785674,
    832393, 881890, 934329, 989888, 1048749, 1111111, 1177181, 1247180,
    1321341, 1399912, 1483156, 1571349, 1664786, 1763779, 1868659, 1979775,
    2097499, 2222222, 2354363,
];

fn n163_midi(v: u32) -> i16 {
    let mut best = 0usize;
    let mut best_err = u32::MAX;
    for (i, &th) in N163_V.iter().enumerate() {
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

    fn exp_sample(expansion: u8, shadow: [u8; 119], peaks: [u8; 24]) -> Viz {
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
        assert_eq!(Viz::new(0x08).lane_count, 8); // MMC5
        assert_eq!(Viz::new(0x10).lane_count, 13); // N163, pre-sample 8 slots
        assert_eq!(Viz::new(0x27).lane_count, 18); // pre-MMC5/N163 all
        assert_eq!(Viz::new(0x3F).lane_count, 29); // all six chips
        assert_eq!(lane_h(5), 38);
        assert_eq!(lane_h(6), 32);
        assert_eq!(lane_h(8), 23);
        assert_eq!(lane_h(11), 16);
        assert_eq!(lane_h(13), 13); // N163 x8
        assert_eq!(lane_h(29), 5); // all chips
        // Every lane fits above the footer at any count.
        for n in 5..=29 {
            assert!(TOP + n * lane_h(n) + (n - 1) * LANE_GAP <= ui::H - 17);
        }
    }

    #[test]
    fn masks_map_to_chipbox_bits() {
        let mut viz = Viz::new(0x02); // VRC7 lanes 5..11
        viz.mask &= !(1 << 5); // mute VRC7 ch0
        viz.mask &= !(1 << 0); // mute SQ1
        assert_eq!(viz.apu_mask(), 0x1E);
        assert_eq!(viz.exp_mask(), 0xFFFFFF & !(1 << 7));
        // MMC5 lanes 5-7 are kinds 18-20 -> mask bits 13-15.
        let mut viz = Viz::new(0x08);
        viz.mask &= !(1 << 5); // mute MMC5 pulse1
        viz.mask &= !(1 << 7); // mute MMC5 PCM
        assert_eq!(viz.exp_mask(), 0xFFFFFF & !(1 << 13) & !(1 << 15));
        // N163 slot s is kind 21+s -> mask bit 16+s.
        let mut viz = Viz::new(0x10);
        viz.mask &= !(1 << 12); // mute slot 7 (last lane pre-sample)
        assert_eq!(viz.exp_mask(), 0xFFFFFF & !(1 << 23));
    }

    #[test]
    fn vrc6_pulse_a440_and_silence_rules() {
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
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
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
        s[6] = 20; // rate
        s[7] = (290u16 & 0xFF) as u8;
        s[8] = 0x80 | (290 >> 8) as u8;
        peaks[2] = 10;
        let viz = exp_sample(0x01, s, peaks);
        assert_eq!(viz.at_age(7, 0).0, 69);
    }

    #[test]
    fn fds_a440_and_halt() {
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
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
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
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
        let mut s = [0u8; 119];
        let peaks = [0u8; 24];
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
    fn mmc5_pulse_pcm_and_silence() {
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
        // Pulse1 $5000-$5003: ctrl, sweep, period 253 (A440).
        s[44] = 0xBF;
        s[46] = 253;
        peaks[13] = 15;
        // Pulse2 $5004-$5007: period 126 (A880).
        s[48] = 0xBF;
        s[50] = 126;
        peaks[14] = 10;
        // PCM activity only.
        peaks[15] = 9;
        let viz = exp_sample(0x08, s, peaks);
        assert_eq!(viz.at_age(5, 0), (69, 15));
        assert_eq!(viz.at_age(6, 0), (81, 10));
        assert_eq!(viz.at_age(7, 0), (36, 9));
        // Peak zero = silent, PCM included.
        peaks = [0; 24];
        let viz = exp_sample(0x08, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
        assert_eq!(viz.at_age(7, 0), (-1, 0));
        // Ultrasonic period is not a note even with output peak.
        s[46] = 4;
        peaks[13] = 15;
        let viz = exp_sample(0x08, s, peaks);
        assert_eq!(viz.at_age(5, 0), (-1, 0));
    }

    /// Shadow+peaks with one N163 slot set up; count byte in
    /// shadow[118] (slot 7 volume shares that byte).
    fn n163_shadow(
        numch: u8,
        slot: usize,
        freq: u32,
        len: u32,
        vol: u8,
        peak: u8,
    ) -> ([u8; 119], [u8; 24]) {
        let mut s = [0u8; 119];
        let mut peaks = [0u8; 24];
        s[118] = (numch - 1) << 4;
        let b = 55 + slot * 8;
        s[b] = freq as u8;
        s[b + 2] = (freq >> 8) as u8;
        s[b + 4] = (256 - len) as u8 | ((freq >> 16) as u8 & 3);
        if slot == 7 {
            s[118] |= vol;
        } else {
            s[b + 7] = vol;
        }
        peaks[16 + slot] = peak;
        (s, peaks)
    }

    #[test]
    fn n163_a440_and_silence_rules() {
        // numch 4, length 64, freq 61868 -> v = 247472 -> A440.
        // Active slots are the top 4 (kinds 25-28 at lanes 5-8).
        let (s, peaks) = n163_shadow(4, 4, 61868, 64, 15, 12);
        let viz = exp_sample(0x10, s, peaks);
        assert_eq!(viz.lane_count, 9);
        assert_eq!(&viz.lanes[5..9], [25u8, 26, 27, 28].as_slice());
        assert_eq!(viz.at_age(5, 0), (69, 12));
        // Double freq = octave up.
        let (s, peaks) = n163_shadow(4, 4, 123736, 64, 15, 12);
        let viz = exp_sample(0x10, s, peaks);
        assert_eq!(viz.at_age(5, 0).0, 81);
        // Volume 0, peak 0, freq 0 are each silent.
        for (freq, vol, peak) in [(61868, 0, 12), (61868, 15, 0), (0, 15, 12)] {
            let (s, peaks) = n163_shadow(4, 4, freq, 64, vol, peak);
            let viz = exp_sample(0x10, s, peaks);
            assert_eq!(viz.at_age(5, 0), (-1, 0));
        }
        // Table anchors: A440 and its octaves.
        assert_eq!(n163_midi(247472), 69);
        assert_eq!(n163_midi(247472 * 2), 81);
        assert_eq!(n163_midi(247472 / 2), 57);
    }

    #[test]
    fn n163_count_change_preserves_state() {
        // Start at 8 slots, slot 7 sounding A440 (numch 8 needs
        // double the freq of the numch-4 case), muted + selected.
        let mut viz = Viz::new(0x10);
        viz.selected = 12;
        viz.mask &= !(1 << 12);
        let (s, peaks) = n163_shadow(8, 7, 123736, 64, 15, 10);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.lane_count, 13);
        assert_eq!(viz.at_age(12, 0), (69, 10));
        // Shrink to 4: slot 7 moves lane 12 -> 8 with its history,
        // mute and selection; absent slots stay enabled in exp_mask.
        let (s, peaks) = n163_shadow(4, 7, 0, 64, 0, 0);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.lane_count, 9);
        assert_eq!(viz.selected, 8);
        assert_eq!(viz.mask >> 8 & 1, 0);
        assert_eq!(viz.exp_mask(), 0xFFFFFF & !(1 << 23));
        assert_eq!(viz.at_age(8, 1), (69, 10));
        // Mute slot 4, dip to 1 channel (slot 4 absent: exp_mask
        // bit 20 back on, no leak), return to 4: mute restored.
        viz.mask &= !(1 << 5);
        let (s, peaks) = n163_shadow(1, 7, 0, 64, 0, 0);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.lane_count, 6);
        assert_eq!(viz.exp_mask() >> 20 & 1, 1);
        let (s, peaks) = n163_shadow(4, 7, 0, 64, 0, 0);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.lane_count, 9);
        assert_eq!(viz.mask >> 5 & 1, 0);
        assert_eq!(viz.exp_mask() >> 20 & 1, 0);
        // Selected slot disappearing clamps selection to the tail.
        let (s, peaks) = n163_shadow(8, 7, 0, 64, 0, 0);
        viz.sample(&[0; 22], 0, &s, &peaks);
        viz.selected = 5; // slot 0
        let (s, peaks) = n163_shadow(4, 7, 0, 64, 0, 0);
        viz.sample(&[0; 22], 0, &s, &peaks);
        assert_eq!(viz.selected, 8);
        // All chips at 8 N163 channels: 29 lanes survive sampling.
        let (s, peaks) = n163_shadow(8, 7, 0, 64, 0, 0);
        let viz = exp_sample(0x3F, s, peaks);
        assert_eq!(viz.lane_count, 29);
    }

    /// Push a chronological column history into lane 0.
    fn history(cols: &[(i16, u8)]) -> Viz {
        let mut viz = Viz::new(0);
        for &(midi, vol) in cols {
            viz.hist[0][viz.head] = (midi, vol);
            viz.head = (viz.head + 1) % COLS;
        }
        viz
    }

    /// Effective states oldest..newest as a string: H head,
    /// . sounding, ~ bridged gap, _ silent/notched.
    fn states(viz: &Viz, n: usize) -> String {
        (0..n)
            .rev()
            .map(|age| {
                let (m, v, head) = viz.effective(0, age);
                if v == 0 || m < 0 {
                    '_'
                } else if head {
                    'H'
                } else if viz.at_age(0, age).1 == 0 {
                    '~'
                } else {
                    '.'
                }
            })
            .collect()
    }

    #[test]
    fn beat_pulses_split_long_holds_bridge() {
        // Megami Tensei II N163 beat pulse, columns as sampled at
        // 30 Hz (peak of 2 frames): envelope 6,6,4 repeating with
        // no silent column. Each beat must be its own block with a
        // notched gap and a head (rhythm flash per beat).
        let mut cols = Vec::new();
        for _ in 0..4 {
            cols.extend_from_slice(&[(69, 6), (69, 6), (69, 4)]);
        }
        let viz = history(&cols);
        assert_eq!(states(&viz, cols.len()), "H._H._H._H..");
        // Gated pulse with a real silent gap (ON 3 cols, off 3):
        // >= 100 ms silence is never bridged.
        let mut cols = Vec::new();
        for _ in 0..3 {
            cols.extend_from_slice(&[
                (69, 9), (69, 9), (69, 5), (-1, 0), (-1, 0), (-1, 0),
            ]);
        }
        let viz = history(&cols);
        assert_eq!(states(&viz, cols.len()), "H..___H..___H..___");
        // Short segment + brief gap is a pulse, not a hold reload.
        let mut cols = Vec::new();
        for _ in 0..3 {
            cols.extend_from_slice(&[(69, 12), (69, 12), (69, 12), (-1, 0)]);
        }
        let viz = history(&cols);
        assert_eq!(states(&viz, cols.len()), "H.._H.._H.._");
        // True hold, constant volume, driver reloads with a 1-2
        // column level drop: bridged into one bar, no new head.
        for gap in 1..=2 {
            let mut cols = Vec::new();
            for _ in 0..3 {
                for _ in 0..12 {
                    cols.push((69, 12));
                }
                for _ in 0..gap {
                    cols.push((-1, 0));
                }
            }
            let viz = history(&cols);
            let st = states(&viz, cols.len());
            assert_eq!(st.matches('H').count(), 1, "gap {gap}: {st}");
            assert!(st.contains('~'), "gap {gap}: {st}");
        }
        // Gradual swell/trough is one note, not a retrigger.
        let cols: Vec<(i16, u8)> = [2, 3, 4, 6, 8, 10, 12, 12, 10, 8, 6, 4, 3, 2, 3, 4, 6, 8, 10, 12]
            .iter()
            .map(|&v| (69, v))
            .collect();
        let viz = history(&cols);
        assert_eq!(states(&viz, cols.len()).matches('H').count(), 1);
        // Pitch change after a brief gap is a head (unchanged).
        let mut cols = vec![(69, 12); 8];
        cols.push((-1, 0));
        cols.extend_from_slice(&[(72, 12); 4]);
        let viz = history(&cols);
        assert!(viz.effective(0, 3).2);
    }

    #[test]
    fn jungle_theme_thresholds_and_panel_layout() {
        // Scenery on through 8 lanes (VRC6/5B/MMC5), off above.
        assert!(jungle_on(5));
        assert!(jungle_on(8));
        assert!(!jungle_on(9));
        assert!(!jungle_on(11)); // VRC7
        assert!(!jungle_on(13)); // N163 x8
        assert!(!jungle_on(29));
        // Panel: full waveform+bar at 5-8 lanes, small waveform
        // at 9-11, bar only at 12-13, label only below.
        assert_eq!(panel_layout(lane_h(5)), (14, 3));
        assert_eq!(panel_layout(lane_h(8)), (7, 3));
        assert_eq!(panel_layout(lane_h(11)), (8, 3));
        assert_eq!(panel_layout(lane_h(13)), (0, 2));
        assert_eq!(panel_layout(lane_h(29)), (0, 0));
        // Soldier fits the top lane through 11 lanes, not 13.
        assert!(lane_h(11) >= 14);
        assert!(lane_h(13) < 14);
        // Layout bounds: panel + roll inside the 266 px screen,
        // rhythm spawn (judge 64 + 45 cols * 4 px) too.
        assert!(PANEL_W < PLOT_X);
        assert!(PLOT_X + COLS * 2 <= ui::W);
        assert!(64 + RHYTHM_TRAVEL_COLS * 4 + 4 <= ui::W);
        // Waveform glyph per channel kind.
        assert_eq!(wave_of(0), Wave::Square);
        assert_eq!(wave_of(2), Wave::Triangle);
        assert_eq!(wave_of(3), Wave::Noise);
        assert_eq!(wave_of(4), Wave::Sample);
        assert_eq!(wave_of(7), Wave::Saw);
        assert_eq!(wave_of(8), Wave::Wavetable);
        assert_eq!(wave_of(12), Wave::Fm);
        assert_eq!(wave_of(20), Wave::Sample);
        assert_eq!(wave_of(21), Wave::Wavetable);
    }

    /// Sample one APU column: SQ1 at A440 with the given level.
    fn sample_sq1(viz: &mut Viz, vol: u8) {
        let mut regs = [0u8; 22];
        regs[2] = 253; // period lo, A440
        viz.sample(&regs, vol as u32, &[0; 119], &[0; 24]);
    }

    #[test]
    fn soldier_fires_on_onsets_and_beats() {
        let mut viz = Viz::new(0);
        // First onset fires; a constant-volume hold does not
        // re-fire and the flash decays away.
        sample_sq1(&mut viz, 12);
        assert_eq!(viz.soldier_flash, 4);
        for _ in 0..6 {
            sample_sq1(&mut viz, 12);
        }
        assert_eq!(viz.soldier_flash, 0);
        // Gated beat pulses (6,6,4 envelope, Megami Tensei II
        // pattern) fire once per beat.
        let mut viz = Viz::new(0);
        let mut fires = 0;
        let mut prev = 0;
        for _ in 0..4 {
            for vol in [6u8, 6, 4] {
                sample_sq1(&mut viz, vol);
                if viz.soldier_flash == 4 && prev != 4 {
                    fires += 1;
                }
                prev = viz.soldier_flash;
            }
        }
        assert_eq!(fires, 4);
        // Muted lane onset makes no sound and does not fire.
        let mut viz = Viz::new(0);
        viz.mask &= !1;
        sample_sq1(&mut viz, 12);
        assert_eq!(viz.soldier_flash, 0);
        // Rhythm view: no firing at spawn (sample time); firing
        // happens at the judgment line in draw_rhythm.
        let mut viz = Viz::new(0);
        viz.rhythm = true;
        sample_sq1(&mut viz, 12);
        assert_eq!(viz.soldier_flash, 0);
    }
}
