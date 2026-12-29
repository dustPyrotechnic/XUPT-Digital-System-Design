`timescale 1ns/1ps

module tb_decimal_calculator;
    localparam [4:0] LEFT = 1, RIGHT = 2, UP = 4, CENTER = 8, DOWN = 16;
    localparam [3:0] EQ = 0, PLUS = 1, MINUS = 2, MUL = 4, DIV = 8;

    reg clk = 0;
    reg reset = 1;
    reg clear = 0;
    reg [4:0] press = 0;
    reg [3:0] marker = EQ;
    wire [27:0] digits;
    wire negative, overflow;
    wire [3:0] pending;
    wire [6:0] point;
    wire divide_by_zero, busy;
    wire [6:0] cursor;

    wire [35:0] subtotal;
    wire commit_result, trace_valid, launch;
    wire [3:0] active_op;
    wire [63:0] trace_data;
    calculator dut (.decimal_mode(1'b1), .edit_key(8'b0), .*);
    always #5 clk = ~clk;

    integer trace_count;
    reg [63:0] last_trace;
    always @(posedge clk) begin
        if (launch) trace_count <= 0;
        else if (trace_valid) begin
            trace_count <= trace_count + 1;
            last_trace <= trace_data;
        end
    end

    task automatic check(input [27:0] bcd, input bit sign,
                         input [6:0] pos, input bit ov, input [6:0] dp = 0);
        if ({digits, negative, cursor, overflow, point, divide_by_zero} !==
            {bcd, sign, pos, ov, dp, 1'b0})
            $fatal(1, "%0t: got %h sign=%b cursor=%b ov=%b dp=%b div0=%b, expected %h sign=%b cursor=%b ov=%b dp=%b",
                   $time, digits, negative, cursor, overflow, point, divide_by_zero, bcd, sign, pos, ov, dp);
    endtask

    // 下降沿驱动，标记只保持到中键被采样。
    task automatic key(input [4:0] button);
        press = button;
        @(negedge clk);
        press = 0;
        marker = EQ;
        @(negedge clk);
    endtask

    task automatic center(input [3:0] op);
        integer cycles;
        marker = op;
        key(CENTER);
        cycles = 0;
        while (busy && cycles < 3500) begin
            @(negedge clk);
            cycles++;
        end
        if (busy !== 0) $fatal(1, "operation timed out");
        if (pending !== op) $fatal(1, "expected stored operation %b, got %b", op, pending);
    endtask

    task automatic reset_calc;
        clear = 1;
        press = UP;
        @(negedge clk);
        clear = 0;
        press = 0;
        check(0, 0, 1, 0);
        repeat (16) @(negedge clk);
        check(0, 0, 1, 0);
    endtask

    task automatic number(input integer n);
        do begin
            repeat (n % 10) key(UP);
            n = n / 10;
            if (n) key(LEFT);
        end while (n);
    endtask

    task automatic nines(input bit previous_overflow = 0);
        repeat (7) begin
            key(DOWN);
            key(LEFT);
        end
        check(28'h9999999, 0, 1, previous_overflow);
    endtask

    // 1/3 和 (1/3)*2 都有非零尾数，等到约分器实际试减再复位。
    task automatic interrupt_reduction(input [3:0] op);
        number(1); center(DIV); number(3);
        if (op == MUL) begin
            center(MUL);
            number(2);
        end
        key(CENTER);
        for (int cycle = 0; cycle < 3500 &&
             dut.arithmetic.reducer.state != dut.arithmetic.reducer.TRIAL; cycle++)
            @(negedge clk);
        if (dut.arithmetic.reducer.state !== dut.arithmetic.reducer.TRIAL ||
            active_op !== op || busy !== 1)
            $fatal(1, "did not reach fraction reduction for %b", op);

        reset = 1;
        press = UP;
        @(negedge clk);
        reset = 0;
        press = 0;
        check(0, 0, 1, 0);
        if ({busy, launch, commit_result, trace_valid, pending, active_op, subtotal} !==
            {4'b0, EQ, EQ, 36'd0}) $fatal(1, "reset did not cancel reduction");

        number(5); center(DIV); number(3); center(MUL); number(3); center(EQ);
        check(5, 0, 0, 0);
    endtask

    integer i;
    reg [27:0] value;
    initial begin
        @(negedge clk);
        reset = 0;
        check(0, 0, 1, 0);
        value = 0;
        for (i = 0; i < 7; i = i + 1) begin
            key(DOWN);
            check(value | (28'h9 << (4*i)), 0, 7'd1 << i, 0);
            key(UP);
            check(value, 0, 7'd1 << i, 0);
            repeat (i+1) key(UP);
            value[4*i +: 4] = i[3:0] + 4'd1;
            check(value, 0, 7'd1 << i, 0);
            key(LEFT);
        end
        check(28'h7654321, 0, 1, 0);
        for (i = 6; i >= 0; i = i - 1) begin
            key(RIGHT);
            check(value, 0, 7'd1 << i, 0);
        end
        center(EQ);
        check(value, 0, 0, 0);

        // 3 - 5 = -2；重复等号、续算过零。
        repeat (3) key(UP);
        center(MINUS);
        check(0, 0, 1, 0);
        repeat (5) key(UP);
        center(EQ);
        check(2, 1, 0, 0);
        center(EQ);
        check(2, 1, 0, 0);
        center(PLUS);
        check(0, 0, 1, 0);
        repeat (2) key(UP);
        center(EQ);
        check(0, 0, 0, 0);

        repeat (3) key(UP);
        center(MINUS);
        repeat (5) key(UP);
        center(PLUS);
        check(0, 0, 1, 0);
        repeat (4) key(UP);
        center(EQ);
        check(2, 0, 0, 0);

        // 首次方向操作生效；跨六位借位和进位。
        key(RIGHT);
        check(0, 0, 7'b1000000, 0);
        key(UP);
        center(MINUS);
        key(UP);
        center(EQ);
        check(28'h0999999, 0, 0, 0);
        center(PLUS);
        key(UP);
        center(EQ);
        check(28'h1000000, 0, 0, 0);

        nines();
        center(PLUS);
        repeat (3) key(UP);
        center(MINUS);
        check(0, 0, 1, 1);
        key(UP);
        center(EQ);
        check(1, 0, 0, 1);
        key(LEFT);
        check(0, 0, 2, 0);
        center(MINUS);
        nines();
        center(MINUS);
        repeat (3) key(UP);
        center(EQ);
        check(2, 1, 0, 1);
        center(PLUS);
        key(UP);
        center(EQ);
        check(1, 1, 0, 1);
        reset_calc();

        // -10000000 截断后为零，不显示负号。
        center(MINUS);
        nines();
        center(MINUS);
        key(UP);
        center(EQ);
        check(0, 0, 0, 1);
        key(DOWN);
        check(9, 0, 1, 0);
        center(PLUS);
        key(UP);
        key(CENTER);
        repeat (2) @(negedge clk);
        reset_calc();
        key(UP);
        center(EQ);
        check(1, 0, 0, 0);
        number(1234); center(MUL); number(5678); center(EQ);
        check(28'h7006652, 0, 0, 0);
        center(MUL); number(0); center(EQ); check(0, 0, 0, 0);
        nines(); center(MUL); nines(); center(EQ); check(1, 0, 0, 1);
        number(2); center(PLUS); number(3); center(MUL); number(4); center(EQ);
        check(28'h20, 0, 0, 0);

        // 有限小数、循环小数、四舍五入和隐藏精度续算。
        number(7); center(DIV); number(2); center(EQ); check(28'h35, 0, 0, 0, 2);
        center(MUL); number(3); center(EQ); check(28'h105, 0, 0, 0, 2);
        center(MINUS); number(11); center(EQ); check(5, 1, 0, 0, 2);
        center(MUL); number(3); center(DIV); number(4); center(EQ); check(28'h375, 1, 0, 0, 8);
        center(PLUS); number(1); center(EQ); check(28'h625, 0, 0, 0, 8);
        number(1); center(DIV); number(3); center(EQ); check(28'h333333, 0, 0, 0, 64);
        if (trace_count !== 16 || last_trace !== {28'b0,4'd3,32'd1})
            $fatal(1, "wrong final quotient digit or remainder");
        center(EQ); check(28'h333333, 0, 0, 0, 64);
        center(MUL); number(3); center(EQ); check(1, 0, 0, 0);
        if (trace_count !== 7 || last_trace !== {28'd1,36'b0})
            $fatal(1, "partial product must include the fractional carry");
        // 只看 1 ÷ 3 × 3 的显示值无法区分精确恢复与舍入成 1。
        center(MINUS); number(1); center(MUL); number(1000000); center(EQ);
        check(0, 0, 0, 0);
        number(1); center(DIV); number(3); center(MINUS); number(1); center(MUL);
        number(3); center(PLUS); number(2); center(MUL); number(1000000); center(EQ);
        check(0, 0, 0, 0);

        // 结果小于第九位，显示为零也必须保留符号和余量。
        number(0); center(MINUS); number(1); center(DIV); nines(); center(DIV);
        nines(); center(EQ); check(0, 0, 0, 0);
        // 约分前分母超过 48 位，但 8 能与分子约掉。
        center(DIV); number(8); center(MUL); nines(); center(MUL); nines(); center(EQ);
        check(28'h125, 1, 0, 0, 8);

        // 分母 (9999999)^2 × 3 无法约到 48 位，报溢出并保留除以 3 前的值。
        number(1); center(DIV); nines(); center(DIV); nines(); center(PLUS);
        number(1); center(DIV); number(3); center(EQ); check(1, 0, 0, 1);
        center(MINUS); number(1); center(MUL); nines(1); center(MUL); nines(1);
        center(EQ); check(1, 0, 0, 1);

        // 乘法也需要约分，否则循环会耗尽分母位宽。
        number(1);
        repeat (4) begin
            center(DIV); nines(); center(MUL); number(3333333);
        end
        center(MUL); number(81); center(EQ); check(1, 0, 0, 0);

        interrupt_reduction(DIV);
        interrupt_reduction(MUL);

        // 在产生最后一个商位之后清零，不允许约分结果写回下一条算式。
        number(1); center(DIV); nines(); key(CENTER);
        repeat (80) @(negedge clk);
        reset_calc();
        number(5); center(DIV); number(2); center(EQ); check(28'h25, 0, 0, 0, 2);
        number(2); center(DIV); number(3); center(EQ); check(28'h666667, 0, 0, 0, 64);
        number(1); center(DIV); number(2000000); center(EQ); check(1, 0, 0, 0, 64);
        center(MINUS); number(10); center(EQ); check(28'h10, 1, 0, 0);
        number(1); center(DIV); number(2); center(PLUS); nines(); center(EQ);
        check(0, 0, 0, 1);
        number(1); center(DIV); nines(); center(EQ); check(0, 0, 0, 0);
        center(MUL); number(1000000); center(EQ); check(1, 0, 0, 0, 2);
        nines(); center(DIV); number(8); center(EQ); check(28'h1250000, 0, 0, 0);
        nines(); center(DIV); nines(); center(EQ); check(1, 0, 0, 0);
        nines(); center(DIV); number(1); center(EQ); check(28'h9999999, 0, 0, 0);

        // 除零时不能消费下一运算符，也不能丢失被除数。
        number(9); center(DIV); marker = PLUS; key(CENTER);
        if ({divide_by_zero, pending, cursor, busy} !== {1'b1, DIV, 7'd1, 1'b0})
            $fatal(1, "division by zero must allow correction");
        key(UP); check(1, 0, 1, 0);
        key(UP); center(EQ); check(28'h45, 0, 0, 0, 2);

        nines(); center(MUL); nines(); key(CENTER);
        repeat (40) @(negedge clk);
        reset_calc();
        nines(); center(DIV); number(1); key(CENTER);
        repeat (40) @(negedge clk);
        reset_calc();
        repeat (1600) @(negedge clk);
        check(0, 0, 1, 0);
        if (busy !== 0 || pending !== EQ) $fatal(1, "clear failed to stop arithmetic");
        $display("PASS: decimal_calculator");
        $finish;
    end
endmodule
