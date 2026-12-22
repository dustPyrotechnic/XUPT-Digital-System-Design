`timescale 1ns/1ps

module tb_calculator;
    localparam [3:0] IDLE = 4'b0000, ZERO = 4'b0001, ONE = 4'b0010,
                     PLUS = 4'b0100, EQUALS = 4'b1000;
    reg clk = 0;
    reg clear = 0;
    reg [3:0] press = IDLE;
    wire [7:0] value;
    wire carry, add_pending;
    integer a, b;

    calculator dut (.clk(clk), .clear(clear), .press(press), .value(value),
                    .carry(carry), .add_pending(add_pending));
    always #5 clk = ~clk;

    // 下降沿换键，下一下降沿检查已稳定的进位灯和数值。
    task step(input [3:0] key, input [8:0] expected);
        press = key;
        @(negedge clk);
        if ({carry, value} !== expected)
            $fatal(1, "t=%0t a=%0d b=%0d clear=%b key=%b expected=%b got=%b",
                   $time, a, b, clear, key, expected, {carry, value});
    endtask

    task enter_byte(input [7:0] number, input sticky);
        integer i;
        for (i = 7; i >= 0; i = i - 1)
            step(number[i] ? ONE : ZERO, {sticky, number >> i});
    endtask

    initial begin
        #1;
        if ({carry, value} !== 9'd0) $fatal(1, "nonzero power-up display");
        @(negedge clk);
        step(PLUS, 0);
        step(EQUALS, 0);

        // 101 + 11 = 1000；空闲和重复运算符不能重复累加。
        step(ONE, 1);
        step(ZERO, 2);
        step(IDLE, 2);
        step(ONE, 5);
        step(PLUS, 5);
        step(IDLE, 5);
        step(PLUS, 5);
        step(ONE, 1);
        step(ONE, 3);
        step(EQUALS, 8);
        step(EQUALS, 8);
        step(IDLE, 8);

        // 结果后输入数字重开：1 + 0 + 1 = 10。
        step(ONE, 1);
        step(PLUS, 1);
        step(ZERO, 0);
        step(PLUS, 1);
        step(ONE, 1);
        step(EQUALS, 2);

        // 前导零也占位，第九位及后续输入无效；单数可直接结算。
        enter_byte(8'h01, 0);
        step(ONE, 1);
        step(ZERO, 1);
        step(EQUALS, 1);

        // 255 + 1 + 2 = 2（进位）；续算 + 1 = 3 仍保留进位。
        enter_byte(255, 0);
        step(PLUS, 255);
        step(ONE, 1);
        step(PLUS, 9'h100);
        if (add_pending !== 1) $fatal(1, "zero subtotal still expects an addend");
        step(ONE, 9'h101);
        step(ZERO, 9'h102);
        step(EQUALS, 9'h102);
        step(PLUS, 9'h102);
        step(ONE, 9'h101);
        step(EQUALS, 9'h103);

        // 加号后直接结算保留小计，下次输入应开始新算式。
        step(PLUS, 9'h103);
        step(EQUALS, 9'h103);
        if (add_pending !== 0) $fatal(1, "equals left a pending addition");
        step(ONE, 1);
        step(EQUALS, 1);

        // 清零优先，松开后不能带入旧小计或被屏蔽的数字。
        step(PLUS, 1);
        step(ONE, 1);
        clear = 1;
        step(EQUALS, 0);
        step(ONE, 0);
        clear = 0;
        step(ONE, 1);
        step(EQUALS, 1);

        // 穷举全部八位数对。每轮从上轮结果直接输入，检查进位随新式子清除。
        for (a = 0; a < 256; a = a + 1) begin
            for (b = 0; b < 256; b = b + 1) begin
                enter_byte(a, 0);
                step(PLUS, a);
                enter_byte(b, 0);
                step(EQUALS, a + b);
            end
        end
        $display("PASS: calculator sequences and all 65536 unsigned byte pairs");
        $finish;
    end
endmodule
