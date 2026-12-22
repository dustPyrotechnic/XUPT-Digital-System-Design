`timescale 1ns/1ps

module calculator (
    input  wire       clk,
    input  wire       clear,
    input  wire [3:0] press,
    output reg  [7:0] value,
    output reg        carry, add_pending
);
    localparam [1:0] WAIT_DIGIT = 2'd0, ENTERING = 2'd1, RESULT = 2'd2;
    reg [1:0] state;
    reg [3:0] digits;
    reg [7:0] subtotal;

    // press[0..3] 依次为 0、1、+、=；输入时 value 本身就是移位寄存器。
    wire digit = press[0] || press[1];
    wire [8:0] sum = {1'b0, subtotal} + {1'b0, value};

    initial begin
        state = WAIT_DIGIT;
        digits = 0;
        subtotal = 0;
        value = 0;
        carry = 0;
        add_pending = 0;
    end

    always @(posedge clk) begin
        if (clear) begin
            state <= WAIT_DIGIT;
            digits <= 0;
            subtotal <= 0;
            value <= 0;
            carry <= 0;
            add_pending <= 0;
        end else if (state == ENTERING) begin
            if (digit && digits < 8) begin
                value <= {value[6:0], press[1]};
                digits <= digits + 1'b1;
            end else if (press[2] || press[3]) begin
                subtotal <= sum[7:0];
                value <= sum[7:0];
                carry <= carry | sum[8];
                add_pending <= press[2];
                state <= press[2] ? WAIT_DIGIT : RESULT;
            end
        end else if (digit) begin
            state <= ENTERING;
            digits <= 1;
            value <= {7'b0, press[1]};
            // 等号后直接输入数字开新式子，加号后则保留小计和进位。
            if (state == RESULT) begin
                subtotal <= 0;
                carry <= 0;
            end
        end else if (state == RESULT && press[2]) begin
            add_pending <= 1;
            state <= WAIT_DIGIT;
        end else if (add_pending && press[3]) begin
            // 加号后未输入下一项就结算，不重复累加小计。
            add_pending <= 0;
            state <= RESULT;
        end
    end
endmodule
