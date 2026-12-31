//! my app for the Aula F75 keyboard (usb cable or 2.4G dongle)
use eframe::egui::{self, vec2, Align2, Button, Color32, FontId, Rect, Sense, Slider, Stroke, Ui};
use hidapi::{HidApi, HidDevice};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::{thread, time::Duration};

mod extras;
struct Kb { dev: HidDevice, dongle: bool }
const PAL: Block = (0x09, 490, "backup-pal.bin");
type Block = (u8, usize, &'static str);
const LED: Block = (0x04, 128, "backup-led.bin");
const KEYS: Block = (0x03, 512, "backup-keys.bin");
const RGB: Block = (0x06, 384, "backup-rgb.bin");
type Res<T> = Result<T, String>;
type Job = (Block, Vec<u8>);

struct Board { led: Vec<u8>, keys: Vec<u8>, rgb: Vec<u8>, factory: Vec<u8>, pal: Vec<u8>, dongle: bool }
enum Event { Online(Board), Offline(String), Saved }

fn text<E: ToString>(e: E) -> String { e.to_string() }
fn pause() { thread::sleep(Duration::from_millis(20)) }

fn packet(cmd: u8, len: usize) -> [u8; 520] {
    let mut p = [0; 520];
    p[..8].copy_from_slice(&[6, cmd, 0, 0, 1, 0, len as u8, (len >> 8) as u8]);
    p
}
fn read(k: &Kb, b: Block) -> Res<Vec<u8>> {
    if k.dongle { return extras::dread(&k.dev, b); }
    let d = &k.dev;
    d.send_feature_report(&packet(b.0 | 0x80, b.1)).map_err(text)?;
    pause();
    let mut r = [0; 520];
    r[0] = 6;
    if d.get_feature_report(&mut r).map_err(text)? < 8 + b.1 { return Err("Short reply from keyboard".into()); }
    Ok(r[8..8 + b.1].to_vec())
}
fn write(k: &Kb, b: Block, data: &[u8]) -> Res<()> {
    if k.dongle { return extras::dwrite(&k.dev, b, data); }
    if b.0 == 0x88 || b.0 == PAL.0 { return Ok(()); }
    let d = &k.dev;
    let mut p = packet(b.0, b.1);
    p[8..8 + b.1].copy_from_slice(data);
    pause();
    d.send_feature_report(&p).map_err(text)
}

fn connect() -> Res<(Kb, Board)> {
    let api = HidApi::new().map_err(text)?;
    // the keyboard shows up as a bunch of hid things so i just try reading from each one until one works
    let (mut found, mut tried) = (None, Vec::new());
    for i in api.device_list().filter(|i| (i.vendor_id(), i.product_id()) == (0x258a, 0x010c) || ((i.vendor_id(), i.product_id()) == (0x3554, 0xfa09) && i.usage_page() == 0xff02)) {
        let attempt = i.open_device(&api).map_err(text).and_then(|dev| {
            let d = Kb { dev, dongle: i.vendor_id() == 0x3554 };
            let led = read(&d, LED)?;
            if led[126..] == [0x5a, 0xa5] { Ok((d, led)) } else { Err("unexpected reply".into()) }
        });
        match attempt {
            Ok(hit) => { found = Some(hit); break; }
            Err(e) => tried.push(format!("interface {} page {:04x} usage {:x}: {e}", i.interface_number(), i.usage_page(), i.usage())),
        }
    }
    let (d, led) = found.ok_or_else(|| if tried.is_empty() { "Plug in the cable or 2.4G dongle and set the back switch to match".to_string() } else { tried.join("\n") })?;
    let (keys, rgb) = (read(&d, KEYS)?, read(&d, RGB)?);
    // check the ORIGINAL keys here, otherwise if you remap Esc the app wont connect anymore
    let factory = std::fs::read(KEYS.2).unwrap_or_else(|_| keys.clone());
    if led[126..] != [0x5a, 0xa5] || factory.len() != 512 || factory[..4] != [0, 0, 0, 0x29] {
        return Err("Unrecognised keyboard data, nothing was written".into());
    }
    for (b, data) in [(LED, &led), (KEYS, &keys), (RGB, &rgb)] {
        if !std::path::Path::new(b.2).exists() { std::fs::write(b.2, data).map_err(text)?; }
    }
    let pal = if d.dongle { read(&d, PAL)? } else { Vec::new() };
    if d.dongle && !std::path::Path::new(PAL.2).exists() { std::fs::write(PAL.2, &pal).map_err(text)?; }
    let dongle = d.dongle;
    Ok((d, Board { led, keys, rgb, factory, pal, dongle }))
}

/// all the usb stuff is on its own thread so the window doesnt freeze
fn worker(jobs: Receiver<Job>, events: Sender<Event>, ctx: egui::Context) {
    let send = |e| { let _ = events.send(e); ctx.request_repaint(); };
    loop {
        match connect() {
            Err(e) => { send(Event::Offline(e)); thread::sleep(Duration::from_secs(1)); }
            Ok((d, board)) => {
                while jobs.try_recv().is_ok() {}
                send(Event::Online(board));
                loop {
                    let Ok(first) = jobs.recv() else { return };
                    let mut queue = vec![first];
                    // if theres a bunch of saves waiting only keep the latest one of each
                    while let Ok(job) = jobs.try_recv() { queue.retain(|q| q.0 != job.0); queue.push(job); }
                    if let Err(e) = queue.iter().try_for_each(|(b, data)| write(&d, *b, data)) {
                        send(Event::Offline(e));
                        break;
                    }
                    send(Event::Saved);
                }
            }
        }
    }
}

fn code(e: &[u8]) -> u16 {
    match e[0] {
        0 if (0xe0..=0xe7).contains(&e[3]) => 0x100 << (e[3] - 0xe0),
        0 => (e[1] as u16) << 8 | e[3] as u16,
        0x0d => 0xffff,
        _ => 0,
    }
}
fn name(code: u16) -> String {
    const PUNCT: [&str; 18] = ["Enter", "Esc", "Bksp", "Tab", "Space", "-", "=", "[", "]", "\\", "#", ";", "'", "`", ",", ".", "/", "Caps"];
    const NAV: [&str; 13] = ["PrtSc", "ScrLk", "Pause", "Ins", "Home", "PgUp", "Del", "End", "PgDn", "Right", "Left", "Down", "Up"];
    const MODS: [&str; 8] = ["Ctrl", "Shift", "Alt", "Win", "RCtrl", "RShift", "RAlt", "RWin"];
    let u = code as u8;
    match code {
        0xffff => "Fn".into(),
        0x100.. if u == 0 => MODS[(code >> 8).trailing_zeros() as usize].into(),
        _ => match u {
            4..=29 => ((b'A' + u - 4) as char).to_string(),
            30..=39 => (b"1234567890"[u as usize - 30] as char).to_string(),
            40..=57 => PUNCT[u as usize - 40].into(),
            58..=69 => format!("F{}", u - 57),
            70..=82 => NAV[u as usize - 70].into(),
            _ => "*".into(),
        },
    }
}

// the keyboard layout: (key code, how wide the key is). 0 means empty space
const ROWS: [&[(u16, f32)]; 6] = [
    &[(41,1.),(0,0.5),(58,1.),(59,1.),(60,1.),(61,1.),(0,0.5),(62,1.),(63,1.),(64,1.),(65,1.),(0,0.5),(66,1.),(67,1.),(68,1.),(69,1.),(0,0.5),(76,1.)],
    &[(53,1.),(30,1.),(31,1.),(32,1.),(33,1.),(34,1.),(35,1.),(36,1.),(37,1.),(38,1.),(39,1.),(45,1.),(46,1.),(42,2.),(74,1.)],
    &[(43,1.5),(20,1.),(26,1.),(8,1.),(21,1.),(23,1.),(28,1.),(24,1.),(12,1.),(18,1.),(19,1.),(47,1.),(48,1.),(49,1.5),(75,1.)],
    &[(57,1.75),(4,1.),(22,1.),(7,1.),(9,1.),(10,1.),(11,1.),(13,1.),(14,1.),(15,1.),(51,1.),(52,1.),(40,2.25),(78,1.)],
    &[(0x200,2.25),(29,1.),(27,1.),(6,1.),(25,1.),(5,1.),(17,1.),(16,1.),(54,1.),(55,1.),(56,1.),(0x2000,1.75),(82,1.),(77,1.)],
    &[(0x100,1.25),(0x800,1.25),(0x400,1.25),(44,6.25),(0x4000,1.),(0xffff,1.),(0x1000,1.),(80,1.),(81,1.),(79,1.)],
];
const EFFECTS: [(u8, &str); 16] = [(0, "Off"), (1, "Static"), (2, "Breathing"), (3, "Spectrum"), (4, "Row ripple"), (5, "Raindrops"), (6, "Wave"), (7, "Ripple"), (8, "Twinkle"), (10, "Snake"), (11, "Stream"), (12, "Reactive"), (13, "Center wave"), (15, "Rainbow wheel"), (16, "Waterfall"), (17, "Center flash")];
const SWATCHES: [Color32; 7] = [Color32::RED, Color32::GREEN, Color32::BLUE, Color32::YELLOW, Color32::from_rgb(255, 0, 255), Color32::from_rgb(0, 255, 255), Color32::WHITE];

fn swatch(ui: &mut Ui, c: Color32, on: bool) -> bool {
    ui.add(Button::new("").fill(c).min_size(vec2(26.0, 26.0)).stroke(Stroke::new(if on { 3.0_f32 } else { 0.0 }, Color32::GRAY))).clicked()
}

struct App {
    jobs: Sender<Job>, events: Receiver<Event>, board: Option<Board>, status: String,
    tab: usize, brush: Color32, sel: Option<usize>, dirty: bool, confirm: bool, fx: extras::Fx,
}

impl App {
    fn push(&mut self, blocks: &[Block], b: &Board) {
        for &k in blocks {
            let data = match k.0 { 0x04 => &b.led, 0x03 => &b.keys, 0x09 => &b.pal, _ => &b.rgb };
            let _ = self.jobs.send((k, data.clone()));
        }
        self.status = "Saving…".into();
    }

    fn paint(&mut self, b: &mut Board, i: usize) {
        for (plane, v) in [self.brush.r(), self.brush.g(), self.brush.b()].into_iter().enumerate() {
            if b.rgb[plane * 126 + i] != v { b.rgb[plane * 126 + i] = v; self.dirty = true; }
        }
    }

    fn keyboard(&mut self, ui: &mut Ui, b: &mut Board) {
        let unit = (ui.available_width() / 16.0).min(48.0);
        let (area, _) = ui.allocate_exact_size(vec2(16.0 * unit, 6.0 * unit), Sense::hover());
        for (row, keys) in ROWS.iter().enumerate() {
            let mut x = 0.0;
            for &(want, w) in keys.iter() {
                let rect = Rect::from_min_size(area.min + vec2(x * unit, row as f32 * unit), vec2(w * unit, unit)).shrink(2.0);
                x += w;
                if want == 0 { continue; }
                // find where this key is by looking in the original keymap (instead of guessing)
                let Some(i) = (0..126).find(|&i| code(&b.factory[i * 4..i * 4 + 4]) == want) else { continue };
                let r = ui.interact(rect, ui.id().with(i), Sense::click());
                if self.tab == 1 && ui.input(|s| s.pointer.primary_down()) && ui.rect_contains_pointer(rect) { self.paint(b, i); }
                if r.clicked() { self.sel = Some(i); }
                let (red, green, blue) = (b.rgb[i], b.rgb[126 + i], b.rgb[252 + i]);
                let fill = if self.tab == 1 { Color32::from_rgb(red, green, blue) } else { extras::preview(b, &self.fx, i, x - w / 2.0, row as f32, ui.input(|s| s.time) as f32) };
                let dark = (fill.r() as u32 * 3 + fill.g() as u32 * 6 + fill.b() as u32) > 1280;
                let edge = if self.tab == 2 && self.sel == Some(i) { 2.5_f32 } else if r.hovered() { 1.0 } else { 0.0 };
                ui.painter().rect(rect, 6.0, fill, Stroke::new(edge, Color32::LIGHT_BLUE));
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, name(code(&b.keys[i * 4..i * 4 + 4])), FontId::proportional(11.0), if dark { Color32::BLACK } else { Color32::WHITE });
            }
        }
    }

    fn lighting(&mut self, ui: &mut Ui, b: &mut Board) {
        ui.horizontal_wrapped(|ui| for (id, label) in EFFECTS {
            if ui.selectable_label(b.led[10] == id, label).clicked() {
                (b.led[9], b.led[10]) = (0, id);
                self.push(&[LED], b);
            }
        });
        let effect = b.led[10] as usize;
        if !(1..=17).contains(&effect) { return; }
        let at = 56 + 2 * effect;
        let (mut bright, mut speed, mut color) = (b.led[at], b.led[at + 1] >> 4, b.led[at + 1] & 15);
        ui.add_space(8.0);
        let s1 = ui.add(Slider::new(&mut bright, 0..=9).text("Brightness"));
        let s2 = ui.add(Slider::new(&mut speed, 0..=4).text("Speed"));
        let mut picked = false;
        ui.horizontal(|ui| {
            for (i, c) in SWATCHES.iter().enumerate() {
                if swatch(ui, *c, color == i as u8) { color = i as u8; picked = true; }
            }
            if ui.selectable_label(color == 7, "Rainbow").clicked() { color = 7; picked = true; }
        });
        (b.led[at], b.led[at + 1]) = (bright, speed << 4 | color);
        // only save after you let go of the slider so it doesnt write to the keyboard memory a million times
        if b.dongle {
            let at_pal = 21 * effect + 3 * (color.min(6) as usize);
            let mut c = Color32::from_rgb(b.pal[at_pal], b.pal[at_pal + 1], b.pal[at_pal + 2]);
            let w = extras::wheel(ui, &mut c);
            if w.changed() {
                b.pal[at_pal..at_pal + 3].copy_from_slice(&[c.r(), c.g(), c.b()]);
                b.led[at + 1] = speed << 4 | color.min(6);
            }
            if w.drag_stopped() || w.clicked() { self.push(&[PAL, LED], b); }
        } else { ui.label("Custom effect colors (color wheel) need the 2.4G dongle."); }
        if picked || [s1, s2].iter().any(|r| r.drag_stopped() || (r.changed() && !r.dragged())) { self.push(&[LED], b); }
    }

    fn painting(&mut self, ui: &mut Ui, b: &mut Board) {
        ui.horizontal(|ui| {
            extras::wheel(ui, &mut self.brush);
            for c in SWATCHES { if swatch(ui, c, self.brush == c) { self.brush = c; } }
            if swatch(ui, Color32::BLACK, self.brush == Color32::BLACK) { self.brush = Color32::BLACK; }
            if ui.button("Fill all").clicked() { for i in 0..126 { self.paint(b, i); } }
        });
        ui.label("Click or drag across keys. Black turns a key off.");
        if self.dirty && !ui.input(|s| s.pointer.primary_down()) {
            self.dirty = false;
            (b.led[9], b.led[10], b.led[11]) = (1, 32, 0);
            self.push(&[LED, RGB], b);
        }
        self.my_lights(ui, b);
    }

    fn remap(&mut self, ui: &mut Ui, b: &mut Board) {
        let Some(i) = self.sel else { ui.label("Click a key, then click what it should do."); return; };
        let at = i * 4;
        if !matches!(b.keys[at], 0 | 2 | 3) { ui.label("That key is reserved."); return; }
        ui.horizontal_wrapped(|ui| {
            if ui.button("↺ Original").clicked() {
                b.keys[at..at + 4].copy_from_slice(&b.factory[at..at + 4]);
                self.push(&[KEYS], b);
            }
            for t in (4u16..=82).chain((0..8).map(|n| 0x100u16 << n)) {
                if ui.small_button(name(t)).clicked() {
                    b.keys[at..at + 4].copy_from_slice(&[0, (t >> 8) as u8, 0, t as u8]);
                    self.push(&[KEYS], b);
                }
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui, b: &mut Board) {
        ui.label("Sleep after (wireless)");
        ui.horizontal(|ui| for (v, label) in [(0, "Never"), (2, "1 min"), (6, "3 min"), (10, "5 min"), (20, "10 min"), (40, "20 min")] {
            if ui.selectable_label(b.led[24] == v, label).clicked() { b.led[24] = v; self.push(&[LED], b); }
        });
        ui.add_space(20.0);
        if ui.button(if self.confirm { "Click again to restore" } else { "Restore original settings" }).clicked() {
            if self.confirm {
                for k in [KEYS, LED, RGB, PAL] {
                    if k.0 == PAL.0 && !b.dongle { continue; }
                    if let Ok(data) = std::fs::read(k.2) {
                        if data.len() != k.1 { continue; }
                        match k.0 { 0x03 => b.keys = data, 0x04 => b.led = data, 0x09 => b.pal = data, _ => b.rgb = data }
                        self.push(&[k], b);
                    }
                }
            }
            self.confirm = !self.confirm;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::Online(b) => { self.board = Some(b); self.status = "Connected".into(); }
                Event::Offline(why) => { self.board = None; self.status = why; }
                Event::Saved => self.status = "Saved".into(),
            }
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| ui.horizontal(|ui| {
            ui.colored_label(if self.board.is_some() { Color32::GREEN } else { Color32::RED }, if self.board.is_some() { "Connected:" } else { "Not connected:" });
            ui.label(&self.status);
        }));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Aula F75 BetterDrivers");
            let Some(mut b) = self.board.take() else { ui.spinner(); ui.label("Waiting for your keyboard…"); return; };
            ui.horizontal(|ui| for (i, label) in ["Lighting", "Paint", "Remap", "Settings", "Music"].into_iter().enumerate() {
                ui.selectable_value(&mut self.tab, i, label);
            });
            ui.separator();
            self.tick(&b);
            self.keyboard(ui, &mut b);
            ui.add_space(12.0);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                0 => self.lighting(ui, &mut b),
                1 => self.painting(ui, &mut b),
                2 => self.remap(ui, &mut b),
                3 => self.settings(ui, &mut b),
                _ => self.music(ui, &mut b),
            });
            self.board = Some(b);
        });
    }
}

fn main() -> eframe::Result {
    let (jobs, job_rx) = channel();
    let (event_tx, events) = channel();
    let app = App { jobs, events, board: None, status: "Searching…".into(), tab: 0, brush: Color32::from_rgb(255, 0, 80), sel: None, dirty: false, confirm: false, fx: Default::default() };
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([960.0, 780.0]), ..Default::default() };
    eframe::run_native("Aula F75 BetterDrivers", options, Box::new(move |cc| {
        extras::theme(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        thread::spawn(move || worker(job_rx, event_tx, ctx));
        Ok(Box::new(app))
    }))
}
