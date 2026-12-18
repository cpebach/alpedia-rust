//! Rust MOD（`alpedia_mod_api::Addon`）を、Python 側の Addon（game/hooks.rs と同じ口）として
//! ワールドに足すブリッジ（P2-2）。
//!
//! 本体の呼び出し側はダックタイピング（`addons` の各々に `call_method1("before_physics", ...)`）なので、
//! 同じ名前の口を持つ [`NativeAddon`] を `modcode_world_addons` の結果に混ぜれば、既存の dispatch は
//! そのまま動く。CPython 削除（P5）のときは、この pyclass を本体の Addon 呼び出し直結に置き換える。
//!
//! 返り値の形は hooks.rs の約束に合わせる（before_physics → 反復可能、item_allowed などは真の bool か
//! None、jetpack は (使えるか, 噴射の向き) のタプル。trait が None を返した jetpack は
//! 「決めない」なので、プレイヤーの今の状態をそのまま通す）。

use std::sync::Mutex;

use alpedia_mod_api as api;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyList, PyTuple};

use crate::game::player::{ply, Player};
use crate::game::registry::Registry;

/// Rust MOD 1 つを、Python 側 Addon と同じ顔で見せる器
#[pyclass(module = "alpedia_core")]
pub struct NativeAddon {
    pub(crate) inner: Box<dyn api::Addon + Send>,
    /// modcode_world_addons が立てる MOD ID（ネイティブは None のまま。画面側 MOD 検索は使わない）
    #[pyo3(get, set)]
    pub(crate) mod_id: Option<PyObject>,
}

impl NativeAddon {
    /// Rust 側から作る（Python からは作らない）
    pub fn wrap<'py>(py: Python<'py>, a: Box<dyn api::Addon + Send>) -> PyResult<Bound<'py, NativeAddon>> {
        Ok(Py::new(py, Self { inner: a, mod_id: None })?.into_bound(py))
    }
}

// --- 定義・読み込み・1 ティック -----------------------------------------------
#[pymethods]
impl NativeAddon {
    #[getter]
    fn name(&self) -> &'static str {
        self.inner.name()
    }
    #[getter]
    fn settings_keys<'py>(&self, py: Python<'py>) -> Bound<'py, PyTuple> {
        PyTuple::new_bound(py, self.inner.settings_keys())
    }
    #[getter]
    fn resource_rules(&self) -> bool {
        self.inner.resource_rules()
    }
    /// この MOD が足すブロック（[{"id","display","mass"}]。P2-3 で本体の素材表と結ぶ）
    #[getter]
    fn blocks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let out = PyList::empty_bound(py);
        for b in self.inner.blocks() {
            let d = PyDict::new_bound(py);
            d.set_item("id", b.id)?;
            d.set_item("display", b.display)?;
            d.set_item("mass", b.mass)?;
            out.append(d)?;
        }
        Ok(out)
    }
    /// この MOD が足す目標（[{"id","hint"}]）
    #[getter]
    fn goals<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let out = PyList::empty_bound(py);
        for g in self.inner.goals() {
            let d = PyDict::new_bound(py);
            d.set_item("id", g.id)?;
            d.set_item("hint", g.hint)?;
            out.append(d)?;
        }
        Ok(out)
    }

    fn on_load(&mut self, world: PyObject) {
        self.inner.on_load(world)
    }
    fn on_save(&mut self, world: PyObject) {
        self.inner.on_save(world)
    }
    fn before_physics<'py>(&mut self, py: Python<'py>, world: PyObject, dt: f64) -> Bound<'py, PyList> {
        PyList::new_bound(py, self.inner.before_physics(world, dt))
    }
    fn colliders<'py>(&mut self, py: Python<'py>, world: PyObject, lo: PyObject, hi: PyObject, margin: PyObject) -> Bound<'py, PyList> {
        PyList::new_bound(py, self.inner.colliders(world, lo, hi, margin))
    }
    fn after_physics(&mut self, world: PyObject, cons: PyObject) {
        self.inner.after_physics(world, cons)
    }
    /// 毎ティック（hooks.rs には無い追加の口。本体の結線は P2-3）
    fn tick(&mut self, dt: f64) {
        self.inner.tick(dt)
    }
}

// --- 問い合わせ・操作 -----------------------------------------------------------
#[pymethods]
impl NativeAddon {
    fn raycast(&mut self, world: PyObject, o: PyObject, dvec: PyObject, max_t: f64) -> Option<PyObject> {
        self.inner.raycast(world, o, dvec, max_t)
    }
    fn push_sphere<'py>(&mut self, py: Python<'py>, world: PyObject, center: [f64; 3], r: f64) -> Bound<'py, PyList> {
        PyList::new_bound(py, self.inner.push_sphere(world, center, r))
    }
    fn interact(&mut self, world: PyObject, c: PyObject, i: i64) -> Option<PyObject> {
        self.inner.interact(world, c, i)
    }
    fn on_placed(&mut self, world: PyObject, hit: PyObject, c: PyObject) {
        self.inner.on_placed(world, hit, c)
    }
    fn on_scenery_talk(&mut self, world: PyObject, place: PyObject, tag: PyObject) -> Option<PyObject> {
        self.inner.on_scenery_talk(world, place, tag)
    }
    fn respawn_point(&mut self, world: PyObject, player: PyObject) -> Option<PyObject> {
        self.inner.respawn_point(world, player)
    }
    fn on_respawn(&mut self, world: PyObject, player: PyObject) -> Option<PyObject> {
        self.inner.on_respawn(world, player)
    }
    fn item_allowed(&mut self, world: PyObject, item: PyObject) -> Option<bool> {
        self.inner.item_allowed(world, item)
    }
    fn blueprints_allowed(&mut self, world: PyObject) -> Option<bool> {
        self.inner.blueprints_allowed(world)
    }
    fn block_categories<'py>(&mut self, py: Python<'py>, world: PyObject) -> Option<Bound<'py, PyList>> {
        self.inner.block_categories(world).map(|v| PyList::new_bound(py, v))
    }
    fn block_allowed(&mut self, world: PyObject, kind: PyObject) -> Option<bool> {
        self.inner.block_allowed(world, kind)
    }
    fn block_hint(&mut self, world: PyObject, blocks_file: PyObject) -> Option<PyObject> {
        self.inner.block_hint(world, blocks_file)
    }
    fn on_npc_talk(&mut self, world: PyObject, key: PyObject) -> Option<PyObject> {
        self.inner.on_npc_talk(world, key)
    }
    fn interact_device(&mut self, world: PyObject, c: PyObject, i: i64, d: PyObject, dd: PyObject) -> Option<PyObject> {
        self.inner.interact_device(world, c, i, d, dd)
    }
}

// --- 資源・ジェットパック・マルチ・マップ ----------------------------------------
#[pymethods]
impl NativeAddon {
    fn pay(&mut self, world: PyObject, cost: PyObject) -> bool {
        self.inner.pay(world, cost)
    }
    fn refund(&mut self, world: PyObject, cost: PyObject) {
        self.inner.refund(world, cost)
    }
    fn on_device_placed(&mut self, world: PyObject, c: PyObject, i: i64) {
        self.inner.on_device_placed(world, c, i)
    }
    fn on_dig(&mut self, world: PyObject, hit: PyObject, resource: PyObject) {
        self.inner.on_dig(world, hit, resource)
    }
    fn on_water(&mut self, world: PyObject, hit: PyObject) -> bool {
        self.inner.on_water(world, hit)
    }
    /// trait が None（決めない）なら、プレイヤーの今のジェットパック状態をそのまま通す
    /// （hooks.rs の Addon 基底と同じ振る舞い。基底と違いMODは「決めた時だけ」返す設計）
    fn jetpack(&mut self, py: Python<'_>, world: PyObject, player: &Bound<'_, PyAny>, dt: f64, thrust_dir: PyObject) -> PyResult<Py<PyTuple>> {
        let (f, td) = match self.inner.jetpack(world, player.clone().unbind(), dt, thrust_dir.clone_ref(py)) {
            Some((f, td)) => (PyBool::new_bound(py, f).to_object(py), td),
            None => (Player::g_jetpack(ply(player)?)?.to_object(py), thrust_dir),
        };
        Ok(PyTuple::new_bound(py, [f, td]).unbind())
    }

    fn on_player_join(&mut self, world: PyObject, player: PyObject) {
        self.inner.on_player_join(world, player)
    }
    fn net_state(&mut self, world: PyObject) -> Option<PyObject> {
        self.inner.net_state(world)
    }
    fn net_apply(&mut self, world: PyObject, state: PyObject) {
        self.inner.net_apply(world, state)
    }
    fn net_client_tick(&mut self, world: PyObject, dt: f64) {
        self.inner.net_client_tick(world, dt)
    }
    fn net_ref_of(&mut self, obj: PyObject) -> Option<PyObject> {
        self.inner.net_ref_of(obj)
    }
    fn net_ref(&mut self, world: PyObject, kind: PyObject, id: PyObject) -> Option<PyObject> {
        self.inner.net_ref(world, kind, id)
    }

    fn map_places(&mut self, world: PyObject) -> Option<PyObject> {
        self.inner.map_places(world)
    }
    fn map_routes(&mut self, world: PyObject) -> Option<PyObject> {
        self.inner.map_routes(world)
    }
    fn map_detail(&mut self, world: PyObject, place_id: PyObject) -> Option<PyObject> {
        self.inner.map_detail(world, place_id)
    }
    fn seat_keys(&mut self, world: PyObject, c: PyObject) -> Option<PyObject> {
        self.inner.seat_keys(world, c)
    }
}

// ---------------------------------------------------------------- 定義注入・合図

/// ネイティブ MOD のブロック定義を素材表に足す（Registry.load から呼ぶ）。
/// 決め事: 「石」の定義を継承して表示名と質量だけ差し替える（テクスチャ・物性は MOD の JSON で
/// `{"id": "...", "extends": "demo.block"}` と書けば上書きできる）。同じ ID が既にある場合は
/// errors に書いてスキップ（JSON の定義が優先）
pub fn register_native_defs(py: Python<'_>, reg: &Registry) -> PyResult<usize> {
    let mut n = 0;
    for d in api::definitions() {
        for b in d.blocks {
            let item = PyDict::new_bound(py);
            item.set_item("id", b.id)?;
            item.set_item("name", b.display)?;
            item.set_item("mass", b.mass)?;
            item.set_item("extends", "rock")?;
            if reg.add_def(py, "materials", item.as_any(), d.source, false)? {
                n += 1;
            }
        }
    }
    Ok(n)
}

/// addons の列（world.addons など）からネイティブ MOD だけを選んで GameEvent を配る。
/// Python MOD は素通り（向こうの合図系は story 側が持っている）。borrow 中（再入）は安全に飛ばす
pub fn dispatch_event(addons: &Bound<'_, PyAny>, ev: api::GameEvent) -> PyResult<usize> {
    let mut n = 0;
    for a in addons.iter()? {
        let a = a?;
        if let Ok(nd) = a.downcast::<NativeAddon>() {
            if let Ok(mut b) = nd.try_borrow_mut() {
                b.inner.on_event(&ev);
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Python・story 側からネイティブ MOD へ合図を配る（P3 で story が Rust 化したら本体から直接配る）。
/// kind: "goal" {goal} / "block_broken" {block,x,y,z} / "chapter" {chapter} / "player" {name,online} / "radio" {clip}
#[pyfunction]
#[pyo3(signature = (addons, kind, args=None))]
pub fn modbridge_emit_event(py: Python<'_>, addons: &Bound<'_, PyAny>, kind: &str, args: Option<Bound<'_, PyDict>>) -> PyResult<usize> {
    let g = args.unwrap_or_else(|| PyDict::new_bound(py));
    let s = |k: &str| -> PyResult<String> {
        g.get_item(k)?.ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(format!("{kind}: '{k}' が無い")))?.extract()
    };
    let f = |k: &str| -> PyResult<f64> {
        g.get_item(k)?.ok_or_else(|| pyo3::exceptions::PyKeyError::new_err(format!("{kind}: '{k}' が無い")))?.extract()
    };
    let n = match kind {
        "goal" => { let v = s("goal")?; dispatch_event(addons, api::GameEvent::GoalReached { goal: &v })? }
        "block_broken" => {
            let (b, x, y, z) = (s("block")?, f("x")?, f("y")?, f("z")?);
            dispatch_event(addons, api::GameEvent::BlockBroken { block: &b, x, y, z })?
        }
        "chapter" => { let v = s("chapter")?; dispatch_event(addons, api::GameEvent::ChapterChanged { chapter: &v })? }
        "player" => {
            let v = s("name")?;
            let on: bool = g.get_item("online")?.ok_or_else(|| pyo3::exceptions::PyKeyError::new_err("player: 'online' が無い"))?.extract()?;
            dispatch_event(addons, api::GameEvent::PlayerChanged { name: &v, online: on })?
        }
        "radio" => { let v = s("clip")?; dispatch_event(addons, api::GameEvent::RadioPlayed { clip: &v })? }
        _ => return Err(pyo3::exceptions::PyValueError::new_err(format!("unknown kind: {kind}"))),
    };
    Ok(n)
}

// ---------------------------------------------------------------- 登録・検査用

/// 動作検査用のネイティブ MOD（dev/tests/test_native_mods.py が立てる。何も触らない安全な物）
#[derive(Default)]
struct DemoAddon;

/// 実演 MOD が最後に受け取った合図（検査用。install でリセット）
static DEMO_LAST_EVENT: Mutex<Option<String>> = Mutex::new(None);

impl api::Addon for DemoAddon {
    fn name(&self) -> &'static str {
        "_native_demo"
    }
    fn blocks(&self) -> Vec<api::BlockDef> {
        vec![api::BlockDef { id: "demo.block", display: "実演ブロック", mass: 120.0 }]
    }
    fn goals(&self) -> Vec<api::GoalDef> {
        vec![api::GoalDef { id: "demo_first", hint: "実演ブロックを 1 つ壊す" }]
    }
    fn jetpack(&mut self, _world: api::Obj, _player: api::Obj, _dt: f64, thrust_dir: api::Obj) -> Option<(bool, api::Obj)> {
        Some((true, thrust_dir))
    }
    fn on_event(&mut self, ev: &api::GameEvent) {
        *DEMO_LAST_EVENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{ev:?}"));
    }
}

/// 登録済みのネイティブ MOD を Python 側 Addon の列にして返す（検査用。
/// 普段は modcode_world_addons が自分で make_all して列に足す）
#[pyfunction]
pub fn modbridge_native_addons<'py>(py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
    let out = PyList::empty_bound(py);
    for a in api::make_all() {
        out.append(NativeAddon::wrap(py, a)?)?;
    }
    Ok(out)
}

#[pyfunction]
pub fn modbridge_install_demo() {
    *DEMO_LAST_EVENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    api::register_factory("_native_demo", || Box::new(DemoAddon))
}

#[pyfunction]
pub fn modbridge_clear() {
    api::clear_registered()
}

/// 実演 MOD が最後に受け取った合図の文字列（検査用）
#[pyfunction]
pub fn modbridge_demo_last_event() -> Option<String> {
    DEMO_LAST_EVENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
