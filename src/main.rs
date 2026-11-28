#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod audio;
mod autostart;
mod device;
#[cfg(target_os = "linux")]
mod icon;
#[cfg(windows)]
mod icon_windows;
mod language;
mod protocol;
#[cfg(target_os = "linux")]
mod tray_linux;
#[cfg(windows)]
mod tray_windows;

use device::{Reader, Reading};
use language::Language;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// While something is wrong (dongle unplugged, headset off) retry sooner.
const ERROR_RETRY: Duration = Duration::from_secs(60);
/// While audio is playing, check again for silence this often...
const BUSY_RECHECK: Duration = Duration::from_secs(30);
/// ...but read anyway once a scheduled read is this late.
const MAX_DEFER: Duration = Duration::from_secs(30 * 60);

#[derive(Debug)]
pub enum Status {
    Pending,
    Ok(Reading),
    Err(device::Error),
}

impl Status {
    pub fn percent(&self) -> Option<u8> {
        match self {
            Status::Ok(r) => Some(r.percent),
            _ => None,
        }
    }

    pub fn text(&self, language: Language) -> String {
        match self {
            Status::Pending => language
                .text("G435: считывание заряда…", "G435: reading battery…")
                .into(),
            Status::Ok(r) => format!(
                "G435: {}% ({} {})",
                r.percent,
                r.millivolts,
                language.text("мВ", "mV")
            ),
            Status::Err(e) => format!("G435: {}", e.text(language)),
        }
    }
}

/// Reads the battery every `interval` (or when something arrives on
/// `refresh`) and reports each result. Scheduled reads wait until the headset
/// is silent, up to `MAX_DEFER`; manual ones happen right away.
/// Returns when `refresh` is closed.
pub fn poll_loop(refresh: Receiver<()>, interval: Duration, on_update: impl Fn(Status)) {
    let mut reader = Reader::new();
    let mut due = Instant::now();
    // The first read happens right away: games and browsers keep the stream
    // open even when silent, and the icon would otherwise stay empty.
    let mut manual = true;
    loop {
        let wait = if !manual && due.elapsed() < MAX_DEFER && audio::headset_busy() {
            device::debug(|| "Воспроизводится звук, чтение отложено".into());
            BUSY_RECHECK
        } else {
            let status = match reader.read_battery() {
                Ok(r) => Status::Ok(r),
                Err(e) => Status::Err(e),
            };
            let wait = if matches!(status, Status::Ok(_)) {
                interval
            } else {
                ERROR_RETRY.min(interval)
            };
            on_update(status);
            due = Instant::now() + wait;
            wait
        };
        manual = match refresh.recv_timeout(wait) {
            Ok(()) => {
                while refresh.try_recv().is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

/// Headset-side functions from the G435 quick start guide. They are handled
/// inside the headset and send nothing over USB, so the tray can only list them.
const BUTTON_COMBOS: &[(&str, &str)] = &[
    (
        "Включить или выключить микрофон: коротко нажмите Mute",
        "Toggle microphone: press Mute briefly",
    ),
    (
        "Прослушивание своего голоса: дважды нажмите Mute",
        "Toggle sidetone: double-press Mute",
    ),
    (
        "Громкость своего голоса: Mute + Volume +/−",
        "Sidetone level: Mute + Volume +/−",
    ),
    (
        "Предел громкости 100 дБ: удерживайте Mute и Volume + 3 с",
        "100 dB volume limit: hold Mute and Volume + for 3 s",
    ),
    (
        "Предел громкости 85 дБ: удерживайте Mute и Volume − 3 с",
        "85 dB volume limit: hold Mute and Volume − for 3 s",
    ),
    (
        "Проверить заряд по светодиоду: коротко нажмите Power",
        "Check battery LED: press Power briefly",
    ),
    (
        "Переключить LIGHTSPEED ↔ Bluetooth: удерживайте Mute 3 с",
        "Switch LIGHTSPEED ↔ Bluetooth: hold Mute for 3 s",
    ),
    (
        "Сопряжение по Bluetooth: удерживайте Power и Mute 3 с",
        "Bluetooth pairing: hold Power and Mute for 3 s",
    ),
    (
        "Включить или выключить наушники: удерживайте Power 1,5 с или 3 с",
        "Power on or off: hold Power for 1.5 s or 3 s",
    ),
];

pub fn combo_labels(language: Language) -> impl Iterator<Item = &'static str> {
    BUTTON_COMBOS
        .iter()
        .map(move |(ru, en)| language.text(ru, en))
}

const USAGE_RU: &str = "\
g435-tray — индикатор заряда Logitech G435 (LIGHTSPEED)

Команда: g435-tray [параметры]
  --once            вывести заряд один раз и завершить работу
  --interval <мин>  интервал между проверками (по умолчанию 15 минут)
  -h, --help        показать справку

С приёмником 0ACB проверка заряда прерывает звук и микрофон примерно на 0,6 с.
В Linux плановая проверка может ждать окончания воспроизведения до 30 минут.

Задайте G435_DEBUG=1 для вывода обмена HID в stderr.";

const USAGE_EN: &str = "\
g435-tray — Logitech G435 (LIGHTSPEED) battery indicator

Usage: g435-tray [options]
  --once            print the battery level once and exit
  --interval <min>  polling interval in minutes (default: 15)
  -h, --help        show this help

With the 0ACB receiver, checking the battery interrupts audio and the microphone for about 0.6 s.
On Linux, scheduled checks can wait for playback to end for up to 30 minutes.

Set G435_DEBUG=1 to print HID traffic to stderr.";

fn main() {
    let language = Language::load();
    let mut once = false;
    let mut interval = Duration::from_secs(15 * 60);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--once" => once = true,
            "--interval" => match args.next().and_then(|v| v.parse::<u64>().ok()) {
                Some(min) if min > 0 => interval = Duration::from_secs(min * 60),
                _ => fail(language.text(
                    "--interval требует целое число минут больше нуля",
                    "--interval requires a whole number of minutes greater than zero",
                )),
            },
            "-h" | "--help" => {
                println!("{}", language.text(USAGE_RU, USAGE_EN));
                return;
            }
            other => fail(&format!(
                "{}: {other}",
                language.text("неизвестный параметр", "unknown option")
            )),
        }
    }

    if once {
        match Reader::new().read_battery() {
            Ok(r) => println!("{}% ({} mV)", r.percent, r.millivolts),
            Err(e) => fail(&e.text(language)),
        }
        return;
    }

    #[cfg(target_os = "linux")]
    tray_linux::run(interval);
    #[cfg(windows)]
    tray_windows::run(interval, language);
}

fn fail(msg: &str) -> ! {
    eprintln!("g435-tray: {msg}");
    std::process::exit(1);
}
