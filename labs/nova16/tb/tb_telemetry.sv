`timescale 1ns/1ps

module tb_telemetry;
    localparam integer BIT_CYCLES = 868;
    localparam integer FRAME_CYCLES = 35 * 10 * BIT_CYCLES;
    reg clk = 0, send = 0;
    reg [239:0] payload = 0;
    wire tx;
    telemetry dut (.clk(clk), .send(send), .payload(payload), .tx(tx));
    always #5 clk = ~clk;

    // Observe only the wire. Every bit must hold for exactly 868 clocks.
    task automatic receive_byte(input integer index, input [7:0] expected);
        reg [9:0] symbol;
        integer b;
        begin
            for (b = 0; b < 10; b = b + 1) begin
                @(negedge clk);
                symbol[b] = tx;
                repeat (BIT_CYCLES - 1) begin
                    @(negedge clk);
                    if (tx !== symbol[b])
                        $fatal(1, "TX changed inside byte %0d bit %0d at %0t", index, b, $time);
                end
            end
            if (symbol !== {1'b1, expected, 1'b0})
                $fatal(1, "byte %0d: expected 1_%h_0, got %b_%h_%b", index, expected,
                       symbol[9], symbol[8:1], symbol[0]);
        end
    endtask

    // Called on a falling edge; returns just before another frame may start.
    task automatic packet(input [239:0] snapshot, input inject_busy);
        reg [7:0] checksum;
        integer i;
        begin
            payload = snapshot;
            send = 1;
            fork
                begin
                    @(negedge clk);
                    send = 0;
                    payload = ~snapshot;
                    if (inject_busy) begin
                        // Try replacing the snapshot as the first payload byte starts,
                        // then again on the final clock of the checksum stop bit.
                        repeat (40 * BIT_CYCLES - 1) @(negedge clk);
                        send = 1;
                        @(negedge clk);
                        send = 0;
                        repeat (FRAME_CYCLES - 40 * BIT_CYCLES - 2) @(negedge clk);
                        send = 1;
                        @(negedge clk);
                        send = 0;
                    end
                end
                begin
                    receive_byte(0, "N");
                    receive_byte(1, "V");
                    receive_byte(2, "1");
                    receive_byte(3, "6");
                    checksum = 0;
                    for (i = 0; i < 30; i = i + 1) begin
                        receive_byte(i + 4, snapshot[8*i +: 8]);
                        checksum = checksum ^ snapshot[8*i +: 8];
                    end
                    receive_byte(34, checksum);
                end
            join
        end
    endtask

    initial begin
        @(negedge clk);
        if (tx !== 1) $fatal(1, "TX not idle at power-up");
        packet(240'h801c1b1a191817161514131211100f0e0d0c0b0a09080706050403020100, 1);
        packet(240'h0, 1); // no gap beyond the required stop bit
        repeat (1000000 - FRAME_CYCLES) begin
            @(negedge clk);
            if (tx !== 1) $fatal(1, "busy request was queued or TX did not return to idle");
        end
        packet({8'hff, {28{8'h55}}, 8'ha1}, 0);
        $display("PASS: telemetry 115200 8N1, NV16, snapshot, order, XOR, busy and consecutive frames");
        $finish;
    end
endmodule
