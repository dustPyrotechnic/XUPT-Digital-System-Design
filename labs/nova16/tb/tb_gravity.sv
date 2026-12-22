`timescale 1ns/1ps

module tb_gravity;
    localparam [1:0] LEFT = 2'b10, RIGHT = 2'b01, ZERO = 2'b11, NONE = 2'b00;
    reg clk = 0, tick = 0, enter = 0;
    reg [2:0] speed = 3;
    reg [1:0] hit = NONE;
    reg signed [7:0] tilt_x = 0, tilt_y = 0, tilt_z = 62;
    wire [63:0] lights, digits;
    wire [23:0] rgb;
    gravity dut (.*);
    always #5 clk = ~clk;

    // Compute the expected signed decimal text independently of the converter.
    function automatic [31:0] axis(input [7:0] label, input integer sample);
        reg [79:0] segments;
        integer mag;
        begin
            segments = 80'h6f7f077d6d664f5b063f;
            mag = sample < 0 ? -sample : sample;
            axis = {sample <= -100 ? 8'h40 : label,
                    mag >= 100 ? 8'h06 : sample < 0 ? 8'h40 : 8'h00,
                    segments[8*((mag/10)%10) +: 8], segments[8*(mag%10) +: 8]};
        end
    endfunction

    integer peak, lit;
    task automatic frame(input [1:0] keys);
        integer i, heads, old_peak;
        old_peak = peak;
        tick = 1;
        hit = keys;
        @(posedge clk); #1;
        tick = 0;
        hit = NONE;
        repeat (16) @(posedge clk); #1;
        if ((^{lights, digits, rgb}) === 1'bx) $fatal(1, "Undefined output");
        if (digits !== {axis(8'h76, tilt_x), axis(8'h6e, tilt_y)})
            $fatal(1, "Bad signed readout: X=%0d Y=%0d digits=%h", tilt_x, tilt_y, digits);
        heads = 0;
        lit = 0;
        for (i = 0; i < 16; i++) begin
            if (lights[i*4 +: 4] != 0) lit++;
            if (lights[i*4 +: 4] >= 8) begin
                heads++;
                peak = i;
            end
        end
        if (heads != 1) $fatal(1, "Lost or duplicated ball: %h", lights);
        if (!enter && keys != ZERO && (peak > old_peak+1 || peak < old_peak-1))
            $fatal(1, "Wrapped or jumped from %0d to %0d", old_peak, peak);
    endtask

    task automatic center(input integer y);
        tilt_y = y;
        frame(ZERO);
        if (lit != 2 || lights[35:32] + lights[31:28] != 15 || lights[35:32] < 7 || lights[31:28] < 7)
            $fatal(1, "Calibration must center and erase the old trail");
    endtask

    task automatic collide(input bit left_wall, output integer elapsed);
        elapsed = 0;
        while ((left_wall ? rgb[23:20] : rgb[11:8]) == 0 && elapsed < 150) begin
            frame(NONE);
            elapsed++;
        end
        if (elapsed == 150 || peak != (left_wall ? 15 : 0))
            $fatal(1, "Missing impact on side %0d: %h %h", left_wall, lights, rgb);
        if ((left_wall ? rgb[11:8] : rgb[23:20]) != 0)
            $fatal(1, "Flash appeared on the wrong side");
        repeat (5) frame(NONE);
        if (peak == (left_wall ? 15 : 0) || (left_wall ? rgb[23:20] : rgb[11:8]) == 0)
            $fatal(1, "No rebound or afterglow");
        repeat (12) frame(NONE);
        if (rgb[23:20] || rgb[11:8]) $fatal(1, "Impact did not fade");
    endtask

    integer n, frames, previous;
    reg [151:0] frozen;
    reg [63:0] centered;
    reg [23:0] color;
    initial begin
        enter = 1;
        frame(NONE);
        enter = 0;
        repeat (10) frame(NONE);
        if (peak < 9 || lit < 3) $fatal(1, "No initial motion or trail on a level board");
        frozen = {lights, digits, rgb};
        hit = ZERO;
        tilt_x = -128;
        tilt_y = 127;
        tilt_z = -128;
        repeat (40) @(posedge clk); #1;
        if ({lights, digits, rgb} !== frozen) $fatal(1, "Advanced without a tick");

        center(20);
        centered = lights;
        tilt_x = 127;
        repeat (64) frame(NONE);
        if (lights != centered) $fatal(1, "Fore/aft X tilt moved the ball along the LED row");
        color = rgb;
        tilt_y = 24;
        repeat (64) frame(NONE);
        if (lights != centered || rgb == color) $fatal(1, "Positive Y dead band or Y color");
        color = rgb;
        tilt_z = 127;
        tilt_y = 16;
        repeat (64) frame(NONE);
        if (lights != centered || rgb == color) $fatal(1, "Negative Y dead band or Z color");
        tilt_x = -128;
        tilt_y = 36;
        repeat (30) frame(NONE);
        if (peak < 9) $fatal(1, "Positive Y must accelerate toward LED15 (left)");
        tilt_x = 127;
        tilt_y = -62;
        repeat (28) frame(NONE);
        if (peak > 6) $fatal(1, "Negative Y must reverse toward LED0 (right)");

        center(0);
        frame(LEFT);
        repeat (6) frame(NONE);
        if (peak > 5) $fatal(1, "Left key did not push right");
        frame(RIGHT);
        repeat (11) frame(NONE);
        if (peak < 9) $fatal(1, "Right key did not reverse the ball");
        collide(1, frames);
        center(0);
        frame(LEFT);
        collide(0, frames);

        previous = 151;
        for (n = 1; n <= 5; n++) begin
            speed = n;
            center(0);
            frame(RIGHT);
            collide(1, frames);
            if (frames >= previous || frames < 14) $fatal(1, "Speed %0d: %0d frames", n, frames);
            previous = frames;
        end

        center(-128);
        tilt_y = 127;
        repeat (40) frame(NONE);
        if (peak < 13) $fatal(1, "+255 Y tilt overflow");
        center(127);
        tilt_y = -128;
        repeat (40) frame(NONE);
        if (peak > 2) $fatal(1, "-255 Y tilt overflow");
        for (n = -128; n <= 127; n++) begin
            tilt_x = n;
            tilt_y = -1-n;
            frame(NONE);
        end
        enter = 1;
        frame(NONE);
        if (lights != centered) $fatal(1, "Stale position or trail on re-entry");
        $display("PASS tb_gravity: Y drives LED15/0, X ignored, calibration, impacts, speed, signed axes, colors");
        $finish;
    end
endmodule
