`timescale 1ns/1ps

module adxl362 (
    input  wire clk, tick, miso,
    output reg  cs_n, sclk,
    output wire mosi,
    output reg  ready,
    output reg signed [7:0] x, y, z
);
    localparam [1:0] PROBE = 0, POWER = 1, SAMPLE = 2;
    reg [1:0] phase;
    reg [2:0] settle;
    reg [4:0] divider;
    reg [5:0] bits_left;
    reg [23:0] tx, rx;
    (* ASYNC_REG = "TRUE" *) reg [1:0] miso_sync;
    assign mosi = tx[23];

    initial begin
        cs_n = 1;
        sclk = 0;
        ready = 0;
        x = 0;
        y = 0;
        z = 0;
        phase = PROBE;
        settle = 0;
        tx = 0;
    end

    always @(posedge clk) begin
        miso_sync <= {miso_sync[0], miso};
        if (cs_n) begin
            if (tick) begin
                if (settle != 0) begin
                    settle <= settle - 1'b1;
                end else begin
                    cs_n <= 0;
                    divider <= 0;
                    bits_left <= (phase == POWER) ? 6'd24 : 6'd40;
                    if (phase == POWER)
                        tx <= 24'h0a2d02;  // POWER_CTL: measurement mode
                    else
                        tx <= (phase == PROBE) ? 24'h0b0000 : 24'h0b0800;
                end
            end
        end else if (divider != 5'd19) begin
            divider <= divider + 1'b1;
        end else begin
            // 2.5 MHz mode 0, with a half-period of CS setup and hold.
            divider <= 0;
            if (bits_left == 0) begin
                cs_n <= 1;
                if (phase == PROBE) begin
                    if (rx == 24'had1df2) phase <= POWER;
                end else if (phase == POWER) begin
                    phase <= SAMPLE;
                    settle <= 4;
                end else begin
                    {x, y, z} <= rx;
                    ready <= 1;
                end
            end else if (!sclk) begin
                sclk <= 1;
                rx <= {rx[22:0], miso_sync[1]};
            end else begin
                sclk <= 0;
                tx <= {tx[22:0], 1'b0};
                bits_left <= bits_left - 1'b1;
            end
        end
    end
endmodule
