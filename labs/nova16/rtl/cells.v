`timescale 1ns/1ps

module cells (
    input  wire        clk, tick, enter,
    input  wire [2:0]  speed,
    input  wire [1:0]  hit,
    input  wire [15:0] pluck,
    output wire [63:0] lights, digits,
    output wire [23:0] rgb,
    output wire [7:0]  rule
);
    reg [1:0] selection;
    reg [15:0] field, past, older;
    reg [4:0] age;
    reg [6:0] label_time;
    localparam [15:0] SEED = 16'h0100;
    initial begin
        selection = 0;
        field = SEED;
        past = 0;
        older = 0;
        age = 0;
        label_time = 0;
    end

    assign rule = selection == 0 ? 8'd30 : selection == 1 ? 8'd90 :
                  selection == 2 ? 8'd110 : 8'd184;
    // Each speed step removes four frames; predecode the final frame.
    wire [4:0] last = {3'd5 - speed, 2'b11};
    wire [15:0] evolved;
    wire [63:0] history;
    genvar i;
    generate
        for (i = 0; i < 16; i = i+1) begin : site
            // Physical left is the higher index. The two ends are neighbours.
            assign evolved[i] = rule[{field[(i+1)%16], field[i], field[(i+15)%16]}];
            assign lights[4*i +: 4] = field[i] ? 4'hf : past[i] ? 4'h5 : older[i] ? 4'h1 : 0;
        end
        for (i = 0; i < 8; i = i+1) begin : column
            // F/B are two cells, E/C the previous generation. A, G and D
            // connect adjacent live cells, so a generation falls down the glass.
            assign history[8*i +: 8] = {^older[2*i +: 2], &past[2*i +: 2],
                field[2*i+1], past[2*i+1], |older[2*i +: 2], past[2*i],
                field[2*i], &field[2*i +: 2]};
        end
    endgenerate

    always @(posedge clk) begin
        if (tick) begin
            if (enter || ^hit) begin
                if (enter) selection <= 0;
                else selection <= hit[0] ? selection + 1'b1 : selection - 1'b1;
                field <= SEED;
                past <= 0;
                older <= 0;
                age <= 0;
                label_time <= enter ? 7'd125 : 7'd88;
            end else begin
                if (label_time != 0) label_time <= label_time - 1'b1;
                if (|pluck) begin
                    field <= field ^ pluck;
                    age <= 0;
                    label_time <= 0;
                end else if (age >= last) begin
                    age <= 0;
                    older <= past;
                    past <= field;
                    // Rule 90 on a power-of-two ring can erase every cell.
                    field <= field == 0 || evolved == field ? SEED ^ 16'h0020 : evolved;
                end else age <= age + 1'b1;
            end
        end
    end

    wire [23:0] number = selection == 0 ? 24'h3f4f3f : selection == 1 ? 24'h3f6f3f :
                         selection == 2 ? 24'h06063f : 24'h067f66;
    assign digits = label_time != 0 ? {40'h3830717900, number} : history;
    assign rgb = {4'h1, field[15:12], 4'hc, 4'hc, field[3:0], 4'h1};
endmodule
