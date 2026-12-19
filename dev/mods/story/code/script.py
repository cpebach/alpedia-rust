"""シナリオ「ストーリー vol.1」の台本：章・目標・セリフ・ムービー（Rust：alpedia_core の game/story.rs）。

脱出ポッドで惑星ガイアに落ちた少女（識別名「三号」）は、情報屋サクラに「トワ」と名付けられ、
無線の声ミカガに導かれて、古い観測基地 ALP-7 の設備を動かし、壊れたルミナス号を直して月の自由港ルナ・ポートへ向かう。
そこで記憶が戻る――自分は N 財団が帝国総統ネムリを消すために作った刺客だった。
艦隊戦、キンギとの一騎打ち、落ちていく軌道都市アマツでの対話を経て、トワは「誰も殺さない」「都市も落とさない」
三つ目の道を選ぶ。

章ごとに遊びは1つ（見回す・歩く → 壊す・掘る → 機器 → 決まった動き → 姿勢制御 → 遠隔操作 → 資源と工場 →
乗り物 → 修理 → 自動航行 → 迎撃のプログラム → ロボット → 総復習）。
目標の判定は addon.py の check_<目標の ID>、場所（目印）は addon.where(キー)。
章の始め・終わりのムービーは MOD の movies/ の mp4（ゲームの中で再生。Esc・クリックで飛ばせる）。
キャラクターの設定は docs/キャラクター・勢力設定 ブラッシュアップ版.pdf、台本の一覧は docs/ストーリー台本.md。

データ本体（台本）は Rust 側 story_script.json に移植した（alpedia-rust P3-1）。
このファイルは story_script_json() を呼んで dict・tuple に展開し、module 属性に入れるだけ。
"""
import json

from main import native

_RAW = json.loads(native.require().story_script_json())

_NAMES = _RAW["NAMES"]
MIKAGA = _NAMES["MIKAGA"]
SAKURA = _NAMES["SAKURA"]
TOWA = _NAMES["TOWA"]
KINGI = _NAMES["KINGI"]
KENSU = _NAMES["KENSU"]
SIROTSU = _NAMES["SIROTSU"]
RUTERO = _NAMES["RUTERO"]
NEKOSA = _NAMES["NEKOSA"]
DABAI = _NAMES["DABAI"]
DONACHI = _NAMES["DONACHI"]
SYS = _NAMES["SYS"]

RADIO = set(_RAW["RADIO"])      # 無線で話す人（画面の下に【無線】と出す）


def _lines(v):
    """JSON の list の並びを (話し手, 文) の tuple の列に直す。"""
    return [(who, text) for who, text in v]


# 章：id・title・place、intro（始めのセリフ）・goals [(ID, 表示, 目印のキー)]・hints・outro（終わりのセリフ）
#     movie_in（始めに流すムービー）・movie_out（終わりに流すムービー。複数なら順に）・events（一度だけのセリフ）
CHAPTERS = []
for c in _RAW["CHAPTERS"]:
    c = dict(c)
    for k in ("intro", "outro"):
        if k in c:
            c[k] = _lines(c[k])
    if "goals" in c:
        c["goals"] = [tuple(g) for g in c["goals"]]
    for k in ("hints", "events"):
        if k in c:
            c[k] = {key: tuple(v) for key, v in c[k].items()}
    CHAPTERS.append(c)

CHAPTER_IDS = [c["id"] for c in CHAPTERS]

# 第10章：ポッドの記録を見たとき（記憶が戻る）
RECORD_LINES = _lines(_RAW["RECORD_LINES"])

# 第12章のあと：ネムリの前で選ぶ（どちらを選んでも、トワは撃たない。選んだことが残る）
CHOICE = {
    "title": _RAW["CHOICE"]["title"],
    "options": [(key, label, _lines(lines)) for key, label, lines in _RAW["CHOICE"]["options"]],
}

# エピローグで、出発の前に話しかけたとき
DEPART_LINES = dict(_RAW["DEPART_LINES"])

# エンドロール（低い軌道に乗ったら流れる）。logo：mods/story/credits/<logo>.png があれば絵、無ければ名前を出す
CREDITS_AFTER = _lines(_RAW["CREDITS_AFTER"])
CREDITS_STAFF = [(role, name) for role, name in _RAW["CREDITS_STAFF"]]
# (logo の名前, 表示名, ひとこと)
CREDITS_THANKS = [(logo, name, note) for logo, name, note in _RAW["CREDITS_THANKS"]]

# 全部終わったあとの目標の欄
FREE_PLAY = list(_RAW["FREE_PLAY"])

# 章・エンドロール・ムービーの BGM（mods/bgm/bgm.json の曲の ID, 始める秒）
BGM = {
    "chapters": {k: (name, at) for k, (name, at) in _RAW["BGM"]["chapters"].items()},
    "credits": tuple(_RAW["BGM"]["credits"]),
    "movies": {k: (name, at) for k, (name, at) in _RAW["BGM"]["movies"].items()},
}

# ムービー（MOD の movies/ の mp4）
MOVIES = dict(_RAW["MOVIES"])


def chapter(i):
    return CHAPTERS[max(0, min(i, len(CHAPTERS) - 1))]
