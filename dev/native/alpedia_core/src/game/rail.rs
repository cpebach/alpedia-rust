//! レールと車輪（本体の機能。MOD ではない）。`main/rail.py` の移植（P2-6、A-53）。
//!
//! - 線路（`Track`）：惑星ローカルの点の並び（レールの上面）。長さ s で位置・向きを引ける。
//!   プレイヤーが置いたレールのブロック（機器 "rail"）からも作るし、MOD（大都市圏など）が add_track で足すこともできる。
//! - 車輪（機器 "wheel"）は大きな円盤。物理で地面・レールの上を転がる。RailAddon が毎ティック、車輪ごとに
//!   地面かレールとの当たりを調べ、支える力（ばね）・前後の力（駆動・ブレーキ・転がり）・横すべりを止める力を
//!   車輪のブロックにかける。
//!   - ローターの出力面の先の車輪は駆動輪：ローターが回る速さで回り、地面（レール）との間のすべりで車を押す（トルクの上限まで）。
//!     座って W/S を押すと駆動輪のローターを前（操縦席の向き）へ回す。離すとローターが止まり車輪も止まる（ブレーキ）。
//!   - ローターの無い車輪は、パラメーター drive の力のモーターつき（座って W/S）か、自由に転がる。
//! - レールのブロック（と MOD の線路）の上ではレールを優先して通る：車輪をレールの真上に引き寄せ、車軸をレールと直角に保つ。
//!   端がつながっていないレールの端では止まる（車止め）。車輪を E で触るとレールに乗らない／また乗る。
//! - ローターの無い車輪のモーターの駆動には電気を使う（構築物のバッテリーから。力 × 速さ）。
//!
//! 結線：`World::load` が Rust の RailAddon を直接足す（`hooks::Addon` の部分クラス）。Python 側の
//! `main/rail.py` は `Track`/`RailAddon` を再export する shim（megalopolis などが `from main.rail import Track` で使う）。

use std::collections::{HashMap, HashSet};

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PySet, PyString};

use crate::game::construct::{a1, arr, con, cross, dev_type, dot, fv, inv3, iv, mean8, v3, v3s, wmean, with_rw, Construct, V3 as M};
use crate::game::planet::Planet;
use crate::game::world::World;
use crate::game::PyDictOps;

type R<T> = PyResult<T>;

const WHEEL_R: f64 = 1.0; // 車輪の円盤の半径（ブロック）
const K_N: f64 = (2.0 * std::f64::consts::PI * 3.0) * (2.0 * std::f64::consts::PI * 3.0); // 地面・レールが支えるばね（1 kg あたり。3 Hz）
const C_N: f64 = 2.0 * 0.7 * (2.0 * std::f64::consts::PI * 3.0); //  ↑ 減衰
const MU_GROUND: f64 = 0.9; // すべりの摩擦（地面）
const MU_RAIL: f64 = 0.35; //  ↑ （レール）
const TAU: f64 = 0.06; // すべりを止める速さ（秒）
const K_RAIL: f64 = (2.0 * std::f64::consts::PI * 4.0) * (2.0 * std::f64::consts::PI * 4.0); // レールの真上へ引き寄せる（フランジ。4 Hz）
const C_RAIL: f64 = 2.0 * 0.8 * (2.0 * std::f64::consts::PI * 4.0);
const K_ALIGN: f64 = (2.0 * std::f64::consts::PI * 2.0) * (2.0 * std::f64::consts::PI * 2.0); // 車軸をレールと直角にそろえる
const C_ALIGN: f64 = 6.0;
const RAIL_CATCH_UP: f64 = 0.6; // 車輪の下がレールの上面からこの高さ（m）までならレールに乗る
const RAIL_CATCH_SIDE: f64 = 0.45; // 横のずれ（m）
const BUF: f64 = 0.3; // 車止め：端から m
const K_BUF: f64 = 400.0;
const C_BUF: f64 = 45.0;
const ROLL: f64 = 0.003; // 転がり抵抗（重さ × 重力 × これ）
const BRAKE_A: f64 = 3.0; // 何も押さずに走っているときのブレーキ（m/s²）
const HOLD_V: f64 = 0.4; // 何も押していないとき、これより遅ければ止める（m/s）
const LINK: f64 = 1.2; // 端と端がこれより近い線路はつながっているとみなす（m）
const SCAN: f64 = 0.5; // 乗れる構築物・レールのブロックを調べる間隔（秒）
const SPREAD_MAX: usize = 512; // 剛体の部分へ力を配る頂点の数の上限（A-55）

// --- 小さなベクトル道具 -------------------------------------------------------

fn add(a: &M, b: &M) -> M {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: &M, b: &M) -> M {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scl(a: &M, k: f64) -> M {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn nrm(a: &M) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
/// Python の _unit（1 組）と同じ：0 ベクトルなら 0 のまま
fn unit(a: &M) -> M {
    let n = nrm(a).max(1e-12);
    [a[0] / n, a[1] / n, a[2] / n]
}
fn clp(x: f64, lo: f64, hi: f64) -> f64 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}
/// Python の np.sign と同じ（0 は 0 のまま）
fn sgn(x: f64) -> f64 {
    if x < 0.0 {
        -1.0
    } else if x > 0.0 {
        1.0
    } else {
        0.0
    }
}
fn neg(a: &M) -> M {
    [-a[0], -a[1], -a[2]]
}
/// 3×3 行列 × ベクトル
fn mv(m: &[[f64; 3]; 3], v: M) -> M {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}
/// 辞書風 o から f64 を読む（無ければ d）
fn fget2(o: &Bound<'_, PyAny>, k: &str, d: f64) -> f64 {
    o.dget2(k, d).and_then(|v| v.extract::<f64>()).unwrap_or(d)
}
/// 行列 diag(m)ᵀr の対称 3×3（Σ mᵢ rᵢ rᵢᵀ。r は com のまわりの相対位置）
fn m3t_m(rs: &[M], m: &[f64]) -> [[f64; 3]; 3] {
    let mut a = [[0.0f64; 3]; 3];
    for (r, w) in rs.iter().zip(m) {
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += w * r[i] * r[j];
            }
        }
    }
    a
}

// --------------------------------------------------------------------------- Track

/// 線路 1 本。pts：惑星ローカルのレールの上面の点 (n,3)、ups：上向き（無ければ惑星の中心から外向き）
#[pyclass(module = "alpedia_core")]
pub struct Track {
    #[pyo3(get)]
    key: String,
    #[pyo3(get)]
    name: String,
    planet: PyObject, // 惑星（center を duck で引く）
    p: Vec<M>,        // 惑星ローカルの点
    u: Vec<M>,        // 区間ごと（補間用は i と i+1）でなく点ごとの上向き
    t: Vec<M>,        // 区間ごとの向き (n-1,3)
    s: Vec<f64>,      // 点ごとの長さ
    bb: (M, M),       // 点の箱（惑星ローカル。近い線路を落とすのに使う）
    #[pyo3(get)]
    length: f64,
}

impl Track {
    /// Rust 側・Python 側どちらからも使う作り手（pts は惑星ローカル）
    pub(crate) fn build(py: Python<'_>, key: String, planet: &Bound<'_, PyAny>, pts: Vec<M>, ups: Option<Vec<M>>, name: String) -> PyResult<Py<Track>> {
        if pts.len() < 2 {
            return Err(PyValueError::new_err("線路には 2 点以上が要ります"));
        }
        let u: Vec<M> = match ups {
            Some(v) => v.iter().map(unit).collect(),
            None => pts.iter().map(unit).collect(),
        };
        let mut s = vec![0.0f64; pts.len()];
        for i in 1..pts.len() {
            s[i] = s[i - 1] + nrm(&sub(&pts[i], &pts[i - 1]));
        }
        let length = s[s.len() - 1];
        let t: Vec<M> = pts.windows(2).map(|w| unit(&sub(&w[1], &w[0]))).collect();
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for q in &pts {
            for j in 0..3 {
                lo[j] = lo[j].min(q[j]);
                hi[j] = hi[j].max(q[j]);
            }
        }
        Py::new(py, Track { key, name, planet: planet.clone().unbind(), p: pts, u, t, s, bb: (lo, hi), length })
    }

    /// 長さ s の所：(区間番号, 区間内の割合)
    fn seg(&self, s: f64) -> (usize, f64) {
        let s = clp(s, 0.0, self.length);
        let mut i = self.s.partition_point(|&x| x <= s).saturating_sub(1);
        i = clp(i as f64, 0.0, (self.p.len() - 2) as f64) as usize;
        let l = (self.s[i + 1] - self.s[i]).max(1e-9);
        (i, (s - self.s[i]) / l)
    }

    /// 惑星中心（duck）
    pub(crate) fn center(&self, py: Python<'_>) -> PyResult<M> {
        Ok(v3(&self.planet.bind_borrowed(py).getattr("center")?)?)
    }

    /// 両端（世界）
    pub(crate) fn ends_v(&self, py: Python<'_>) -> PyResult<(M, M)> {
        let c = self.center(py)?;
        Ok((add(&c, &self.p[0]), add(&c, &self.p[self.p.len() - 1])))
    }

    /// 区間番号 i を base に 3 本（右・上・前）から見た車軸まわりの補間なし at
    pub(crate) fn at_local(&self, s: f64) -> (M, M, M) {
        let (i, f) = self.seg(s);
        let p = add(&scl(&self.p[i], 1.0 - f), &scl(&self.p[i + 1], f));
        let mut u = add(&scl(&self.u[i], 1.0 - f), &scl(&self.u[i + 1], f));
        let mut t = self.t[i];
        // 向き：区間のつなぎ目の近く（前後 3 m）はなめらかに
        let l = self.s[i + 1] - self.s[i];
        let (d0, d1) = (f * l, (1.0 - f) * l);
        if d0 < 3.0 && i > 0 {
            let k = 0.5 + 0.5 * d0 / 3.0;
            t = unit(&add(&scl(&self.t[i - 1], 1.0 - k), &scl(&t, k)));
        } else if d1 < 3.0 && i < self.t.len() - 1 {
            let k = 0.5 + 0.5 * d1 / 3.0;
            t = unit(&add(&scl(&self.t[i + 1], 1.0 - k), &scl(&t, k)));
        }
        u = unit(&sub(&u, &scl(&t, dot(u, t))));
        (p, t, u)
    }

    /// 世界の点 q にいちばん近い所：(長さ s, 上へのずれ, 最接近点からのずれ（惑星ローカル）, 前, 上)
    pub(crate) fn nearest_local(&self, py: Python<'_>, q: M) -> PyResult<(f64, f64, M, M, M)> {
        let ql = sub(&q, &self.center(py)?);
        let mut best = (0usize, 0.0f64, f64::INFINITY); // (区間, 割合, 距離²)
        for i in 0..self.p.len() - 1 {
            let a = self.p[i];
            let ab = sub(&self.p[i + 1], &a);
            let l2 = dot(ab, ab).max(1e-12);
            let t = clp(dot(sub(&ql, &a), ab) / l2, 0.0, 1.0);
            let c = add(&a, &scl(&ab, t));
            let e = sub(&ql, &c);
            let d2 = dot(e, e);
            if d2 < best.2 {
                best = (i, t, d2);
            }
        }
        let (i, t, _) = best;
        let c = add(&self.p[i], &scl(&sub(&self.p[i + 1], &self.p[i]), t));
        let s = self.s[i] + t * (self.s[i + 1] - self.s[i]);
        let (_p, tt, u) = self.at_local(s);
        let off = sub(&ql, &c);
        let up = dot(off, u);
        Ok((s, up, off, tt, u))
    }
}

#[pymethods]
impl Track {
    /// key, planet, pts（惑星ローカル (n,3)）, ups（上向き (n,3) か None）, name
    #[new]
    #[pyo3(signature = (key, planet, pts, ups = None, name = ""))]
    fn new_py(py: Python<'_>, key: String, planet: &Bound<'_, PyAny>, pts: &Bound<'_, PyAny>, ups: Option<&Bound<'_, PyAny>>, name: &str) -> PyResult<Py<Track>> {
        Self::build(py, key, planet, v3s(pts)?, ups.map(|u| v3s(u)).transpose()?, name.to_string())
    }

    /// 長さ s の所の (点, 向き, 上向き)（惑星ローカル）
    fn at<'py>(&self, py: Python<'py>, s: f64) -> Bound<'py, PyList> {
        let (p, t, u) = self.at_local(s);
        let out = PyList::empty_bound(py);
        for v in [p, t, u] {
            out.append(arr(py, vec![v[0], v[1], v[2]], &[3]).expect("numpy")).expect("list");
        }
        out
    }

    /// 長さ s の所の (向き R（列が 右・上・前）, 点（世界）, 向き t（世界）)
    fn frame<'py>(&self, py: Python<'py>, s: f64) -> PyResult<Bound<'py, PyList>> {
        let (p, t, u) = self.at_local(s);
        let r = unit(&cross(u, t));
        let c = self.center(py)?;
        let out = PyList::empty_bound(py);
        out.append(arr(py, vec![r[0], u[0], t[0], r[1], u[1], t[1], r[2], u[2], t[2]], &[3, 3])?)?;
        out.append(arr(py, vec![c[0] + p[0], c[1] + p[1], c[2] + p[2]], &[3])?)?;
        out.append(arr(py, vec![t[0], t[1], t[2]], &[3])?)?;
        Ok(out)
    }

    /// 世界の点 q にいちばん近い所の (s, 上へのずれ, 横のずれ)
    fn nearest<'py>(&self, py: Python<'py>, q: &Bound<'py, PyAny>) -> PyResult<(f64, f64, f64)> {
        let (s, up, off, tt, u) = self.nearest_local(py, v3(q)?)?;
        let lat = sub(&sub(&off, &scl(&u, up)), &scl(&tt, dot(off, tt)));
        Ok((s, up, nrm(&lat)))
    }

    /// 両端（世界）
    fn ends<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let (a, b) = self.ends_v(py)?;
        let out = PyList::empty_bound(py);
        for p in [a, b] {
            out.append(arr(py, vec![p[0], p[1], p[2]], &[3])?)?;
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- 線路のブロック → 線路

/// 構築物 c のレールのブロック（番号 rail_ids）→ 線路の点の並び（世界）のリスト。
///
/// 隣り合うレール（26 近傍）は、どちらかのレールの向きの軸に沿ってずれていればつながる（曲がり角・段もつながる）。
/// 枝分かれ（3 本以上）の所で切る。
pub(crate) fn tracks_from_voxels(c: &Bound<'_, Construct>, planet: &Bound<'_, PyAny>, rail_ids: &[usize]) -> PyResult<Vec<Vec<M>>> {
    if rail_ids.is_empty() {
        return Ok(Vec::new());
    }
    let all_cells = Construct::cells_v(c)?; // 全ボクセルのセル
    let cells: Vec<[i64; 3]> = rail_ids.iter().map(|&i| all_cells[i]).collect();
    let pos = Construct::pos_v(c)?; // 生 (8n,3) → 平均がボクセル中心（世界）
    let cen_all: Vec<M> = pos.chunks_exact(8).map(crate::game::construct::mean8).collect();
    let cen: Vec<M> = rail_ids.iter().map(|&i| cen_all[i]).collect();
    let fr = Construct::voxel_frames(c)?.extract::<numpy::PyReadonlyArray3<f64>>()?;
    let fr = fr.as_array();
    let s: f64 = Construct::g_size(c)?.extract()?;
    let devs = Construct::g_devs(c)?;
    let axis: Vec<usize> = rail_ids
        .iter()
        .map(|&i| -> PyResult<usize> { Ok(devs.get_item(i)?.dget2("dir", 0i64)?.extract::<i64>()? as usize / 2) })
        .collect::<PyResult<Vec<_>>>()?;
    let mut at: HashMap<(i64, i64, i64), usize> = HashMap::new();
    for (k, cell) in cells.iter().enumerate() {
        at.insert((cell[0], cell[1], cell[2]), k);
    }
    let mut nb = vec![Vec::new(); cells.len()];
    for k in 0..cells.len() {
        let cell = cells[k];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let j = match at.get(&(cell[0] + dx, cell[1] + dy, cell[2] + dz)) {
                        Some(&j) if j > k => j,
                        _ => continue,
                    };
                    let dd = [dx, dy, dz];
                    if dd[axis[k]] != 0 || dd[axis[j]] != 0 {
                        // 同じ軸の真横に並んだ 2 本（複線）はつながない
                        if dd[0].abs() + dd[1].abs() + dd[2].abs() > 1 && dd[axis[k]] == 0 && dd[axis[j]] == 0 {
                            continue;
                        }
                        nb[k].push(j);
                        nb[j].push(k);
                    }
                }
            }
        }
    }
    let pc = v3(&planet.getattr("center")?)?;
    let top = |k: usize| -> M { add(&cen[k], &scl(&unit(&sub(&cen[k], &pc)), s / 2.0)) };

    let mut seen_e: HashSet<(usize, usize)> = HashSet::new();
    let mut out: Vec<Vec<M>> = Vec::new();
    let mut starts: Vec<usize> = (0..cells.len()).filter(|&k| nb[k].len() != 2).chain(0..cells.len()).collect();
    starts.dedup();
    for ai in 0..starts.len() {
        let a = starts[ai];
        let bs = nb[a].clone();
        for b in bs {
            if seen_e.contains(&(a.min(b), a.max(b))) {
                continue;
            }
            // 枝分かれまで歩く
            let mut path = vec![a, b];
            seen_e.insert((a.min(b), a.max(b)));
            while nb[*path.last().unwrap()].len() == 2 {
                let last = path[path.len() - 1];
                let prev = path[path.len() - 2];
                let nxt = nb[last].iter().copied().find(|&x| x != prev).unwrap();
                let e = (last.min(nxt), last.max(nxt));
                if seen_e.contains(&e) {
                    break;
                }
                seen_e.insert(e);
                path.push(nxt);
            }
            let mut pts: Vec<M> = path.iter().map(|&k| top(k)).collect();
            // 端のブロックの外側の面まで延ばす
            let d0 = unit(&sub(&pts[0], &pts[1]));
            let d1 = unit(&sub(&pts[pts.len() - 1], &pts[pts.len() - 2]));
            let last = *pts.last().unwrap();
            let first = pts[0];
            pts.push(add(&last, &scl(&d1, s / 2.0)));
            pts.insert(0, add(&first, &scl(&d0, s / 2.0)));
            out.push(pts);
        }
    }
    for k in 0..cells.len() {
        if nb[k].is_empty() {
            let a = [fr[(k, axis[k], 0)], fr[(k, axis[k], 1)], fr[(k, axis[k], 2)]];
            let p = top(k);
            out.push(vec![sub(&p, &scl(&a, s / 2.0)), add(&p, &scl(&a, s / 2.0))]);
        }
    }
    Ok(out)
}

// --------------------------------------------------------------------------- RailAddon

/// 車輪 1 つの情報（_wheels の答え）
#[derive(Clone, Copy)]
struct Wheel {
    i: usize,             // ボクセルの番号
    wd: usize,            // 車軸の向き（devs[i].dir か、ローターにつくときはローターの軸）
    rot: Option<usize>,   // 駆動ローターの番号（無ければ None）
    rdir: Option<usize>,  // ローターの軸の向き
    drive: f64,           // モーターの力（N）
    vmax: f64,            // モーターの速さの上限（m/s）
    power: f64,           // モーターの出力の上限（W）
}

/// 車輪の物理（A-53）。毎ティック、車輪ごとに地面かレールとの当たりを調べ、支える力（ばね）・
/// 前後の力（駆動・ブレーキ・転がり）・横すべりを止める力を車輪のブロックにかける。
/// - ローターの出力面の先の車輪は駆動輪：ローターが回る速さで回り、地面（レール）との間のすべりで車を押す（トルクの上限まで）。
///   座って W/S を押すと駆動輪のローターを前（操縦席の向き）へ回す。離すとローターが止まり車輪も止まる（ブレーキ）。
/// - レールの上ではレールを優先：車輪をレールの真上に引き寄せ、車軸をレールと直角に保つ。車止めあり。
/// - 車輪を E で触ると、レールに乗らない／また乗る。
#[pyclass(module = "alpedia_core", extends = crate::game::hooks::Addon)]
pub struct RailAddon {
    ext: PyObject,                    // MOD が足した線路：key → Track
    vox: PyObject,                    // レールのブロックから作った線路：key → Track
    vox_ver: PyObject,                // 構築物 ID（文字列）→ 版（作り直すかどうか）
    riding: PyObject,                 // 乗っている構築物 ID → {"key","s","v"}（Python 側から読むので key は構築物の id その物）
    t: f64,                           // 次の走査までの時計
    scanned: bool,
    log: Option<PyObject>,            // log.get("rail")（遅く作る）
    epoch: u64,                       // 線路を作り直すたびに増やす（覚え直しの目印）
    wheel_cache: HashMap<String, (i64, Vec<Wheel>)>, // 構築物 ID → (版, 車輪の情報)
    prev: HashMap<(String, usize), f64>, // (構築物 ID, ローター番号) → 前のティックの角度（度）
    driving: HashSet<(String, usize)>,   // W/S で回している駆動輪のローター
    cruise: HashMap<String, (M, f64, f64)>, // 構築物 ID → (向き, 速さ, 時刻)：MOD が決める走り方（電車。A-55）
    links: HashMap<String, bool>,     // "key:端:線路" → _next の答え（線路を作り直すまで）
    // 剛体の部分（_groups / _arrays）の覚え直し
    gcache: HashMap<String, (i64, Option<Vec<i64>>)>,
    vcache: HashMap<String, (i64, Vec<f64>, HashMap<usize, Vec<usize>>, String)>,
}

/// 線路を作り直した目印：リンク・配列の cache を捨てる
fn bump_epoch(this: &mut RailAddon) {
    this.epoch += 1;
    this.links.clear();
    if this.epoch > 64 {
        this.wheel_cache.clear();
        this.gcache.clear();
        this.vcache.clear();
        this.prev.clear();
    }
}

impl RailAddon {
    /// Rust 側（World::load）からの作り手。
    pub(crate) fn fresh(py: Python<'_>) -> PyResult<Self> {
        Ok(RailAddon {
            ext: PyDict::new_bound(py).into_any().unbind(),
            vox: PyDict::new_bound(py).into_any().unbind(),
            vox_ver: PyDict::new_bound(py).into_any().unbind(),
            riding: PyDict::new_bound(py).into_any().unbind(),
            t: 0.0,
            scanned: false,
            log: None,
            epoch: 0,
            wheel_cache: HashMap::new(),
            prev: HashMap::new(),
            driving: HashSet::new(),
            cruise: HashMap::new(),
            links: HashMap::new(),
            gcache: HashMap::new(),
            vcache: HashMap::new(),
        })
    }

    /// 警告（log.get("rail") を作って使い回す。失敗しても黙る）
    fn warn(&mut self, py: Python<'_>, msg: &str) {
        let l = match &self.log {
            Some(l) => l.clone_ref(py),
            None => {
                let m = crate::game::imp(py, "main.log").and_then(|m| m.call_method1("get", ("rail",)));
                match m {
                    Ok(m) => {
                        self.log = Some(m.clone().unbind());
                        m.unbind()
                    }
                    Err(_) => return,
                }
            }
        };
        let _ = l.bind_borrowed(py).call_method1("warning", (msg,));
        let _ = l;
    }
}

#[pymethods]
impl RailAddon {
    #[classattr]
    fn name() -> &'static str {
        "rail"
    }

    #[new]
    fn new_py(py: Python<'_>) -> PyResult<PyClassInitializer<Self>> {
        Ok(PyClassInitializer::from(crate::game::hooks::Addon {}).add_subclass(Self::fresh(py)?))
    }

    #[getter]
    fn ext(&self, py: Python<'_>) -> PyObject {
        self.ext.clone_ref(py)
    }
    #[getter]
    fn vox(&self, py: Python<'_>) -> PyObject {
        self.vox.clone_ref(py)
    }
    #[getter]
    fn riding(&self, py: Python<'_>) -> PyObject {
        self.riding.clone_ref(py)
    }

    // ------------------------------------------------------------------ 線路

    /// 線路を足す（pts は惑星ローカル）。同じ key は置き換える
    #[pyo3(signature = (key, planet, pts, ups = None, name = ""))]
    fn add_track<'py>(&mut self, py: Python<'py>, key: String, planet: &Bound<'py, PyAny>, pts: &Bound<'py, PyAny>, ups: Option<&Bound<'py, PyAny>>, name: &str) -> PyResult<Py<Track>> {
        let tr = Track::build(py, key.clone(), planet, v3s(pts)?, ups.map(v3s).transpose()?, name.to_string())?;
        self.ext.bind_borrowed(py).set_item(key, tr.clone_ref(py))?;
        bump_epoch(self);
        Ok(tr)
    }

    fn remove_track(&mut self, py: Python<'_>, key: String) -> PyResult<()> {
        self.ext.bind_borrowed(py).del_item(key).ok();
        bump_epoch(self);
        Ok(())
    }

    /// すべての線路（MOD の + ブロックの）
    fn tracks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let out = PyList::empty_bound(py);
        for d in [self.ext.bind_borrowed(py), self.vox.bind_borrowed(py)] {
            for v in d.downcast::<PyDict>()?.values() {
                out.append(v)?;
            }
        }
        Ok(out)
    }

    /// key の線路（無ければ None）
    fn track<'py>(&self, py: Python<'py>, key: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
        for d in [self.ext.bind_borrowed(py), self.vox.bind_borrowed(py)] {
            if let Some(v) = d.downcast::<PyDict>()?.get_item(key)? {
                if !v.is_none() {
                    return Ok(Some(v));
                }
            }
        }
        Ok(None)
    }

    fn on_load(&mut self, _world: PyObject) {}

    // ------------------------------------------------------------------ 毎ティック

    fn before_physics<'py>(&mut self, py: Python<'py>, world: &Bound<'py, World>, dt: f64) -> PyResult<Bound<'py, PySet>> {
        self.t += dt;
        if self.t >= SCAN || !self.scanned {
            self.t = 0.0;
            self.scanned = true;
            self.scan_rails(py, world)?;
        }
        let riding = PyDict::new_bound(py);
        for c in World::g_constructs(world)?.downcast::<PyDict>()?.values() {
            let Ok(cd) = con(&c) else { continue };
            if Construct::anchored_b(cd)? {
                continue;
            }
            let info = self.wheels_of(py, cd)?;
            if info.is_empty() {
                continue;
            }
            if let Err(e) = self.step(py, world, cd, &info, dt, &riding) {
                let nm = c.getattr("name").and_then(|n| Ok(n.str()?.to_string())).unwrap_or_default();
                self.warn(py, &format!("車輪の計算に失敗しました（{nm}）: {e}"));
            }
        }
        self.riding = riding.into_any().unbind();
        PySet::empty_bound(py)
    }

    /// 車輪の情報 [(番号, 向き, ローター番号, ローターの軸, drive, max_speed, power)]（形が変わったときだけ作り直す）
    fn _wheels<'py>(&mut self, py: Python<'py>, c: &Bound<'py, Construct>) -> PyResult<Bound<'py, PyList>> {
        let ws = self.wheels_of(py, c)?;
        let out = PyList::empty_bound(py);
        for w in ws {
            out.append((w.i, w.wd, w.rot, w.rdir, w.drive, w.vmax, w.power))?;
        }
        Ok(out)
    }
}

// --- Rust 側から使う内部の姿 ---------------------------------------------------

impl RailAddon {
    /// 車輪の情報（構築物 ID ごとの版で覚えて、形が変わったときだけ作り直す）
    fn wheels_of(&mut self, py: Python<'_>, cd: &Bound<'_, Construct>) -> PyResult<Vec<Wheel>> {
        let cid = Construct::g_id(cd)?.str()?.to_string();
        let ver = Construct::ver(cd);
        if let Some((v, ws)) = self.wheel_cache.get(&cid) {
            if *v == ver {
                return Ok(ws.clone());
            }
        }
        let ids: Vec<usize> = match Construct::dev_ids(cd, Some(PyString::new_bound(py, "wheel").as_any())) {
            Ok(v) => v.extract()?,
            Err(_) => Vec::new(),
        };
        // ローターの出力面の先の車輪：{ボクセル番号 → (ローター番号, 軸の向き)}
        let mut by_b: HashMap<usize, (usize, usize)> = HashMap::new();
        if let Ok(rs) = Construct::g_rotors(cd) {
            if let Ok(rs) = rs.downcast::<PyList>() {
                for r in rs.iter() {
                    let ok = (|| -> PyResult<()> {
                        let b: usize = r.get_item("b")?.extract()?;
                        let a: usize = r.get_item("a")?.extract()?;
                        let d: usize = r.get_item("d")?.extract()?;
                        by_b.insert(b, (a, d));
                        Ok(())
                    })();
                    let _ = ok;
                }
            }
        }
        let reg = cd.getattr("reg")?;
        let devs = Construct::g_devs(cd)?;
        let mut out = Vec::new();
        for i in ids {
            let dev = devs.get_item(i)?;
            let dd = crate::game::registry::dev_dict(&reg, &dev.get_item("def")?)?;
            let params = dd.dget2("params", py.None())?;
            let ra = by_b.get(&i).copied();
            // ローターの先の車輪の軸はローターの軸（見た目の円盤も同じ）
            let wd = match ra {
                Some((_, d)) => d,
                None => dev.dget2("dir", 4i64).and_then(|v| v.extract::<i64>()).unwrap_or(4) as usize,
            };
            out.push(Wheel {
                i,
                wd,
                drive: fget2(&params, "drive", 30000.0),
                vmax: fget2(&params, "max_speed", 30.0),
                power: fget2(&params, "power", 120000.0),
                rot: ra.map(|r| r.0),
                rdir: ra.map(|r| r.1),
            });
        }
        self.wheel_cache.insert(cid, (ver, out.clone()));
        Ok(out)
    }
}
// --------------------------------------------------------------------------- 車輪 1 つのレール当たり

/// 当てはまる線分のうち、レールの上でいちばん近い物
#[derive(Clone, Copy)]
pub(crate) struct Hit {
    d2: f64,   // 線分からの距離²（ワールド）
    s: f64,    // 線路上の長さ
    h: f64,    // レールの上面から車輪の真ん中までの高さ
    side: f64, // 横のずれ（符号つき。右が +）
    tt: M,     // 前（惑星ローカル）
    u: M,      // 上（惑星ローカル）
    rr: M,     // 右（u×t。惑星ローカル）
}

impl Track {
    /// 車輪の真ん中 q（世界）の下にあるレール：半径 r で当てはまる線分（いちばん近い物）か None
    pub(crate) fn hit(&self, py: Python<'_>, q: M, r: f64) -> R<Option<Hit>> {
        let ql = sub(&q, &self.center(py)?);
        let mut best: Option<Hit> = None;
        for i in 0..self.p.len() - 1 {
            let ab = sub(&self.p[i + 1], &self.p[i]);
            let l2 = dot(ab, ab).max(1e-12);
            let f = clp(dot(sub(&ql, &self.p[i]), ab) / l2, 0.0, 1.0);
            let off = sub(&sub(&ql, &self.p[i]), &scl(&ab, f));
            let d2 = dot(off, off);
            if best.as_ref().is_some_and(|b| d2 >= b.d2) {
                continue;
            }
            let s = self.s[i] + f * (self.s[i + 1] - self.s[i]);
            let tt = self.t[i];
            let uu = add(&scl(&self.u[i], 1.0 - f), &scl(&self.u[i + 1], f));
            let uu = unit(&sub(&uu, &scl(&tt, dot(uu, tt))));
            let h = dot(off, uu);
            let lat = sub(&sub(&off, &scl(&uu, h)), &scl(&tt, dot(off, tt)));
            let side = nrm(&lat);
            if !(s >= -0.2
                && s <= self.length + 0.2
                && -0.3 * r < h
                && h < r + RAIL_CATCH_UP
                && side <= RAIL_CATCH_SIDE)
            {
                continue;
            }
            let rr = unit(&cross(uu, tt));
            best = Some(Hit { d2, s, h, side: dot(off, rr), tt, u: uu, rr });
        }
        Ok(best)
    }
}

// --------------------------------------------------------------------------- 剛体へ配る力

/// 剛体の部分 1 つに配る力：点にかかる力（点, 力）と回す力
struct Load {
    part: usize,
    pts: Vec<(M, M)>,
    tau: M,
    axle: Option<M>,
}

fn load_ix(loads: &mut Vec<Load>, part: usize) -> usize {
    if let Some(p) = loads.iter().position(|l| l.part == part) {
        return p;
    }
    loads.push(Load { part, pts: Vec::new(), tau: [0.0, 0.0, 0.0], axle: None });
    loads.len() - 1
}

// --------------------------------------------------------------------------- 機器の状態（辞書）

/// 機器 j の state 辞書（無ければ空の辞書。計画読むだけ）
fn state_of<'py>(py: Python<'py>, cd: &Bound<'py, Construct>, j: usize) -> R<Bound<'py, PyAny>> {
    let dev = Construct::g_devs(cd)?.get_item(j)?;
    let s = dev.dget2("state", py.None())?;
    if s.is_none() {
        return Ok(PyDict::new_bound(py).into_any());
    }
    Ok(s)
}

/// 機器 j の state 辞書（無ければ作って入れる。Python の setdefault と同じ）
fn state_mut<'py>(py: Python<'py>, cd: &Bound<'py, Construct>, j: usize) -> R<Bound<'py, PyAny>> {
    Construct::g_devs(cd)?.get_item(j)?.dsetdefault("state", PyDict::new_bound(py))
}

/// 車輪が「レールに乗らない」（E で切った）か
fn dev_off<'py>(py: Python<'py>, cd: &Bound<'py, Construct>, j: usize) -> bool {
    state_of(py, cd, j).and_then(|s| s.dget2("off", py.None())?.is_truthy()).unwrap_or(false)
}

/// ローターのトルクの上限（N·m。上限なしは inf。A-52）
fn torque_of(rs: &Bound<'_, PyAny>) -> f64 {
    let t = fget2(rs, "torque", -1.0);
    if t < 0.0 {
        f64::INFINITY
    } else {
        t
    }
}

/// ローターが今、回ろうとしている最中か（狙いの角度と今の角度がちがう）
fn act_busy(py: Python<'_>, cd: &Bound<'_, Construct>, rot: usize) -> bool {
    match state_of(py, cd, rot) {
        Ok(st) => (fget2(&st, "angle_target", 0.0) - fget2(&st, "angle", 0.0)).abs() > 1e-6,
        Err(_) => false,
    }
}

// --------------------------------------------------------------------------- 走査・座席・部分

impl RailAddon {
    /// レールのブロックのある構築物から線路を作り直す（形が変わった物だけ）
    fn scan_rails(&mut self, py: Python<'_>, world: &Bound<'_, World>) -> R<()> {
        let mut seen: HashSet<String> = HashSet::new();
        let items = World::g_constructs(world)?.downcast::<PyDict>()?.items();
        for it in items.iter() {
            let (cid, cv): (String, Bound<PyAny>) = it.extract()?;
            let Ok(cd) = con(&cv) else { continue };
            let ids: Vec<usize> = Construct::dev_ids(cd, Some(PyString::new_bound(py, "rail").as_any()))
                .and_then(|t| t.extract())
                .unwrap_or_default();
            if ids.is_empty() {
                continue;
            }
            seen.insert(cid.clone());
            let ver = Construct::ver(cd);
            {
                let d = self.vox_ver.bind_borrowed(py);
                let d = d.downcast::<PyDict>()?;
                if let Some(e) = d.get_item(&cid)? {
                    if e.extract::<i64>().unwrap_or(i64::MIN) == ver {
                        continue;
                    }
                }
                d.set_item(&cid, ver)?;
            }
            bump_epoch(self);
            let prefix = format!("v:{cid}:");
            {
                let vd = self.vox.bind_borrowed(py);
                let vd = vd.downcast::<PyDict>()?;
                let stale: Vec<String> = vd
                    .keys()
                    .iter()
                    .filter_map(|k| k.extract::<String>().ok())
                    .filter(|k| k.starts_with(&prefix))
                    .collect();
                for k in stale {
                    vd.del_item(k).ok();
                }
            }
            let vc = fv(&cd.call_method0("voxel_centers")?)?;
            let q = [vc[3 * ids[0]], vc[3 * ids[0] + 1], vc[3 * ids[0] + 2]];
            let pl = World::nearest_planet(world, &a1(py, q))?;
            if pl.is_none() {
                continue;
            }
            let pc = v3(&pl.getattr("center")?)?;
            for (n, pts) in tracks_from_voxels(cd, &pl, &ids)?.into_iter().enumerate() {
                let local: Vec<M> = pts.iter().map(|p| sub(p, &pc)).collect();
                let key = format!("v:{cid}:{n}");
                let tr = Track::build(py, key.clone(), &pl, local, None, String::new())?;
                self.vox.bind_borrowed(py).set_item(key, tr)?;
            }
        }
        // 無くなった構築物の線路を捨てる
        let stale: Vec<String> = {
            let d = self.vox_ver.bind_borrowed(py);
            d.downcast::<PyDict>()?
                .keys()
                .iter()
                .filter_map(|k| k.extract::<String>().ok())
                .filter(|k| !seen.contains(k))
                .collect()
        };
        if !stale.is_empty() {
            bump_epoch(self);
            let d = self.vox_ver.bind_borrowed(py);
            let vd = self.vox.bind_borrowed(py);
            for cid in stale {
                d.del_item(&cid).ok();
                let prefix = format!("v:{cid}:");
                let keys: Vec<String> = vd
                    .downcast::<PyDict>()?
                    .keys()
                    .iter()
                    .filter_map(|k| k.extract::<String>().ok())
                    .filter(|k| k.starts_with(&prefix))
                    .collect();
                for k in keys {
                    vd.del_item(k).ok();
                }
            }
        }
        Ok(())
    }

    /// (座っているか, 前後の入力 -1〜1, 操縦席の前の向き（世界）か None)
    fn seat_input(&self, py: Python<'_>, world: &Bound<'_, World>, cd: &Bound<'_, Construct>) -> R<(bool, f64, Option<M>)> {
        if !World::seated_in(world, cd.as_any())? {
            return Ok((false, 0.0, None));
        }
        let keys = World::keys_for(world, cd.as_any())?;
        let thr = (keys.contains("w")? as i64 - keys.contains("s")? as i64) as f64;
        let mut fwd = None;
        let seats: Vec<usize> = Construct::dev_ids(cd, Some(PyString::new_bound(py, "seat").as_any()))
            .and_then(|t| t.extract())
            .unwrap_or_default();
        if let Some(&i) = seats.first() {
            let d = Construct::g_devs(cd)?
                .get_item(i)?
                .dget2("dir", 4i64)
                .and_then(|v| v.extract::<i64>())
                .unwrap_or(4);
            let fr = Construct::voxel_frames(cd)?.extract::<numpy::PyReadonlyArray3<f64>>()?;
            let a = fr.as_array();
            let f = [a[(i, (d / 2) as usize, 0)], a[(i, (d / 2) as usize, 1)], a[(i, (d / 2) as usize, 2)]];
            fwd = Some(if d % 2 == 0 { f } else { neg(&f) });
        }
        Ok((true, thr, fwd))
    }

    /// ボクセルごとの部分の番号（アクチュエーターで分かれる）か None（1 つ）
    fn groups(&mut self, _py: Python<'_>, cd: &Bound<'_, Construct>) -> R<Option<Vec<i64>>> {
        let no_rotors = match Construct::g_rotors(cd) {
            Ok(r) => r.downcast::<PyList>().map(|l| l.is_empty()).unwrap_or(true),
            Err(_) => true,
        };
        if no_rotors {
            return Ok(None);
        }
        let cid = Construct::g_id(cd)?.str()?.to_string();
        let ver = Construct::ver(cd);
        if let Some((v, g)) = self.gcache.get(&cid) {
            if *v == ver {
                return Ok(g.clone());
            }
        }
        let g = Construct::_art_groups(cd).and_then(|a| iv(&a)).ok();
        self.gcache.insert(cid, (ver, g.clone()));
        Ok(g)
    }
}
// --------------------------------------------------------------------------- 近い線路・リンク・電気

/// 点の並びを囲む箱
fn extent(cs: &[M]) -> (M, M) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for c in cs {
        for j in 0..3 {
            lo[j] = lo[j].min(c[j]);
            hi[j] = hi[j].max(c[j]);
        }
    }
    (lo, hi)
}

/// 車輪の箱（±8 m）と線路の世界の箱がかさなるか
fn bbox_ok(lo: &M, hi: &M, b0: &M, b1: &M) -> bool {
    for j in 0..3 {
        if hi[j] + 8.0 < b0[j] || lo[j] - 8.0 > b1[j] {
            return false;
        }
    }
    true
}

/// 辞書から近い線路をかさえる（skip_prefix のつく key は除く）
fn push_near<'py>(py: Python<'py>, dict: &Bound<'py, PyAny>, skip_prefix: Option<&str>, lo: &M, hi: &M, out: &mut Vec<Bound<'py, Track>>) -> R<()> {
    for (k, v) in dict.downcast::<PyDict>()?.iter() {
        if let Some(p) = skip_prefix {
            if k.extract::<String>().map_or(false, |k| k.starts_with(p)) {
                continue;
            }
        }
        let Ok(tr) = v.downcast::<Track>() else { continue };
        let c = tr.borrow().center(py)?;
        let (b0, b1) = {
            let t = tr.borrow();
            (add(&c, &t.bb.0), add(&c, &t.bb.1))
        };
        if !bbox_ok(lo, hi, &b0, &b1) {
            continue;
        }
        out.push(tr.clone());
    }
    Ok(())
}

impl RailAddon {
    /// 車輪の近い所の線路（自分のレールのブロックから作った線路は除く）
    fn near_tracks<'py>(&self, py: Python<'py>, cd: &Bound<'_, Construct>, cen: &[M]) -> R<Vec<Bound<'py, Track>>> {
        let (lo, hi) = extent(cen);
        let cid = Construct::g_id(cd)?.str()?.to_string();
        let mine = format!("v:{cid}:");
        let ext = self.ext.bind_borrowed(py);
        let vox = self.vox.bind_borrowed(py);
        let mut out = Vec::new();
        push_near(py, &ext, None, &lo, &hi, &mut out)?;
        push_near(py, &vox, Some(&mine), &lo, &hi, &mut out)?;
        Ok(out)
    }

    /// 端 end（0 か 1）の先に続く線路が有るか（線路を作り直すまで憶えておく）
    fn next_link(&mut self, py: Python<'_>, tr: &Bound<'_, Track>, end: usize) -> R<bool> {
        let key = format!("{}:{}", tr.borrow().key, end);
        if let Some(&b) = self.links.get(&key) {
            return Ok(b);
        }
        let p = {
            let e = tr.borrow().ends_v(py)?;
            if end == 0 {
                e.0
            } else {
                e.1
            }
        };
        let mut found = false;
        for o in self.tracks(py)?.iter() {
            let Ok(o) = o.downcast::<Track>() else { continue };
            if o.as_ptr() == tr.as_ptr() {
                continue;
            }
            let (a, b) = o.borrow().ends_v(py)?;
            if nrm(&sub(&a, &p)) < LINK || nrm(&sub(&b, &p)) < LINK {
                found = true;
                break;
            }
        }
        self.links.insert(key, found);
        Ok(found)
    }

    /// 車止め：つながっていない端の近くで前に出す加速度
    fn buffer(&mut self, py: Python<'_>, tr: &Bound<'_, Track>, s: f64, v: f64) -> R<f64> {
        let len = tr.borrow().length;
        let mut a = 0.0;
        if s < BUF && !self.next_link(py, tr, 0)? {
            a += K_BUF * (BUF - s) - C_BUF * v;
        }
        if s > len - BUF && !self.next_link(py, tr, 1)? {
            a -= K_BUF * (s - (len - BUF)) + C_BUF * v;
        }
        Ok(a)
    }

    /// ローターが今 1 秒に回る量（rad/s。前のティックの角度との差）
    fn rotor_rate(&mut self, cid: &str, rot: usize, a: f64, dt: f64) -> f64 {
        let key = (cid.to_string(), rot);
        let a0 = self.prev.get(&key).copied().unwrap_or(a);
        self.prev.insert(key, a);
        (a - a0).to_radians() / dt.max(1e-6)
    }

    /// バッテリーの状態辞書（電気をためている物）
    fn batteries<'py>(py: Python<'py>, cd: &Bound<'py, Construct>) -> R<Vec<Bound<'py, PyAny>>> {
        let reg = cd.getattr("reg")?;
        let mut out = Vec::new();
        let devs = Construct::g_devs(cd)?;
        for dv in devs.downcast::<PyList>()?.iter() {
            if dev_type(&reg, &dv).ok().flatten().as_deref() == Some("battery") {
                if let Ok(st) = dv.dsetdefault("state", PyDict::new_bound(py)) {
                    out.push(st);
                }
            }
        }
        Ok(out)
    }

    /// 駆動に電気が有るか（バッテリーが無ければ構築物自身の電源）
    fn has_power<'py>(&self, py: Python<'py>, cd: &Bound<'py, Construct>) -> R<bool> {
        let bats = Self::batteries(py, cd)?;
        if !bats.is_empty() {
            return Ok(bats.iter().any(|b| fget2(b, "charge", 0.0) > 1.0));
        }
        Ok(Construct::g_powered(cd).and_then(|p| p.is_truthy()).unwrap_or(false))
    }

    /// 使った電気（J）をバッテリーから順に減らす
    fn use_power<'py>(&self, py: Python<'py>, cd: &Bound<'py, Construct>, joules: f64) -> R<()> {
        let mut left = joules;
        for b in Self::batteries(py, cd)? {
            if left <= 0.0 {
                break;
            }
            let c = fget2(&b, "charge", 0.0);
            let take = c.min(left);
            b.set_item("charge", c - take)?;
            left -= take;
        }
        Ok(())
    }
}
// --------------------------------------------------------------------------- 毎ティックの車輪の計算

impl RailAddon {
    /// 車輪ごとに、その下のレール（無ければ None）
    fn on_rails<'py>(&self, py: Python<'py>, tracks: &[Bound<'py, Track>], cen: &[M], r: f64) -> R<Vec<Option<(Bound<'py, Track>, Hit)>>> {
        let mut out = Vec::with_capacity(cen.len());
        for q in cen {
            let mut best: Option<(Bound<Track>, Hit)> = None;
            for tr in tracks {
                if let Some(h) = tr.borrow().hit(py, *q, r)? {
                    if best.as_ref().map_or(true, |b| h.d2 < b.1.d2) {
                        best = Some((tr.clone(), h));
                    }
                }
            }
            out.push(best);
        }
        Ok(out)
    }

    fn step(&mut self, py: Python<'_>, world: &Bound<'_, World>, cd: &Bound<'_, Construct>, info: &[Wheel], dt: f64, riding: &Bound<'_, PyDict>) -> R<()> {
        let cid = Construct::g_id(cd)?.str()?.to_string();
        let (seated, thr, sfwd) = self.seat_input(py, world, cd)?;
        // MOD が決める走り方（電車）。消えていれば捨てる
        let cr = match self.cruise.get(&cid) {
            Some((fwd, v, t)) => {
                let wt = World::g_time(world)?.extract::<f64>().unwrap_or(0.0);
                if (wt - t).abs() > 1.0 {
                    None
                } else {
                    Some((*fwd, *v))
                }
            }
            None => None,
        };
        if let Some((_, v)) = cr {
            if v.abs() > 0.05 {
                let _ = Construct::wake(cd, true);
            }
        }
        let busy = info.iter().any(|w| w.rot.is_some_and(|r| act_busy(py, cd, r)));
        if Construct::g_asleep(cd).and_then(|a| a.is_truthy()).unwrap_or(false) && thr == 0.0 && !busy {
            return Ok(());
        }
        let k = info.len();
        let pos_all: Vec<M> = fv(&Construct::g_pos(cd)?)?.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        let vel_all: Vec<M> = fv(&Construct::g_vel(cd)?)?.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        let cen: Vec<M> = info.iter().map(|w| mean8(&pos_all[8 * w.i..8 * w.i + 8])).collect();
        let vw: Vec<M> = info.iter().map(|w| mean8(&vel_all[8 * w.i..8 * w.i + 8])).collect();
        let pl = World::nearest_planet(world, &a1(py, cen[0]))?;
        if pl.is_none() {
            return Ok(());
        }
        let r0 = WHEEL_R * Construct::sz(cd);
        let m_w = Construct::total_mass(cd)?.max(1.0) / k as f64;
        let g: Vec<M> = fv(&World::gravity(world, &arr(py, cen.iter().flat_map(|x| x.iter().copied()).collect(), &[k, 3])?)?)?.chunks(3).map(|q| [q[0], q[1], q[2]]).collect();
        let up = neg(&unit(&g[0]));
        let rf: M = if up[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let t1 = unit(&cross(up, rf));
        let t2 = cross(up, t1);
        // 地面の高さ：車輪の中心と横 2 点（30 cm）の SDF
        let hh = 0.3;
        let mut pts: Vec<f64> = Vec::with_capacity(9 * k);
        for q in &cen {
            pts.extend_from_slice(q);
        }
        for q in &cen {
            pts.extend_from_slice(&add(q, &scl(&t1, hh)));
        }
        for q in &cen {
            pts.extend_from_slice(&add(q, &scl(&t2, hh)));
        }
        let sdfv: Vec<f64> = match pl.downcast::<Planet>() {
            Ok(pp) => Planet::sdf(pp, &arr(py, pts, &[3 * k, 3])?)
                .and_then(|v| v.extract::<numpy::PyReadonlyArray1<f64>>())
                .map(|a| a.as_array().to_vec())
                .unwrap_or_else(|_| vec![1e9; 3 * k]),
            Err(_) => vec![1e9; 3 * k],
        };
        let tracks = if info.iter().all(|w| dev_off(py, cd, w.i)) { Vec::new() } else { self.near_tracks(py, cd, &cen)? };
        let rails = self.on_rails(py, &tracks, &cen, r0)?;
        let groups = self.groups(py, cd)?;
        let frs = Construct::voxel_frames(cd)?.extract::<numpy::PyReadonlyArray3<f64>>()?;
        let fa = frs.as_array();
        let dirv = |vi: usize, d: usize| -> M { [fa[(vi, d / 2, 0)], fa[(vi, d / 2, 1)], fa[(vi, d / 2, 2)]] };
        let m_axis = |vi: usize, d: usize| -> M {
            let f = dirv(vi, d);
            if d % 2 == 0 { f } else { neg(&f) }
        };
        let mut loads: Vec<Load> = Vec::new();
        let mut used_j = 0.0;
        let mut hp: Option<bool> = None;
        for (kk, w) in info.iter().enumerate() {
            let i = w.i;
            let ax = m_axis(i, w.wd);
            let vwk = vw[kk];
            let rl = if dev_off(py, cd, i) { None } else { rails[kk].as_ref() };
            let (n, pen, mu) = if let Some((_, h)) = rl {
                (h.u, r0 - h.h, MU_RAIL)
            } else {
                let d0 = sdfv[kk];
                let d1 = sdfv[k + kk];
                let d2 = sdfv[2 * k + kk];
                let nn = sub(&sub(&up, &scl(&t1, (d1 - d0) / hh)), &scl(&t2, (d2 - d0) / hh));
                (unit(&nn), r0 - d0, MU_GROUND)
            };
            // 駆動輪：ローターを回す（入力が有るときは前へ、無いときは止める）
            if let (Some(rot), Some(rdir)) = (w.rot, w.rdir) {
                let m_ax = m_axis(rot, rdir);
                if let Some((fwd, v)) = cr {
                    self.cruise_rotor(py, cd, &cid, rot, ax, n, m_ax, fwd, v, r0)?;
                } else if seated {
                    if let Some(sf) = sfwd {
                        self.drive_rotor(py, cd, &cid, rot, ax, n, m_ax, sf, thr)?;
                    }
                }
            }
            if pen <= 0.0 || pen > 2.5 * r0 {
                continue;
            }
            let part: usize = match &groups {
                Some(g) => g.get(w.rot.unwrap_or(i)).copied().unwrap_or(0).max(0) as usize,
                None => 0,
            };
            let fn_ = (m_w * (K_N * pen - C_N * dot(vwk, n))).max(0.0);
            let fmax = mu * fn_;
            let mut f_long;
            let mut fw = cross(ax, n);
            if dot(fw, fw) < 1e-12 {
                // 車軸が地面の向きと同じ：転がらない。ただ押すだけ
                let li = load_ix(&mut loads, part);
                loads[li].pts.push((cen[kk], scl(&n, fn_)));
                continue;
            }
            fw = unit(&fw);
            let lat = unit(&sub(&ax, &scl(&n, dot(ax, n))));
            let v_f = dot(vwk, fw);
            let v_l = dot(vwk, lat);
            if let Some(rot) = w.rot {
                // 駆動輪：ローターの回る速さから。すべりを止める力（トルクの上限まで）
                let st_rotor = state_of(py, cd, rot)?;
                let tq = torque_of(&st_rotor);
                if tq == 0.0 {
                    f_long = -sgn(v_f) * ROLL * fn_; // トルク 0：自由に転がる
                } else {
                    let a = fget2(&st_rotor, "angle", 0.0);
                    let w_rot = self.rotor_rate(&cid, rot, a, dt);
                    let rdir = w.rdir.unwrap_or(4);
                    let m_ax = m_axis(rot, rdir);
                    let w_w = w_rot * if dot(m_ax, ax) >= 0.0 { 1.0 } else { -1.0 };
                    let slip = v_f - w_w * r0;
                    let lim = fmax.min(tq / r0);
                    f_long = clp(-slip * m_w / TAU, -lim, lim);
                }
            } else {
                f_long = -sgn(v_f) * ROLL * fn_;
                if thr != 0.0 && sfwd.is_some() {
                    let sf = sfwd.unwrap();
                    if hp.is_none() {
                        hp = Some(self.has_power(py, cd)?);
                    }
                    if hp == Some(true) {
                        let sg = if dot(fw, sf) >= 0.0 { 1.0 } else { -1.0 };
                        let mut f = thr * sg * w.drive;
                        if v_f.abs() > 0.5 && f * v_f > 0.0 {
                            f = f.signum() * f.abs().min(w.power / v_f.abs());
                        }
                        if v_f.abs() >= w.vmax && f * v_f > 0.0 {
                            f = 0.0;
                        }
                        f_long += clp(f, -fmax, fmax);
                        used_j += (f * v_f).abs() * dt + 50.0 * dt / k as f64;
                    }
                } else if thr == 0.0 && (!seated || v_f.abs() < HOLD_V) {
                    // ブレーキ＋坂で滑るのを止める
                    f_long = clp(-v_f * m_w / TAU - dot(g[kk], fw) * m_w, -fmax, fmax);
                } else {
                    let lim = fmax.min(BRAKE_A * m_w);
                    f_long = clp(-v_f * m_w / TAU, -lim, lim);
                }
            }
            let mut f_tot = add(&scl(&n, fn_), &scl(&fw, f_long));
            if let Some((rt, h)) = rl {
                // レールの上：横のずれを直し、車軸をレールと直角に、端では車止め
                let vt = dot(vwk, h.tt);
                let vr = dot(vwk, h.rr);
                f_tot = add(&f_tot, &scl(&h.rr, (-K_RAIL * h.side - C_RAIL * vr) * m_w));
                let tgt = scl(&h.rr, if dot(ax, h.rr) >= 0.0 { 1.0 } else { -1.0 });
                let li = load_ix(&mut loads, part);
                loads[li].tau = add(&loads[li].tau, &scl(&cross(ax, tgt), K_ALIGN * m_w * r0 * r0));
                loads[li].axle = Some(ax);
                let acc = self.buffer(py, rt, h.s, vt)?;
                f_tot = add(&f_tot, &scl(&h.tt, acc * m_w));
                if !riding.contains(&cid)? || kk == 0 {
                    let rd = PyDict::new_bound(py);
                    rd.set_item("key", rt.borrow().key.clone())?;
                    rd.set_item("s", h.s)?;
                    rd.set_item("v", vt)?;
                    riding.set_item(&cid, rd)?;
                }
            } else {
                f_tot = add(&f_tot, &scl(&lat, clp(-v_l * m_w / TAU, -fmax, fmax)));
            }
            let li = load_ix(&mut loads, part);
            loads[li].pts.push((cen[kk], f_tot));
        }
        if used_j > 0.0 {
            let _ = self.use_power(py, cd, used_j);
        }
        if !loads.is_empty() {
            self.apply(py, cd, &pos_all, &vel_all, &groups, &mut loads)?;
        }
        Ok(())
    }

    /// 自動走行（電車）：ローターを巡航の速さ・向きへ回す
    #[allow(clippy::too_many_arguments)]
    fn cruise_rotor(&mut self, py: Python<'_>, cd: &Bound<'_, Construct>, cid: &str, rot: usize, ax: M, n: M, m_ax: M, fwd: M, v: f64, r: f64) -> R<()> {
        let rs = state_mut(py, cd, rot)?;
        let key = (cid.to_string(), rot);
        if v.abs() < 0.05 {
            if self.driving.remove(&key) {
                rs.set_item("angle_target", fget2(&rs, "angle", 0.0))?;
            }
            return Ok(());
        }
        let fw = unit(&cross(ax, n));
        let sg = (if dot(fw, fwd) >= 0.0 { 1.0 } else { -1.0 }) * (if dot(m_ax, ax) >= 0.0 { 1.0 } else { -1.0 });
        let spd = (v.abs() / r.max(1e-6)).to_degrees();
        rs.set_item("rot_speed", spd)?;
        let a = fget2(&rs, "angle", 0.0);
        rs.set_item("angle_target", a + v.signum() * sg * (spd * 0.25).max(10.0))?;
        self.driving.insert(key);
        Ok(())
    }

    /// 座って W/S：駆動輪のローターを前（操縦席の向き）へ回す
    #[allow(clippy::too_many_arguments)]
    fn drive_rotor(&mut self, py: Python<'_>, cd: &Bound<'_, Construct>, cid: &str, rot: usize, ax: M, n: M, m_ax: M, sfwd: M, thr: f64) -> R<()> {
        let rs = state_mut(py, cd, rot)?;
        let key = (cid.to_string(), rot);
        if thr == 0.0 {
            if self.driving.remove(&key) {
                rs.set_item("angle_target", fget2(&rs, "angle", 0.0))?;
            }
            return Ok(());
        }
        let fw = unit(&cross(ax, n));
        let sg = (if dot(fw, sfwd) >= 0.0 { 1.0 } else { -1.0 }) * (if dot(m_ax, ax) >= 0.0 { 1.0 } else { -1.0 });
        let spd = fget2(&rs, "rot_speed", 90.0);
        let a = fget2(&rs, "angle", 0.0);
        rs.set_item("angle_target", a + thr * sg * (spd * 0.25).max(10.0))?;
        self.driving.insert(key);
        let _ = Construct::wake(cd, false);
        Ok(())
    }

    /// 車輪ごとの力と回す力を、剛体の部分の頂点へ配る（A-55）
    fn apply(&mut self, py: Python<'_>, cd: &Bound<'_, Construct>, pos: &[M], vel: &[M], groups: &Option<Vec<i64>>, loads: &mut [Load]) -> R<()> {
        let cid = Construct::g_id(cd)?.str()?.to_string();
        let ver = Construct::ver(cd);
        let mode = Construct::g_mode(cd)?.extract::<String>().unwrap_or_default();
        let stale = self.vcache.get(&cid).map_or(true, |(v, _, _, _)| *v != ver);
        if stale {
            let mass = Construct::mass_v(cd)?;
            self.vcache.insert(cid.clone(), (ver, mass, HashMap::new(), mode.clone()));
        }
        let nverts = pos.len();
        let mut deltas: Vec<f64> = vec![0.0; nverts * 3];
        let ent = self.vcache.get_mut(&cid).unwrap();
        ent.1.resize(nverts, 0.0);
        for l in loads.iter() {
            let part = l.part;
            if !ent.2.contains_key(&part) {
                let mut vs: Vec<usize> = match groups {
                    None => (0..nverts).collect(),
                    Some(g) => {
                        let mut v = Vec::new();
                        for (x, &gv) in g.iter().enumerate() {
                            if gv == part as i64 {
                                for q in 0..8 {
                                    v.push(x * 8 + q);
                                }
                            }
                        }
                        v
                    }
                };
                if Construct::mode_is(cd, &["art", "rigid"]) && vs.len() > SPREAD_MAX {
                    let n = vs.len();
                    vs = (0..SPREAD_MAX).map(|i| vs[i * (n - 1) / (SPREAD_MAX - 1)]).collect();
                }
                ent.2.insert(part, vs);
            }
            let vs = ent.2.get(&part).unwrap().clone();
            if vs.is_empty() {
                continue;
            }
            let ms: Vec<f64> = vs.iter().map(|&i| ent.1[i]).collect();
            let big = ms.iter().sum::<f64>().max(1e-9);
            let xs: Vec<M> = vs.iter().map(|&i| pos[i]).collect();
            let com = wmean(&xs, &ms);
            let rs: Vec<M> = xs.iter().map(|x| sub(x, &com)).collect();
            let sm = m3t_m(&rs, &ms);
            let tr_ = sm[0][0] + sm[1][1] + sm[2][2] + 1e-6;
            let mut iat = [[0.0f64; 3]; 3];
            for (i, row) in iat.iter_mut().enumerate() {
                for (j, e) in row.iter_mut().enumerate() {
                    *e = if i == j { tr_ - sm[i][j] } else { -sm[i][j] };
                }
            }
            let iinv = inv3(&iat);
            let mut tau = l.tau;
            if let Some(ax) = l.axle {
                // 車軸まわりの回転を取りのぞく（車輪は自由に転がる）
                let mut l_ = [0.0f64; 3];
                for ((&r_, &m_), &i) in rs.iter().zip(&ms).zip(&vs) {
                    l_ = add(&l_, &scl(&cross(r_, vel[i]), m_));
                }
                let mut w = mv(&iinv, l_);
                w = sub(&w, &scl(&ax, dot(w, ax)));
                tau = sub(&tau, &scl(&mv(&iat, w), C_ALIGN));
            }
            let mut fsum = [0.0f64; 3];
            for (p, f) in &l.pts {
                fsum = add(&fsum, f);
                tau = add(&tau, &cross(sub(p, &com), *f));
            }
            let alpha = mv(&iinv, tau);
            for ((&r_, &m_), &i) in rs.iter().zip(&ms).zip(&vs) {
                let ar = cross(alpha, r_);
                for j in 0..3 {
                    deltas[3 * i + j] += m_ * (fsum[j] / big + ar[j]);
                }
            }
        }
        let force = Construct::g_force(cd)?;
        let handled = with_rw(&force, |buf| {
            for (b, d) in buf.iter_mut().zip(deltas.iter()) {
                *b += *d;
            }
        })?;
        if !handled {
            let mut base = fv(&force)?;
            if base.len() == deltas.len() {
                for (b, d) in base.iter_mut().zip(deltas.iter()) {
                    *b += *d;
                }
            } else {
                base = deltas;
            }
            Construct::s_force(cd, arr(py, base, &[nverts, 3])?)?;
        }
        Ok(())
    }
}
// --------------------------------------------------------------------------- Python から呼ばれる所

#[pymethods]
impl RailAddon {
    /// x（世界）の周りに乗れるレールが有るか（MOD の案内用）
    #[pyo3(signature = (x, side = 1.0, up = 1.0))]
    fn rail_near(&self, py: Python<'_>, x: &Bound<'_, PyAny>, side: f64, up: f64) -> R<bool> {
        let q = v3(x)?;
        let vox = self.vox.bind_borrowed(py);
        for v in vox.downcast::<PyDict>()?.values() {
            let Ok(tr) = v.downcast::<Track>() else { continue };
            let c = tr.borrow().center(py)?;
            let (b0, b1) = {
                let t = tr.borrow();
                (add(&c, &t.bb.0), add(&c, &t.bb.1))
            };
            if (0..3).any(|j| q[j] < b0[j] - 2.0 || q[j] > b1[j] + 2.0) {
                continue;
            }
            let (s, h, off, _, _) = tr.borrow().nearest_local(py, q)?;
            if nrm(&off) < side && h.abs() < up && s >= -0.2 && s <= tr.borrow().length + 0.2 {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// MOD が走り方を決める（電車）：この向きにこの速さで走る（時刻 t に呼ばれないと消える）
    fn cruise(&mut self, py: Python<'_>, c: &Bound<'_, PyAny>, fwd: &Bound<'_, PyAny>, v: f64, t: f64) -> R<()> {
        let cid = c.getattr("id")?.str()?.to_string();
        self.cruise.insert(cid, (v3(fwd)?, v, t));
        let _ = py;
        Ok(())
    }

    /// E で触ったとき：レールの情報／車輪の「レールに乗らない」切り替え
    fn interact_device<'py>(slf: &Bound<'py, Self>, world: &Bound<'py, PyAny>, c: &Bound<'py, PyAny>, i: PyObject, d: &Bound<'py, PyAny>, dd: &Bound<'py, PyAny>) -> R<Option<String>> {
        if !dd.is_truthy()? {
            return Ok(None);
        }
        let ty = dd.get_item("type")?.extract::<String>().unwrap_or_default();
        let py = world.py();
        if ty == "rail" {
            let iv: usize = i.extract(py)?;
            let cd = con(c)?;
            let cid = c.getattr("id")?.str()?.to_string();
            let name = c.getattr("name").and_then(|n| Ok(n.str()?.to_string())).unwrap_or_default();
            let nm = if name.is_empty() { "レール".to_string() } else { name };
            let vcs = cd.call_method0("voxel_centers")?.extract::<numpy::PyReadonlyArray2<f64>>()?;
            let vox = slf.borrow().vox.clone_ref(py);
            let vox = vox.bind_borrowed(py);
            let prefix = format!("v:{cid}:");
            for (k, v) in vox.downcast::<PyDict>()?.iter() {
                if !k.extract::<String>().map_or(false, |k| k.starts_with(&prefix)) {
                    continue;
                }
                let Ok(tr) = v.downcast::<Track>() else { continue };
                let q = {
                    let a = vcs.as_array();
                    let rw = a.row(iv);
                    [rw[0], rw[1], rw[2]]
                };
                let (_, h, off, _, _) = tr.borrow().nearest_local(py, q)?;
                if nrm(&off) < 1.0 && h.abs() < 1.0 {
                    return Ok(Some(format!("{nm}: 線路 {:.0} m", tr.borrow().length)));
                }
            }
            return Ok(Some(format!("{nm}: つながっていません（向きの矢印の方へ並べてください）")));
        }
        if ty != "wheel" {
            return Ok(None);
        }
        // 今の「レールに乗らない」を裏返す
        let on = d.dget2("state", py.None())?.dget2("off", py.None())?.is_truthy().unwrap_or(false);
        let cd = con(c)?;
        let ids: Vec<usize> = Construct::dev_ids(&cd, Some(PyString::new_bound(py, "wheel").as_any())).and_then(|t| t.extract()).unwrap_or_default();
        for j in ids {
            let st = Construct::g_devs(&cd)?.get_item(j)?.dsetdefault("state", PyDict::new_bound(py))?;
            if on {
                st.del_item("off").ok();
            } else {
                st.set_item("off", true)?;
            }
        }
        let _ = Construct::wake(&cd, true);
        if on {
            Ok(Some("車輪: レールに乗ります（レールの上ではレールに沿って走る）".to_string()))
        } else {
            let cid = c.getattr("id")?.str()?.to_string();
            let riding = slf.borrow().riding.clone_ref(py);
            riding.bind_borrowed(py).del_item(&cid).ok();
            Ok(Some("車輪: レールに乗りません（E でまた乗る）".to_string()))
        }
    }
}
