//! ベッドとエレベーターのブロック（A-31）。`main/bedlift.py` の移植（P2-4）。
//!
//! - ベッド（behavior "bed"）：E で休むと、そこがリスポーンする所になる（構築物の上ならどこでも）。ワールドを保存する。
//!   覚えるのは world.settings["beds"]（遊ぶ人の名前 → 構築物の ID とセル）。構築物が今そこに無いときは
//!   ほかの決め方（MOD の自宅・最初の出現地点）で戻る。ベッドが壊された・別のブロックになったら忘れる。
//! - エレベーター（behavior "elevator"）：P で名前を付け、同じ名前のエレベーターどうしを E で行き来する
//!   （RANGE m 以内。3 つ以上なら高さの順に次の物へ、いちばん上からはいちばん下へ）。出るのはブロックの向きの前の床の上。
//! どちらも MOD が先に断れる（interact_device → ここは World::interact で MOD のうしろから呼ばれる）。

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyTuple, PyString};

use crate::game::construct::{a1, con, v3, Construct, V3};
use crate::game::planet::{pla, Planet};
use crate::game::player::{ply, Player};
use crate::game::world::World;
use crate::game::PyDictOps;

const RANGE: f64 = 2000.0; // 同じ名前のエレベーターを探す範囲（m）
const FLOOR_DROP: f64 = 4.0; // 出る所の床を、エレベーターの真ん中から下へこれだけ探す（m）

// --- 小さなベクトル道具 -------------------------------------------------------

fn add(a: &V3, b: &V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: &V3, b: &V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: &V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: &V3, b: &V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: &V3) -> f64 {
    dot(a, a).sqrt()
}

// --- 機器 ---------------------------------------------------------------------

/// 機器 d の behavior（custom 以外は種類）
pub(crate) fn behavior(reg: &Bound<'_, PyAny>, d: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let dd = crate::game::registry::dev_dict(reg, &d.get_item("def")?)?;
    if !dd.is_truthy()? {
        return Ok(None);
    }
    let ty: Option<String> = dd.get_item("type")?.extract()?;
    Ok(match ty.as_deref() {
        Some("custom") => dd.get_item("behavior")?.extract()?,
        Some(t) => Some(t.to_string()),
        None => None,
    })
}

/// ブロック i の中心（ワールド）
fn center(c: &Bound<'_, Construct>, i: usize) -> PyResult<V3> {
    v3(&Construct::voxel_center(c, i)?)
}

/// 機器 d の向き d.dir（ワールド）
fn front(c: &Bound<'_, Construct>, i: usize, d: &Bound<'_, PyAny>) -> PyResult<V3> {
    let di: usize = d.dget2("dir", 2usize)?.extract::<Option<usize>>()?.unwrap_or(2);
    let fr = Construct::voxel_frames(c)?.extract::<numpy::PyReadonlyArray3<f64>>()?;
    let a = fr.as_array();
    let s = if di % 2 == 0 { 1.0 } else { -1.0 };
    Ok([
        a[(i, di / 2, 0)] * s,
        a[(i, di / 2, 1)] * s,
        a[(i, di / 2, 2)] * s,
    ])
}

/// 点 p の「上」（惑星が無ければプレイヤーの上）… 単位ベクトル
fn up_vec(slf: &Bound<'_, World>, p: V3, player: &Bound<'_, Player>) -> PyResult<V3> {
    let py = slf.py();
    let pl = World::nearest_planet(slf, &a1(py, p))?;
    if pl.is_truthy()? {
        let u = v3(&Planet::up(pla(&pl)?, &a1(py, p))?)?;
        let n = norm(&u);
        if n > 1e-9 {
            return Ok(scale(&u, 1.0 / n));
        }
    }
    let u = v3(&Player::g_up(player)?)?;
    Ok(scale(&u, 1.0 / norm(&u).max(1e-9)))
}

/// 名前（無ければ "player"）
fn key(player: &Bound<'_, Player>) -> PyResult<String> {
    let n = Player::g_name(player)?.str()?.to_string();
    Ok(if n.is_empty() { "player".to_string() } else { n })
}

// --------------------------------------------------------------------------- ベッド

/// E：休む → ここがリスポーンする所になる。保存できるなら保存する
pub(crate) fn use_bed(slf: &Bound<'_, World>, c: &Bound<'_, Construct>, i: usize, p: &Bound<'_, PyAny>) -> PyResult<String> {
    let py = slf.py();
    let p = ply(p)?;
    let beds = World::g_settings(slf)?.dsetdefault("beds", PyDict::new_bound(py))?;
    let ent = PyDict::new_bound(py);
    ent.set_item("c", Construct::g_id(c)?.str()?.to_string())?;
    let cell: Vec<i64> = Construct::g_cells(c)?.get_item(i)?.iter()?.map(|x| Ok::<_, PyErr>(x?.extract::<i64>()?)).collect::<PyResult<Vec<i64>>>()?;
    ent.set_item("cell", PyList::new_bound(py, cell))?;
    beds.set_item(key(p)?, ent)?;
    let dev = Construct::g_devs(c)?.get_item(i)?;
    let nm = dev.dget1("name")?;
    let name = if nm.is_truthy()? { nm.str()?.to_string() } else { "ベッド".to_string() };
    let net = World::g_net(slf)?;
    if net.is_none() || net.call_method0("can_save")?.is_truthy()? {
        World::save(slf)?;
        return Ok(format!("{name} で休みました（保存しました）。ここからリスポーンします"));
    }
    Ok(format!("{name} で休みました。ここからリスポーンします（保存はホストが行います）"))
}

/// 覚えたベッドの上（リスポーンする所）か None
pub(crate) fn bed_point<'py>(slf: &Bound<'py, World>, p: &Bound<'_, PyAny>) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py = slf.py();
    let p = ply(p)?;
    let beds = World::g_settings(slf)?.dget1("beds")?;
    if !beds.is_truthy()? {
        return Ok(None);
    }
    let b = beds.dget1(key(p)?)?;
    if !b.is_truthy()? {
        return Ok(None);
    }
    let c = World::g_constructs(slf)?.dget1(b.dget1("c")?.str()?.to_string())?;
    if !c.is_truthy()? {
        return Ok(None); // 今は無い（遠くの街など）。覚えたまま
    }
    let cd = con(&c)?;
    let cell: Vec<i64> = b.dget1("cell")?.iter()?.map(|x| Ok::<_, PyErr>(x?.extract::<i64>()?)).collect::<PyResult<Vec<i64>>>()?;
    let i = Construct::g_index(cd)?.dget1(PyTuple::new_bound(py, cell))?;
    if !i.is_truthy()? {
        return Ok(None);
    }
    let i: usize = i.extract()?;
    let reg = World::g_registry(slf)?;
    if behavior(&reg, &Construct::g_devs(cd)?.get_item(i)?)?.as_deref() != Some("bed") {
        beds.del_item(key(p)?)?; // 壊された・別のブロックになった
        return Ok(None);
    }
    let pt = center(cd, i)?;
    let u = up_vec(slf, pt, p)?;
    let half = Construct::g_size(cd)?.extract::<f64>()? / 2.0;
    let r: f64 = p.getattr("radius")?.extract()?;
    Ok(Some(a1(py, add(&pt, &scale(&u, half + r + 0.3)))))
}

// --------------------------------------------------------------------------- エレベーター

/// near から rng m 以内の、名前が name のエレベーター：[(構築物, 番号)]
fn elevators<'py>(slf: &Bound<'py, World>, name: &str, near: V3, rng: f64) -> PyResult<Vec<(Bound<'py, PyAny>, usize)>> {
    let py = slf.py();
    let reg = World::g_registry(slf)?;
    let mut out = Vec::new();
    for c in World::g_constructs(slf)?.downcast::<PyDict>()?.values() {
        let Ok(cd) = con(&c) else { continue };
        let ids: Vec<usize> = Construct::dev_ids(cd, Some(PyString::new_bound(py, "custom").as_any()))?.extract()?;
        if ids.is_empty() {
            continue;
        }
        let devs = Construct::g_devs(cd)?;
        for i in ids {
            let d = devs.get_item(i)?;
            if d.dget1("name")?.extract::<Option<String>>()?.as_deref() != Some(name) {
                continue;
            }
            if behavior(&reg, &d)?.as_deref() != Some("elevator") {
                continue;
            }
            if norm(&sub(&center(cd, i)?, &near)) <= rng {
                out.push((c.clone(), i));
            }
        }
    }
    Ok(out)
}

/// E：同じ名前の次のエレベーターへ（高さの順。いちばん上からはいちばん下へ）
pub(crate) fn use_elevator(slf: &Bound<'_, World>, c: &Bound<'_, Construct>, i: usize, p: &Bound<'_, PyAny>) -> PyResult<String> {
    let py = slf.py();
    let pl = ply(p)?;
    let nm = Construct::g_devs(c)?.get_item(i)?.dget1("name")?;
    let name = if nm.is_truthy()? { nm.str()?.to_string() } else { String::new() };
    let here = center(c, i)?;
    let up = up_vec(slf, here, pl)?;
    let all = elevators(slf, &name, here, RANGE)?;
    if all.len() < 2 {
        return Ok(format!("「{name}」と同じ名前のエレベーターがありません（P で名前を合わせると行き来できます）"));
    }
    // 高さの順（同じ高さなら近い順）に並べて、次の物へ
    let mut keyed: Vec<(f64, f64, usize)> = all
        .iter()
        .enumerate()
        .map(|(n, (cc, ii))| {
            let q = center(con(cc)?, *ii)?;
            Ok(((dot(&q, &up) * 100.0).round() / 100.0, norm(&sub(&q, &here)), n))
        })
        .collect::<PyResult<Vec<_>>>()?;
    keyed.sort_by(|a, b| {
        a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let sorted: Vec<(Bound<'_, PyAny>, usize)> = keyed.iter().map(|&(_, _, n)| all[n].clone()).collect();
    let k = sorted.iter().position(|(cc, ii)| cc.is(c) && *ii == i).unwrap_or(0);
    let (tc, ti) = sorted[(k + 1) % sorted.len()].clone();
    let tcd = con(&tc)?;
    let tp = center(tcd, ti)?;
    let tup = up_vec(slf, tp, pl)?;
    let mut f = front(tcd, ti, &Construct::g_devs(tcd)?.get_item(ti)?)?;
    f = sub(&f, &scale(&tup, dot(&f, &tup)));
    let fl = norm(&f);
    let half = Construct::g_size(tcd)?.extract::<f64>()? / 2.0;
    let out = if fl < 1e-6 {
        add(&tp, &scale(&tup, half + 0.1)) // 上下を向いている：真上に出る
    } else {
        add(&tp, &scale(&scale(&f, 1.0 / fl), half + 0.45))
    };
    // 床を探して、その上に立たせる（見つからなければその高さのまま）
    let hit = World::raycast(slf, &a1(py, add(&out, &scale(&tup, 0.4))), &a1(py, scale(&tup, -1.0)), FLOOR_DROP + 0.4)?;
    let foot = if hit.is_truthy()? { v3(&hit.get_item("point")?)? } else { sub(&out, &scale(&tup, half)) };
    let r: f64 = pl.getattr("radius")?.extract()?;
    Player::s_pos(pl, a1(py, add(&foot, &scale(&tup, r + 0.05))))?;
    Player::s_vel(pl, a1(py, [0.0; 3]))?;
    Player::s_up(pl, a1(py, tup))?;
    let (ht, hd) = (dot(&tp, &up), dot(&here, &up));
    let where_ = if ht > hd + 0.5 { "上" } else if ht < hd - 0.5 { "下" } else { "" };
    let wo = if where_.is_empty() { String::new() } else { format!("{where_}へ") };
    Ok(format!("エレベーター「{name}」で{wo}移動しました"))
}

/// E：ベッド・エレベーターなら使ってメッセージを返す。それ以外は None
pub(crate) fn interact(slf: &Bound<'_, World>, c: &Bound<'_, Construct>, i: usize, p: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    let reg = World::g_registry(slf)?;
    match behavior(&reg, &Construct::g_devs(c)?.get_item(i)?)?.as_deref() {
        Some("bed") => Ok(Some(use_bed(slf, c, i, p)?)),
        Some("elevator") => Ok(Some(use_elevator(slf, c, i, p)?)),
        _ => Ok(None),
    }
}
