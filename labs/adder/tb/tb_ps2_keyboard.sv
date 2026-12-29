`timescale 1ns/1ps

module tb_ps2_keyboard;
    localparam integer TIMEOUT = 128;
    localparam integer RESET_IDLE = 24; // 位内高电平 16 拍，另留同步、滤波余量。
    reg clk = 0, reset = 0, ps2_clk = 1, ps2_data = 1;
    wire [7:0] key;
    wire num_lock;
    always #5 clk = ~clk;

    ps2_keyboard #(.TIMEOUT_CYCLES(TIMEOUT), .RESET_IDLE_CYCLES(RESET_IDLE)) dut (
        .clk(clk), .reset(reset), .ps2_clk(ps2_clk), .ps2_data(ps2_data),
        .key(key), .num_lock(num_lock)
    );

    // 逐拍检查，包括两帧之间的空闲以及不应产生脉冲的前缀、断码。
    reg [7:0] pending = 0;
    integer pulses = 0;
    always @(negedge clk) begin
        if (key !== 0) begin
            if (key !== pending || pending == 0)
                $fatal(1, "%t unexpected key %h, expected %h", $time, key, pending);
            pending = 0;
            pulses = pulses + 1;
        end
    end

    task automatic send_bit(input bit value);
        begin
            ps2_data = value;
            repeat (10) @(negedge clk);
            ps2_clk = 0;
            repeat (16) @(negedge clk);
            ps2_clk = 1;
            repeat (6) @(negedge clk);
        end
    endtask

    task automatic frame(input [7:0] code, input [7:0] expected, input [2:0] fault = 0);
        integer i;
        begin
            send_bit(fault[0]);
            for (i = 0; i < 8; i = i + 1) send_bit(code[i]);
            send_bit((~^code) ^ fault[1]);
            pending = expected;
            send_bit(!fault[2]);
            ps2_data = 1;
            repeat (12) @(negedge clk);
            if (pending != 0) $fatal(1, "scan %h: missing key %h", code, expected);
        end
    endtask

    task automatic tap(input [7:0] code, input [7:0] expected, input bit ext = 0);
        begin
            if (ext) frame('he0, 0);
            frame(code, expected);
            if (ext) frame('he0, 0);
            frame('hf0, 0);
            frame(code, 0);
        end
    endtask

    task automatic reset_keyboard;
        begin
            reset = 1;
            @(negedge clk);
            if (num_lock !== 1 || key !== 0) $fatal(1, "keyboard reset failed");
            reset = 0;
        end
    endtask

    initial begin
        repeat (20) @(negedge clk);
        ps2_data = 0;
        ps2_clk = 0;
        repeat (2) @(negedge clk);
        ps2_clk = 1;
        ps2_data = 1;
        repeat (12) @(negedge clk);
        tap('h45, "0"); tap('h16, "1"); tap('h1e, "2"); tap('h26, "3");
        tap('h25, "4"); tap('h2e, "5"); tap('h36, "6"); tap('h3d, "7");
        tap('h3e, "8"); tap('h46, "9");
        tap('h4e, "-"); tap('h4a, "/"); tap('h55, 'h0d); tap('h49, ".");
        tap('h5a, 'h0d); tap('h66, 'h08); tap('h76, 'h1b); tap('h0d, 'h09);
        tap('h29, 'h20); tap('h05, 'h15);

        frame('h12, 0); frame('h55, "+"); frame('h55, 0);
        frame('h59, 0); frame('hf0, 0); frame('h12, 0);
        frame('hf0, 0); frame('h55, 0);
        frame('h3e, "*"); frame('h3e, 0);
        frame('hf0, 0); frame('h59, 0);
        frame('h3e, 0); // 先松 Shift，仍按住的乘号不能变成 8。
        frame('hf0, 0); frame('h3e, 0);
        tap('h3e, "8"); tap('h55, 'h0d);

        tap('h70, "0"); tap('h69, "1"); tap('h72, "2"); tap('h7a, "3");
        tap('h6b, "4"); tap('h73, "5"); tap('h74, "6"); tap('h6c, "7");
        tap('h75, "8"); tap('h7d, "9"); tap('h71, ".");
        tap('h7b, "-"); tap('h7c, "*"); tap('h4a, "/", 1); tap('h5a, 'h0d, 1);
        tap('h6b, 'h11, 1); tap('h74, 'h12, 1);
        tap('h75, 'h13, 1); tap('h72, 'h14, 1);
        tap('h1c, 0); tap('h71, 0, 1); tap('h12, 0, 1);

        // Num Lock 长按只切换一次；导航键与独立方向键有各自的按下/释放状态。
        frame('h77, 0); frame('h77, 0); frame('hf0, 0); frame('h77, 0);
        if (num_lock !== 0) $fatal(1, "Num Lock typematic toggled twice");
        frame('h75, 'h13); frame('h75, 0);
        tap('h75, 'h13, 1);
        frame('h75, 0); frame('hf0, 0); frame('h75, 0);
        tap('h72, 'h14); tap('h6b, 'h11); tap('h74, 'h12);
        tap('h3e, "8"); tap('h1e, "2");
        tap('h06, 0); // F2 也可切换，不依赖键盘是否向主机发送 Num Lock。
        if (num_lock !== 1) $fatal(1, "F2 did not restore digits");
        tap('h75, "8"); tap('h72, "2"); tap('h6b, "4"); tap('h74, "6");
        tap('h75, 'h13, 1); tap('h72, 'h14, 1);

        frame('h79, "+");
        repeat (TIMEOUT * 2) @(negedge clk);
        frame('h79, 0); frame('h16, "1"); frame('h16, "1"); frame('h79, 0);
        frame('hf0, 0); frame('h16, 0); frame('hf0, 0); frame('h79, 0);
        tap('h79, "+");

        frame('h16, 0, 1); tap('h1e, "2"); // 起始位
        frame('he0, 0); frame('h75, 0, 2); tap('h75, "8"); // 奇校验
        frame('h16, 0, 4); tap('h26, "3"); // 停止位
        frame('hf0, 0); send_bit(0); send_bit(1); send_bit(1);
        repeat (TIMEOUT + 20) @(negedge clk);
        tap('h25, "4");
        frame('he0, 0);
        repeat (TIMEOUT + 20) @(negedge clk);
        tap('h72, "2");
        // 同时留下两个 Shift、按键锁、导航模式及扩展断码前缀。
        frame('h12, 0); frame('h59, 0); frame('h55, "+");
        frame('h77, 0); frame('h75, 'h13);
        frame('he0, 0); frame('hf0, 0);
        if (num_lock !== 0) $fatal(1, "expected navigation mode before reset");
        reset_keyboard();
        repeat (RESET_IDLE + 8) @(negedge clk);
        tap('h75, "8");
        tap('h55, 'h0d);
        tap('h77, 0);
        if (num_lock !== 0) $fatal(1, "Num Lock remained held after reset");

        // 0x16 的起始位下降沿已接收，时钟仍低时复位；余下十位不能
        // 产生按键或吞掉下一帧。帧间空闲远短于通常的坏帧超时。
        ps2_data = 0;
        repeat (10) @(negedge clk);
        ps2_clk = 0;
        repeat (8) @(negedge clk);
        reset_keyboard();
        repeat (8) @(negedge clk);
        ps2_clk = 1;
        repeat (6) @(negedge clk);
        send_bit(0); send_bit(1); send_bit(1); send_bit(0);
        send_bit(1); send_bit(0); send_bit(0); send_bit(0);
        send_bit(0); send_bit(1);
        repeat (RESET_IDLE) @(negedge clk);
        tap('h1e, "2");
        $display("PASS tb_ps2_keyboard: %0d key pulses", pulses);
        $finish;
    end
endmodule
