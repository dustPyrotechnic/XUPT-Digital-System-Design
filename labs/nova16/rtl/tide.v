`timescale 1ns/1ps

module tide (
    input  wire        clk,
    input  wire        tick,
    input  wire        enter,
    input  wire [2:0]  speed,
    input  wire [1:0]  hit,
    input  wire [15:0] pluck,
    output wire [63:0] lights,
    output wire [63:0] digits,
    output wire [23:0] rgb
);
    // 达朗贝尔分解：每步两列行波各走一格，位移为两者之和。
    // 每列为有符号 Q1.10，向零衰减；不会留下负数移位的 -1 残量。
    function signed [10:0] damp;
        input signed [10:0] x;
        begin
            if (x < 0) damp = x - (x >>> 4);
            else       damp = x + ((-x) >>> 4);
        end
    endfunction

    function signed [10:0] packet;
        input [3:0] pos;
        begin
            case (pos)
                0: packet = 11'sd544;
                1: packet = 11'sd960;
                2: packet = 11'sd640;
                3: packet = 11'sd288;
                default: packet = 0;
            endcase
        end
    endfunction

    reg [2:0] phase;
    reg [4:0] idle;
    reg [1:0] phrase;
    initial begin
        phase = 0;
        idle = 0;
        phrase = 0;
    end
    wire advance = phase >= 3'd7 - speed;  // 每格 70 / 60 / 50 / 40 / 30 ms
    wire [15:0] strike = pluck | {hit[1], 14'b0, hit[0]};
    wire launch = idle >= 20 && strike == 0;
    wire signed [10:0] pulse = packet({2'b00, idle[1:0]});

    always @(posedge clk) begin
        if (tick) begin
            if (enter || advance) phase <= 0;
            else phase <= phase + 1'b1;

            // 手动演奏优先；静置后轮流双端同相、单端、双端反相、单端。
            if (enter || |strike) begin
                idle <= 0;
                phrase <= 0;
            end else if (advance) begin
                if (idle == 23) begin
                    idle <= 0;
                    phrase <= phrase + 1'b1;
                end else idle <= idle + 1'b1;
            end
        end
    end

    // 两端固定在最外采样点之外半格；反射换向并反相，不首尾相连。
    wire signed [10:0] left [0:16];
    wire signed [10:0] right [0:16];
    assign left[0] = -right[0];
    assign right[16] = -left[16];

    wire [63:0] crest, trough;
    genvar i;
    generate
        for (i = 0; i < 16; i = i + 1) begin : point
            reg signed [10:0] l, r, incoming_l, incoming_r;
            reg [3:0] tail, amplitude;
            initial begin
                l = 0;
                r = 0;
                tail = 0;
            end
            assign left[i+1] = l;
            assign right[i] = r;

            // 邻点在两个采样脉冲之间保持不变，预先算好反射和衰减。
            always @(posedge clk) begin
                incoming_l <= damp(left[i]);
                incoming_r <= damp(right[i+1]);
            end

            always @(posedge clk) begin
                if (tick) begin
                    // 拨弦直接指定局部位移，内点均分成两列，端点向内发射。
                    // 每列峰值不超过 960；同相叠加也在 12 位有符号范围内。
                    if (strike[i]) begin
                        l <= (i == 0) ? 11'sd960 : (i == 15) ? 0 : 11'sd480;
                        r <= (i == 15) ? 11'sd960 : (i == 0) ? 0 : 11'sd480;
                    end else if (enter) begin
                        l <= (|strike) ? 0 : -packet(i);
                        r <= (|strike) ? 0 : packet(15-i);
                    end else if (advance) begin
                        if (i == 0 && launch && phrase != 1)
                            l <= phrase == 2 ? -pulse : pulse;
                        else l <= incoming_l;
                        if (i == 15 && launch && phrase != 3)
                            r <= phrase == 1 ? -pulse : pulse;
                        else r <= incoming_r;
                    end
                end
            end

            // 把有符号求和、绝对值、亮度映射分开，避免颜色树占满 10 ns。
            reg signed [11:0] displacement;
            reg [11:0] magnitude;
            reg positive, negative;
            always @(posedge clk) begin
                displacement <= l + r;
                magnitude <= displacement < 0 ? -displacement : displacement;
                positive <= displacement > 0;
                negative <= displacement < 0;
            end
            // 小振幅用双倍增益，保留反射；峰后每 10 ms 衰减一级。
            wire [3:0] level = magnitude < 256 ? {1'b0, magnitude[7:5]} :
                               magnitude >= 704 ? 4'd15 : 4'd4 + magnitude[9:6];
            wire [3:0] glow = amplitude > tail ? amplitude : tail;
            always @(posedge clk) begin
                amplitude <= level;
                if (tick) begin
                    if (enter || glow == 0) tail <= 0;
                    else tail <= glow - 1'b1;
                end
            end
            assign lights[4*i+:4] = glow;
            reg [3:0] hi, lo;
            always @(posedge clk) begin
                hi <= positive ? level : 0;
                lo <= negative ? level : 0;
            end
            assign crest[4*i+:4] = hi;
            assign trough[4*i+:4] = lo;
        end
    endgenerate

    function [3:0] peak;
        input [3:0] a, b;
        begin
            peak = a > b ? a : b;
        end
    endfunction

    // 每位数码管取相邻两点的上下包络：G 为平衡线，波峰向上、波谷向下。
    reg [31:0] upper, lower;
    genvar j;
    generate
        for (j = 0; j < 8; j = j + 1) begin : column
            wire [3:0] up = peak(crest[8*j+:4], crest[8*j+4+:4]);
            wire [3:0] dn = peak(trough[8*j+:4], trough[8*j+4+:4]);
            always @(posedge clk) begin
                upper[4*j+:4] <= up;
                lower[4*j+:4] <= dn;
            end
            // DP G F E D C B A
            assign digits[8*j+:8] = {up >= 13 || dn >= 13, up < 10 && dn < 10,
                                     up >= 2, dn >= 2, dn >= 5, dn >= 2, up >= 2, up >= 5};
        end
    endgenerate

    // 每半边独立混色：正相琥珀、负相冰蓝，两相并存时趋白。
    function [11:0] tint;
        input [15:0] pos, neg;
        reg [3:0] hot, cold;
        begin
            hot = peak(peak(pos[15:12], pos[11:8]), peak(pos[7:4], pos[3:0]));
            cold = peak(peak(neg[15:12], neg[11:8]), peak(neg[7:4], neg[3:0]));
            tint = {hot, (hot >> 1) + (cold >> 1), cold};
        end
    endfunction
    assign rgb = {tint(upper[31:16], lower[31:16]), tint(upper[15:0], lower[15:0])};
endmodule
