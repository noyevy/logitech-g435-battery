//! Notification-area icon via `tray-icon`, driven by a plain Win32 message loop.

use crate::language::Language;
use crate::{Status, autostart, combo_labels, icon_windows, poll_loop};
use std::sync::mpsc;
use std::time::Duration;
use std::{mem, ptr, thread};
use tray_icon::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, TrayIconBuilder};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetSystemMetrics, MB_ICONWARNING, MB_OK, MSG, MessageBoxW,
    SM_CXSMICON, SetTimer, TranslateMessage,
};

fn make_icon(percent: Option<u8>) -> Icon {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as usize;
    Icon::from_rgba(
        icon_windows::render(size, percent),
        size as u32,
        size as u32,
    )
    .expect("valid icon size")
}

pub fn run(interval: Duration, mut language: Language) {
    let (refresh_tx, refresh_rx) = mpsc::channel();
    let (status_tx, status_rx) = mpsc::channel::<Status>();
    thread::spawn(move || {
        poll_loop(refresh_rx, interval, |s| {
            let _ = status_tx.send(s);
        })
    });

    let mut status = Status::Pending;
    let info = MenuItem::new(status.text(language), false, None);
    let refresh = MenuItem::new("", true, None);
    let startup = CheckMenuItem::new("", true, autostart::is_enabled(), None);
    let quit = MenuItem::new("", true, None);
    let combos: Vec<MenuItem> = combo_labels(language)
        .map(|label| MenuItem::new(label, false, None))
        .collect();
    let combo_refs: Vec<&dyn IsMenuItem> = combos.iter().map(|i| i as &dyn IsMenuItem).collect();
    let combos_menu = Submenu::with_items("", true, &combo_refs).expect("menu");
    let russian = CheckMenuItem::new("Русский", true, false, None);
    let english = CheckMenuItem::new("English", true, false, None);
    let language_menu = Submenu::with_items("", true, &[&russian, &english]).expect("menu");
    let translate_menu = |language: Language| {
        refresh.set_text(language.text("Обновить заряд", "Refresh battery"));
        startup.set_text(language.text("Запускать вместе с Windows", "Start with Windows"));
        quit.set_text(language.text("Выход", "Exit"));
        combos_menu.set_text(language.text("Кнопки наушников", "Headset controls"));
        language_menu.set_text(language.text("Язык", "Language"));
        russian.set_checked(language == Language::Russian);
        english.set_checked(language == Language::English);
        for (item, label) in combos.iter().zip(combo_labels(language)) {
            item.set_text(label);
        }
    };
    translate_menu(language);
    let menu = Menu::new();
    menu.append_items(&[
        &info,
        &PredefinedMenuItem::separator(),
        &combos_menu,
        &PredefinedMenuItem::separator(),
        &refresh,
        &startup,
        &language_menu,
        &PredefinedMenuItem::separator(),
        &quit,
    ])
    .expect("menu");

    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(status.text(language))
        .with_icon(make_icon(None))
        .build()
    {
        Ok(t) => t,
        Err(e) => crate::fail(&format!(
            "{}: {e}",
            language.text(
                "не удалось создать значок в трее",
                "could not create tray icon"
            )
        )),
    };
    let translate_status = |status: &Status, language: Language| {
        let text = status.text(language);
        info.set_text(&text);
        let _ = tray.set_tooltip(Some(text));
    };

    // A thread timer wakes the loop regularly to pick up poller and menu events.
    unsafe { SetTimer(ptr::null_mut(), 0, 250, None) };
    let mut msg: MSG = unsafe { mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        while let Ok(updated) = status_rx.try_recv() {
            status = updated;
            let _ = tray.set_icon(Some(make_icon(status.percent())));
            translate_status(&status, language);
        }

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *refresh.id() {
                let _ = refresh_tx.send(());
            } else if event.id == *startup.id() {
                if autostart::set_enabled(startup.is_checked()).is_err() {
                    startup.set_checked(autostart::is_enabled());
                }
            } else if event.id == *russian.id() || event.id == *english.id() {
                let selected = if event.id == *russian.id() {
                    Language::Russian
                } else {
                    Language::English
                };
                translate_menu(selected);
                if language != selected {
                    language = selected;
                    translate_status(&status, language);
                }
                if let Err(error) = language.save() {
                    let text: Vec<u16> = format!(
                        "{}\n{error}",
                        language.text(
                            "Не удалось сохранить язык для следующего запуска.",
                            "Could not save the language for the next launch.",
                        ),
                    )
                    .encode_utf16()
                    .chain(Some(0))
                    .collect();
                    let caption: Vec<u16> = "G435 Tray".encode_utf16().chain(Some(0)).collect();
                    unsafe {
                        MessageBoxW(
                            ptr::null_mut(),
                            text.as_ptr(),
                            caption.as_ptr(),
                            MB_OK | MB_ICONWARNING,
                        )
                    };
                }
            } else if event.id == *quit.id() {
                return;
            }
        }
    }
}
