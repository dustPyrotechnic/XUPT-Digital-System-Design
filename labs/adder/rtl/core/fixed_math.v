`timescale 1ns/1ps

// 累计值为七位整数、九位小数，每位占四比特。右操作数始终是键入的非负整数。
module fixed_math (
    input  wire        clk, clear, decimal_mode, start,
    input  wire [3:0]  op,
    input  wire [27:0] entry,
    output wire [55:0] leading,
    output reg         negative, overflow,
    output wire        done,
    output wire        trace_valid,
    output wire [63:0] trace_data
);
    localparam [3:0] LOAD = 0, MINUS = 2, MUL = 4, DIV = 8;
    localparam [2:0] IDLE = 0, SERIAL = 1, MUL_SHIFT = 2, MUL_ADD = 3,
                     DIV_SHIFT = 4, DIV_TRIAL = 5, FINISH = 6;
    reg [2:0] state, after_serial;
    reg [63:0] value, operand, stream;
    reg [4:0] remaining;
    reg [3:0] repeats, step;
    reg subtract, carry;

    assign leading = value[63:8];
    assign done = state == FINISH;
    wire [63:0] aligned = {entry, 36'b0};
    wire smaller = value[63:36] < entry;
    wire unlike = negative ^ (op == MINUS);

    // 四种运算共用一组寄存器，下面的任务均由同一个时钟过程调用。
    wire [3:0] radix = decimal_mode ? 4'd10 : 4'd2;
    wire [4:0] a = {1'b0, value[3:0]};
    wire [4:0] b = {1'b0, operand[3:0]};
    wire last_digit = step == 15;

    `include "rtl/core/arithmetic/addition.vh"
    `include "rtl/core/arithmetic/subtraction.vh"
    `include "rtl/core/arithmetic/multiplication.vh"
    `include "rtl/core/arithmetic/division.vh"

    wire next_carry = subtract ? borrow_out : carry_out;
    wire [3:0] digit = subtract ? difference_digit : sum_digit;

    // 只在一位确定时取样，不记录乘除内部的每一拍试算。
    wire sum_step = state == SERIAL && after_serial == FINISH;
    wire product_step = state == MUL_ADD && repeats == 0;
    wire quotient_step = state == DIV_TRIAL && value[31:0] < operand[31:0];
    assign trace_valid = sum_step || product_step || quotient_step;
    assign trace_data = sum_step ? {49'b0, subtract, a[3:0], b[3:0], carry, next_carry, digit} :
                        product_step ? value : {28'b0, stream[3:0], value[31:0]};

    initial begin
        state = IDLE;
        value = 0;
        negative = 0;
        overflow = 0;
    end

    always @(posedge clk) begin
        if (clear) begin
            state <= IDLE;
            value <= 0;
            negative <= 0;
            overflow <= 0;
        end else case (state)
            IDLE: if (start) begin
                overflow <= 0;
                carry <= 0;
                step <= 0;
                case (op)
                    LOAD: begin
                        value <= aligned;
                        negative <= 0;
                        state <= FINISH;
                    end
                    MUL: start_multiplication;
                    DIV: start_division;
                    default: begin
                        // 异号时只做大数减小数，避免负的中间余量。
                        operand <= unlike && smaller ? value : aligned;
                        if (unlike && smaller) begin
                            value <= aligned;
                            negative <= (op == MINUS);
                        end
                        subtract <= unlike;
                        after_serial <= FINISH;
                        state <= SERIAL;
                    end
                endcase
            end
            SERIAL: begin
                if (subtract)
                    subtract_step;
                else
                    add_step;

                // 右操作数循环移位，16 拍后复原，供乘法累加和除法试减复用。
                operand <= {operand[3:0], operand[63:4]};
                step <= step + 1'b1;
                if (last_digit)
                    state <= after_serial;
            end
            MUL_SHIFT: shift_product;
            MUL_ADD:   accumulate_product;
            DIV_SHIFT: shift_remainder;
            DIV_TRIAL: trial_division;
            FINISH: begin
                negative <= negative && (value != 0);
                state <= IDLE;
            end
            default: state <= IDLE;
        endcase
    end
endmodule
