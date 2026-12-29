`timescale 1ns/1ps

module tb_keypad;
    localparam integer N = 4;
    reg clk = 0, reset = 1;
    reg sw_clear = 0;
    reg mode_changed = 0;
    reg [4:0] buttons = 0;
    wire clear, clear_held;
    wire [4:0] press;

    keypad #(.DEBOUNCE_CYCLES(N)) dut (
        .clk(clk), .reset(reset), .sw_clear(sw_clear), .inhibit(mode_changed), .buttons(buttons),
        .clear(clear), .clear_held(clear_held), .press(press), .any_key()
    );

    always #5 clk = ~clk;

    // 在下降沿换输入、检查上一拍输出，避开时序逻辑更新的时刻。
    task automatic hold(input [4:0] keys, input integer cycles,
                        input [4:0] want_press = 0, input want_clear = 0);
        buttons = keys;
        repeat (cycles) begin
            @(negedge clk);
            if ({clear, press} !== {want_clear, want_press})
                $fatal(1, "%0t buttons=%b sw_clear=%b: clear/press=%b/%b, expected %b/%b",
                       $time, buttons, sw_clear, clear, press, want_clear, want_press);
        end
    endtask

    task automatic tap(input [4:0] key);
        // 两拍同步后，恰在第 N 个稳定样本发出一次脉冲。
        hold(key, 2 + N - 1);
        hold(key, 1, key);
        hold(0, N);
    endtask

    initial begin
        @(negedge clk);
        reset = 0;
        // 无需先清空；每次只留恰好 N 拍松开时间。
        tap(4'b0001);
        tap(4'b0010);
        tap(4'b0100);
        tap(4'b1000);

        // 按下抖动、长按、释放抖动及交叠按键均不重复触发。
        hold(4'b0010, N - 1);
        hold(0, 1);
        hold(4'b0010, N + 1);
        hold(4'b0010, 1, 4'b0010);
        hold(4'b0010, 3 * N);
        hold(0, N - 1);
        hold(4'b0010, 2 * N);
        hold(4'b0110, N);
        hold(4'b0100, 2 * N);
        hold(0, N);

        // 组合键即使先松开其中一键，也不能变成单键输入。
        hold(4'b1001, 2 * N);
        hold(4'b0001, 2 * N);
        hold(0, N);
        tap(4'b1000);

        // 清空同步生效时正好到达按下阈值，不能漏出脉冲。
        hold(4'b0001, N);
        sw_clear = 1;
        hold(4'b0001, 1);
        hold(4'b0001, 1, 0, 1);
        if (!clear_held) $fatal(1, "SW0 clear indicator off");
        hold(0, N, 0, 1);
        hold(4'b0100, 2 * N, 0, 1);
        sw_clear = 0;
        hold(4'b0100, 1, 0, 1);
        hold(4'b0100, 2 * N);
        hold(0, N);
        tap(4'b0100);

        // 换模式时，下键尚在消抖，不能在新模式下触发。
        hold(5'b10000, N);
        mode_changed = 1;
        hold(5'b10000, 1, 0, 1);
        if (clear_held) $fatal(1, "mode change must not light SW0 indicator");
        mode_changed = 0;
        hold(5'b10000, 3 * N);
        hold(0, N);
        tap(5'b10000);

        $display("PASS: tb_keypad");
        $finish;
    end
endmodule
