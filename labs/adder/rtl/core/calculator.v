`timescale 1ns/1ps

module calculator (
    input  wire        clk,
    input  wire        reset,
    input  wire        clear,
    input  wire        decimal_mode,
    input  wire [4:0]  press,
    input  wire [3:0]  marker,
    input  wire [7:0]  edit_key,
    output wire [35:0] subtotal,
    output reg         launch,
    output reg  [3:0]  active_op,
    output wire        commit_result, trace_valid,
    output wire [63:0] trace_data,
    output wire [27:0] digits,
    output wire        negative,
    output wire [6:0]  point,
    output reg  [6:0]  cursor,
    output reg  [3:0]  pending,
    output reg         overflow, divide_by_zero, busy
);
    localparam [3:0] EQUAL = 0, DIV = 8;
    localparam [6:0] UNITS = 7'b0000001;

    reg [27:0] entry;
    wire showing_result = (cursor == 0);
    wire zero_divisor = pending == DIV && entry == 0;
    wire [55:0] leading;
    wire subtotal_neg, math_overflow, math_done;
    wire [27:0] rounded;
    wire [6:0] result_point;
    wire display_overflow, display_done;

    fixed_math arithmetic (
        .clk(clk), .reset(reset), .clear(clear), .decimal_mode(decimal_mode), .start(launch),
        .op(active_op), .entry(entry), .leading(leading), .negative(subtotal_neg),
        .overflow(math_overflow), .done(math_done),
        .trace_valid(trace_valid), .trace_data(trace_data)
    );
    result_display formatter (
        .clk(clk), .reset(reset), .clear(clear), .decimal_mode(decimal_mode), .start(math_done),
        .leading(leading), .digits(rounded), .point(result_point),
        .overflow(display_overflow), .done(display_done)
    );

    assign digits = showing_result ? rounded : entry;
    assign point = showing_result ? result_point : 7'b0;
    assign subtotal = {subtotal_neg && (rounded != 0), result_point, rounded};
    assign negative = showing_result && subtotal[35];
    assign commit_result = busy && display_done;

    // 结果后的首个方向键从空白输入、个位开始操作。
    wire [6:0] position = showing_result ? UNITS : cursor;
    wire [3:0] last_digit = decimal_mode ? 4'd9 : 4'd1;
    integer i;
    initial begin
        entry = 0;
        pending = EQUAL;
        cursor = UNITS;
        overflow = 0;
        divide_by_zero = 0;
        busy = 0;
        launch = 0;
        active_op = 0;
    end

    always @(posedge clk) begin
        launch <= 0;
        if (reset || clear) begin
            if (reset) active_op <= EQUAL;
            entry <= 0;
            cursor <= UNITS;
            overflow <= 0;
            divide_by_zero <= 0;
            pending <= EQUAL;
            busy <= 0;
        end else if (busy) begin
            // 计算期间保持原输入，直到数字和小数点可以同时提交。
            if (display_done) begin
                overflow <= overflow || math_overflow || display_overflow;
                cursor <= (pending == EQUAL) ? 7'b0 : UNITS;
                entry <= 0;
                busy <= 0;
            end
        end else if (edit_key == 8'h08 || (edit_key >= "0" && edit_key <= "9")) begin
            // 键盘按书写顺序追加，超过七位时不挤掉最高位。
            if (edit_key == 8'h08) begin
                entry <= {4'b0, entry[27:4]};
                cursor <= UNITS;
                divide_by_zero <= 0;
                if (showing_result) overflow <= 0;
            end else if ((decimal_mode || edit_key <= "1") && entry[27:24] == 0) begin
                entry <= {entry[23:0], edit_key[3:0]};
                cursor <= UNITS;
                divide_by_zero <= 0;
                if (showing_result) overflow <= 0;
            end
        end else if (press[3]) begin
            if (zero_divisor) begin
                // 暂不消费算式，允许直接改输除数。
                divide_by_zero <= 1;
            end else begin
                pending <= marker;
                if (showing_result)
                    cursor <= (marker == EQUAL) ? 7'b0 : UNITS;
                else begin
                    // 先锁存操作，再同时启动运算、历史和回放，避免把输入译码扇出到整条数据通路。
                    active_op <= pending;
                    launch <= 1;
                    busy <= 1;
                end
            end
        end else if (|press) begin
            divide_by_zero <= 0;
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
