# Nexys 4 DDR：make verify | make wave | make bit | make flash（SRAM）| make flash-qspi（固化）
OPENXC7 ?= $(HOME)/.local/opt/openxc7-2026-12-20
PART := xc7a100tcsg324-1
BOARD := nexys_a7_100
DB := $(OPENXC7)/share/nextpnr/external/prjxray-db/artix7
RTL := $(wildcard rtl/*.v rtl/*/*.v rtl/*/*/*.v)
HEADERS := $(wildcard rtl/core/arithmetic/*.vh) rtl/display/zh_labels.vh
XDC := xdc/nexys4ddr.xdc
CASES := reset_control keypad calculator switch_control decimal_calculator startup top ps2_keyboard vga_scan terminal

.DELETE_ON_ERROR:
.PHONY: verify lint sim wave preview bit flash flash-qspi

verify: lint sim

lint:
	verilator --lint-only -Wall --top-module top $(RTL)

sim: | build
	@set -e; for test in $(CASES); do \
		echo "[iverilog] tb_$$test"; \
		iverilog -g2012 -Wall -s tb_$$test -o build/tb_$$test.vvp $(RTL) tb/tb_$$test.sv; \
		vvp build/tb_$$test.vvp; \
	done

wave: sim
	surfer build/tb_top.vcd

preview: | build
	iverilog -g2012 -Wall -s tb_terminal -o build/tb_terminal.vvp $(RTL) tb/tb_terminal.sv
	vvp build/tb_terminal.vvp +capture

build:
	mkdir -p build

bit: build/top.bit
	file $<

build/top.json: $(RTL) $(HEADERS) rtl/display/hanzi.mem Makefile | build
	"$(OPENXC7)/oss-cad-suite/bin/yosys" -ql build/yosys.log \
		-p 'synth_xilinx -arch xc7 -top top -flatten; write_json $@' $(RTL)

build/top.fasm: build/top.json $(XDC)
	"$(OPENXC7)/bin/nextpnr-xilinx" --device $(PART) --freq 100 --seed 47 --placer-heap-timingweight 80 --tmg-ripup \
		--json $< -o xdc=$(XDC) -o fasm=$@ --report build/report.json \
		>build/nextpnr.log 2>&1 || { tail -50 build/nextpnr.log; exit 1; }

build/top.bit: build/top.fasm
	"$(OPENXC7)/bin/fasm2frames" --part $(PART) --db-root "$(DB)" $< > build/top.frames
	"$(OPENXC7)/bin/xc7frames2bit" --part_file "$(DB)/$(PART)/part.yaml" \
		--part_name $(PART) --frm_file build/top.frames --spi_buswidth 4 --configrate 22 --output_file $@

flash: bit
	bash scripts/load.sh $(BOARD) build/top.bit

# 备份并固化到板载 QSPI Flash
flash-qspi: bit
	bash ../../scripts/flash-qspi.sh "$(BOARD)" build/top.bit
