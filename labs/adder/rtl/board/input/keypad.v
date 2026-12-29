`timescale 1ns/1ps

module keypad #(
    parameter [19:0] DEBOUNCE_CYCLES = 20'd1000000
) (
    input  wire       clk, reset,
    input  wire       sw_clear,
    input  wire       inhibit,
    input  wire [4:0] buttons,
    output wire       clear, clear_held, any_key,
    output wire [4:0] press
);
    (* ASYNC_REG = "TRUE" *) reg [5:0] sync_meta, sync_data;
    reg [4:0] previous;
    reg [4:0] pulse;
    reg [19:0] count;
    reg locked;

    always @(posedge clk) begin
        if (reset) begin
            sync_meta <= 0;
            sync_data <= 0;
        end else begin
            sync_meta <= {sw_clear, buttons};
            sync_data <= sync_meta;
        end
    end

    wire [4:0] keys = sync_data[4:0];
    wire multiple = |(keys & (keys - 5'd1));
    wire switched = (previous != 0) && (previous != keys);
    assign clear_held = sync_data[5];
    assign any_key = |keys;
    assign clear = clear_held || inhibit;
    // 清空或换模式的同一拍也要屏蔽刚产生的脉冲。
    assign press = clear ? 5'b0 : pulse;

    always @(posedge clk) begin
        if (reset) begin
            previous <= 0;
            pulse <= 0;
            count <= 0;
            locked <= 0;
        end else begin
            previous <= keys;
            pulse <= 0;
            if (keys != 0 && (clear || multiple || switched)) begin
                // 组合键、未松开直接换键或清空时按键，均需等全部松开。
                locked <= 1;
                count <= 0;
            end else if (locked ? (keys == 0) : (keys != 0)) begin
                // 同一计数器交替测量稳定按下和稳定释放的时间。
                if (count == DEBOUNCE_CYCLES - 20'd1) begin
                    pulse <= keys;
                    locked <= ~locked;
                    count <= 0;
                end else begin
                    count <= count + 20'd1;
                end
            end else begin
                count <= 0;
            end
        end
    end
endmodule
