`timescale 1ns/1ps

module top #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000,
    parameter [16:0] SCAN_CYCLES = 17'd100000,
    parameter [26:0] WINDOW_CYCLES = 27'd100000000
) (
    input  wire       CLK, SW0, SW15, SW14, SW13,
    input  wire       BTNL, BTNR, BTNU, BTNC, BTND,
    output wire       LED0, LED8, LED11, LED12, LED13, LED14,
    output wire [7:0] SSEG_AN, SSEG_CA
);
    wire clear, decimal_mode, mode_changed;
    wire [4:0] press;
    wire [1:0] marker, decimal_pending;
    wire add_pending;
    wire [7:0] value;
    wire carry, overflow, negative;
    wire [27:0] digits;
    wire [6:0] cursor;

    keypad #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES)) keypad_inst (
        .clk(CLK), .sw_clear(SW0), .mode_changed(mode_changed),
        .buttons({BTND, BTNC, BTNU, BTNR, BTNL}), .clear(clear), .clear_held(LED0), .press(press)
    );
    switch_control #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES), .WINDOW_CYCLES(WINDOW_CYCLES)) switches_inst (
        .clk(CLK), .sw_mode(SW15), .sw_plus(SW14), .sw_minus(SW13),
        .clear(clear), .center(press[3]), .decimal_mode(decimal_mode),
        .mode_changed(mode_changed), .marker(marker)
    );
    assign {LED13, LED14} = marker;

    // 非当前模式保持复位，避免切换后接着计算旧算式。
    calculator core (
        .clk(CLK), .clear(clear || decimal_mode), .press(press[3:0]),
        .value(value), .carry(carry), .add_pending(add_pending)
    );
    decimal_calculator decimal_inst (
        .clk(CLK), .clear(clear || !decimal_mode), .press(press), .marker(marker),
        .digits(digits), .negative(negative), .cursor(cursor),
        .pending(decimal_pending), .overflow(overflow)
    );
    // LED14/13 是下一次中键的符号；LED12/11 是已确认、等待下一项的加/减。
    assign {LED11, LED12} = clear ? 2'b00 : (decimal_mode ? decimal_pending : {1'b0, add_pending});
    assign LED8 = decimal_mode ? overflow : carry;

    wire [31:0] binary_symbols, decimal_symbols;
    wire [6:0] edit_cursor = (decimal_mode && !clear) ? cursor : 7'b0;
    wire [6:0] visible;
    assign visible[0] = 1'b1;
    assign decimal_symbols[3:0] = digits[3:0];
    assign decimal_symbols[31:28] = (negative && visible[6]) ? 4'ha : 4'hf;
    genvar i;
    generate
        for (i = 0; i < 8; i = i + 1) begin : binary_digit
            assign binary_symbols[4*i +: 4] = {3'b0, value[i]};
        end
        // 仅在最高可见数字左边的第一个空位显示负号。
        for (i = 1; i < 7; i = i + 1) begin : decimal_digit
            assign visible[i] = (|digits[27:4*i]) || (|edit_cursor[6:i]);
            wire [3:0] prefix = (negative && visible[i-1]) ? 4'ha : 4'hf;
            assign decimal_symbols[4*i +: 4] = visible[i] ? digits[4*i +: 4] : prefix;
        end
    endgenerate
    digit_display #(.SCAN_CYCLES(SCAN_CYCLES)) display_inst (
        .clk(CLK), .symbols(decimal_mode ? decimal_symbols : binary_symbols),
        .cursor({1'b0, edit_cursor}), .an(SSEG_AN), .ca(SSEG_CA)
    );
endmodule
