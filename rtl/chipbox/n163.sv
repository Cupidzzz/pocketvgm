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
// Обновление канала — конвейер на семь тактов clk (бюджет огромный:
// обновление раз в 15 cen, а cen — примерно раз в 32 clk). Одним
// тактом путь «ОЗУ -> фаза+wrap -> волна -> умножение -> held» в
// 17.5 нс не влезал (26 нс, slack -9.1 нс), поэтому стадии разрезаны
// регистрами, каждая стадия — один такт:
//   A (тик обновления): регистры канала из ОЗУ в регистры конвейера;
//   B: phase += freq;
//   C: первый wrap;
//   D: второй wrap, фаза обратно в ОЗУ, индекс сэмпла;
//   E: байт волны из ОЗУ -> ниббл;
//   F: (ниббл-8)*vol;
//   G: результат -> held и трекеры размаха.
// Сумма каналов для звука — свой трёхтактный конвейер (гейтинг
// маской -> дерево сложения -> умножение на scale): одним тактом
// «viz_exp_en -> гейтинг восьми held -> сумма -> умножение -> snd»
// давал slack -3.5 нс. Уровни и data_dout тоже зарегистрированы:
// иначе размах и 128:1-мультиплексор ОЗУ тянулись в chipbox в
// чужой конус (пиковые регистры и cpu_di). Задержки в 1-2 такта clk
// на фоне CPU-цикла (~32 clk) и чтения пиков на 30 Гц не видны.
// held обновляется на 6 тактов clk позже тика, чем при однотактном
// обновлении, — на фоне 15 CPU-циклов между обновлениями канала это
// не слышно и не видно. Запись CPU в регистры канала посреди
// конвейера даст одно устаревшее обновление, а запись в байты фазы
// до стадии D будет затёрта writeback'ом (в самом такте D запись CPU
// выигрывает, как раньше); в настоящем чипе гонка та же.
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

  // Чтение порта данных зарегистрировано: 128:1-мультиплексор ОЗУ
  // иначе шёл последовательно с приоритетным мультиплексором cpu_di
  // в chipbox в одном такте. Отставание на 1 clk безвредно: адрес
  // выставляется записью в $F800, читается $4800 минимум CPU-цикл
  // спустя (~32 clk), автоинкремент между чтениями тоже успевает.
  reg [7:0] dout_r = 0;
  always @(posedge clk) begin
    dout_r <= rst ? 8'd0 : ram[addr_r];
  end
  assign data_dout = dout_r;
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

  // Конвейер обновления (стадии A-G в шапке файла). Слот защёлкивается
  // на стадии A: numch посреди конвейера может измениться, обновление
  // всё равно доводится до конца для исходного слота — сумма и уровни
  // гейтятся живым slot_lo, так что неактивный слот не слышен.
  localparam [2:0] UPD_IDLE = 3'd0;
  localparam [2:0] UPD_B = 3'd1;
  localparam [2:0] UPD_C = 3'd2;
  localparam [2:0] UPD_D = 3'd3;
  localparam [2:0] UPD_E = 3'd4;
  localparam [2:0] UPD_F = 3'd5;
  localparam [2:0] UPD_G = 3'd6;
  reg [2:0] upd_state = UPD_IDLE;
  reg [2:0] upd_slot = 0;
  reg [17:0] upd_freq = 0;
  reg [23:0] upd_phase = 0;
  reg [8:0] upd_length = 0;
  reg [7:0] upd_wave_addr = 0;
  reg [3:0] upd_vol = 0;
  reg [24:0] upd_phase_sum_r = 0;
  reg [24:0] upd_phase_w1 = 0;
  reg [7:0] upd_sample_idx = 0;
  reg [3:0] upd_nibble = 0;
  reg signed [8:0] upd_out_r = 0;
  // lvl_clr посреди конвейера: размах уже сброшен от старого held,
  // поэтому результат этого обновления в трекер не добавляем — как
  // раньше, когда очистка и обновление совпадали в одном такте.
  reg upd_lvl_hold = 0;

  // Стадия A: байты регистров канала eff_slot. Мультиплексоры ОЗУ на
  // этом и заканчиваются: дальше по конвейеру только регистры.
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

  // Стадии B-D: предел wrap — length<<16, до 1<<24 при length=256.
  // Фаза до обновления меньше предела, freq < 2^18 <= limit, значит
  // одного вычитания хватает. Второе — страховка на случай, если CPU
  // записал фазу/длину вразнобой: остаток догонит wrap за следующие
  // обновления, а не зависнет и не уйдёт в делитель. Сложение фазы,
  // сравнение и вычитание wrap разнесены по тактам: последовательно
  // это три 25-битных цепочки переноса в одном конусе.
  wire [24:0] upd_limit = {upd_length, 16'b0};
  wire [24:0] upd_phase_sum = {1'b0, upd_phase} + {7'b0, upd_freq};
  wire [24:0] upd_phase_b = upd_phase_sum_r >= upd_limit
      ? upd_phase_sum_r - upd_limit : upd_phase_sum_r;
  wire [24:0] upd_phase_w = upd_phase_w1 >= upd_limit
      ? upd_phase_w1 - upd_limit : upd_phase_w1;
  wire [7:0] upd_idx_next = upd_wave_addr + upd_phase_w[23:16];

  // Стадия E: байт волны по защёлкнутому индексу сэмпла
  wire [7:0] upd_wave_byte = ram[{1'b0, upd_sample_idx[7:1]}];
  wire [3:0] upd_nibble_next = upd_sample_idx[0]
      ? upd_wave_byte[7:4] : upd_wave_byte[3:0];

  // Стадия F: (nibble-8)*vol: -120..105. Умножение отдельно от
  // записи held и сравнений трекера на стадии G.
  wire signed [8:0] upd_out = ($signed({1'b0, upd_nibble}) - 9'sd8)
      * $signed({5'b0, upd_vol});

  integer i;
  always @(posedge clk) begin
    if (rst) begin
      addr_r <= 0;
      autoinc <= 0;
      div <= 0;
      cur_slot <= 3'd7;
      upd_state <= UPD_IDLE;
      upd_lvl_hold <= 0;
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

      // Делитель обновления и стадия A конвейера. Если конвейер ещё
      // занят (cen абсурдно быстрый — в норме между тиками ~480 clk
      // при семи стадиях), обновление пропускаем, делитель и круг
      // слотов идут дальше как обычно.
      if (cen) begin
        if (div == 4'd14) begin
          div <= 0;
          cur_slot <= eff_slot == slot_lo ? 3'd7 : eff_slot - 3'd1;
        end else begin
          div <= div + 4'd1;
        end
      end
      if (upd_tick && upd_state == UPD_IDLE) begin
        upd_state <= UPD_B;
        upd_slot <= eff_slot;
        upd_freq <= freq;
        upd_phase <= phase;
        upd_length <= length;
        upd_wave_addr <= r_wave_addr;
        upd_vol <= r_vol[3:0];
        upd_lvl_hold <= lvl_clr;
      end

      // Стадии B-G: по одному такту clk, cen тут уже не нужен
      case (upd_state)
        UPD_B: begin
          upd_phase_sum_r <= upd_phase_sum;
          upd_state <= UPD_C;
          if (lvl_clr) upd_lvl_hold <= 1;
        end
        UPD_C: begin
          upd_phase_w1 <= upd_phase_b;
          upd_state <= UPD_D;
          if (lvl_clr) upd_lvl_hold <= 1;
        end
        UPD_D: begin
          upd_sample_idx <= upd_idx_next;
          upd_state <= UPD_E;
          if (lvl_clr) upd_lvl_hold <= 1;
          // Фаза обратно в ОЗУ. Запись CPU в тот же такт по тому же
          // адресу выигрывает: она стоит выше по тексту блока, но
          // блок один — порядок присваиваний решает, поэтому запись
          // порта продублирована после writeback.
          ram[{1'b1, upd_slot, 3'b001}] <= upd_phase_w[7:0];
          ram[{1'b1, upd_slot, 3'b011}] <= upd_phase_w[15:8];
          ram[{1'b1, upd_slot, 3'b101}] <= upd_phase_w[23:16];
          if (data_wr && !addr_wr) ram[addr_r] <= data_din;
        end
        UPD_E: begin
          upd_nibble <= upd_nibble_next;
          upd_state <= UPD_F;
          if (lvl_clr) upd_lvl_hold <= 1;
        end
        UPD_F: begin
          upd_out_r <= upd_out;
          upd_state <= UPD_G;
          if (lvl_clr) upd_lvl_hold <= 1;
        end
        UPD_G: begin
          upd_state <= UPD_IDLE;
          upd_lvl_hold <= 0;
          held[upd_slot] <= upd_out_r;
          if (!lvl_clr && !upd_lvl_hold) begin
            if (upd_out_r < lvl_min[upd_slot]) lvl_min[upd_slot] <= upd_out_r;
            if (upd_out_r > lvl_max[upd_slot]) lvl_max[upd_slot] <= upd_out_r;
          end
        end
        default: ;
      endcase
    end
  end

  // Сумма активных незаглушённых каналов, нормировка ~64/numch
  // множителем из таблицы (ошибка <4%, делитель тут не нужен).
  // Конвейер на три такта: гейтинг маской и slot_lo -> сбалансиро-
  // ванное дерево сложения -> умножение на scale. Одним тактом
  // «viz_exp_en в chipbox -> гейтинг восьми held -> цепочка сложений
  // -> умножение -> snd_r» был худшим путём сборки (slack -3.5 нс);
  // теперь в каждом такте один короткий конус. Арифметика та же:
  // сумма та же (дерево вместо цепочки — сложение ассоциативно,
  // переполнения за 12 бит нет), scale защёлкивается вместе с
  // гейтингом, чтобы пара «сумма/scale» не разъезжалась при смене
  // numch посреди конвейера. Задержка звука +2 clk на слух не
  // существует, маска глушения срабатывает на 2 clk позже.
  reg [6:0] scale_c;
  always @(*) begin
    case (numch)
      4'd1: scale_c = 7'd64;
      4'd2: scale_c = 7'd32;
      4'd3: scale_c = 7'd21;
      4'd4: scale_c = 7'd16;
      4'd5: scale_c = 7'd13;
      4'd6: scale_c = 7'd11;
      4'd7: scale_c = 7'd9;
      default: scale_c = 7'd8;
    endcase
  end

  reg signed [8:0] gated_r[8];
  reg [6:0] scale_g_r = 0;
  reg signed [11:0] sum_r = 0;
  reg [6:0] scale_r = 0;
  reg signed [15:0] snd_r = 0;

  wire signed [9:0] pair0 = gated_r[0] + gated_r[1];
  wire signed [9:0] pair1 = gated_r[2] + gated_r[3];
  wire signed [9:0] pair2 = gated_r[4] + gated_r[5];
  wire signed [9:0] pair3 = gated_r[6] + gated_r[7];
  wire signed [10:0] quad0 = pair0 + pair1;
  wire signed [10:0] quad1 = pair2 + pair3;
  wire signed [11:0] sum_c = quad0 + quad1;
  wire signed [18:0] scaled = sum_r * $signed({1'b0, scale_r});

  integer s;
  always @(posedge clk) begin
    if (rst) begin
      for (s = 0; s < 8; s = s + 1) gated_r[s] <= 9'sd0;
      scale_g_r <= 7'd0;
      sum_r <= 12'sd0;
      scale_r <= 7'd0;
      snd_r <= 16'sd0;
    end else begin
      for (s = 0; s < 8; s = s + 1)
        gated_r[s] <= (s >= slot_lo && !chan_dis[s]) ? held[s] : 9'sd0;
      scale_g_r <= scale_c;
      sum_r <= sum_c;
      scale_r <= scale_g_r;
      snd_r <= scaled[15:0];
    end
  end
  assign snd = snd_r;

  // Уровни: размах >>3, потолок 15; неактивные слоты — ноль.
  // Зарегистрированы: иначе вычитание размаха и потолок стояли
  // последовательно со сравнением пиковых регистров в chipbox.
  // lvl_clr чистит регистр в том же такте, что и трекеры, иначе
  // пиковый регистр chipbox на следующем такте перещёлкнул бы
  // устаревший размах поверх только что сброшенного пика.
  wire [31:0] levels_c;
  genvar g;
  generate
    for (g = 0; g < 8; g = g + 1) begin : lvl
      wire signed [9:0] range = lvl_max[g] - lvl_min[g];
      assign levels_c[g*4 +: 4] = g < slot_lo ? 4'd0
          : range > 10'sd120 ? 4'd15 : range[6:3];
    end
  endgenerate
  reg [31:0] levels_r = 0;
  always @(posedge clk) begin
    levels_r <= (rst || lvl_clr) ? 32'd0 : levels_c;
  end
  assign levels = levels_r;

endmodule
