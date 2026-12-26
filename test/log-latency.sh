#!/usr/bin/env bash
# 從輸入法除錯紀錄統計耗時（需先把登錄值 HKCU\Software\ChewingTextService\DebugLog 設為 1）。
# 用法：test/log-latency.sh [紀錄檔...]      預設讀 %APPDATA%\Chewing\logs 今天的紀錄
# 輸出：每次按鍵的耗時分布、切換視窗的處理耗時、字典載入次數、使用者檔重讀／寫出次數、更新檢查次數。
# 比對的是紀錄的訊息文字，不是原始碼行號，所以原始碼搬動後仍可用。
set -euo pipefail
if [ $# -eq 0 ]; then
  set -- "$APPDATA/Chewing/logs/chewing_tip_$(date +%Y%m%d).log"
fi
cat "$@" | awk '
function pid(s){ match(s,/^\[[^]]*\]/); return substr(s,RSTART,RLENGTH) }
function bucket(d){ return (d<1)?"a   <1 ms":(d<2)?"b  1-2 ms":(d<5)?"c  2-5 ms":(d<10)?"d 5-10 ms":(d<20)?"e 10-20 ms":(d<50)?"f 20-50 ms":"g  >=50 ms" }
{
  p=pid($0)
  if ($0 ~ / on_keydown( |$)/ && $0 ~ /chewing\.rs/)      { kd[p]=$2 }
  if ($0 ~ /set composition string/ && (p in kd))        { d=($2-kd[p])/1e6; delete kd[p]; n++; sum+=d; if(d>mx)mx=d; h[bucket(d)]++; if(d>=5)slow++ }
  if ($0 ~ /thread focus: resync/)                       { tf[p]=$2 }
  if ($0 ~ /sync_keyboard_openclose/ && (p in tf))       { d=($2-tf[p])/1e6; delete tf[p]; if(d<5000){ fn++; fsum+=d; if(d>fmx)fmx=d; fh[bucket(d)]++ } }
  if ($0 ~ /Found .*static_lm\.bin/)                     { opened++ }
  if ($0 ~ /Reuse static dictionaries/)                  { reused++ }
  if ($0 ~ /user data reloaded/)                         { reloaded++ }
  if ($0 ~ /user data written/)                          { written++ }
  if ($0 ~ /Checking for update/)                        { upd++ }
  if ($0 ~ /Current version = /)                         { updnet++ }
}
END{
  if (n)  { printf "按鍵（on_keydown → 送出組字）: %d 次, 平均 %.2f ms, 最長 %.2f ms, >=5 ms 共 %d 次\n", n, sum/n, mx, slow; m=asorti(h, k); for(i=1;i<=m;i++) printf "  %s: %d\n", substr(k[i],3), h[k[i]] }
  else    print "按鍵: 沒有資料"
  if (fn) { printf "切換視窗（thread focus）: %d 次, 平均 %.2f ms, 最長 %.2f ms\n", fn, fsum/fn, fmx; m=asorti(fh, k); for(i=1;i<=m;i++) printf "  %s: %d\n", substr(k[i],3), fh[k[i]] }
  else    print "切換視窗: 沒有資料"
  printf "建立編輯器: %d 次（其中 %d 次共用已載入的字典）\n", opened, reused
  printf "使用者檔: 重讀 %d 次, 寫出 %d 次\n", reloaded, written
  printf "更新檢查: 啟動 %d 次, 實際連線 %d 次\n", upd, updnet
}'
