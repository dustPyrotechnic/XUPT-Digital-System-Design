# Nexys 4 DDR：make lint sim | make bit | make flash（SRAM）

TOP      ?= top
TB       ?= tb_$(TOP)
RTL_DIR  ?= rtl
TB_DIR   ?= tb
BUILD    ?= build
BOARD    ?= nexys_a7_100
PART     := xc7a100tcsg324-1
XDC      := xdc/nexys4ddr.xdc
OPENXC7  ?= $(HOME)/.local/opt/openxc7-2026-12-20
DB       := $(OPENXC7)/share/nextpnr/external/prjxray-db/artix7

RTL      := $(wildcard $(RTL_DIR)/*.v) $(wildcard $(RTL_DIR)/*.sv)
TB_SRC   := $(wildcard $(TB_DIR)/*.v) $(wildcard $(TB_DIR)/*.sv)
VVP      := $(BUILD)/$(TB).vvp
VCD      := $(BUILD)/$(TB).vcd
BIT      ?= $(BUILD)/$(TOP).bit

.PHONY: all lint sim wave bit flash flash-qspi clean
.DELETE_ON_ERROR:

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

bit: $(BUILD)/$(TOP).bit

$(BUILD)/$(TOP).bit: $(RTL) $(XDC) Makefile | $(BUILD)
	"$(OPENXC7)/oss-cad-suite/bin/yosys" -ql $(BUILD)/yosys.log \
		-p 'synth_xilinx -arch xc7 -top $(TOP); write_json $(BUILD)/$(TOP).json' $(RTL)
	"$(OPENXC7)/bin/nextpnr-xilinx" --device $(PART) --freq 100 \
		--json $(BUILD)/$(TOP).json -o xdc=$(XDC) -o fasm=$(BUILD)/$(TOP).fasm \
		--report $(BUILD)/report.json --log $(BUILD)/nextpnr.log
	"$(OPENXC7)/bin/fasm2frames" --part $(PART) --db-root "$(DB)" \
		$(BUILD)/$(TOP).fasm > $(BUILD)/$(TOP).frames
	"$(OPENXC7)/bin/xc7frames2bit" --part_file "$(DB)/$(PART)/part.yaml" \
		--part_name $(PART) --frm_file $(BUILD)/$(TOP).frames --output_file $@

# 传输完成不代表芯片已启动，回读配置状态确认。
flash: $(BIT)
	openFPGALoader -b $(BOARD) -m $(BIT)
	openFPGALoader -b $(BOARD) --read-register STAT > $(BUILD)/status.log
	cat $(BUILD)/status.log
	grep -Eq '^Done +0x1' $(BUILD)/status.log && grep -Eq '^EOS +0x1' $(BUILD)/status.log

# 备份并固化到板载 QSPI Flash
flash-qspi: $(BIT)
	bash ../../scripts/flash-qspi.sh "$(BOARD)" "$(BIT)"

$(BUILD):
	mkdir -p $(BUILD)

clean:
	rm -rf $(BUILD)
