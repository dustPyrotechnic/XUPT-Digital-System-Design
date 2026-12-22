`timescale 1ns/1ps

module top #(
    parameter [19:0] FRAME_CYCLES = 20'd1000000,
    parameter [9:0] BIT_CYCLES = 10'd868
) (
    input  wire        CLK,
    input  wire [15:0] SW,
    input  wire [4:0]  BTN,
    input  wire        ACL_MISO,
    output wire        ACL_CSN, ACL_SCLK, ACL_MOSI, UART_RXD_OUT,
    output wire [15:0] LED,
    output wire [7:0]  SSEG_AN, SSEG_CA,
    output wire        RGB1_Red, RGB1_Green, RGB1_Blue,
    output wire        RGB2_Red, RGB2_Green, RGB2_Blue
);
    (* ASYNC_REG = "TRUE" *) reg [20:0] meta, synced;
    reg [19:0] timer;
    reg [17:0] scan;
    reg [15:0] frame_id;
    reg started, tick, send;
    initial begin
        meta = 0;
        synced = 0;
        timer = 0;
        scan = 0;
        frame_id = 0;
        started = 0;
        tick = 0;
        send = 0;
    end

    always @(posedge CLK) begin
        tick <= timer == FRAME_CYCLES - 20'd2;
        // Isolate the 20-bit comparator from the wide UART load enable.
        send <= started && timer == (FRAME_CYCLES >> 1) - 1'b1;
        meta <= {SW, BTN};
        synced <= meta;
        timer <= tick ? 20'b0 : timer + 1'b1;
        scan <= scan + 1'b1;
        if (tick) begin
            frame_id <= frame_id + 1'b1;
            started <= 1;
        end
    end

    wire motion_ready;
    wire signed [7:0] ax, ay, az;
    // Start the next SPI burst only when the UART latches this frame.
    // Thus the IMU outputs stay fixed from scene update through telemetry.
    adxl362 imu (.clk(CLK), .tick(send), .miso(ACL_MISO), .cs_n(ACL_CSN),
                 .sclk(ACL_SCLK), .mosi(ACL_MOSI), .ready(motion_ready), .x(ax), .y(ay), .z(az));
    wire [63:0] lights, digits;
    wire [23:0] rgb;
    wire [7:0] status, keys, rule;
    wire [15:0] switches;
    nova core (.clk(CLK), .tick(tick), .sw(synced[20:5]), .btn(synced[4:0]),
               .motion_ready(motion_ready), .tilt_x(ax), .tilt_y(ay), .tilt_z(az),
               .status(status), .switches(switches), .keys(keys), .rule(rule),
               .lights(lights), .digits(digits), .rgb(rgb));
    // Blank for 5.12 us during each digit change to avoid ghosting.
    panel display (.slot(scan[17:13]), .blank(scan[12:9] == 0),
                   .lights(lights), .digits(digits), .rgb(rgb), .led(LED),
                   .an(SSEG_AN), .ca(SSEG_CA),
                   .channels({RGB2_Red, RGB2_Green, RGB2_Blue, RGB1_Red, RGB1_Green, RGB1_Blue}));

    // Snapshot a settled frame, not a mixture of two neighbouring model ticks.
    // The UART is output-only: no host connection is needed to run the board.
    telemetry #(.BIT_CYCLES(BIT_CYCLES)) stream (.clk(CLK), .send(send), .tx(UART_RXD_OUT),
        .payload({rgb,digits,lights,az,ay,ax,rule,keys,switches,status,frame_id,8'd1}));
endmodule
