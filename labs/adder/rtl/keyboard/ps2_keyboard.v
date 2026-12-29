`timescale 1ns/1ps

// Nexys 4 DDR 的 PIC24 将 USB 键盘转换成 PS/2 扫描码集 2。
module ps2_keyboard #(
    parameter integer TIMEOUT_CYCLES = 200000,
    // 100 MHz 下超过位内最长高电平 50 us，并留出同步、滤波的 7 拍延迟。
    parameter integer RESET_IDLE_CYCLES = 5008
) (
    input  wire       clk, reset, ps2_clk, ps2_data,
    output reg  [7:0] key,
    output reg        num_lock
);
    (* ASYNC_REG = "TRUE" *) reg [1:0] sync_meta, sync_data;
    reg [3:0] clk_samples, data_samples;
    reg clock_high, data_bit;
    wire falling = clock_high && !(|clk_samples);

    initial begin
        sync_meta = 2'b11;
        sync_data = 2'b11;
        clk_samples = 4'hf;
        data_samples = 4'hf;
        clock_high = 1;
        data_bit = 1;
    end

    // 两线连续四拍一致才更新；只使用系统时钟。
    always @(posedge clk) begin
        if (reset) begin
            sync_meta <= 2'b11;
            sync_data <= 2'b11;
            clk_samples <= 4'hf;
            data_samples <= 4'hf;
            clock_high <= 1;
            data_bit <= 1;
        end else begin
            sync_meta <= {ps2_clk, ps2_data};
            sync_data <= sync_meta;
            clk_samples <= {clk_samples[2:0], sync_data[1]};
            data_samples <= {data_samples[2:0], sync_data[0]};
            if (&clk_samples) clock_high <= 1;
            else if (!(|clk_samples)) clock_high <= 0;
            if (&data_samples) data_bit <= 1;
            else if (!(|data_samples)) data_bit <= 0;
        end
    end

    reg [9:0] frame;
    reg [3:0] bit_count;
    localparam integer MAX_CYCLES = TIMEOUT_CYCLES > RESET_IDLE_CYCLES ? TIMEOUT_CYCLES : RESET_IDLE_CYCLES;
    localparam integer TIMER_BITS = $clog2(MAX_CYCLES + 1);
    localparam [TIMER_BITS-1:0] RESET_IDLE = RESET_IDLE_CYCLES[TIMER_BITS-1:0] - 1'b1;
    localparam [TIMER_BITS-1:0] TIMEOUT = TIMEOUT_CYCLES[TIMER_BITS-1:0] - 1'b1;
    reg wait_idle;
    reg [TIMER_BITS-1:0] idle_cycles;
    reg extended, breaking;
    reg shift_left, shift_right;
    wire shifted = shift_left || shift_right;
    wire [7:0] scan = frame[8:1];
    wire valid = !frame[0] && (^frame[9:1]) && data_bit;

    // 每个不可连发的物理键独占一个锁定位，避免组合按键、先松 Shift
    // 或主区和小键盘的同名按键互相解锁。编号 0 表示允许连发。
    localparam [7:0] TOGGLE_NUM = 8'h16;
    reg [27:0] held;
    reg [4:0] slot;
    reg [7:0] symbol;
    always @(*) begin
        case ({extended, scan})
            9'h045: {slot, symbol} = {5'd0, "0"};
            9'h016: {slot, symbol} = {5'd0, "1"};
            9'h01e: {slot, symbol} = {5'd0, "2"};
            9'h026: {slot, symbol} = {5'd0, "3"};
            9'h025: {slot, symbol} = {5'd0, "4"};
            9'h02e: {slot, symbol} = {5'd0, "5"};
            9'h036: {slot, symbol} = {5'd0, "6"};
            9'h03d: {slot, symbol} = {5'd0, "7"};
            9'h03e: {slot, symbol} = {5'd1, shifted ? 8'h2a : 8'h38};
            9'h046: {slot, symbol} = {5'd0, "9"};
            9'h055: {slot, symbol} = {5'd2, shifted ? 8'h2b : 8'h0d};
            9'h04e: {slot, symbol} = {5'd3, "-"};
            9'h04a: {slot, symbol} = {5'd4, "/"};
            9'h049: {slot, symbol} = {5'd5, "."};
            9'h05a: {slot, symbol} = {5'd6, 8'h0d};
            9'h066: {slot, symbol} = {5'd7, 8'h08};
            9'h076: {slot, symbol} = {5'd8, 8'h1b};
            9'h00d: {slot, symbol} = {5'd9, 8'h09};
            9'h029: {slot, symbol} = {5'd10, 8'h20};
            9'h005: {slot, symbol} = {5'd11, 8'h15};
            // PIC24 发来的是物理键码。仅小键盘的非 E0 键随 Num Lock 切换。
            9'h077: {slot, symbol} = {5'd22, TOGGLE_NUM};
            9'h006: {slot, symbol} = {5'd23, TOGGLE_NUM}; // F2
            9'h070: {slot, symbol} = {5'd0, num_lock ? "0" : 8'd0};
            9'h069: {slot, symbol} = {5'd0, num_lock ? "1" : 8'd0};
            9'h072: {slot, symbol} = {5'd24, num_lock ? "2" : 8'h14};
            9'h07a: {slot, symbol} = {5'd0, num_lock ? "3" : 8'd0};
            9'h06b: {slot, symbol} = {5'd25, num_lock ? "4" : 8'h11};
            9'h073: {slot, symbol} = {5'd0, num_lock ? "5" : 8'd0};
            9'h074: {slot, symbol} = {5'd26, num_lock ? "6" : 8'h12};
            9'h06c: {slot, symbol} = {5'd0, num_lock ? "7" : 8'd0};
            9'h075: {slot, symbol} = {5'd27, num_lock ? "8" : 8'h13};
            9'h07d: {slot, symbol} = {5'd0, num_lock ? "9" : 8'd0};
            9'h079: {slot, symbol} = {5'd12, "+"};
            9'h07b: {slot, symbol} = {5'd13, "-"};
            9'h07c: {slot, symbol} = {5'd14, "*"};
            9'h14a: {slot, symbol} = {5'd15, "/"};
            9'h15a: {slot, symbol} = {5'd16, 8'h0d};
            9'h071: {slot, symbol} = {5'd17, num_lock ? "." : 8'd0};
            9'h16b: {slot, symbol} = {5'd18, 8'h11};
            9'h174: {slot, symbol} = {5'd19, 8'h12};
            9'h175: {slot, symbol} = {5'd20, 8'h13};
            9'h172: {slot, symbol} = {5'd21, 8'h14};
            default: {slot, symbol} = 0;
        endcase
    end

    // 奇偶位与停止位之间有完整的 PS/2 位周期，先锁存译码，再按键位查重。
    reg [4:0] decoded_slot;
    reg [7:0] decoded_symbol;
    always @(posedge clk) begin
        if (reset) begin
            decoded_slot <= 0;
            decoded_symbol <= 0;
        end else begin
            decoded_slot <= slot;
            decoded_symbol <= symbol;
        end
    end

    initial begin
        wait_idle = 0;
        frame = 0;
        bit_count = 0;
        idle_cycles = 0;
        extended = 0;
        breaking = 0;
        shift_left = 0;
        shift_right = 0;
        held = 0;
        key = 0;
        num_lock = 1;
    end

    always @(posedge clk) begin
        key <= 0;
        if (reset) begin
            wait_idle <= 1;
            frame <= 0;
            bit_count <= 0;
            idle_cycles <= 0;
            extended <= 0;
            breaking <= 0;
            shift_left <= 0;
            shift_right <= 0;
            held <= 0;
            num_lock <= 1;
        end else if (wait_idle) begin
            // 两线连续空闲后才接收，避免残帧和下一帧拼成伪按键。
            if (!clock_high || !data_bit) idle_cycles <= 0;
            else if (idle_cycles == RESET_IDLE) begin
                wait_idle <= 0;
                idle_cycles <= 0;
            end else idle_cycles <= idle_cycles + 1'b1;
        end else if (falling) begin
            idle_cycles <= 0;
            if (bit_count != 10) begin
                frame <= {data_bit, frame[9:1]};
                bit_count <= bit_count + 1'b1;
            end else begin
                // 第 11 个下降沿采停止位。坏帧也要消费完并丢弃前缀。
                bit_count <= 0;
                extended <= 0;
                breaking <= 0;
                if (valid) begin
                    case (scan)
                        8'he0: extended <= 1;
                        8'hf0: begin
                            extended <= extended;
                            breaking <= 1;
                        end
                        8'h12: if (!extended) shift_left <= !breaking;
                        8'h59: if (!extended) shift_right <= !breaking;
                        8'haa: begin // 键盘上电自检通过
                            num_lock <= 1;
                            shift_left <= 0;
                            shift_right <= 0;
                            held <= 0;
                        end
                        default: begin
                            if (breaking) held[decoded_slot] <= 0;
                            else if (!held[decoded_slot]) begin
                                if (decoded_symbol == TOGGLE_NUM)
                                    num_lock <= !num_lock;
                                else
                                    key <= decoded_symbol;
                                if (decoded_slot != 0 && !(decoded_symbol >= "0" && decoded_symbol <= "9"))
                                    held[decoded_slot] <= 1;
                            end
                        end
                    endcase
                end
            end
        end else if (bit_count != 0 || extended || breaking) begin
            // 100 MHz 下默认 2 ms；正常长按期间的静默不能解除按键锁定。
            if (idle_cycles == TIMEOUT) begin
                bit_count <= 0;
                extended <= 0;
                breaking <= 0;
                idle_cycles <= 0;
            end else idle_cycles <= idle_cycles + 1'b1;
        end
    end
endmodule
