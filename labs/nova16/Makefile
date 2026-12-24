# NOVA-16 / Nexys 4 DDR. The FPGA is autonomous; the scope only reads UART.
OPENXC7 ?= $(HOME)/.local/opt/openxc7-2026-12-20
PART := xc7a100tcsg324-1
DB := $(OPENXC7)/share/nextpnr/external/prjxray-db/artix7
RTL := $(wildcard rtl/*.v)
XDC := xdc/nexys4ddr.xdc
CASES := panel cells tide rally gravity adxl362 nova telemetry link top
BOARD := nexys_a7_100
PYTHON := python3 -B
.DELETE_ON_ERROR:
.PHONY: verify lint sim wave bit flash flash-qspi restore probe check scope

verify: lint sim
	$(PYTHON) tb/test_stream.py

lint:
	verilator --lint-only -Wall --top-module top $(RTL)

sim: | build
	@set -e; for test in $(CASES); do \
		echo "[iverilog] tb_$$test"; \
		iverilog -g2012 -Wall -s tb_$$test -o build/tb_$$test.vvp $(RTL) tb/tb_$$test.sv; \
		vvp build/tb_$$test.vvp; \
	done

wave: sim
	surfer build/nova.vcd

build:
	mkdir -p build

bit: build/top.bit
	$(PYTHON) scripts/verify_bit.py

build/top.json: $(RTL) Makefile | build
	"$(OPENXC7)/oss-cad-suite/bin/yosys" -ql build/yosys.log \
		-p 'synth_xilinx -arch xc7 -top top -flatten -dff; write_json $@' $(RTL)

# Reproduce the timing-closed placement; keep timing violations fatal.
build/top.fasm: build/top.json $(XDC)
	"$(OPENXC7)/bin/nextpnr-xilinx" --device $(PART) --freq 100 --seed 16 --tmg-ripup \
		--json $< -o xdc=$(XDC) -o fasm=$@ --report build/report.json --detailed-timing-report \
		>build/nextpnr.log 2>&1 || { tail -55 build/nextpnr.log; exit 1; }

build/top.bit: build/top.fasm
	"$(OPENXC7)/bin/fasm2frames" --part $(PART) --db-root "$(DB)" $< > build/top.frames
	"$(OPENXC7)/bin/xc7frames2bit" --part_file "$(DB)/$(PART)/part.yaml" \
		--part_name $(PART) --frm_file build/top.frames --output_file $@

# 备份并固化到板载 QSPI Flash
flash-qspi: bit
	bash ../../scripts/flash-qspi.sh "$(BOARD)" build/top.bit

# Flash and restore remain SRAM-only.
flash: bit
	bash scripts/load.sh $(BOARD) build/top.bit

restore: | build
	bash scripts/load.sh $(BOARD) ../board_test/build/top.bit

build/pads: scripts/pads.cpp | build
	$(CXX) -std=c++17 -Wall -Wextra -O2 $< -o $@ $$(pkg-config --cflags --libs libftdi1)

probe: build/pads
	./build/pads

check:
	$(PYTHON) scripts/scope.py --check

scope:
	$(PYTHON) scripts/scope.py --open
