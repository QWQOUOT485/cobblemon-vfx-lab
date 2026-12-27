# 方可夢進化特效擴展模組（`cobblemon-evolution-vfx.jar`）

[普通進化過場 Roadmap](evolution-cinematic/roadmap.md) · [Mega 鏡頭研究](evolution-cinematic/research.md) · [全螢幕衝擊規範](evolution-cinematic/direction.md)。下文描述已發佈的資源覆蓋機制。鏡頭與全畫面合成由另一個[測試用客戶端模組](evolution-cinematic/size-tests.md)負責。

自整合包 **`v6.1FIX.8`** 起，所有自訂純視覺覆蓋特效改由獨立的 Fabric 客戶端模組 **`cobblemon-evolution-vfx.jar`**（Mod ID：`cobblemon_evolution_vfx`）統一承載與自動啟用；並自 **`v6.1FIX.10`** 起進一步整合 **Mega 進化（Wide Radiance）**與**噴射火焰（Inferno V4）**。

## 1. 模組總覽

| 項目 | 說明 |
| --- | --- |
| 檔案名稱 | `mods/cobblemon-evolution-vfx.jar`（約 2.59 MB） |
| Mod ID / 顯示名稱 | `cobblemon_evolution_vfx` / **方可夢進化特效擴展** |
| 版本 / 執行環境 | **`1.3.0`** / `environment: "client"`（純客戶端，伺服器 **0 MB 免同步、免停服**） |
| 載入機制 | `ResourceManagerHelper.registerBuiltinResourcePack(..., ResourcePackActivationType.ALWAYS_ENABLED)` ＋ `pearl.mixins.json` ＋ `inferno.mixins.json` |
| 內建資源包 | `cobblemon_evolution_vfx:evolution_vfx`（免玩家手動勾選，啟動自動生效） |
| 原始碼與建置 | [`CustomVfxMod/`](../CustomVfxMod/)（含 [README.md](../CustomVfxMod/README.md)、`build.ps1`、`merge_vfx.ps1`、`cinema/`、`inferno-src/`） |
| 目前收錄內容 | **普通進化 Wide Pearl v4 + Cinema**、**Mega 進化 Wide Radiance**（15 檔）、**噴射火焰 Inferno V4**（11 個獨立類別 + `flamethrower.json`，僅在安裝 `yusan_skills` 時啟用） |

> [!CAUTION]
> **嚴禁直接修改 Cobblemon 本體 JAR（`[宝可梦-本体]Cobblemon-fabric-1.8.4+1.21.1.jar`）！**
>
> 整合包內的 `cobblemon-visual-chain-filter-0.13.18.jar` 在啟動時會強制校驗 Cobblemon 本體的 SHA-256（原版為 `77c4866b2e4c38afb488ed09b62ffd2729ce291dc793fca9c055c087f0b03978`）。
> 若將特效或資源直接塞進本體 JAR，遊戲啟動會直接觸發 `SourceVerificationException` 閃退（即 `v6.1FIX.7` 發生的問題），且每次更新都會逼玩家與伺服器重下超過 120 MB 的檔案。

---

## 2. ⚠️ 修改特效或模型前必讀：覆蓋與優先權警告

> [!WARNING]
> **修改任何特效、粒子、動畫、貼圖或寶可夢模型之前，務必先確認「目標路徑是否已被其他模組、必載資源包或更高優先權的資源包覆蓋」！**
>
> 把檔案放進 `cobblemon-evolution-vfx.jar` **不保證永遠是最高優先權**。若上方層級有同名檔案，你改的特效或模型在遊戲內會**完全不會生效**（甚至看不出任何報錯）。

### 本整合包資源優先權層級（由低到高）

| 優先級 | 來源 | 代表項目 | 說明 |
| :---: | --- | --- | --- |
| 1（最低） | Minecraft 原版 | `vanilla` | 原版資源 |
| 2 | 一般 Fabric 模組根目錄 `assets/` | Cobblemon 本體、`mega_showdown`、`san-cobblemon招式技能.jar` 根目錄 `assets/` | 本模組高於這一層 |
| 3 | Fabric `ALWAYS_ENABLED` 內建資源包 | **本模組 `cobblemon_evolution_vfx:evolution_vfx`**、其他使用 `ALWAYS_ENABLED` 的模組 | **同層級衝突風險**：若多個模組同時覆蓋同一路徑，結果取決於載入順序，必須事先確認 |
| 4 | **`global_packs` 必載資源包** | `config/global_packs.toml` 的 `[resourcepacks].required`（如 `global_packs/required_resources/`、`§eJoStar§c大集合§b1.8专用.zip`、`Hydro Reanimodel Pack`、`MissingMon`、`Cobblemotion` 等） | **權限高於本模組！** 若要修改寶可夢模型、動畫或貼圖，極容易被這些必載包直接蓋掉 |
| 5（最高） | 玩家手動啟用並置頂的資源包 | `resourcepacks/` + `options.txt` | **最高優先權！** 若玩家曾手動啟用舊版獨立特效包（如 `Pearl-Evolution.zip`、舊版 Wide/Lustre/Radiance），會直接蓋掉本模組 |

> [!IMPORTANT]
> **純客戶端模組限制（`environment: "client"`）**
>
> `cobblemon-evolution-vfx.jar` 只適用於純視覺／音效的 **`assets/`** 資源。
> 若改動涉及 **`data/`**（例如 `action_effects`、招式時間軸、技能判定、數值或資料包邏輯），**必須同步至伺服端**，不可直接塞進這個純客戶端模組（否則會造成雙端不同步或改動無效）。

---

## 3. 一鍵排查覆蓋衝突（PowerShell）

在修改或新增任何特效／模型前，先將 `$pattern` 換成你要改的檔名或路徑關鍵字（例如 `evo_particles`、`charizard`、`flamethrower`），在整合包版本目錄執行掃描：

```powershell
$verDir  = 'D:\寶可夢工作\game\.minecraft\versions\Lets go cobblemon master [6.1]'
$pattern = 'evo_particles|evo_wide'   # 換成要檢查的粒子 / 模型 / 貼圖關鍵字

Add-Type -AssemblyName System.IO.Compression.FileSystem
$targets = @()
if (Test-Path -LiteralPath "$verDir\mods") {
    $targets += Get-ChildItem -LiteralPath "$verDir\mods" -Filter '*.jar'
}
if (Test-Path -LiteralPath "$verDir\resourcepacks") {
    $targets += Get-ChildItem -LiteralPath "$verDir\resourcepacks" -Filter '*.zip'
}
if (Test-Path -LiteralPath "$verDir\global_packs") {
    $targets += Get-ChildItem -LiteralPath "$verDir\global_packs" -Recurse -Filter '*.zip'
}

foreach ($f in $targets) {
    try {
        $z = [System.IO.Compression.ZipFile]::OpenRead($f.FullName)
        $hits = $z.Entries | Where-Object { $_.FullName -match $pattern }
        if ($hits) {
            Write-Host "HIT: $($f.FullName)" -ForegroundColor Yellow
            $hits | ForEach-Object { Write-Host "  - $($_.FullName)" }
        }
        $z.Dispose()
    } catch {}
}
```

同時建議打開 `config/global_packs.toml` 核對 `[resourcepacks].required` 清單，確認該檔案是否被更高層級的必載資源包收錄；如果命中，應改在**更高優先權的位置處理**或先與原有覆蓋包協調，避免改了卻沒生效。

---

## 4. 新增／修改特效與發佈流程

1. 依上一節完成覆蓋衝突排查，確認沒有更高權限的資源包蓋掉目標路徑。
2. 將要覆蓋的 `assets/...` 檔案放入：
   `CustomVfxMod/src/main/resources/resourcepacks/evolution_vfx/assets/...`
3. 執行建置／合併腳本（需本機具備 JDK 21+，腳本會自動搜尋）：
   - 重建基礎資源覆蓋包：`CustomVfxMod/build.ps1`
   - 合併 Mega 進化 + 噴射火焰 Inferno V4（保留現有 `cinema/` 與 Pearl v4）：
     ```powershell
     powershell -NoProfile -ExecutionPolicy Bypass -File "D:\寶可夢工作\04_特效\CustomVfxMod\merge_vfx.ps1"
     ```
4. 成品會輸出至 `D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar`。
5. 先放進本機遊戲 `mods/` 實機確認無崩潰且特效有生效（若沒生效，優先回到第 2、3 節檢查覆蓋優先權）。
6. 使用 `一鍵快推單檔.bat`（或 `cobblemon-cli quick-push`）發佈；由於 `environment: "client"`，`cobblemon-cli` 會自動判定為 **`client-only`**，只產生玩家端補丁，**伺服端 0 MB 免停服同步**。
