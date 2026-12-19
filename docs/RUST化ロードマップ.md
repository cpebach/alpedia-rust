# alpedia-rust 全体Rust化ロードマップ

> このリポジトリは [cpebach/alpedia](https://github.com/cpebach/alpedia) を 1a99ed1（2026-12-17）でフォークし、
> 残っている Python をぜんぶ Rust に移植するための作業場です。

## 現状（フォーク時点の実測）

| 言語 | 行数 | 内訳 |
|---|---:|---|
| Rust | 64,020 | `dev/native/alpedia_core`（物理・ゲーム本体・画面. pyo3）＋ `dev/native/alpedia_view`（wgpu 描画・音声） |
| Python | 35,340 | 190 ファイル。うち約 3,600 行は Rust 版の薄い再エクスポート（shim）。実質の移植対象は約 27,000 行 |

すでにエンジン本体（物理・ワールド・描画・UI）は Rust 化済みで、Python は「入口・MOD・ムービー制作ツール・便利道具・テスト」に残っている。

## 基本方針

1. **常動く分支を保つ** — 移植のたびに `dev/tests`（pytest）と `cargo test`（alpedia_core は `--no-default-features`）を通す
2. **Python 側 API は変えない** — 移植中は pyo3 shim（Python から見て同じ顔の Rust）に置き、後で shim ごと外す
3. **MOD は最終的に Rust クレート** — `alpedia::mod` API（trait + linkme 登録）。過渡期は既存 Python MOD と併存可能にする
4. **終了条件** — CPython を埋め込まない `cargo run` 単体バイナリで、ストーリー「それでも」が序章〜終章まで遊べる（パッケージ版から Python 同梱を削除）

## フェーズ

- [x] **P0 足場** — Cargo ワークスペース整備（リポジトリ直下に `Cargo.toml`。メンバー: `dev/native/alpedia_core` / `dev/native/alpedia_view` / `crates/alpedia_mod_api`）。`[profile]` はルートへ集約、CI の rust-cache はルート target へ変更。MOD API 第一案 `crates/alpedia_mod_api`（`AlpediaMod` trait・`GameEvent`・`ModRegistry`。cargo test 通し）を作る。alpedia_app（CPython なしの単体バイナリ）は P5 で起こす
- [x] **P1 dev/main の残 Python（約 2,300 行）** — 完了（範囲は進捗 2026-12-18 の通り再編：Addon/機器 behavior 依存の rail/scenery/bedlift/tutorial_* は P2、client_rs の画面は P4、`paths`/`log` は CPython グルーなので P5 で削除。それ以外は定数・表・本体を Rust へ移植し shim 化済み）— `rail.py(789)` `tutorial_drone.py(220)` `bedlift.py(135)` `client_rs/map_screen.py(494)` `client_rs/seat_screen.py(147)` `config.py` `paths.py` `log.py` `content.py` `netclient/netserver` `fastphys.py` `extensions.py` `terrain_earth.py` `tutorial*.py` `winperf.py` → alpedia_core へ
- [ ] **P2 MOD 実行系の Rust 化** — `modcode`/`modmeta`/`hooks` の MOD 呼び出しを Rust 側ネイティブ登録に拡張（`alpedia_mod_api` クレート）。addon イベント・ブロック定義・GUI パネルの trait を決める
- [ ] **P3 MOD 本体の移植（約 15,600 行）** — 大きい順: `story/addon.py(2257)` `megalopolis/transit.py(1471)` `city/cities.py(1009)` `megalopolis/addon.py(817)` `story/sites.py(702)` `story/programs.py(605)` `megalopolis/build.py(566)` `city/cliffside.py(533)` `city/ui.py(532)` `city/client.py(344)` `story/client.py(457)` `city/citylife.py(485)` `city/settlements.py(451)` `city/metro.py(395)` `scenario_blocks/addon.py(355)` `city/blockify.py(297)` `city/politics.py(285)` …（計62ファイル。MOD ごとに分支・`test_story.py` 等は移植後も通す）
- [ ] **P4 movies/cinema（約 5,900 行）** — 収録用オフラインレンダを alpedia_view 側に移植（`cinema/fx.py(657)` `actor.py(439)` `scenes/lib.py(552)` …）。シーン定義（m01〜m11）は Rust データ＋関数で記述
- [ ] **P5 道具・梱包・テスト** — `dev/tools/*`（約 2,100 行）を xtask 化、`packages/windows/build/*` を Rust ビルドスクリプト化、pytest 12 本（約 4,800 行）を cargo test / Rust 連携テストへ、CPython 削除

## 作業ルール

- 1 モジュール = 1 commit（上と合わせる。issue 番号 A-xx / C-xx を流用）
- 移植した Python ファイルは同じ commit で shim 化 or 削除
- 動かなくなったら容赦なく revert（進捗表はこのファイルのチェックボックス）

## 進捗

| 日付 | やったこと |
|---|---|
| 2026-12-17 | リポジトリ作成（alpedia 1a99ed1 をフォーク）、ロードマップ策定 |
| 2026-12-17 | **P0 完了**: ルート Cargo ワークスペース化（core/view/mod_api）＋ MOD API 第一案 `alpedia_mod_api`（テスト付き）＋ CI 修正 |
| 2026-12-18 | P1-1: `config.DEFAULTS` → `config_defaults()`、`content.SCRIPT_README` → `misc.rs` const（Rust 側の `imp("main.content")` 3 箇所も削除）。既定値は HEAD と deep-diff 一致確認 |
| 2026-12-18 | P1-2: `blocks.py` の表 26 種（STATEMENTS/SENSORS/EXPR_PALETTE など）→ `blocks.rs` の `TABLES_JSON` + `blocks_tables()`。HEAD と deep-diff 一致・181 テスト OK。blocks.py 266→78 行 |
| 2026-12-18 | P1 残りの方針: `rail.py`(789)/`scenery.py`/`bedlift.py`/`tutorial_*` は Addon・機器 behavior 依存なので P2（MOD 実行系の Rust 化）とまとめて移植。`client_rs/map_screen/seat_screen` は view 側 UI 移植（P4 寄り）。P1 で残るのは定数入り口系（construct/shape の事前計算、path/log/native の入口） |
| 2026-12-18 | P1-3: `construct.py` の事前計算（CORNER_BITS/FACE_QUADS/JOINT_PAIRS/EDGE_PAIRS…）→ `construct_tables()`、`shape.py` の OFFS8/FACET_SCALE → `shape_offs8()`/`shape_facet_scale()`（topo.rs の FACET_SCALE と一本化）、`fastphys.PARALLEL_MIN_VOXELS` → Rust の値を参照。HEAD と deep-diff 一致（dtype 含む）・181 テスト OK |
| 2026-12-18 | P2-1: MOD API 確定 — `alpedia_mod_api::Addon` trait を本体 `game/hooks.rs` の 35 口と 1:1 で定義（引数は全部所有型 `Py<PyAny>`/数値にして `dyn Addon + Send` の object safety を維持。CPython 削除時にハンドル差し替え可能な形）。`register()`/`take_all()` の静的登録＋`ModRegistry`（同一 NAME 排除・blocks/goals 集積）、`GameEvent`（目標・章）、`Panel`（GUI 第一案）追加。cargo test 3 本 OK |
| 2026-12-18 | P2-2: ネイティブ MOD の結線 — core 側に `NativeAddon` pyclass（game/modbridge.rs。hooks.rs と同じ口をダックタイピングで転送。jetpack が None の時だけプレイヤーの現在値を通す基底と同じ振る舞い）を作り、`modcode_world_addons()` が `alpedia_mod_api::make_all()` を Python MOD と同じ列に混ぜる形に。mod_api 側は `jetpack -> Option<(bool, Obj)>` に修正＋`register_factory()`/`make_all()`/`clear_registered()`（ワールドごとに新しい実体）追加。dev/tests/test_native_mods.py（全 35 口の存在と既定値の形を検査）追加。cargo test 4 本・181+3 テスト OK |
| 2026-12-18 | CI 赤の修正 — P1 からの失敗は `cargo test` 自体でなく dll コピー元（ワークスペース化で作物がルートの `target/ci` へ移動、CI は `dev/native/alpedia_core/target` を見ていた）。ci.yml 修正で緑確認（run 50221753197）。P2-3 調査: `blocks_register_ext` はブロック**プログラム**のパレット用。素材・機器は `Registry`（sauce/base・mods の JSON）なので、ネイティブ MOD の `blocks()` は Registry へのプログラム定義追加口を作って結ぶ |
| 2026-12-18 | P2-3: ネイティブ MOD の定義・合図結線 — `Registry` に `add_def()`（JSON と同じ形の定義をプログラムから足す口。継承・上書き・type 検査は JSON と同じ約束）を足し、`load()` で `alpedia_mod_api::definitions()`（実体を消費せずに定義だけ集める）を受け取り素材に注册（決め事: 「石」の物性をついで表示名と質量だけ差し替え。テクスチャ・物性は MOD の JSON から `extends: "demo.block"` で上書き可能、同じ ID があれば JSON 優先）。合図は `modbridge_emit_event(world.addons, "goal"/"block_broken"/"chapter"/"player"/"radio", {...})` で GameEvent を配るほか、`World::remove`（ブロック破壊）からは本体から直接 `BlockBroken` を配信。`GameEvent` は本体が作る側なので non_exhaustive をやめ、MOD 側は `_` 腕でマッチする約束に。GUI パネル方針: `Panel` trait（client 側・1 秒ごと程度の行更新・見出しと行だけ）を確定し、実接続は P4 の view 移植時（パネルの並べ順・キー操作は画面側の仕事、MOD は中身だけ返す）。cargo test（mod_api 5 本・core lib 20 本）・184+4 Python テスト OK。CI 緑確認（run 50226133405） |
| 2026-12-18 | P2-4: `bedlift.py`（ベッド・エレベーター 135 行）→ `game/bedlift.rs` に移植 — `interact_device`（MOD）のうしろから `World::interact` が `bedlift::interact` を直接呼ぶ、`respawn` が `bed_point` を参照。ベッドは `world.settings["beds"]`（名前→構築物 ID・セル）に覚え、保存可なら保存。壊されたら忘れる。エレベーターは同 name・RANGE 2000 m 以内を高さ順（同高は近い順）で巡回、出口は向きの前の床を raycast で探して立つ。`voxel_frames`(n,3,3) から向き、`nearest_planet`/`Planet::up` で「上」。bedlift.py 削除。cargo test 20 本 OK（テスト実行は Python dll を PATH に）、Python 188 テスト OK |
| 2026-12-18 | P2-5: `tutorial_drone.py`（220 行）→ shim（16 行）— 機体の形は `game/misc.rs` の `drone_voxels`/`drone_remote_voxels`（P1 で移植済み）を再export。看板文 `SIGNS`・Python スクリプト `REMOTE_SCRIPT`/`DRONE_SCRIPT`・`CHANNEL` は死者と確認（story の `_write_scripts` は `programs.PROGRAMS` のブロックプログラム drone/drone_remote を scripts/ に配る側だけを使う）なので削除。story 10 テスト OK |
| 2026-12-19 | P2-6: `rail.py`（約 790 行・レールと車輪の物理）→ `game/rail.rs` + 10 行 shim で移植 — `Track`（長さ s の位置・接線/上向・`nearest`・`hit`：レール上面のずれ h とフランジ横 side、距離順の選択）、`RailAddon`：車輪ごとの地面 SDF またはレール当たり、ばね支持、ローター駆動輪（巡航と着席 W/S・離すと停止）、自由車輪は drive モーター（電力はバッテリーから 力×速さ）、レール引き寄せ・車軸直角・車止め（つながった端では止めない）、`riding`（key/s/v）。`World::load` が結線。megalopolis 等は shim 再export。test_rail 21 本 OK（ローター分岐の slip へのフォールスルー、横減衰 `vw·rr`、devs 反復の電池検出を原実装と突き合わせ修正）。cargo test 20 OK。Python 188 テスト OK |
| 2026-12-19 | P3-1: story MOD の台本データ script.py（509 行・章・目標・セリフ・BGM・ムービー）→ game/story.rs + story_script.json に移植（blocks.rs の TABLES_JSON と同じ流儀。shim は JSON を dict・tuple に展開するだけ。台本行は (話し手, 文) の tuple、RADIO は set）。原本のゴールデンダンプと deep-diff で完全一致（int と float の別まで）。 test_story 10 本 OK・cargo test 20 本 OK・Python 188 テスト OK |
