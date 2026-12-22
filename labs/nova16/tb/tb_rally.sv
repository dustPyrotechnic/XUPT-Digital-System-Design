`timescale 1ns/1ps

module tb_rally;
    localparam [1:0] LEFT = 2'b10, RIGHT = 2'b01, NONE = 2'b00;
    localparam [7:0] AUTO = 8'h77, PLAY = 8'h73, STRIKE = 8'hf6, MISS = 8'h71;
    reg clk = 0, tick = 1, enter = 0;
    reg [2:0] speed = 3;
    reg [1:0] hit = NONE;
    wire [63:0] lights, digits;
    wire [23:0] rgb;
    wire [7:0] status = digits[63:56];
    wire [23:0] score = digits[55:32], best = digits[23:0];
    rally dut (.*);
    always #5 clk = ~clk;

    task automatic frame(input [1:0] keys);
        hit = keys;
        @(posedge clk); #1;
        if ((^{lights, digits, rgb}) === 1'bx) $fatal(1, "Undefined display");
    endtask

    // Only the ball head is at full brightness, even in the catch zone.
    task automatic arrive(input integer led, output integer elapsed);
        elapsed = 0;
        while (lights[4*led +: 4] != 15 && elapsed < 240) begin
            frame(NONE);
            elapsed++;
        end
        if (elapsed == 240 || status == MISS) $fatal(1, "Ball never reached LED%0d", led);
    endtask

    integer frames, slow_frames, fast_frames, n;
    reg [151:0] frozen;
    reg [63:0] spill;
    initial begin
        enter = 1;
        frame(NONE);
        enter = 0;
        arrive(0, frames);
        arrive(15, frames);
        if (status != AUTO || score != 24'h3f3f3f || best != score)
            $fatal(1, "Preview must bounce automatically without scoring");

        frame(LEFT);
        if (status != PLAY || lights[63:60] != 15) $fatal(1, "Left serve");
        tick = 0;
        frozen = {lights, digits, rgb};
        repeat (20) frame(RIGHT);
        if ({lights, digits, rgb} !== frozen) $fatal(1, "Moved without tick");
        tick = 1;
        repeat (126) frame(NONE);
        frame(RIGHT); // LED3, one frame before the catch zone
        if (lights[15:12] != 15 || score != 24'h3f3f3f) $fatal(1, "Early key caught");
        frame(NONE);
        if (lights[11:8] != 15) $fatal(1, "Default speed / zone entry");
        frame(LEFT);
        if (status != PLAY || score != 24'h3f3f3f) $fatal(1, "Wrong side caught");
        frame(RIGHT);
        if (status != STRIKE || score != 24'h3f3f06 || best != score || rgb[7:4] != 15)
            $fatal(1, "First return / record / green flash");
        arrive(15, frames);
        if (frames >= 130) $fatal(1, "Return did not accelerate");
        frame(LEFT);
        if (score != 24'h3f3f5b || best != score) $fatal(1, "Left return");
        repeat (137) frame(NONE);
        if (status != MISS || rgb != 24'hf00f00 || score != 24'h3f3f5b)
            $fatal(1, "Miss must turn red and preserve the result");
        spill = lights;
        repeat (12) frame(NONE);
        if (lights == spill) $fatal(1, "Failure animation frozen");

        frame(RIGHT);
        if (status != PLAY || lights[3:0] != 15 || score != 24'h3f3f3f || best != 24'h3f3f5b)
            $fatal(1, "Right restart / record lost");
        arrive(15, frames);
        if (frames < 145 || frames > 155) $fatal(1, "First trip not about 1.5 s");
        repeat (9) frame(NONE);
        frame(LEFT); // Last frame before exiting LED15: a hit must win over a miss.
        if (status != STRIKE || score != 24'h3f3f06 || best != 24'h3f3f5b)
            $fatal(1, "Final-frame return / record regressed");
        for (n = 2; n <= 10; n++) begin
            arrive(n % 2 ? 13 : 2, frames);
            frame(n % 2 ? LEFT : RIGHT);
        end
        if (score != 24'h3f063f || best != score) $fatal(1, "Decimal carry to 010");
        repeat (120) frame(NONE);
        if (status != MISS) $fatal(1, "Game must remain restartable after animation");
        speed = 1;
        frame(LEFT);
        arrive(0, slow_frames);
        repeat (20) frame(NONE);
        if (status != MISS) $fatal(1, "Miss at lowest difficulty");
        speed = 5;
        frame(RIGHT);
        arrive(15, fast_frames);
        if (slow_frames <= 155 || fast_frames >= 145 || best != 24'h3f063f)
            $fatal(1, "Difficulty / restart");
        $display("PASS tb_rally: preview, inputs, timing, scoring, miss, restart, difficulty");
        $finish;
    end
endmodule
