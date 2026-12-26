# 方可夢整合包 — 伺服器端 AI 自動同步 SOP

> **對象**：本文件專為**獨立運行 Minecraft 伺服器的電腦上的 AI Agent** 撰寫。
> 人類管理員不需要讀懂細節，只要把本檔或網址交給那台電腦的 AI，要求它「嚴格依本 README 同步伺服器到最新版」即可。

---

## 0. 一鍵工具（推薦人類管理員／Linux／GSM 使用）

除了交給 AI 手動執行外，現在也可以直接使用 **Rust 原生工具鏈**（零相依、內建 SHA-256 驗證與備份回滾）：

- **GUI 伺服器更新器 `CobblemonServerUpdater.exe`**（中文檔名：`方可夢伺服器更新器.exe`，Rust **`v2.0.1`**，裂空座圖示與封面，內嵌 open 粉圓圓體）：
  - 固定下載網址：`https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/CobblemonServerUpdater.exe`
  - **開啟不會自動下載，也不會自動啟動伺服器**（請在同步完成後至 GSM 面板開服）。
  - **嚴格不覆蓋既有設定**：硬性保護 `server.properties`、世界目錄（自動讀取 `level-name`）、`ops.json`、`whitelist.json`、`banned-*.json`、`eula.txt`、`config/ftbessentials.snbt`、`defaultconfigs/ftbessentials-server.snbt`、`logs/`、`crash-reports/`、`backups/`、`*.bat`/`*.sh`、`server.jar`、`fabric-server-*.jar`、`showdown/`、自加模組，以及選用的 `server_updater_keep.txt`；且預設勾選 **`保護既有設定 (config/)`**，永不覆蓋或刪除任何既有 `config/` 或 `defaultconfigs/` 檔案。
  - 內建 **`模組鎖定管理`** 視窗：以權威 `serverManagedMods`（202 個官方伺服端模組）強制鎖定官方項目，**已解鎖項目永遠置頂**，須連續 **3 次警告確認**（預設取消）才能解鎖寫入 `server_updater_keep.txt`；管理員自加的非官方模組會自動保留。
  - 內建異動前自動備份、**還原上次備份**與安全自更新（舊版 C# `v1.3.0` 可直接無縫升級至 Rust `v2.0.1`）。
- **跨平台無頭 CLI `cobblemon-cli`（`v1.0.0`，支援 Windows / Linux）**：位於本倉庫 `rust-tools/`，支援 `server-check --json`、`server-sync`、`server-rollback`、`verify-manifest`，方便整合至 Linux 伺服器或 GSM 面板。

---

## 1. 固定遠端來源（GitHub Releases）

- **公開倉庫**：`QWQOUOT485/lets-go-cobblemon-tech`
- **固定下載端點（請在 URL 後方加 `?t=<隨機數字或時間戳>` 避開 CDN 快取）**：
  - `https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/latest/download/metadata.zip`（**封裝中繼包**，內含 `manifest.json`、`diff-summary.json`、`file-index.json`、`server-sync.md`）
  - `https://raw.githubusercontent.com/QWQOUOT485/lets-go-cobblemon-tech/main/docs/SERVER_AI_README.md`（本文件雲端副本）

---

## 2. 本整合包的關鍵架構（非常重要，切勿只更新 `mods/`！）

1. **`config/global_packs.toml` 已將 `resourcepacks/` 設為伺服器全域資料包來源（`[datapacks].required`）。**
   - `resourcepacks/` 內有 **21 個雙用資源／資料包 `.zip`（同時含 `data/` 與 `assets/`）**，例如：
     - `resourcepacks/Stronger-Greninja-1.1.1-balanced.zip`
     - `resourcepacks/§eJoStar§c大集合§b1.8专用.zip`
   - 這些含 `data/` 的包會直接影響智蛙機制、拓展 Mega 進化與魔改邏輯，**伺服器必須同步**！
   - 純視覺資源包（僅含 `assets/`，例如 `resourcepacks/Mega Eclipse Wide Radiance.zip`）則屬於 `client-only`，伺服器略過（註：舊版 `Mega_Eclipse_Wide_Lustre.zip` 已整合進 `san-cobblemon招式技能.jar` 並於 `v6.1FIX.5` 移除）。
2. **其他影響伺服端的層級**：
   - `mods/*.jar`：`fabric.mod.json` 內 `environment` 為 `"*"`、`server` 或未指定者必須同步；`environment == "client"`（例如 `jo-battle-hud-compat-*.jar`、`jo-performance-*.jar`）伺服器略過。
   - `config/`：非純客戶端的共通設定與語言檔必須同步（例如 `config/c2me.toml`、`config/global_packs.toml`、`config/modernfix-mixins.properties`、`config/packetfixer.properties`、`config/undergroundmining/language/chinese.json`、`config/ftbquests/quests/lang/zh_cn.snbt` 等）。
   - `showdown/`：**Cobblemon 啟動時會自動生成／升級的執行期對戰引擎目錄**，無須手動同步（舊清單若仍列出 `showdown/`，請略過或僅供開服前參考）。
   - `global_packs/`、`datapacks/`、`kubejs/`、`defaultconfigs/`（受保護檔除外）：必須同步。
3. **只更新 `mods/` 不算更新完成！** 若伺服器先前僅同步過 `mods/`，請務必執行第 5 節的「首次全面查漏補缺（SHA-256 逐檔比對）」。

---

## 3. 絕對禁止覆蓋／刪除的伺服器受保護路徑

在任何情況下都**不得**覆蓋或刪除以下項目：

- `server.properties`
- `world/`（以及任何自訂世界資料夾）
- `ops.json`、`whitelist.json`、`banned-players.json`、`banned-ips.json`
- `eula.txt`
- `config/ftbessentials.snbt`（伺服器自訂指令與 RTP 冷卻規則）
- `defaultconfigs/ftbessentials-server.snbt`
- `logs/`、`crash-reports/`、`backups/`
- 伺服器啟動腳本（`*.bat` / `*.sh`）與伺服器核心（`fabric-server-*.jar`、`server.jar`）
- 伺服器管理員自行安裝且**不在** `serverActions.deleteOnServer` 內的模組或插件

> 同時，**絕不要**套用 `diff-summary.json` 內 `clientOnlyChanges`（如 `options.txt`、`shaderpacks/*`、純客戶端 `.jar`、純視覺資源包、客戶端 UI 設定）與 `serverActions.serverProtectedSkipped` 列的任何檔案。

---

## 4. `diff-summary.json`（schemaVersion 2）結構說明

相容以下兩種格式（未來單段發佈為 `patch`，多段補丁鏈如 `v6.1FIX.1` 為 `patches`）：

```json
{
  "schemaVersion": 2,
  "fromTag": "v6.1",
  "toTag": "v6.1FIX.1",
  "patch": { "fileName": "...", "url": "...", "sha256": "...", "size": 123 },
  "patches": [
    { "fromTag": "v6.1", "toTag": "v6.1FIX", "fileName": "patch-v6.1-to-v6.1FIX.zip", "url": "...", "sha256": "...", "size": 72592170 },
    { "fromTag": "v6.1FIX", "toTag": "v6.1FIX.1", "fileName": "patch-v6.1FIX-to-v6.1FIX.1.zip", "url": "...", "sha256": "...", "size": 239775918 }
  ],
  "serverActions": {
    "applyFromPatch": [
      {
        "sourcePatch": "patch-v6.1-to-v6.1FIX.zip",
        "path": "resourcepacks/Stronger-Greninja-1.1.1-balanced.zip",
        "change": "added",
        "category": "resourcepacks",
        "scope": "both",
        "reason": "雙用資源/資料包（含 data/...）",
        "sha256": "<64-hex>",
        "size": 2590000
      }
    ],
    "deleteOnServer": [
      {
        "sourcePatch": "patch-v6.1-to-v6.1FIX.zip",
        "path": "mods/jo-ironfist-0.69.2.jar",
        "change": "deleted",
        "category": "mods",
        "scope": "both",
        "reason": "移除舊模組..."
      }
    ],
    "serverProtectedSkipped": [],
    "protectedServerPaths": ["server.properties", "world/", "..."]
  },
  "clientOnlyChanges": []
}
```

- **尋找來源補丁檔**：若單項含 `sourcePatch`，請在 `patches` 陣列中找 `fileName == sourcePatch`；若無 `sourcePatch` 則使用頂層 `patch`（或 `patches[0]`）。
- **所有路徑皆相對於伺服器根目錄**（例如 `mods/xxx.jar` → `<ServerDir>\mods\xxx.jar`）。

---

## 5. 標準執行流程（8 步驟，冪等、安全、可回滾）

1. **偵測伺服器根目錄 `<ServerDir>`**（含 `server.properties`、`mods/` 的資料夾）。
2. **下載最新中繼檔**（皆加 `?t=<Ticks>` 防快取，UTF-8 讀取）：
   - `diff-summary.json`
   - `server-sync.md`（快速檢視版本範圍與注意事項）
3. **逐檔比對 SHA-256（關鍵步驟）**：
   - 對 `serverActions.applyFromPatch` 每一項，計算 `<ServerDir>\<path>` 的小寫 SHA-256。
   - **只挑選「檔案不存在」或「SHA-256 不相符」的項目**加入待更新清單 `$toApply`。
   - 對 `serverActions.deleteOnServer` 每一項，**只挑選「伺服器上仍存在」的檔案**加入待刪除清單 `$toDelete`。
   - 若 `$toApply` 與 `$toDelete` 皆為空 → 回報「伺服器已與 `<toTag>` 完全同步，無須停服或修改」並結束！
4. **預檢與下載補丁壓縮包**：
   - 只下載 `$toApply` 實際需要用到的 `sourcePatch` 壓縮包到暫存目錄 `%TEMP%\cobblemon_srv_sync\`。
   - **強制驗證每個補丁 `.zip` 的 SHA-256**，必須與 `diff-summary.json` 內記錄的值完全一致；不符立即中止並回報！
   - 若目標網址非 `https://` 立即中止！
5. **安全存檔並停止 Minecraft 伺服器**：
   - 若伺服器正在執行（偵測 `java.exe` / `javaw.exe` 或管理面板狀態），先送出 `save-all` → 倒數通知在線玩家 → `stop`，並等待程序完全結束。
   - 切勿在伺服器運行中直接覆蓋 `.jar`、`.zip`、`config/` 或 `showdown/`！
6. **備份即將異動的檔案**：
   - 建立 `<ServerDir>\backups\sync_<toTag>_<yyyyMMddHHmmss>\`。
   - 將 `$toApply` 中「原本已存在且會被覆蓋」的檔案，以及 `$toDelete` 內的舊檔，依原本相對路徑複製一份進備份資料夾（方便秒速回滾）。
   - 將本次異動清單寫入備份資料夾的 `applied-plan.json`。
7. **精準套用與驗證（只動白名單，防 Zip Slip）**：
   - 開啟補丁 `.zip` 時使用 `[System.Text.Encoding]::UTF8`，確保中文與 `§` 檔名不亂碼。
   - 每個路徑都必須先檢查：
     - 不在受保護路徑清單內（第 3 節）。
     - `Path.GetFullPath(dest)` 必須以 `Path.GetFullPath(ServerDir) + "\"` 開頭（防止路徑穿越）。
   - 解壓覆蓋 `$toApply` 的所有檔案後，**在開服前**逐檔重算目標 SHA-256 確認與 `diff-summary.json` 一致；若任何一檔失敗，立即從步驟 6 備份還原並中止！
   - **重要：SHA-256 驗收僅於「解壓後、開服前」執行。** 伺服器啟動後，模組可能會自動重新排版／補齊設定檔欄位，且 Cobblemon 會自動升級 `showdown/`；請勿在開服後重新比對雜湊並誤判為驗收失敗。
   - 刪除 `$toDelete` 列出的舊檔（先清掉 `ReadOnly` 屬性再刪）。
   - 在 `<ServerDir>\server_sync_state.json` 記錄已同步的 `tag`、`updatedAt`、`appliedCount`、`deletedCount`。
   - 清除 `%TEMP%\cobblemon_srv_sync\` 暫存檔。
8. **重啟伺服器並健檢日誌**：
   - 啟動伺服器，監控 `<ServerDir>\logs\latest.log` 直到出現 `Done (`（開服成功）或報錯。
   - 重點檢查是否有：`Missing dependencies`、`Incompatible mod set`、`Mixin apply failed`、`Failed to load datapacks`、`ERROR`、`Crash`。
   - **正常可忽略訊息**：魔改資料包（例如 `Stronger Greninja`）因刻意覆蓋原版寶可夢檔案，載入時若出現「檔案已存在」提示但後續仍確認成功載入，屬於正常現象。
   - 若出現異常，立即整理錯誤摘要給管理員（必要時可依步驟 6 的備份還原）。

---

## 6. Windows PowerShell 5.1 參考實作（處理中文／`§`／`[` `]` 路徑）

> 執行前請確認 `<ServerDir>` 變數正確，並遵守 PowerShell 5.1 規則：勿使用 `&&`/`||`、所有路徑一律使用 `-LiteralPath`、建立目錄使用 `[System.IO.Directory]::CreateDirectory(...)`、解壓 `.zip` 指定 UTF-8 編碼。

```powershell
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -AssemblyName System.Web.Extensions

$ServerDir = "C:\請填入伺服器根目錄"   # <-- 修改為實際含 server.properties 的資料夾
$Repo = "QWQOUOT485/lets-go-cobblemon-tech"
$WorkDir = Join-Path $env:TEMP ("cobblemon_srv_sync_" + [DateTime]::UtcNow.Ticks)
[void][System.IO.Directory]::CreateDirectory($WorkDir)

$js = New-Object System.Web.Script.Serialization.JavaScriptSerializer
$js.MaxJsonLength = [int]::MaxValue

function Get-Sha256([string]$p) {
    return (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-SafeServerPath([string]$root, [string]$rel) {
    $norm = ($rel -replace '/', '\').Trim()
    if ([System.IO.Path]::IsPathRooted($norm) -or $norm.StartsWith("\")) {
        throw "Unsafe rooted path: $rel"
    }
    $fullRoot = [System.IO.Path]::GetFullPath($root).TrimEnd('\') + "\"
    $fullDest = [System.IO.Path]::GetFullPath((Join-Path $fullRoot $norm))
    if (-not $fullDest.StartsWith($fullRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Path traversal blocked: $rel"
    }
    return $fullDest
}

# 1. 下載 metadata.zip 並讀取 diff-summary.json（加時間戳防 CDN 快取）
$metaUrl = "https://github.com/$Repo/releases/latest/download/metadata.zip?t=" + [DateTime]::UtcNow.Ticks
$metaZip = Join-Path $WorkDir "metadata.zip"
$metaDir = Join-Path $WorkDir "meta"
Invoke-WebRequest -Uri $metaUrl -OutFile $metaZip -UseBasicParsing
[System.IO.Compression.ZipFile]::ExtractToDirectory($metaZip, $metaDir)
$diffPath = Join-Path $metaDir "diff-summary.json"
$diff = $js.DeserializeObject([System.IO.File]::ReadAllText($diffPath, [System.Text.Encoding]::UTF8))

# 2. 建立 patch 名稱 -> metadata 對照表（相容單包 patch 與多包 patches）
$patchMap = @{}
if ($diff.ContainsKey("patches") -and $diff["patches"]) {
    foreach ($p in $diff["patches"]) { $patchMap[[string]$p["fileName"]] = $p }
} elseif ($diff.ContainsKey("patch") -and $diff["patch"]) {
    $p = $diff["patch"]
    $patchMap[[string]$p["fileName"]] = $p
}

# 3. 逐檔比對 SHA-256，找出缺少或雜湊不符的檔案
$toApply = @()
foreach ($item in $diff["serverActions"]["applyFromPatch"]) {
    $dst = Get-SafeServerPath $ServerDir ([string]$item["path"])
    $need = (-not (Test-Path -LiteralPath $dst)) -or ((Get-Sha256 $dst) -ne ([string]$item["sha256"]).ToLowerInvariant())
    if ($need) { $toApply += $item }
}
$toDelete = @()
foreach ($item in $diff["serverActions"]["deleteOnServer"]) {
    $dst = Get-SafeServerPath $ServerDir ([string]$item["path"])
    if (Test-Path -LiteralPath $dst) { $toDelete += $item }
}

Write-Host ("TARGET={0} | NeedApply={1} | NeedDelete={2}" -f $diff["toTag"], $toApply.Count, $toDelete.Count)
if ($toApply.Count -eq 0 -and $toDelete.Count -eq 0) {
    Write-Host "Server is already fully synced!" -ForegroundColor Green
    Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
    exit 0
}

# 提示：確認伺服器已停服後，再繼續下載 patch、驗證 SHA-256、備份並解壓：
# - 依 $item["sourcePatch"] 對應 $patchMap 下載壓縮包並驗證 SHA-256
# - 備份即將覆蓋／刪除的檔案到 $ServerDir\backups\sync_<toTag>_<timestamp>\
# - 用 [System.IO.Compression.ZipFile]::Open($zipPath, 'Read', [System.Text.Encoding]::UTF8) 逐條解壓至 Get-SafeServerPath
# - 逐檔驗證 SHA-256 一致，再刪除 $toDelete
# - 重新啟動伺服器並檢查 logs\latest.log
```

---

## 7. 首次查漏補缺檢查（給 AI 的自我檢核清單）

每次同步完成後，請在回覆人類管理員前逐項確認：

- [ ] **開服前**已完成 `serverActions.applyFromPatch` 內檔案存在性與 SHA-256 驗證（包含 `mods/`、雙用 `resourcepacks/`、`config/`；`showdown/` 為 Cobblemon 自動管理目錄，開服後允許自動升級）。
- [ ] `serverActions.deleteOnServer` 內**每一項**舊模組已不存在於伺服器 `mods/`。
- [ ] 沒有任何 `clientOnlyChanges` 或受保護路徑被動到。
- [ ] 伺服器 `logs/latest.log` 已正常開服至 `Done (`，無缺依賴、崩潰或資料包載入失敗（魔改資料包的「檔案已存在」但後續確認載入成功屬正常）。
- [ ] 已保留備份資料夾路徑，以便隨時回滾。
- [ ] 若只是測試環境發現無法自動重啟，請明確告訴管理員「哪些檔案已備份／更新，只需重啟伺服器即可」。
