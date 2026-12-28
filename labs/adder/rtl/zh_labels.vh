// 每个字占一个 VGA 字符单元；80–FF 对应 hanzi.mem 中的 16×16 点阵。
`ifndef CALC_ZH_LABELS
`define CALC_ZH_LABELS
`define ZH_TITLE        48'h808182838485 // 双进制计算器
`define ZH_NUMERIC      32'h8eb19091 // 数字输入
`define ZH_NAV          32'hbcbdbebf // ↑↓浏览
`define ZH_DEC          40'h8681828788 // 十进制模式
`define ZH_BIN          40'h8981828788 // 二进制模式
`define ZH_FORMULA      32'h8a8b8488 // 完整算式
`define ZH_NEXT         32'h8c8d8488 // 当前算式
`define ZH_VALUE        32'h8c8d8e8f // 当前数值
`define ZH_ENTRY        32'h90918e8f // 输入数值
`define ZH_MARKED       40'h9293948495 // 已选运算符
`define ZH_REVIEW       192'h969798999a9b9c9d9e9f2020202020202020202020202020 // 查看历史记录（只读）
`define ZH_ZERO         192'ha08ea1a2a3a4a5a6a7a89091a08e20202020202020202020 // 除数不能为零，请重新输入除数
`define ZH_INTEGERS     192'ha9aaab90918b8e2020202020202020202020202020202020 // 仅支持输入整数
`define ZH_BITS         192'h8981829da29091203020ac20312020202020202020202020 // 二进制只能输入 0 或 1
`define ZH_LIMIT        192'hadae9091afb08eb120202020202020202020202020202020 // 最多输入七位数字
`define ZH_OVERFLOW     192'hb2b3b4b5a5a9b6b7b8afb020202020202020202020202020 // 结果溢出，仅显示低七位
`define ZH_RESULT       192'h83848ab92020202020202020202020202020202020202020 // 计算完成
`define ZH_INPUT        192'hbabb90912020202020202020202020202020202020202020 // 正在输入
`define ZH_HISTORY      32'h98999a9b // 历史记录
`define ZH_BROWSE       56'hbcbd20bebf9a9b // ↑↓ 浏览记录
`define ZH_EMPTY        48'hc0c183849a9b // 暂无计算记录
`define ZH_HELP         280'h45534320c2c320205441422081822020463120c4c52020c3c620c0c72020c8c920cacb // ESC 清空  TAB 进制  F1 回放  空格 暂停  ←→ 单步
`define ZH_TRACE        32'h9484cccd // 运算过程
`define ZH_LATEST       32'hada89484 // 最新运算
`define ZH_HINT         144'h90918488cecfc4d0d1a5d2d396979484cbd4 // 输入算式后按回车键，即可查看运算步骤
`define ZH_ADD          16'hd5d6 // 加法
`define ZH_SUB          16'hd7d6 // 减法
`define ZH_MUL          16'hd8d6 // 乘法
`define ZH_DIV          16'ha0d6 // 除法
`define ZH_STEP         16'hcbd4 // 步骤
`define ZH_PLAY         24'hd9c5da // 播放中
`define ZH_DONE         24'h928ab9 // 已完成
`define ZH_PAUSE        24'h92c0c7 // 已暂停
`define ZH_PRODUCT      40'h8c8ddbdcdd // 当前部分积
`define ZH_QUOTIENT     24'hdeb0df // 本位商
`define ZH_REMAINDER    16'he08e // 余数
`define ZH_IN           16'he191 // 传入
`define ZH_DIGIT        16'hdeb0 // 本位
`define ZH_BORROW       16'he2b0 // 借位
`define ZH_CARRY        16'h81b0 // 进位
`define ZH_TIMES        8'he3 // ×
`define ZH_DIVIDE       8'he4 // ÷
`endif
