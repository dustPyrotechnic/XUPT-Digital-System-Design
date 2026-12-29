`timescale 1ns/1ps

module tb_top;
    localparam integer SLOT = 16;
    localparam integer HOLD = 12;
    localparam integer WINDOW = 256;
    localparam [4:0] LEFT = 1, RIGHT = 2, UP = 4, CENTER = 8, DOWN = 16;
    reg clk = 0, sw0 = 0, sw15 = 0, sw14 = 0, sw13 = 0, sw10 = 0, sw9 = 0;
    reg cpu_reset_n = 1;
    reg [4:0] keys = 0;
    wire [7:0] an, ca;
    wire [15:0] led;

    top #(.DEBOUNCE_CYCLES(20'd8), .SCAN_CYCLES(SLOT), .WINDOW_CYCLES(WINDOW)) dut (
        .CLK(clk), .CPU_RESETN(cpu_reset_n), .SW0(sw0), .SW15(sw15), .SW14(sw14), .SW13(sw13),
        .SW10(sw10), .SW9(sw9),
        .PS2_CLK(1'b1), .PS2_DATA(1'b1),
        .VGA_R(), .VGA_G(), .VGA_B(), .VGA_HS(), .VGA_VS(),
        .BTNL(keys[0]), .BTNR(keys[1]), .BTNU(keys[2]), .BTNC(keys[3]), .BTND(keys[4]),
        .LED(led), .SSEG_AN(an), .SSEG_CA(ca)
    );
    always #5 clk = ~clk;

    task automatic tap(input [4:0] key);
        keys = key;
        repeat (HOLD) @(negedge clk);
        keys = 0;
        repeat (HOLD) @(negedge clk);
        if (key == CENTER) begin
            for (int n = 0; dut.busy && n < 3500; n++) @(negedge clk);
            if (dut.busy !== 0) $fatal(1, "calculation timeout");
        end
    endtask

    task automatic check_stored(input [3:0] op, input bit divide_by_zero = 0);
        if ({led[0], led[5], led[6], led[7], led[11], led[12]} !== {sw0, divide_by_zero, op})
            $fatal(1, "SW0=%b divide_by_zero=%b stored=%b, LED=%h", sw0, divide_by_zero, op, led);
    endtask

    // 每 8 个扫描时隙观察一次选中位，250 个时隙的半周期应占 31 或 32 帧。
    task automatic check_frame(input [31:0] symbols, input [7:0] selected, input bit overflow,
                               input [7:0] point = 0);
        localparam [79:0] GLYPHS = 80'h6f7f077d6d664f5b063f;
        time start_slot;
        reg [7:0] segments;
        reg [3:0] symbol;
        reg previous_blank, blank;
        integer edges, last_change, frames;
        edges = 0;
        frames = (selected != 0) ? 65 : 33;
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
                segments[7] = ~point[i];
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
                if (led[8] !== overflow || an !== ~(8'h01 << i) || ca !== segments)
                    $fatal(1, "expected %h digit %0d CA=%h; LED8=%b AN=%h CA=%h", symbols, i, segments, led[8], an, ca);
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

    task automatic check_marker(input [3:0] expected);
        repeat (HOLD) @(negedge clk);
        if ({led[9], led[10], led[13], led[14]} !== expected)
            $fatal(1, "expected marker %b, LED=%h", expected, led);
    endtask

    initial begin
        #4000000;
        $fatal(1, "display scan timeout");
    end

    initial begin
        $dumpfile("build/tb_top.vcd");
        $dumpvars(0, tb_top);
        @(negedge dut.reset);
        @(negedge clk);
        repeat (64*8*SLOT) @(negedge clk);
        // 二进制同样从个位编辑，右移从个位绕到最高位，上下均只翻转当前位。
        check_frame(32'hfffffff0, 1, 0);
        tap(RIGHT);
        check_frame(32'hf0000000, 7'b1000000, 0);
        tap(LEFT); tap(DOWN); tap(LEFT); tap(LEFT); tap(UP);
        check_frame(32'hfffff101, 4, 0);
        check_stored(0);

        // 101 + 11 = 1000；以上一次结果续算 1000 - 1011 = -11。
        sw14 = 1; check_marker(1);
        tap(CENTER); check_marker(0); check_stored(1);
        tap(UP); tap(LEFT); tap(DOWN);
        check_frame(32'hffffff11, 2, 0);
        check_stored(1);
        tap(CENTER); check_stored(0);
        check_frame(32'hffff1000, 0, 0);
        sw13 = 1; check_marker(2);
        tap(CENTER); check_stored(2);
        tap(DOWN); tap(LEFT); tap(DOWN); tap(LEFT); tap(LEFT); tap(UP);
        tap(CENTER); check_stored(0);
        check_frame(32'hfffffa11, 0, 0);

        // 127 + 1：中途切换到新操作数，当前扫描帧的最高数字仍应是 1。
        repeat (7) begin tap(DOWN); tap(LEFT); end
        check_frame(32'hf1111111, 1, 0);
        sw14 = 0; check_marker(1);
        tap(CENTER); tap(UP);
        while (an !== 8'hbf) @(negedge clk);
        if (ca !== 8'hf9) $fatal(1, "mixed old and new input in one scan frame");
        tap(CENTER);
        check_frame(32'hfffffff0, 0, 1);

        sw14 = 1; check_marker(1);
        tap(CENTER); check_stored(1);
        sw0 = 1;
        tap(UP); check_stored(0);
        keys = UP;
        check_frame(32'hfffffff0, 0, 0);
        sw0 = 0;
        check_frame(32'hfffffff0, 1, 0);
        check_stored(0);
        keys = 0;
        repeat (HOLD) @(negedge clk);

        // 已经确认的 0 + 和尚未消费的符号，都不能跨模式保留。
        sw14 = 0; check_marker(1);
        tap(CENTER); check_stored(1);
        sw14 = 1; check_marker(1);
        sw15 = 1;
        check_marker(0); check_stored(0);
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

        // 7 ÷ 0：保留被除数与除号，修正除数后再按等号得 3.5。
        repeat (7) tap(UP);
        sw9 = 1; check_marker(8);
        tap(CENTER); check_marker(0); check_stored(8);
        tap(CENTER); check_stored(8, 1);
        check_frame(32'hfffffff0, 1, 0);
        check_stored(8, 1);
        tap(UP); check_stored(8);
        tap(UP); tap(CENTER); check_stored(0);
        check_frame(32'hffffff35, 0, 0, 8'h02);

        // 0 - 1 = -1；除以 2 得 -0.5，负号应紧贴小数点所在的零。
        tap(LEFT);
        sw13 = 1; check_marker(2);
        tap(CENTER); tap(UP); tap(CENTER);
        sw9 = 0; check_marker(8);
        tap(CENTER); tap(UP); tap(UP); tap(CENTER);
        check_frame(32'hfffffa05, 0, 0, 8'h02);
        sw10 = 1; check_marker(4);
        tap(CENTER); check_marker(0); check_stored(4);
        repeat (6) tap(UP);
        tap(CENTER); check_stored(0);
        check_frame(32'hffffffa3, 0, 0);

        // 1 ÷ 16 = 0.0625。扫描中途开始新输入，这一帧仍要显示带点的零。
        tap(UP);
        sw9 = 1; check_marker(8);
        tap(CENTER); tap(LEFT); tap(UP); tap(RIGHT); repeat (6) tap(UP);
        tap(CENTER);
        check_frame(32'hfff00625, 0, 0, 8'h10);
        tap(UP);
        while (an !== 8'hef) @(negedge clk);
        if (ca !== 8'h40) $fatal(1, "decimal point changed mid-frame");
        check_frame(32'hfffffff1, 1, 0);

        // 恢复溢出状态，验证切换模式会清空旧状态。
        sw0 = 1; check_marker(0);
        sw0 = 0; check_marker(0);
        repeat (7) begin tap(DOWN); tap(LEFT); end
        sw10 = 0; check_marker(4);
        tap(CENTER); tap(UP); tap(UP); tap(CENTER);
        check_frame(32'hf9999998, 0, 1);

        // 按住右键切回二进制：旧标记、进位和按键均不带入。
        sw13 = 0; check_marker(2);
        tap(CENTER); check_stored(2);
        sw14 = 1; check_marker(1);
        keys = RIGHT;
        sw15 = 0;
        check_marker(0); check_stored(0);
        check_frame(32'hfffffff0, 1, 0);
        keys = 0;
        repeat (HOLD) @(negedge clk);
        tap(UP); tap(CENTER);
        check_frame(32'hfffffff1, 0, 0);
        // 二进制 111 ÷ 10 = 11.1。
        tap(UP); tap(LEFT); tap(UP); tap(LEFT); tap(UP);
        sw9 = 0; check_marker(8);
        tap(CENTER); check_stored(8);
        tap(LEFT); tap(UP); tap(CENTER); check_stored(0);
        check_frame(32'hfffff111, 0, 0, 8'h02);
        // 保持拨片不动，运算符不能在重启后被当作新事件。
        sw14 = ~sw14; check_marker(1);
        cpu_reset_n = 0;
        repeat (6) @(negedge clk);
        if ({led, an, ca, dut.busy, dut.pending, dut.digits, dut.cursor} !==
            {16'd0, 16'hffff, 1'b0, 4'd0, 28'd0, 7'd1})
            $fatal(1, "reset did not blank panel and clear calculator");
        if ({dut.VGA_R, dut.VGA_G, dut.VGA_B, dut.VGA_HS, dut.VGA_VS} !== {12'b0,2'b11})
            $fatal(1, "VGA not blank during reset");
        cpu_reset_n = 1;
        repeat (9) @(negedge clk);
        if (led !== 0) $fatal(1, "early release");
        repeat (2) @(negedge clk);
        if (led !== 16'h0180) $fatal(1, "startup did not restart from center LEDs");
        repeat (64*8*SLOT) @(negedge clk);
        check_marker(0); check_stored(0);
        tap(UP);
        if (dut.digits !== 1) $fatal(1, "first press after reset lost");
        sw0 = 1;
        repeat (HOLD) @(negedge clk);
        if (dut.digits !== 0 || dut.booting || led !== 1 || dut.x == 0)
            $fatal(1, "SW0 should clear arithmetic without restarting display");
        $display("PASS: binary and decimal arithmetic, divide-by-zero recovery, blink, signed fractions, clear, overflow, LEDs and mode reset");
        $finish;
    end
endmodule
