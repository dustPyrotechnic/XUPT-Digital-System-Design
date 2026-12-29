`timescale 1ns/1ps

module digit_display #(
    parameter [16:0] SCAN_CYCLES = 17'd100000
) (
    input  wire        clk, reset,
    input  wire        booting,
    output wire        next_frame,
    input  wire [31:0] symbols,
    input  wire [7:0]  cursor, point,
    output reg  [7:0]  an, ca
);
    // 每位 1 ms。换段前后各消隐约 2 us，避免前一位残亮。
    localparam [16:0] SETTLE = (SCAN_CYCLES >> 9) + 1'b1;
    reg [16:0] timer;
    reg [2:0] digit;
    reg [31:0] frame;
    reg [7:0] frame_cursor, frame_point;
    reg [7:0] blink_slots;
    reg blink_off;

    // 共阳极，低电平点亮；A 表示负号，空白位不点亮任何段。
    function [6:0] segments;
        input [3:0] symbol;
        begin
            case (symbol)
                4'd0: segments = 7'h40;
                4'd1: segments = 7'h79;
                4'd2: segments = 7'h24;
                4'd3: segments = 7'h30;
                4'd4: segments = 7'h19;
                4'd5: segments = 7'h12;
                4'd6: segments = 7'h02;
                4'd7: segments = 7'h78;
                4'd8: segments = 7'h00;
                4'd9: segments = 7'h10;
                4'ha: segments = 7'h3f;
                default: segments = 7'h7f;
            endcase
        end
    endfunction

    wire [6:0] glyph = segments(frame[{digit, 2'b00} +: 4]);
    wire hide_digit = frame_cursor[digit] && blink_off;
    // 帧锁存前一拍准备新图案，八位数码管始终显示同一帧。
    assign next_frame = digit == 3'd7 && timer == SCAN_CYCLES - 17'd2;

    always @(posedge clk) begin
        if (reset) begin
            timer <= 0;
            digit <= 0;
            frame <= 32'hffffffff;
            frame_cursor <= 0;
            frame_point <= 0;
            blink_slots <= 0;
            blink_off <= 0;
            an <= 8'hff;
            ca <= 8'hff;
        end else if (timer == SCAN_CYCLES - 1'b1) begin
            timer <= 0;
            an <= 8'hff;
            digit <= digit + 1'b1;
            // 复用 1 ms 扫描节拍，每 250 ms 切换选中位的亮灭状态。
            if (booting) begin
                blink_slots <= 0;
                blink_off <= 0;
            end else if (blink_slots == 8'd249) begin
                blink_slots <= 0;
                blink_off <= ~blink_off;
            end else begin
                blink_slots <= blink_slots + 1'b1;
            end
            // 仅在整帧边界采样，避免输入时同一帧混入两个数。
            if (digit == 3'd7) begin
                frame <= symbols;
                frame_cursor <= cursor;
                frame_point <= point;
            end
        end else begin
            timer <= timer + 1'b1;
            if (timer == SETTLE - 1'b1)
                ca <= hide_digit ? 8'hff : {~frame_point[digit], glyph};
            if (timer == SETTLE + SETTLE - 1'b1)
                an <= ~(8'h01 << digit);
        end
    end
endmodule
