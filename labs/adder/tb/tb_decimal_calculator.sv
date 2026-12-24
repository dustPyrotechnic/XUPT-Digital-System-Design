`timescale 1ns/1ps

module tb_decimal_calculator;
    localparam [4:0] LEFT = 1, RIGHT = 2, UP = 4, CENTER = 8, DOWN = 16;
    localparam [1:0] EQ = 0, PLUS = 1, MINUS = 2;

    reg clk = 0;
    reg clear = 0;
    reg [4:0] press = 0;
    reg [1:0] marker = EQ;
    wire [27:0] digits;
    wire negative, overflow;
    wire [1:0] pending;
    wire [6:0] cursor;

    calculator dut (.decimal_mode(1'b1), .*);
    always #5 clk = ~clk;

    task automatic check(input [27:0] bcd, input bit sign,
                         input [6:0] pos, input bit ov);
        if ({digits, negative, cursor, overflow} !== {bcd, sign, pos, ov})
            $fatal(1, "%0t: got %h sign=%b cursor=%b ov=%b, expected %h sign=%b cursor=%b ov=%b",
                   $time, digits, negative, cursor, overflow, bcd, sign, pos, ov);
    endtask

    // 下降沿驱动，标记只保持到中键被采样。
    task automatic key(input [4:0] button);
        press = button;
        @(negedge clk);
        press = 0;
        marker = EQ;
        @(negedge clk);
    endtask

    task automatic center(input [1:0] op);
        marker = op;
        key(CENTER);
        repeat (15) @(negedge clk);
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

    task automatic nines;
        repeat (7) begin
            key(DOWN);
            key(LEFT);
        end
        check(28'h9999999, 0, 1, 0);
    endtask

    integer i;
    reg [27:0] value;
    initial begin
        @(negedge clk);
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
        $display("PASS: decimal_calculator");
        $finish;
    end
endmodule
