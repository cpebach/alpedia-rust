"""チュートリアルの「無線とドローン」パート。

操縦台（操縦席・コンピューター・アンテナ）に座って押したキーを無線で送り、
ドローン（推進機4つとそのバルブ・燃料タンク・コンピューター・アンテナ）がそれを受け取って飛ぶ。
ストーリーのチュートリアル（mods/story）の観測基地で使う。

機体の形（ボクセル）は Rust（game/misc.rs）。コンピューターのプログラムは
mods/story/code/programs.py のブロックプログラム（drone・drone_remote）として
ワールドの scripts/ に配られるため、ここに置いてあった看板文と Python スクリプト
（CHANNEL・SIGNS・REMOTE_SCRIPT・DRONE_SCRIPT）は使われなくなったので削除した（P2-5）。
"""
from . import native

_C = native.require()
drone_voxels = _C.drone_voxels           # 3×3×3 のドローン
remote_voxels = _C.drone_remote_voxels   # 操縦台
