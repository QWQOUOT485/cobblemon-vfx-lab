# Wide Pearl 普通進化過場 0.1.3-dev

[演出目標](../../docs/evolution-cinematic/direction.md) · [待驗收項目](../../docs/evolution-cinematic/roadmap.md)

這是獨立的 Fabric **客戶端測試版**。在測試實例的 `mods` 放入一份 `pearl-cinema-dev.jar`，保留現有 `cobblemon-evolution-vfx.jar`（v4）和 Cobblemon 本體。關閉遊戲後移除過場 JAR 即可回退。不要把 `local/lab`、實驗用探針或存檔裝進整合包。

本版加入[通用取景與光殼](../../docs/evolution-cinematic/framing.md)、水平底環與單人地面走動限制。遠端多人仍由伺服器控制移動。用 `-Dpearl.allowWalk=true` 可關閉走動限制，`-Dpearl.nativeShell=true` 或 `-Dpearl.nativeRings=true` 可分別停用場上光殼或圓環補正。下方 Test06、07 為初版歷史紀錄。

## 操作

在摘要頁確認普通進化。場上已有實體時，接受訊號才啟動入鏡，借用原生動畫和 v4 粒子。在球內時，先保存舊外觀，等同一 UUID 的物種和型態符合選擇結果，再用隊伍模型播放約 7.2 秒的展示。兩條路都沿用原本的進化請求。球內的伺服器換形會先於演出完成。

按 Backspace 可跳過，Esc 或失焦也會退出。跳過只停止本機演出。過場期間世界繼續運作，請先到安全位置測試。

以下為啟動器 JVM 參數。預設有短暫全畫面高反差，想避免全螢幕閃光可在首次啟動前設定 `-Dpearl.impact=false`。v4 本身仍有局部閃光。

| 參數 | 效果 |
|---|---|
| `-Dpearl.enabled=false` | 停用兩條過場 |
| `-Dpearl.camera=false` | 停用場上鏡頭接管及其全畫面特效 |
| `-Dpearl.fixed=true` | 場上停用環繞和後座，仍會跟隨、調整取景及進出鏡 |
| `-Dpearl.impact=reduced` 或 `false` | 兩者目前都停用全畫面合成與場上後座，保留局部粒子 |
| `-Dpearl.timing=auto` | 場上預設優先用同實體的煙爆或衝擊粒子。未觀測到根粒子時可用動畫時鐘。strict 只用粒子，clock 只用時鐘 |
| `-Dpearl.trace=true` | 在客戶端日誌搜尋 `[pearl]`，預設不輸出 |

## 建置與重查

Windows、Python 3.11+、JDK 21。使用已啟動過一次的 Minecraft 1.21.1 Fabric 版本目錄，需有同名 JSON、JAR、上層啟動器 libraries、Fabric 的 client-intermediary.jar、Cobblemon 1.8.4 與 Fabric Language Kotlin。整合測試另裝 Fabric API。全畫面合成使用 GLSL 1.50，只有支援獨立取樣器時才切換取樣器。

```powershell
python -X utf8 build.py "D:\path\to\.minecraft\versions\instance" "C:\path\to\jdk-21\bin"
```

建置會執行 DirectorTest 與 CueTest，輸出 `local/pearl-cinema-dev.jar`。若需重製影片，另安裝 Pillow 與 imageio-ffmpeg。將客戶端輸出的毫秒時間戳 PNG 放在獨立資料夾，以下數字依次為相對首張的起點、首張黑白畫格、終點。

```powershell
python -X utf8 review.py local/frames 1482 12832 15312 local/field
```

輸出無聲正常速度、8 倍慢放與六格圖。影片根據實際記錄時間選最近畫格，編碼 60 fps。拍攝時有同步 PNG 寫入成本，不能用輸出幀率評估效能。

## 測試邊界

- 狀態測試涵蓋設定的 30、60、144 fps 時間步長、掉幀、重複訊號及錯誤目標。
- 隔離單人客戶端為 960×540，無 Iris、Sodium 和 Jo。測試探針在新世界調用進化選項按鈕，走原本的進化流程。未驗證手動從摘要頁移動游標到按鍵的過程。
- 實際載入的動畫來自 cobblemon，SHA-256 前 16 碼 `94a1c9deab2308f9`。根粒子來自 `cobblemon_evolution_vfx:evolution_vfx`，前 16 碼 `958ea5adf1e56160`。
- 場上 Test07 小火龍進化為火恐龍。動畫入列後 10058 ms 收到煙爆，3 ms 後呼叫合成。緊接的合成幀間隔 24 ms，前一版在首次繪製時停了約 412 ms。這是 CPU 端事件差，未量測螢幕呈現延遲。
- Test07 煙爆重複出現但黑白合成僅一次。相對首張黑白畫格，0、23、49、73 ms 為中性黑白，100 ms 起復色。煙爆後 152 ms 偵測到換形。
- 球內 Test06 由伺服器確認換形後啟動展示，約 7.2 秒後退出。截圖在相對 0、24、47、73 ms 呈中性黑白。兩輪共用同一個 JAR，SHA-256 為 `efa77392df9015403b6de43ac340aee42864fb8672cd92700265a87bebad182e`。
- 場上用畫面中心及光球裂線，獨立角色遮罩、叫聲同步及高延遲換形保護仍待開發。尚未驗收完整整合包、Jo 鏡頭互斥、光影、多人、不同體型及超寬螢幕。
