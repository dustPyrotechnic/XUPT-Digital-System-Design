`timescale 1ns/1ps
module tb_link;
    reg clk = 0;
    reg [15:0] sw = 16'h0420;
    reg [4:0] btn = 0;
    wire tx, cs_n, sclk;
    reg miso = 0;
    integer transfers = 0;
    integer clocks;
    reg [23:0] response;
    // Every burst supplies different axes. Sending a newer reading than the
    // one used by the physics would mismatch H/Y on every subsequent frame.
    always @(negedge cs_n) begin
        transfers = transfers + 1;
        clocks = 0;
        response = transfers == 1 ? 24'had1df2 : transfers % 2 ? 24'h07fd3e : 24'hfb043e;
    end
    always @(negedge sclk) if (!cs_n) begin
        clocks = clocks + 1;
        if (clocks >= 16 && clocks < 40) miso <= #30 response[39-clocks];
    end
    always #5 clk = ~clk;
    top #(.FRAME_CYCLES(20'd5000), .BIT_CYCLES(10'd6)) board (
        .CLK(clk), .SW(sw), .BTN(btn), .ACL_MISO(miso), .ACL_CSN(cs_n), .ACL_SCLK(sclk),
        .UART_RXD_OUT(tx));
    byte unsigned packet [0:34];
    integer i, j;
    reg [7:0] check;
    task automatic receive;
        begin
            check = 0;
            for (i=0; i<35; i=i+1) begin
                @(negedge tx);
                repeat (3) @(negedge clk);
                if (tx !== 0) $fatal(1, "start");
                for (j=0; j<8; j=j+1) begin
                    repeat (6) @(negedge clk);
                    packet[i][j] = tx;
                end
                repeat (6) @(negedge clk);
                if (tx !== 1) $fatal(1, "stop");
                if (i >= 4) check = check ^ packet[i];
            end
            if ({packet[0],packet[1],packet[2],packet[3],packet[4]} !== 40'h4e56313601 || check !== 0)
                $fatal(1, "packet framing / checksum");
        end
    endtask
    initial begin
        receive();
        if ({packet[6],packet[5]} !== 16'd1 || packet[7] !== 8'h58 || {packet[9],packet[8]} !== sw)
            $fatal(1, "boot metadata");
        if ({packet[30],packet[29],packet[28],packet[27],packet[26],packet[25],packet[24],packet[23]} !== 64'h545c3e7740067d00)
            $fatal(1, "display order");
        if (packet[15][3:0] == 0 || packet[22][7:4] == 0) $fatal(1, "light order");
        btn = 5'b10000;
        receive();
        if (packet[7] !== 8'h58) $fatal(1, "bounce leaked");
        receive();
        if (packet[7] !== 8'h19 || packet[10][4:0] !== btn || packet[11] !== 30)
            $fatal(1, "manual mode not reflected in telemetry");
        btn = 0;
        repeat (5) receive();
        if (!packet[7][7]) $fatal(1, "missing IMU sample");
        btn = 5'b01001;
        repeat (2) receive();
        if (packet[7][2:0] != 4) $fatal(1, "tilt shortcut");
        btn = 5'b00010;
        receive();
        repeat (4) begin
            receive();
            case ({packet[12],packet[13],packet[14]})
                24'h07fd3e: if ({packet[30],packet[29],packet[28],packet[27],packet[26],packet[25],packet[24],packet[23]}
                                 !== 64'h76003f076e403f4f) $fatal(1, "display out of sync with +X/-Y");
                24'hfb043e: if ({packet[30],packet[29],packet[28],packet[27],packet[26],packet[25],packet[24],packet[23]}
                                 !== 64'h76403f6d6e003f66) $fatal(1, "display out of sync with -X/+Y");
                default: $fatal(1, "invalid IMU packet");
            endcase
        end
        $display("PASS: UART framing, sequence, debounce, LED mapping, changing SPI axes match displayed digits");
        $finish;
    end
    initial #900000 $fatal(1, "serial timeout");
endmodule
