`timescale 1ns/1ps

module top #(
    parameter [24:0] STEP_CYCLES = 25'd25000000
) (
    input  wire        CLK,
    output wire [15:0] LED,
    output wire [7:0]  SSEG_AN,
    output wire [7:0]  SSEG_CA
);
    reg [24:0] ticks;
    reg [3:0] pos;

    initial begin
        ticks = 0;
        pos = 0;
    end

    always @(posedge CLK) begin
        if (ticks == STEP_CYCLES - 1'b1) begin
            ticks <= 0;
            pos <= pos + 1'b1;
        end else begin
            ticks <= ticks + 1'b1;
        end
    end

    assign LED = 16'h0001 << pos;
    assign SSEG_AN = ~(8'h01 << pos[2:0]);

    // 共阳极，低电平点亮；从高到低依次为 DP、G 至 A。
    localparam [127:0] GLYPHS = {
        8'h8E, 8'h86, 8'hA1, 8'hC6,  // F E d C
        8'h83, 8'h88, 8'h90, 8'h80,  // b A 9 8
        8'hF8, 8'h82, 8'h92, 8'h99,  // 7 6 5 4
        8'hB0, 8'hA4, 8'hF9, 8'hC0   // 3 2 1 0
    };
    assign SSEG_CA = GLYPHS[{pos, 3'b000} +: 8];
endmodule
