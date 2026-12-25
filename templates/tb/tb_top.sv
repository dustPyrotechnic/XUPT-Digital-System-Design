`timescale 1ns/1ps

module tb_top;
    reg CLK = 1'b0;
    reg SW0 = 1'b0;
    wire LED0;

    top dut (.CLK(CLK), .SW0(SW0), .LED0(LED0));
    always #5 CLK = ~CLK;

    task automatic check_led(input bit expected);
        #1;  // 等待本拍的非阻塞赋值生效
        if (LED0 !== expected)
            $fatal(1, "FAIL at %0t: SW0=%b LED0=%b expected=%b", $time, SW0, LED0, expected);
    endtask

    task automatic check_transition(input bit level);
        SW0 = level;
        check_led(~level);
        @(posedge CLK);
        check_led(~level);
        @(negedge CLK);
        check_led(~level);
        @(posedge CLK);
        check_led(level);
        @(posedge CLK);
        check_led(level);
    endtask

    initial begin
        $dumpfile("build/tb_top.vcd");
        $dumpvars(0, tb_top);
        repeat (2) @(posedge CLK);
        check_led(1'b0);
        check_transition(1'b1);
        check_transition(1'b0);
        $display("PASS: LED0 follows both SW0 transitions on the second rising clock edge");
        $finish;
    end
endmodule
