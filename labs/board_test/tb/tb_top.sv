`timescale 1ns/1ps

module tb_top;
    reg clk = 0;
    wire [15:0] led;
    wire [7:0] an, seg;
    top #(.STEP_CYCLES(4)) dut (.CLK(clk), .LED(led), .SSEG_AN(an), .SSEG_CA(seg));
    always #5 clk = ~clk;

    // 从 0 到 F，各字形点亮的段，bit 0 为 A 段。
    reg [7:0] glyph [0:15];
    integer cycle, pos, fd;
    initial begin
        {glyph[0], glyph[1], glyph[2], glyph[3]} = 32'h3f065b4f;
        {glyph[4], glyph[5], glyph[6], glyph[7]} = 32'h666d7d07;
        {glyph[8], glyph[9], glyph[10], glyph[11]} = 32'h7f6f777c;
        {glyph[12], glyph[13], glyph[14], glyph[15]} = 32'h395e7971;
        fd = $fopen("build/patterns.hex", "w");
        if (!fd) $fatal(1, "cannot write patterns");
        $dumpfile("build/tb_top.vcd");
        $dumpvars(0, tb_top);
        for (cycle = 0; cycle <= 64; cycle = cycle + 1) begin
            #1;
            pos = (cycle / 4) % 16;
            if (led !== (16'h1 << pos) || ~an !== (8'h1 << (pos % 8)) || ~seg !== glyph[pos])
                $fatal(1, "cycle=%0d expected=%0h LED=%h AN=%h CA=%h", cycle, pos, led, an, seg);
            if (cycle % 4 == 0 && cycle < 64) $fdisplay(fd, "%h%h%h", led, an, seg);
            @(negedge clk);
        end
        $fclose(fd);
        $display("PASS: 16 LEDs, 8 digits, 0-F, hold time and wraparound");
        $finish;
    end
endmodule
