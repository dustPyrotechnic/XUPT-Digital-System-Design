// 除数是整数。stream 高端送出被除数，低端逐位收回商，value 保存余数。
task start_division;
    begin
        operand <= {36'b0, entry};
        stream <= value;
        value <= 0;
        remaining <= 16;
        subtract <= 1;
        after_serial <= DIV_TRIAL;
        state <= DIV_SHIFT;
    end
endtask

task shift_remainder;
    begin
        value <= {value[59:0], stream[63:60]};
        stream <= {stream[59:0], 4'b0};
        remaining <= remaining - 1'b1;
        state <= DIV_TRIAL;
    end
endtask

// 七位除数对应的余数落下一位后最多八位。每够减一次，当前商位加一。
task trial_division;
    begin
        if (value[31:0] >= operand[31:0]) begin
            stream[3:0] <= stream[3:0] + 1'b1;
            state <= SERIAL;
        end else if (remaining == 0) begin
            // 末次余数仍在 value，约分单元采样后才可用商覆盖它。
            state <= REDUCE;
        end else
            state <= DIV_SHIFT;
    end
endtask
