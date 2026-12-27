# 普通進化過場研究

[演出規範](direction.md) · [實作路線圖](roadmap.md) · [現有擴展模組](../evolution-vfx-mod.md)

**結論**　場上普通進化已經有可用的開場窗口與爆發事件。先讓客戶端跟隨角色動畫運鏡，爆炸時單獨處理整個畫面。球內進化沒有同一段場景，需要另外準備展示用模型。以下記錄本機檔案與位元碼的靜態證據。[隔離實測與體型對照](size-tests.md)另列粒子觸發、合成和換形時間。

## 誰在播放 Mega 過場

| 責任 | 依據 | 借用的設計 |
|---|---|---|
| 對戰 Mega | Mega Showdown 的 [CobbleEvents.java](https://github.com/yajatkaul/CobblemonMegaShowdown/blob/a2ca7c6c471458c284fdaf47202c400e09503db6/common/src/main/java/com/github/yajatkaul/mega_showdown/event/CobbleEvents.java) 訂閱 `MEGA_EVOLUTION`，`megaEvolution` 呼叫 `MegaGimmick.megaEvolveInBattle`。本機也找到此路徑 | 保留原模組對型態變更的控制。另一路 `MegaEvoHandler → megaToggle` 不足以證明播放了對戰過場 |
| 戰鬥過場排程 | `jo-dynamax-cinematic` 的顯示名稱為 Jo Battle Gimmick Cinematics。`MegaStartMixin.joScheduleMega` 在上述方法入口嘗試 `MegaSequenceServer.schedule`，接手才取消原呼叫。檢查對戰、實體、訓練家、收包能力與重複請求 | 先判定能否演出，失敗就放行。普通進化無須攔截 Mega 或暫停戰鬥 |
| 同步 | `MegaPayload` 帶序列、對戰、玩家、寶可夢 UUID、階段與伺服器時間。`MegaSequenceServer$Sequence` 發 START、COMMIT、END，提交時透過 `MegaNativeInvoker` 呼叫原流程，有場景有效性檢查及超時處理 | 一次請求對應一次演出，區分接受、視覺爆發、實際換形和退場 |
| 客戶端 | `JoDynamaxClient` 註冊 tick、斷線、實體前後及透明層後的繪製事件。`CinematicController.accept(MegaPayload)` 管理序列。`MegaCamera` 計算構圖，`MegaVisuals` 提供手部、裝置、目標定位與渲染 | 將運鏡、世界特效、畫面合成切開。普通進化聚焦寶可夢，不需要手環或訓練家施法 |
| 鏡頭與 UI | `DynamaxCameraMixin` 套用位置與朝向，`DynamaxGameRendererMixin` 處理 FOV，`CinematicGuiMixin` 配合 `CinematicPresentation` 管理黑邊、裁切及輸入。`CinematicClientApi` 可查詢和設定啟用狀態 | 啟用開關不能代表正在播，也未見普通進化播放入口。同步檢查 Jo Battle Camera。無法安全交接就讓出鏡頭 |

`MegaTiming` 常數以 tick 表示，括號為 20 TPS 下的名義秒數。TRANSFER／RELEASE 52（2.6）、COMMIT 72（3.6）、TRANSFORM 198（9.9）、ICON 224（11.2）、CRY 230（11.5）、RETURN 258（12.9）、TOTAL 278（13.9）。提交與變身相隔 126 tick。這是 Mega 專屬設計，普通進化另取原生時鐘。[舊版 Mega 素材表](../mega.md)只描述粒子。未找到 Jo 已實作全畫面黑白反轉的證據。

## 普通進化的兩條路

1. `EvolutionSelectScreen$EvolveSlot` 呼叫 `ClientEvolutionController.start`，經 `AcceptEvolutionPacket` 送出選擇。只記錄本機意圖、寶可夢 UUID、目標 evolution ID、世界及請求序號。
2. `AcceptEvolutionHandler` 查隊伍，檢查對戰、忙碌與進化 ID。`ServerEvolutionController.start` 發出可取消的 `EVOLUTION_ACCEPTED`，未取消才進入 `Evolution.forceEvolve`。按鍵和事件名稱都不能單獨當成功回執。[Cobblemon 事件定義](https://gitlab.com/cable-mc/cobblemon/-/blob/main/common/src/main/kotlin/com/cobblemon/mod/common/api/events/CobblemonEvents.kt)供查名，版本行為以本機為準。
3. `forceEvolve` 先處理肩上的寶可夢，再取實體。實體為空時走 UI 音效、`evolutionMethod` 與訊息，沒有以下場上排程。肩上、收回中和第三方召出行為要實測分流。

| 場上排程，以 forceEvolve 為零點 | 程式行為 | 客戶端可觀測訊號 |
|---|---|---|
| 0 s | 寫入 `EVOLUTION_STARTED=true`，停導航 | 核對 `PokemonEntity.isEvolving()` 上升沿與所選 UUID，開始入鏡 |
| +1 s | `evolutionAnimation` 送 `PlayPosableAnimationPacket` | `PlayPosableAnimationHandler` 對實體的 `PosableState.addFirstAnimation` 排入 evolution。收包、入列、首幀分別記錄 |
| +11.2 s | 呼叫 `evolutionMethod` | 觀測同 UUID 的物種與型態更新。名義上比粒子爆發晚約 0.2 秒 |
| +12 s | `cryAnimation`、清除旗標、通知 | 旗標落下不等於素材播完，避免砍掉尾光 |

`assets/cobblemon/bedrock/generic/animations/evolution.animation.json` 的 `animation.evolution.evolution` 長 12 秒，起始同時發出 `evolution.full` 和 `middle` 定位點的 `cobblemon:evo_particles`。5.25 秒呼叫 `q.evo_glow_time(5.08)`。以上排程與素材起點相差約 1 秒，不能混用。`ParticleStorm.spawn/getEntity/getEffect` 可作觀測候選，需確認實際綁定、重播與低粒子設定，不能假設每次都有可用實體。

## 核對範圍與重現

本機 6.1 版本目錄與 BattleSync 實驗副本的下列 JAR 逐一比對 SHA-256 相同。下表只列前 12 碼。未確認遠端伺服器或執行中載入順序。

| 模組 | 版本 | SHA-256 前綴 |
|---|---|---|
| Cobblemon | 1.8.4+1.21.1 | `77c4866b2e4c` |
| Mega Showdown | 1.4+1.8.4+1.21.1-release | `15d7dd9b713e` |
| Jo Battle Gimmick Cinematics | 0.4.1-alpha.7 | `711e51ab36a3` |
| Jo Battle Camera | 2.0.0-alpha.10 | `9404612c68f3` |

本機兩個 Jo 鏡頭開關均開啟。Jo 過場模組宣告 All-Rights-Reserved，研究限行為與接口，獨立實作，不分發第三方 JAR、位元碼或素材。GitHub 專案基準 [155a916](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/commit/155a9163a2423533bbc1e47d1416de8cdf07a709) 記載 v3。本機版本目錄的獨立擴展標示 1.0.0，內建包卻標示 Wide Pearl v4，時間軸含四個 dust 事件。部署時要驗內容，不能只讀模組版本。

從倉庫根目錄用 Python 3.11+ 執行[唯讀盤點](audit_sources.py)，參數是含 mods 的版本目錄。

```powershell
python -X utf8 docs/evolution-cinematic/audit_sources.py "D:\path\to\version"
```

本機找到 1 份動畫（`94a1c9deab23`）、2 份粒子根檔（本體 `39f266492db0`、內建包 `958ea5adf1e5`），讀取錯誤 0。原版缺 `event_evo_wide_impact` 屬預期。工具列出 mods 頂層 JAR、resourcepacks 頂層 ZIP、global_packs/required_resources 下 ZIP 及後兩處散檔。包含未啟用的候選，不展開巢狀封裝、不推定優先權。隔離客戶端已讀出作用中的動畫及粒子摘要，正式整合包仍需另測。
