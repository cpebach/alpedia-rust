//! Alpedia の Rust MOD API（P2 設計の第一案）。
//!
//! ねがいの形: MOD はこのクレートだけを見て書ける。ゲーム本体（alpedia_core）は
//! 起動時に [`ModRegistry`] へ登録された MOD を呼び出す側に回る。
//! 最終形では [`ModRegistry::push`] を linkme の分散スライスに置き換えて、
//! MOD クレートは `#[distributed_slice]` で 1 行足すだけで生えるようにする（P2 で決める）。

use std::collections::HashMap;

/// ゲーム本体から MOD への合図（draft：本体の hooks.rs 実物に合わせて増やす）
#[non_exhaustive]
#[derive(Debug)]
pub enum GameEvent<'a> {
    /// ワールドを読み込んだ（MOD は章・都市の作り直しをする）
    WorldLoaded { world: &'a str },
    /// プレイヤーが目標を達成した（story の check_<goal> 相当）
    GoalReached { goal: &'a str },
    /// ブロックを壊した
    BlockBroken { block: &'a str, x: f64, y: f64, z: f64 },
    /// 章の切り替わり（ストーリー MOD 用）
    ChapterChanged { chapter: &'a str },
    /// マルチプレイの参加・退出
    PlayerChanged { name: &'a str, online: bool },
    /// 無線（radio）から章の手がかりを再生した
    RadioPlayed { clip: &'a str },
}

/// Rust で書く MOD の最小単位
pub trait AlpediaMod {
    /// MOD ID。`mods/<id>/meta.json` の名前とそろえる（例: "story", "city"）
    fn id(&self) -> &'static str;

    /// 読み込み時に 1 回。ブロック・目標・プログラムの定義を ctx に登録する
    fn setup(&mut self, _ctx: &mut ModContext) {}

    /// イベント（目標判定・章の進行・都市の更新など）
    fn on_event(&mut self, _ev: &GameEvent, _ctx: &mut ModContext) {}

    /// 毎ティック（dt 秒）。いらない MOD はそのままでよい
    fn tick(&mut self, _dt: f32, _ctx: &mut ModContext) {}
}

/// MOD に渡す道具立て（draft）
#[derive(Default)]
pub struct ModContext {
    /// setup で登録されたブロック定義
    pub blocks: Vec<BlockDef>,
    /// 目標の定義（ID → ヒント文）
    pub goals: HashMap<&'static str, GoalDef>,
    /// MOD ごとの自由な状態（save への出し入れは本体側がキー名を決めてやる）
    vars: HashMap<String, String>,
}

/// ブロック 1 つの定義（draft：見た目・碰撞は本体側の表と結び付ける）
#[derive(Debug, Clone)]
pub struct BlockDef {
    pub id: &'static str,
    pub display: &'static str,
    /// 1 個の質量 kg
    pub mass: f64,
}

/// 目標 1 つの定義
#[derive(Debug, Clone)]
pub struct GoalDef {
    pub id: &'static str,
    /// プレイヤーに見せるヒント（日本語）
    pub hint: &'static str,
}

impl ModContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_block(&mut self, b: BlockDef) {
        self.blocks.push(b);
    }

    pub fn add_goal(&mut self, g: GoalDef) {
        self.goals.insert(g.id, g);
    }

    pub fn var(&self, k: &str) -> Option<&str> {
        self.vars.get(k).map(|s| s.as_str())
    }

    pub fn set_var(&mut self, k: &str, v: &str) {
        self.vars.insert(k.to_string(), v.to_string());
    }
}

/// 登録された MOD のあつまり（draft：最終形は linkme）
#[derive(Default)]
pub struct ModRegistry {
    mods: Vec<Box<dyn AlpediaMod>>,
}

impl ModRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// MOD を登録する。ID が同じものは 1 つ（あとから来た方をすてる）
    pub fn push(&mut self, m: Box<dyn AlpediaMod>) {
        if self.mods.iter().any(|e| e.id() == m.id()) {
            return;
        }
        self.mods.push(m);
    }

    pub fn len(&self) -> usize {
        self.mods.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mods.is_empty()
    }

    /// 全 MOD の setup を呼ぶ（登録が終わってから 1 回）
    pub fn setup_all(&mut self, ctx: &mut ModContext) {
        for m in self.mods.iter_mut() {
            m.setup(ctx);
        }
    }

    pub fn dispatch(&mut self, ev: &GameEvent, ctx: &mut ModContext) {
        for m in self.mods.iter_mut() {
            m.on_event(ev, ctx);
        }
    }

    pub fn tick_all(&mut self, dt: f32, ctx: &mut ModContext) {
        for m in self.mods.iter_mut() {
            m.tick(dt, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DemoMod {
        broken: usize,
    }

    impl AlpediaMod for DemoMod {
        fn id(&self) -> &'static str {
            "demo"
        }
        fn setup(&mut self, ctx: &mut ModContext) {
            ctx.add_block(BlockDef { id: "demo.block", display: "実演ブロック", mass: 120.0 });
            ctx.add_goal(GoalDef { id: "demo_first", hint: "実演ブロックを 1 つ壊す" });
        }
        fn on_event(&mut self, ev: &GameEvent, ctx: &mut ModContext) {
            if let GameEvent::BlockBroken { block, .. } = ev {
                if *block == "demo.block" {
                    self.broken += 1;
                    ctx.set_var("demo.broken", &self.broken.to_string());
                }
            }
        }
    }

    #[test]
    fn setup_event_goal_flow() {
        let mut reg = ModRegistry::new();
        reg.push(Box::new(DemoMod { broken: 0 }));
        reg.push(Box::new(DemoMod { broken: 0 })); // 同じ ID は弾かれる
        assert_eq!(reg.len(), 1);

        let mut ctx = ModContext::new();
        reg.setup_all(&mut ctx);
        assert_eq!(ctx.blocks.len(), 1);
        assert!(ctx.goals.contains_key("demo_first"));

        reg.dispatch(
            &GameEvent::BlockBroken { block: "demo.block", x: 0.0, y: 0.0, z: 0.0 },
            &mut ctx,
        );
        assert_eq!(ctx.var("demo.broken"), Some("1"));
    }
}
