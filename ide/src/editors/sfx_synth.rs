use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{Color32, Pos2, Sense, Stroke, Ui, Vec2};

use crate::theme;

pub const SAMPLE_RATE: u32 = 44_100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    Square,
    Saw,
    Triangle,
    Sine,
    Noise,
}

impl Waveform {
    pub const ALL: &'static [Waveform] = &[
        Waveform::Square,
        Waveform::Saw,
        Waveform::Triangle,
        Waveform::Sine,
        Waveform::Noise,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Waveform::Square => "Square",
            Waveform::Saw => "Saw",
            Waveform::Triangle => "Triangle",
            Waveform::Sine => "Sine",
            Waveform::Noise => "Noise",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxPreset {
    Laser,
    Jump,
    Coin,
    Explosion,
    Powerup,
    Hit,
    Blip,
}

impl SfxPreset {
    pub const ALL: &'static [SfxPreset] = &[
        SfxPreset::Laser,
        SfxPreset::Jump,
        SfxPreset::Coin,
        SfxPreset::Explosion,
        SfxPreset::Powerup,
        SfxPreset::Hit,
        SfxPreset::Blip,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            SfxPreset::Laser => "Laser",
            SfxPreset::Jump => "Jump",
            SfxPreset::Coin => "Coin",
            SfxPreset::Explosion => "Explosion",
            SfxPreset::Powerup => "Powerup",
            SfxPreset::Hit => "Hit",
            SfxPreset::Blip => "Blip",
        }
    }

    pub fn default_filename(&self) -> &'static str {
        match self {
            SfxPreset::Laser => "laser",
            SfxPreset::Jump => "jump",
            SfxPreset::Coin => "coin",
            SfxPreset::Explosion => "explosion",
            SfxPreset::Powerup => "powerup",
            SfxPreset::Hit => "hit",
            SfxPreset::Blip => "blip",
        }
    }

    pub fn params(&self) -> SfxParams {
        match self {
            SfxPreset::Laser => SfxParams {
                waveform: Waveform::Square,
                base_freq: 920.0,
                pitch_slide: -1550.0,
                attack: 0.005,
                sustain: 0.04,
                decay: 0.14,
                duty_cycle: 0.35,
                vibrato_depth: 0.0,
                vibrato_speed: 0.0,
                volume: 0.65,
            },
            SfxPreset::Jump => SfxParams {
                waveform: Waveform::Square,
                base_freq: 260.0,
                pitch_slide: 780.0,
                attack: 0.005,
                sustain: 0.08,
                decay: 0.14,
                duty_cycle: 0.5,
                vibrato_depth: 0.0,
                vibrato_speed: 0.0,
                volume: 0.65,
            },
            SfxPreset::Coin => SfxParams {
                waveform: Waveform::Square,
                base_freq: 980.0,
                pitch_slide: 460.0,
                attack: 0.003,
                sustain: 0.06,
                decay: 0.22,
                duty_cycle: 0.5,
                vibrato_depth: 12.0,
                vibrato_speed: 18.0,
                volume: 0.6,
            },
            SfxPreset::Explosion => SfxParams {
                waveform: Waveform::Noise,
                base_freq: 190.0,
                pitch_slide: -170.0,
                attack: 0.005,
                sustain: 0.10,
                decay: 0.50,
                duty_cycle: 0.5,
                vibrato_depth: 0.0,
                vibrato_speed: 0.0,
                volume: 0.8,
            },
            SfxPreset::Powerup => SfxParams {
                waveform: Waveform::Triangle,
                base_freq: 380.0,
                pitch_slide: 980.0,
                attack: 0.01,
                sustain: 0.12,
                decay: 0.28,
                duty_cycle: 0.5,
                vibrato_depth: 40.0,
                vibrato_speed: 16.0,
                volume: 0.7,
            },
            SfxPreset::Hit => SfxParams {
                waveform: Waveform::Saw,
                base_freq: 240.0,
                pitch_slide: -950.0,
                attack: 0.002,
                sustain: 0.02,
                decay: 0.12,
                duty_cycle: 0.5,
                vibrato_depth: 0.0,
                vibrato_speed: 0.0,
                volume: 0.75,
            },
            SfxPreset::Blip => SfxParams {
                waveform: Waveform::Sine,
                base_freq: 660.0,
                pitch_slide: 0.0,
                attack: 0.004,
                sustain: 0.03,
                decay: 0.06,
                duty_cycle: 0.5,
                vibrato_depth: 0.0,
                vibrato_speed: 0.0,
                volume: 0.6,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SfxParams {
    pub waveform: Waveform,
    pub base_freq: f32,
    pub pitch_slide: f32,
    pub attack: f32,
    pub sustain: f32,
    pub decay: f32,
    pub duty_cycle: f32,
    pub vibrato_depth: f32,
    pub vibrato_speed: f32,
    pub volume: f32,
}

impl Default for SfxParams {
    fn default() -> Self {
        SfxPreset::Laser.params()
    }
}

impl SfxParams {
    pub fn total_duration(&self) -> f32 {
        (self.attack.max(0.0) + self.sustain.max(0.0) + self.decay.max(0.01)).clamp(0.02, 2.5)
    }

    pub fn randomize(&mut self, rng: &mut XorShift64) {
        let wf_idx = (rng.next_u64() as usize) % Waveform::ALL.len();
        self.waveform = Waveform::ALL[wf_idx];
        self.base_freq = rng.range_f32(120.0, 1400.0);
        self.pitch_slide = rng.range_f32(-1400.0, 1200.0);
        self.attack = rng.range_f32(0.0, 0.04);
        self.sustain = rng.range_f32(0.02, 0.18);
        self.decay = rng.range_f32(0.08, 0.48);
        self.duty_cycle = rng.range_f32(0.15, 0.85);
        self.vibrato_depth = if rng.next_f32() < 0.4 {
            rng.range_f32(10.0, 75.0)
        } else {
            0.0
        };
        self.vibrato_speed = if self.vibrato_depth > 0.0 {
            rng.range_f32(6.0, 22.0)
        } else {
            0.0
        };
        self.volume = 0.7;
    }
}

pub struct XorShift64(u64);

impl XorShift64 {
    pub fn from_time() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(if seed == 0 { 0xCAFE_BABE_1234_5678 } else { seed })
    }

    pub fn from_seed(seed: u64) -> Self {
        Self(if seed == 0 { 1 } else { seed })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

/// Synthesizes 16-bit mono PCM samples at 44100 Hz in pure Rust.
pub fn synthesize_pcm(params: &SfxParams) -> Vec<i16> {
    let duration = params.total_duration();
    let total_samples = ((duration * SAMPLE_RATE as f32).round() as usize).max(1);
    let mut out = Vec::with_capacity(total_samples);

    let attack_s = params.attack.max(0.0);
    let sustain_s = params.sustain.max(0.0);
    let decay_s = params.decay.max(0.01);
    let duty = params.duty_cycle.clamp(0.05, 0.95);
    let vol = params.volume.clamp(0.0, 1.0);

    let mut phase = 0.0_f32;
    let mut noise_rng = XorShift64::from_seed(0xD1A7_5F01);
    let mut held_noise = 0.0_f32;
    let mut noise_accum = 0.0_f32;

    for i in 0..total_samples {
        let t = i as f32 / SAMPLE_RATE as f32;

        // Envelope (Attack -> Sustain -> Decay)
        let env = if t < attack_s && attack_s > 0.0 {
            t / attack_s
        } else if t < attack_s + sustain_s {
            1.0
        } else {
            let decay_t = (t - attack_s - sustain_s) / decay_s;
            (1.0 - decay_t).clamp(0.0, 1.0)
        };

        // Pitch with slide + optional vibrato
        let vib = if params.vibrato_depth > 0.0 && params.vibrato_speed > 0.0 {
            (TAU * params.vibrato_speed * t).sin() * params.vibrato_depth
        } else {
            0.0
        };
        let freq = (params.base_freq + params.pitch_slide * t + vib).clamp(20.0, 14_000.0);
        let phase_step = freq / SAMPLE_RATE as f32;
        phase = (phase + phase_step) % 1.0;

        let raw = match params.waveform {
            Waveform::Square => {
                if phase < duty {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Saw => 2.0 * phase - 1.0,
            Waveform::Triangle => {
                if phase < 0.25 {
                    4.0 * phase
                } else if phase < 0.75 {
                    2.0 - 4.0 * phase
                } else {
                    4.0 * phase - 4.0
                }
            }
            Waveform::Sine => (TAU * phase).sin(),
            Waveform::Noise => {
                // Sample-and-hold stepped retro noise driven by frequency
                noise_accum += phase_step * 16.0;
                if noise_accum >= 1.0 {
                    noise_accum -= noise_accum.floor();
                    held_noise = noise_rng.next_f32() * 2.0 - 1.0;
                }
                held_noise
            }
        };

        let sample = (raw * env * vol).clamp(-1.0, 1.0);
        out.push((sample * i16::MAX as f32) as i16);
    }

    out
}

/// Encodes 16-bit mono PCM samples into a standard RIFF/WAVE byte buffer.
pub fn encode_wav_16bit_mono(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_chunk_size = 36 + data_bytes;
    let byte_rate = sample_rate * 2;
    let block_align: u16 = 2;
    let bits_per_sample: u16 = 16;

    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt chunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat = 1 (PCM)
    buf.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1 (mono)
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());

    // data chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

fn compute_waveform_peaks(samples: &[i16], buckets: usize) -> Vec<f32> {
    if samples.is_empty() || buckets == 0 {
        return vec![0.0; buckets];
    }
    let step = (samples.len() / buckets).max(1);
    (0..buckets)
        .map(|b| {
            let start = b * step;
            let end = ((b + 1) * step).min(samples.len());
            let mut peak = 0.0_f32;
            for &s in &samples[start..end] {
                peak = peak.max((s as f32 / 32768.0).abs());
            }
            peak
        })
        .collect()
}

pub enum SfxSynthAction {
    None,
    Saved(PathBuf),
}

pub struct SfxSynthEditor {
    pub params: SfxParams,
    pub filename: String,
    pub status_msg: String,
    samples: Vec<i16>,
    waveform_peaks: Vec<f32>,
    pcm_dirty: bool,
    rng: XorShift64,
    player: Option<Child>,
}

impl SfxSynthEditor {
    pub fn new() -> Self {
        let params = SfxPreset::Laser.params();
        let samples = synthesize_pcm(&params);
        let waveform_peaks = compute_waveform_peaks(&samples, 180);
        Self {
            params,
            filename: "laser".to_string(),
            status_msg: "Ready — click Preview or pick a retro preset".to_string(),
            samples,
            waveform_peaks,
            pcm_dirty: false,
            rng: XorShift64::from_time(),
            player: None,
        }
    }

    fn refresh_pcm(&mut self) {
        if self.pcm_dirty {
            self.samples = synthesize_pcm(&self.params);
            self.waveform_peaks = compute_waveform_peaks(&self.samples, 180);
            self.pcm_dirty = false;
        }
    }

    fn is_playing(&mut self) -> bool {
        if let Some(child) = self.player.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    self.player = None;
                    false
                }
                Ok(None) => true,
            }
        } else {
            false
        }
    }

    pub fn stop_preview(&mut self) {
        if let Some(mut child) = self.player.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn play_preview(&mut self) {
        self.refresh_pcm();
        self.stop_preview();

        let wav = encode_wav_16bit_mono(&self.samples, SAMPLE_RATE);
        let tmp_path = std::env::temp_dir().join("divyr_sfx_preview.wav");
        if let Err(e) = std::fs::write(&tmp_path, wav) {
            self.status_msg = format!("Failed to write preview WAV: {e}");
            return;
        }

        let candidates: &[(&str, &[&str])] = &[
            ("paplay", &[]),
            ("aplay", &["-q"]),
            ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ];
        for (cmd, args) in candidates {
            let mut c = Command::new(cmd);
            c.args(*args)
                .arg(&tmp_path)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Ok(child) = c.spawn() {
                self.player = Some(child);
                self.status_msg = format!("Playing preview via {cmd}");
                return;
            }
        }
        self.status_msg = "No system audio player (paplay/aplay/ffplay) found".to_string();
    }

    pub fn save_wav(&mut self, project_dir: Option<&Path>) -> Result<PathBuf, String> {
        self.refresh_pcm();
        let raw_name = self.filename.trim();
        if raw_name.is_empty() {
            return Err("Filename cannot be empty".to_string());
        }
        let file_name = if raw_name.to_lowercase().ends_with(".wav") {
            raw_name.to_string()
        } else {
            format!("{raw_name}.wav")
        };

        let base_dir = project_dir
            .map(|p| p.join("assets").join("sfx"))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        std::fs::create_dir_all(&base_dir)
            .map_err(|e| format!("Failed to create {}: {e}", base_dir.display()))?;

        let out_path = base_dir.join(file_name);
        let wav = encode_wav_16bit_mono(&self.samples, SAMPLE_RATE);
        std::fs::write(&out_path, wav)
            .map_err(|e| format!("Failed to save {}: {e}", out_path.display()))?;
        self.status_msg = format!("Saved {}", out_path.display());
        Ok(out_path)
    }

    pub fn ui(&mut self, ui: &mut Ui, project_dir: Option<&Path>) -> SfxSynthAction {
        let mut action = SfxSynthAction::None;
        let playing = self.is_playing();
        self.refresh_pcm();

        // Top toolbar: Presets + Randomize + Preview / Save
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("SFX SYNTH")
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    theme::badge(ui, "44.1kHz 16-bit PCM", theme::INFO);
                    ui.separator();

                    for &preset in SfxPreset::ALL {
                        if ui.button(preset.label()).clicked() {
                            self.params = preset.params();
                            self.filename = preset.default_filename().to_string();
                            self.pcm_dirty = true;
                            self.play_preview();
                        }
                    }

                    ui.separator();
                    if theme::subtle_pill_button(ui, "🎲 Randomize", theme::PURPLE).clicked() {
                        self.params.randomize(&mut self.rng);
                        self.filename = "sfx_random".to_string();
                        self.pcm_dirty = true;
                        self.play_preview();
                    }
                });
            });

        egui::ScrollArea::vertical()
            .id_salt("sfx_synth_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin::same(14.0))
                    .show(ui, |ui| {
                        // Live Waveform Visualization Card
                        theme::card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Live Waveform")
                                        .strong()
                                        .color(theme::TEXT_PRIMARY),
                                );
                                theme::badge(
                                    ui,
                                    &format!("{:.2}s", self.params.total_duration()),
                                    theme::ACCENT_HOVER,
                                );
                                theme::badge(
                                    ui,
                                    &format!("{} samples", self.samples.len()),
                                    theme::TEXT_SECONDARY,
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if !playing {
                                        if theme::pill_button(ui, "▶ Preview", theme::SUCCESS, Color32::BLACK)
                                            .clicked()
                                        {
                                            self.play_preview();
                                        }
                                    } else if theme::pill_button(ui, "■ Stop", theme::DANGER, Color32::WHITE)
                                        .clicked()
                                    {
                                        self.stop_preview();
                                    }
                                });
                            });
                            ui.add_space(6.0);

                            let desired = Vec2::new(ui.available_width().max(240.0), 120.0);
                            let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
                            let painter = ui.painter_at(rect);
                            painter.rect(rect, 6.0, theme::BG_BASE, Stroke::new(1.0_f32, theme::BORDER));

                            let mid_y = rect.center().y;
                            painter.line_segment(
                                [Pos2::new(rect.left() + 8.0, mid_y), Pos2::new(rect.right() - 8.0, mid_y)],
                                Stroke::new(1.0_f32, theme::BORDER),
                            );

                            let bars = self.waveform_peaks.len().max(1);
                            let usable_w = (rect.width() - 16.0).max(1.0);
                            let step = usable_w / bars as f32;
                            let half_h = (rect.height() * 0.42).max(4.0);
                            let bar_col = if playing { theme::SUCCESS } else { theme::INFO };
                            for (i, &amp) in self.waveform_peaks.iter().enumerate() {
                                let x = rect.left() + 8.0 + (i as f32 + 0.5) * step;
                                let h = (amp * half_h).max(1.5);
                                painter.line_segment(
                                    [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                                    Stroke::new((step * 0.65).clamp(1.5, 4.0), bar_col),
                                );
                            }
                        });

                        ui.add_space(10.0);

                        // Parameters Grid
                        let mut changed = false;
                        theme::card_frame().show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Synthesizer Parameters")
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(6.0);

                            // Waveform selector pills
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("Waveform:").color(theme::TEXT_SECONDARY));
                                for &wf in Waveform::ALL {
                                    if ui
                                        .selectable_label(self.params.waveform == wf, wf.label())
                                        .clicked()
                                    {
                                        self.params.waveform = wf;
                                        changed = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);

                            egui::Grid::new("sfx_params_grid")
                                .num_columns(2)
                                .spacing([16.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("Base Frequency (Hz):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.base_freq, 60.0..=2400.0).max_decimals(0))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Pitch Slide (Hz/s):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.pitch_slide, -2400.0..=2400.0).max_decimals(0))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Attack (s):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.attack, 0.0..=0.4).max_decimals(3))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Sustain (s):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.sustain, 0.0..=0.6).max_decimals(3))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Decay (s):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.decay, 0.02..=1.2).max_decimals(3))
                                        .changed();
                                    ui.end_row();

                                    if self.params.waveform == Waveform::Square {
                                        ui.label("Duty Cycle:");
                                        changed |= ui
                                            .add(egui::Slider::new(&mut self.params.duty_cycle, 0.1..=0.9).max_decimals(2))
                                            .changed();
                                        ui.end_row();
                                    }

                                    ui.label("Vibrato Depth (Hz):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.vibrato_depth, 0.0..=150.0).max_decimals(0))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Vibrato Speed (Hz):");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.vibrato_speed, 0.0..=30.0).max_decimals(1))
                                        .changed();
                                    ui.end_row();

                                    ui.label("Volume:");
                                    changed |= ui
                                        .add(egui::Slider::new(&mut self.params.volume, 0.05..=1.0).max_decimals(2))
                                        .changed();
                                    ui.end_row();
                                });
                        });

                        if changed {
                            self.pcm_dirty = true;
                        }

                        ui.add_space(10.0);

                        // Save to Project assets/sfx/ Card
                        theme::card_frame().show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("Filename:").color(theme::TEXT_SECONDARY));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.filename)
                                        .desired_width(180.0)
                                        .hint_text("laser"),
                                );
                                ui.label(egui::RichText::new(".wav").color(theme::TEXT_MUTED).monospace());

                                if theme::pill_button(ui, "💾 Save .wav", theme::ACCENT, Color32::WHITE)
                                    .clicked()
                                {
                                    match self.save_wav(project_dir) {
                                        Ok(path) => action = SfxSynthAction::Saved(path),
                                        Err(e) => self.status_msg = e,
                                    }
                                }
                            });
                            if let Some(proj) = project_dir {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Target folder: {}",
                                        proj.join("assets").join("sfx").display()
                                    ))
                                    .color(theme::TEXT_MUTED)
                                    .size(11.5),
                                );
                            }
                            if !self.status_msg.is_empty() {
                                ui.label(
                                    egui::RichText::new(&self.status_msg)
                                        .color(theme::TEXT_SECONDARY)
                                        .size(11.5),
                                );
                            }
                        });
                    });
            });

        action
    }
}

impl Drop for SfxSynthEditor {
    fn drop(&mut self) {
        self.stop_preview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_presets_generate_valid_wav() {
        for &preset in SfxPreset::ALL {
            let params = preset.params();
            let pcm = synthesize_pcm(&params);
            assert!(
                pcm.len() >= 1000,
                "preset {:?} produced too few samples: {}",
                preset,
                pcm.len()
            );
            assert!(
                pcm.iter().any(|&s| s != 0),
                "preset {:?} produced silence",
                preset
            );

            let wav = encode_wav_16bit_mono(&pcm, SAMPLE_RATE);
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            assert_eq!(wav.len(), 44 + pcm.len() * 2);

            let audio_fmt = u16::from_le_bytes([wav[20], wav[21]]);
            let channels = u16::from_le_bytes([wav[22], wav[23]]);
            let sr = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
            let bps = u16::from_le_bytes([wav[34], wav[35]]);
            assert_eq!(audio_fmt, 1);
            assert_eq!(channels, 1);
            assert_eq!(sr, SAMPLE_RATE);
            assert_eq!(bps, 16);
        }
    }

    #[test]
    fn test_randomize_produces_synthesizable_params() {
        let mut params = SfxParams::default();
        let mut rng = XorShift64::from_seed(42);
        params.randomize(&mut rng);
        let pcm = synthesize_pcm(&params);
        assert!(!pcm.is_empty());
        assert!(pcm.iter().any(|&s| s != 0));
    }
}
