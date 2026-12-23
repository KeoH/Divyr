use std::path::PathBuf;

use egui::{Color32, ScrollArea, Stroke, Ui};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Stdout,
    Stderr,
    System,
    Debug,
}

#[derive(Debug, Clone)]
pub struct ConsoleEntry {
    pub level: LogLevel,
    pub text: String,
    pub location: Option<(PathBuf, usize)>,
}

pub enum ConsoleAction {
    None,
    JumpToLocation(PathBuf, usize),
}

pub struct ConsolePanel {
    pub entries: Vec<ConsoleEntry>,
    pub filter: String,
    pub show_stdout: bool,
    pub show_stderr: bool,
    pub show_system: bool,
}

impl Default for ConsolePanel {
    fn default() -> Self {
        Self {
            entries: vec![ConsoleEntry {
                level: LogLevel::System,
                text: "Divyr Studio console ready. Press Play or Debug to run your project.".into(),
                location: None,
            }],
            filter: String::new(),
            show_stdout: true,
            show_stderr: true,
            show_system: true,
        }
    }
}

impl ConsolePanel {
    pub fn push(&mut self, level: LogLevel, text: impl Into<String>) {
        let text = text.into();
        let location = parse_python_traceback_location(&text);
        self.entries.push(ConsoleEntry {
            level,
            text,
            location,
        });
        if self.entries.len() > 2000 {
            self.entries.drain(0..400);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn ui(&mut self, ui: &mut Ui) -> ConsoleAction {
        let mut action = ConsoleAction::None;

        // Top filter bar
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(8.0, 5.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Filter:").color(theme::TEXT_SECONDARY).size(12.0));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter)
                            .desired_width(180.0)
                            .hint_text("Search output..."),
                    );
                    ui.separator();
                    ui.checkbox(&mut self.show_stdout, "stdout");
                    ui.checkbox(&mut self.show_stderr, "stderr");
                    ui.checkbox(&mut self.show_system, "system");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.clear();
                        }
                        ui.label(
                            egui::RichText::new(format!("{} lines", self.entries.len()))
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                    });
                });
            });

        // Log stream
        let filter_lc = self.filter.to_lowercase();
        egui::Frame::none()
            .fill(theme::BG_BASE)
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("console_scroll")
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &self.entries {
                            let visible = match entry.level {
                                LogLevel::Stdout => self.show_stdout,
                                LogLevel::Stderr => self.show_stderr,
                                LogLevel::System | LogLevel::Debug => self.show_system,
                            };
                            if !visible {
                                continue;
                            }
                            if !filter_lc.is_empty() && !entry.text.to_lowercase().contains(&filter_lc) {
                                continue;
                            }

                            let color = match entry.level {
                                LogLevel::Stdout => theme::TEXT_PRIMARY,
                                LogLevel::Stderr => theme::DANGER,
                                LogLevel::System => theme::INFO,
                                LogLevel::Debug => theme::PURPLE,
                            };

                            if let Some((path, line)) = &entry.location {
                                ui.horizontal_wrapped(|ui| {
                                    let link = egui::RichText::new(&entry.text)
                                        .monospace()
                                        .size(12.0)
                                        .color(theme::WARNING)
                                        .underline();
                                    let resp = ui
                                        .add(egui::Label::new(link).sense(egui::Sense::click()))
                                        .on_hover_text(format!("Jump to {}:{}", path.display(), line));
                                    if resp.clicked() {
                                        action = ConsoleAction::JumpToLocation(path.clone(), *line);
                                    }
                                });
                            } else {
                                ui.label(
                                    egui::RichText::new(&entry.text)
                                        .monospace()
                                        .size(12.0)
                                        .color(color),
                                );
                            }
                        }
                        // Ensure remaining space fills cleanly
                        if self.entries.is_empty() {
                            ui.label(
                                egui::RichText::new("(console empty)")
                                    .color(Color32::from_rgb(0x4B, 0x55, 0x63))
                                    .italics(),
                            );
                        }
                    });
            });

        action
    }
}

/// Parses standard Python traceback lines like:
/// `  File "/home/user/game/main.py", line 42, in update`
pub fn parse_python_traceback_location(line: &str) -> Option<(PathBuf, usize)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("File \"")?;
    let quote_end = rest.find('"')?;
    let file_path = &rest[..quote_end];
    let after_quote = &rest[quote_end + 1..];
    let line_marker = after_quote.find("line ")?;
    let num_part = &after_quote[line_marker + 5..];
    let digits: String = num_part.chars().take_while(|c| c.is_ascii_digit()).collect();
    let line_no = digits.parse::<usize>().ok()?;
    if file_path.is_empty() || line_no == 0 {
        return None;
    }
    Some((PathBuf::from(file_path), line_no))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_python_traceback_location() {
        let line = r#"  File "/workspace/divyr/examples/shmup_demo/main.py", line 87, in main"#;
        let parsed = parse_python_traceback_location(line).expect("should parse traceback");
        assert_eq!(
            parsed.0,
            PathBuf::from("/workspace/divyr/examples/shmup_demo/main.py")
        );
        assert_eq!(parsed.1, 87);

        assert_eq!(parse_python_traceback_location("ZeroDivisionError: division by zero"), None);
        assert_eq!(parse_python_traceback_location("  File \"main.py\", line 12"), Some((PathBuf::from("main.py"), 12)));
    }
}
