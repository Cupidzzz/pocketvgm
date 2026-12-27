//! Host test harness for the viz lane logic (expansion decode,
//! layout A heights, hold bridging). Build like the other host
//! tests in CI: rustc --edition=2021 --test sim/viz_test.rs

mod ui {
    pub const W: usize = 266;
    pub const H: usize = 240;
    pub fn rect(_x: usize, _y: usize, _w: usize, _h: usize, _c: u16) {}
    pub fn text(_x: usize, _y: usize, _s: &str, _c: u16, _scale: usize) -> usize {
        0
    }
    pub fn viz_begin_bg(_c: u16) {}
    pub fn viz_present() {}
}

mod viz {
    include!("../core/lang/rust/examples/player/src/viz.rs");
}

fn main() {}
