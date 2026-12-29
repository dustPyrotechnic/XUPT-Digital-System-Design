`timescale 1ns/1ps

module tb_terminal;
    reg clk = 0, data = 1, serial_clk = 1, sw15 = 0, up = 0, center = 0;
    reg cpu_reset_n = 1;
    wire [15:0] led;
    wire [7:0] an, ca;
    wire [3:0] r, g, b;
    wire hs, vs;
    top #(.DEBOUNCE_CYCLES(8), .SCAN_CYCLES(16)) dut (
        .CLK(clk), .CPU_RESETN(cpu_reset_n), .SW0(1'b0), .SW15(sw15), .SW14(1'b0), .SW13(1'b0), .SW10(1'b0), .SW9(1'b0),
        .BTNL(1'b0), .BTNR(1'b0), .BTNU(up), .BTNC(center), .BTND(1'b0),
        .PS2_CLK(serial_clk), .PS2_DATA(data), .VGA_R(r), .VGA_G(g), .VGA_B(b),
        .VGA_HS(hs), .VGA_VS(vs), .LED(led), .SSEG_AN(an), .SSEG_CA(ca)
    );
    always #5 clk = ~clk;

    task automatic clocks(input integer n);
        repeat (n) @(negedge clk);
    endtask

    task automatic send(input [7:0] code);
        reg [10:0] packet;
        packet = {1'b1, ~^code, code, 1'b0};
        for (int i = 0; i < 11; i++) begin
            data = packet[i]; clocks(16);
            serial_clk = 0; clocks(24);
            serial_clk = 1; clocks(16);
        end
    endtask

    task automatic tap(input [7:0] code);
        send(code); send(8'hf0); send(code);
        for (int n = 0; dut.busy && n < 3500; n++) clocks(1);
        if (dut.busy !== 0) $fatal(1, "arithmetic timeout");
    endtask

    task automatic arrow(input [7:0] code);
        send(8'he0); send(code);
        send(8'he0); send(8'hf0); send(code);
    endtask

    task automatic check(input [27:0] expected, input [6:0] point, input [3:0] pending);
        if ({dut.digits, dut.point, dut.pending} !== {expected, point, pending})
            $fatal(1, "expected %h dp=%d op=%d; got %h dp=%d op=%d", expected, point, pending,
                   dut.digits, dut.point, dut.pending);
    endtask

    // Capture the physical pins, not the renderer's internal character buffer.
    task automatic capture;
        integer fd, visible, accent;
        reg [11:0] pixel;
        // “双”的中间两行有左右相邻但不相同的笔画，能发现镜像、错行和 2 倍 ASCII 回退。
        reg [15:0] title_row;
        @(posedge vs);
        clocks(4*33*800 + 1);
        if ($test$plusargs("history")) fd = $fopen("build/history.ppm", "wb");
        else fd = $fopen("build/calculator.ppm", "wb");
        if (!fd) $fatal(1, "cannot write frame");
        $fwrite(fd, "P6\n640 480\n255\n");
        visible = 0; accent = 0;
        for (int y = 0; y < 480; y++) begin
            for (int x = 0; x < 640; x++) begin
                pixel = {r,g,b};
                if ((^pixel === 1'bx) || !hs || !vs) $fatal(1, "invalid video at %d,%d", x,y);
                if (x >= 32 && x < 48 && (y == 18 || y == 19)) begin
                    title_row[47-x] = pixel == 12'h5ed;
                    if (x == 47 && title_row !== (y == 18 ? 16'hfdfc : 16'h0484))
                        $fatal(1, "incorrect Chinese title row %0d: %h", y, title_row);
                end
                if (y >= 96 && y < 160 && g > 10) visible++;
                if (y >= 320 && y < 432 && g > 10) accent++;
                $fwrite(fd, "%c%c%c", {r,r}, {g,g}, {b,b});
                clocks(4);
            end
            clocks(160*4);
        end
        $fclose(fd);
        if (visible < 500 || accent < 500) $fatal(1, "missing result or history pixels");
    endtask

    initial begin
        @(negedge dut.reset);
        clocks(5010); // 等待 PS/2 总线确认空闲，防止复位前的残帧被拼接。
        tap(8'h16); check(1, 0, 0); // 首键跳过动画且不丢失。
        tap(8'h1e); check(1, 0, 0); // 二进制不接受 2。
        tap(8'h45); check(28'h10, 0, 0);
        tap(8'h66); check(1, 0, 0);
        tap(8'h0d); check(0, 0, 0); // Tab 切换并清空。
        if (!dut.decimal_mode) $fatal(1, "Tab mode");
        tap(8'h16); tap(8'h1e); tap(8'h79); check(0, 0, 1);
        up = 1; clocks(14); up = 0; clocks(14);
        center = 1; clocks(14); center = 0; clocks(64);
        check(28'h13, 0, 0);
        tap(8'h76); check(0, 0, 0);
        if (dut.booting || !dut.decimal_mode || dut.screen.count !== 0)
            $fatal(1, "Esc must clear history without restarting or changing mode");
        repeat (8) tap(8'h46);
        check(28'h9999999, 0, 0);
        tap(8'h76);
        tap(8'h3d); tap(8'h4a); tap(8'h5a);
        if (!led[5]) $fatal(1, "no divide-by-zero indication");
        tap(8'h1e); tap(8'h5a); check(28'h35, 2, 0);
        tap(8'h7c); tap(8'h36); tap(8'h5a); check(28'h21, 0, 0);
        tap(8'h7b); tap(8'h1e); tap(8'h1e); tap(8'h5a);
        if (!dut.negative) $fatal(1, "signed subtraction");
        tap(8'h16); tap(8'h1e); tap(8'h26); tap(8'h25); tap(8'h7c);
        tap(8'h2e); tap(8'h36); tap(8'h5a); check(28'h69104, 0, 0);
        if (dut.screen.count !== 4 || dut.screen.history[103:0] !==
            {8'b0,28'h1234,4'd4,28'h56,8'b0,28'h69104})
            $fatal(1, "wrong captured expression");
        if (dut.screen.trace.sample !== {28'h6170,36'b0})
            $fatal(1, "incorrect non-zero partial product");
        arrow(8'h74); // 单步前进到末位。
        if (dut.screen.trace.sample !== {28'h69104,36'b0}) $fatal(1, "trace next");
        arrow(8'h6b);
        if (dut.screen.trace.sample !== {28'h6170,36'b0}) $fatal(1, "trace previous");
        arrow(8'h75);
        if (dut.screen.selection !== 1) $fatal(1, "history up");
        arrow(8'h72);
        if (dut.screen.selection !== 0) $fatal(1, "history down");
        check(28'h69104, 0, 0);
        if ($test$plusargs("capture") && !$test$plusargs("history")) capture();

        // 在 69104 + 8 的输入中查看上两条记录，退出后接着输入 2。
        tap(8'h79); tap(8'h75); check(8, 0, 1);
        tap(8'h77);
        tap(8'h75); tap(8'h75);
        if (dut.screen.selection !== 2) $fatal(1, "keypad up did not browse history");
        check(8, 0, 1);
        if ($test$plusargs("history")) begin
            capture();
            if (dut.screen.live[35:0] !== {1'b1,7'b0,28'h1})
                $fatal(1, "selected VGA result must be -1");
        end
        repeat (3) tap(8'h75);
        if (dut.screen.selection !== 4) $fatal(1, "history upper bound");
        tap(8'h72);
        if (dut.screen.selection !== 3) $fatal(1, "keypad down did not browse history");
        arrow(8'h72);
        if (dut.screen.selection !== 2) $fatal(1, "independent down in navigation mode");
        repeat (3) tap(8'h72);
        if (dut.screen.selection !== 0) $fatal(1, "history lower bound");
        check(8, 0, 1);
        tap(8'h77); tap(8'h72); check(28'h82, 0, 1);
        tap(8'h5a); check(28'h69186, 0, 0);
        tap(8'h77);
        cpu_reset_n = 0; clocks(12);
        check(0, 0, 0);
        if ({dut.screen.count, dut.screen.selection, dut.screen.trace.playing,
             dut.screen.trace.recording, dut.num_lock, dut.decimal_mode} !== {6'b0, 4'b0010})
            $fatal(1, "reset retained history, trace or keyboard mode");
        cpu_reset_n = 1;
        @(negedge dut.reset);
        clocks(5010);
        if (!dut.booting) $fatal(1, "keyboard event leaked across reset");
        tap(8'h16); check(1, 0, 0);
        tap(8'h0d);
        if (!dut.decimal_mode) $fatal(1, "Tab after restart");
        sw15 = 1; clocks(32); check(0, 0, 0);
        sw15 = 0; clocks(32);
        if (dut.decimal_mode) $fatal(1, "physical switch lost authority");
        $display("PASS: keyboard, board controls, both radices, arithmetic, keypad history navigation and resumed entry");
        $finish;
    end
    initial begin
        #40000000;
        $fatal(1, "terminal timeout");
    end
endmodule
