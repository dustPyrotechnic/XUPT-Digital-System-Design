`timescale 1ns/1ps

module top #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000,
    parameter [16:0] SCAN_CYCLES = 17'd100000,
    parameter [26:0] WINDOW_CYCLES = 27'd100000000
) (
    input  wire       CLK, CPU_RESETN, SW0, SW15, SW14, SW13, SW10, SW9,
    input  wire       BTNL, BTNR, BTNU, BTNC, BTND,
    input  wire       PS2_CLK, PS2_DATA,
    output wire [3:0] VGA_R, VGA_G, VGA_B,
    output wire       VGA_HS, VGA_VS,
    output wire [15:0] LED,
    output wire [7:0] SSEG_AN, SSEG_CA
);
    wire reset;
    reset_control #(.RELEASE_CYCLES(DEBOUNCE_CYCLES)) reset_inst (
        .clk(CLK), .cpu_reset_n(CPU_RESETN), .reset(reset)
    );

    wire clear, clear_held, decimal_mode, mode_changed;
    wire any_key, booting, next_frame;
    wire [15:0] boot_led;
    wire [31:0] boot_symbols;
    wire [4:0] buttons;
    wire [3:0] marker, pending;
    wire overflow, negative, divide_by_zero, busy;
    wire [27:0] digits;
    wire [6:0] cursor, point;
    wire [35:0] subtotal;
    wire commit_result, trace_valid, launch;
    wire [3:0] active_op;
    wire [63:0] trace_data;

    wire [7:0] raw_key;
    reg [7:0] key;
    reg invert_mode, key_reset, confirm;
    reg [3:0] key_op;
    wire switch_mode, num_lock;
    ps2_keyboard keyboard (
        .clk(CLK), .reset(reset), .ps2_clk(PS2_CLK), .ps2_data(PS2_DATA), .key(raw_key), .num_lock(num_lock)
    );
    // 键盘事件延后一拍，唤醒时也能把首个数字送入计算器。
    always @(posedge CLK) begin
        if (reset) begin
            key <= 0;
            invert_mode <= 0;
            key_reset <= 0;
            confirm <= 0;
            key_op <= 0;
        end else begin
            key <= raw_key;
            key_reset <= raw_key == 8'h1b || raw_key == 8'h09;
            key_op <= raw_key == "+" ? 4'd1 : raw_key == "-" ? 4'd2 :
                      raw_key == "*" ? 4'd4 : raw_key == "/" ? 4'd8 : 4'd0;
            confirm <= raw_key == "+" || raw_key == "-" || raw_key == "*" ||
                       raw_key == "/" || raw_key == 8'h0d;
            if (mode_changed)
                invert_mode <= 0;
            else if (key == 8'h09 && !clear_held)
                invert_mode <= !invert_mode;
        end
    end
    assign decimal_mode = switch_mode ^ invert_mode;
    wire [4:0] press = key == 0 ? buttons : {1'b0, confirm, 3'b0};
    wire [3:0] operation = confirm ? key_op : marker;

    keypad #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES)) keypad_inst (
        .clk(CLK), .reset(reset), .sw_clear(SW0), .inhibit(mode_changed || booting || key_reset),
        .buttons({BTND, BTNC, BTNU, BTNR, BTNL}), .clear(clear), .clear_held(clear_held),
        .any_key(any_key), .press(buttons)
    );
    // 跳过动画的按键在抑制期内锁定，稳定松开后才允许输入数字。
    startup startup_inst (
        .clk(CLK), .reset(reset), .next_frame(next_frame), .skip(any_key || (|raw_key)), .active(booting),
        .led(boot_led), .symbols(boot_symbols)
    );
    switch_control #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES), .WINDOW_CYCLES(WINDOW_CYCLES)) switches_inst (
        .clk(CLK), .reset(reset), .sw_mode(SW15), .sw_plus(SW14), .sw_minus(SW13),
        .sw_multiply(SW10), .sw_divide(SW9),
        .clear(clear), .center(press[3] && !busy), .decimal_mode(switch_mode),
        .mode_changed(mode_changed), .marker(marker)
    );

    calculator core (
        .clk(CLK), .reset(reset), .clear(clear), .decimal_mode(decimal_mode), .press(press), .marker(operation),
        .edit_key(key), .subtotal(subtotal), .commit_result(commit_result),
        .launch(launch), .active_op(active_op),
        .trace_valid(trace_valid), .trace_data(trace_data),
        .digits(digits), .negative(negative), .cursor(cursor), .point(point),
        .pending(pending), .overflow(overflow), .divide_by_zero(divide_by_zero), .busy(busy)
    );
    // 加减：LED14/13 标记，LED12/11 待算；乘除：LED10/9 标记，LED7/6 待算。
    wire [3:0] stored = clear ? 4'b0 : pending;
    assign LED = reset ? 16'b0 : booting ? boot_led :
        {1'b0, marker[0], marker[1], stored[0], stored[1], marker[2], marker[3],
         overflow, stored[2], stored[3], divide_by_zero, 4'b0, clear_held};

    wire [31:0] symbols;
    // 在前导零和符号译码前分隔计算器的结果选择器，整组信号保持同拍。
    reg [27:0] panel_digits;
    reg [6:0] edit_cursor, panel_point;
    reg panel_negative;
    always @(posedge CLK) begin
        if (reset) begin
            panel_digits <= 0;
            edit_cursor <= 0;
            panel_point <= 0;
            panel_negative <= 0;
        end else begin
            panel_digits <= digits;
            edit_cursor <= clear ? 7'b0 : cursor;
            panel_point <= point;
            panel_negative <= negative;
        end
    end
    wire [6:0] visible;
    assign visible[0] = 1'b1;
    assign symbols[3:0] = panel_digits[3:0];
    assign symbols[31:28] = (panel_negative && visible[6]) ? 4'ha : 4'hf;
    genvar i;
    generate
        // 仅在最高可见数字左边的第一个空位显示负号。
        for (i = 1; i < 7; i = i + 1) begin : display_digit
            // 小数点所在位及其右侧都要保留零，例如 -0.0625。
            assign visible[i] = (|panel_digits[27:4*i]) || (|edit_cursor[6:i]) || (|panel_point[6:i]);
            wire [3:0] prefix = (panel_negative && visible[i-1]) ? 4'ha : 4'hf;
            assign symbols[4*i +: 4] = visible[i] ? panel_digits[4*i +: 4] : prefix;
        end
    endgenerate
    wire [9:0] x, y;
    wire [11:0] rgb;
    wire frame_start;
    vga_scan scan (
        .clk(CLK), .reset(reset), .rgb(rgb), .x(x), .y(y), .frame_start(frame_start),
        .red(VGA_R), .green(VGA_G), .blue(VGA_B), .hsync(VGA_HS), .vsync(VGA_VS)
    );
    calc_screen screen (
        .clk(CLK), .reset(reset), .clear(clear), .decimal_mode(decimal_mode), .num_lock(num_lock),
        .key(key), .press(press),
        .digits(digits), .point(point), .negative(negative), .cursor(cursor),
        .marker(marker), .pending(pending), .overflow(overflow), .divide_by_zero(divide_by_zero),
        .busy(busy), .subtotal(subtotal), .commit_result(commit_result),
        .launch(launch), .active_op(active_op),
        .trace_valid(trace_valid), .trace_data(trace_data),
        .x(x), .y(y), .frame_start(frame_start), .rgb(rgb)
    );

    digit_display #(.SCAN_CYCLES(SCAN_CYCLES)) display_inst (
        .clk(CLK), .reset(reset), .booting(booting), .next_frame(next_frame),
        .symbols(booting ? boot_symbols : symbols),
        .cursor({1'b0, edit_cursor}), .point({1'b0, panel_point}), .an(SSEG_AN), .ca(SSEG_CA)
    );
endmodule
