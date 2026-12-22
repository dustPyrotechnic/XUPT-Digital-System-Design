`timescale 1ns/1ps
module tb_cells;
    reg clk = 0, enter = 1, tick = 1;
    reg [15:0] pluck = 0;
    reg [1:0] hit = 0;
    wire [63:0] lights, digits;
    wire [23:0] rgb;
    cells dut (.clk(clk), .tick(tick), .enter(enter), .pluck(pluck), .hit(hit),
               .speed(3'd3), .lights(lights), .digits(digits), .rgb(rgb));
    task automatic frame;
        #5 clk = 1;
        #5 clk = 0;
        if ((^{lights, digits, rgb}) === 1'bx) $fatal(1, "X output");
    endtask
    integer i, j;
    reg [15:0] previous, expected;
    reg [7:0] rule;
    initial begin
        frame();
        enter = 0;
        for (j = 0; j < 4; j++) begin
            case (j)
                0: rule = 30;
                1: rule = 90;
                2: rule = 110;
                3: rule = 184;
            endcase
            if (dut.rule !== rule) $fatal(1, "rule select %0d", j);
            pluck = 16'h8001 ^ dut.field;
            frame();
            pluck = 0;
            if (dut.field !== 16'h8001) $fatal(1, "both endpoints");
            previous = dut.field;
            for (i = 0; i < 16; i++)
                expected[i] = rule[{previous[(i+1)%16],previous[i],previous[(i+15)%16]}];
            repeat (12) frame();
            if (dut.field !== expected) $fatal(1, "rule %d expected %h got %h", rule, expected, dut.field);
            hit = 1;
            frame();
            hit = 0;
        end
        if (dut.rule !== 30) $fatal(1, "rule wrap");
        pluck = dut.field;
        frame();
        pluck = 0;
        repeat (12) frame();
        if (!dut.field) $fatal(1, "dead population did not recover");
        $display("PASS: rules 30, 90, 110 and 184, wraparound, multi-cell input and reseeding");
        $finish;
    end
endmodule
