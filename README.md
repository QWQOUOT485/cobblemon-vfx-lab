# 方可夢＋科技整合包

提供玩家**一鍵純補丁更新（保留鍵位與個人化設定）**、**伺服器 AI 自動同步清單**，以及 **Mega 進化特效資源與開發文件**。

---

## 1. 給玩家：一鍵更新整合包

前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載：

- **`CobblemonUpdater.exe`**（v2.2.2，超夢圖示與封面）

使用方式：
1. 雙擊打開 `CobblemonUpdater.exe`，點 **「選擇資料夾」** 指定你原本的 **`6.1`** 或 **`6.1FIX`** 整合包資料夾（最外層、`.minecraft` 或版本資料夾皆可）。
2. 視窗只會**先顯示更新內容與補丁大小，不會自動下載**。
3. 確認後點擊 **「開始下載更新」**，自動保留所有鍵位、光影／畫質、小地圖路徑點、伺服器列表、單人存檔、**自加模組**與**自勾選資源包**。

> 本倉庫**不存放 4.2 GB 整合包底包**，僅提供純增量差異補丁（目前單一整合補丁 `patch-v6.1-to-v6.1FIX.1.zip`）。

---

## 2. 給伺服器電腦：一鍵更新器或 AI 自動同步

**方式 A（推薦管理員直接使用）：** 前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載 **`CobblemonServerUpdater.exe`**（v1.0.0，裂空座圖示與封面）：
- 選擇伺服器根目錄（含 `server.properties`、`mods/`），先預覽實際差異（不自動下載、不自動開服）。
- 預設勾選 **`保護既有設定檔 (config/)`**，硬性保護世界、權限名單、`server.properties`、FTB 設定、`showdown/`、既有 `config/`/`defaultconfigs/`、自加模組與 `server_updater_keep.txt`。
- 同步前自動備份、驗證 SHA-256，支援「還原上次備份」與安全自更新；完成後至 GSM 面板開服即可。

**方式 B（交給伺服器電腦的 AI 自動同步）：** 把以下這一句直接交給運行伺服器的電腦上的 AI 即可：

```text
請下載並嚴格依照這份文件同步伺服器：
https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/SERVER_AI_README.md
```

固定下載端點（最新 Release）：
- 伺服器同步 SOP：[`SERVER_AI_README.md`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/SERVER_AI_README.md)（倉庫副本：[docs/SERVER_AI_README.md](docs/SERVER_AI_README.md)）
- 差異說明清單：[`server-sync.md`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/server-sync.md)
- 機器可讀差異檔：[`diff-summary.json`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/diff-summary.json)
- 啟動器清單：[`manifest.json`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/manifest.json)
- 完整基準索引：[`file-index.json`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/file-index.json)

---

## 3. Release 資產結構

| 檔案 | 用途 |
| --- | --- |
| `CobblemonUpdater.exe` | 玩家端增量補丁更新器（v2.2.2，超夢圖示與封面，內建 SHA-256 驗證與安全自更新／回滾） |
| `CobblemonServerUpdater.exe` | 伺服端增量同步器（v1.0.0，裂空座圖示與封面，硬性保護所有既有設定／世界與安全自更新／回滾） |
| `patch-v6.1-to-v6.1FIX.1.zip` | 單一整合差異補丁（`v6.1` → `v6.1FIX.1`） |
| `manifest.json` | 啟動器讀取的版本、補丁與更新日誌 |
| `file-index.json` | 最新版完整檔案 SHA-256 基準索引 |
| `diff-summary.json` | 雙端／純客戶端分類結果與 SHA-256（供伺服器 AI 比對） |
| `server-sync.md` | 伺服器必同步／必刪除／純客戶端略過總表 |
| `SERVER_AI_README.md` | 伺服器 AI 專用標準操作手冊（PowerShell 5.1 範例） |

---

## 4. Mega 進化特效（Mega Eclipse Wide Radiance）

目前版本為 [Mega Eclipse Wide Radiance](Wide/release/Mega%20Eclipse%20Wide%20Radiance.zip)。粉紫球體外新增雙彗星，變身後接第二圈金色衝擊波，星芒沿兩側上升。原始產生器保存在 `wide-original` 標籤。

[九秒預覽](Wide/review/radiance/04-preview.mp4) · [左舊右新對照影片](Wide/review/radiance/compare.mp4) · [特效規格](docs/art-direction.md) · [Mega 時間軸](docs/mega.md) · [新招式範本](docs/template.md)

![左為 Lustre，右為 Radiance](Wide/review/radiance/compare.png)

### 安裝與還原

將 [Radiance 資源包](Wide/release/Mega%20Eclipse%20Wide%20Radiance.zip) 放入遊戲實例的 `resourcepacks`，在資源包畫面啟用，並排在其他修改 Mega 粒子的資源包上方。一次只啟用一版 Wide。要還原時停用 Radiance，改用 [Lustre](Wide/release/Mega%20Eclipse%20Wide%20Lustre.zip) 或 [Wide 原版](Wide/archive/wide-v1/Mega%20Eclipse%20Wide.zip)。完整原版快照見 `wide-v1` 標籤。

### 在本機重建

使用 Python 3.11 以上版本，在專案根目錄執行。第二行的引號內填入本機的 Mega Showdown JAR 路徑。

```powershell
py -m pip install -r Wide/requirements.txt
py Wide/build.py "D:\Game\mods\mega_showdown.jar"
```

參考環境為 Minecraft 1.21.1、Cobblemon 1.8.4、Mega Showdown 1.4+1.8.4。產生器會從本機 JAR 讀取原版事件和預覽用圖示。驗證完成後，資源包會輸出到 `Wide/Mega Eclipse Wide Radiance.zip`。

| 需求 | 入口 |
| --- | --- |
| 調整雙彗星、地面光芒與衝擊波 | [radiance.py](Wide/radiance.py) |
| 微調金色掃光與星芒 | `Wide/lustre.py` 的 `CFG` 與 `polish` |
| 改輪廓、配色、每格圖案 | `Wide/build.py` 的 `tile` 與色票 |
| 改尺寸、錨點和時間 | `LAYERS`、`OUTER_EMITTERS` 與 `build_additive_root` |
| 核對遊戲資源 | `export_pack`、`validate_pack` |
| 更新離線預覽 | `preview_frame`、`generate_previews` |

預覽把實際輸出的特效圖集疊在簡化模型上。球體遮擋、遊戲原粒子和光影效果均為近似。實機驗收要另記遊戲版本、光影、距離和截圖。
