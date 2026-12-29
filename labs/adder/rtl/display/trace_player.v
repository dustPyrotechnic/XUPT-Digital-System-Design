`timescale 1ns/1ps
`include "rtl/display/zh_labels.vh"

// 记录最近一次实际算术运算的逐位结果。回放只读快照，不改变 ALU 时钟或累计值。
module trace_player (
    input  wire        clk, reset, clear, frame_start,
    input  wire        start, commit_result, trace_valid,
    input  wire [3:0]  pending,
    input  wire [63:0] trace_data,
    input  wire [7:0]  key,
    output reg [287:0] title, detail
);
    reg [63:0] samples [0:15];
    reg [63:0] sample, captured;
    reg write_sample;
    reg [3:0] op, index, first, write_index;
    reg [4:0] frames;
    reg recording, playing, found;
    wire [3:0] last = op == 4 ? 4'd6 : 4'd15;
    wire valid = op != 0 && !recording;
    // 加减从最低小数位开始，乘除从最高整数位开始。自动回放跳过无效零位。
    wire significant = op == 4 ? (|captured) : op == 8 ? (|captured[35:32]) :
                       (|captured[13:0]) || write_index == 9;
    always @(posedge clk) begin
        // 样本 RAM 不清零；仅在完整录制提交后允许回放，提交当拍预读首步。
        if (reset) begin
            write_sample <= 0;
            captured <= 0;
            sample <= 0;
        end else begin
            write_sample <= trace_valid && !clear;
            if (trace_valid) captured <= trace_data;
            if (write_sample) samples[write_index] <= captured;
            if (recording && commit_result) sample <= samples[first];
            else if (valid) sample <= samples[index];
        end
    end

    always @(posedge clk) begin
        if (reset) begin
            op <= 0;
            recording <= 0;
            playing <= 0;
            index <= 0;
            write_index <= 0;
            found <= 0;
            first <= 0;
            frames <= 0;
        end else if (clear) begin
            op <= 0;
            recording <= 0;
            playing <= 0;
            index <= 0;
        end else if (start) begin
            op <= pending;
            recording <= 1;
            playing <= 0;
            write_index <= 0;
            found <= 0;
            first <= 0;
        end else if (recording) begin
            if (write_sample) begin
                write_index <= write_index + 1'b1;
                if (!found && significant) begin
                    first <= write_index;
                    found <= 1;
                end
            end
            if (commit_result) begin
                recording <= 0;
                playing <= first != last;
                index <= first;
                frames <= 0;
            end
        end else if (valid) begin
            if (key == 8'h11 || key == 8'h12) begin
                playing <= 0;
                if (key == 8'h11 && index != 0) index <= index - 1'b1;
                if (key == 8'h12 && index != last) index <= index + 1'b1;
            end else if (key == 8'h15 || key == " ") begin
                frames <= 0;
                if (key == 8'h15 || index == last) begin
                    index <= 0;
                    playing <= 1;
                end else
                    playing <= !playing;
            end else if (frame_start && playing) begin
                if (frames == 23) begin
                    index <= index + 1'b1;
                    playing <= index + 1'b1 != last;
                    frames <= 0;
                end else frames <= frames + 1'b1;
            end
        end
    end

    function [7:0] ascii;
        input [3:0] d;
        begin ascii = {4'h3, d}; end
    endfunction
    function [15:0] step_number;
        input [3:0] n;
        begin
            if (n >= 9) step_number = {"1", ascii(n - 4'd9)};
            else step_number = {"0", ascii(n + 1'b1)};
        end
    endfunction

    wire [63:0] low, high;
    genvar i;
    generate
        for (i = 0; i < 8; i = i + 1) begin : text
            assign low[8*i +: 8] = ascii(sample[4*i +: 4]);
            assign high[8*i +: 8] = ascii(sample[32+4*i +: 4]);
        end
    endgenerate
    wire [15:0] action = op == 4 ? `ZH_MUL : op == 8 ? `ZH_DIV :
                         sample[14] ? `ZH_SUB : `ZH_ADD;
    wire [23:0] status = playing ? `ZH_PLAY : index == last ? `ZH_DONE : `ZH_PAUSE;
    always @(posedge clk) begin
        if (reset) begin
            title <= 0;
            detail <= 0;
        end else if (frame_start) begin
            if (!valid) begin
                title <= {`ZH_TRACE, {32{" "}}};
                detail <= {`ZH_HINT, {18{" "}}};
            end else begin
                title <= {`ZH_LATEST, " #1 / ", action, {6{" "}}, `ZH_STEP, " ",
                          step_number(index), "/", step_number(last), {7{" "}}, status};
                case (op)
                    4: detail <= {`ZH_PRODUCT, {14{" "}}, high[63:8], ".", high[7:0], low};
                    8: detail <= {`ZH_QUOTIENT, " ", high[7:0], {20{" "}}, `ZH_REMAINDER, " ", low};
                    default: detail <= {"A ", ascii(sample[13:10]), "   B ", ascii(sample[9:6]),
                        "     ", `ZH_IN, " ", ascii({3'b0,sample[5]}),
                        "     ", `ZH_DIGIT, " ", ascii(sample[3:0]),
                        "     ", sample[14] ? `ZH_BORROW : `ZH_CARRY, " ", ascii({3'b0,sample[4]})};
                endcase
            end
        end
    end
endmodule
