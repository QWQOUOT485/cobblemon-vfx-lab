# 後續特效與倉庫協作規範

開工進行任何招式特效設計、修改或驗收前，**第一優先讀取** **v2.0 總規範**（GitHub 公開同步版：[reports/prism-battle-vfx/production-standard.md](reports/prism-battle-vfx/production-standard.md)；本機唯一權威主檔：`D:\寶可夢工作\07_規劃與規格\specs\prism-vfx-production.md`），再依任務讀取本機同目錄的 `art-direction.md`、`move-vfx-review.md`、`template.md` 與 `move-sync.md`。若要求「更華麗」，先保留已選版本的動作、主色、剪影和節奏，從亮邊移動、層次與收尾著手；參考招式只提供完成度標準，造型須各自有題材依據。

## v2.0 四大不可違反紅線

1. **禁止量產薄片模板**：嚴禁再用短 `score.txt` 套共用薄片模板百招量產；新做或重做須走單招手刻 3D（Hero 6 標準）或預烘焙 3D 體素／關鍵幀路線。
2. **禁止紙片 Billboard 主體**：實體／岩冰／拳腳／重物須具封閉立體幾何與方向面明暗（`shade`）；能量須具目標身高級距的多層立體寬體與硬色階，不可做成細線或薄片。
3. **強制 6.84 格寬距實拍**：美術驗收一律以 **6.84 格寬距**（`-Dbloom.lab.wide=true`）、晴天、關雲、無光影、日夜同鏡位影片為準；禁止只憑 3 格近景或編譯／幾何數據判過。
4. **雨傘 2.0.1 並存與優先級安全**：須與 `jo包专属-cobblemon战斗特效-2.0.1.jar` 並存並遵循 `VfxPriority` 與規則 3-A（保留雨傘物種變體、`transform_mew` 豁免、`Bloom.java` 過濾冒號 token、`YusanSuppressMixin` 嚴禁壓制 `iris*`）。

## 實作與協作規則

- 可在主特效周圍或收尾餘燼中加入 Minecraft 原版粒子，順著受力方向散開並保留發射點與目標輪廓；按遊戲時間（tick）控制生成量，避免高幀率過密。
- 程式實作、差異審查、建置、實拍與驗收結果須各自留存證據；保留原版與可回復的版本備份。提交前只加入本次指定的檔案，排除遊戲本體、第三方 JAR、帳號、存檔、完整設定與代理日誌。
- 每項新特效先複製本機範本 `D:\寶可夢工作\07_規劃與規格\specs\template.md`，不同技能各用獨立目錄。日夜關鍵幀、衝擊幀近看、斜視厚度與正常速度影片都要檢查，不能只看編譯結果。若連續三次沒有新證據，停下說明試過的做法、證據、未知、阻礙和最小下一步。
- 涉及對戰演出或傷害時，先讀本機同步路線圖 `D:\寶可夢工作\07_規劃與規格\battle-sync\roadmap.md` 和來源盤點 `D:\寶可夢工作\07_規劃與規格\battle-sync\research.md`。核對實際生效來源、等待所有者和雙端版本，未取得實測前保留未驗狀態。
- 開工、調整時間軸後及交付前，重新核對本機最新路線圖（`D:\寶可夢工作\ROADMAP.md`）、倉庫路線圖（[ROADMAP.md](ROADMAP.md)）、Basic Memory（`project="main"`，`Cobblemon/`）與相關未結 Issue。吐息類先讀 `D:\寶可夢工作\07_規劃與規格\specs\move-sync.md`。分開記錄離線預覽、雙端安裝和實戰驗收。

## GitHub 瘦身與跨 AI 同步規則

- 本倉庫 `docs/` **僅保留** `SERVER_AI_README.md`（遠端伺服器 AI 固定讀取端點，不可刪除或改名）與 `evolution-vfx-mod.md`。
- **不要**把內部單招規格書、實驗數據或預覽影片／截圖提交至 GitHub；統一存放於本機 `D:\寶可夢工作\ROADMAP.md` 與 `D:\寶可夢工作\07_規劃與規格\`。
- 重大決策、版本變更、WIP 狀態與待辦事項請同步更新至 Basic Memory（`project="main"`，`Cobblemon/`），供 Antigravity 與 Codex 共享。
