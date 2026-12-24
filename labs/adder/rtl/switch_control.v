`timescale 1ns/1ps

module switch_control #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000,
    parameter [26:0] WINDOW_CYCLES = 27'd100000000
)(
    input wire clk,
    input wire sw_mode,
    input wire sw_plus,
    input wire sw_minus,
    input wire clear,
    input wire center,
    output wire decimal_mode,
    output reg mode_changed,
    output reg [1:0] marker
);
    (* ASYNC_REG = "TRUE" *) reg [2:0] meta, synced;
    reg [2:0] discard;
    wire [2:0] changed;
    reg [26:0] remaining;

    initial begin
        meta = 0;
        synced = 0;
        discard = 3'b111;
        mode_changed = 0;
        marker = 0;
        remaining = 0;
    end

    always @(posedge clk) begin
        meta <= {sw_mode, sw_minus, sw_plus};
        synced <= meta;
        // 上电先等两拍同步并采一次初值；清零或换模式后丢弃同步链内的旧样本。
        discard <= clear ? 3'b011 : (discard >> 1);
        mode_changed <= changed[2];
    end

    genvar i;
    generate
        for (i = 0; i < 3; i = i + 1) begin : debounce
            reg level;
            reg [19:0] count;
            wire baseline = (i != 2) && (clear || |discard);
            if (i == 2) begin : mode_output
                assign decimal_mode = level;
            end
            assign changed[i] = !baseline && synced[i] != level &&
                                count == DEBOUNCE_CYCLES - 1'b1;

            initial begin
                level = 0;
                count = 0;
            end

            always @(posedge clk) begin
                if (baseline || changed[i]) begin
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
        if (clear || changed[2]) begin
            marker <= 0;
            remaining <= 0;
        end else if (changed[0] || changed[1]) begin
            // 同拍加号优先；中键本拍消费旧值，新事件留给下一次。
            marker <= changed[0] ? 2'b01 : 2'b10;
            remaining <= WINDOW_CYCLES;
        end else if (center || remaining == 1) begin
            marker <= 0;
            remaining <= 0;
        end else if (remaining != 0)
            remaining <= remaining - 1'b1;
    end
endmodule
