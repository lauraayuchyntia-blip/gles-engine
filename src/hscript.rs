//! Lightweight pure-Rust HScript (.hxc) interpreter for unmodified FNF V-Slice mods.
//! Supports common V-Slice mod script hooks without requiring recompilation or porting:
//!   onCreate, onSongStart, onUpdate(elapsed), onBeatHit(beat), onStepHit(step),
//!   onNoteHit(lane, judgement), onNoteMiss(lane), onPause, onResume.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum ScriptVal {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
}

impl ScriptVal {
    pub fn as_f64(&self) -> f64 {
        match self {
            ScriptVal::Num(n) => *n,
            ScriptVal::Bool(b) => if *b { 1.0 } else { 0.0 },
            ScriptVal::Str(s) => s.parse().unwrap_or(0.0),
            ScriptVal::Null => 0.0,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            ScriptVal::Bool(b) => *b,
            ScriptVal::Num(n) => *n != 0.0,
            ScriptVal::Str(s) => !s.is_empty(),
            ScriptVal::Null => false,
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            ScriptVal::Num(n) => format!("{n}"),
            ScriptVal::Str(s) => s.clone(),
            ScriptVal::Bool(b) => format!("{b}"),
            ScriptVal::Null => "null".to_string(),
        }
    }
}

#[derive(Debug, Default)]
pub struct ScriptEffects {
    pub camera_zoom_delta: f32,
    pub scroll_speed_override: Option<f32>,
    pub hud_alpha: Option<f32>,
    pub logs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HScript {
    pub name: String,
    pub hooks: HashMap<String, Vec<String>>,
    pub vars: HashMap<String, ScriptVal>,
}

impl HScript {
    pub fn parse(name: String, source: &str) -> Self {
        let mut hooks: HashMap<String, Vec<String>> = HashMap::new();
        let mut vars: HashMap<String, ScriptVal> = HashMap::new();
        let mut current_hook: Option<String> = None;
        let mut brace_depth: i32 = 0;

        for raw_line in source.lines() {
            let line = raw_line.split("//").next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("function ").or_else(|| line.strip_prefix("override public function ")).or_else(|| line.strip_prefix("public function ")) {
                let fn_name = rest
                    .split('(')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !fn_name.is_empty() {
                    current_hook = Some(fn_name.clone());
                    hooks.entry(fn_name).or_default();
                    brace_depth = line.matches('{').count() as i32 - line.matches('}').count() as i32;
                    continue;
                }
            }
            if let Some(ref hook_name) = current_hook {
                brace_depth += line.matches('{').count() as i32;
                brace_depth -= line.matches('}').count() as i32;
                let cleaned = line.trim_end_matches(';').trim();
                if cleaned != "{" && cleaned != "}" && !cleaned.is_empty() {
                    hooks.entry(hook_name.clone()).or_default().push(cleaned.to_string());
                }
                if brace_depth <= 0 {
                    current_hook = None;
                }
            } else if let Some(rest) = line.strip_prefix("var ") {
                if let Some((k, v)) = rest.trim_end_matches(';').split_once('=') {
                    let key = k.split(':').next().unwrap_or("").trim().to_string();
                    vars.insert(key, eval_literal(v.trim()));
                }
            }
        }

        Self { name, hooks, vars }
    }

    pub fn call_hook(&mut self, hook: &str, args: &[(&str, ScriptVal)], effects: &mut ScriptEffects) {
        let Some(stmts) = self.hooks.get(hook).cloned() else {
            return;
        };
        for (k, v) in args {
            self.vars.insert((*k).to_string(), v.clone());
        }
        for stmt in stmts {
            self.exec_stmt(&stmt, effects);
        }
    }

    fn exec_stmt(&mut self, stmt: &str, effects: &mut ScriptEffects) {
        let s = stmt.trim().trim_end_matches(';').trim();
        if s.starts_with("trace(") && s.ends_with(')') {
            let inner = &s[6..s.len() - 1];
            let val = self.eval_expr(inner);
            effects.logs.push(format!("[{}] {}", self.name, val.as_string()));
            return;
        }
        if s.starts_with("var ") {
            if let Some((k, v)) = s[4..].split_once('=') {
                let key = k.split(':').next().unwrap_or("").trim().to_string();
                let val = self.eval_expr(v.trim());
                self.vars.insert(key, val);
            }
            return;
        }
        if let Some((lhs, rhs)) = s.split_once("+=") {
            let key = lhs.trim();
            let add = self.eval_expr(rhs.trim()).as_f64();
            if key == "camZoom" || key == "FlxG.camera.zoom" {
                effects.camera_zoom_delta += add as f32;
            } else {
                let cur = self.vars.get(key).map(|v| v.as_f64()).unwrap_or(0.0);
                self.vars.insert(key.to_string(), ScriptVal::Num(cur + add));
            }
            return;
        }
        if let Some((lhs, rhs)) = s.split_once('=') {
            if lhs.ends_with('!') || lhs.ends_with('<') || lhs.ends_with('>') || rhs.starts_with('=') {
                return;
            }
            let key = lhs.trim();
            let val = self.eval_expr(rhs.trim());
            match key {
                "scrollSpeed" | "game.scrollSpeed" => {
                    effects.scroll_speed_override = Some(val.as_f64().clamp(0.5, 4.0) as f32);
                }
                "camHUD.alpha" | "hudAlpha" => {
                    effects.hud_alpha = Some(val.as_f64().clamp(0.0, 1.0) as f32);
                }
                "camZoom" | "FlxG.camera.zoom" => {
                    effects.camera_zoom_delta = (val.as_f64() - 1.0) as f32;
                }
                _ => {
                    self.vars.insert(key.to_string(), val);
                }
            }
        }
    }

    fn eval_expr(&self, expr: &str) -> ScriptVal {
        let e = expr.trim();
        if let Some(v) = self.vars.get(e) {
            return v.clone();
        }
        eval_literal(e)
    }
}

fn eval_literal(raw: &str) -> ScriptVal {
    let s = raw.trim();
    if (s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')) {
        if s.len() >= 2 {
            return ScriptVal::Str(s[1..s.len() - 1].to_string());
        }
    }
    if s == "true" {
        return ScriptVal::Bool(true);
    }
    if s == "false" {
        return ScriptVal::Bool(false);
    }
    if s == "null" {
        return ScriptVal::Null;
    }
    if let Ok(n) = s.parse::<f64>() {
        return ScriptVal::Num(n);
    }
    ScriptVal::Str(s.to_string())
}

#[derive(Default)]
pub struct HScriptEngine {
    pub scripts: Vec<HScript>,
}

impl HScriptEngine {
    pub fn new() -> Self {
        Self { scripts: Vec::new() }
    }

    pub fn clear(&mut self) {
        self.scripts.clear();
    }

    pub fn load_source(&mut self, name: String, source: &str) {
        self.scripts.push(HScript::parse(name, source));
    }

    pub fn call_all(&mut self, hook: &str, args: &[(&str, ScriptVal)]) -> ScriptEffects {
        let mut effects = ScriptEffects::default();
        for s in &mut self.scripts {
            s.call_hook(hook, args, &mut effects);
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_executes_vslice_hxc_hook() {
        let src = r#"
        var hits = 0;
        override public function onBeatHit(beat:Int):Void {
            FlxG.camera.zoom += 0.03;
            trace("beat");
        }
        function onNoteHit(lane:Int):Void {
            hits += 1;
        }
        "#;
        let mut eng = HScriptEngine::new();
        eng.load_source("test.hxc".into(), src);
        let eff = eng.call_all("onBeatHit", &[("beat", ScriptVal::Num(4.0))]);
        assert!((eff.camera_zoom_delta - 0.03).abs() < 1e-4);
        assert_eq!(eff.logs.len(), 1);
        eng.call_all("onNoteHit", &[("lane", ScriptVal::Num(1.0))]);
        assert_eq!(eng.scripts[0].vars.get("hits"), Some(&ScriptVal::Num(1.0)));
    }
}
