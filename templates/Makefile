# Mac 本机仿真 / 检查 / 烧录模板
# 用法：复制到实验目录根部（与 rtl/ tb/ xdc/ 同级），按需修改 TOP / TB。
# 目标：make lint | make sim | make wave | make flash | make clean

TOP      ?= top
TB       ?= tb_$(TOP)
RTL_DIR  ?= rtl
TB_DIR   ?= tb
BUILD    ?= build
BOARD    ?= nexys_a7_100   # 本机 openFPGALoader 1.2.0 中 Nexys 4 DDR 的名称

RTL      := $(wildcard $(RTL_DIR)/*.v) $(wildcard $(RTL_DIR)/*.sv)
TB_SRC   := $(wildcard $(TB_DIR)/*.v) $(wildcard $(TB_DIR)/*.sv)
VVP      := $(BUILD)/$(TB).vvp
VCD      := $(BUILD)/$(TB).vcd
BIT      ?= $(BUILD)/$(TOP).bit

.PHONY: all lint sim wave flash flash-qspi clean

all: lint sim

# 静态检查（只检查可综合代码）
lint:
	verilator --lint-only -Wall --top-module $(TOP) $(RTL)

# 编译并运行仿真
sim: $(VVP)
	vvp $(VVP)

$(VVP): $(RTL) $(TB_SRC) | $(BUILD)
	iverilog -g2012 -Wall -o $@ -s $(TB) -I $(RTL_DIR) $(RTL) $(TB_SRC)

# 打开波形（testbench 需用 $$dumpfile("$(VCD)") 导出）
wave: sim
	surfer $(VCD)

# 临时烧写到 SRAM（需要开发板已连接，且已有 .bit）
flash:
	openFPGALoader -b $(BOARD) $(BIT)

# 固化到板载 QSPI Flash（断电不丢）
flash-qspi:
	openFPGALoader -b $(BOARD) -f $(BIT)

$(BUILD):
	mkdir -p $(BUILD)

clean:
	rm -rf $(BUILD)
