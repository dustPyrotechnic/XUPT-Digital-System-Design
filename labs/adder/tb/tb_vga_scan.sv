`timescale 1ns/1ps

module tb_vga_scan;
    reg clk = 0;
    reg reset = 0;
    reg [11:0] rgb = 0;
    wire [9:0] x, y;
    wire frame_start, hsync, vsync;
    wire [3:0] red, green, blue;
    vga_scan scan (.*);
    always #5 clk = ~clk;

    reg [7:0] ascii;
    reg [2:0] row;
    wire [4:0] bits;
    pixel_font font (.*);

    string chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-*/=.:,><[]()!?#|_";
    reg [34:0] glyph [0:255];
    integer i, j, r;
    initial begin
        for (i = 0; i < 256; i = i + 1) begin
            ascii = i[7:0];
            for (r = 0; r < 8; r = r + 1) begin
                row = r[2:0];
                #1;
                if (^bits === 1'bx || (r == 7 && bits != 0))
                    $fatal(1, "Invalid font output ASCII=%h row=%d", ascii, row);
                if (r < 7) glyph[i][34-5*r -: 5] = bits;
            end
        end
        if (glyph[32] != 0 || glyph[76] != 35'b10000_10000_10000_10000_10000_10000_11111)
            $fatal(1, "Space or L orientation incorrect");
        for (i = 0; i < chars.len(); i = i + 1) begin
            if (glyph[chars[i]] == 0) $fatal(1, "Missing glyph %c", chars[i]);
            for (j = 0; j < i; j = j + 1)
                if (glyph[chars[i]] == glyph[chars[j]])
                    $fatal(1, "Indistinguishable glyphs %c and %c", chars[i], chars[j]);
        end
    end

    // 每拍更改输入；第四拍结束之前，管脚必须保持上一像素的值。
    integer pixel, col, line, phase;
    reg [11:0] expected_rgb = 0;
    reg expected_h = 1, expected_v = 1;
    initial begin
        // 在第二行可见区、一个像素的最后一拍前复位，取消即将输出的颜色。
        rgb = 12'habc;
        repeat (4*(800+17)+3) @(negedge clk);
        reset = 1;
        #1;
        if ({x,y,red,green,blue} !== {10'd17,10'd1,12'habc})
            $fatal(1, "VGA changed before the reset clock edge");
        repeat (6) begin
            @(negedge clk);
            if ({x,y,frame_start,red,green,blue,hsync,vsync} !== {20'd0,1'b0,12'h000,2'b11})
                $fatal(1, "VGA did not hold a blank raster at the origin");
        end
        reset = 0;
        // 从释放后的第一拍开始核对整帧，包含首像素的四拍相位和消隐脉冲。
        for (pixel = 0; pixel <= 800*525; pixel = pixel + 1) begin
            col = pixel % 800;
            line = (pixel / 800) % 525;
            for (phase = 0; phase < 4; phase = phase + 1) begin
                if (x !== col[9:0] || y !== line[9:0] ||
                    frame_start !== (col == 0 && line == 480 && phase == 0))
                    $fatal(1, "Bad scan position or frame_start at pixel %d phase %d", pixel, phase);
                rgb = rgb + 12'h197;
                @(negedge clk);
                if (phase == 3) begin
                    expected_rgb = (col < 640 && line < 480) ? rgb : 12'h000;
                    expected_h = col < 656 || col >= 752;
                    expected_v = line < 490 || line >= 492;
                end
                if ({red,green,blue,hsync,vsync} !== {expected_rgb,expected_h,expected_v})
                    $fatal(1, "Bad VGA output at (%d,%d) phase %d: RGB=%h HS=%b VS=%b",
                           col, line, phase, {red,green,blue}, hsync, vsync);
            end
        end
        $display("PASS tb_vga_scan: synchronous restart, 1680000 clocks/frame, RGB444, sync, blanking and font");
        $finish;
    end
endmodule
