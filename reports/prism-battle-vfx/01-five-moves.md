# Prism v1.6.0 五招重製

## 參考、實作與對照條件

以本機的噴射火焰《回合3》作完整度基準。比較起勢、離口、傳遞、接觸、峰值與餘波，每招依自己的題材設計。各招的動畫來源、五階色票、尺寸、發射及接觸幀和原始 SAN 影片路徑均保留在下方。測試為 Cobblemon 1.8.4、SAN 1.0.6，關雲，單一側視角，隔離單機對幸福蛋。使用 960×540 原生擷取，依擷取時間輸出 60 fps。日間和夜間各五場最後驗收。

第一輪 Sun3、Moon3 的問題是遮擋、錐形水柱、尾流過於規律。第二輪 Sun4、Moon4 退回橫向懸空電弧、偏暗的加農光炮和過厚的環。第三輪 Sun5、Moon5 是 v1.6.0 的日夜實拍。程式以現有分派器、向量運算和 Gale/Pulse 橋接為基礎。定位依 mouth、special3、face、special 取樣，缺失時用 SAN 估計。斷流後鎖定殘留位置。獨立水箭龜雙炮和六道寶貝球收回光束繼續使用各自的路徑。

6,510 組幾何檢查涵蓋頂點數值與範圍，距離取 2、6、12，含完整及精簡模式。動作同步問題另外在 v1.6.1 重現並解決。以下幀號是視覺刻度，不等同伺服器 HP 判定。其他模型、多人、光影、完整整合包及血條首次變化未驗收。日夜影片、比較圖和測試資料位置見[證據索引](05-workspace-index.md#v160-五招日夜實拍)。

## 逐招原始規格

### 破壞光線 · Prism 1.6.0

口前聚壓 → 金紅光芯推開弧形波前 → 衝擊面翻開，餘燼分批飛離

- 造型依據為 [Hyper Beam 動畫招式記載](https://bulbapedia.bulbagarden.net/wiki/Hyper_Beam_%28move%29#In_animation)。按發力形式重新設計粒子與幾何。實作見 `CustomVfxMod/prism/src/prism/Rupture.java`。
- 五階色票依序為 #6E0714、#D12812、#FF7E16、#FFDC68、#FFFFFF。
- 沿 SAN 1.0.6 局部 X 軸從發射點 0 指向目標 d，依現有定位與縮放換算。幾何測試取 d = 2、6、12，涵蓋完整及精簡模式。
- 以測試時鐘 3.96 秒計算，60 fps 約 238 幀。發射 1.41 秒（第 85 幀），接觸 1.69 秒（第 101 幀）。局部黑白衝擊按取樣時間切換，實際顯示幀數受遊戲重定時與幀率影響。此處記錄視覺事件，傷害判定沿用原戰鬥流程。
- 隔離實戰為噴火龍對幸福蛋。原 SAN 影片在 BattleSync/local/SAN特效圖鑑/media/hyperbeam.mp4，日夜實拍與對照見 [Prism 原始建置說明](appendix/prism-implementation.md)。

### 加農光炮 · Prism 1.6.0

銀光聚成光圈 → 銀藍光束穿過折射面 → 星芒炸開，金屬碎片翻落

- 造型依據為 [Flash Cannon 動畫招式記載](https://bulbapedia.bulbagarden.net/wiki/Flash_Cannon_%28move%29#In_animation)。按發力形式重新設計粒子與幾何。實作見 `CustomVfxMod/prism/src/prism/Refraction.java`。
- 五階色票依序為 #528EFF、#7AB8FF、#DCE8F6、#DBFBFF、#FFFFFF。
- 沿 SAN 1.0.6 局部 X 軸從發射點 0 指向目標 d，依現有定位與縮放換算。幾何測試取 d = 2、6、12，涵蓋完整及精簡模式。
- 以測試時鐘 4 秒計算，60 fps 約 240 幀。發射 1.46 秒（第 88 幀），接觸 1.7 秒（第 102 幀）。局部黑白衝擊按取樣時間切換，實際顯示幀數受遊戲重定時與幀率影響。此處記錄視覺事件，傷害判定沿用原戰鬥流程。
- 隔離實戰為自爆磁怪對幸福蛋。原 SAN 影片在 BattleSync/local/SAN特效圖鑑/media/flashcannon.mp4，日夜實拍與對照見 [Prism 原始建置說明](appendix/prism-implementation.md)。

### 水炮 · Prism 1.6.0

水勢向口前匯聚 → 深藍水柱翻出白色浪脊 → 水幕分開，飛沫沿拋物線落下

- 造型依據為 [Hydro Pump 動畫招式記載](https://bulbapedia.bulbagarden.net/wiki/Hydro_Pump_%28move%29#In_animation)。按發力形式重新設計粒子與幾何。實作見 `CustomVfxMod/prism/src/prism/Breaker.java`。
- 五階色票依序為 #07245A、#0E5FC4、#1BB9F2、#7CF7FF、#F2FDFF。
- 沿 SAN 1.0.6 局部 X 軸從發射點 0 指向目標 d，依現有定位與縮放換算。幾何測試取 d = 2、6、12，涵蓋完整及精簡模式。
- 以測試時鐘 3.3 秒計算，60 fps 約 198 幀。發射 1.04 秒（第 62 幀），接觸 1.3 秒（第 78 幀）。局部黑白衝擊按取樣時間切換，實際顯示幀數受遊戲重定時與幀率影響。此處記錄視覺事件，傷害判定沿用原戰鬥流程。
- 隔離實戰為拉普拉斯對幸福蛋。原 SAN 影片在 BattleSync/local/SAN特效圖鑑/media/hydropump.mp4，日夜實拍與對照見 [Prism 原始建置說明](appendix/prism-implementation.md)。

### 龍之波動 · Prism 1.6.0

紫光聚出龍首 → 龍顎咬向目標 → 顎部逐段碎裂，尾流斷開

- 造型依據為 [Dragon Pulse 動畫招式記載](https://bulbapedia.bulbagarden.net/wiki/Dragon_Pulse_%28move%29#In_animation)。按發力形式重新設計粒子與幾何。實作見 `CustomVfxMod/prism/src/prism/Wyrm.java`。
- 五階色票依序為 #180C3B、#6F2BE0、#DC2CB9、#2FF2DC、#FFFDF6。
- 沿 SAN 1.0.6 局部 X 軸從發射點 0 指向目標 d，依現有定位與縮放換算。幾何測試取 d = 2、6、12，涵蓋完整及精簡模式。
- 以測試時鐘 3.15 秒計算，60 fps 約 189 幀。發射 1.17 秒（第 70 幀），接觸 1.55 秒（第 93 幀）。局部黑白衝擊按取樣時間切換，實際顯示幀數受遊戲重定時與幀率影響。此處記錄視覺事件，傷害判定沿用原戰鬥流程。
- 隔離實戰為電龍對幸福蛋。原 SAN 影片在 BattleSync/local/SAN特效圖鑑/media/dragonpulse.mp4，日夜實拍與對照見 [Prism 原始建置說明](appendix/prism-implementation.md)。

### 十萬伏特 · Prism 1.6.0

電流從施術者竄出 → 主電弧接近目標引落雷 → 分叉電弧錯開熄滅

- 造型依據為 [Thunderbolt 動畫招式記載](https://bulbapedia.bulbagarden.net/wiki/Thunderbolt_%28move%29#In_animation)。按發力形式重新設計粒子與幾何。實作見 `CustomVfxMod/prism/src/prism/Stormfall.java`。
- 五階色票依序為 #7A2B04、#C85A08、#FFBC14、#FFF05A、#FFFFFA。
- 沿 SAN 1.0.6 局部 X 軸從發射點 0 指向目標 d，依現有定位與縮放換算。幾何測試取 d = 2、6、12，涵蓋完整及精簡模式。
- 以測試時鐘 3.6 秒計算，60 fps 約 216 幀。發射 1.12 秒（第 67 幀），接觸 1.48 秒（第 89 幀）。局部黑白衝擊按取樣時間切換，實際顯示幀數受遊戲重定時與幀率影響。此處記錄視覺事件，傷害判定沿用原戰鬥流程。
- 隔離實戰為皮卡丘對幸福蛋。原 SAN 影片在 BattleSync/local/SAN特效圖鑑/media/thunderbolt.mp4，日夜實拍與對照見 [Prism 原始建置說明](appendix/prism-implementation.md)。
