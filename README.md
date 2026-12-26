# 方可夢＋科技整合包

提供玩家**一鍵純補丁更新（保留鍵位與個人化設定）**、**伺服器 AI 自動同步清單**，以及 **Mega 進化特效資源與開發文件**。

**戰鬥同步研究**　[Roadmap](docs/battle-sync/roadmap.md) · [模組與資料包盤點](docs/battle-sync/research.md) · [同步框架提案](docs/battle-sync/design.md) · [實驗與驗收](docs/battle-sync/lab.md)

> **靈感來源與致謝**：本開源專案的內容基於以下原作者於 Bilibili 的分享進行靈感發想與改編，請前往原影片支持原作者：
> - **整合包靈感與基礎來自 **在职玩家JoStar**：https://www.bilibili.com/video/BV1WZUVzDEzV/
> - **招式／技能特效改編來源**：https://www.bilibili.com/video/BV1TRSYzEEDe/
>
> 本倉庫**不包含**原整合包底包，僅提供增量補丁、自動化更新器與改編／自製特效資源。
>
> **AI 輔助聲明**：本開源專案的更新器程式、發佈／同步腳本、部分特效工具與文件皆由 AI 輔助開發與整理。

---

## 1. 給玩家：一鍵更新整合包

前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載：

- **`CobblemonUpdater.exe`**（v2.3.1，超夢圖示與封面）

使用方式：
1. 雙擊打開 `CobblemonUpdater.exe`，點 **「選擇資料夾」** 指定你原本的 **`6.1`** 或 **`6.1FIX`** 整合包資料夾（最外層、`.minecraft` 或版本資料夾皆可）。
2. 視窗只會**先顯示更新內容與補丁大小，不會自動下載**。
3. 確認後點擊 **「開始下載更新」**，自動保留所有鍵位、光影／畫質、小地圖路徑點、伺服器列表、單人存檔、**自加模組**與**自勾選資源包**。

> 本倉庫**不存放 4.2 GB 整合包底包**，僅保留單一最新 Release 與純增量差異補丁。

---

## 2. 給伺服器電腦：一鍵更新器或 AI 自動同步

**方式 A（推薦管理員直接使用）：** 前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載 **`CobblemonServerUpdater.exe`**（v1.3.0，裂空座圖示與封面）：
- 選擇伺服器根目錄（含 `server.properties`、`mods/`），先預覽實際差異（不自動下載、不自動開服）。
- 預設勾選 **`保護既有設定 (config/)`**，硬性保護世界、權限名單、`server.properties`、FTB 設定、`showdown/`、既有 `config/`/`defaultconfigs/` 與自加模組。
- 內建 **`模組鎖定管理`**：以權威 `serverManagedMods` 精準鎖定全部官方伺服端模組（不再混入純客戶端模組），須連續 **3 次警告確認**才能解鎖寫入 `server_updater_keep.txt`。
- 同步前自動備份、驗證 SHA-256，支援「還原上次備份」與安全自更新；完成後至 GSM 面板開服即可。

**方式 B（交給伺服器電腦的 AI 自動同步）：** 把以下這一句直接交給運行伺服器的電腦上的 AI 即可：

```text
請下載並嚴格依照這份文件同步伺服器：
https://raw.githubusercontent.com/QWQOUOT485/lets-go-cobblemon-tech/main/docs/SERVER_AI_README.md
```

固定端點（最新 Release）：
- 伺服器同步 SOP：[docs/SERVER_AI_README.md](docs/SERVER_AI_README.md)（raw：[`SERVER_AI_README.md`](https://raw.githubusercontent.com/QWQOUOT485/lets-go-cobblemon-tech/main/docs/SERVER_AI_README.md)）
- 封裝中繼檔：[`metadata.zip`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/metadata.zip)（內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`）

---

## 3. Release 資產結構（極簡 5 檔，無散落 JSON）

| 檔案 | 用途 |
| --- | --- |
| `CobblemonUpdater.exe` | 玩家端增量補丁更新器（v2.3.1，超夢圖示與封面，內建 SHA-256 驗證與安全自更新／回滾） |
| `CobblemonServerUpdater.exe` | 伺服端增量同步器（v1.3.0，裂空座圖示與封面，支援權威 `serverManagedMods`、官方模組鎖定＋3次確認解鎖） |
| `metadata.zip` | 全部中繼清單打包（內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`） |
| `patch-v6.1-to-v6.1FIX.3.zip` | 整合差異補丁（給 `v6.1` 玩家一次升到最新） |
| `patch-hotfix-v6.1FIX.3.zip` | 單模組快更補丁（給 `v6.1FIX.1`／`v6.1FIX.2` 玩家與伺服器） |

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
