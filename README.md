# 方可夢＋科技整合包

提供玩家**一鍵純補丁更新（保留鍵位與個人化設定）**、**伺服器更新器／跨平台 CLI 自動同步**，以及 **Mega 進化特效資源與開發文件**。

**戰鬥同步研究**　[Roadmap](docs/battle-sync/roadmap.md) · [模組與資料包盤點](docs/battle-sync/research.md) · [同步框架提案](docs/battle-sync/design.md) · [實驗與驗收](docs/battle-sync/lab.md) · **[進化特效擴展模組](docs/evolution-vfx-mod.md)**

> **靈感來源與致謝**：本開源專案的內容基於以下原作者於 Bilibili 的分享進行靈感發想與改編，請前往原影片支持原作者：
> - **整合包靈感與基礎來自 **在职玩家JoStar**：https://www.bilibili.com/video/BV1WZUVzDEzV/
> - **招式／技能特效改編來源**：https://www.bilibili.com/video/BV1TRSYzEEDe/
> - **介面圓體字型**：[justfont open 粉圓 (`jf-openhuninn-2.1`)](https://github.com/justfont/open-huninn-font)（SIL OFL 1.1 開源授權）
>
> 本倉庫**不包含**原整合包底包，僅提供增量補丁、Rust 原生自動化更新器與改編／自製特效資源。
>
> **AI 輔助聲明**：本開源專案的更新器程式、發佈／同步工具、部分特效工具與文件皆由 AI 輔助開發與整理。

---

## 1. 給玩家：一鍵更新整合包（Rust v3.1.1）

前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載：

- **`CobblemonUpdater.exe`**（v3.1.1，Rust 原生核心 · 超夢圖示與封面 · 內嵌 open 粉圓可愛圓體）

使用方式：
1. 雙擊打開 `CobblemonUpdater.exe`，直接**拖曳資料夾進視窗**或點 **「選擇資料夾」** 指定你原本的 **`6.1`** 或 **`6.1FIX`** 整合包資料夾（最外層、`.minecraft` 或版本資料夾皆可）。
2. 視窗只會**先顯示更新內容與補丁大小，不會自動下載**。
3. 確認後點擊 **「開始下載更新」**，自動保留所有鍵位、光影／畫質、小地圖路徑點、伺服器列表、單人存檔、**自加模組**與**自勾選資源包**；已是最新或離線時可直接點擊「啟動遊戲」／「離線啟動遊戲」。

> 本倉庫**不存放 4.2 GB 整合包底包**，僅保留增量差異補丁。舊版更新器可直接透過自更新無縫升級至 Rust `v3.1.1`。

---

## 2. 給伺服器電腦：一鍵更新器（Rust v2.1.1）或跨平台 CLI／AI 同步

**方式 A（推薦管理員直接使用）：** 前往 **[Releases 最新版本](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest)** 下載 **`CobblemonServerUpdater.exe`**（v2.1.1，Rust 原生核心 · 裂空座圖示與封面 · 內嵌 open 粉圓可愛圓體）：
- 支援直接拖曳伺服器資料夾進視窗（含 `server.properties`、`mods/`），先預覽實際差異與運行中即時警示（不自動下載、不自動開服）。
- 預設勾選 **`保護既有設定 (config/)`**，硬性保護世界（支援自訂 `level-name`）、權限名單、`server.properties`、FTB 設定、`showdown/`、既有 `config/`/`defaultconfigs/` 與自加模組。
- 內建 **`模組鎖定管理`**（三欄對齊、搜尋清除、Esc 關閉、全部恢復鎖定二次確認）：以權威 `serverManagedMods`（203 個伺服端模組）精準鎖定官方伺服端模組，已解鎖項目永遠置頂，須連續 **3 次警告確認**（預設取消）才能解鎖寫入 `server_updater_keep.txt`。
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

## 3. Release 資產結構（極簡 4 檔，無散落 JSON）

目前最新版本 **`v6.1FIX.10`**（雙包自動拆分架構）：

| 檔案 | 用途 |
| --- | --- |
| `CobblemonUpdater.exe` | 玩家端增量補丁更新器（Rust **v3.1.1**，超夢圖示與封面，內嵌 open 粉圓圓體，支援拖曳資料夾、離線啟動、重新套用確認、SHA-256 驗證與安全自更新／回滾） |
| `CobblemonServerUpdater.exe` | 伺服端增量同步器（Rust **v2.1.1**，裂空座圖示與封面，內嵌 open 粉圓圓體，支援運行中即時警示、權威 `serverManagedMods`、三欄官方模組鎖定＋3次確認解鎖） |
| `metadata.zip` | 全部中繼清單打包（內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`） |
| `patch-client-*.zip` / `patch-server-*.zip` | 雙包自動拆分：玩家端僅含 `both` + `client-only`；伺服端僅含 `both` + `server-only`（純伺服端更新時玩家端靜默略過，純客戶端更新時伺服端免停服同步） |

---

## 4. 進化特效（普通進化模組與 Mega 歷史資料）

**普通進化過場（隔離測試版）**　[大型寶可夢實測與逐幀對照](docs/evolution-cinematic/size-tests.md) · [分鏡與全螢幕黑白衝擊](docs/evolution-cinematic/direction.md) · [Mega 模組研究](docs/evolution-cinematic/research.md) · [Roadmap](docs/evolution-cinematic/roadmap.md)

- **自訂特效覆蓋模組（`cobblemon-evolution-vfx.jar` `v1.3.0`，純客戶端）**：自整合包 **`v6.1FIX.10`** 起，已將以下三項特效統一整合進獨立純客戶端模組 **`cobblemon-evolution-vfx.jar`**（**方可夢進化特效擴展**），完全不修改 Cobblemon 本體 JAR（伺服器 **0 MB 免同步**）：
  1. **普通進化**：Wide Pearl v4 + Cinema 演出鏡頭（`pearl.mixins.json`）
  2. **Mega 進化**：Wide Radiance（`mega_*.particle.json` + `mega_eclipse/*.png`）
  3. **噴射火焰**：Inferno V4（`inferno.mixins.json`，含 Mega 噴火龍 X 藍焰／靈魂火焰、Y 緋紅焰與下顎即時定位）
  - 完整說明、**資源覆蓋優先權層級警告**與衝突排查腳本：請見 **[docs/evolution-vfx-mod.md](docs/evolution-vfx-mod.md)**。
- **歷史獨立包說明**：舊版 `Mega Eclipse Wide` / `Lustre` / `Radiance` / `Pearl-Evolution.zip` 請在資源包選單停用，避免覆蓋模組內建的特效。

### 歷史預覽與製作資料

下方是獨立資源包時期的版本對照。Radiance 在粉紫球體外加入雙彗星，變身後接第二圈金色衝擊波，星芒沿兩側上升。

[九秒預覽](Wide/review/radiance/04-preview.mp4) · [左舊右新對照影片](Wide/review/radiance/compare.mp4) · [特效規格](docs/art-direction.md) · [Mega 時間軸](docs/mega.md) · [新招式範本](docs/template.md)

![左為 Lustre，右為 Radiance](Wide/review/radiance/compare.png)

[歷史 Radiance 資源包](Wide/release/Mega%20Eclipse%20Wide%20Radiance.zip) · [歷史 Lustre 資源包](Wide/release/Mega%20Eclipse%20Wide%20Lustre.zip) · [Wide 原版快照](../../tree/wide-v1) · [原始產生器](../../tree/wide-original)

### 重建歷史資源包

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

---

## Roadmap（開發路線圖）

### ✅ 已完成：非特效工具鏈全面轉 Rust（`rust-tools/`）

- **`cobblemon-core`**：共用核心庫（`metadata.zip` 讀寫、BFS 補丁鏈與 `baseTag` 回退、Rayon 多執行緒 SHA-256、Zip Slip 防護、`fabric.mod.json`／雙用資料包分類、`options.txt` 智慧合併、伺服端硬性保護與動態 `level-name`、`server_updater_keep.txt`、備份與回滾、安全自更新）。
- **`cobblemon-cli`（v1.2.1）**：統一跨平台發佈與無頭同步工具（取代 PowerShell 5.1／7-Zip 腳本，支援原生檔案／資料夾選擇視窗、完整目錄比對、單檔快推、重複推送防呆、`--protect-configs true/false`、純伺服端補丁 `0 MB` 玩家下載、`server-check --json`、`server-sync`、`server-rollback`）。
- **`CobblemonUpdater.exe`（v3.1.1）**：玩家端原生 Rust GUI（超夢主題、內嵌 `jf-openhuninn-2.1` 圓體字型，支援拖曳資料夾、離線啟動、開啟資料夾、重新檢查與重新套用確認）。
- **`CobblemonServerUpdater.exe`（v2.1.1）**：伺服端原生 Rust GUI（裂空座主題、內嵌 `jf-openhuninn-2.1` 圓體字型、運行中即時警示、三欄對齊 `模組鎖定管理` 已解鎖置頂＋3 次警告確認）。

### 🔜 轉 Rust 後的下一階段目標（Post-Rust Goals）

1. **GitHub Actions 自動跨平台 CI/CD**：自動建置 Windows／Linux 執行檔、執行單元與整合測試，並自動產出 SHA-256 發佈至 Release。
2. **Linux 伺服器原生部署與 GSM 面板深度整合**：串接 `cobblemon-cli server-sync --json`，支援面板一鍵檢查差異、安全停服同步與回滾。
3. **斷點續傳與壓縮加速**：評估 zstd 補丁壓縮與 HTTP Range 斷點續傳，進一步縮短大型模組更新等待時間。
4. **正式服效能與世界生成最佳化**：獨立量測與驗收 TerraBlender 1.21.1 地表規則效能修補，以及 `cobblemon:habitats/abandoned_fortress` 越界生成相容性問題。
5. **特效管線持續擴充**：持續維護與新增 `Wide/`、`Inferno/` 等招式／Mega 進化特效資源與實機驗收紀錄。
