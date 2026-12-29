# 04 特效區與實驗證據索引

下表使用本機 `04_特效/` 作根目錄，另有註明的目錄在上層工作區。原始素材、對戰紀錄、實驗 JAR 與產物留在工作區。發布的 Markdown 索引提供路徑和驗證口徑。原有資料夾位置會被現有工具及建置腳本引用。

| 位置 | 內容 |
| --- | --- |
| `reports/prism-battle-vfx/` | 這次整理後的完整報告、原始文件附錄與索引 |
| `BattleSync/local/Prism-1.6.0/` 至 `Prism-1.6.3/` | 各版實戰影片、對照畫格和圖表 |
| `BattleSync/local/san-preview/prism/` | 隔離遊戲、原始影格、運行紀錄、各版建置與測試 |
| `BattleSync/local/SAN特效圖鑑/media/` | SAN 原始招式對照素材 |
| `BattleSync/src/`、`BattleSync/tests/` | 觀測器程式與現有測試 |
| `CustomVfxMod/prism/` | Prism 招式規格、程式、重打包工具及測試。踢倒在 `lowkick/` |
| `CustomVfxMod/backups/` | 交付前版本的成品、清單與原始碼備份 |
| `Inferno/` | 噴射火焰的工作目錄、基準和剪輯驗證 |
| `OrdinaryEvolution/`、`CustomVfxMod/cinema/` | 普通進化過場研究、實作與隔離測試 |
| `MegaRiftStudio/`、`Wide/`、`SAN-Radiance-20261226-190022/` | Mega 與 Radiance 相關工作區、工具和在地成品 |
| `../07_規劃與規格/` | 原始報告、規格及戰鬥同步路線圖 |
| `../05_成品區/` | 使用者指定的 JAR、成品清單、實戰基準參考 |

參考影片路徑為 `../05_成品區/診斷測試/BattleSync/噴射火焰實戰/回合3.mp4`。這次整理涵蓋與 Prism 同步直接相關的既有噴射火焰研究；其他 VFX 工作區在上表保留入口。

## v1.6.0 五招日夜實拍

在 `BattleSync/local/Prism-1.6.0/` 有 `day.mp4`、`night.mp4`、`comparison.jpg`、`review-day.jpg`、`review-night.jpg`。原始日夜案例在隔離目錄 `Sun5` 和 `Moon5`，早期退件比對在 `Sun3`、`Moon3`、`Sun4`、`Moon4`。每個隔離目錄有 `launch.log` 和 `frames/`。

## v1.6.1 同步日夜實拍

在 `BattleSync/local/Prism-1.6.1/` 有 `day.mp4`、`night.mp4`、`comparison.jpg`、`review-day.jpg`、`review-night.jpg` 和發射逐幀 `release.jpg`。最終日夜原始案例是 `SyncSun4`、`SyncMoon2`。量測版基準是 `SyncProbe2`，沿用 1.6.0 的動作與出招表現。白天補測的水炮曾未命中，最終日間影片採用完整五招的測試，並與夜間 JAR 核對。

## v1.6.2 跨模型實拍

在 `BattleSync/local/Prism-1.6.2/` 有 `five-moves.mp4`、`five-moves.jpg`、`hand.mp4`、`hand.jpg`、`dusknoir.png`。原始案例 `AdaptFinalSun` 是五招日間，`AdaptFinalMoon` 是未用於初版調校的模型，`AdaptFinalHand` 是棄世猴與甲賀忍蛙，`AdaptNightHand` 補上黑夜魔靈。離線用的原始剪輯取樣與合成測試在 `v162-final/test/`，交付源碼在 `CustomVfxMod/prism/`。

## v1.6.3 踢倒日夜實拍

在 `BattleSync/local/Prism-1.6.3/` 有 `lowkick-day.mp4`、`lowkick-night.mp4`、`lowkick-contact.jpg`、`trace-summary.json`。原始日夜案例 `KickDay2`、`KickNight2` 皆使用交付版。 `KickBase` 為 1.6.2 原有對戰基準。 `KickDay1`、`KickNight1` 為早期對照，其中夜間免疫暴露通用受擊粒子的限制。最終修改 `v163-release` 經獨立重建於 `v163-acceptance`；`v163-lab` 與 `v163-media` 分別包含隔離案例和輸出影片工具。交付源碼在 `CustomVfxMod/prism/lowkick/`，包含打包器及踢倒測試。

## JAR 身分與復原

驗收使用的單一成品是上層 `05_成品區/cobblemon-evolution-vfx.jar`，更新時同步修改成品清單內該項的大小與 SHA-256。以下為各階段驗收的檔案身分。

| 版本 | 大小（bytes） | SHA-256 |
| --- | ---: | --- |
| 1.6.0 | 2,825,899 | `fe9eafbc1693bdf811d44eb41a12d38fbc0d5a33a93021505a1da481d83acb88` |
| 1.6.1 | 2,841,800 | `905928f07a7733f174acaa564a1b91b221f12f3f0c9ba206e0d1c867900c49a2` |
| 1.6.2 | 2,884,064 | `d6703a436a558e95087534e674852201d9b18260f21a5057446a4053874611c5` |
| 1.6.3 | 2,899,704 | `90390b44d012db601ed582054ab3cd4c4ef9917dd8981358ce1b4363d4a95da3` |

以 `CustomVfxMod/backups/` 中的 `cobblemon-evolution-vfx-1.6.2-before-lowkick.jar` 和 `manifest-1.6.2.json` 復原 v1.6.2；清單只需還原該檔記錄。v1.6.1、v1.6.0 對應前版備份分別以 `before-adaptive`、`before-sync` 命名。原始碼重建步驟完整保留於[原始建置與測試說明](appendix/prism-implementation.md)。
