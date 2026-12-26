# 方可夢＋科技整合包

這個倉庫發布「方可夢＋科技」Cobblemon 整合包，提供 Windows 更新器、整合包檔案和更新清單，也收錄 Mega 進化特效資源與製作文件。

## 整合包下載

[查看最新版與發布說明](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest) · [歷史版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases)

Windows 玩家可從 Release 的附件下載 `CobblemonUpdater.exe`。發布版支援一鍵下載安裝與增量更新，並保護個人化設定。各版本的下載檔案以 Release 頁面為準。

## Mega 進化特效

目前版本為 [Mega Eclipse Wide Lustre](Wide/release/Mega%20Eclipse%20Wide%20Lustre.zip)。以 Wide 的日夜雙視角影片作為美術基準，保留粉紫球體、旋轉金環、黑白衝擊和最後的 Mega 標記。原始產生器保存在 `wide-original` 標籤。

[九秒預覽](Wide/review/lustre/04-preview.mp4) · [左舊右新對照影片](Wide/review/lustre/compare.mp4) · [特效規格](docs/art-direction.md) · [Mega 時間軸](docs/mega.md) · [新招式範本](docs/template.md)

![左為 Wide，右為 Lustre](Wide/review/lustre/compare.png)

## 安裝與還原

將 [Lustre 資源包](Wide/release/Mega%20Eclipse%20Wide%20Lustre.zip) 放入遊戲實例的 `resourcepacks`，在資源包畫面啟用，並排在其他修改 Mega 粒子的資源包上方。一次只啟用一版 Wide。要還原時停用 Lustre，改用 [Wide 原版](Wide/archive/wide-v1/Mega%20Eclipse%20Wide.zip)。完整原版快照見 `wide-v1` 標籤。

## 在本機重建

使用 Python 3.11 以上版本，在專案根目錄執行。第二行的引號內填入本機的 Mega Showdown JAR 路徑。

```powershell
py -m pip install -r Wide/requirements.txt
py Wide/build.py "D:\Game\mods\mega_showdown.jar"
```

參考環境為 Minecraft 1.21.1、Cobblemon 1.8.4、Mega Showdown 1.4+1.8.4。產生器會從本機 JAR 讀取原版事件和預覽用圖示。驗證完成後，資源包會輸出到 `Wide/Mega Eclipse Wide Lustre.zip`。

## 改哪裡

| 需求 | 入口 |
|---|---|
| 微調金色掃光與星芒 | `Wide/lustre.py` 的 `CFG` 與 `polish` |
| 改輪廓、配色、每格圖案 | `Wide/build.py` 的 `tile` 與色票 |
| 改尺寸、錨點和時間 | `LAYERS`、`OUTER_EMITTERS` 與 `build_additive_root` |
| 核對遊戲資源 | `export_pack`、`validate_pack` |
| 更新離線預覽 | `preview_frame`、`generate_previews` |

預覽把實際輸出的特效圖集疊在簡化模型上。球體遮擋、遊戲原粒子和光影效果均為近似。實機驗收要另記遊戲版本、光影、距離和截圖。
