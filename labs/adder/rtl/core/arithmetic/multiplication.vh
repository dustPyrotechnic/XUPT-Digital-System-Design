// operand 保留被乘数，stream 从最高位依次送出七位乘数，value 保存部分积。
task start_multiplication;
    begin
        operand <= value;
        stream <= aligned;
        value <= 0;
        product_tail <= 0;
        remaining <= 7;
        subtract <= 0;
        state <= MUL_SHIFT;
    end
endtask

task shift_product;
    begin
        overflow <= overflow || (|value[63:60]);
        value <= {value[59:0], 4'b0};
        stream <= {stream[59:0], 4'b0};
        repeats <= stream[63:60];
        product_tail <= (product_tail << 1) + (decimal_mode ? product_tail << 3 : 53'b0);
        correction <= 0;
        after_serial <= MUL_ADD;
        remaining <= remaining - 1'b1;
        state <= MUL_ADD;
    end
endtask

// 乘数当前位为几，就调用几轮多位加法；每轮结束后回到 MUL_ADD。
task accumulate_product;
    begin
        if (repeats != 0) begin
            repeats <= repeats - 1'b1;
            product_tail <= product_tail + {5'b0, tail_num};
            state <= SERIAL;
        end else
            state <= MUL_CHECK;
    end
endtask

task normalize_product;
    begin
        if (!product_difference[53]) begin
            // 移位和本位累加合计不足 (2*radix-1) 个最低位，进位最多两位。
            product_tail <= product_difference[52:0];
            state <= MUL_ADD;
            if (correction[3:0] == radix - 1'b1)
                correction <= 8'h10;
            else
                correction <= correction + 1'b1;
        end else if (correction != 0) begin
            after_serial <= MUL_RECORD;
            state <= SERIAL;
        end else
            state <= MUL_RECORD;
    end
endtask
