use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use egui::{Color32, Pos2, Sense, Stroke, Ui, Vec2};

use crate::theme;

#[derive(Debug, Clone)]
pub struct AudioMetadata {
    pub format: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub duration_secs: f32,
    pub file_size_bytes: u64,
    pub waveform: Vec<f32>,
}

impl AudioMetadata {
    pub fn inspect(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Failed to read audio: {e}"))?;
        let file_size_bytes = bytes.len() as u64;
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == "wav" && bytes.len() >= 44 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            return Ok(parse_wav(&bytes, file_size_bytes));
        }

        // OGG or generic audio fallback: compute a deterministic visual envelope from bytes
        let format = if ext == "ogg" && bytes.starts_with(b"OggS") {
            "OGG Vorbis".to_string()
        } else {
            ext.to_uppercase()
        };
        let waveform = downsample_bytes_preview(&bytes, 160);
        Ok(Self {
            format,
            sample_rate: 44100,
            channels: 2,
            bits_per_sample: 16,
            duration_secs: 0.0,
            file_size_bytes,
            waveform,
        })
    }
}

fn parse_wav(bytes: &[u8], file_size_bytes: u64) -> AudioMetadata {
    let mut channels = 1u16;
    let mut sample_rate = 44100u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: &[u8] = &[];

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let chunk_start = pos + 8;
        let chunk_end = (chunk_start + size).min(bytes.len());
        if id == b"fmt " && chunk_end - chunk_start >= 16 {
            channels = u16::from_le_bytes([bytes[chunk_start + 2], bytes[chunk_start + 3]]);
            sample_rate = u32::from_le_bytes([
                bytes[chunk_start + 4],
                bytes[chunk_start + 5],
                bytes[chunk_start + 6],
                bytes[chunk_start + 7],
            ]);
            bits_per_sample = u16::from_le_bytes([bytes[chunk_start + 14], bytes[chunk_start + 15]]);
        } else if id == b"data" {
            data_slice = &bytes[chunk_start..chunk_end];
        }
        pos = chunk_end + (size % 2);
    }

    let bytes_per_sample = (bits_per_sample / 8).max(1) as usize;
    let frame_size = bytes_per_sample * channels.max(1) as usize;
    let total_frames = if frame_size > 0 {
        data_slice.len() / frame_size
    } else {
        0
    };
    let duration_secs = if sample_rate > 0 {
        total_frames as f32 / sample_rate as f32
    } else {
        0.0
    };

    let buckets = 180usize;
    let mut waveform = vec![0.0f32; buckets];
    if total_frames > 0 && bits_per_sample == 16 {
        let step = (total_frames / buckets).max(1);
        for (b, slot) in waveform.iter_mut().enumerate() {
            let start_frame = b * step;
            let end_frame = ((b + 1) * step).min(total_frames);
            let mut peak = 0.0f32;
            for f in start_frame..end_frame {
                let off = f * frame_size;
                if off + 2 <= data_slice.len() {
                    let s = i16::from_le_bytes([data_slice[off], data_slice[off + 1]]) as f32 / 32768.0;
                    peak = peak.max(s.abs());
                }
            }
            *slot = peak;
        }
    } else if !data_slice.is_empty() {
        waveform = downsample_bytes_preview(data_slice, buckets);
    }

    AudioMetadata {
        format: "WAV PCM".to_string(),
        sample_rate,
        channels,
        bits_per_sample,
        duration_secs,
        file_size_bytes,
        waveform,
    }
}

fn downsample_bytes_preview(bytes: &[u8], buckets: usize) -> Vec<f32> {
    if bytes.is_empty() || buckets == 0 {
        return vec![0.0; buckets];
    }
    let step = (bytes.len() / buckets).max(1);
    (0..buckets)
        .map(|b| {
            let start = b * step;
            let end = ((b + 1) * step).min(bytes.len());
            let mut peak = 0.0f32;
            for &byte in &bytes[start..end] {
                let v = ((byte as f32) - 128.0).abs() / 128.0;
                peak = peak.max(v);
            }
            peak.clamp(0.05, 1.0)
        })
        .collect()
}

pub struct AudioPreviewer {
    pub path: PathBuf,
    pub meta: Option<AudioMetadata>,
    pub error: Option<String>,
    pub status: String,
    player: Option<Child>,
}

impl AudioPreviewer {
    pub fn open(path: PathBuf) -> Self {
        match AudioMetadata::inspect(&path) {
            Ok(meta) => Self {
                path,
                meta: Some(meta),
                error: None,
                status: "Ready".to_string(),
                player: None,
            },
            Err(err) => Self {
                path,
                meta: None,
                error: Some(err),
                status: "Load error".to_string(),
                player: None,
            },
        }
    }

    pub fn is_playing(&mut self) -> bool {
        if let Some(child) = self.player.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    self.player = None;
                    self.status = "Stopped".to_string();
                    false
                }
                Ok(None) => true,
            }
        } else {
            false
        }
    }

    pub fn play(&mut self) {
        self.stop();
        let candidates: &[(&str, &[&str])] = &[
            ("paplay", &[]),
            ("aplay", &["-q"]),
            ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ];
        for (cmd, args) in candidates {
            let mut c = Command::new(cmd);
            c.args(*args)
                .arg(&self.path)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Ok(child) = c.spawn() {
                self.player = Some(child);
                self.status = format!("Playing via {cmd}");
                return;
            }
        }
        self.status = "No system audio player (paplay/aplay/ffplay) available".to_string();
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.player.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.status = "Stopped".to_string();
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let playing = self.is_playing();

        egui::Frame::none()
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(
                        egui::RichText::new(
                            self.path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Audio"),
                        )
                        .color(theme::TEXT_PRIMARY),
                    );
                    if let Some(meta) = &self.meta {
                        theme::badge(ui, &meta.format, theme::INFO);
                    }
                });

                ui.add_space(10.0);

                if let Some(err) = &self.error {
                    ui.colored_label(theme::DANGER, err);
                    return;
                }

                if let Some(meta) = &self.meta {
                    // Metadata cards
                    theme::card_frame().show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Sample Rate: {} Hz", meta.sample_rate))
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("Channels: {}", meta.channels))
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("Bit Depth: {}-bit", meta.bits_per_sample))
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.separator();
                            if meta.duration_secs > 0.0 {
                                ui.label(
                                    egui::RichText::new(format!("Duration: {:.2}s", meta.duration_secs))
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.separator();
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "Size: {:.1} KB",
                                    meta.file_size_bytes as f32 / 1024.0
                                ))
                                .color(theme::TEXT_SECONDARY),
                            );
                        });
                    });

                    ui.add_space(12.0);

                    // Waveform visualization
                    let desired = Vec2::new(ui.available_width().max(240.0), 150.0);
                    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect(rect, 6.0, theme::BG_BASE, Stroke::new(1.0_f32, theme::BORDER));

                    let mid_y = rect.center().y;
                    painter.line_segment(
                        [Pos2::new(rect.left() + 8.0, mid_y), Pos2::new(rect.right() - 8.0, mid_y)],
                        Stroke::new(1.0_f32, theme::BORDER),
                    );

                    let bars = meta.waveform.len().max(1);
                    let usable_w = (rect.width() - 16.0).max(1.0);
                    let step = usable_w / bars as f32;
                    let half_h = (rect.height() * 0.42).max(4.0);
                    let bar_color = if playing { theme::SUCCESS } else { theme::ACCENT };

                    for (i, &amp) in meta.waveform.iter().enumerate() {
                        let x = rect.left() + 8.0 + (i as f32 + 0.5) * step;
                        let h = (amp * half_h).max(2.0);
                        painter.line_segment(
                            [Pos2::new(x, mid_y - h), Pos2::new(x, mid_y + h)],
                            Stroke::new((step * 0.65).clamp(1.5, 4.0), bar_color),
                        );
                    }

                    ui.add_space(12.0);

                    // Controls
                    ui.horizontal(|ui| {
                        if !playing {
                            if theme::pill_button(ui, "▶ Play", theme::SUCCESS, Color32::BLACK).clicked() {
                                self.play();
                            }
                        } else if theme::pill_button(ui, "■ Stop", theme::DANGER, Color32::WHITE).clicked() {
                            self.stop();
                        }
                        ui.label(egui::RichText::new(&self.status).color(theme::TEXT_SECONDARY));
                    });
                }
            });
    }
}

impl Drop for AudioPreviewer {
    fn drop(&mut self) {
        self.stop();
    }
}
