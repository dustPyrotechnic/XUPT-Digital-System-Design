`timescale 1ns/1ps
`include "rtl/display/zh_labels.vh"

module calc_screen (
    input  wire clk, reset, clear, decimal_mode, num_lock,
    input  wire [7:0] key,
    input  wire [4:0] press,
    input  wire [27:0] digits,
    input  wire [6:0] point, cursor,
    input  wire negative, overflow, divide_by_zero, busy,
    input  wire [3:0] pending, marker,
    input  wire [35:0] subtotal,
    input  wire launch, commit_result, trace_valid,
    input  wire [3:0] active_op,
    input  wire [63:0] trace_data,
    input  wire [9:0] x, y,
    input  wire frame_start,
    output wire [11:0] rgb
);
    // 每条记录是 {左值(符号、小数点、七位数字), 运算符, 右整数, 结果}。
    reg [415:0] history;
    reg [67:0] expression;
    reg [2:0] count, selection;
    reg last_was_math;
    reg [1:0] warning;
    wire show_expression = cursor == 0 && last_was_math;
    wire digit_key = key >= "0" && key <= "9";
    // 清零只使 count 失效。即使同拍提交，旧记录也不可见，不让 clear 驱动 416 位写使能。
    always @(posedge clk) begin
        if (commit_result && expression[31:28] != 0)
            history <= {history[311:0], expression, subtotal};
    end

    always @(posedge clk) begin
        // count 是历史移位缓存的有效长度，只有新提交的记录才能被选中。
        if (reset) begin
            expression <= 0;
            count <= 0;
            selection <= 0;
            warning <= 0;
            last_was_math <= 0;
        end else if (clear) begin
            count <= 0;
            selection <= 0;
            warning <= 0;
            last_was_math <= 0;
        end else begin
            if (launch) expression <= {subtotal, active_op, digits};
            if (commit_result) begin
                last_was_math <= expression[31:28] != 0;
                if (expression[31:28] != 0 && count < 4) count <= count + 1'b1;
            end
            if (key == 8'h13 && selection < count) selection <= selection + 1'b1;
            if (key == 8'h14 && selection != 0) selection <= selection - 1'b1;
            if (|press || digit_key || key == 8'h08 || key == ".") begin
                selection <= 0;
                if (key == ".") warning <= 1;
                else if (digit_key && !decimal_mode && key > "1") warning <= 2;
                else if (digit_key && cursor != 0 && digits[27:24] != 0) warning <= 3;
                else warning <= 0;
            end
        end
    end

    // 先寄存消隐脉冲，再同时取样回放和页面，避免扫描计数器直驱页面寄存器。
    reg refresh;
    initial refresh = 0;
    always @(posedge clk) begin
        if (reset) refresh <= 0;
        else refresh <= frame_start && !busy;
    end

    wire [287:0] trace_title, trace_detail;
    trace_player trace (
        .clk(clk), .reset(reset), .clear(clear), .frame_start(refresh), .key(key),
        .start(launch && active_op != 0), .pending(active_op), .commit_result(commit_result),
        .trace_valid(trace_valid), .trace_data(trace_data), .title(trace_title), .detail(trace_detail)
    );

    function [7:0] symbol;
        input [3:0] op;
        begin
            case (op)
                1: symbol = "+";
                2: symbol = "-";
                4: symbol = `ZH_TIMES;
                8: symbol = `ZH_DIVIDE;
                default: symbol = " ";
            endcase
        end
    endfunction

    // 固定宽九字符，右对齐；小于一的数保留个位零，不丢负号。
    function [63:0] integer_text;
        input [35:0] v;
        input [6:0] edit;
        reg [63:0] plain;
        reg [6:0] dp;
        reg [7:0] visible;
        integer n;
        begin
            dp = v[34:28];
            visible = 1;
            for (n = 1; n < 7; n = n + 1)
                visible[n] = |(v[27:0] >> (4*n)) || |((dp | edit) >> n);
            plain = "        ";
            for (n = 0; n < 7; n = n + 1) begin
                if (visible[n]) plain[8*n +: 8] = {4'h3, v[4*n +: 4]};
                if (v[35] && visible[n] && !visible[n+1]) plain[8*n+8 +: 8] = "-";
            end
            integer_text = plain;
        end
    endfunction

    function [71:0] number;
        input [63:0] plain;
        input [6:0] dp;
        begin
            case (dp)
                2:  number = {plain[63:8],  ".", plain[7:0]};
                4:  number = {plain[63:16], ".", plain[15:0]};
                8:  number = {plain[63:24], ".", plain[23:0]};
                16: number = {plain[63:32], ".", plain[31:0]};
                32: number = {plain[63:40], ".", plain[39:0]};
                64: number = {plain[63:48], ".", plain[47:0]};
                default: number = {" ", plain};
            endcase
        end
    endfunction

    // 消隐期间按行处理同一份快照，避免跨帧算式撕裂。
    reg [415:0] saved;
    reg [103:0] live;
    reg [2:0] saved_count, selected;
    reg [6:0] edit;
    reg [3:0] marked;
    reg decimal, result, alert, keypad_digits;
    reg [191:0] status;
    wire [1:0] selected_slot = selection[1:0] - 1'b1;
    always @(posedge clk) begin
        if (reset) begin
            saved <= 0;
            saved_count <= 0;
            selected <= 0;
            edit <= 0;
            marked <= 0;
            decimal <= 0;
            keypad_digits <= 0;
            result <= 0;
            live <= 0;
            alert <= 0;
            status <= 0;
        end else if (refresh) begin
            saved <= history;
            saved_count <= count;
            selected <= selection;
            edit <= selection == 0 ? cursor : 0;
            marked <= marker;
            decimal <= decimal_mode;
            keypad_digits <= num_lock;
            result <= cursor == 0 || selection != 0;
            if (selection != 0) live <= history[104*selected_slot +: 104];
            else if (show_expression) live <= history[103:0];
            else live <= {subtotal, pending, digits, negative, point, digits};
            alert <= selection == 0 && (overflow || divide_by_zero || warning != 0);
            if (selection != 0) status <= `ZH_REVIEW;
            else if (divide_by_zero) status <= `ZH_ZERO;
            else if (warning == 1) status <= `ZH_INTEGERS;
            else if (warning == 2) status <= `ZH_BITS;
            else if (warning == 3) status <= `ZH_LIMIT;
            else if (overflow) status <= `ZH_OVERFLOW;
            else if (cursor == 0) status <= `ZH_RESULT;
            else status <= `ZH_INPUT;
        end
    end

    wire [4:0] row;
    reg [103:0] item;
    reg [63:0] lhs_plain, rhs_plain, main_plain;
    reg [6:0] lhs_point, main_point;
    reg [71:0] left_text, right_text, main_text;
    reg [7:0] op_text;
    reg [319:0] line;
    wire [1:0] slot = row[2:1] - 2'd2;
    wire has_item = {1'b0, slot} < saved_count;
    // 行选择、前导零、插入小数点、拼行各占一拍。
    always @(posedge clk) begin
        if (reset) begin
            item <= 0;
            lhs_plain <= 0;
            rhs_plain <= 0;
            main_plain <= 0;
            lhs_point <= 0;
            main_point <= 0;
            left_text <= 0;
            right_text <= 0;
            main_text <= 0;
            op_text <= 0;
        end else begin
            if (row < 20) item <= live;
            else if (has_item) item <= saved[104*slot +: 104];
            else item <= 0;
            if (row < 30) begin
                lhs_plain <= integer_text(item[103:68], 0);
                rhs_plain <= integer_text({8'b0,item[63:36]}, 0);
                main_plain <= integer_text(item[35:0], row == 6 ? edit : 7'd0);
            end
            lhs_point <= item[102:96];
            main_point <= item[34:28];
            left_text <= number(lhs_plain, lhs_point);
            right_text <= {" ", rhs_plain};
            main_text <= number(main_plain, main_point);
            op_text <= symbol(item[67:64]);
        end
    end

    always @(posedge clk) begin
        if (reset) line <= 0;
        else case (row)
            1: line <= {"  ", `ZH_TITLE, {8{" "}}, "NUM/F2  ", keypad_digits ? `ZH_NUMERIC : `ZH_NAV,
                        {5{" "}}, decimal ? `ZH_DEC : `ZH_BIN, "  "};
            4: if (op_text != " ")
                   line <= {"  ", result ? `ZH_FORMULA : `ZH_NEXT, {8{" "}},
                            left_text, " ", op_text, " ", right_text, result ? " =   " : "     "};
               else line <= {"  ", result ? `ZH_VALUE : `ZH_ENTRY, {34{" "}}};
            6: line <= {" ", main_text, {30{8'h20}}};
            11: line <= {"  ", status, "     ", marked == 0 ? "     " : `ZH_MARKED, " ", symbol(marked), "  "};
            13: line <= {"  ", trace_title, "  "};
            15: line <= {"  ", trace_detail, "  "};
            18: line <= {"  ", `ZH_HISTORY, {25{" "}}, `ZH_BROWSE, "  "};
            20,22,24,26: begin
                if (has_item)
                    line <= {"  ", {6'b001100,slot} + 8'd1, " ", left_text, " ", op_text, " ", right_text, " = ", main_text, "   "};
                else if (row == 20) line <= {"  ", `ZH_EMPTY, {32{" "}}};
                else line <= 0;
            end
            28: line <= {"  ", `ZH_HELP, "   "};
            default: line <= 0;
        endcase
    end
    vga_text display (
        .clk(clk), .reset(reset), .frame_start(refresh), .x(x), .y(y), .line(line), .alert(alert),
        .selected(selected), .cursor(edit), .row(row), .rgb(rgb)
    );
endmodule
