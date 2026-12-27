# 方可夢進化特效擴展（`cobblemon-evolution-vfx.jar` `v1.3.0`）

使用 Fabric API 的 `ResourceManagerHelper.registerBuiltinResourcePack(..., ResourcePackActivationType.ALWAYS_ENABLED)` 加上獨立 Mixin，統一承載所有純客戶端自訂特效覆蓋資源。

## 優點
- **完全不修改 Cobblemon 本體 JAR**，100% 通過 `cobblemon-visual-chain-filter-0.13.18.jar` 的 SHA-256 校驗。
- **`environment: "client"`**：純客戶端模組，伺服器 **0 MB 免同步、免停服**。
- **體積精簡**：整合後僅 **2.59 MB**。
- **玩家免手動勾選**：放進 `mods/` 後啟動遊戲自動生效且優先權高於模組本體資源。

## 目前收錄（`v1.3.0`，對齊 `v6.1FIX.10`）
- **普通進化 Wide Pearl v4 + Cinema 演出鏡頭**（`cinema/`、`pearl.mixins.json`、30 個 `evo_*` 資源檔）。
- **Mega 進化 Wide Radiance**（從 `san-cobblemon招式技能.jar` 抽取的 15 個 `mega_*` 粒子與貼圖檔）。
- **噴射火焰 Inferno V4**（`inferno-src/`、`inferno.mixins.json`、11 個獨立 `Vfx*` / Mixin 類別，僅在安裝 `yusan_skills` 時透過 `InfernoMixinPlugin` 啟用，保留 Mega X 藍焰／靈魂火焰、Y 緋紅焰與下顎即時定位）。

## 目錄與建置
- `src/`：基礎 `EvolutionVfxClient` 進入點與資源包。
- `cinema/`：普通進化過場鏡頭與全畫面合成原始碼。
- `inferno-src/`：噴射火焰 Inferno V4 獨立無衝突原始碼與編譯期 MC stubs。
- `build.ps1`：建置基礎資源覆蓋包。
- `merge_vfx.ps1`：在保留既有 `cinema/` 與 Pearl v4 的前提下，編譯並合併 Mega + Inferno V4 至 `D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar`。
- `backups/`：本機合併前備份（已納入 `.gitignore`，不上傳至 GitHub）。
