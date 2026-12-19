//! ストーリー MOD の台本データ（alpedia-rust P3-1: dev/mods/story/code/script.py をここへ移植した）。
//!
//! 章・目標・セリフ・BGM・ムービーの一覧は story_script.json（このファイルと同じ場所）に JSON で入れてある
//! （blocks.rs の TABLES_JSON と同じ流儀。データの本文は Python 側から動かさない）。
//! Python 側の dev/mods/story/code/script.py が story_script_json() を呼んで、
//! dict と tuple に展開したのち module 属性に入れる（RADIO は set、章の台本行は (話し手, 文) の tuple）。

use pyo3::prelude::*;

/// 台本の JSON。string そのまま（Python 側の json.loads で展開する）
#[pyfunction]
pub fn story_script_json() -> &'static str {
    include_str!("story_script.json")
}
