`timescale 1ns/1ps
module tb_top;
    reg CLK = 0, ACL_MISO = 0;
    wire ACL_CSN, ACL_SCLK, ACL_MOSI, UART_RXD_OUT;
    reg [15:0] SW = 0;
    reg [4:0] BTN = 0;
    wire [15:0] LED;
    wire [7:0] SSEG_AN, SSEG_CA;
    wire RGB1_Red, RGB1_Green, RGB1_Blue, RGB2_Red, RGB2_Green, RGB2_Blue;
    top #(.FRAME_CYCLES(20'd1000)) board (.*);
    always #5 CLK = !CLK;
    initial begin
        repeat (512) @(negedge CLK);
        if (SSEG_AN !== 8'hfe) $fatal(1, "first digit enable");
        repeat (510) @(negedge CLK);
        if (!LED[0] || !LED[15] || !RGB1_Blue || !RGB2_Red) $fatal(1, "boot pin mapping");
        BTN[4] = 1;
        repeat (1100) @(negedge CLK);
        if (board.core.mode != 0) $fatal(1, "single sample");
        repeat (1000) @(negedge CLK);
        if (board.core.mode != 1) $fatal(1, "sync chain and divider");
        BTN[4] = 0;
        repeat (5070) @(negedge CLK);
        if (SSEG_AN !== 8'hff || SSEG_CA !== 8'hff || LED !== 0) $fatal(1, "no inter-digit blank");
        repeat (512) @(negedge CLK);
        if (SSEG_AN !== 8'hfd || SSEG_CA !== ~8'h06) $fatal(1, "second digit caption");
        $display("PASS: 100 MHz top, synchronizer, tick divider, physical pins and inter-digit blank");
        $finish;
    end
endmodule
