//! dongle transport, color wheel, live preview, music sync, saved lights
use super::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use eframe::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use std::sync::{atomic::{AtomicU32, Ordering::Relaxed}, Arc};
use std::time::Instant;

fn wire(b: Block) -> (u8, usize) { match b.0 { 0x03 => (0x01, 504), 0x06 => (0x02, 378), c => (c, b.1) } }
fn pack(cmd: u8, count: usize, i: usize, sub: u8, data: &[u8]) -> [u8; 20] {
    let mut p = [0u8; 20];
    p[..5].copy_from_slice(&[0x13, cmd, count as u8, i as u8, sub << 4 | data.len() as u8]);
    p[5..5 + data.len()].copy_from_slice(data);
    p[19] = p[..19].iter().fold(0u8, |a, v| a.wrapping_add(*v));
    p
}
pub fn dread(d: &HidDevice, b: Block) -> Res<Vec<u8>> {
    let (cmd, len) = wire(b);
    let count = (len + 13) / 14;
    let (mut out, mut got) = (vec![0; b.1], vec![false; count]);
    for _ in 0..4 {
        d.write(&pack(cmd | 0x40, 1, 0, 0, &[])).map_err(text)?;
        let mut r = [0u8; 20];
        while d.read_timeout(&mut r, 250).map_err(text)? > 0 {
            let i = r[3] as usize;
            if r[0] == 0x13 && r[1] == cmd | 0x40 && r[2] & 0x80 == 0 && i < count {
                let n = ((r[4] & 15) as usize).min(14).min(len - i * 14);
                out[i * 14..i * 14 + n].copy_from_slice(&r[5..5 + n]);
                got[i] = true;
            }
            if got.iter().all(|g| *g) { return Ok(out); }
        }
    }
    Err("No reply from the dongle. Press a key to wake the keyboard".into())
}
pub fn dwrite(d: &HidDevice, b: Block, data: &[u8]) -> Res<()> {
    // 0x88 is a live frame: no reply, nothing stored. b.1 holds the sub type
    let live = b.0 == 0x88;
    let (cmd, len) = if live { (0x88, data.len()) } else { wire(b) };
    let count = (len + 13) / 14;
    for (i, chunk) in data[..len].chunks(14).enumerate() {
        let p = pack(cmd, count, i, if live { b.1 as u8 } else { 0 }, chunk);
        if live { d.write(&p).map_err(text)?; thread::sleep(Duration::from_millis(5)); continue; }
        let mut ok = false;
        for _ in 0..3 {
            d.write(&p).map_err(text)?;
            let mut r = [0u8; 20];
            while !ok && d.read_timeout(&mut r, 150).map_err(text)? > 0 { ok = r[1] == cmd && r[3] == i as u8 && r[2] & 0x80 == 0; }
            if ok { break; }
        }
        if !ok { return Err("The keyboard stopped answering".into()); }
        thread::sleep(Duration::from_millis(15));
    }
    Ok(())
}

fn hsv(h: f32, s: f32, v: f32) -> Color32 {
    let [r, g, b] = rgb_from_hsv((h.rem_euclid(1.0), s, v));
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}
pub fn wheel(ui: &mut Ui, c: &mut Color32) -> egui::Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(160.0, 160.0), Sense::click_and_drag());
    let (mid, rad) = (rect.center(), 78.0);
    let tau = std::f32::consts::TAU;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(mid, Color32::WHITE);
    for i in 0..=72u32 {
        let h = i as f32 / 72.0;
        mesh.colored_vertex(mid + rad * vec2((h * tau).cos(), (h * tau).sin()), hsv(h, 1.0, 1.0));
        if i > 0 { mesh.add_triangle(0, i, i + 1); }
    }
    ui.painter().add(mesh);
    if let Some(p) = r.interact_pointer_pos() {
        let d = p - mid;
        *c = hsv(d.angle() / tau, (d.length() / rad).min(1.0), 1.0);
        r.mark_changed();
    }
    let (h, s, _) = hsv_from_rgb([c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0]);
    ui.painter().circle(mid + s * rad * vec2((h * tau).cos(), (h * tau).sin()), 7.0, *c, Stroke::new(2.0_f32, Color32::BLACK));
    r
}

/// what a key looks like right now. effects are an approximation of the firmware
pub fn preview(b: &Board, fx: &Fx, i: usize, x: f32, y: f32, t: f32) -> Color32 {
    let e = b.led[10] as usize;
    if fx.stream.is_some() {
        let lit = fx.mode == 0 || x / 16.0 < fx.peak();
        return fx.color.gamma_multiply(if !lit { 0.05 } else if fx.mode == 0 { fx.peak() } else { 1.0 });
    }
    if e == 32 || e == 21 { return Color32::from_rgb(b.rgb[i], b.rgb[126 + i], b.rgb[252 + i]); }
    if !(1..=17).contains(&e) { return Color32::from_gray(28); }
    let (bright, set) = (b.led[56 + 2 * e] as f32 / 9.0, b.led[57 + 2 * e]);
    let (t, c) = (t * (1.0 + (set >> 4) as f32) * 0.4, (set & 15) as usize);
    let base = if e == 15 { hsv((y - 3.0).atan2(x - 8.0) / 6.28 + t * 0.3, 1.0, 1.0) }
        else if e == 16 { hsv(y / 6.0 - t * 0.3, 1.0, 1.0) }
        else if e == 3 { hsv(t * 0.2, 1.0, 1.0) }
        else if c > 6 { hsv(x / 16.0 - t * 0.2, 1.0, 1.0) }
        else if let Some(p) = b.pal.get(21 * e + 3 * c..21 * e + 3 * c + 3) { Color32::from_rgb(p[0], p[1], p[2]) }
        else { SWATCHES[c] };
    let level = match e {
        2 | 3 => 0.5 + 0.5 * (t * 2.0).sin(),
        6 | 11 => 0.55 + 0.45 * (x * 0.6 - t * 4.0).sin(),
        7 | 13 | 17 => 0.55 + 0.45 * ((x - 8.0).abs() - t * 4.0).sin(),
        4 | 5 | 8 | 10 | 12 => ((i as f32 * 12.9 + t * 1.5).sin()).max(0.1),
        _ => 1.0,
    };
    base.gamma_multiply(level * bright)
}

pub struct Fx { pub stream: Option<cpal::Stream>, level: Arc<AtomicU32>, pub mode: usize, pub color: Color32, last: Instant, name: String }
impl Default for Fx {
    fn default() -> Self { Fx { stream: None, level: Default::default(), mode: 0, color: Color32::from_rgb(0, 255, 200), last: Instant::now(), name: String::new() } }
}
impl Fx {
    fn peak(&self) -> f32 { f32::from_bits(self.level.load(Relaxed)).min(1.0) }
    fn start(&mut self) -> Res<()> {
        let host = cpal::default_host();
        // on windows, recording from the OUTPUT device captures whats playing
        let dev = if cfg!(windows) { host.default_output_device() } else { host.default_input_device() }.ok_or("No audio device")?;
        let cfg = if cfg!(windows) { dev.default_output_config() } else { dev.default_input_config() }.map_err(text)?;
        let level = self.level.clone();
        let s = dev.build_input_stream(&cfg.config(), move |d: &[f32], _: &cpal::InputCallbackInfo| {
            level.store(d.iter().fold(0.0f32, |m, v| m.max(v.abs())).to_bits(), Relaxed);
        }, |_| {}, None).map_err(text)?;
        s.play().map_err(text)?;
        self.stream = Some(s);
        Ok(())
    }
}

impl App {
    pub fn music(&mut self, ui: &mut Ui, b: &mut Board) {
        if !b.dongle { ui.label("Music sync needs the 2.4G dongle."); return; }
        wheel(ui, &mut self.fx.color);
        ui.horizontal(|ui| for (i, l) in ["Pulse", "Level meter"].into_iter().enumerate() { ui.selectable_value(&mut self.fx.mode, i, l); });
        let on = self.fx.stream.is_some();
        if ui.button(if on { "Stop music sync" } else { "Start music sync" }).clicked() {
            if on { self.fx.stream = None; }
            else if let Err(e) = self.fx.start() { self.status = e; }
            else { b.led[10] = 32; self.push(&[LED], b); }
        }
    }
    /// called every frame, sends about 14 light frames a second while music sync is on
    pub fn tick(&mut self, b: &Board) {
        if self.fx.stream.is_none() || !b.dongle || self.fx.last.elapsed() < Duration::from_millis(70) { return; }
        self.fx.last = Instant::now();
        let (v, c) = (self.fx.peak(), self.fx.color);
        let job = if self.fx.mode == 0 {
            let c = c.gamma_multiply(v);
            ((0x88, 2, ""), vec![c.r(), c.g(), c.b()])
        } else {
            let mut keys = Vec::new();
            for row in ROWS {
                let mut x = 0.0;
                for &(want, w) in row {
                    if want != 0 && x / 16.0 < v { if let Some(i) = (0..126).find(|&i| code(&b.factory[i * 4..i * 4 + 4]) == want) { keys.push(i as u8); } }
                    x += w;
                }
            }
            let mut data = vec![c.r(), c.g(), c.b(), keys.len() as u8];
            data.extend(keys);
            ((0x88, 1, ""), data)
        };
        let _ = self.jobs.send(job);
    }
    pub fn my_lights(&mut self, ui: &mut Ui, b: &mut Board) {
        ui.separator();
        ui.strong("My lights");
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.fx.name).hint_text("Name this design"));
            let name: String = self.fx.name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
            if ui.button("Save").clicked() && !name.trim().is_empty() {
                let saved = std::fs::create_dir_all("lights").and_then(|_| std::fs::write(format!("lights/{}.rgb", name.trim()), &b.rgb));
                self.status = if saved.is_ok() { "Design saved".into() } else { "Could not save the design".into() };
            }
        });
        ui.horizontal_wrapped(|ui| for f in std::fs::read_dir("lights").into_iter().flatten().flatten() {
            let path = f.path();
            if ui.button(path.file_stem().unwrap_or_default().to_string_lossy().into_owned()).clicked() {
                if let Ok(data) = std::fs::read(&path) { if data.len() == RGB.1 { b.rgb = data; self.dirty = true; } }
            }
        });
    }
}

pub fn theme(ctx: &egui::Context) {
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    s.visuals.panel_fill = Color32::from_rgb(14, 15, 22);
    s.visuals.selection.bg_fill = Color32::from_rgb(110, 70, 230);
    s.visuals.selection.stroke.color = Color32::WHITE;
    let w = &mut s.visuals.widgets;
    for v in [&mut w.inactive, &mut w.hovered, &mut w.active] { v.rounding = 8.0.into(); }
    s.spacing.item_spacing = vec2(10.0, 10.0);
    s.spacing.button_padding = vec2(14.0, 8.0);
    ctx.set_style(s);
}
