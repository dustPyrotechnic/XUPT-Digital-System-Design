`timescale 1ns/1ps

module orbit (
    input  wire        clk, tick, enter,
    input  wire [2:0]  speed,
    input  wire [1:0]  hit,
    input  wire [15:0] sw,
    output wire [63:0] lights, digits,
    output wire [23:0] rgb,
    output reg  [1:0]  pattern
);
    reg [8:0] phase;
    initial begin
        phase = 0;
        pattern = 0;
    end

    always @(posedge clk) begin
        if (tick) begin
            if (enter) begin
                phase <= 0;
                pattern <= 0;
            end else begin
                phase <= phase + {6'b0, speed};
                case (hit)
                    2'b01: pattern <= pattern == 2 ? 0 : pattern + 1'b1;
                    2'b10: pattern <= pattern == 0 ? 2 : pattern - 1'b1;
                    default: pattern <= pattern;
                endcase
            end
        end
    end

    function [11:0] hue;
        input [5:0] p;
        reg [3:0] v;
        begin
            v = p[3:0];
            case (p[5:4])
                0: hue = {4'hf, v, 4'h0};
                1: hue = {~v, 4'hf, v};
                2: hue = {4'h0, ~v, 4'hf};
                3: hue = {v, 4'h0, ~v};
            endcase
        end
    endfunction

    // Each position is a point on a 256-unit ring. Sub-LED phase gives the
    // leading edge a continuous crossfade rather than a jumping binary dot.
    function [3:0] tail;
        input [7:0] distance;
        begin
            if (distance >= 240) tail = distance[3:0];
            else if (distance < 64) tail = ~distance[5:2];
            else tail = 0;
        end
    endfunction

    function [7:0] ribbon;
        input [2:0] p;
        begin
            case (p)
                0: ribbon = 8'h03; // A B
                1: ribbon = 8'h42;
                2: ribbon = 8'h50;
                3: ribbon = 8'h18;
                4: ribbon = 8'h0c;
                5: ribbon = 8'h44;
                6: ribbon = 8'h60;
                7: ribbon = 8'h21;
            endcase
        end
    endfunction

    wire [7:0] p = phase[8:1];
    assign rgb = {hue(phase[8:3]), hue(phase[8:3] + 6'd29)};
    genvar i;
    generate
        for (i = 0; i < 16; i = i+1) begin : ring
            localparam [7:0] X = i*16;
            localparam [7:0] RADIUS = i < 8 ? (7-i)*32 : (i-8)*32;
            localparam [4:0] OFFSET = i[4:0] * 5'd5;
            wire [4:0] beat = phase[7:3] + OFFSET;
            reg [3:0] a, b, ripple, shimmer;
            always @(posedge clk) begin
                a <= tail(p - X);
                b <= tail(p + X + 8'd16);
                ripple <= tail(p - RADIUS);
                shimmer <= beat[4] ? ~beat[3:0] : beat[3:0];
            end
            wire [3:0] value = pattern == 0 ? (a > b ? a : b) :
                               pattern == 1 ? ripple : shimmer;
            assign lights[i*4 +: 4] = sw[i] ? ~value : value;
        end
        for (i = 0; i < 8; i = i+1) begin : helix
            localparam [2:0] X = i;
            localparam [2:0] RADIUS = i < 4 ? 3-i : i-4;
            wire [2:0] t = phase[7:5];
            wire [2:0] spin = X[0] ? t : -t;
            assign digits[8*i +: 8] = pattern == 0 ? ribbon(t-X) | ribbon(t+X+3'd1) :
                                      pattern == 1 ? ribbon(t-RADIUS) | (t == RADIUS ? 8'h80 : 8'h00) :
                                      ribbon(spin+X) | ribbon(spin+X+3'd4);
        end
    endgenerate
endmodule
