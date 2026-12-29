`timescale 1ns/1ps

module tb_switch_control;
    localparam D = 4, LATENCY = D + 2, N = 10;
    localparam [3:0] NONE = 0, PLUS = 1, MINUS = 2, MULTIPLY = 4, DIVIDE = 8;
    reg clk = 0, sw_mode = 0, sw_plus = 1, sw_minus = 1;
    reg sw_multiply = 1, sw_divide = 1;
    reg reset = 1, reset_switch = 0, center = 0;
    wire decimal_mode, mode_changed;
    wire [3:0] marker;
    wire clear = reset_switch | mode_changed;
    reg [3:0] sampled;

    switch_control #(.DEBOUNCE_CYCLES(D), .WINDOW_CYCLES(N)) dut (.*);
    always #5 clk = ~clk;
    always @(posedge clk)
        if (center && !clear) sampled <= marker;

    task automatic check(input integer cycles, input bit mode, input bit changed,
                         input [3:0] op);
        repeat (cycles) begin
            @(negedge clk);
            if ({decimal_mode, mode_changed, marker} !== {mode, changed, op})
                $fatal(1, "%0t: mode/change/op = %b/%b/%b, expected %b/%b/%b",
                       $time, decimal_mode, mode_changed, marker, mode, changed, op);
        end
    endtask

    task automatic consume(input [3:0] expected);
        center = 1;
        check(1, sw_mode, 0, NONE);
        center = 0;
        if (sampled !== expected)
            $fatal(1, "%0t: center sampled %b, expected %b", $time, sampled, expected);
    endtask

    initial begin
        check(2, 0, 0, NONE);
        reset = 0;
        // 二进制上电时四个符号拨片均已拨上，不应误选运算符。
        check(LATENCY+1, 0, 0, NONE);
        sw_mode = 1;
        check(LATENCY-1, 0, 0, NONE);
        check(1, 1, 1, NONE);
        check(LATENCY, 1, 0, NONE);
        sw_plus = 0;
        sw_mode = 0;
        check(D-1, 1, 0, NONE);
        sw_plus = 1;
        sw_mode = 1;
        check(LATENCY, 1, 0, NONE);

        // 乘除拨片不足 D 拍的变化无效；稳定后，中键同拍消费旧值，保留新值。
        sw_multiply = 0;
        sw_divide = 0;
        check(D-1, 1, 0, NONE);
        sw_multiply = 1;
        sw_divide = 1;
        check(LATENCY, 1, 0, NONE);
        sw_multiply = 0;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, MULTIPLY);
        sw_divide = 0;
        check(LATENCY-1, 1, 0, MULTIPLY);
        center = 1;
        check(1, 1, 0, DIVIDE);
        center = 0;
        if (sampled !== MULTIPLY)
            $fatal(1, "%0t: center sampled %b instead of multiply", $time, sampled);
        consume(DIVIDE);
        consume(NONE);

        // 下一次中键不能重复消费。
        sw_plus = 0;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, PLUS);
        consume(PLUS);
        consume(NONE);

        // 后来的减号覆盖加号，重新计满 N 拍；到期后采样为空。
        sw_plus = 1;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, PLUS);
        sw_minus = 0;
        check(LATENCY-1, 1, 0, PLUS);
        check(N, 1, 0, MINUS);
        check(1, 1, 0, NONE);
        consume(NONE);

        // 反向覆盖，第 N 拍仍能消费。
        sw_minus = 1;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, MINUS);
        sw_plus = 0;
        check(LATENCY-1, 1, 0, MINUS);
        check(N, 1, 0, PLUS);
        consume(PLUS);
        sw_plus = 1;
        sw_minus = 0;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, PLUS);

        // 两次拨动只相差一拍，消抖窗口重叠也必须保留先后顺序。
        consume(PLUS);
        sw_plus = 0;
        check(1, 1, 0, NONE);
        sw_minus = 1;
        check(LATENCY-2, 1, 0, NONE);
        check(1, 1, 0, PLUS);
        check(1, 1, 0, MINUS);
        consume(MINUS);
        sw_minus = 0;
        check(1, 1, 0, NONE);
        sw_plus = 1;
        check(LATENCY-2, 1, 0, NONE);
        check(1, 1, 0, MINUS);
        check(1, 1, 0, PLUS);

        // 清零打断消抖，同时丢弃仍在同步链中的变化。
        sw_plus = 0;
        check(LATENCY-2, 1, 0, PLUS);
        reset_switch = 1;
        sw_minus = 1;
        sw_multiply = 1;
        sw_divide = 1;
        check(1, 1, 0, NONE);
        reset_switch = 0;
        check(LATENCY+1, 1, 0, NONE);
        reset_switch = 1;
        sw_minus = 0;
        check(1, 1, 0, NONE);
        reset_switch = 0;
        sw_minus = 1;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, MINUS);
        consume(MINUS);

        // 清零不阻塞模式切换，切换沿附近的变化不补发。
        reset_switch = 1;
        sw_mode = 0;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 0, 1, NONE);
        reset_switch = 0;
        sw_minus = 0;
        check(LATENCY+1, 0, 0, NONE);
        sw_mode = 1;
        sw_multiply = 0;
        sw_divide = 0;
        check(LATENCY-3, 0, 0, NONE);
        sw_plus = 1;
        check(2, 0, 0, NONE);
        sw_minus = 1;
        check(1, 1, 1, NONE);
        check(LATENCY+1, 1, 0, NONE);
        sw_plus = 0;
        check(LATENCY-1, 1, 0, NONE);
        check(1, 1, 0, PLUS);
        sw_mode = 0;
        check(LATENCY-1, 1, 0, PLUS);
        check(1, 0, 1, NONE);
        check(1, 0, 0, NONE);
        // 切回二进制后，反向拨动同样有效，标记可覆盖且只能消费一次。
        check(LATENCY, 0, 0, NONE);
        sw_minus = 0;
        check(LATENCY-1, 0, 0, NONE);
        check(1, 0, 0, MINUS);
        sw_plus = 1;
        check(LATENCY-1, 0, 0, MINUS);
        check(1, 0, 0, PLUS);
        consume(PLUS);
        consume(NONE);
        sw_minus = 1;
        check(LATENCY-1, 0, 0, NONE);
        check(N, 0, 0, MINUS);
        check(1, 0, 0, NONE);
        consume(NONE);
        // 同拍只保留优先级最高的一个：加、减、乘、除。后续事件重启窗口。
        {sw_divide, sw_multiply, sw_minus, sw_plus} = 4'b1100;
        check(LATENCY-1, 0, 0, NONE);
        check(1, 0, 0, PLUS);
        {sw_divide, sw_multiply, sw_minus} = 3'b001;
        check(LATENCY-1, 0, 0, PLUS);
        check(1, 0, 0, MINUS);
        {sw_divide, sw_multiply} = 2'b11;
        check(LATENCY-1, 0, 0, MINUS);
        check(N, 0, 0, MULTIPLY);
        consume(MULTIPLY);
        sw_divide = 0;
        check(LATENCY-1, 0, 0, NONE);
        check(N, 0, 0, DIVIDE);
        check(1, 0, 0, NONE);
        consume(NONE);
        $display("PASS: four switch markers in both modes, priority, debounce, startup, latest wins, consume and timeout");
        $finish;
    end
endmodule
