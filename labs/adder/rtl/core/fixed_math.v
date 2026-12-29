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

    // 同一条逐位加减通路也用于乘法累加和长除法试减。十六拍后操作数转回原位。
    wire [3:0] radix = decimal_mode ? 4'd10 : 4'd2;
    wire [4:0] a = {1'b0, value[3:0]};
    wire [4:0] b = {1'b0, operand[3:0]};
    wire [4:0] raw = subtract ? a - b - {4'b0, carry} : a + b + {4'b0, carry};
    wire next_carry = subtract ? raw[4] : (raw >= {1'b0, radix});
    wire [3:0] corrected = subtract ? raw[3:0] + radix : raw[3:0] - radix;
    wire [3:0] digit = next_carry ? corrected : raw[3:0];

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
                    MUL: begin
                        operand <= value;
                        value <= 0;
                        stream <= aligned;
                        remaining <= 7;
                        subtract <= 0;
                        after_serial <= MUL_ADD;
                        state <= MUL_SHIFT;
                    end
                    DIV: begin
                        operand <= {36'b0, entry};
                        stream <= value;
                        value <= 0;
                        remaining <= 16;
                        subtract <= 1;
                        after_serial <= DIV_TRIAL;
                        state <= DIV_SHIFT;
                    end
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
                value <= {digit, value[63:4]};
                operand <= {operand[3:0], operand[63:4]};
                step <= step + 1'b1;
                carry <= next_carry;
                if (step == 15) begin
                    overflow <= overflow || (!subtract && next_carry);
                    carry <= 0;
                    state <= after_serial;
                end
            end
            // 从乘数最高位开始：部分积左移一位，再加该位次数的被乘数。
            MUL_SHIFT: begin
                overflow <= overflow || (|value[63:60]);
                value <= {value[59:0], 4'b0};
                stream <= {stream[59:0], 4'b0};
                repeats <= stream[63:60];
                remaining <= remaining - 1'b1;
                state <= MUL_ADD;
            end
            MUL_ADD: begin
                if (repeats != 0) begin
                    repeats <= repeats - 1'b1;
                    state <= SERIAL;
                end else
                    state <= remaining == 0 ? FINISH : MUL_SHIFT;
            end
            // stream 高端依次送出被除数，低端原位收回商。每次落下一位后余量最多八位。
            DIV_SHIFT: begin
                value <= {value[59:0], stream[63:60]};
                stream <= {stream[59:0], 4'b0};
                remaining <= remaining - 1'b1;
                state <= DIV_TRIAL;
            end
            DIV_TRIAL: begin
                if (value[31:0] >= operand[31:0]) begin
                    stream[3:0] <= stream[3:0] + 1'b1;
                    state <= SERIAL;
                end else if (remaining == 0) begin
                    value <= stream;
                    state <= FINISH;
                end else
                    state <= DIV_SHIFT;
            end
            FINISH: begin
                negative <= negative && (value != 0);
                state <= IDLE;
            end
            default: state <= IDLE;
        endcase
    end
endmodule
