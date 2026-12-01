use std::io::{self, IsTerminal as _};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use console::{Color, style};
use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};

use crate::screenshotter::args::BrowserKind;
use crate::screenshotter::models::{CaseResult, CaseStatus, MismatchSeverity};

const PROGRESS_TEMPLATE: &str =
    "{prefix} {wide_bar} {pos}/{len} [{elapsed_precise}<{eta_precise}] {msg}";
const PROGRESS_CHARS: &str = "\u{2588}\u{2589}\u{258a}\u{258b}\u{258c}\u{258d}\u{258e}\u{258f}  ";

#[derive(Clone)]
pub struct Logger {
    inner: Arc<LoggerInner>,
}

struct LoggerInner {
    is_tty: bool,
    stdout: Mutex<()>,
    stderr: Mutex<()>,
}

pub struct ProgressGroup {
    _multi: Arc<MultiProgress>,
    capture: ProgressBar,
    compare: ProgressBar,
}

impl ProgressGroup {
    pub const fn capture(&self) -> &ProgressBar {
        &self.capture
    }

    pub const fn compare(&self) -> &ProgressBar {
        &self.compare
    }

    pub fn finish_capture(&self) {
        self.capture.finish_and_clear();
    }
}

#[derive(Copy, Clone)]
pub enum WarnLevel {
    Low,
    Medium,
    High,
}

#[derive(Copy, Clone)]
enum LogLevel {
    Info,
    Success,
    Warn(WarnLevel),
    Error,
    Detail,
}

#[derive(Copy, Clone)]
enum LogTarget {
    Stdout,
    Stderr,
}

impl Logger {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(LoggerInner {
                is_tty: io::stdout().is_terminal(),
                stdout: Mutex::new(()),
                stderr: Mutex::new(()),
            }),
        }
    }

    pub fn is_tty(&self) -> bool {
        self.inner.is_tty
    }

    pub fn info<T>(&self, message: T)
    where
        T: Into<String>,
    {
        self.log(None, LogLevel::Info, message.into());
    }

    pub fn success<T>(&self, message: T)
    where
        T: Into<String>,
    {
        self.log(None, LogLevel::Success, message.into());
    }

    pub fn warn<T>(&self, message: T)
    where
        T: Into<String>,
    {
        self.log(None, LogLevel::Warn(WarnLevel::Medium), message.into());
    }

    pub fn known_reference_warning(&self, pb: Option<&ProgressBar>, message: &str) {
        if let Some(pb) = pb {
            pb.inc(1);
        }
        self.warn_with_progress(pb, WarnLevel::Medium, message);
        if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
            println!("{}", github_warning_annotation(message));
        }
    }

    pub fn warn_with_progress<T>(&self, pb: Option<&ProgressBar>, level: WarnLevel, message: T)
    where
        T: Into<String>,
    {
        self.log(pb, LogLevel::Warn(level), message.into());
    }

    pub fn error<T>(&self, message: T)
    where
        T: Into<String>,
    {
        self.log(None, LogLevel::Error, message.into());
    }

    pub fn detail<T>(&self, pb: Option<&ProgressBar>, message: T)
    where
        T: Into<String>,
    {
        self.log(pb, LogLevel::Detail, message.into());
    }

    pub fn blank(&self) {
        let _ = self;
        println!();
    }

    pub fn browser_banner(&self, browser: BrowserKind, total_cases: usize) {
        let text = style(format!("{browser} \u{2022} {total_cases} cases"))
            .cyan()
            .bold();
        self.log(None, LogLevel::Info, text.to_string());
    }

    pub fn progress_group(&self, total: usize, browser: BrowserKind) -> Option<ProgressGroup> {
        if !self.is_tty() {
            return None;
        }

        let draw_target = ProgressDrawTarget::stderr_with_hz(20);
        let multi = Arc::new(MultiProgress::with_draw_target(draw_target));
        let base_style = match ProgressStyle::with_template(PROGRESS_TEMPLATE) {
            Ok(style) => style.progress_chars(PROGRESS_CHARS),
            Err(error) => {
                self.log(
                    None,
                    LogLevel::Error,
                    format!("Failed to configure progress style: {error}"),
                );
                return None;
            }
        };

        let capture = multi.add(ProgressBar::new(total as u64));
        capture.set_style(base_style.clone());
        capture.set_prefix(format!(
            "{} {}",
            style(browser.to_string()).cyan().bold(),
            style("\u{1F3A8}").dim()
        ));
        capture.enable_steady_tick(Duration::from_millis(150));

        let compare = multi.add(ProgressBar::new(total as u64));
        compare.set_style(base_style);
        compare.set_prefix(format!(
            "{} {}",
            style(browser.to_string()).cyan().bold(),
            style("\u{1F50D}").dim()
        ));
        compare.enable_steady_tick(Duration::from_millis(150));

        Some(ProgressGroup {
            _multi: multi,
            capture,
            compare,
        })
    }

    pub fn case_intro(
        &self,
        pb: Option<&ProgressBar>,
        _index: usize,
        _total: usize,
        key: &str,
        _browser: BrowserKind,
    ) {
        let message = key.to_string();
        if let Some(pb) = pb {
            pb.set_message(message);
        } else {
            self.log(None, LogLevel::Detail, message);
        }
    }

    pub fn case_pass(
        &self,
        pb: Option<&ProgressBar>,
        key: &str,
        _browser: BrowserKind,
        duration_ms: Option<f64>,
    ) {
        let timing = duration_ms
            .map(|ms| format!("– {:.1}ms", ms))
            .unwrap_or_default();
        let message = format!("{key} {timing}");
        if let Some(pb) = pb {
            pb.inc(1);
            pb.set_message(self.render_line(LogLevel::Success, message));
        } else {
            self.log(None, LogLevel::Success, message);
        }
    }

    pub fn case_failure(
        &self,
        pb: Option<&ProgressBar>,
        status: CaseStatus,
        key: &str,
        browser: BrowserKind,
        message: String,
    ) {
        let full_message = format!("{key} ({browser}) {:?}: {message}", status);
        let rendered = self.render_line(LogLevel::Error, full_message.clone());
        if let Some(pb) = pb {
            pb.inc(1);
            pb.set_message(rendered.clone());
            pb.println(rendered);
        } else {
            self.log(None, LogLevel::Error, full_message);
        }
    }

    pub fn case_mismatch(
        &self,
        pb: Option<&ProgressBar>,
        key: &str,
        browser: BrowserKind,
        severity: MismatchSeverity,
        message: String,
    ) {
        let warn_level = warn_level_for_mismatch(severity);

        let indicator = match severity {
            MismatchSeverity::Minor => "△",
            MismatchSeverity::Noticeable => "▲",
            MismatchSeverity::Major => "✖",
        };

        if let Some(pb) = pb {
            pb.inc(1);
            let rendered = self.render_line(
                LogLevel::Warn(warn_level),
                format!("{key} ({browser}) {message}"),
            );
            pb.set_message(rendered.clone());
            pb.println(rendered);
            pb.set_message(format!("{indicator} {key} ({browser})"));
        } else {
            self.log(
                None,
                LogLevel::Warn(warn_level),
                format!("{key} ({browser}) mismatch: {message}"),
            );
        }
    }

    pub fn retrying(&self, pb: Option<&ProgressBar>, message: impl Into<String>) {
        let text = message.into();
        if let Some(pb) = pb {
            pb.println(self.render_line(LogLevel::Detail, text.clone()));
        } else {
            self.log(None, LogLevel::Detail, text);
        }
    }

    pub fn finish_progress(&self, pb: Option<ProgressBar>, message: impl Into<String>) {
        if let Some(pb) = pb {
            pb.finish_with_message(message.into());
        }
    }

    fn log(&self, pb: Option<&ProgressBar>, level: LogLevel, message: String) {
        let rendered = self.render_line(level, message);
        let target = log_target(level);

        if let Some(pb) = pb {
            let inner = Arc::clone(&self.inner);
            let rendered_clone = rendered.clone();
            pb.suspend(move || {
                let lock = match target {
                    LogTarget::Stdout => inner.stdout.lock().unwrap(),
                    LogTarget::Stderr => inner.stderr.lock().unwrap(),
                };
                drop(lock);

                match target {
                    LogTarget::Stdout => println!("{rendered_clone}"),
                    LogTarget::Stderr => eprintln!("{rendered_clone}"),
                }
            });
            return;
        }

        let lock = match target {
            LogTarget::Stdout => self.inner.stdout.lock().unwrap(),
            LogTarget::Stderr => self.inner.stderr.lock().unwrap(),
        };
        drop(lock);

        match target {
            LogTarget::Stdout => println!("{rendered}"),
            LogTarget::Stderr => eprintln!("{rendered}"),
        }
    }

    fn render_line(&self, level: LogLevel, message: String) -> String {
        let (icon, styled_msg) = match level {
            LogLevel::Info => (style("•").cyan(), style(message)),
            LogLevel::Success => (style("✔").green().bold(), style(message).green().bold()),
            LogLevel::Warn(warn) => {
                let (color, icon) = match warn {
                    WarnLevel::Low => (Color::Color256(220), "△"),
                    WarnLevel::Medium => (Color::Color256(208), "▲"),
                    WarnLevel::High => (Color::Color256(196), "▲"),
                };
                (style(icon).fg(color).bold(), style(message).fg(color))
            }
            LogLevel::Error => (style("✖").red().bold(), style(message).red()),
            LogLevel::Detail => (style("↻").dim(), style(message).dim()),
        };
        format!("{} {}", icon, styled_msg)
    }
}

fn log_target(level: LogLevel) -> LogTarget {
    match level {
        LogLevel::Warn(_) | LogLevel::Error => LogTarget::Stderr,
        LogLevel::Info | LogLevel::Success | LogLevel::Detail => LogTarget::Stdout,
    }
}

fn github_warning_annotation(message: &str) -> String {
    let escaped = message
        .replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    format!("::warning title=Known upstream MathML divergence::{escaped}")
}

#[cfg(test)]
mod tests {
    use super::{Logger, WarnLevel, github_warning_annotation, summarize_failures};
    use crate::screenshotter::models::{CaseResult, CaseStatus};

    #[test]
    fn github_annotation_escapes_command_data() {
        assert_eq!(
            github_warning_annotation("50%\r\n::error::not a command"),
            "::warning title=Known upstream MathML divergence::50%25%0D%0A::error::not a command"
        );
    }

    #[test]
    fn warnings_do_not_mask_errors_in_mixed_results() {
        let logger = Logger::new();
        let mut results = vec![(
            "LowerAccent".to_owned(),
            CaseResult {
                status: CaseStatus::Warning,
                message: None,
                severity: None,
            },
        )];
        assert!(summarize_failures(&logger, &results).is_none());
        results.push((
            "OtherCase".to_owned(),
            CaseResult {
                status: CaseStatus::Error,
                message: None,
                severity: None,
            },
        ));
        assert!(matches!(
            summarize_failures(&logger, &results),
            Some(WarnLevel::High)
        ));
    }
}

fn warn_level_for_mismatch(severity: MismatchSeverity) -> WarnLevel {
    match severity {
        MismatchSeverity::Minor => WarnLevel::Low,
        MismatchSeverity::Noticeable => WarnLevel::Medium,
        MismatchSeverity::Major => WarnLevel::High,
    }
}

fn max_warn_level(a: WarnLevel, b: WarnLevel) -> WarnLevel {
    match (a, b) {
        (WarnLevel::High, _) | (_, WarnLevel::High) => WarnLevel::High,
        (WarnLevel::Medium, _) | (_, WarnLevel::Medium) => WarnLevel::Medium,
        _ => WarnLevel::Low,
    }
}

pub fn summarize_failures(logger: &Logger, failures: &[(String, CaseResult)]) -> Option<WarnLevel> {
    if failures.is_empty() {
        return None;
    }

    let mut highest: Option<WarnLevel> = None;

    for (_, failure) in failures {
        let level = match failure.status {
            CaseStatus::Error => WarnLevel::High,
            CaseStatus::Mismatch => failure
                .severity
                .map(warn_level_for_mismatch)
                .unwrap_or(WarnLevel::High),
            CaseStatus::Pass | CaseStatus::Warning => continue,
        };

        highest = Some(match highest {
            Some(current) => max_warn_level(current, level),
            None => level,
        });
    }

    if let Some(level) = highest {
        match level {
            WarnLevel::High => logger.error("Failure summary:"),
            other => logger.warn_with_progress(None, other, "Failure summary:"),
        };

        for (name, failure) in failures {
            let message = failure
                .message
                .clone()
                .unwrap_or_else(|| "<no error message>".to_string());
            match failure.status {
                CaseStatus::Error => {
                    logger.error(format!("\"{message}\" for {name}"));
                }
                CaseStatus::Mismatch => {
                    let warn_level = failure
                        .severity
                        .map(warn_level_for_mismatch)
                        .unwrap_or(WarnLevel::High);
                    logger.warn_with_progress(
                        None,
                        warn_level,
                        format!("\"{message}\" for {name}"),
                    );
                }
                CaseStatus::Pass | CaseStatus::Warning => {}
            }
        }

        Some(level)
    } else {
        None
    }
}
