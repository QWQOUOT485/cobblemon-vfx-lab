# 方可夢＋科技整合包

提供玩家**一鍵純補丁更新（保留鍵位與個人化設定）**、**伺服器更新器／跨平台 CLI 自動同步**，以及 **Mega 進化特效資源與開發文件**。

**相關文件**　**[進化特效擴展模組](docs/evolution-vfx-mod.md)** · **[招式特效製作與驗收規範（v2.0）](reports/prism-battle-vfx/production-standard.md)** · **[伺服器 AI 同步手冊](docs/SERVER_AI_README.md)** · **[對戰特效歷史研究報告](reports/prism-battle-vfx/README.md)** · **[全特效模組願景與路線圖](ROADMAP.md)**

> **靈感來源與致謝**：本開源專案的內容基於以下原作者於 Bilibili 的分享進行靈感發想與改編，請前往原影片支持原作者：
> - **整合包靈感與基礎來自 **在职玩家JoStar**：https://www.bilibili.com/video/BV1WZUVzDEzV/
> - **招式／技能特效改編來源**：https://www.bilibili.com/video/BV1TRSYzEEDe/
> - **介面圓體字型**：[justfont open 粉圓 (`jf-openhuninn-2.1`)](https://github.com/justfont/open-huninn-font)（SIL OFL 1.1 開源授權）
>
> 本倉庫**不包含**原整合包底包，僅提供增量補丁、Rust 原生自動化更新器與改編／自製特效資源。
>
> **AI 輔助聲明**：本開源專案的更新器程式、發佈／同步工具、部分特效工具與文件皆由 AI 輔助開發與整理。

---

兩端開場都可以按 **Esc、Enter、空白鍵** 或點「略過」。勾選「下次略過」會記住選擇，之後可點右上角的紫白球重播。啟用 Windows 減少動態效果或使用 `--software` 時，預設略過開場。

## 1. 給玩家：一鍵更新整合包（Rust v3.2.0）

前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載：

- **`CobblemonUpdater.exe`**（v3.2.0，Rust 原生核心 · 超夢圖示與封面 · 內嵌 open 粉圓可愛圓體）

使用方式：
1. 雙擊打開 `CobblemonUpdater.exe`，直接**拖曳資料夾進視窗**或點 **「選擇資料夾」** 指定你原本的 **`6.1`** 或 **`6.1FIX`** 整合包資料夾（最外層、`.minecraft` 或版本資料夾皆可）。
2. 視窗只會**先顯示更新內容與補丁大小，不會自動下載**。
3. 確認後點擊 **「開始下載更新」**，自動保留所有鍵位、光影／畫質、小地圖路徑點、伺服器列表、單人存檔、**自加模組**與**自勾選資源包**；已是最新或離線時可直接點擊「啟動遊戲」／「離線啟動遊戲」。

> 本倉庫**不存放 4.2 GB 整合包底包**，僅保留增量差異補丁。舊版更新器可直接透過自更新無縫升級至 Rust `v3.2.0`。

---

## 2. 給伺服器電腦：一鍵更新器（Rust v2.2.0）或跨平台 CLI／AI 同步

**方式 A（推薦管理員直接使用）：** 前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載 **`CobblemonServerUpdater.exe`**（v2.2.0，Rust 原生核心 · 裂空座圖示與封面 · 內嵌 open 粉圓可愛圓體）：
- 支援直接拖曳伺服器資料夾進視窗（含 `server.properties`、`mods/`），先預覽實際差異與運行中即時警示（不自動下載、不自動開服）。
- 預設勾選 **`保護既有設定 (config/)`**，硬性保護世界（支援自訂 `level-name`）、權限名單、`server.properties`、FTB 設定、`showdown/`、既有 `config/`/`defaultconfigs/` 與自加模組。
- 內建 **`模組鎖定管理`**（三欄對齊、搜尋清除、Esc 關閉、全部恢復鎖定二次確認）：以權威 `serverManagedMods`（本版共 204 個伺服端模組）精準鎖定官方伺服端模組，已解鎖項目永遠置頂，須連續 **3 次警告確認**（預設取消）才能解鎖寫入 `server_updater_keep.txt`。
- 同步前自動備份、驗證 SHA-256，支援「開啟資料夾」、「還原上次備份」與安全自更新；完成後至 GSM 面板開服即可。

**方式 B（無頭 CLI，Windows／Linux 皆適用）：** 使用 `rust-tools/` 編譯出的 `cobblemon-cli`（v1.2.1），支援互動式資料夾／多檔原生選擇視窗（Windows）、重複推送防呆、`--protect-configs true/false`、`server-check --json`、`server-sync`、`server-rollback` 與 `verify-manifest`，方便整合至 Linux 伺服器或 GSM 面板。

**方式 C（交給伺服器電腦的 AI 自動同步）：** 把以下這一句直接交給運行伺服器的電腦上的 AI 即可：

```text
請下載並嚴格依照這份文件同步伺服器：
https://raw.githubusercontent.com/QWQOUOT485/lets-go-cobblemon-tech/main/docs/SERVER_AI_README.md
```

固定端點（最新 Release）：
- 伺服器同步 SOP：[docs/SERVER_AI_README.md](docs/SERVER_AI_README.md)（raw：[`SERVER_AI_README.md`](https://raw.githubusercontent.com/QWQOUOT485/lets-go-cobblemon-tech/main/docs/SERVER_AI_README.md)）
- 封裝中繼檔：[`metadata.zip`](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/metadata.zip)（內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`）

---

## 3. Release 資產結構

**`v6.1FIX.13`** 更新玩家端與伺服器端工具，包含兩個 EXE 與 `metadata.zip`。此版無遊戲檔案變動，沿用上一版的遊戲檔案索引。只有需要套用遊戲檔案時才會提供對應的補丁 ZIP。

| 檔案 | 用途 |
| --- | --- |
| `CobblemonUpdater.exe` | 玩家端增量補丁更新器（Rust **v3.2.0**，超夢圖示與封面，內嵌 open 粉圓圓體，支援拖曳資料夾、離線啟動、重新套用確認、SHA-256 驗證與安全自更新／回滾） |
| `CobblemonServerUpdater.exe` | 伺服端增量同步器（Rust **v2.2.0**，裂空座圖示與封面，內嵌 open 粉圓圓體，支援運行中即時警示、權威 `serverManagedMods`、三欄官方模組鎖定＋3次確認解鎖） |
| `metadata.zip` | 全部中繼清單打包（內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`） |
| `patch-client-*.zip` / `patch-server-*.zip` | 雙包自動拆分：玩家端僅含 `both` + `client-only`；伺服端僅含 `both` + `server-only`（純伺服端更新時玩家端靜默略過，純客戶端更新時伺服端免停服同步） |

---

## 4. 進化特效模組與重建工具

- **自訂特效覆蓋模組（`cobblemon-evolution-vfx.jar` `v1.3.0`，純客戶端）**：自整合包 **`v6.1FIX.10`** 起，已將以下三項特效統一整合進獨立純客戶端模組 **`cobblemon-evolution-vfx.jar`**（**方可夢進化特效擴展**），完全不修改 Cobblemon 本體 JAR（伺服器 **0 MB 免同步**）：
  1. **普通進化**：Wide Pearl v4 + Cinema 演出鏡頭（`pearl.mixins.json`）
  2. **Mega 進化**：Wide Radiance（`mega_*.particle.json` + `mega_eclipse/*.png`）
  3. **噴射火焰**：Inferno V4（`inferno.mixins.json`，含 Mega 噴火龍 X 藍焰／靈魂火焰、Y 緋紅焰與下顎即時定位）
  - 完整說明、**資源覆蓋優先權層級警告**與衝突排查腳本：請見 **[docs/evolution-vfx-mod.md](docs/evolution-vfx-mod.md)**。
- **歷史獨立包說明**：舊版 `Mega Eclipse Wide` / `Lustre` / `Radiance` / `Pearl-Evolution.zip` 請在資源包選單停用，避免覆蓋模組內建的特效。

### 重建歷史 Mega 資源包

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

---

## 開發路線圖與規格文件

為維持公開 GitHub 倉庫精簡，公開總規範集中於 [AGENTS.md](AGENTS.md)、[ROADMAP.md](ROADMAP.md) 與 [reports/prism-battle-vfx/production-standard.md](reports/prism-battle-vfx/production-standard.md)；內部單招規格書、實驗數據與預覽影片／截圖集中存放於本機工作區（`D:\寶可夢工作\ROADMAP.md` 與 `D:\寶可夢工作\07_規劃與規格\`）。
