`timescale 1ns/1ps

module tb_top;
    localparam integer SLOT = 16;
    localparam integer HOLD = 12;
    localparam integer WINDOW = 256;
    localparam [4:0] LEFT = 1, RIGHT = 2, UP = 4, CENTER = 8, DOWN = 16;
    reg clk = 0, sw0 = 0, sw15 = 0, sw14 = 0, sw13 = 0;
    reg [4:0] keys = 0;
    wire [7:0] an, ca;
    wire led0, led8, led11, led12, led13, led14;

    top #(.DEBOUNCE_CYCLES(20'd8), .SCAN_CYCLES(SLOT), .WINDOW_CYCLES(WINDOW)) dut (
        .CLK(clk), .SW0(sw0), .SW15(sw15), .SW14(sw14), .SW13(sw13),
        .BTNL(keys[0]), .BTNR(keys[1]), .BTNU(keys[2]), .BTNC(keys[3]), .BTND(keys[4]),
        .LED0(led0), .LED8(led8), .LED11(led11), .LED12(led12),
        .LED13(led13), .LED14(led14), .SSEG_AN(an), .SSEG_CA(ca)
    );
    always #5 clk = ~clk;

    task automatic tap(input [4:0] key);
        keys = key;
        repeat (HOLD) @(negedge clk);
        keys = 0;
        repeat (HOLD) @(negedge clk);
    endtask

    task automatic check_stored(input [1:0] op);
        if ({led0, led11, led12} !== {sw0, op})
            $fatal(1, "SW0=%b stored=%b, LED0/11/12=%b%b%b", sw0, op, led0, led11, led12);
    endtask

    // 每 8 个扫描时隙观察一次选中位，250 个时隙的半周期应占 31 或 32 帧。
    task automatic check_frame(input [31:0] symbols, input [7:0] selected, input bit overflow);
        localparam [79:0] GLYPHS = 80'h6f7f077d6d664f5b063f;
        time start_slot;
        reg [7:0] segments;
        reg [3:0] symbol;
        reg previous_blank, blank;
        integer edges, last_change, frames;
        edges = 0;
        frames = (selected != 0) ? 65 : (sw15 ? 33 : 1);
        repeat (8*SLOT) @(negedge clk);
        while (an !== 8'hff) @(negedge clk);
        while (an !== 8'hfe) @(negedge clk);
        for (int f = 0; f < frames; f++) begin
            for (int i = 0; i < 8; i++) begin
                start_slot = $time;
                symbol = symbols[4*i +: 4];
                case (symbol)
                    4'ha: segments = 8'hbf;
                    4'hf: segments = 8'hff;
                    default: segments = ~GLYPHS[8*symbol +: 8];
                endcase
                if (selected[i]) begin
                    // 选中位只能在完整数字和全灭之间切换，不能残留底段。
                    blank = (ca === 8'hff);
                    if (f && blank != previous_blank) begin
                        if (edges && f-last_change != 31 && f-last_change != 32)
                            $fatal(1, "blink half-period: %0d frames", f-last_change);
                        last_change = f;
                        edges++;
                    end
                    previous_blank = blank;
                    if (blank) segments = 8'hff;
                end
                if (led8 !== overflow || an !== ~(8'h01 << i) || ca !== segments)
                    $fatal(1, "expected %h digit %0d CA=%h; LED8=%b AN=%h CA=%h", symbols, i, segments, led8, an, ca);
                while (an !== 8'hff) begin
                    if (ca !== segments || an !== ~(8'h01 << i))
                        $fatal(1, "digit %0d changed while active", i);
                    @(negedge clk);
                end
                while (an === 8'hff) @(negedge clk);
                if ($time - start_slot != 10*SLOT) $fatal(1, "scan period at digit %0d", i);
            end
        end
        if (selected && edges < 2) $fatal(1, "cursor did not blink: %b", selected);
    endtask

    task automatic check_panel(input [7:0] number, input bit overflow);
        reg [31:0] digits;
        for (int i = 0; i < 8; i++) digits[4*i +: 4] = number[i];
        check_frame(digits, 0, overflow);
    endtask

    task automatic check_marker(input [1:0] expected);
        repeat (HOLD) @(negedge clk);
        if ({led13, led14} !== expected)
            $fatal(1, "expected marker %b, LED13/14=%b%b", expected, led13, led14);
    endtask

    initial begin
        #2000000;
        $fatal(1, "display scan timeout");
    end

    initial begin
        $dumpfile("build/tb_top.vcd");
        $dumpvars(0, tb_top);
        check_panel(0, 0);
        tap(RIGHT); tap(LEFT); tap(RIGHT);
        check_panel(5, 0);
        check_stored(0);
        tap(UP); check_stored(1);
        tap(RIGHT); tap(RIGHT); check_stored(1);
        tap(CENTER); check_stored(0);
        check_panel(8, 0);
        tap(UP); check_stored(1);
        tap(RIGHT); tap(CENTER); check_stored(0);
        check_panel(9, 0);

        repeat (8) tap(RIGHT);
        check_panel(255, 0);
        // 当前帧已经开始，切换到下个操作数不应撕裂高位显示。
        tap(UP); tap(RIGHT);
        while (an !== 8'h7f) @(negedge clk);
        if (ca !== 8'hf9) $fatal(1, "mixed old and new input in one scan frame");
        check_panel(1, 0);
        tap(CENTER);
        check_panel(0, 1);

        tap(UP); check_stored(1);
        sw0 = 1;
        tap(RIGHT); check_stored(0);
        keys = RIGHT;
        check_panel(0, 0);
        sw0 = 0;
        check_panel(0, 0);
        check_stored(0);
        keys = 0;
        repeat (HOLD) @(negedge clk);
        tap(LEFT); tap(UP); check_stored(1);
        tap(CENTER); check_stored(0);
        tap(RIGHT); tap(UP); tap(LEFT); tap(UP); tap(RIGHT); tap(CENTER);
        check_panel(2, 0);
        // 二进制时切换符号拨片无效，切换到十进制也不能重放。
        sw13 = 1; sw14 = 1;
        check_marker(0);
        sw15 = 1;
        check_marker(0);
        check_frame(32'hfffffff0, 1, 0);
        // 百位选中时保留十位、个位的占位零；输入 123 后只有十位整位闪烁。
        tap(LEFT); tap(LEFT);
        check_frame(32'hfffff000, 4, 0);
        tap(UP); tap(RIGHT); repeat (2) tap(UP);
        tap(RIGHT); repeat (3) tap(UP); tap(LEFT);
        check_frame(32'hfffff123, 2, 0);
        tap(CENTER);
        check_frame(32'hfffff123, 0, 0);
        tap(DOWN);
        check_frame(32'hfffffff9, 1, 0);
        tap(UP); tap(LEFT); tap(UP);
        check_frame(32'hffffff10, 2, 0);
        tap(RIGHT); tap(UP); tap(UP);
        check_frame(32'hffffff12, 1, 0);

        // 先拨加再拨减：12 - 15 = -3。按中键后标记应立即消失。
        sw14 = 0; check_marker(1);
        sw13 = 0; check_marker(2); check_stored(0);
        tap(CENTER); check_marker(0); check_stored(2);
        tap(LEFT); tap(UP); tap(RIGHT); repeat (5) tap(UP);
        check_stored(2);
        tap(CENTER); check_stored(0);
        check_frame(32'hffffffa3, 0, 0);

        // 反过来拨：-3 + 5 = 2。等号前故意等减号标记过期。
        sw13 = 1; check_marker(2);
        sw14 = 1; check_marker(1);
        tap(CENTER); check_marker(0); check_stored(1);
        repeat (5) tap(UP);
        sw13 = 0; check_marker(2); check_stored(1);
        repeat (WINDOW) @(negedge clk);
        check_marker(0); check_stored(1);
        tap(CENTER); check_stored(0);
        check_frame(32'hfffffff2, 0, 0);

        // SW0 清除算式和标记。七位全 9 再加 1 验证进位与符号位。
        sw14 = 0; check_marker(1);
        tap(CENTER); check_stored(1);
        sw13 = 1; check_marker(2);
        sw0 = 1; check_marker(0); check_stored(0);
        sw13 = 0;
        check_frame(32'hfffffff0, 0, 0);
        sw0 = 0; check_marker(0); check_stored(0);
        // 暂存零也应亮灯；选中的 1 在完全熄灭后仍须恢复为原字形。
        sw14 = 1; check_marker(1);
        tap(CENTER); check_stored(1);
        tap(UP);
        check_frame(32'hfffffff1, 1, 0);
        check_stored(1);
        tap(CENTER); check_stored(0);
        check_frame(32'hfffffff1, 0, 0);

        // 0 - 1010 = -1010；继续减一百万，负号才占到第八位。
        tap(LEFT);
        sw13 = 1; check_marker(2); tap(CENTER);
        tap(LEFT); tap(UP); tap(LEFT); tap(LEFT); tap(UP); tap(CENTER);
        check_frame(32'hfffa1010, 0, 0);
        sw13 = 0; check_marker(2); tap(CENTER);
        tap(RIGHT); tap(UP); tap(CENTER);
        check_frame(32'ha1001010, 0, 0);

        repeat (7) begin tap(DOWN); tap(LEFT); end
        check_frame(32'hf9999999, 1, 0);
        // 拨动和中键在同一拍开始消抖，确认的加号必须被本次中键消费。
        sw14 = 0; tap(CENTER); check_marker(0); check_stored(1);
        tap(UP); tap(CENTER);
        check_frame(32'hfffffff0, 0, 1);

        // 按住右键切回二进制：旧标记、进位和按键均不带入。
        sw13 = 1; check_marker(2);
        tap(CENTER); check_stored(2);
        sw14 = 1; check_marker(1);
        keys = RIGHT;
        sw15 = 0;
        check_marker(0); check_stored(0);
        check_panel(0, 0);
        keys = 0;
        repeat (HOLD) @(negedge clk);
        tap(RIGHT); tap(CENTER);
        check_panel(1, 0);
        $display("PASS: binary/decimal, clear and stored +/- LEDs, whole-digit blink (1 3/123), trim, DP off, adjacent sign (-3, -1010, -1001010), -3+5=2, timeout, overflow and mode reset");
        $finish;
    end
endmodule
