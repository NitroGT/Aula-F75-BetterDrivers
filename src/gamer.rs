//! look and feel, keyboard model, AI light designer
use super::*;
use eframe::egui::RichText;
use serde_json::{json, Value};

const TABS: [(&str, [u8; 3]); 6] = [("Lighting", [0, 229, 255]), ("Paint", [255, 61, 172]), ("Remap", [255, 184, 0]), ("Settings", [126, 255, 90]), ("Music", [176, 112, 255]), ("AI Studio", [255, 106, 77])];
const PROMPT: &str = "You design RGB lighting for an AULA F75 keyboard. Reply with JSON only: {\"message\":\"short reply\",\"base\":\"#RRGGBB\",\"keys\":{\"W\":\"#RRGGBB\"}}. Omit base and keys if the user only asks a question. Key names: Esc F1-F12 Del ` 1 2 3 4 5 6 7 8 9 0 - = Bksp Home Tab Q W E R T Y U I O P [ ] \\ PgUp Caps A S D F G H J K L ; ' Enter PgDn Shift Z X C V B N M , . / RShift Up End Ctrl Win Alt Space RAlt Fn RCtrl Left Down Right.";

pub fn theme(ctx: &egui::Context) {
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    s.visuals.panel_fill = Color32::from_rgb(13, 10, 26);
    s.visuals.extreme_bg_color = Color32::from_rgb(8, 6, 18);
    s.visuals.override_text_color = None;
    let w = &mut s.visuals.widgets;
    w.inactive.weak_bg_fill = Color32::from_rgb(38, 31, 66);
    w.inactive.bg_fill = Color32::from_rgb(52, 42, 90);
    w.hovered.weak_bg_fill = Color32::from_rgb(64, 50, 110);
    for v in [&mut w.inactive, &mut w.hovered, &mut w.active] { v.rounding = 10.0.into(); }
    s.spacing.item_spacing = vec2(10.0, 10.0);
    s.spacing.button_padding = vec2(14.0, 8.0);
    ctx.set_style(s);
}
pub fn card() -> egui::Frame { egui::Frame::none().fill(Color32::from_rgb(22, 17, 42)).rounding(16.0).inner_margin(18.0) }

#[derive(Default)]
pub struct Ai { key: String, model: String, input: String, error: String, log: Vec<(bool, String, String)>, rx: Option<Receiver<Res<String>>> }

fn ask(key: String, model: String, history: Vec<(bool, String)>) -> Res<String> {
    let claude = key.starts_with("sk-ant-");
    let mut msgs: Vec<Value> = history.iter().map(|(user, t)| json!({"role": if *user { "user" } else { "assistant" }, "content": t})).collect();
    let (req, body) = if claude {
        (ureq::post("https://api.anthropic.com/v1/messages").set("x-api-key", &key).set("anthropic-version", "2023-06-01"),
         json!({"model": model, "max_tokens": 4000, "system": PROMPT, "messages": msgs}))
    } else {
        msgs.insert(0, json!({"role": "system", "content": PROMPT}));
        (ureq::post("https://api.openai.com/v1/chat/completions").set("Authorization", &format!("Bearer {key}")),
         json!({"model": model, "messages": msgs}))
    };
    let v: Value = match req.timeout(Duration::from_secs(90)).send_json(body) {
        Ok(r) => r.into_json().map_err(text)?,
        Err(ureq::Error::Status(c, r)) => return Err(format!("{c}: {}", r.into_string().unwrap_or_default())),
        Err(e) => return Err(e.to_string()),
    };
    let out = if claude { v["content"].as_array().and_then(|a| a.iter().find_map(|x| x["text"].as_str())) } else { v["choices"][0]["message"]["content"].as_str() };
    out.map(String::from).ok_or_else(|| "Empty reply".to_string())
}
fn hex(v: &Value) -> Option<Color32> {
    let s = v.as_str()?.trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

impl App {
    pub fn header(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| ui.label(RichText::new("AULA F75 BetterDrivers").size(28.0).strong().color(Color32::WHITE)));
        let t = ui.input(|s| s.time) as f32;
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
        let step = line.width() / 80.0;
        for i in 0..80 {
            let at = line.min + vec2(i as f32 * step, 0.0);
            ui.painter().rect_filled(Rect::from_min_size(at, vec2(step + 1.0, 3.0)), 0.0, extras::hsv(i as f32 / 80.0 - t * 0.08, 0.85, 1.0));
        }
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - 6.0 * 114.0) / 2.0).max(0.0));
            for (i, (label, [r, g, b])) in TABS.into_iter().enumerate() {
                let (on, c) = (self.tab == i, Color32::from_rgb(r, g, b));
                let button = Button::new(RichText::new(label).size(15.0).strong().color(if on { Color32::BLACK } else { c }))
                    .fill(if on { c } else { Color32::from_rgb(30, 24, 54) }).min_size(vec2(104.0, 36.0));
                if ui.add(button).clicked() { self.tab = i; }
            }
        });
        let [r, g, b] = TABS[self.tab].1;
        ui.visuals_mut().selection.bg_fill = Color32::from_rgb(r, g, b).gamma_multiply(0.45);
    }

    pub fn keyboard(&mut self, ui: &mut Ui, b: &mut Board) {
        let width = ui.available_width();
        let unit = ((width - 40.0) / 16.0).min(54.0);
        let (area, _) = ui.allocate_exact_size(vec2(width, 6.0 * unit + 32.0), Sense::hover());
        let case = Rect::from_center_size(area.center(), vec2(16.0 * unit + 28.0, 6.0 * unit + 28.0));
        let p = ui.painter().clone();
        let [r, g, bl] = TABS[self.tab].1;
        p.rect(case, 20.0, Color32::from_rgb(28, 23, 48), Stroke::new(2.0_f32, Color32::from_rgb(r, g, bl)));
        let t = ui.input(|s| s.time) as f32;
        for (row, keys) in ROWS.iter().enumerate() {
            let mut x = 0.0;
            for &(want, w) in keys.iter() {
                let rect = Rect::from_min_size(case.min + vec2(14.0 + x * unit, 14.0 + row as f32 * unit), vec2(w * unit, unit)).shrink(2.5);
                x += w;
                if want == 0 { continue; }
                let Some(i) = (0..126).find(|&i| code(&b.factory[i * 4..i * 4 + 4]) == want) else { continue };
                let resp = ui.interact(rect, ui.id().with(i), Sense::click());
                if self.tab == 1 && ui.input(|s| s.pointer.primary_down()) && ui.rect_contains_pointer(rect) { self.paint(b, i); }
                if resp.clicked() { self.sel = Some(i); }
                let lit = if self.tab == 1 { Color32::from_rgb(b.rgb[i], b.rgb[126 + i], b.rgb[252 + i]) } else { extras::preview(b, &self.fx, i, x - w / 2.0, row as f32, t) };
                let face = Color32::from_rgb(lit.r().max(40), lit.g().max(36), lit.b().max(58));
                p.rect_filled(rect.expand(3.0), 11.0, lit.gamma_multiply(0.3));
                p.rect_filled(rect, 9.0, face.gamma_multiply(0.55));
                let top = Rect::from_min_max(rect.min + vec2(3.0, 2.0), rect.max - vec2(3.0, 6.0));
                let edge = if resp.hovered() || (self.tab == 2 && self.sel == Some(i)) { 2.0_f32 } else { 0.0 };
                p.rect(top, 7.0, face, Stroke::new(edge, Color32::WHITE));
                let dark = (face.r() as u32 * 3 + face.g() as u32 * 6 + face.b() as u32) > 1280;
                p.text(top.center(), Align2::CENTER_CENTER, name(code(&b.keys[i * 4..i * 4 + 4])), FontId::proportional(12.0), if dark { Color32::BLACK } else { Color32::WHITE });
            }
        }
    }

    fn design(&mut self, reply: &str, b: &mut Board) -> String {
        let json = reply.find('{').zip(reply.rfind('}')).filter(|(a, z)| a < z).and_then(|(a, z)| serde_json::from_str::<Value>(&reply[a..=z]).ok());
        let Some(v) = json else { return reply.to_string() };
        let (base, old) = (hex(&v["base"]), self.brush);
        for &(want, _) in ROWS.iter().flat_map(|r| r.iter()) {
            if want == 0 { continue; }
            let own = v["keys"].as_object().and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(&name(want))).and_then(|(_, c)| hex(c)));
            let Some(c) = own.or(base) else { continue };
            if let Some(i) = (0..126).find(|&i| code(&b.factory[i * 4..i * 4 + 4]) == want) { self.brush = c; self.paint(b, i); }
        }
        self.brush = old;
        if self.dirty {
            self.dirty = false;
            self.fx.stream = None;
            (b.led[9], b.led[10], b.led[11]) = (1, 32, 0);
            self.push(&[LED, RGB], b);
        }
        v["message"].as_str().unwrap_or("Done.").to_string()
    }

    pub fn assistant(&mut self, ui: &mut Ui, b: &mut Board) {
        if let Some(result) = self.ai.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.ai.rx = None;
            match result {
                Ok(raw) => { let shown = self.design(&raw, b); self.ai.log.push((false, raw, shown)); }
                Err(e) => self.ai.error = e,
            }
        }
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.ai.key).password(true).hint_text("Anthropic or OpenAI API key"));
            ui.add(egui::TextEdit::singleline(&mut self.ai.model).hint_text("Model (optional for Anthropic)"));
        });
        ui.small("The key is not saved. It is sent only to its provider, who may charge you per message.");
        egui::ScrollArea::vertical().id_salt("chat").max_height(180.0).stick_to_bottom(true).show(ui, |ui| {
            for (user, _, shown) in &self.ai.log { ui.label(format!("{}: {shown}", if *user { "You" } else { "AI" })); }
        });
        if !self.ai.error.is_empty() { ui.colored_label(Color32::LIGHT_RED, &self.ai.error); }
        ui.horizontal(|ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut self.ai.input).desired_width(420.0).hint_text("e.g. lava theme with white WASD"));
            let enter = field.lost_focus() && ui.input(|s| s.key_pressed(egui::Key::Enter));
            let clicked = ui.add_enabled(self.ai.rx.is_none(), Button::new("Send")).clicked();
            if self.ai.rx.is_some() { ui.spinner(); }
            else if (enter || clicked) && !self.ai.key.is_empty() && !self.ai.input.trim().is_empty() {
                let mut model = self.ai.model.trim().to_string();
                if model.is_empty() && self.ai.key.starts_with("sk-ant-") { model = "claude-haiku-5-5".into(); }
                if model.is_empty() { self.ai.error = "Type a model name for this key".into(); return; }
                let message = std::mem::take(&mut self.ai.input);
                self.ai.log.push((true, message.clone(), message));
                self.ai.error.clear();
                let history = self.ai.log.iter().map(|(u, raw, _)| (*u, raw.clone())).collect();
                let key = self.ai.key.trim().to_string();
                let (tx, rx) = channel();
                thread::spawn(move || { let _ = tx.send(ask(key, model, history)); });
                self.ai.rx = Some(rx);
            }
        });
    }
}
