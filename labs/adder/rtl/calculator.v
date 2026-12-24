`timescale 1ns/1ps

module calculator (
    input  wire        clk,
    input  wire        clear,
    input  wire        decimal_mode,
    input  wire [4:0]  press,
    input  wire [1:0]  marker,
    output wire [27:0] digits,
    output wire        negative,
    output reg  [6:0]  cursor,
    output reg  [1:0]  pending,
    output reg         overflow
);
    localparam [1:0] EQUAL = 2'b00, MINUS = 2'b10;
    localparam [6:0] UNITS = 7'b0000001;

    reg [27:0] entry, subtotal, operand;
    reg subtotal_neg;
    reg [3:0] steps;
    reg subtract, swap, carry;

    wire showing_result = (cursor == 0);
    assign digits = showing_result ? subtotal : entry;
    assign negative = showing_result && subtotal_neg;

    // 两种进制都按每位四比特存储，大小比较、移位和符号处理可共用。
    wire [3:0] radix = decimal_mode ? 4'd10 : 4'd2;
    wire [3:0] last_digit = radix - 1'b1;

    // 同号加绝对值，异号用大数减小数，符号取绝对值较大者。
    wire operand_neg = (pending == MINUS);
    wire unlike = subtotal_neg ^ operand_neg;
    wire smaller = (subtotal < entry);
    wire [3:0] a = swap ? operand[3:0] : subtotal[3:0];
    wire [3:0] b = swap ? subtotal[3:0] : operand[3:0];
    wire [4:0] raw = subtract ? {1'b0, a} - {1'b0, b} - {4'b0, carry}
                              : {1'b0, a} + {1'b0, b} + {4'b0, carry};
    wire next_carry = subtract ? raw[4] : (raw >= {1'b0, radix});
    wire [3:0] corrected = subtract ? raw[3:0] + radix : raw[3:0] - radix;
    wire [3:0] digit = next_carry ? corrected : raw[3:0];

    // 结果后的首个方向键从空白输入、个位开始操作。
    wire [6:0] position = showing_result ? UNITS : cursor;
    integer i;
    initial begin
        entry = 0;
        subtotal = 0;
        operand = 0;
        subtotal_neg = 0;
        pending = EQUAL;
        steps = 0;
        subtract = 0;
        swap = 0;
        carry = 0;
        cursor = UNITS;
        overflow = 0;
    end

    always @(posedge clk) begin
        if (clear) begin
            entry <= 0;
            cursor <= UNITS;
            overflow <= 0;
            pending <= EQUAL;
            steps <= 0;
        end else if (steps > 1) begin
            // 从个位开始，算出的数位从高端移回，七拍后恰好归位。
            subtotal <= {digit, subtotal[27:4]};
            operand <= {4'b0, operand[27:4]};
            carry <= next_carry;
            steps <= steps - 1'b1;
        end else if (steps == 1) begin
            // 最后一拍提交；大数减小数不会产生最终借位。
            overflow <= overflow | carry;
            subtotal_neg <= subtotal_neg && (subtotal != 0);
            cursor <= (pending == EQUAL) ? 7'b0 : UNITS;
            entry <= 0;
            steps <= 0;
        end else if (press[3]) begin
            pending <= marker;
            if (pending != EQUAL) begin
                operand <= entry;
                subtract <= unlike;
                swap <= unlike && smaller;
                subtotal_neg <= smaller ? operand_neg : subtotal_neg;
                carry <= 0;
                steps <= 8;
            end else begin
                if (!showing_result) begin
                    subtotal <= entry;
                    subtotal_neg <= 0;
                end
                entry <= 0;
                cursor <= (marker == EQUAL) ? 7'b0 : UNITS;
            end
        end else if (|press) begin
            if (showing_result)
                overflow <= 0;
            if (press[0])
                cursor <= {position[5:0], position[6]};
            else if (press[1])
                cursor <= {position[0], position[6:1]};
            else begin
                cursor <= position;
                for (i = 0; i < 7; i = i + 1) begin
                    if (position[i]) begin
                        if (press[2])
                            entry[4*i +: 4] <= (entry[4*i +: 4] == last_digit) ? 4'd0 : entry[4*i +: 4] + 4'd1;
                        else
                            entry[4*i +: 4] <= (entry[4*i +: 4] == 0) ? last_digit : entry[4*i +: 4] - 4'd1;
                    end
                end
            end
        end
    end
endmodule
