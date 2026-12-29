`timescale 1ns/1ps

// 40 × 30 字符画布，整页在垂直消隐期写入，主数值放大四倍。
module vga_text (
    input wire         clk, reset, frame_start,
    input wire [9:0]   x, y,
    input wire [319:0] line,
    input wire         alert,
    input wire [2:0]   selected,
    input wire [6:0]   cursor,
    output reg [4:0]   row,
    output reg [11:0]  rgb
);
    reg [7:0] page [0:2047];
    reg [319:0] shift;
    reg [5:0] tick;
    reg ready, load_line, shifting;
    initial begin
        row = 31;
        tick = 0;
        ready = 0;
        load_line = 0;
        shifting = 0;
    end
    always @(posedge clk) begin
        // 中断写页后丢弃整页，等下一次消隐重写完全部 30 行才开放读出。
        if (reset) begin
            row <= 31;
            tick <= 0;
            ready <= 0;
            load_line <= 0;
            shifting <= 0;
            shift <= 0;
        end else if (frame_start) begin
            row <= 0;
            tick <= 0;
        end else if (row < 30) begin
            // 每行先留出流水线时间，随后每拍写入一个字符。
            tick <= tick + 1'b1;
            load_line <= tick == 6;
            shifting <= tick >= 7 && tick < 47;
            if (load_line)
                shift <= line;
            else if (shifting) begin
                page[{row, tick - 6'd8}] <= shift[319:312];
                shift <= {shift[311:0], 8'b0};
            end else if (tick == 63) begin
                row <= row + 1'b1;
                if (row == 29) ready <= 1;
            end
        end
    end

    localparam [11:0] CANVAS = 12'h112, PANEL = 12'h123, BAND = 12'h234,
                      RULE = 12'h345, INK = 12'heff, DIM = 12'habc,
                      AQUA = 12'h5ed, GOLD = 12'hfc7, ERROR = 12'hf87;
    wire large_text = y >= 96 && y < 160;
    wire [10:0] address = large_text ? {5'd6, 2'b0, x[9:6]} : {y[8:4], x[9:4]};
    wire [2:0] font_y = large_text ? y[5:3] ^ 3'd4 : y[3:1];
    wire [2:0] font_x = large_text ? x[5:3] : x[3:1];
    reg [7:0] code;
    wire [4:0] strokes;
    pixel_font font (.ascii(code), .row(font_y), .bits(strokes));
    reg [7:0] pixels;
    // 高位选择汉字页。按行读出完整 16 像素，与 ASCII 的点阵寄存器同拍。
    (* rom_style = "block" *) reg [15:0] hanzi [0:2047];
    initial $readmemh("rtl/display/hanzi.mem", hanzi);
    reg [15:0] hanzi_row;
    reg is_hanzi;
    wire ink = is_hanzi ? hanzi_row[~x[3:0]] : pixels[~font_x];
    reg [11:0] fg, bg;
    wire [2:0] history_row = y < 344 ? 3'd1 : y < 376 ? 3'd2 : y < 408 ? 3'd3 : 3'd4;
    wire highlight = y >= 312 && y < 440 && history_row == selected;
    wire underline = y >= 156 && y < 160 && x[9:6] >= 3 && x[9:6] <= 9 &&
                     (|(cursor & (7'b1000000 >> (x[9:6] - 4'd3)))) && x[5:3] < 5;
    // 四拍像素窗口：读字符、取点阵、选色，最后由扫描模块锁存同步与 RGB。
    always @(posedge clk) begin
        if (reset || !ready) begin
            code <= 0;
            pixels <= 0;
            hanzi_row <= 0;
            is_hanzi <= 0;
            fg <= 0;
            bg <= 0;
            rgb <= 0;
        end else begin
            code <= page[address];
            pixels <= {strokes, 3'b0};
            hanzi_row <= hanzi[{code[6:0], y[3:0]}];
            is_hanzi <= code[7];
            fg <= INK;
            bg <= CANVAS;
            if (y < 48) begin
                bg <= BAND;
                fg <= x < 304 ? AQUA : INK;
                if (x >= 16 && x < 22 && y >= 13 && y < 33) bg <= AQUA;
            end else if (y >= 56 && y < 192 && x >= 16 && x < 624) begin
                bg <= PANEL;
                fg <= large_text ? INK : y < 96 ? AQUA : alert ? ERROR : DIM;
                if (underline) bg <= AQUA;
            end else if (y >= 200 && y < 272 && x >= 16 && x < 624) begin
                bg <= PANEL;
                fg <= y < 232 ? GOLD : INK;
                if (x < 20) bg <= GOLD;
            end else if (y >= 280 && y < 440) begin
                fg <= y < 312 || x >= 448 ? AQUA : DIM;
                if (highlight && x >= 16 && x < 624) bg <= BAND;
                if (y == 309 && x >= 32 && x < 608) bg <= RULE;
            end else if (y >= 440) begin
                bg <= BAND;
                fg <= DIM;
            end
            rgb <= ink ? fg : bg;
        end
    end
endmodule
