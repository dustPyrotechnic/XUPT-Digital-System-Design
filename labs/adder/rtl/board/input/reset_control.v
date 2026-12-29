`timescale 1ns/1ps

// C12 低有效。上电默认复位，释放必须连续稳定 10 ms（100 MHz）。
module reset_control #(
    parameter [19:0] RELEASE_CYCLES = 20'd1000000
) (
    input  wire clk, cpu_reset_n,
    output reg  reset
);
    (* ASYNC_REG = "TRUE" *) reg meta, released;
    reg [19:0] stable;

    initial begin
        meta = 0;
        released = 0;
        stable = 0;
        reset = 1;
    end

    always @(posedge clk) begin
        meta <= cpu_reset_n;
        released <= meta;
        if (!released) begin
            stable <= 0;
            reset <= 1;
        end else if (reset) begin
            if (stable == RELEASE_CYCLES - 1'b1)
                reset <= 0;
            else
                stable <= stable + 1'b1;
        end
    end
endmodule
