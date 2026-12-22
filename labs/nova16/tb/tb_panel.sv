`timescale 1ns/1ps
module tb_panel;
    reg [4:0] slot;
    reg blank;
    reg [63:0] lights;
    reg [23:0] rgb;
    localparam [63:0] DIGITS = 64'h8040201008040201;
    wire [15:0] led;
    wire [5:0] channels;
    wire [7:0] an, ca;
    panel display (.slot(slot), .blank(blank), .lights(lights), .rgb(rgb), .digits(DIGITS),
                   .led(led), .channels(channels), .an(an), .ca(ca));
    integer level, phase, count, color;
    initial begin
        for (level = 0; level < 16; level++) begin
            count = 0;
            color = 0;
            lights = {16{level[3:0]}};
            rgb = {6{level[3:0]}};
            for (phase = 0; phase < 32; phase++) begin
                slot = phase[4:0];
                blank = 0;
                #1;
                if (an !== ~(8'b1 << slot[2:0]) || ca !== ~DIGITS[slot[2:0]*8 +: 8])
                    $fatal(1, "active-low mux slot %d: %h / %h", phase, an, ca);
                if (led !== {16{led[0]}} || channels !== {6{channels[0]}})
                    $fatal(1, "unequal duty");
                count = count + led[0];
                color = color + channels[0];
                blank = 1;
                #1;
                if ({led,channels,an,ca} !== {22'b0,16'hffff}) $fatal(1, "blank level");
            end
            if (count != level * 2 || color != level || color > 16)
                $fatal(1, "wrong duty: level=%0d LED=%0d RGB=%0d", level, count, color);
        end
        blank = 0;
        slot = 0;
        lights = 64'hf00000000000000f;
        rgb = 24'hf0000f;
        #1;
        if (led !== 16'h8001 || channels !== 6'b100001) $fatal(1, "packed channel order");
        $display("PASS: all PWM levels, RGB < 50%%, all 8 active-low digits, blanking and channel order");
        $finish;
    end
endmodule
