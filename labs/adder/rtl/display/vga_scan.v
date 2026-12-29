`timescale 1ns/1ps

// 100 MHz 单时钟，四拍一个像素，800 × 525 总扫描范围。
module vga_scan (
    input  wire        clk, reset,
    input  wire [11:0] rgb,
    output reg  [9:0]  x,
    output reg  [9:0]  y,
    output wire        frame_start,
    output reg  [3:0]  red,
    output reg  [3:0]  green,
    output reg  [3:0]  blue,
    output reg         hsync,
    output reg         vsync
);
    reg [1:0] phase;
    assign frame_start = (x == 10'd0 && y == 10'd480 && phase == 2'd0);

    initial begin
        phase = 2'd0;
        x = 10'd0;
        y = 10'd0;
        {red, green, blue} = 12'h000;
        hsync = 1'b1;
        vsync = 1'b1;
    end

    always @(posedge clk) begin
        if (reset) begin
            phase <= 2'd0;
            x <= 10'd0;
            y <= 10'd0;
            {red, green, blue} <= 12'h000;
            hsync <= 1'b1;
            vsync <= 1'b1;
        end else begin
            phase <= phase + 2'd1;
            if (phase == 2'd3) begin
                // 同步与颜色在同一沿输出，x/y 同时指向下一个待绘制像素。
                {red, green, blue} <= (x < 10'd640 && y < 10'd480) ? rgb : 12'h000;
                hsync <= !(x >= 10'd656 && x < 10'd752);
                vsync <= !(y >= 10'd490 && y < 10'd492);
                if (x == 10'd799) begin
                    x <= 10'd0;
                    y <= (y == 10'd524) ? 10'd0 : y + 10'd1;
                end else begin
                    x <= x + 10'd1;
                end
            end
        end
    end
endmodule
