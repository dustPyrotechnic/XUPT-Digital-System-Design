`timescale 1ns/1ps

module top #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000,
    parameter [16:0] SCAN_CYCLES = 17'd100000,
    parameter [26:0] WINDOW_CYCLES = 27'd100000000
) (
    input  wire       CLK, SW0, SW15, SW14, SW13,
    input  wire       BTNL, BTNR, BTNU, BTNC, BTND,
    output wire [15:0] LED,
    output wire [7:0] SSEG_AN, SSEG_CA
);
    wire clear, clear_held, decimal_mode, mode_changed;
    wire any_key, booting, next_frame;
    wire [15:0] boot_led;
    wire [31:0] boot_symbols;
    wire [4:0] press;
    wire [1:0] marker, pending;
    wire overflow, negative;
    wire [27:0] digits;
    wire [6:0] cursor;

    keypad #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES)) keypad_inst (
        .clk(CLK), .sw_clear(SW0), .inhibit(mode_changed || booting),
        .buttons({BTND, BTNC, BTNU, BTNR, BTNL}), .clear(clear), .clear_held(clear_held),
        .any_key(any_key), .press(press)
    );
    // 跳过动画的按键在抑制期内锁定，稳定松开后才允许输入数字。
    startup startup_inst (
        .clk(CLK), .next_frame(next_frame), .skip(any_key), .active(booting),
        .led(boot_led), .symbols(boot_symbols)
    );
    switch_control #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES), .WINDOW_CYCLES(WINDOW_CYCLES)) switches_inst (
        .clk(CLK), .sw_mode(SW15), .sw_plus(SW14), .sw_minus(SW13),
        .clear(clear), .center(press[3]), .decimal_mode(decimal_mode),
        .mode_changed(mode_changed), .marker(marker)
    );

    calculator core (
        .clk(CLK), .clear(clear), .decimal_mode(decimal_mode), .press(press), .marker(marker),
        .digits(digits), .negative(negative), .cursor(cursor),
        .pending(pending), .overflow(overflow)
    );
    // LED14/13 是下一次中键的符号；LED12/11 是已确认、等待下一项的加/减。
    wire [1:0] stored = clear ? 2'b00 : pending;
    assign LED = booting ? boot_led :
        {1'b0, marker[0], marker[1], stored[0], stored[1], 2'b0, overflow, 7'b0, clear_held};

    wire [31:0] symbols;
    wire [6:0] edit_cursor = clear ? 7'b0 : cursor;
    wire [6:0] visible;
    assign visible[0] = 1'b1;
    assign symbols[3:0] = digits[3:0];
    assign symbols[31:28] = (negative && visible[6]) ? 4'ha : 4'hf;
    genvar i;
    generate
        // 仅在最高可见数字左边的第一个空位显示负号。
        for (i = 1; i < 7; i = i + 1) begin : display_digit
            assign visible[i] = (|digits[27:4*i]) || (|edit_cursor[6:i]);
            wire [3:0] prefix = (negative && visible[i-1]) ? 4'ha : 4'hf;
            assign symbols[4*i +: 4] = visible[i] ? digits[4*i +: 4] : prefix;
        end
    endgenerate
    digit_display #(.SCAN_CYCLES(SCAN_CYCLES)) display_inst (
        .clk(CLK), .booting(booting), .next_frame(next_frame),
        .symbols(booting ? boot_symbols : symbols),
        .cursor({1'b0, edit_cursor}), .an(SSEG_AN), .ca(SSEG_CA)
    );
endmodule
