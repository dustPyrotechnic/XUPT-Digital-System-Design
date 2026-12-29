// operand 保留被乘数，stream 从最高位依次送出七位乘数，value 保存部分积。
task start_multiplication;
    begin
        operand <= value;
        stream <= aligned;
        value <= 0;
        remaining <= 7;
        subtract <= 0;
        after_serial <= MUL_ADD;
        state <= MUL_SHIFT;
    end
endtask

task shift_product;
    begin
        overflow <= overflow || (|value[63:60]);
        value <= {value[59:0], 4'b0};
        stream <= {stream[59:0], 4'b0};
        repeats <= stream[63:60];
        remaining <= remaining - 1'b1;
        state <= MUL_ADD;
    end
endtask

// 乘数当前位为几，就调用几轮多位加法；每轮结束后回到 MUL_ADD。
task accumulate_product;
    begin
        if (repeats != 0) begin
            repeats <= repeats - 1'b1;
            state <= SERIAL;
        end else
            state <= remaining == 0 ? FINISH : MUL_SHIFT;
    end
endtask
