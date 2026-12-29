`timescale 1ns/1ps

module tb_calculator;
    localparam [4:0] LEFT = 1, RIGHT = 2, UP = 4, CENTER = 8, DOWN = 16;
    localparam [3:0] EQ = 0, PLUS = 1, MINUS = 2, MUL = 4, DIV = 8;
    reg clk = 0, reset = 1, clear = 0;
    reg [4:0] press = 0;
    reg [3:0] marker = EQ;
    wire [27:0] digits;
    wire [6:0] cursor;
    wire [3:0] pending;
    wire [6:0] point;
    wire negative, overflow, divide_by_zero, busy;

    wire [35:0] subtotal;
    wire commit_result, trace_valid, launch;
    wire [3:0] active_op;
    wire [63:0] trace_data;
    calculator dut (.decimal_mode(1'b0), .edit_key(8'b0), .*);
    always #5 clk = ~clk;

    function automatic [27:0] as_digits(input [6:0] number);
        for (int i = 0; i < 7; i++) as_digits[4*i +: 4] = {3'b0, number[i]};
    endfunction

    task automatic key(input [4:0] button);
        press = button;
        @(negedge clk);
        press = 0;
    endtask

    task automatic center(input [3:0] op);
        integer cycles;
        marker = op;
        key(CENTER);
        marker = EQ;
        cycles = 0;
        while (busy && cycles < 3500) begin
            @(negedge clk);
            cycles++;
        end
        if (busy !== 0) $fatal(1, "operation timed out");
        if (pending !== op) $fatal(1, "wrong stored operator: %b, expected %b", pending, op);
    endtask

    // 从个位开始，包含零在内的每个新操作数都通过实际选位操作输入。
    task automatic enter_number(input [6:0] number);
        for (int i = 0; i < 7; i++) begin
            if (i != 0) key(LEFT);
            if (number[i]) key(UP);
        end
        if (digits !== as_digits(number) || negative || cursor !== 7'b1000000)
            $fatal(1, "enter %b: digits=%h sign=%b cursor=%b", number, digits, negative, cursor);
    endtask

    task automatic check_result(input integer expected, input bit previous_overflow = 0,
                                input [6:0] expected_point = 0);
        integer magnitude;
        bit sign, ov;
        magnitude = expected < 0 ? -expected : expected;
        sign = expected < 0 && magnitude % 128 != 0;
        ov = previous_overflow || magnitude >= 128;
        if ({digits, negative, overflow, cursor, point, divide_by_zero} !==
            {as_digits(magnitude[6:0]), sign, ov, 7'b0, expected_point, 1'b0})
            $fatal(1, "expected %0d, got %h sign=%b overflow=%b cursor=%b", expected, digits, negative, overflow, cursor);
    endtask

    initial begin
        @(negedge clk);
        reset = 0;
        // 两个方向在二进制中都只翻转当前位，首尾循环。
        for (int i = 0; i < 7; i++) begin
            key(DOWN);
            if (digits !== as_digits(7'd1 << i) || cursor !== (7'd1 << i)) $fatal(1, "0 -> 1 at %0d", i);
            key(DOWN);
            if (digits !== 0) $fatal(1, "1 -> 0 at %0d", i);
            key(UP); key(UP);
            if (digits !== 0) $fatal(1, "up did not wrap at %0d", i);
            key(LEFT);
        end
        if (cursor !== 1) $fatal(1, "left wrap");
        key(RIGHT);
        if (cursor !== 7'b1000000) $fatal(1, "right wrap");
        key(LEFT);

        // 连算、结果续算、负溢出到零、粘滞溢出和重新输入。
        enter_number(3); center(MINUS); enter_number(5); center(PLUS);
        enter_number(4); center(EQ); check_result(2);
        center(EQ); check_result(2);
        center(MINUS); enter_number(127); center(EQ); check_result(-125);
        center(MINUS); enter_number(3); center(EQ); check_result(-128);
        center(PLUS); enter_number(1); center(EQ); check_result(1, 1);
        enter_number(1); center(EQ); check_result(1);

        // 清零打断尚未完成的逐位运算，不允许旧进位稍后写回。
        center(PLUS); enter_number(127); key(CENTER);
        repeat (3) @(negedge clk);
        clear = 1; key(UP); clear = 0;
        repeat (9) @(negedge clk);
        if ({digits, negative, overflow, cursor, pending} !== {28'd0, 2'b00, 7'd1, EQ})
            $fatal(1, "clear did not cancel operation");

        // 在小数显示舍入时复位，旧的小数点和结果不能提交。
        enter_number(1); center(DIV); enter_number(3); key(CENTER);
        for (int i = 0; i < 3500 && dut.formatter.state != dut.formatter.ROUND; i++)
            @(negedge clk);
        if (dut.formatter.state !== dut.formatter.ROUND) $fatal(1, "rounding timed out");
        reset = 1; key(UP); reset = 0;
        repeat (24) begin
            if ({digits, subtotal, cursor, pending, busy, commit_result, trace_valid} !==
                {28'd0, 36'd0, 7'd1, EQ, 3'b0}) $fatal(1, "stale result after reset");
            @(negedge clk);
        end

        // 111 / 10 = 11.1；1 / 11 的循环小数舍入后为 0.010101，续乘恢复 1。
        enter_number(7); center(DIV); enter_number(2); center(EQ); check_result(7, 0, 2);
        center(MUL); enter_number(2); center(EQ); check_result(7);
        enter_number(1); center(DIV); enter_number(3); center(EQ); check_result(21, 0, 64);
        center(MUL); enter_number(3); center(EQ); check_result(1);
        center(MINUS); enter_number(1); center(MUL); enter_number(127); center(EQ);
        check_result(0);
        enter_number(1); center(DIV); enter_number(127); center(DIV); enter_number(127);
        center(EQ); check_result(0);
        center(MUL); enter_number(127); center(MUL); enter_number(127); center(EQ);
        check_result(1);
        enter_number(1); center(DIV); enter_number(3); center(MINUS); enter_number(1);
        center(MUL); enter_number(3); center(PLUS); enter_number(2); center(EQ);
        check_result(0);
        enter_number(0); center(MINUS); enter_number(1); center(DIV);
        enter_number(2); center(EQ); check_result(-1, 0, 2);
        center(PLUS); enter_number(1); center(EQ); check_result(1, 0, 2);
        enter_number(127); center(MUL); enter_number(127); center(EQ); check_result(127*127);
        enter_number(64); center(MUL); enter_number(2); center(EQ); check_result(128);
        enter_number(1); center(DIV); enter_number(127); center(EQ); check_result(1, 0, 64);
        enter_number(0); center(DIV); enter_number(0); key(CENTER);
        if ({divide_by_zero, pending, busy} !== {1'b1, DIV, 1'b0}) $fatal(1, "0 / 0");
        clear = 1; key(UP); clear = 0;
        if (divide_by_zero !== 0) $fatal(1, "clear after 0 / 0");

        for (int a = 0; a < 128; a++) begin
            for (int b = 0; b < 128; b++) begin
                enter_number(a); center(PLUS); enter_number(b); center(EQ); check_result(a + b);
                enter_number(a); center(MINUS); enter_number(b); center(EQ); check_result(a - b);
            end
        end
        $display("PASS: binary multiply, fractional division, chaining, clear and all 16384 pairs for addition/subtraction");
        $finish;
    end
endmodule
