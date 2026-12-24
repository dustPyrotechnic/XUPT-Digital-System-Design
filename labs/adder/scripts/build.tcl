# Windows Vivado 2019.2 非工程模式批处理构建脚本
# 用法：在实验目录根部（与 rtl/ xdc/ 同级）执行：
#   vivado -mode batch -source scripts/build.tcl
# 可选：通过环境变量覆盖 TOP / PART，例如在 Tcl 外设置后再运行。

set script_dir [file dirname [file normalize [info script]]]
set root_dir   [file normalize [file join $script_dir ..]]
cd $root_dir

set top  "top"
set part "xc7a100tcsg324-1"
if {[info exists ::env(TOP)]}  { set top  $::env(TOP) }
if {[info exists ::env(PART)]} { set part $::env(PART) }

set out_dir [file join $root_dir build]
file mkdir $out_dir

set rtl_files [concat [glob -nocomplain rtl/*.v] [glob -nocomplain rtl/*.sv]]
set xdc_files [glob -nocomplain xdc/*.xdc]

if {[llength $rtl_files] == 0} {
    puts "ERROR: rtl/ 中没有找到 .v/.sv 源文件"
    exit 1
}

puts "INFO: top=$top part=$part"
puts "INFO: rtl=$rtl_files"
puts "INFO: xdc=$xdc_files"

read_verilog $rtl_files
if {[llength $xdc_files] > 0} {
    read_xdc $xdc_files
} else {
    puts "WARNING: xdc/ 中没有约束文件，管脚可能未约束"
}

synth_design -top $top -part $part
write_checkpoint -force [file join $out_dir post_synth.dcp]
report_utilization -file [file join $out_dir utilization_synth.rpt]

opt_design
place_design
route_design

write_checkpoint -force [file join $out_dir post_route.dcp]
report_timing_summary -file [file join $out_dir timing_summary.rpt]
report_utilization    -file [file join $out_dir utilization.rpt]
report_drc            -file [file join $out_dir drc.rpt]

set_property BITSTREAM.CONFIG.SPI_BUSWIDTH 4 [current_design]
set_property BITSTREAM.CONFIG.CONFIGRATE 22 [current_design]
write_bitstream -force [file join $out_dir ${top}.bit]
puts "INFO: bitstream written to [file join $out_dir ${top}.bit]"
