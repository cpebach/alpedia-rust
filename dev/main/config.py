"""config/settings.json の読み書き。無ければ既定値で作成する。

既定値も読み書きも Rust（alpedia_core の game/modmeta.rs）。alpedia-rust P1 で DEFAULTS を Rust へ移植した。
"""
from . import native

DEFAULTS = native.require().config_defaults()


def _merge(base, over):
    return native.require().config_merge(base, over)


def load() -> dict:
    """config/settings.json を読む（無ければ既定値で作る。読み書きは Rust：game/modmeta.rs）。"""
    return native.require().config_load_default()
