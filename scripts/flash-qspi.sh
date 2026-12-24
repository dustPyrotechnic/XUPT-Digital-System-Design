#!/bin/bash
set -euo pipefail
board=$1
bit=$2
flash_bytes=$((16 * 1024 * 1024))

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

[[ $board == nexys_a7_100 ]] || fail "不支持的开发板：$board"
if [[ ! -r $bit ]] || ! file "$bit" | grep -q 'for xc7a100tcsg324-1 '; then
    fail "位流不存在或型号不符：$bit"
fi
mkdir -p build
openFPGALoader -b "$board" --detect 2>&1 | tee build/detect.log
[[ $(grep -c 'idcode' build/detect.log) == 1 ]] || fail '请只连接一块目标板'
grep -Eq 'model[[:space:]]+xc7a100[[:space:]]*$' build/detect.log || fail '目标不是 XC7A100T'
openFPGALoader -b "$board" --read-register STAT 2>&1 | tee build/qspi-before.log
grep -Eq '^MODE[[:space:]]+0x0*1[[:space:]]*$' build/qspi-before.log || fail '请将 JP1 设为 QSPI 并重新上电，未写入 Flash'

# Keep recovery images outside the lab's `make clean` directory.
backups="$(cd ../.. && pwd)/build/qspi-backups"
mkdir -p "$backups"
dir=$(mktemp -d "$backups/$(date +%Y%m%d-%H%M%S)-XXXXXX")
echo '>>> 备份原有 QSPI Flash（16 MiB）'
: > build/status.log
openFPGALoader -b "$board" --dump-flash --file-size "$flash_bytes" "$dir/backup.bin"
[[ -f $dir/backup.bin && $(wc -c < "$dir/backup.bin") -eq $flash_bytes ]] || fail '备份不完整，未写入 Flash'
echo "备份已保存：$dir/backup.bin"

echo '>>> 写入并校验 QSPI Flash，请勿断电或拔线'
openFPGALoader -b "$board" -f --verify "$bit"

# STAT reads use JTAG CFG_IN and can interrupt Master SPI during startup.
# Allow the full XC7A100T image to load at x1 before accessing the TAP.
echo '>>> 写入校验已完成，等待 QSPI 启动（22 秒内请勿操作 JTAG 或断电）'
sleep 22
openFPGALoader -b "$board" --read-register STAT 2>&1 | tee build/status.log
grep -Eq '^CRC Error +No CRC error' build/status.log || fail '启动 CRC 检查失败'
grep -Eq '^ID Error +No ID error' build/status.log || fail '启动器件 ID 检查失败'
if ! grep -Eq '^Done +0x1' build/status.log || ! grep -Eq '^EOS +0x1' build/status.log; then
    fail '写入校验已完成，但未检测到 Done=1、EOS=1。请勿重复固化；任务结束后按一次 PROG，等待 22 秒再检查 DONE 灯。'
fi
echo 'PASS: QSPI 回读校验通过，Done=1 EOS=1，CRC 和 ID 正常。请重新上电验证实验功能。'
