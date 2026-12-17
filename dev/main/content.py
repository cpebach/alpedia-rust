"""ゲーム同梱の文章（スクリプトの説明 README）。チュートリアルなどが使う。

文章の本体も計算も Rust（alpedia_core の game/misc.rs）。alpedia-rust P1 で SCRIPT_README を Rust へ移植した。
"""
from . import native

SCRIPT_README = native.require().content_readme()   # scripts/README.txt に入る説明文
rot_for = native.require().content_rot_for           # 上方向 up に立てた回転行列（列が ローカル x, y, z のワールド方向）
