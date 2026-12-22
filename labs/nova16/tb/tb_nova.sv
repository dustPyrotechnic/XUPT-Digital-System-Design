`timescale 1ns/1ps
module tb_nova;
    reg clk = 0, tick = 0, enable = 1;
    reg ready = 0;
    reg signed [7:0] x = 0, y = 0;
    reg [4:0] btn = 0;
    reg [15:0] sw = 16'h1000;
    wire [63:0] lights, digits;
    wire [23:0] rgb;
    nova dut (.clk(clk), .tick(tick), .sw(sw), .btn(btn),
              .motion_ready(ready), .tilt_x(x), .tilt_y(y), .tilt_z(8'sd62),
              .lights(lights), .digits(digits), .rgb(rgb));

    task automatic frames(input integer count);
        repeat (count) begin
            tick = enable;
            #5 clk = 1;
            #5 clk = 0;
            tick = 0;
            repeat (24) begin
                #5 clk = 1;
                #5 clk = 0;
            end
            if ((^{lights,digits,rgb}) === 1'bx) $fatal(1, "X in display frame");
        end
    endtask

    task automatic press(input [4:0] mask);
        btn = mask;
        frames(3);
        btn = 0;
        frames(3);
    endtask

    task automatic tilt_chord(input [4:0] first, last, input [2:0] speed);
        btn = first;
        frames(12);
        if (dut.speed !== speed || dut.mode !== 0)
            $fatal(1, "first key %d changed speed or scene before chord", first);
        btn = 9;
        frames(2);
        if (dut.mode !== 4 || dut.speed !== speed)
            $fatal(1, "staggered chord from key %d did not preserve speed %d", first, speed);
        btn = last;
        frames(6);
        if (dut.speed !== speed) $fatal(1, "partial chord release adjusted speed");
        btn = 0;
        frames(4);
        if (dut.speed !== speed || digits !== 64'h3f6d400078063878)
            $fatal(1, "chord release adjusted speed or replaced TILT caption");
        press(16);
        if (dut.mode !== 0) $fatal(1, "wrap after staggered chord");
    endtask

    reg [63:0] snapshot;
    integer i, differences;
    initial begin
        $dumpfile("build/nova.vcd");
        $dumpvars(1, tb_nova);
        $dumpvars(1, dut);
        frames(10);
        if (!dut.automatic_mode || dut.mode != 0 || lights == 0) $fatal(1, "boot");
        // A switch already high at power-up must not cancel the show.
        frames(1590);
        if (dut.mode != 1 || !dut.automatic_mode) $fatal(1, "attract timer");
        frames(110);
        snapshot = lights;
        differences = 0;
        for (i = 0; i < 100; i++) begin
            frames(1);
            if (snapshot != lights) differences++;
            snapshot = lights;
        end
        if (differences < 8 || digits == 0 || rgb == 0) $fatal(1, "static orbit");
        btn = 16;
        frames(1);
        btn = 0;
        frames(4);
        if (dut.mode != 1 || !dut.automatic_mode) $fatal(1, "contact bounce");
        press(4);
        if (dut.automatic_mode || dut.orbits.pattern != 1) $fatal(1, "pattern select");
        press(2);
        if (dut.orbits.pattern != 0) $fatal(1, "previous pattern");
        press(2);
        if (dut.orbits.pattern != 2) $fatal(1, "pattern wrap");
        enable = 0;
        btn = 16;
        snapshot = lights;
        frames(120);
        if (dut.mode != 1 || lights != snapshot) $fatal(1, "clock enable");
        enable = 1;
        frames(25);
        if (dut.mode != 2) $fatal(1, "held button repeated");
        btn = 0;
        frames(5);
        press(4);
        if (dut.life.rule != 90) $fatal(1, "next rule");
        press(2);
        if (dut.life.rule != 30) $fatal(1, "previous rule");
        repeat (6) press(1);
        if (dut.speed != 5) $fatal(1, "upper speed bound");
        repeat (6) press(8);
        if (dut.speed != 1) $fatal(1, "lower speed bound");
        press(16);
        if (dut.mode != 3) $fatal(1, "rally select");
        frames(1700);
        if (dut.mode != 3) $fatal(1, "manual mode timed out");
        press(16);
        if (dut.mode != 0) $fatal(1, "mode wrap");
        ready = 1;
        press(9);
        if (dut.mode != 4 || dut.speed != 1) $fatal(1, "direct gravity shortcut");
        press(16);
        if (dut.mode != 0) $fatal(1, "wrap from tilt");
        tilt_chord(1, 8, 1);
        tilt_chord(8, 8, 1);
        btn = 1;
        frames(30);
        btn = 0;
        frames(1);
        btn = 1;
        frames(2);
        if (dut.speed !== 1) $fatal(1, "hold or release bounce advanced speed");
        btn = 0;
        frames(2);
        if (dut.speed !== 2 || digits !== 64'h6d7379795e00405b)
            $fatal(1, "debounced release did not show speed 2");
        frames(6);
        if (dut.speed !== 2) $fatal(1, "single release stepped repeatedly");
        press(1);
        tilt_chord(1, 1, 3);
        tilt_chord(8, 1, 3);
        repeat (2) press(1);
        tilt_chord(8, 8, 5);
        tilt_chord(1, 8, 5);
        press(8);
        if (dut.speed !== 4) $fatal(1, "down after chord did not step once");
        repeat (4) press(16);
        if (dut.mode != 4) $fatal(1, "gravity page");
        btn = 16;
        frames(120);
        if (!dut.automatic_mode || dut.mode != 0 || dut.speed != 3) $fatal(1, "long press");
        btn = 0;
        frames(1600);
        sw = 16'h1400;
        frames(4);
        if (dut.mode != 0 || dut.automatic_mode || lights[43:40] == 0)
            $fatal(1, "switch did not pluck LED10 during attract mode");
        btn = 16;
        frames(125);
        btn = 0;
        frames(10);
        x = -35;
        frames(12);
        if (dut.mode != 0 || !dut.automatic_mode) $fatal(1, "X must not trigger gravity");
        x = 0;
        y = -35;
        frames(2);
        if (dut.mode != 0) $fatal(1, "false tilt trigger");
        frames(9);
        if (dut.mode != 4 || dut.automatic_mode) $fatal(1, "sustained Y tilt should lock gravity");
        btn = 2;
        frames(5);
        btn = 6;
        frames(6);
        if (lights[35:28] !== 8'h87 || lights[63:36] || lights[27:0])
            $fatal(1, "staggered left/right chord should calibrate and center");
        $display("PASS: debounce, 5 scenes, no-sensor wrap, speed, staggered chords, pluck, autoplay and tilt gesture");
        $finish;
    end
endmodule
