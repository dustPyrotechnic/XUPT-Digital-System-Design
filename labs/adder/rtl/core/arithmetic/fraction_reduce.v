`timescale 1ns/1ps

// 最低数位以下的真分数。除法把原余量 n/d 更新为 (余数*d+n)/(除数*d)，
// 乘法则直接约分部分积留下的 n/d。七位整数最多占 24 bit，约分前预留全宽。
module fraction_reduce (
    input  wire        clk, reset, clear, start, decimal_mode, dividing,
    input  wire [27:0] remainder, divisor,
    input  wire [47:0] numerator, denominator,
    output reg  [47:0] reduced_num, reduced_den,
    output reg         overflow,
    output wire        done
);
    localparam [3:0] IDLE = 0, SCALE = 1, ACCUMULATE = 2, PREPARE = 3,
                     ALIGN = 4, TRIAL = 5, NEXT = 6, FINISH = 7,
                     ZERO = 8, SWAP = 9, LOAD_DEN = 10, COMPARE = 11, GROW = 12;
    localparam [1:0] GCD = 0, REDUCE_DEN = 1, REDUCE_NUM = 2;
    reg [3:0] state, digits_left, repeats;
    reg [1:0] phase;
    reg [55:0] factors;
    reg [71:0] product, n, d, dividend, divisor_shift, quotient;
    reg [6:0] shift;
    reg [72:0] trial_result;
    wire [72:0] difference = {1'b0, dividend} - {1'b0, divisor_shift};
    wire fits = !difference[72];
    assign done = state == FINISH;

    initial state = IDLE;
    always @(posedge clk) begin
        // 将宽减法和写回分拍，借位不直接驱动整组寄存器使能。
        if (reset)
            trial_result <= 0;
        else if (!clear)
            trial_result <= difference;
    end

    always @(posedge clk) begin
        if (reset) begin
            state <= IDLE;
            digits_left <= 0;
            repeats <= 0;
            phase <= GCD;
            factors <= 0;
            product <= 0;
            n <= 0;
            d <= 1;
            dividend <= 0;
            divisor_shift <= 0;
            quotient <= 0;
            shift <= 0;
            reduced_num <= 0;
            reduced_den <= 1;
            overflow <= 0;
        end else if (clear)
            state <= IDLE;
        else case (state)
            IDLE: if (start) begin
                overflow <= 0;
                n <= {24'b0, numerator};
                d <= {24'b0, denominator};
                factors <= {remainder, divisor};
                digits_left <= 14;
                product <= 0;
                state <= dividing ? SCALE : PREPARE;
            end
            // 依次计算余数和除数与原分母的乘积，输入仍为每数位四比特。
            SCALE: begin
                product <= (product << 1) + (decimal_mode ? product << 3 : 72'b0);
                repeats <= factors[55:52];
                factors <= {factors[51:0], 4'b0};
                digits_left <= digits_left - 1'b1;
                state <= ACCUMULATE;
            end
            ACCUMULATE: begin
                if (repeats != 0) begin
                    product <= product + d;
                    repeats <= repeats - 1'b1;
                end else if (digits_left == 0) begin
                    d <= product;
                    state <= PREPARE;
                end else begin
                    if (digits_left == 7) begin
                        n <= product + n;
                        product <= 0;
                    end
                    state <= SCALE;
                end
            end
            PREPARE: begin
                phase <= GCD;
                dividend <= d;
                divisor_shift <= n;
                shift <= 0;
                quotient <= 0;
                state <= n == 0 ? ZERO : ALIGN;
            end
            ZERO: begin
                reduced_num <= 0;
                reduced_den <= 1;
                state <= FINISH;
            end
            // 同一组移位试减电路先做辗转相除，再分别用最大公约数除分母、分子。
            ALIGN: state <= fits && !divisor_shift[71] ? GROW : TRIAL;
            GROW: begin
                divisor_shift <= divisor_shift << 1;
                shift <= shift + 1'b1;
                state <= ALIGN;
            end
            COMPARE: state <= TRIAL;
            TRIAL: begin
                if (!trial_result[72]) dividend <= trial_result[71:0];
                quotient <= {quotient[70:0], !trial_result[72]};
                if (shift == 0) state <= NEXT;
                else begin
                    divisor_shift <= divisor_shift >> 1;
                    shift <= shift - 1'b1;
                    state <= COMPARE;
                end
            end
            NEXT: begin
                quotient <= 0;
                case (phase)
                    GCD: state <= dividend == 0 ? LOAD_DEN : SWAP;
                    REDUCE_DEN: begin
                        // n < d，约分后只需检查分母是否装得下。
                        overflow <= |quotient[71:48];
                        reduced_den <= quotient[47:0];
                        dividend <= n;
                        phase <= REDUCE_NUM;
                        state <= ALIGN;
                    end
                    default: begin
                        reduced_num <= quotient[47:0];
                        state <= FINISH;
                    end
                endcase
            end
            SWAP: begin
                dividend <= divisor_shift;
                divisor_shift <= dividend;
                state <= ALIGN;
            end
            LOAD_DEN: begin
                dividend <= d;
                phase <= REDUCE_DEN;
                state <= ALIGN;
            end
            default: state <= IDLE;
        endcase
    end
endmodule
