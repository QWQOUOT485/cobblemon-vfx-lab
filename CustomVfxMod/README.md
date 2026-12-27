# 方可夢進化特效擴展（`cobblemon-evolution-vfx.jar`）

使用 Fabric API 的 `ResourceManagerHelper.registerBuiltinResourcePack(..., ResourcePackActivationType.ALWAYS_ENABLED)` 將進化特效資源註冊為**永遠啟用的高優先權內建資源包**。

## 優點
- **完全不修改 Cobblemon 本體 JAR**，100% 通過 `cobblemon-visual-chain-filter-0.13.18.jar` 的 SHA-256 校驗。
- **`environment: "client"`**：純客戶端模組，伺服器 **0 MB 免同步、免停服**。
- **體積精簡**：僅約 2.18 MB（對比修改整個 Cobblemon 本體補丁要 128 MB）。
- **玩家免手動勾選**：放進 `mods/` 後啟動遊戲自動生效且優先權高於模組本體資源。

## 目前收錄
- **普通進化 Wide Pearl v3**（來自 `OrdinaryEvolution/v3/local/Pearl-Evolution.zip` 的 26 個 `assets/cobblemon/` 粒子與貼圖檔）。

## 日後新增／更新特效
1. 將要覆蓋的資源放入 `src/main/resources/resourcepacks/evolution_vfx/assets/...`
2. 執行建置腳本：
   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File "D:\寶可夢工作\04_特效\CustomVfxMod\build.ps1"
   ```
3. 成品會自動輸出至 `D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar`。
4. 複製進遊戲 `mods/` 測試無誤後，即可用 `一鍵快推單檔.bat` 推送（`cobblemon-cli` 會自動識別為 `client-only`）。
