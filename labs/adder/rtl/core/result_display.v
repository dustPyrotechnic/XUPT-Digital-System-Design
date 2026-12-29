`timescale 1ns/1ps

// 仅对显示副本舍入，保留累计值供下一次运算使用。
module result_display (
    input  wire        clk, reset, clear, decimal_mode, start,
    input  wire [55:0] leading,
    output reg  [27:0] digits,
    output wire [6:0]  point,
    output reg         overflow,
    output wire        done
);
    localparam [2:0] IDLE = 0, ALIGN = 1, ROUND = 2, TRIM = 3, FINISH = 4;
    reg [2:0] state, step;
    reg [55:0] window;
    reg [6:0] units;
    reg carry;
    wire wrap = digits[3:0] == (decimal_mode ? 4'd9 : 4'd1);
    wire [3:0] incremented = wrap ? 4'd0 : digits[3:0] + 1'b1;
    assign done = state == FINISH;
    assign point = {units[6:1], 1'b0};

    initial state = IDLE;
    always @(posedge clk) begin
        if (reset) begin
            state <= IDLE;
            step <= 0;
            window <= 0;
            units <= 1;
            carry <= 0;
            digits <= 0;
            overflow <= 0;
        end else if (clear)
            state <= IDLE;
        else case (state)
            IDLE: if (start) begin
                units <= 1;
                overflow <= 0;
                window <= leading;
                if (leading[27:0] == 0) begin
                    digits <= leading[55:28];
                    state <= FINISH;
                end else
                    state <= ALIGN;
            end
            ALIGN: begin
                // 去掉高位零，但至少为个位留一个位置。
                if (window[55:52] == 0 && !units[6]) begin
                    window <= {window[51:0], 4'b0};
                    units <= units << 1;
                end else begin
                    digits <= window[55:28];
                    carry <= window[27:24] >= (decimal_mode ? 4'd5 : 4'd1);
                    step <= 0;
                    state <= ROUND;
                end
            end
            ROUND: begin
                digits <= {carry ? incremented : digits[3:0], digits[27:4]};
                carry <= carry && wrap;
                step <= step + 1'b1;
                if (step == 6) begin
                    if (carry && wrap) begin
                        // 9.9999995 进位为 10；七位整数再进位则超出显示范围。
                        if (units[0])
                            overflow <= 1;
                        else begin
                            digits <= 28'h1000000;
                            units <= units >> 1;
                        end
                    end
                    state <= TRIM;
                end
            end
            TRIM: begin
                if (!units[0] && digits[3:0] == 0) begin
                    digits <= {4'b0, digits[27:4]};
                    units <= units >> 1;
                end else
                    state <= FINISH;
            end
            FINISH: state <= IDLE;
            default: state <= IDLE;
        endcase
    end
endmodule
