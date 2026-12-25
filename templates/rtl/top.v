`timescale 1ns/1ps

module top (
    input  wire CLK,
    input  wire SW0,
    output wire LED0
);
    // 两级触发器同步异步拨码输入，不做机械消抖。
    (* ASYNC_REG = "TRUE" *) reg [1:0] sw_sync;
    initial sw_sync = 2'b00;

    always @(posedge CLK) begin
        sw_sync <= {sw_sync[0], SW0};
    end

    assign LED0 = sw_sync[1];
endmodule
