`timescale 1ns/1ps

module startup (
    input  wire        clk, next_frame, skip,
    output wire        active,
    output wire [15:0] led,
    output wire [31:0] symbols
);
    // 每帧 8 ms：扩散和扫屏各 32 帧。只在 FPGA 配置后播放一次。
    reg [6:0] frame;
    initial frame = 0;
    assign active = frame < 7'd64;
    always @(posedge clk) begin
        if (active) begin
            if (skip)
                frame <= 7'd64;
            else if (next_frame)
                frame <= frame + 1'b1;
        end
    end

    wire [7:0] lights = 8'hff >> (3'd7 - frame[4:2]);
    wire [31:0] sweep;
    genvar i;
    generate
        for (i = 0; i < 8; i = i + 1) begin : stage
            wire lit = frame < 7'd32 && lights[i];
            assign led[7-i] = lit;
            assign led[8+i] = lit;
            assign sweep[31-4*i -: 4] = lights[i] ? 4'h8 : 4'hf;
        end
    endgenerate
    assign symbols = frame < 7'd32 ? 32'hffffffff : sweep;
endmodule
