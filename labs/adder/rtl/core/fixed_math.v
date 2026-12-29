`timescale 1ns/1ps

// 累计值的绝对值为 (value 的数位整数 + tail_num/tail_den) / radix^9。
// value 保留七位整数、九位小数用于逐位回放，显示舍入不写回累计值。
module fixed_math (
    input  wire        clk, reset, clear, decimal_mode, start,
    input  wire [3:0]  op,
    input  wire [27:0] entry,
    output wire [55:0] leading,
    output reg         negative, overflow,
    output wire        done,
    output wire        trace_valid,
    output wire [63:0] trace_data
);
    localparam [3:0] LOAD = 0, MINUS = 2, MUL = 4, DIV = 8;
    // 独热控制宽寄存器的数据选择和写使能，避免操作码译码直接扇出到各数位。
    localparam [16:0] IDLE = 17'h1, SERIAL = 17'h2, MUL_SHIFT = 17'h4, MUL_ADD = 17'h8,
                      DIV_SHIFT = 17'h10, DIV_TRIAL = 17'h20, FINISH = 17'h40,
                      MUL_RECORD = 17'h80, REDUCE = 17'h100, WAIT_REDUCED = 17'h200,
                      MUL_CHECK = 17'h400, ADD_BEGIN = 17'h800, DIV_CHECK = 17'h1000,
                      MUL_BEGIN = 17'h2000, DIV_BEGIN = 17'h4000, SET_VALUE = 17'h8000,
                      REVERSE = 17'h10000;
    reg [16:0] state, after_serial;
    reg [47:0] tail_num, tail_den;
    reg [63:0] saved_value;
    reg [52:0] product_tail;
    reg [53:0] product_difference;
    reg entry_negative, can_subtract;
    reg [7:0] correction;
    reg [63:0] value, operand, stream;
    reg [4:0] remaining;
    reg [3:0] repeats, step;
    reg subtract, carry;

    assign leading = value[63:8];
    assign done = |(state & FINISH);
    wire [63:0] aligned = {entry, 36'b0};
    wire smaller = value[63:36] < entry;
    wire unlike = negative ^ (op == MINUS);

    // 四种运算共用一组寄存器，下面的任务均由同一个时钟过程调用。
    wire [3:0] radix = decimal_mode ? 4'd10 : 4'd2;
    wire [4:0] a = {1'b0, value[3:0]};
    wire [3:0] correction_digit = step == 0 ? correction[3:0] :
                                  step == 1 ? correction[7:4] : 4'b0;
    wire [4:0] b = {1'b0, |(after_serial & MUL_RECORD) ? correction_digit : operand[3:0]};
    wire last_digit = step == 15;

    wire [47:0] reduced_num, reduced_den;
    wire fraction_overflow, reduced;
    fraction_reduce reducer (
        .clk(clk), .reset(reset), .clear(clear), .start(|(state & REDUCE)), .decimal_mode(decimal_mode),
        .dividing(subtract), .remainder(value[27:0]), .divisor(operand[27:0]),
        .numerator(subtract ? tail_num : product_tail[47:0]), .denominator(tail_den),
        .reduced_num(reduced_num), .reduced_den(reduced_den),
        .overflow(fraction_overflow), .done(reduced)
    );

    `include "rtl/core/arithmetic/addition.vh"
    `include "rtl/core/arithmetic/subtraction.vh"
    `include "rtl/core/arithmetic/multiplication.vh"
    `include "rtl/core/arithmetic/division.vh"

    wire next_carry = subtract ? borrow_out : carry_out;
    wire [3:0] digit = subtract ? difference_digit : sum_digit;

    // 只在一位确定时取样，不记录乘除内部的每一拍试算。
    wire sum_step = |(state & SERIAL) && |(after_serial & FINISH);
    wire product_step = |(state & MUL_RECORD);
    wire quotient_step = |(state & DIV_TRIAL) && !can_subtract;
    assign trace_valid = sum_step || product_step || quotient_step;
    assign trace_data = sum_step ? {49'b0, subtract, a[3:0], b[3:0], carry, next_carry, digit} :
                        product_step ? value : {28'b0, stream[3:0], value[31:0]};

    initial begin
        state = IDLE;
        value = 0;
        tail_num = 0;
        tail_den = 1;
        negative = 0;
        overflow = 0;
    end

    always @(posedge clk) begin
        if (reset) begin
            saved_value <= 0;
            product_difference <= 0;
        end else if (!clear) begin
            if (start) saved_value <= value;
            product_difference <= {1'b0, product_tail} - {6'b0, tail_den};
        end
    end

    always @(posedge clk) begin
        if (reset || clear) begin
            if (reset) begin
                after_serial <= IDLE;
                product_tail <= 0;
                entry_negative <= 0;
                can_subtract <= 0;
                correction <= 0;
                operand <= 0;
                stream <= 0;
                remaining <= 0;
                repeats <= 0;
                step <= 0;
                subtract <= 0;
                carry <= 0;
            end
            state <= IDLE;
            value <= 0;
            tail_num <= 0;
            tail_den <= 1;
            negative <= 0;
            overflow <= 0;
        end else (* parallel_case *) case (1'b1)
            |(state & IDLE): if (start) begin
                overflow <= 0;
                carry <= 0;
                step <= 0;
                case (op)
                    LOAD: state <= SET_VALUE;
                    MUL: state <= MUL_BEGIN;
                    DIV: state <= DIV_BEGIN;
                    default: begin
                        entry_negative <= op == MINUS;
                        subtract <= unlike;
                        after_serial <= FINISH;
                        state <= unlike && smaller ? REVERSE : ADD_BEGIN;
                    end
                endcase
            end
            |(state & SET_VALUE): begin
                value <= aligned;
                tail_num <= 0;
                tail_den <= 1;
                negative <= 0;
                state <= FINISH;
            end
            |(state & MUL_BEGIN): start_multiplication;
            |(state & DIV_BEGIN): start_division;
            |(state & ADD_BEGIN): begin
                operand <= aligned;
                state <= SERIAL;
            end
            |(state & REVERSE): begin
                operand <= value;
                value <= aligned;
                negative <= entry_negative;
                // 整数减带余量的数：先借一个最低位，再取余量的补数。
                carry <= tail_num != 0;
                tail_num <= tail_num == 0 ? 48'b0 : tail_den - tail_num;
                state <= SERIAL;
            end
            |(state & SERIAL): begin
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
            |(state & MUL_SHIFT): shift_product;
            |(state & MUL_ADD): accumulate_product;
            |(state & MUL_CHECK): normalize_product;
            |(state & MUL_RECORD): state <= remaining == 0 ? REDUCE : MUL_SHIFT;
            |(state & DIV_SHIFT): shift_remainder;
            |(state & DIV_CHECK): begin
                // 比较结果同时控制试减和回放写使能，先寄存再分发。
                can_subtract <= value[31:0] >= operand[31:0];
                state <= DIV_TRIAL;
            end
            |(state & DIV_TRIAL): trial_division;
            |(state & REDUCE): begin
                if (subtract) value <= stream;
                state <= WAIT_REDUCED;
            end
            |(state & WAIT_REDUCED): if (reduced) begin
                if (fraction_overflow) begin
                    // 仅除法可能扩大分母。不能用被截断的分数继续算。
                    value <= saved_value;
                    overflow <= 1;
                end else begin
                    tail_num <= reduced_num;
                    tail_den <= reduced_den;
                end
                state <= FINISH;
            end
            |(state & FINISH): begin
                negative <= negative && (value != 0 || tail_num != 0);
                state <= IDLE;
            end
            default: state <= IDLE;
        endcase
    end
endmodule
