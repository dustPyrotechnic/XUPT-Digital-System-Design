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
    localparam [3:0] IDLE = 0, SERIAL = 1, MUL_SHIFT = 2, MUL_ADD = 3,
                     DIV_SHIFT = 4, DIV_TRIAL = 5, FINISH = 6, MUL_RECORD = 7,
                     REDUCE = 8, WAIT_REDUCED = 9, MUL_CHECK = 10, ADD_BEGIN = 11;
    reg [3:0] state, after_serial;
    reg [47:0] tail_num, tail_den;
    reg [63:0] saved_value;
    reg [52:0] product_tail;
    reg [53:0] product_difference;
    reg reverse_operands, entry_negative;
    reg [7:0] correction;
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
    wire [3:0] correction_digit = step == 0 ? correction[3:0] :
                                  step == 1 ? correction[7:4] : 4'b0;
    wire [4:0] b = {1'b0, after_serial == MUL_RECORD ? correction_digit : operand[3:0]};
    wire last_digit = step == 15;

    wire [47:0] reduced_num, reduced_den;
    wire fraction_overflow, reduced;
    fraction_reduce reducer (
        .clk(clk), .reset(reset), .clear(clear), .start(state == REDUCE), .decimal_mode(decimal_mode),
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
    wire sum_step = state == SERIAL && after_serial == FINISH;
    wire product_step = state == MUL_RECORD;
    wire quotient_step = state == DIV_TRIAL && value[31:0] < operand[31:0];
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
                reverse_operands <= 0;
                entry_negative <= 0;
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
        end else case (state)
            IDLE: if (start) begin
                overflow <= 0;
                carry <= 0;
                step <= 0;
                case (op)
                    LOAD: begin
                        value <= aligned;
                        tail_num <= 0;
                        tail_den <= 1;
                        negative <= 0;
                        state <= FINISH;
                    end
                    MUL: start_multiplication;
                    DIV: start_division;
                    default: begin
                        reverse_operands <= unlike && smaller;
                        entry_negative <= op == MINUS;
                        subtract <= unlike;
                        after_serial <= FINISH;
                        state <= ADD_BEGIN;
                    end
                endcase
            end
            ADD_BEGIN: begin
                // 异号时只做大数减小数，避免负的中间余量。
                operand <= reverse_operands ? value : aligned;
                if (reverse_operands) begin
                    value <= aligned;
                    negative <= entry_negative;
                    // 整数减带余量的数：先借一个最低位，再取余量的补数。
                    if (tail_num != 0) begin
                        carry <= 1;
                        tail_num <= tail_den - tail_num;
                    end
                end
                state <= SERIAL;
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
            MUL_CHECK: normalize_product;
            MUL_RECORD: state <= remaining == 0 ? REDUCE : MUL_SHIFT;
            DIV_SHIFT: shift_remainder;
            DIV_TRIAL: trial_division;
            REDUCE: begin
                if (subtract) value <= stream;
                state <= WAIT_REDUCED;
            end
            WAIT_REDUCED: if (reduced) begin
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
            FINISH: begin
                negative <= negative && (value != 0 || tail_num != 0);
                state <= IDLE;
            end
            default: state <= IDLE;
        endcase
    end
endmodule
