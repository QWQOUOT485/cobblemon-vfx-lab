# 方可夢 Mega 上限擴充（`cobblemon-mega-limit.jar` `v1.0.0`）

雙端 Fabric 模組（`environment: "*"`），在不修改 Cobblemon 本體 JAR（維持 `77c4866b...` SHA-256 校驗通過）與不手動鎖死 `showdown/` 的前提下，將 Mega 進化上限擴充為 **3 隻**。

## 功能
1. **戰鬥內（Showdown）**：於 `ShowdownPatcher.patch()` 執行後自動冪等修補 `showdown/sim/battle-actions.js` 與 `showdown/sim/side.js`，每方每場戰鬥最多可觸發 **`max_megas`（預設 3）次** Mega 進化；究極爆發（Ultra Burst）維持原規則不受影響。
2. **場外（Mega Showdown）**：透過 `MegaGimmickMixin` 攔截 `MegaGimmick.hasMega`，當 `mega_showdown-common.toml` 的 `multipleMegas = false` 時，隊伍＋電腦中最多可同時保有 **`max_megas`（預設 3）隻** Mega 形態寶可夢。
3. **安全性**：透過 `MegaLimitMixinPlugin` 檢查 `mega_showdown` 是否存在，未安裝時安全略過 Mixin。

## 設定檔
首次啟動遊戲／伺服器會自動產生：
```properties
# config/cobblemon-mega-limit.properties
max_megas=3
```
可調整範圍為 `1`～`6`（預設 `3`），修改後重啟遊戲／伺服器即自動生效並更新 `showdown/sim/` 補丁。

## 建置
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "D:\寶可夢工作\04_特效\MegaLimitMod\build.ps1"
```
輸出位置：`D:\寶可夢工作\05_成品區\cobblemon-mega-limit.jar`。
