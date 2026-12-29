// 单数位减法：carry 在减法中表示借位。差为负时最高位为 1，补回基数。
wire [4:0] difference = a - b - {4'b0, carry};
wire borrow_out = difference[4];
wire [3:0] difference_digit = borrow_out ? difference[3:0] + radix : difference[3:0];

// 多位减法：从最低位开始，逐拍传递借位并将差送回高端。
// 调度时已保证被减数不小于减数，16 拍后清除借位，下一轮试减从零借位开始。
task subtract_step;
    begin
        value <= {difference_digit, value[63:4]};
        carry <= !last_digit && borrow_out;
    end
endtask
