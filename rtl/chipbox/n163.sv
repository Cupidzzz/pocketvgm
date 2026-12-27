// n163 — звуковой чип Namco 163 (NSF expansion, NSFViz).
//
// Звуковое ОЗУ 128 байт: $00-$3F — волновые таблицы (нибблы, младший
// первым), $40-$7F — регистры восьми каналов по 8 байт на канал
// (канал s по базе 0x40+8*s). Активны верхние numch каналов,
// numch = ((ram[0x7F]>>4)&7)+1. Один канал обновляется каждые 15
// CPU-циклов (тики cen), по кругу от старшего активного к младшему:
//   freq   = ram[base] | ram[base+2]<<8 | (ram[base+4]&3)<<16
//   length = 256 - (ram[base+4]&0xFC)   (длина волны в нибблах)
//   phase (24 бита, ram[base+1,3,5]) += freq, wrap по length<<16
//   idx    = (ram[base+6] + (phase>>16)) & 0xFF
//   out    = (ниббл ram[idx>>1] - 8) * (ram[base+7]&0xF)
// Фаза пишется обратно в ОЗУ, как в настоящем чипе.
//
// Интерфейс с CPU (декодирует chipbox): addr_wr — запись в адресный
// порт $F800 ({автоинкремент, адрес[6:0]}), data_wr/data_rd — запись
// и чтение порта данных $4800 с автоинкрементом адреса, если включён.
// Регистр $E000 (sound enable) НЕ декодируется: он конфликтует с
// Sunsoft 5B, звук включён всегда, пока чип не в сбросе.
//
// chan_dis глушит каналы только на выходе (сумма), уровни для viz
// считаются по всем активным каналам независимо от маски — как пики
// остальных expansion-чипов. Уровень канала — размах (max-min)
// удержанного выхода с последнего lvl_clr, >>3 с потолком 15: плоская
// волна (постоянный ниббл) даёт ноль, а не «устойчивую ноту».
//
// Сброс чистит всё ОЗУ и выходы: настоящий чип ОЗУ сохраняет, но у
// нас софт-сброс между треками обязан глушить хвост прежнего файла,
// а INIT нового трека переписывает регистры сам.

module n163 (
    input wire clk,
    input wire cen,          // cen_nes: один тик на CPU-цикл
    input wire rst,
    input wire addr_wr,      // пульс записи адресного порта
    input wire [7:0] addr_din,
    input wire data_wr,      // пульс записи порта данных
    input wire [7:0] data_din,
    input wire data_rd,      // пульс чтения порта данных (автоинкремент)
    output wire [7:0] data_dout,
    output wire [6:0] cur_addr,  // текущий адрес ОЗУ (для тени в chipbox)
    input wire [7:0] chan_dis,   // маска глушения по слотам 0-7
    input wire lvl_clr,          // сброс трекеров размаха уровней
    output wire signed [15:0] snd,
    output wire [31:0] levels    // 8 уровней по 4 бита, слот 0 в [3:0]
);

  reg [7:0] ram[128];
  reg [6:0] addr_r = 0;
  reg autoinc = 0;

  assign data_dout = ram[addr_r];
  assign cur_addr = addr_r;

  wire [3:0] numch = {1'b0, ram[7'h7F][6:4]} + 4'd1;
  // Младший активный слот: активны 8-numch .. 7
  wire [2:0] slot_lo = 3'd0 - numch[2:0];  // (8-numch) mod 8; numch=8 -> 0

  // Удержанные выходы каналов и трекеры размаха для уровней
  reg signed [8:0] held[8];
  reg signed [8:0] lvl_min[8];
  reg signed [8:0] lvl_max[8];

  // Делитель обновления: один канал на 15 CPU-циклов
  reg [3:0] div = 0;
  reg [2:0] cur_slot = 3'd7;
  // numch мог уменьшиться под текущим слотом — начинаем круг сверху
  wire [2:0] eff_slot = cur_slot >= slot_lo ? cur_slot : 3'd7;
  wire upd_tick = cen && div == 4'd14;

  // Комбинаторика обновления одного канала
  wire [6:0] base = {1'b1, eff_slot, 3'b000};  // 0x40 + 8*slot
  wire [7:0] r_freq_lo = ram[base];
  wire [7:0] r_phase_lo = ram[base + 7'd1];
  wire [7:0] r_freq_mid = ram[base + 7'd2];
  wire [7:0] r_phase_mid = ram[base + 7'd3];
  wire [7:0] r_len_freq = ram[base + 7'd4];
  wire [7:0] r_phase_hi = ram[base + 7'd5];
  wire [7:0] r_wave_addr = ram[base + 7'd6];
  wire [7:0] r_vol = ram[base + 7'd7];

  wire [17:0] freq = {r_len_freq[1:0], r_freq_mid, r_freq_lo};
  wire [8:0] length = 9'd256 - {1'b0, r_len_freq[7:2], 2'b00};
  wire [23:0] phase = {r_phase_hi, r_phase_mid, r_phase_lo};
  // Предел wrap: length<<16, до 1<<24 при length=256
  wire [24:0] limit = {length, 16'b0};
  wire [24:0] phase_sum = {1'b0, phase} + {7'b0, freq};
  // Фаза до обновления меньше предела, freq < 2^18 <= limit, значит
  // одного вычитания хватает. Второе — страховка на случай, если CPU
  // записал фазу/длину вразнобой: остаток догонит wrap за следующие
  // обновления, а не зависнет и не уйдёт в делитель.
  wire [24:0] phase_w1 = phase_sum >= limit ? phase_sum - limit : phase_sum;
  wire [24:0] phase_w = phase_w1 >= limit ? phase_w1 - limit : phase_w1;

  wire [7:0] sample_idx = r_wave_addr + phase_w[23:16];
  wire [7:0] wave_byte = ram[{1'b0, sample_idx[7:1]}];
  wire [3:0] nibble = sample_idx[0] ? wave_byte[7:4] : wave_byte[3:0];
  // (nibble-8)*vol: -120..105
  wire signed [8:0] out_new = ($signed({1'b0, nibble}) - 9'sd8)
      * $signed({5'b0, r_vol[3:0]});

  integer i;
  always @(posedge clk) begin
    if (rst) begin
      addr_r <= 0;
      autoinc <= 0;
      div <= 0;
      cur_slot <= 3'd7;
      for (i = 0; i < 128; i = i + 1) ram[i] <= 8'd0;
      for (i = 0; i < 8; i = i + 1) begin
        held[i] <= 9'sd0;
        lvl_min[i] <= 9'sd0;
        lvl_max[i] <= 9'sd0;
      end
    end else begin
      // Порты CPU
      if (addr_wr) begin
        addr_r <= addr_din[6:0];
        autoinc <= addr_din[7];
      end else if (data_wr) begin
        ram[addr_r] <= data_din;
        if (autoinc) addr_r <= addr_r + 7'd1;
      end else if (data_rd) begin
        if (autoinc) addr_r <= addr_r + 7'd1;
      end

      // Сброс размахов: от текущего удержанного выхода, не от нуля,
      // иначе плоская волна после очистки показала бы скачок от нуля
      if (lvl_clr) begin
        for (i = 0; i < 8; i = i + 1) begin
          lvl_min[i] <= held[i];
          lvl_max[i] <= held[i];
        end
      end

      // Обновление канала каждые 15 CPU-циклов
      if (cen) begin
        if (div == 4'd14) begin
          div <= 0;
          cur_slot <= eff_slot == slot_lo ? 3'd7 : eff_slot - 3'd1;
          held[eff_slot] <= out_new;
          // Фаза обратно в ОЗУ. Запись CPU в тот же такт по тому же
          // адресу выигрывает: она стоит ниже по тексту блока, но
          // здесь блок один — порядок присваиваний решает, поэтому
          // запись порта продублирована после writeback.
          ram[base + 7'd1] <= phase_w[7:0];
          ram[base + 7'd3] <= phase_w[15:8];
          ram[base + 7'd5] <= phase_w[23:16];
          if (data_wr && !addr_wr) ram[addr_r] <= data_din;
          if (!lvl_clr) begin
            if (out_new < lvl_min[eff_slot]) lvl_min[eff_slot] <= out_new;
            if (out_new > lvl_max[eff_slot]) lvl_max[eff_slot] <= out_new;
          end
        end else begin
          div <= div + 4'd1;
        end
      end
    end
  end

  // Сумма активных незаглушённых каналов, нормировка ~64/numch
  // множителем из таблицы (ошибка <4%, делитель тут не нужен)
  reg signed [11:0] sum;
  reg [6:0] scale;
  integer s;
  always @(*) begin
    sum = 12'sd0;
    for (s = 0; s < 8; s = s + 1) begin
      if (s >= slot_lo && !chan_dis[s])
        sum = sum + held[s];
    end
    case (numch)
      4'd1: scale = 7'd64;
      4'd2: scale = 7'd32;
      4'd3: scale = 7'd21;
      4'd4: scale = 7'd16;
      4'd5: scale = 7'd13;
      4'd6: scale = 7'd11;
      4'd7: scale = 7'd9;
      default: scale = 7'd8;
    endcase
  end
  wire signed [18:0] scaled = sum * $signed({1'b0, scale});
  assign snd = scaled[15:0];

  // Уровни: размах >>3, потолок 15; неактивные слоты — ноль
  genvar g;
  generate
    for (g = 0; g < 8; g = g + 1) begin : lvl
      wire signed [9:0] range = lvl_max[g] - lvl_min[g];
      assign levels[g*4 +: 4] = g < slot_lo ? 4'd0
          : range > 10'sd120 ? 4'd15 : range[6:3];
    end
  endgenerate

endmodule
