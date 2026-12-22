`timescale 1ns/1ps

module tb_tide;
    reg clk = 0;
    reg tick = 0;
    reg enter = 0;
    reg [2:0] speed = 3;
    reg [1:0] hit = 0;
    reg [15:0] pluck = 0;
    wire [63:0] lights, digits;
    wire [23:0] rgb;

    tide dut (.*);
    always #5 clk = ~clk;

    task automatic frame(input bit restart, input [1:0] keys, input [15:0] switches);
        begin
            @(negedge clk);
            tick = 1;
            enter = restart;
            hit = keys;
            pluck = switches;
            @(posedge clk); #1;
            tick = 0;
            enter = 0;
            hit = 0;
            pluck = 0;
            repeat (8) @(negedge clk);
            if (^{lights, digits, rgb} === 1'bx) $fatal(1, "unknown output");
        end
    endtask

    task automatic coast(input integer count);
        repeat (count) frame(0, 0, 0);
    endtask

    reg [151:0] held;
    reg [63:0] previous;
    integer i, s, time_to_left, last_time, changes, peak_count;
    initial begin
        frame(1, 0, 0);
        if (!digits[56] || !digits[3] || lights[63:48] == 0 || lights[15:0] == 0)
            $fatal(1, "entry must show a crest and trough");
        held = {lights, digits, rgb};
        hit = 3;
        pluck = '1;
        speed = 5;
        repeat (19) @(negedge clk);
        if ({lights, digits, rgb} !== held) $fatal(1, "field moved without tick");

        // A single right-hand impulse cannot reach the far end instantaneously.
        last_time = 200;
        for (s = 1; s <= 5; s = s + 1) begin
            speed = s[2:0];
            frame(1, 1, 0);
            if (lights !== 64'hf || !digits[0] || rgb[11:8] <= rgb[3:0])
                $fatal(1, "right key did not launch a positive pulse");
            time_to_left = 0;
            while (!lights[63:60] && time_to_left < 140) begin
                coast(1);
                time_to_left = time_to_left + 1;
                if (time_to_left < 15 && lights[63:60]) $fatal(1, "wrapped at edge");
            end
            if (time_to_left >= last_time || time_to_left >= 140 || !digits[56])
                $fatal(1, "missing, delayed or inverted incident wave at speed %0d", s);
            if (speed == 3 && (time_to_left < 50 || time_to_left > 100))
                $fatal(1, "default traverse too fast or too slow");
            last_time = time_to_left;
            $display("speed %0d: right to left in %0d ms", s, 10 * time_to_left);
            coast(time_to_left / 15);
            if (!digits[59] || rgb[15:12] <= rgb[23:20])
                $fatal(1, "left fixed end did not invert the pulse");
            coast(2 * (time_to_left / 15));
            if (!digits[51] || lights[55:52] == 0 || lights[55:52] >= 15)
                $fatal(1, "reflected wave must propagate back with loss");
        end

        speed = 3;
        frame(1, 2, 0);
        if (lights !== 64'hf000_0000_0000_0000) $fatal(1, "left key mapped incorrectly");
        coast(80);
        if (!digits[3] || rgb[3:0] <= rgb[11:8]) $fatal(1, "right reflection missing");
        frame(0, 3, 0);
        if (lights[63:60] != 15 || lights[3:0] != 15) $fatal(1, "dual key response");
        coast(35);
        if (lights[31:28] < 8 || lights[35:32] < 8) $fatal(1, "inward collision missing");

        // Compare isolated and overlapping wavefronts at the midpoint.
        frame(1, 0, 16'h0010);
        coast(20);
        if (!lights[3:0] || lights[3:0] != lights[35:32]) $fatal(1, "asymmetric split");
        previous = lights;
        frame(1, 0, 16'h1010);
        if (lights !== 64'h000f_0000_000f_0000) $fatal(1, "multi-pluck mapping");
        coast(20);
        if (lights[35:32] <= previous[35:32]) $fatal(1, "no constructive superposition");
        for (i = 0; i < 16; i = i + 1) begin
            frame(0, 0, 16'h1 << i);
            if (lights[4*i+:4] != 15) $fatal(1, "pluck %0d not immediate", i);
        end

        // Repeated forcing must remain bounded; idle must recover and keep moving.
        repeat (300) begin
            frame(0, 3, '1);
            if (lights !== '1 || !digits[0] || !digits[56]) $fatal(1, "overdrive wrapped");
        end
        coast(200);
        repeat (5) begin
            changes = 0;
            peak_count = 0;
            repeat (150) begin
                previous = lights;
                coast(1);
                if (lights != previous) changes = changes + 1;
                if (lights[3:0] >= 14 || lights[63:60] >= 14) peak_count = peak_count + 1;
            end
            if (changes < 25 || peak_count == 0) $fatal(1, "idle waves died out");
        end
        $display("PASS tb_tide");
        $finish;
    end
endmodule
