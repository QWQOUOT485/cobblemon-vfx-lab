# Battle Sync Observer 0.1.0

只讀診斷版，對應 Minecraft 1.21.1、Fabric Loader 0.19.1、Cobblemon 1.8.4。噴射火焰的專屬觀測點適用於 SAN ＋ Inferno V4。用於[同步路線圖 M1](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/blob/main/docs/battle-sync/roadmap.md)，不改傷害或調整出招時間。

## 第一次測量

1. 在隔離副本先做未安裝的 1 倍速對照，固定視角、距離、姿勢及光影。先錄地面噴火龍打非致死目標，再單獨改成擊倒。保留相同場所的目標視角。
2. 關閉測試實例，把 `astra-battle-observer-0.1.0.jar` 放在副本的 mods。保留原有 SAN 和 Cobblemon。單機整合伺服器可在同一程序收到兩側紀錄。專服測試必須分別裝在測試服和要觀測的玩家端。只裝玩家端不會取得遠端伺服器事件。無需更新正式服或發布整合包補丁。
3. 重啟後重複原操作。每個程序在工作目錄的 `logs/battle-sync/` 產生自己的 JSONL。正常退出後再讀取。若沒有記錄，先檢查 latest.log 的載入版本與 Mixin 警告。注入是選配，缺事件不能視為零延遲。移除測試 JAR 並重啟可完全還原。暫停寫檔可加入 JVM 參數 `-Dbattlesync.off=true`，此時注入仍在，正式對照請移除 JAR。
4. 用 Python 3.11 以上執行下方指令。先看單一檔案的時間表、漏記事件與重複記錄，再用影片逐筆確認配對。不同檔案分開跑。

```powershell
py analyze.py run.jsonl --out report.json
py analyze.py run.jsonl --pairs manual.csv --out paired.json
```

manual.csv 的欄位與示例如下。將代號換成同一份玩家記錄中已確認的 fx_contact_cue 和 hp_first 的 token。無法確認就保留未配對，禁止依時間最近猜測。group 請用匿名測試組別。

```csv
fx,animation,group
t5,t8,ground-normal-1x
```

負值代表 HP 數值早於特效提示，正值代表較晚。這是程式事件代理值，真正的接觸與血條可見首幀仍需影片。統計值只含成功配對項，完整性旗標也無法辨認整個缺席的模組。請依[實驗與驗收表](https://github.com/QWQOUOT485/lets-go-cobblemon-tech/blob/main/docs/battle-sync/lab.md)另記未配對、無效招式及實際畫面。

## 事件怎麼讀

| 事件 | 觀測位置及限制 |
|---|---|
| source_snapshot | ActionEffects 重載後查六個候選檔，含堆疊數、來源標籤、至多 256 KiB 的內容雜湊和世代。token 是註冊表的時間軸物件代號。查詢結果不保證與解析時資料完全一致 |
| cast → effects_pass | MoveInstruction 派發段開始至 effects 條件首次可通過的檢查。cast.key 由實際傳入的時間軸物件反查，timeline 可與同一程序的快照 token 對照。沒有追蹤後續巢狀分支 |
| damage_dispatch → hp_send_request | DamageInstruction 的執行段與呼叫 sendSidedUpdate 前。cast 欄位是致因物件代號，只有對得上 cast.token 才能歸因。送出要求不等於網路送達 |
| hp_write、faint_instruction | 兩條 HP 寫入分支的 setter 返回後，以及倒下指令入口。前者 token 為戰鬥寶可夢，後者為戰鬥物件。不是畫面上的退場時刻 |
| hp_handle → hp_queued | 玩家端 HP 封包處理入口和動畫入列，token 為封包 |
| hp_animation_start → hp_first | 首次呼叫血條動畫與數值第一次改變，token 為動畫。同一欄位也可能換人或回血 |
| fx_start → fx_launch → fx_contact_cue → fx_cut | Inferno 的單次發射器首次更新、發射、飛行滿 0.25 秒的有效提示及收招。ageSec 是演出時鐘，並非跨端時間 |
| dropped | 佇列滿時的累計遺失量。嚴重錯誤、程序中斷或寫入失敗也可能遺失尾端資料 |

seq 是程序內序號，monoUs 是該程序的單調時間。不要跨程序直接相減。弱引用物件代號只在該次執行有效。本版沒有新增網路封包、共享的跨端施放序號、通用骨架追蹤、戰鬥文字或直接的畫面辨識。請勿上傳原始日誌、設定或玩家資料。

### 對照檔案

本機與伺服器基準副本的 Cobblemon、SAN 主檔和神獸擴展、FKM、ZA Mega、Battle Extras JAR 及 FKM 設定的 SHA-256 相同。global_packs.toml、JoStar 大集合及 Battle Extras 用戶設定不同。仍需核對實際啟用順序和遠端現況。

| 資源 | 本機原始 JSON 的 SHA-256 前 16 碼 |
|---|---|
| 本體 flamethrower | b196341861f4bcbe |
| SAN V4 flamethrower | ed223b8dd625e99d |
| 本體 watershuriken_greninja | f1377999d8c815bf |
| FKM watershuriken_greninja | 88d274fb1bc792aa |

## 從原始碼重建與離線檢查

在本倉庫 BattleSync 目錄執行。JDK 21、Python 3.11 以上。將下列變數設為本機的絕對路徑。bin 是 JDK bin，mix 是 sponge-mixin 0.8.7 JAR，lib 是 Minecraft libraries，game 是測試版本目錄，cb 是本機原始 Cobblemon JAR。export 指向尚不存在的資料夾。Knot 測試只適用本整合包的檔名與版本，會在暫存目錄處理已安裝的類別，於遊戲開始前結束獨立 JVM。不要提交或散布輸出的第三方 class。

```powershell
py build.py --bin $bin --mixin $mix
py -m unittest discover -s tests
$obs = 'build/astra-battle-observer-0.1.0.jar'
py tests/knot_check.py --bin $bin --libraries $lib --game $game --observer $obs --export local/export
py tests/health_check.py --bin $bin --cb $cb --mixin $mix --observer $obs --export local/export
```

首版離線結果：13 個分析測試、100 筆寫入與關閉記錄測試通過。隔離 Fabric Knot 測試載入七個目標類別，核對 13 個回呼。使用替身對戰物件執行實際血條動畫，100 → 50 與 100 → 0 的每步數值、完成訊號都與未注入版相同，兩次各記到一次 hp_first。另用本機 Inferno 測試架比對 252 張 PNG，全部位元組相同。三個鏡位皆在 1.55 秒起噴、1.8 秒發出提示、2.6 秒收招。以上未涵蓋整包遊戲啟動、真實伺服器派發、多人封包與遊戲效能。
