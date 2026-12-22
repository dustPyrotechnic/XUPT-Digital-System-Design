#!/bin/bash
set -euo pipefail
board=$1
bit=$2
if [[ ! -r $bit ]] || ! file "$bit" | grep -q 'for xc7a100tcsg324-1 '; then
    echo "位流不存在或型号不符：$bit" >&2
    exit 1
fi
openFPGALoader -b "$board" --detect 2>&1 | tee build/detect.log
grep -Eq 'model[[:space:]]+xc7a100([[:space:]]|$)' build/detect.log
[[ $(grep -c 'idcode' build/detect.log) == 1 ]]
openFPGALoader -b "$board" -m "$bit"
openFPGALoader -b "$board" --read-register STAT 2>&1 | tee build/status.log
for field in Done EOS; do grep -Eq "^$field +0x1" build/status.log; done
grep -Eq '^CRC Error +No CRC error' build/status.log
grep -Eq '^ID Error +No ID error' build/status.log
echo 'PASS: SRAM configured, Done=1 EOS=1, CRC and ID OK'
