`timescale 1ns/1ps

module panel (
    input  wire [4:0]  slot,
    input  wire        blank,
    input  wire [63:0] lights, digits,
    input  wire [23:0] rgb,
    output wire [15:0] led,
    output wire [5:0]  channels,
    output wire [7:0]  an, ca
);
    // Bit reversal spreads light pulses across the scan. Each tri-color die
    // can be on for at most 15 of 32 slots (Digilent recommends <= 50%).
    wire [4:0] threshold = {slot[0],slot[1],slot[2],slot[3],slot[4]};
    genvar i;
    generate
        for (i = 0; i < 16; i = i+1) begin : green
            assign led[i] = !blank && lights[4*i +: 4] > threshold[4:1];
        end
        for (i = 0; i < 6; i = i+1) begin : color
            assign channels[i] = !blank && {1'b0,rgb[4*i +: 4]} > threshold;
        end
    endgenerate
    assign an = blank ? 8'hff : ~(8'h01 << slot[2:0]);
    assign ca = blank ? 8'hff : ~digits[{slot[2:0], 3'b000} +: 8];
endmodule
