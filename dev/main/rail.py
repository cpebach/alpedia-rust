"""レールと車輪（本体の機能。MOD ではない。Rust：game/rail.rs）。

- 線路（Track）：惑星ローカルの点の並び（レールの上面）。長さ s で位置・向きを引ける。
  プレイヤーが置いたレールのブロック（機器 "rail"）からも作るし、MOD（大都市圏など）が add_track で足すこともできる。
- 車輪（機器 "wheel"）は大きな円盤。物理で地面・レールの上を転がる（RailAddon の説明。A-53）。
  ローターの出力面の先に付けると駆動輪。レールの上ではレールに沿って走る（端と端がつながっている線路へは乗り継ぐ）。
- ローターの無い車輪のモーターの駆動には電気を使う（構築物のバッテリーから。力 × 速さ）。

実装は Rust（alpedia_core の game/rail.rs）で、このファイルは Python 側の名前の再エクスポートだけをしている。
"""
from . import native

Track = native.require().Track
RailAddon = native.require().RailAddon
