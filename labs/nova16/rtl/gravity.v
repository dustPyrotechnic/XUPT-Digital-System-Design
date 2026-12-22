`timescale 1ns/1ps

module gravity (
    input  wire              clk, tick, enter,
    input  wire [2:0]        speed,
    input  wire [1:0]        hit,
    input  wire signed [7:0] tilt_x, tilt_y, tilt_z,
    output reg  [63:0]       lights, digits,
    output reg  [23:0]       rgb
);
    // LED0 = right, LED15 = left. Position and velocity use 1/4096 LED
    // units; the 17-bit signed trial position includes overshoot on both ends.
    localparam [15:0] CENTER = 16'h7800, WALL = 16'hf000;
    reg [15:0] position;
    reg signed [12:0] velocity;
    reg signed [16:0] trial;
    reg signed [7:0] zero_y;
    reg signed [8:0] slope;
    reg [3:0] phase;
    reg [2:0] gear;
    reg [1:0] keys;
    reg restart;
    reg [3:0] hue_y, hue_z, left_flash, right_flash;
    reg [7:0] strength;
    reg signed [12:0] limit, drag_v, accel, candidate, rebound;
    wire [8:0] magnitude = slope[8] ? -slope : slope;
    wire signed [12:0] g = $signed({5'b0, strength});
    wire recenter = restart || &keys;

    initial begin
        phase = 0;
        zero_y = 0;
        position = CENTER;
        velocity = 0;
        left_flash = 0;
        right_flash = 0;
        lights = 0;
        digits = 0;
        rgb = 0;
    end

    // Spread the normal +/-1 g range across a channel, saturating on shocks.
    function [3:0] color;
        input signed [7:0] sample;
        begin
            if (sample > 55) color = 4'hf;
            else if (sample < -56) color = 4'h0;
            else color = sample[6:3] ^ 4'h8;
        end
    endfunction

    // Sample controls only at tick. Phases 1..7 finish a single integration
    // step, then the counter rolls back to idle before the next 10 ms sample.
    always @(posedge clk) begin
        if (tick) begin
            phase <= 1;
            keys <= hit;
            restart <= enter;
            gear <= speed;
            // Nexys 4 DDR mounts the ADXL362 with +Y toward LED15 (left).
            if (&hit) zero_y <= tilt_y;
            slope <= {tilt_y[7], tilt_y} - {zero_y[7], zero_y};
            hue_y <= color(tilt_y);
            hue_z <= color(tilt_z);
        end else if (phase != 0) phase <= phase + 1'b1;

        case (phase)
            1: begin
                // Remove the dead band before scaling. Round drag away from
                // zero symmetrically so even tiny velocities eventually stop.
                strength <= magnitude > 4 ? magnitude[7:0] - 8'd4 : 0;
                drag_v <= velocity - (velocity >>> 8) -
                          (velocity > 0 && |velocity[7:0] ? 13'sd1 : 13'sd0);
                limit <= 13'sd768 + $signed({2'b00, gear, 8'b0});
            end
            2: begin
                case (gear)
                    1: accel <= (g + 13'sd3) >>> 2;
                    2: accel <= (g + 13'sd1) >>> 1;
                    4: accel <= g + (g >>> 1);
                    5: accel <= g <<< 1;
                    default: accel <= g;
                endcase
            end
            3: candidate <= slope[8] ? drag_v - accel : drag_v + accel;
            4: begin
                if (&keys) velocity <= 0;
                else if (keys[1]) velocity <= -limit;
                else if (keys[0]) velocity <= limit;
                else if (restart) velocity <= limit >>> 1;
                else if (candidate > limit) velocity <= limit;
                else if (candidate < -limit) velocity <= -limit;
                else velocity <= candidate;
            end
            5: begin
                trial <= $signed({1'b0, position}) + {{4{velocity[12]}}, velocity};
                // 3/4 restitution on arrival. Pressure against a wall where
                // the ball is already resting must not retrigger the flash.
                rebound <= position == WALL || position == 0 ? 13'sd0 :
                           (velocity >>> 2) - velocity;
            end
            6: begin
                if (recenter) begin
                    position <= CENTER;
                    left_flash <= 0;
                    right_flash <= 0;
                end else begin
                    if (left_flash != 0) left_flash <= left_flash - 1'b1;
                    if (right_flash != 0) right_flash <= right_flash - 1'b1;
                    if (trial <= 0) begin
                        position <= 0;
                        velocity <= rebound;
                        if (rebound != 0) right_flash <= 15;
                    end else if (trial >= 17'sh0f000) begin
                        position <= WALL;
                        velocity <= rebound;
                        if (rebound != 0) left_flash <= 15;
                    end else position <= trial[15:0];
                end
            end
            7: rgb <= {left_flash, position[15:12], hue_z,
                       right_flash, hue_y, ~position[15:12]};
            default: ;
        endcase
    end

    // Crossfade adjacent LEDs. Residual light decays for up to seven ticks
    // and never outshines the new head, including at a half-pixel boundary.
    genvar i;
    generate
        for (i = 0; i < 16; i = i + 1) begin : lane
            localparam [3:0] INDEX = i;
            wire [3:0] old = lights[4*i +: 4];
            reg [3:0] tail;
            wire [3:0] ball = position[15:12] == INDEX ? ~position[11:8] :
                              i != 0 && position[15:12] == INDEX - 1'b1 ? position[11:8] : 0;
            always @(posedge clk) begin
                if (phase == 6) tail <= recenter || old == 0 ? 0 : old[3] ? 7 : old - 1'b1;
                if (phase == 7) lights[4*i +: 4] <= ball > tail ? ball : tail;
            end
        end
    endgenerate

    // At most twelve decimal subtractions per axis, in parallel with physics.
    // Keep the raw readings visible, not the zero-corrected acceleration.
    function [7:0] numeral;
        input [3:0] n;
        begin
            case (n)
                0, 10: numeral = 8'h3f;
                1, 11: numeral = 8'h06;
                2, 12: numeral = 8'h5b;
                3: numeral = 8'h4f;
                4: numeral = 8'h66;
                5: numeral = 8'h6d;
                6: numeral = 8'h7d;
                7: numeral = 8'h07;
                8: numeral = 8'h7f;
                default: numeral = 8'h6f;
            endcase
        end
    endfunction

    function [31:0] readout;
        input [7:0] label;
        input negative;
        input [3:0] tens, ones;
        begin
            // H-62, Y 03, H127. Only -100..-128 need all four positions.
            readout = {negative && tens >= 10 ? 8'h40 : label,
                       tens >= 10 ? 8'h06 : negative ? 8'h40 : 8'h00,
                       numeral(tens), numeral(ones)};
        end
    endfunction

    reg neg_x, neg_y;
    reg [7:0] x, y;
    reg [3:0] tens_x, tens_y;
    always @(posedge clk) begin
        if (tick) begin
            neg_x <= tilt_x[7];
            neg_y <= tilt_y[7];
            x <= tilt_x[7] ? -tilt_x : tilt_x;
            y <= tilt_y[7] ? -tilt_y : tilt_y;
            tens_x <= 0;
            tens_y <= 0;
        end else if (phase != 0) begin
            if (x >= 10) begin
                x <= x - 8'd10;
                tens_x <= tens_x + 1'b1;
            end
            if (y >= 10) begin
                y <= y - 8'd10;
                tens_y <= tens_y + 1'b1;
            end
            if (phase == 13) digits <= {readout(8'h76, neg_x, tens_x, x[3:0]),
                                        readout(8'h6e, neg_y, tens_y, y[3:0])};
        end
    end
endmodule
