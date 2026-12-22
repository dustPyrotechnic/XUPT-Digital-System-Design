`timescale 1ns/1ps

module rally (
    input  wire        clk,
    input  wire        tick,
    input  wire        enter,
    input  wire [2:0]  speed,
    input  wire [1:0]  hit,
    output wire [63:0] lights,
    output wire [63:0] digits,
    output reg  [23:0] rgb
);
    localparam [1:0] PREVIEW = 2'd0, PLAY = 2'd1, LOST = 2'd2;
    reg [1:0] mode;
    reg toward_left;
    // Position is measured from the serving edge in 1/256 LED units.
    reg [11:0] position;
    reg [5:0] rate;
    reg [5:0] flash;
    reg [11:0] score, best;

    initial begin
        mode = PREVIEW;
        toward_left = 1'b0;
        position = 12'h600;
        rate = 6'd26;
        flash = 0;
        score = 0;
        best = 0;
    end

    wire [3:0] head = position[11:8];
    wire [12:0] advance = {1'b0, position} + {7'b0, rate};
    wire in_zone = head >= 4'd13;
    wire returned = in_zone && (toward_left ? hit[1] : hit[0]);
    wire [5:0] serve_rate = 6'd17 + 6'd3 * speed;
    wire [11:0] increment = score == 12'h999 ? score :
                            score[7:0] == 8'h99 ? {score[11:8] + 4'd1, 8'h00} :
                            score[3:0] == 4'd9 ? {score[11:4] + 8'd1, 4'h0} :
                            score + 12'd1;

    always @(posedge clk) begin
        if (tick) begin
            if (enter) begin
                mode <= PREVIEW;
                toward_left <= 1'b0;
                position <= 12'h600;
                rate <= serve_rate;
                flash <= 0;
                score <= 0;
            end else if (mode != PLAY && |hit) begin
                mode <= PLAY;
                toward_left <= !hit[1];
                position <= 0;
                rate <= serve_rate;
                flash <= 0;
                score <= 0;
            end else if (mode == PLAY && returned) begin
                // Reflect at the lit LED, even on the last possible tick.
                toward_left <= !toward_left;
                position <= {~head, 8'h00};
                rate <= rate >= 6'd42 ? 6'd44 : rate + 6'd2;
                flash <= 6'd20;
                score <= increment;
                // A single point can only beat the record from a tie.
                if (score == best) best <= increment;
            end else if (mode == PLAY && advance[12]) begin
                mode <= LOST;
                flash <= 6'd63;
            end else begin
                if (flash != 0) flash <= flash - 1'b1;
                if (mode != LOST) begin
                    position <= advance[11:0];
                    if (advance[12]) toward_left <= !toward_left;
                end
            end
        end
    end

    // Mirrored court: lane 15 is always the receiving end. A 5-bit gap
    // separates the leading glow (-1) from the tail without edge wrap.
    wire striking = mode == PLAY && flash != 0;
    wire [3:0] glint = {2'b00, position[7:6]};
    genvar i;
    generate
        for (i = 0; i < 16; i = i + 1) begin : court
            localparam [3:0] INDEX = i;
            wire [3:0] lane = toward_left ? INDEX : ~INDEX;
            wire [4:0] gap = {1'b0, head} - {1'b0, lane};
            wire [3:0] zone = lane >= 13 ? (in_zone ? 4'd5 : 4'd2) :
                              striking && lane < 3 ? 4'd6 : 4'd0;
            wire [3:0] comet = gap == 0 ? 4'd15 :
                               gap == 1 ? 4'd10 - glint :
                               gap == 2 ? 4'd5 - {1'b0, glint[3:1]} :
                               gap == 3 ? 4'd2 :
                               gap == 31 ? glint + glint : 4'd0;
            // The missed edge launches a reverse shock wave, leaving a marker.
            wire [3:0] spill = flash[5] && lane == flash[4:1] ? 4'd15 :
                               flash[5] && lane < flash[4:1] ? 4'd7 :
                               lane >= 13 ? 4'd3 : 4'd0;
            assign lights[4*i +: 4] = mode == LOST ? spill :
                                      comet > zone ? comet : zone;
        end
    endgenerate

    wire [11:0] receiver = in_zone ? 12'hfa0 : {4'h0, head, 4'hf};
    wire [11:0] sender = striking ? 12'h1f6 : 12'h403;
    wire [11:0] red = {1'b1, flash[5:3], 8'h00};
    always @(*) begin
        if (mode == LOST) rgb = {red, red};
        else if (toward_left) rgb = {receiver, sender};
        else rgb = {sender, receiver};
    end

    function [7:0] decimal;
        input [3:0] value;
        begin
            case (value)
                0: decimal = 8'h3f;
                1: decimal = 8'h06;
                2: decimal = 8'h5b;
                3: decimal = 8'h4f;
                4: decimal = 8'h66;
                5: decimal = 8'h6d;
                6: decimal = 8'h7d;
                7: decimal = 8'h07;
                8: decimal = 8'h7f;
                9: decimal = 8'h6f;
                default: decimal = 8'h00;
            endcase
        end
    endfunction

    // A = auto, P = play, H. = hit, F = failure; right-hand H = high score.
    wire [7:0] status = mode == PREVIEW ? 8'h77 : mode == LOST ? 8'h71 :
                        striking ? 8'hf6 : 8'h73;
    assign digits = {status, decimal(score[11:8]), decimal(score[7:4]), decimal(score[3:0]),
                     8'h76, decimal(best[11:8]), decimal(best[7:4]), decimal(best[3:0])};
endmodule
