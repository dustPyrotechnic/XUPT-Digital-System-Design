`timescale 1ns/1ps

module tb_startup;
    localparam integer SLOT = 16;
    reg clk = 0;
    always #5 clk = ~clk;

    // 五个按键分别在扩散、扫屏以及退出边界按下。
    wire [4:0] done;
    genvar k;
    generate
        for (k = 0; k < 5; k = k + 1) begin : skip
            reg [4:0] keys = 0;
            wire [7:0] an, ca;
            wire [15:0] led;
            reg checked = 0;
            assign done[k] = checked;
            top #(.DEBOUNCE_CYCLES(20'd8), .SCAN_CYCLES(SLOT)) dut (
                .CLK(clk), .CPU_RESETN(1'b1), .SW0(1'b0), .SW15(1'b0), .SW14(1'b0), .SW13(1'b0),
                .SW10(1'b0), .SW9(1'b0),
                .PS2_CLK(1'b1), .PS2_DATA(1'b1),
                .VGA_R(), .VGA_G(), .VGA_B(), .VGA_HS(), .VGA_VS(),
                .BTNL(keys[0]), .BTNR(keys[1]), .BTNU(keys[2]), .BTNC(keys[3]), .BTND(keys[4]),
                .LED(led), .SSEG_AN(an), .SSEG_CA(ca)
            );
            initial begin
                @(negedge dut.reset);
                repeat (k == 4 ? 64*8*SLOT - 6 : k*16*8*SLOT + 1) @(negedge clk);
                keys = 5'b1 << k;
                repeat (16*SLOT) @(negedge clk);
                if (led !== 0 || dut.cursor !== 1 || dut.digits !== 0)
                    $fatal(1, "skip key %0d leaked into calculator", k);
                while (an !== 8'hfe) @(negedge clk);
                if (ca !== 8'hc0) $fatal(1, "skip key %0d: expected visible 0, got %h", k, ca);
                keys = 0;
                repeat (12) @(negedge clk);
                keys = 5'b00100;
                repeat (12) @(negedge clk);
                if (dut.digits !== 1) $fatal(1, "fresh press after skip key %0d lost", k);
                checked = 1;
            end
        end
    endgenerate

    wire [7:0] an, ca;
    wire [15:0] led;
    top #(.DEBOUNCE_CYCLES(20'd8), .SCAN_CYCLES(SLOT)) normal (
        .CLK(clk), .CPU_RESETN(1'b1), .SW0(1'b0), .SW15(1'b0), .SW14(1'b0), .SW13(1'b0),
        .SW10(1'b0), .SW9(1'b0),
        .PS2_CLK(1'b1), .PS2_DATA(1'b1),
        .VGA_R(), .VGA_G(), .VGA_B(), .VGA_HS(), .VGA_VS(),
        .BTNL(1'b0), .BTNR(1'b0), .BTNU(1'b0), .BTNC(1'b0), .BTND(1'b0),
        .LED(led), .SSEG_AN(an), .SSEG_CA(ca)
    );

    initial begin
        #200000;
        $fatal(1, "startup timeout");
    end

    initial begin
        @(negedge normal.reset);
        @(negedge clk);
        for (int frame = 0; frame <= 64; frame++) begin
            reg [15:0] expected_led;
            reg [7:0] expected_ca;
            expected_led = 0;
            if (frame < 32)
                expected_led = (16'hffff << (7-frame/4)) & (16'hffff >> (7-frame/4));
            if (frame != 0 && led !== expected_led)
                $fatal(1, "frame %0d: LED=%h expected %h", frame, led, expected_led);
            for (int d = 0; d < 8; d++) begin
                repeat (SLOT/2) @(negedge clk);
                expected_ca = 8'hff;
                if (frame >= 32 && frame < 64 && d >= 7-(frame-32)/4)
                    expected_ca = 8'h80;
                if (frame == 64 && d == 0) expected_ca = 8'hc0;
                if (an !== ~(8'h01 << d) || ca !== expected_ca)
                    $fatal(1, "frame %0d digit %0d AN=%h CA=%h expected %h", frame, d, an, ca, expected_ca);
                repeat (SLOT/2) @(negedge clk);
            end
        end
        wait (&done);
        $display("PASS: 64 frames, center-out LEDs, 8 sweep directly to visible zero, five skip buttons");
        $finish;
    end
endmodule
