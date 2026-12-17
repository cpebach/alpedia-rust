"""構築物（プレイヤーの建築物・乗り物・デブリ）。本体は Rust（alpedia_core.Construct）。

各ボクセルは自分専用の8頂点を持つ「ポリゴンのボクセル」。
- ボクセル内部: 形状マッチングで元の形に戻ろうとする（素材の stiffness）
- 隣接ボクセル間: 同じ位置の頂点同士を結合（素材の joint_stiffness）。
  頂点間の距離が break_distance を超えると結合が離れ、構築物がちぎれる。
- 塑性: 変形が yield_strain を超えると plasticity に応じて元の形自体が変わる。
- 再結合: rebond な素材（液体・粘土）は近づいた頂点同士が新たに結合する。
ここは MOD・ほかのモジュールが読む定数と、Rust の入り口だけ。
"""
import numpy as np

from . import native

_c = native.require()
_T = _c.construct_tables()   # 頂点ビット・向き・面の四隅・結合ペア（Rust game::construct が単一の真実）

CORNER_BITS = np.array(_T["corner_bits"], dtype=np.float64)
REST_UNIT = np.array(_T["rest_unit"], dtype=np.float64)
DIRS = np.array(_T["dirs"], dtype=np.int64)
DIR_TUPLES = [tuple(int(x) for x in d) for d in _T["dirs"]]
DIR_NAMES = list(_T["dir_names"])
FACE_QUADS = np.array(_T["face_quads"], dtype=np.int64)
# リンク a→b（b = a + DIRS[d]）で結合する頂点ペア
JOINT_PAIRS = np.array(_T["joint_pairs"], dtype=np.int64)  # (6,4,2)
EDGE_PAIRS = np.array(_T["edge_pairs"], dtype=np.int64)
CONTACT_SOFT = _T["contact_soft"]

dir_index = _c.construct_dir_index
_clean_dev = _c.construct_clean_dev
link_key = _c.construct_link_key
_native_planets = _c.construct_native_planets
Construct = _c.Construct


def native_core():
    return native.core
