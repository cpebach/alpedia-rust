//! Alpedia の Rust MOD API（P2 第二案：本体 hooks.rs の 35 口と 1:1）。
//!
//! ねがいの形: MOD はこのクレートだけを見て書ける。ゲーム本体（alpedia_core）は
//! 起動時に [`register`] された [`Addon`] を呼び出す側に回る。
//!
//! ## 過渡期の約束（CPython が本体に残っている間）
//! - ワールド・構築物などの「物」は [`pyo3::Py<pyo3::PyAny>`]（Python 側のオブジェクト）のまま渡る。
//!   Rust MOD は [`pyo3::Python::with_gil`]（再入可）で `bind(py)` して、Python MOD と同じ口（`world.xxx`）を呼ぶ。
//!   CPython 削除（P5）のとき、この型を本体のネイティブハンドルへ置き換える（置き換えやすいよう
//!   引数は全部所有型にしてあり、`dyn Addon` のobject safety を保っている）。
//! - メソッド名・意味は本体 `dev/native/alpedia_core/src/game/hooks.rs` の Addon と同じ。
//!   追加で [`Addon::on_event`]（目標・章などの合図）と [`Addon::tick`] を持つ。
//! - 画面のパネル（GUI）は [`Panel`]（client 側。実接続は P4 の view 移植とき）。
//! - 登録はワールドごとに新しい実体を作る [`register_factory`]（推奨）か、1 回限りの [`register`]。
//!   本体（alpedia_core）はワールドを作る時 [`make_all`] で実体を引き取り、Python 側の Addon と
//!   同じ顔の `NativeAddon`（core 側 game/modbridge.rs）に包んで `world.addons` に足す。
//! - ブロック定義（[`BlockDef`]）は素材表 `Registry` が読み込む時に [`definitions`] で受け取る
//!   （実体は消費しない。core 側は石の定義を継承して素材に足す。上書きは MOD の JSON 側から）。
//! - 合図（[`GameEvent`]）は本体のブロック破壊で自動配りのほか、Python 側からも
//!   `modbridge_emit_event(world.addons, "goal", {...})` で配れる（ストーリー・テスト用）。

use std::sync::{Arc, Mutex, OnceLock};

use pyo3::prelude::*;

/// 引数の型のおさらい（Python 側のオブジェクト。None でも作れる）
pub type Obj = Py<PyAny>;

/// ゲーム本体から MOD への合図（目標判定・章の進行など。hooks に無い「こと」の通知）。
/// 変数は増える予定なので、MOD 側は `_` の腕を残してマッチすること（本体が作る側なので
/// non_exhaustive にすると本体が作れなくなる）
#[derive(Debug)]
pub enum GameEvent<'a> {
    /// プレイヤーが目標を達成した（story の check_<goal> 相当）
    GoalReached { goal: &'a str },
    /// ブロックを壊した
    BlockBroken { block: &'a str, x: f64, y: f64, z: f64 },
    /// 章の切り替わり（ストーリー MOD 用）
    ChapterChanged { chapter: &'a str },
    /// マルチプレイの参加・退出
    PlayerChanged { name: &'a str, online: bool },
    /// 無線（radio）から章の手がかりを再生した
    RadioPlayed { clip: &'a str },
}

/// ブロック 1 つの定義（素材・機器などの JSON 定義に足して登録する。P3 で本体の表と結ぶ）
#[derive(Debug, Clone)]
pub struct BlockDef {
    pub id: &'static str,
    pub display: &'static str,
    /// 1 個の質量 kg
    pub mass: f64,
}

/// 目標 1 つの定義
#[derive(Debug, Clone)]
pub struct GoalDef {
    pub id: &'static str,
    /// プレイヤーに見せるヒント（日本語）
    pub hint: &'static str,
}

/// Rust で書く MOD の最小単位。名前・意味は本体 game/hooks.rs の Addon と同じ（default は何もしない）
pub trait Addon {
    // --- 定義（読み込み時に 1 回読む） -------------------------------------
    /// MOD ID（mods/<id>/mod.json とそろえる）
    fn name(&self) -> &'static str;
    /// world.json に書く自分の項目の名前（保存形式の検査で使う）
    fn settings_keys(&self) -> Vec<&'static str> {
        Vec::new()
    }
    /// true の MOD が入っていると「クリエイティブ」ではなくなる
    fn resource_rules(&self) -> bool {
        false
    }
    /// この MOD が足すブロック
    fn blocks(&self) -> Vec<BlockDef> {
        Vec::new()
    }
    /// この MOD が足す目標
    fn goals(&self) -> Vec<GoalDef> {
        Vec::new()
    }

    // --- 読み込み・保存 -----------------------------------------------------
    /// ワールドを読み込んだ直後（構築物・プレイヤーは読み込み済み）
    fn on_load(&mut self, _world: Obj) {}
    /// 保存する直前。world.settings に自分の状態を書く
    fn on_save(&mut self, _world: Obj) {}

    // --- 1ティックごと ------------------------------------------------------
    /// 物理計算の前。物理で動かさない構築物の ID の列を返す（Python 側では set になる）
    fn before_physics(&mut self, _world: Obj, _dt: f64) -> Vec<Obj> {
        Vec::new()
    }
    /// 範囲 (lo, hi)±margin にある当たり判定用の箱：[(owner, C, A, E, 部品番号)] の組
    fn colliders(&mut self, _world: Obj, _lo: Obj, _hi: Obj, _margin: Obj) -> Vec<Obj> {
        Vec::new()
    }
    /// 物理計算の後。cons の各構築物の ext_events を処理する
    fn after_physics(&mut self, _world: Obj, _cons: Obj) {}
    /// 毎ティック（dt 秒）。hooks.rs には無い追加の口
    fn tick(&mut self, _dt: f64) {}

    // --- 問い合わせ・操作 ---------------------------------------------------
    /// 視線などの交差：{"kind","t","point","normal",...} か None
    fn raycast(&mut self, _world: Obj, _o: Obj, _d: Obj, _max_t: f64) -> Option<Obj> {
        None
    }
    /// 球（プレイヤー）を押し出す：[(押し出し, 法線, owner)]
    fn push_sphere(&mut self, _world: Obj, _center: [f64; 3], _r: f64) -> Vec<Obj> {
        Vec::new()
    }
    /// E で構築物のブロック（機器以外）を触った。メッセージを返したら処理済み
    fn interact(&mut self, _world: Obj, _c: Obj, _i: i64) -> Option<Obj> {
        None
    }
    /// hit（この拡張の raycast の結果）の上に新しい構築物 c を置いた
    fn on_placed(&mut self, _world: Obj, _hit: Obj, _c: Obj) {}
    /// 景色の箱の「触れる物」を E で触った。メッセージを返したら処理済み
    fn on_scenery_talk(&mut self, _world: Obj, _place: Obj, _tag: Obj) -> Option<Obj> {
        None
    }
    /// リスポーンで戻る場所（世界座標）。None なら決めない
    fn respawn_point(&mut self, _world: Obj, _player: Obj) -> Option<Obj> {
        None
    }
    /// リスポーンした。メッセージを返すと画面に出す
    fn on_respawn(&mut self, _world: Obj, _player: Obj) -> Option<Obj> {
        None
    }
    /// item を今使ってよいか（false で使えない、None なら決めない）
    fn item_allowed(&mut self, _world: Obj, _item: Obj) -> Option<bool> {
        None
    }
    /// F8 の「設計図」を出してよいか
    fn blueprints_allowed(&mut self, _world: Obj) -> Option<bool> {
        None
    }
    /// ブロックプログラムのパレットで出してよい種類の ID の列（None なら全部）
    fn block_categories(&mut self, _world: Obj) -> Option<Vec<String>> {
        None
    }
    /// ブロックプログラムのパレットにその文ブロックを出してよいか
    fn block_allowed(&mut self, _world: Obj, _kind: Obj) -> Option<bool> {
        None
    }
    /// ブロックプログラムの見本（完成形）。None なら出さない
    fn block_hint(&mut self, _world: Obj, _blocks_file: Obj) -> Option<Obj> {
        None
    }
    /// 人物（NPC）に E で話しかけた。メッセージを返したら処理済み
    fn on_npc_talk(&mut self, _world: Obj, _key: Obj) -> Option<Obj> {
        None
    }
    /// E で機器を触った（コアの操作より先に呼ばれる）
    fn interact_device(&mut self, _world: Obj, _c: Obj, _i: i64, _d: Obj, _dd: Obj) -> Option<Obj> {
        None
    }

    // --- 資源のルール（サバイバルなど） -------------------------------------
    /// ブロックを置く・読み込む費用。払えなければ false（置かない）
    fn pay(&mut self, _world: Obj, _cost: Obj) -> bool {
        true
    }
    /// ブロックを外したときの返却
    fn refund(&mut self, _world: Obj, _cost: Obj) {}
    /// プレイヤーが機器 i を置いた
    fn on_device_placed(&mut self, _world: Obj, _c: Obj, _i: i64) {}
    /// 地面を掘った
    fn on_dig(&mut self, _world: Obj, _hit: Obj, _resource: Obj) {}
    /// 水面をクリックした。使ったら true
    fn on_water(&mut self, _world: Obj, _hit: Obj) -> bool {
        false
    }
    /// ジェットパック：(使えるか, 噴射の向き)。None は決めない（本体は今の状態をそのまま通す）
    fn jetpack(&mut self, _world: Obj, _player: Obj, _dt: f64, _thrust_dir: Obj) -> Option<(bool, Obj)> {
        None
    }

    // --- マルチプレイ（LAN） -------------------------------------------------
    /// ホスト：参加者が初めて（または戻って）入った
    fn on_player_join(&mut self, _world: Obj, _player: Obj) {}
    /// ホスト：参加者へ送るこの拡張の状態（JSON で書けるもの）
    fn net_state(&mut self, _world: Obj) -> Option<Obj> {
        None
    }
    /// 参加者：net_state で送られた状態を受け取った
    fn net_apply(&mut self, _world: Obj, _state: Obj) {}
    /// 参加者：毎フレーム
    fn net_client_tick(&mut self, _world: Obj, _dt: f64) {}
    /// world.addon_call の引数を相手に送れる形にする（この拡張の物なら (種類, ID)）
    fn net_ref_of(&mut self, _obj: Obj) -> Option<Obj> {
        None
    }
    /// net_ref_of の逆
    fn net_ref(&mut self, _world: Obj, _kind: Obj, _id: Obj) -> Option<Obj> {
        None
    }

    // --- マップ・操縦席 -------------------------------------------------------
    /// マップに載せる場所の一覧（1 秒ごとに呼ぶので、作った一覧を覚えておいて返す）
    fn map_places(&mut self, _world: Obj) -> Option<Obj> {
        None
    }
    /// マップに載せる路線
    fn map_routes(&mut self, _world: Obj) -> Option<Obj> {
        None
    }
    /// マップで場所を選んだときの説明の行
    fn map_detail(&mut self, _world: Obj, _place_id: Obj) -> Option<Obj> {
        None
    }
    /// 操縦席に座っている構築物 c で、この MOD が読むキー
    fn seat_keys(&mut self, _world: Obj, _c: Obj) -> Option<Obj> {
        None
    }

    // --- 追加の合図 -----------------------------------------------------------
    /// 目標・章などの合図（GameEvent）
    fn on_event(&mut self, _ev: &GameEvent) {}
}

/// 画面に足すパネル 1 つ（client 側。view 移植（P4）で実接続する第一案）
pub trait Panel {
    /// パネル ID（MOD ID を接頭詞にする）
    fn id(&self) -> &'static str;
    /// タブ・タイトルに見出し（日本語）
    fn title(&self) -> &'static str;
    /// 更新（1 秒ごと程度）。表示する行（見出し, 本文）の列
    fn rows(&mut self) -> Vec<(String, String)> {
        Vec::new()
    }
}

// ---------------------------------------------------------------- 登録

fn global() -> &'static Mutex<Vec<Box<dyn Addon + Send>>> {
    static REG: OnceLock<Mutex<Vec<Box<dyn Addon + Send>>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(Vec::new()))
}

fn factories() -> &'static Mutex<Vec<(&'static str, Arc<dyn Fn() -> Box<dyn Addon + Send> + Send + Sync>)>> {
    static FAC: OnceLock<Mutex<Vec<(&'static str, Arc<dyn Fn() -> Box<dyn Addon + Send> + Send + Sync>)>>> = OnceLock::new();
    FAC.get_or_init(|| Mutex::new(Vec::new()))
}

/// ネイティブ MOD を登録する（MOD クレートの init・本体の起動時）。**ワールド 1 回限り**の実体。
/// 每次ワールドで新しい実体を作らせるには [`register_factory`] を使うこと（遊ぶ MOD はそちら）。
/// 最終形（P5・CPython なし）では linkme の分散スライスに置き換えて 1 行で生える形にする。
/// 依存クレートがオフラインで増やせないため、当面は明示登録。
pub fn register(a: Box<dyn Addon + Send>) {
    if factories().lock().unwrap().iter().any(|(n, _)| *n == a.name()) {
        return; // 同じ名前の工場が既にある
    }
    let mut g = global().lock().unwrap();
    if !g.iter().any(|e| e.name() == a.name()) {
        g.push(a);
    }
}

/// 「ワールドごとに新しい実体を 1 つ作る」工場を登録する（推奨）。名前で重複排除する。
pub fn register_factory(name: &'static str, f: impl Fn() -> Box<dyn Addon + Send> + Send + Sync + 'static) {
    if global().lock().unwrap().iter().any(|a| a.name() == name) || factories().lock().unwrap().iter().any(|(n, _)| *n == name) {
        return;
    }
    factories().lock().unwrap().push((name, Arc::new(f)));
}

/// ワールド 1 回分の実体を作る（ワールド読み込み時）。
/// 工場は何度呼んでも新しい物を作り、[`register`] の一回物は最初の 1 回だけ出る。
pub fn make_all() -> Vec<Box<dyn Addon + Send>> {
    let facs: Vec<_> = factories().lock().unwrap().iter().map(|(_, f)| Arc::clone(f)).collect();
    let mut out: Vec<Box<dyn Addon + Send>> = facs.iter().map(|f| f()).collect();
    out.extend(std::mem::take(&mut *global().lock().unwrap()));
    out
}

/// 登録を消す（テストの隔離・将来の hot reload）
pub fn clear_registered() {
    global().lock().unwrap().clear();
    factories().lock().unwrap().clear();
}

/// 登録済みを全部取り出す（ワールド読み込み時。取り出し後は空になる）
pub fn take_all() -> Vec<Box<dyn Addon + Send>> {
    std::mem::take(&mut *global().lock().unwrap())
}

/// 登録済み数（検査用）
pub fn registered() -> usize {
    global().lock().unwrap().len()
}

/// MOD 1 つ分の定義のかたまり（source = MOD 名）
#[derive(Debug, Clone)]
pub struct Definitions {
    pub source: &'static str,
    pub blocks: Vec<BlockDef>,
    pub goals: Vec<GoalDef>,
}

/// 登録済みの全 MOD からブロック・目標の**定義だけ**集める（素材表の読み込み時。実体は消費しない。
/// 工場からは検査用の新しい実体を 1 つ作って捨てる。`blocks()`/`goals()` は登録の関数を
/// 呼ばない読み取り専用であること — 一回物の実体は一時的に預かる間ロックを持つ）
pub fn definitions() -> Vec<Definitions> {
    let facs: Vec<_> = factories().lock().unwrap().iter().map(|(n, f)| (*n, Arc::clone(f))).collect();
    let mut out: Vec<Definitions> = facs
        .into_iter()
        .map(|(n, f)| {
            let a = f();
            Definitions { source: n, blocks: a.blocks(), goals: a.goals() }
        })
        .collect();
    let one_shot = std::mem::take(&mut *global().lock().unwrap());
    for a in one_shot.iter() {
        out.push(Definitions { source: a.name(), blocks: a.blocks(), goals: a.goals() });
    }
    global().lock().unwrap().extend(one_shot);
    out
}

/// 1 ワールド分の MOD あつまり（本体側が読み込み時に make して、ティックごとに呼ぶ）
#[derive(Default)]
pub struct ModRegistry {
    pub addons: Vec<Box<dyn Addon + Send>>,
}

impl ModRegistry {
    /// 登録済みを全部引き取って作る
    pub fn from_global() -> Self {
        ModRegistry { addons: take_all() }
    }
    pub fn push(&mut self, a: Box<dyn Addon + Send>) {
        if !self.addons.iter().any(|e| e.name() == a.name()) {
            self.addons.push(a);
        }
    }
    pub fn len(&self) -> usize {
        self.addons.len()
    }
    pub fn is_empty(&self) -> bool {
        self.addons.is_empty()
    }
    /// setup 相当：全 MOD のブロック・目標を集める
    pub fn collect_defs(&self) -> (Vec<BlockDef>, Vec<GoalDef>) {
        let (mut b, mut g) = (Vec::new(), Vec::new());
        for a in &self.addons {
            b.extend(a.blocks());
            g.extend(a.goals());
        }
        (b, g)
    }
    pub fn dispatch(&mut self, ev: &GameEvent) {
        for a in self.addons.iter_mut() {
            a.on_event(ev);
        }
    }
    pub fn tick_all(&mut self, dt: f64) {
        for a in self.addons.iter_mut() {
            a.tick(dt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DemoMod {
        broken: usize,
    }

    impl Addon for DemoMod {
        fn name(&self) -> &'static str {
            "demo"
        }
        fn blocks(&self) -> Vec<BlockDef> {
            vec![BlockDef { id: "demo.block", display: "実演ブロック", mass: 120.0 }]
        }
        fn goals(&self) -> Vec<GoalDef> {
            vec![GoalDef { id: "demo_first", hint: "実演ブロックを 1 つ壊す" }]
        }
        fn on_event(&mut self, ev: &GameEvent) {
            if let GameEvent::BlockBroken { block, .. } = ev {
                if *block == "demo.block" {
                    self.broken += 1;
                }
            }
        }
        fn tick(&mut self, _dt: f64) {
            self.broken += 0;
        }
    }

    #[test]
    fn registry_defs_event_tick() {
        let mut reg = ModRegistry::default();
        reg.push(Box::new(DemoMod { broken: 0 }));
        reg.push(Box::new(DemoMod { broken: 0 })); // 同じ名前は弾く
        assert_eq!(reg.len(), 1);

        let (b, g) = reg.collect_defs();
        assert_eq!(b.len(), 1);
        assert!(g.iter().any(|x| x.id == "demo_first"));

        reg.dispatch(&GameEvent::BlockBroken { block: "demo.block", x: 0.0, y: 0.0, z: 0.0 });
        reg.tick_all(1.0 / 60.0);
    }

    /// グローバル登録を使うテストを直列にする（make_all の取り出しと競合しないように）
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        static L: OnceLock<Mutex<()>> = OnceLock::new();
        L.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn global_register_dedup_take() {
        let _g = lock();
        clear_registered();
        // 他のテストと共有のグローバルなので、取れる数だけ見る（重複排除が動けば OK）
        let before = registered();
        register(Box::new(DemoMod { broken: 0 }));
        register(Box::new(DemoMod { broken: 0 }));
        assert_eq!(registered(), before + 1);
        let taken = take_all();
        assert_eq!(taken.len(), before + 1);
        assert_eq!(registered(), 0);
    }

    /// 工場はワールドごとに新しい実体を作り、一回物は 1 回だけ出る（clear_registered で消える）
    #[test]
    fn factories_and_clear() {
        let _g = lock();
        clear_registered();
        register_factory("demo", || Box::new(DemoMod { broken: 0 }));
        register_factory("demo", || Box::new(DemoMod { broken: 0 })); // 同じ名前は弾く
        register(Box::new(DemoMod { broken: 0 })); // 工場と同じ名前の一回物は入らない
        assert_eq!(make_all().len(), 1);
        assert_eq!(make_all().len(), 1); // 工場は次のワールドでも使える（一回物は消えている）
        clear_registered();
        assert_eq!(make_all().len(), 0);
    }

    /// CPython なしの cargo test でも結べる（Py<PyAny> は所有型なので object safe のまま）
    #[test]
    fn object_safe() {
        let b: Box<dyn Addon> = Box::new(DemoMod { broken: 0 });
        assert_eq!(b.name(), "demo");
    }

    /// 定義だけ集める（実体は消費しない。工場は毎回調べ用、一回物は集めた後も元に戻る）
    #[test]
    fn definitions_no_consume() {
        let _g = lock();
        clear_registered();
        register_factory("demo", || Box::new(DemoMod { broken: 0 }));
        let defs = definitions();
        let d = defs.iter().find(|d| d.source == "demo").expect("demo の定義が見つからない");
        assert!(d.blocks.iter().any(|b| b.id == "demo.block"));
        assert!(d.goals.iter().any(|g| g.id == "demo_first"));
        assert_eq!(make_all().len(), 1); // 実体は消費されていない
        clear_registered();
        register(Box::new(DemoMod { broken: 0 }));
        assert!(definitions().iter().any(|d| d.source == "demo"));
        assert_eq!(registered(), 1); // 一回物も戻っている
        clear_registered();
    }
}
