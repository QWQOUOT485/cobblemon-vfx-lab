# 對戰同步研究筆記

[路線圖](roadmap.md) · [框架](design.md) · [實驗表](lab.md) · [噴射火焰 #1](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/issues/1)

**基準**　Minecraft 1.21.1、Fabric、Cobblemon 1.8.4、SAN 1.0.6 ＋ Inferno V4。本頁保留本機檔案與編譯後程式的靜態調查。另見[隔離專服實驗](server-lab.md)。遠端伺服器的實際選檔、出場模型、事件時刻和封包順序仍未量測。下列數字不能直接當成玩家看到的扣血時間。

## 哪些東西能改變同一招

| 要回答的問題 | 在哪裡查 | 對排查的影響 |
|---|---|---|
| 哪份同名資料生效？ | 伺服器資料包堆疊、內建包、世界資料包及載入後的 ActionEffects 表 | 記錄來源、內容摘要和載入世代。檔名順序推不出勝者 |
| 哪種招式版本被選到？ | ActionEffects.getEffectWithBattleContext 先嘗試物種專屬鍵，再回退通用鍵 | 要同時記錄招式、當前物種、形態、實際選中的鍵及後續分支 |
| 誰在等？ | MoveInstruction.invoke、ActionEffectContext、關鍵幀的完成狀態 | effects 放行與整段演出完成是兩個時刻 |
| 誰在扣血？ | Showdown 結果、DamageInstruction、BattleHealthChangePacket | 分別量測結果到達、伺服器 HP 寫入與封包送出。不可由畫面推定寫入順序 |
| 玩家為什麼晚看到？ | BattleHealthChangeHandler.handle 將動畫加入佇列，HealthChangeAnimation.invoke 更新顯示值 | 分開記錄接收、入列、首次血量變動和血條結束 |

上游 [Action Effects 合併紀錄](https://gitlab.com/cable-mc/cobblemon/-/merge_requests/1045) 提供設計背景。本頁版本細節以整合包內的 class 和 JSON 為準。核對方式為 JDK 21 的 javap -p -c，從 com.cobblemon.mod.common 下的 api.moves.animations、battles.interpreter.instructions、client.net.battle 和 client.battle.animations 追查上述類別。

### 等待行為有三種

1. **明確解除**。SAN 以 add_holds 加入等待，再用 remove_holds 放行。MoveInstruction 取用動作上下文的等待集合，UntilDispatch 檢查 effects。正常完成的回呼也會清空該集合。DamageInstruction 另有自己的流程，來源為反作用傷害時會查致因招式的 recoil。受擊動畫名 recoil 和這項等待條件用途不同。
2. **等關鍵幀完成**。FKM 的 12 份招式 JSON 都有 add_holds，沒有明寫 remove_holds。需追進自訂關鍵幀及正常完成回呼。缺少 remove_holds 一行本身不足以判定死鎖。
3. **平行或轉呼叫**。ParallelActionEffectKeyframe 用 CompletableFuture.allOf 等待各支完成。AnimationActionEffectKeyframe 在送出播放要求後使用 delay，預設值為 0。PauseActionEffectKeyframe 也走 delayedFuture。同階平行分支要看最慢的一支，條件、巢狀呼叫和自訂 Future 都可能改變總時間。不能直接把全檔數字相加。

## 六個來源、30 個同名候選

掃描本機版本目錄下 mods 直屬 245 個 JAR、global_packs 下 9 個 ZIP、resourcepacks 下 51 個 ZIP，以及 datapacks 和上述目錄的散裝 JSON。取路徑尾端符合 `data/cobblemon/action_effects/moves/<鍵>.json` 的檔案，保留內建包前綴。按鍵分組，以原始檔案位元組的 SHA-256 比較。未展開巢狀 JAR、世界目錄、動態註冊或其他命名空間。自訂命名空間的轉呼叫須另追。

| 本機來源 | 候選檔 | 辨識線索 |
|---|---:|---|
| SAN 招式技能 | 349 | resourcepacks/iris_moves |
| JoStar 大集合 1.8 專用 | 177 | resourcepacks 內雙用 ZIP，其中 176 份使用頂層 run_action_effect 轉呼叫 |
| Cobblemon 本體 | 137 | data/cobblemon |
| SAN 神獸特效擴展 | 25 | resourcepacks/legend_moves |
| fkm_move_fx 1.0.0 | 12 | 自訂關鍵幀及設定 |
| zamega 1.8.2 | 2 | lightofruin、nihillight |
| **合計** | **702** | **672 個鍵，642 個單一來源，30 個雙來源** |

30 組的兩份檔案摘要皆不同。位元組不同可能只是格式不同。這份名單是排查順序，並未確認 30 個衝突。

| 來源組合 | 重疊鍵 |
|---|---|
| 本體 × SAN（27） | blizzard、closecombat、dracometeor、dragonclaw、drainpunch、fireblast、flamethrower、gigadrain、hydropump、icebeam、iceshard、leafstorm、leechseed、nastyplot、protect、psychic、rockslide、shadowball、shadowclaw、sludgebomb、suckerpunch、swordsdance、thunder、thunderbolt、waterpulse、watershuriken、willowisp |
| FKM × SAN | aurasphere_lucario |
| FKM × 本體 | watershuriken_greninja |
| zamega × SAN | lightofruin |

### 三個可推翻的假設

**噴射火焰**　對照 [#1 的動作紀錄](../move-sync.md)。本體的動畫 delay 1.25 秒，加 0.25 秒後出現目標效果，再等 0.65 秒解除 effects。SAN 原版預計 0.997 秒解除。V4 預計 1.847 秒，簡化測試架 F108 接觸、約 F111 放行。三者都是腳本推算。若伺服器已選 V4 且放行確實在預定點，仍看見提早掉血，就追查是否配錯傷害事件、來源早已變更或客戶端起噴過晚。先停止繼續調 pause。

**甲賀忍蛙的水手裡劍**　通用 watershuriken 有 SAN 和本體兩份，專屬 watershuriken_greninja 另有 FKM 和本體兩份。本體專屬檔會看 hit_count。FKM 專屬檔呼叫 water_shuriken_effect。本機 enable_water_shuriken 與 synchronize_move_damage 都為 true，water_shuriken_duration_ticks 為 80。WaterShurikenKeyframe.play 將時長限制在 45 至 140 tick，交給 AbstractEffectKeyframe.finishAfterEffect。在觸發成功、同步開啟且時長為正的路徑，80 ÷ 20 對應 4 秒等待。其他分支可能立即完成。此值描述關鍵幀的等待，首次飛鏢接觸及各段 HP 尚待測。普通與智蛙都要記錄實際選檔，不能從外觀斷定作者。

**超夢噴射火焰**　JoStar 的 flamethrower_mewtwo 依 mega_x 或 mega_y 分支。普通走 jo_mewtwo:special，Mega 走 cobblemon:flamethrower。若只追通用鍵就會漏掉入口。做一次普通與 Mega 對照，記錄實際分支及最終有效時間軸。

## 發布與附屬模組

對照 [v6.1FIX.4](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/releases/tag/v6.1FIX.4) 的 metadata.zip 內 file-index.json。本機 SAN 主檔的 SHA-256 為 `6c9e6bf01bef76a1cc955717aeca8feeab57c352addfa4e4369d6023b7346b57`，與清單一致。本體、FKM、神獸擴展、zamega、對戰鏡頭、Battle Extras 的 JAR 和 FKM 設定也相符。

**本機 JoStar 大集合、global_packs.toml 和 cobblemon-battle-extras.json 與該清單摘要不同**。尚未確定語意差異。此數量快照只代表本機。依 [伺服器同步說明](../SERVER_AI_README.md)，本包會把 resourcepacks/ 納入全域資料包來源。先比對雙端的實際啟用清單與設定，不覆蓋玩家或管理員的檔案。

| 待隔離的路徑 | 已見到的入口 | 試驗 |
|---|---|---|
| Battle Extras | BattleHealthChangeHandlerMixin 記錄傷害百分比 | 同時拍血條和戰鬥文字，分清誰先揭示結果 |
| Jo Battle Camera | JoAnimationMixin、JoBattleMessageMixin 收到動畫與訊息 | 固定觀戰角度比對鏡頭切換與 HP 事件 |
| 訓練家、對戰塔、團體戰、CobbleAction | prepareMove、afterDamage、BossDamageInstructionMixin、Raid 的 MoveInstructionMixin、onMove | 從野戰基線逐個換模式，保持同招、同模型 |
| Mega、極巨化和 Z 招式 | 形態分支、獨立過場與鏡頭模組 | 確認換模型後錨點、上一段動畫與下一動作的交界 |

上述入口僅證明有介入機會。判定責任需同一事件鏈的時序證據和單一變因對照。
