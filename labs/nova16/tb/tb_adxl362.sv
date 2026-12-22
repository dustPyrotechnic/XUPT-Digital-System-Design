`timescale 1ns/1ps

module tb_adxl362;
    reg clk = 0, tick = 0, miso = 1'bz;
    wire cs_n, sclk, mosi, ready;
    wire signed [7:0] x, y, z;
    adxl362 dut (.clk(clk), .tick(tick), .miso(miso), .cs_n(cs_n), .sclk(sclk),
                 .mosi(mosi), .ready(ready), .x(x), .y(y), .z(z));
    always #5 clk = ~clk;

    // Accelerate the 100 Hz tick, leaving room for a 40-bit burst even at 1 MHz.
    always begin
        repeat (4499) @(negedge clk);
        tick = 1;
        @(negedge clk);
        tick = 0;
    end

    time last_edge, last_mosi;
    integer bits;
    reg [39:0] received;
    reg [23:0] reply;
    reg [24:0] expected = 0;
    always @(negedge clk) begin
        if ({ready, x, y, z} !== expected)
            $fatal(1, "stale or partial sample: ready=%b xyz=(%0d,%0d,%0d)", ready, x, y, z);
    end

    always @(negedge cs_n) begin
        if (!tick || sclk !== 0) $fatal(1, "unexpected CS assertion");
        bits = 0;
        received = 0;
        last_edge = $time;
    end
    always @(mosi) begin
        if (sclk) $fatal(1, "MOSI changed during clock high");
        last_mosi = $time;
    end
    always @(sclk) if ($time > 0) begin
        if (cs_n !== 0 || $time - last_edge < 100 || $time - last_edge > 500)
            $fatal(1, "invalid CS or SCLK half-period: %0t", $time - last_edge);
        last_edge = $time;
        if (sclk) begin
            if ($time - last_mosi < 10) $fatal(1, "MOSI setup time");
            received = {received[38:0], mosi};
            bits = bits + 1;
        end else if (bits >= 16 && bits < 40) begin
            // ADXL362 changes data after falling edges, MSB first.
            miso <= #30 reply[39-bits];
        end
    end
    always @(posedge cs_n) if ($time > 0) begin
        if (sclk !== 0 || $time - last_edge < 10) $fatal(1, "CS released too early");
        miso = 1'bz;
    end

    task automatic transfer(input [39:0] request, input [23:0] response,
                            input integer count);
        begin
            reply = response;
            @(posedge tick);
            @(negedge cs_n);
            @(posedge cs_n);
            if (bits != count || received !== request)
                $fatal(1, "expected %0d'h%h, got %0d'h%h", count, request, bits, received);
        end
    endtask

    initial begin
        #1;
        if ({cs_n, sclk} !== 2'b10) $fatal(1, "not idle at power-up");
        // Floating input, then one bad byte at a time: only ID reads allowed.
        transfer(40'h0b00000000, 24'hzzzzzz, 40);
        transfer(40'h0b00000000, 24'hac1df2, 40);
        transfer(40'h0b00000000, 24'had1cf2, 40);
        transfer(40'h0b00000000, 24'had1df3, 40);
        transfer(40'h0b00000000, 24'had1df2, 40);
        transfer(40'h00000a2d02, 24'hzzzzzz, 24);
        repeat (4) begin
            @(negedge tick);
            if (cs_n !== 1) $fatal(1, "measurement started before settling");
        end
        transfer(40'h0b08000000, 24'h807fff, 40);
        expected = {1'b1, 24'h807fff};
        #1;
        if (x !== -128 || y !== 127 || z !== -1) $fatal(1, "signed sample limits");
        transfer(40'h0b08000000, 24'h01bd00, 40);
        expected = {1'b1, 24'h01bd00};
        #1;
        if (x !== 1 || y !== -67 || z !== 0) $fatal(1, "second sample");
        @(negedge clk);
        $display("PASS: ADXL362 mode 0, ID gating, power control, settling and signed bursts");
        $finish;
    end

    initial #560000 $fatal(1, "missing SPI transaction");
endmodule
