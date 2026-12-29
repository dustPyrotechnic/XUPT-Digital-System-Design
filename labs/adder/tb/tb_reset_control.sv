`timescale 1ns/1ps

module tb_reset_control;
    localparam integer N = 8;
    reg clk = 0, cpu_reset_n = 1;
    wire reset;
    reset_control #(.RELEASE_CYCLES(N)) dut (.*);
    always #5 clk = ~clk;

    task automatic check(input integer cycles, input bit expected);
        repeat (cycles) begin
            @(negedge clk);
            if (reset !== expected)
                $fatal(1, "%0t CPU_RESETN=%b reset=%b expected %b", $time, cpu_reset_n, reset, expected);
        end
    endtask

    initial begin
        // 即使上电没有按键，也要经过两级同步和完整的稳定窗口。
        check(2 + N - 1, 1);
        check(3, 0);
        cpu_reset_n = 0;
        #2;
        if (reset !== 0) $fatal(1, "asynchronous reset assertion");
        check(2, 0);
        check(2*N, 1);
        // 距离稳定释放仅差一拍时再次按下，原计数必须作废。
        cpu_reset_n = 1; check(N-1, 1);
        cpu_reset_n = 0; check(1, 1);
        cpu_reset_n = 1; check(2 + N - 1, 1);
        check(3*N, 0);
        // 单个采样周期的低电平也能触发一次完整复位。
        cpu_reset_n = 0; check(1, 0);
        cpu_reset_n = 1; check(1, 0);
        check(N, 1);
        check(1, 0);
        $display("PASS: power-on, synchronized assertion, held reset, release bounce and short pulse");
        $finish;
    end
endmodule
