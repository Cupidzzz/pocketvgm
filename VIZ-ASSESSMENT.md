# Pocket NSF 声道拆解播放器 — PocketVGM fork 评估 (2026-12-26)

目标：通用 NSF 播放 + 分声道滚动音符画面 + 声道开关，运行于 Analogue Pocket。
基础：M4chanic/pocketvgm @ c048c0d (2026-12-24), GPL-3.0，本地克隆于 ~/workspace/pocket-nsf，分支 viz-nsf。

## 现有架构（已核实源码）

- RISC-V 软核 (LiteX) + Rust UI：文件读取、播放列表、UI 绘制。
  UI 为 266x240 RGB565 双缓冲帧缓冲 (core/lang/rust/examples/player/src/ui.rs)，
  put_px 逐像素绘制，present() 等帧计数翻页。画钢琴卷帘足够。
- FPGA (Cyclone V)：6502 (Arlet) 跑 NSF INIT/PLAY，NES APU (MiSTer NES_MiSTer 的 apu.sv)，
  扩展芯片 VRC6 (rtl/chipbox/vrc6.sv)、FDS (fds.sv)、VRC7 (opll2opl.sv 转 OPL3)、
  Sunsoft 5B (jt49)。缺 MMC5、N163、VT02+。
- chipbox.sv 是 Wishbone 从设备 @0x8000_0000，寄存器图有大量空闲字偏移，
  可加 viz 快照寄存器组。CPU 写声音寄存器的译码已存在 (snd_wr, vrc6_wr 等)。
- APU 内部声道采样 Sq1Sample/Sq2Sample/TriSample/NoiSample 在 apu.sv 内
  直接进混音器，未导出。逐声道静音需在 apu.sv 混音入口加门控（小改动）。
- Console 核心 ALM 占用 92% (16927/18480)，时序余量 -0.702ns，塞不下 MMC5/N163。
- 构建：GitHub Actions + raetro/quartus:21.1 docker 跑 Quartus；本地无 cargo/verilator/quartus/docker。
  sim/chipbox_tb 有 Verilator 测试台，可做 RTL 仿真验证。

## 方案

做 NES 专用精简核心：保留 RISC-V/UI/文件/6502/APU/扩展芯片，
移除 Mega Drive/PCE/GB/MSX 等其他机种芯片，释放 ALM 给：
1. 寄存器影子快照（chipbox 内旁路记录 CPU 对 APU/VRC6/FDS/5B/VRC7 的写入，
   经 Wishbone 暴露给 Rust，每帧读一次解码音符，逻辑复用网页版 nsf_core.js 的解码）；
2. 逐声道静音门控（apu.sv 混音入口 + 各扩展芯片输出门控，Rust 按键控制）；
3. 后续补 MMC5、N163（可移植 MiSTer NES 的实现，精简后应有空间）。

UI：在 Rust player 里加拆解画面模式，266x240 画 5-13 条轨道滚动音符条，
按键切换声道开关/独奏。文件选择、子曲目切换沿用现有逻辑。

## 里程碑

- M1 原型：精简核心能编译出比特流 + 2A03 五声道拆解画面 + 静音，Castlevania NSF 验证。
  前置：构建链路（GitHub fork 跑 CI，或本地装 Quartus Lite 21.1 + Rust 工具链）。
- M2：VRC6/FDS/5B/VRC7 轨道。
- M3：MMC5、N163 芯片补齐，真正“任何 NSF”。
- 每版需 Camila 在 Pocket 实机测试反馈。

## 风险

- 时序余量为负，精简后需重新收敛；Quartus 种子矩阵在 CI 里已有。
- 影子寄存器只能看到 CPU 写入，包络/长度计数器内部状态靠 Rust 近似（同网页版）。
- VRC7 经 OPL3 转译，音符解码从寄存器写入推断即可。
