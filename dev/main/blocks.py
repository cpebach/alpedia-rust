"""ブロック（ノード）プログラミング：データ構造・ブロック定義・Python コードへの変換。

ブロックの表（CATEGORIES・STATEMENTS・SENSORS など）は Rust にある（alpedia_core の game/blocks.rs、
alpedia-rust P1 で移植）。要約・ヒント・Python への変換などの計算も Rust。

MOD が足すブロック（blocks_register_ext）は、ここにある dict/list を Rust がその場で書き換える。
だから表は import 時に一度だけ Rust から受け取って module 属性として保持する（書き換えがそこに乗る）。

プログラムは JSON で保存する（scripts/<名前>.blocks.json）。保存時に同名の .py を生成し、
コンピューターはその .py を実行する（実行の仕組みは Python で書いたスクリプトと同じ）。

ノードの形:
  文 :  {"type": "if", "cond": 式, "body": [文...], "else": [文...]}
  式 :  {"type": "num", "v": 1.0} / {"type": "op", "op": "+", "a": 式, "b": 式} など
"""
from . import native

FORMAT = "alpedia-blocks"

_C = native.require()
_T = _C.blocks_tables()    # 表の本体（JSON）。MOD の追加はこのオブジェクトたちに入る

CATEGORIES = _T["CATEGORIES"]          # [(種類ID, 表示名, 色)]
CAT_COLOR = _T["CAT_COLOR"]            # 種類ID → 色
CAT_MERGE = _T["CAT_MERGE"]            # MOD の種類 → まとめた先（元の種類は "orig_cat" に残す）
KEYS = _T["KEYS"]
PRESET_VARS = _T["PRESET_VARS"]
STATEMENTS = _T["STATEMENTS"]          # 文（命令）ブロック: ID → {cat, label, slots, ...}
STMT_DEFAULTS = _T["STMT_DEFAULTS"]    # 文ブロックをパレットから置いた時の初期値
SENSORS = _T["SENSORS"]                # 式のセンサー: ID → (表示名, Python の式)
BOOL_SENSORS = _T["BOOL_SENSORS"]
OPS = _T["OPS"]
CMPS = _T["CMPS"]
FUNCS = _T["FUNCS"]
DEVPROPS = _T["DEVPROPS"]
DEVBOOLS = _T["DEVBOOLS"]
VSENSORS = _T["VSENSORS"]              # 矢印（ベクトル）のセンサー
VFRAMES = _T["VFRAMES"]
VOPS = _T["VOPS"]
VSCALES = _T["VSCALES"]
VCOMPS = _T["VCOMPS"]
ARROW_COLORS = _T["ARROW_COLORS"]
PRESET_VVARS = _T["PRESET_VVARS"]
EXPR_PALETTE = _T["EXPR_PALETTE"]      # パレットに並べる式ブロック [(種類, 表示名, ノード)]
NUM_TYPES = set(_T["NUM_TYPES"])       # 式の値の種類（入れられる入力欄）
BOOL_TYPES = set(_T["BOOL_TYPES"])
TEXT_TYPES = set(_T["TEXT_TYPES"])
VEC_TYPES = set(_T["VEC_TYPES"])

value_kind = _C.blocks_value_kind
fits = _C.blocks_fits                    # 式ブロック node を、種類 slot（num/bool/text/vec）の入力欄に入れられるか
new_stmt = _C.blocks_new_stmt
new_program = _C.blocks_new_program
load = _C.blocks_load
save = _C.blocks_save
slot_kind = _C.blocks_slot_kind
label_parts = _C.blocks_label_parts      # 'もし {cond} なら' → [('text','もし '), ('slot','cond'), ('text',' なら')]
_fmt_num = _C.blocks_fmt_num
summary = _C.blocks_summary              # 表示用の要約
expr_children = _C.blocks_expr_children  # 式ノードの中の入力欄: [(キー, 種類)]
_MENU_FIELDS = ("op", "fn", "frame", "axis", "prop")
find_hint = _C.blocks_find_hint          # 今のプログラムを見本と比べて、最初の違い（同じなら None）
hint_text = _C.blocks_hint_text          # ヒントの説明（画面の下に出す文）

# MOD が足すブロック（extensions.reset で元に戻す）
#   statements の "code"：Python の行のリスト。{入力欄の名前} にその欄の式が入る（機器は名前の文字列）
#   sensors / vsensors / bool_sensors：{ID: (表示名, Python の式)}　palette：[(カテゴリ, 表示名, ノード)]
reset_ext = _C.blocks_reset_ext
register_ext = _C.blocks_register_ext

# Python への変換（Rust）
HEADER = _C.BLOCKS_HEADER
gen_expr = _C.blocks_gen_expr
gen_stmt = _C.blocks_gen_stmt            # 文 → Python の行のリスト（インデントなし）
gen_body = _C.blocks_gen_body
has_wait = _C.blocks_has_wait
gen_sequence = _C.blocks_gen_sequence    # 順番に動かすプログラム（インデントなし）。restart：最後まで行ったら最初から
to_python = _C.blocks_to_python
