`timescale 1ns/1ps

module telemetry #(
    parameter [9:0] BIT_CYCLES = 10'd868
) (
    input  wire clk, send,
    input  wire [239:0] payload,
    output reg  tx
);
    reg [9:0] divider;
    reg [3:0] bits_left;
    reg [5:0] bytes_left;
    reg [7:0] data, checksum;
    reg [263:0] pending;
    reg shift, idle;

    initial begin
        tx = 1;
        divider = 0;
        bits_left = 0;
        bytes_left = 0;
        shift = 0;
        idle = 1;
    end

    // A byte lasts ten bit periods. Shift one clock after consuming its
    // first bit to keep the divider decode off the 264-bit shift enable.
    always @(posedge clk) begin
        if (idle && send) begin
            pending <= {payload, "6", "1", "V"};
            idle <= 0;
        end else if (shift) pending <= {8'b0, pending[263:8]};
        if (divider == 1 && bits_left == 0 && bytes_left == 0) idle <= 1;
        shift <= 0;
        if (divider != 0) begin
            divider <= divider - 1'b1;
        end else if (bits_left != 0) begin
            // Eight data bits LSB first, then a stop bit shifted in from the left.
            tx <= data[0];
            data <= {1'b1, data[7:1]};
            bits_left <= bits_left - 1'b1;
            divider <= BIT_CYCLES - 1'b1;
        end else if (bytes_left != 0) begin
            tx <= 0;
            bits_left <= 9;
            divider <= BIT_CYCLES - 1'b1;
            bytes_left <= bytes_left - 1'b1;
            if (bytes_left == 1) begin
                data <= checksum;
            end else begin
                data <= pending[7:0];
                shift <= 1;
                // Counts 34..32 are V16, 31..2 are the payload.
                if (bytes_left <= 31)
                    checksum <= checksum ^ pending[7:0];
            end
        end else if (send) begin
            // Only accept a snapshot when idle, including the end of the last stop bit.
            tx <= 0;
            bits_left <= 9;
            divider <= BIT_CYCLES - 1'b1;
            data <= "N";
            bytes_left <= 34;
            checksum <= 0;
        end
    end
endmodule
