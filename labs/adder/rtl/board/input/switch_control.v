`timescale 1ns/1ps

module switch_control #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000,
    parameter [26:0] WINDOW_CYCLES = 27'd100000000
)(
    input wire clk, reset,
    input wire sw_mode,
    input wire sw_plus,
    input wire sw_minus,
    input wire sw_multiply,
    input wire sw_divide,
    input wire clear,
    input wire center,
    output wire decimal_mode,
    output reg mode_changed,
    output reg [3:0] marker
);
    localparam MODE = 4;
    (* ASYNC_REG = "TRUE" *) reg [MODE:0] meta, synced;
    reg [2:0] discard;
    wire [MODE:0] changed;
    reg [26:0] remaining;

    always @(posedge clk) begin
        if (reset) begin
            meta <= 0;
            synced <= 0;
            discard <= 3'b111;
            mode_changed <= 0;
        end else begin
            meta <= {sw_mode, sw_divide, sw_multiply, sw_minus, sw_plus};
            synced <= meta;
            // 重启后先等两拍同步并采一次初值；清零或换模式后丢弃同步链内的旧样本。
            discard <= clear ? 3'b011 : (discard >> 1);
            mode_changed <= changed[MODE];
        end
    end

    genvar i;
    generate
        for (i = 0; i <= MODE; i = i + 1) begin : debounce
            reg level;
            reg [19:0] count;
            wire baseline = (i != MODE) && (clear || |discard);
            if (i == MODE) begin : mode_output
                assign decimal_mode = level;
            end
            assign changed[i] = !baseline && synced[i] != level &&
                                count == DEBOUNCE_CYCLES - 1'b1;

            always @(posedge clk) begin
                if (reset) begin
                    level <= 0;
                    count <= 0;
                end else if (baseline || changed[i]) begin
                    level <= synced[i];
                    count <= 0;
                end else if (synced[i] == level)
                    count <= 0;
                else
                    count <= count + 1'b1;
            end
        end
    endgenerate

    always @(posedge clk) begin
        if (reset || clear || changed[MODE]) begin
            marker <= 0;
            remaining <= 0;
        end else if (|changed[3:0]) begin
            // 同拍按加、减、乘、除取一个；中键本拍消费旧值，新事件留给下一次。
            marker <= changed[0] ? 4'b0001 :
                      changed[1] ? 4'b0010 :
                      changed[2] ? 4'b0100 : 4'b1000;
            remaining <= WINDOW_CYCLES;
        end else if (center || remaining == 1) begin
            marker <= 0;
            remaining <= 0;
        end else if (remaining != 0)
            remaining <= remaining - 1'b1;
    end
endmodule
