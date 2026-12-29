// 单数位加法：包含低位传来的进位，逢 2 或逢 10 进一。
wire [4:0] sum = a + b + {4'b0, carry};
wire carry_out = sum >= {1'b0, radix};
wire [3:0] sum_digit = carry_out ? sum[3:0] - radix : sum[3:0];

// 多位加法：从最低位开始，每拍把算好的数位送到高端。
// 16 拍后结果回到原位，最高位的进位只记为溢出，不传给下一轮累加。
task add_step;
    begin
        value <= {sum_digit, value[63:4]};
        carry <= !last_digit && carry_out;
        if (last_digit && carry_out)
            overflow <= 1;
    end
endtask
