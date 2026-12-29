# Prism 1.6.3

甲賀忍蛙踢倒的掃弧接上右腳實際骨骼姿勢。實拍、免疫對照和同步記錄見[踢倒規格](../../../07_規劃與規格/specs/lowkick.md)。

- 用 JDK 21 編譯 lowkick/src 下的五個 Java 檔。類別路徑包含 1.6.2 備份 JAR、Cobblemon 1.8.4、Minecraft 1.21.1 intermediary 及測試環境的 Kotlin、Fabric 渲染與資源 API、Mixin 依賴。
- 用 Python 執行 lowkick/pack_v163.py，依序傳入 ../backups/cobblemon-evolution-vfx-1.6.2-before-lowkick.jar、類別輸出目錄、lowkick/lowkick.mixins.json 及新 JAR 路徑。交付來源重建與兩場實測 JAR 的雜湊相同。
- 執行 lowkick/LowKickTest.java 需傳入 Cobblemon 1.8.4 JAR。以新 JAR 重跑 1.6.2 定位、曲線與幾何驗證。
- 回復時使用 1.6.2 JAR 及 ../backups/manifest-1.6.2.json 中該檔的資料。

## 1.6.2 歷史記錄

從實際載入的模型動畫偵測張嘴或手腳的發力姿勢。已確認的手腳定位點同時用於發射起點。支援與回退條件見 [動作同步](../../../07_規劃與規格/specs/move-sync.md)。

- 用 JDK 21 編譯 src/prism 下的 Aim、AnimationCue、LimbCue 和 SyncClock。使用空的輸出目錄，類別路徑包含 1.6.1 備份 JAR、SAN 1.0.6、Cobblemon 1.8.4、Minecraft 1.21.1 intermediary、Kotlin 與遊戲測試環境依賴。
- 用 Python 執行 pack_v162_final.py，依序傳入 ../backups/cobblemon-evolution-vfx-1.6.1-before-adaptive.jar、上述四個檔案的類別輸出目錄及新 JAR 路徑。從交付來源重建後已核對雜湊。
- 用 tests-1.6.2/export_fixtures.py 讀取本機 Cobblemon 1.8.4 JAR，輸出 TSV 給 CueCheck。用 LimbCueTest 直接驗證該 JAR 的骨骼及定位點。將新 JAR 放在類別路徑最前，分開編譯並執行 CueCheck、LimbCueTest、FinalBindingTest、SyncCheck 和根目錄的 Check。
- 顎部測試 69 項、手腳測試 38 項、定位綁定 13 項、動作曲線 384 組及幾何 6,510 組已通過。實機畫面見 [五招](../../BattleSync/local/Prism-1.6.2/five-moves.mp4) 與 [右拳發射](../../BattleSync/local/Prism-1.6.2/hand.mp4)。
- 回復舊版可用 ../backups/prism-source-1.6.1 和 1.6.1 JAR 備份。成品清單僅還原對應項目。多人、光影、全部模型、血條首幀及實戰踢擊尚未驗證。

## 1.6.1 歷史記錄

延續五招的美術及 SAN 發射、命中時間，讓長版 special 動作在發射時進入發力姿勢。嘴部依有效的上下顎定位修正，破壞光線補上從口腔伸出的短光芯。短動作保留原速。詳見[動作同步](../../../07_規劃與規格/specs/move-sync.md)及[發射逐幀對照](../../BattleSync/local/Prism-1.6.1/release.jpg)。

- 用 JDK 21 編譯 src 下四個 PrismBridge、prism 下的 Aim、SyncClock、PoseSample、Rupture 和 prism/mixin/PoseTimingMixin，共九個 Java 檔。類別路徑包含 ../backups/cobblemon-evolution-vfx-1.6.0-before-sync.jar、SAN 1.0.6、Cobblemon 1.8.4 及遊戲測試環境依賴。用全新輸出目錄，測試類另放。
- 將新類別目錄放在類別路徑最前，執行 SyncCheck 和 Check。96 組曲線共 87,720 次取樣與 6,510 組幾何檢查通過。執行 pack_sync.py，依序傳入上述 1.6.0 備份、九個檔案的類別輸出目錄及新 JAR 路徑。已從交付原始碼重建並核對雜湊。
- 原始碼備份在 ../backups/prism-source-1.6.0。若需回復，使用 1.6.0 備份並參照 ../backups/manifest-1.6.0.json 僅還原該項記錄。先前版本的重建請使用對應的舊版來源。
- [白天](../../BattleSync/local/Prism-1.6.1/day.mp4)和[夜間](../../BattleSync/local/Prism-1.6.1/night.mp4)採單機關雲側視角，每招一種模型。未驗證多人、光影、完整整合包、其他模型及血條首幀。

## 1.6.0 歷史記錄

五招的驗收與退件條件見 [招式特效驗收規範](../../../07_規劃與規格/specs/move-vfx-review.md)。由 Antigravity Helium 撰寫程式。造型參考各招動畫文字記載，實拍對照取自本機。噴射火焰《回合3》作為起勢、離口、接觸、峰值及餘波的品質參考，五招各自沿用 SAN 的發射與接觸時間。

- [破壞光線](./hyperbeam/spec.md)
- [加農光炮](./flashcannon/spec.md)
- [水炮](./hydropump/spec.md)
- [龍之波動](./dragonpulse/spec.md)
- [十萬伏特](./thunderbolt/spec.md)

### 實作與驗證

- 分派器與向量運算在 src/prism/Prism.java，五個招式各自定義形狀和消散方式。沿用 1.5.0 的 Gale/Pulse 橋接、Aim、Actor 和混入設定，先取 mouth、special3、face、special，再回退 SAN。斷流時鎖定殘留位置。水箭龜雙炮為獨立路徑。
- JDK 21 編譯 src/prism 下的 Prism、Rupture、Refraction、Breaker、Wyrm、Stormfall 及根目錄 Check.java 至空目錄。執行 Check 後，以 Python 執行 pack.py，依序傳入 1.5.0 備份 JAR、編譯目錄及新輸出路徑。pack.py 會檢查基底雜湊、重複項、未變更內容及版本。舊 pack_flow.py 無法建置此版。
- 備份在 ../backups/cobblemon-evolution-vfx-1.5.0-before-rebuild.jar，前版來源在 ../backups/prism-source-1.5.0。回復時請一併還原成品清單中對應檔案的大小及雜湊。
- 6,510 組測試檢查頂點數值及範圍。BattleSync/local/san-preview/prism 下 Sun3、Moon3 為第一輪，Sun4、Moon4 為第二輪，Sun5、Moon5 為第三輪。首輪退修遮擋、錐形水柱及規律尾流。第二輪退修橫向懸空電弧、暗色光炮及厚重光環。
- 影片在 [BattleSync/local/Prism-1.6.0](../../BattleSync/local/Prism-1.6.0)。以關雲單機 960×540 原生畫面，按擷取時間輸出 60 fps 日夜影片。每招測一種施術者，同一側視角對幸福蛋。未驗證開光影、多人、完整整合包、其他模型或 HP 首次變化。
