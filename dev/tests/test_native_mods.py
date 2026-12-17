"""Rust ネイティブ MOD（alpedia_mod_api）が Python 側 Addon として動くこと（P2-2）。

- modcode.world_addons の列に、登録したネイティブ MOD が Python MOD と同じ顔で混ざる
- hooks.py の Addon と同じ口が全部あり、既定の返り値の形も同じ（set/list・真の bool か None・タプル）
- 工場（register_factory）はワールドごとに新しい実体を作る
"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from main import log, modcode  # noqa: E402

log.setup("CRITICAL")
_c = modcode._c

# game/hooks.rs の Addon が持つ口（NativeAddon に全部あって、既定値の形が合っていれば OK）
HOOKS = [
    "on_load", "on_save", "before_physics", "colliders", "after_physics",
    "raycast", "push_sphere", "interact", "on_placed", "on_scenery_talk",
    "respawn_point", "on_respawn", "item_allowed", "blueprints_allowed",
    "block_categories", "block_allowed", "block_hint", "on_npc_talk", "interact_device",
    "pay", "refund", "on_device_placed", "on_dig", "on_water", "jetpack",
    "on_player_join", "net_state", "net_apply", "net_client_tick", "net_ref_of", "net_ref",
    "map_places", "map_routes", "map_detail", "seat_keys",
]


class NativeModBridge(unittest.TestCase):
    def setUp(self):
        _c.modbridge_install_demo()

    def tearDown(self):
        _c.modbridge_clear()

    def _demo(self):
        return [a for a in modcode.world_addons([]) if a.name == "_native_demo"]

    def test_world_addons_includes_native(self):
        d = self._demo()
        self.assertEqual(len(d), 1)
        a = d[0]
        self.assertIsNone(a.mod_id)
        self.assertEqual(a.settings_keys, ())
        self.assertFalse(a.resource_rules)
        self.assertEqual([b["id"] for b in a.blocks], ["demo.block"])
        self.assertEqual([g["id"] for g in a.goals], ["demo_first"])

    def test_factory_makes_per_world(self):
        self.assertEqual(len(self._demo()), 1)
        self.assertEqual(len(self._demo()), 1)  # 次のワールドでも工場が新しい実体を作る

    def test_all_hooks_present_and_defaults(self):
        a = self._demo()[0]
        for h in HOOKS:
            self.assertTrue(hasattr(a, h), "口が無い: " + h)
        self.assertEqual(list(a.before_physics(None, 1 / 60)), [])
        self.assertEqual(list(a.colliders(None, None, None, None)), [])
        self.assertIsNone(a.raycast(None, None, None, 10.0))
        self.assertEqual(list(a.push_sphere(None, (0.0, 0.0, 0.0), 0.5)), [])
        self.assertIsNone(a.interact(None, None, 0))
        self.assertIsNone(a.interact_device(None, None, 0, None, None))
        self.assertIsNone(a.respawn_point(None, None))
        self.assertIsNone(a.on_respawn(None, None))
        self.assertIsNone(a.item_allowed(None, ()))
        self.assertIsNone(a.blueprints_allowed(None))
        self.assertIsNone(a.block_categories(None))
        self.assertIsNone(a.block_allowed(None, "x"))
        self.assertIsNone(a.block_hint(None, "x"))
        self.assertIsNone(a.on_scenery_talk(None, None, None))
        self.assertIsNone(a.on_npc_talk(None, None))
        self.assertTrue(a.pay(None, {}))
        self.assertFalse(a.on_water(None, None))
        self.assertIsNone(a.net_state(None))
        self.assertIsNone(a.net_ref_of(None))
        self.assertIsNone(a.map_places(None))
        self.assertIsNone(a.map_routes(None))
        self.assertIsNone(a.seat_keys(None, None))
        jp, td = a.jetpack(None, None, 1 / 60, (0.0, 1.0, 0.0))
        self.assertTrue(jp)
        self.assertEqual(tuple(td), (0.0, 1.0, 0.0))
        a.tick(1 / 60)
        a.on_load(None)
        a.on_save(None)
        a.after_physics(None, None)


if __name__ == "__main__":
    unittest.main()
