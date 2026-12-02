use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::thread::JoinHandle;

use tracing::warn;
use tray_icon::Icon;
use tray_icon::MouseButton;
use tray_icon::MouseButtonState;
use tray_icon::TrayIcon;
use tray_icon::TrayIconBuilder;
use tray_icon::TrayIconEvent;
use tray_icon::menu::CheckMenuItem;
use tray_icon::menu::Menu;
use tray_icon::menu::MenuEvent;
use tray_icon::menu::MenuEventHandler;
use tray_icon::menu::MenuItem;
use tray_icon::menu::PredefinedMenuItem;
use tray_icon::menu::Submenu;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::GetMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::MSG;
use windows_sys::Win32::UI::WindowsAndMessaging::PM_NOREMOVE;
use windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
use windows_sys::Win32::UI::WindowsAndMessaging::TranslateMessage;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_APP;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT;
use windows_sys::Win32::UI::WindowsAndMessaging::WM_USER;

use crate::TrayAction;
use crate::TrayMenu;
use crate::TrayStage;
use crate::TrayText;
use crate::Wake;
use crate::menu_text;

// Posted to the tray's thread: a new menu is waiting.
const NEW_MENU: u32 = WM_APP;
// The icon charpaper.rc gives the executable.
const ICON: u16 = 1;

// Windows tells a tray icon about clicks through a hidden window, on the thread that made it,
// and only while that thread waits for messages. So the tray gets a thread that does nothing
// else, as the mouse hook does. Its menu items can't leave that thread either, so the app only
// leaves the next menu with it and nudges it to build that.
pub struct Tray {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
    next: Arc<Mutex<Option<TrayMenu>>>,
    // In a Mutex only so Tray is Sync, which a Bevy resource has to be.
    actions: Mutex<mpsc::Receiver<TrayAction>>,
}

impl Tray {
    pub fn start(menu: TrayMenu, wake: Wake) -> io::Result<Self> {
        let (sender, actions) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let next = Arc::new(Mutex::new(None));
        let shared = next.clone();
        let thread = thread::Builder::new()
            .name("charpaper-tray".into())
            .spawn(move || run(menu, shared, sender, wake, ready_tx))?;
        match ready_rx.recv() {
            Ok(Ok(thread_id)) => {
                Ok(Self { thread_id, thread: Some(thread), next, actions: Mutex::new(actions) })
            }
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(_) => {
                let _ = thread.join();
                Err(io::Error::other("the tray's thread ended before showing the icon"))
            }
        }
    }

    pub fn show(&self, menu: TrayMenu) {
        *self.next.lock().unwrap_or_else(PoisonError::into_inner) = Some(menu);
        // SAFETY: the tray thread publishes its ID after creating a queue, and the message has no pointer payload.
        unsafe { PostThreadMessageW(self.thread_id, NEW_MENU, 0, 0) };
    }

    pub fn actions(&self) -> Vec<TrayAction> {
        self.actions.lock().unwrap_or_else(PoisonError::into_inner).try_iter().collect()
    }
}

// Takes the icon away. A process that ends without this leaves it in the tray until the
// pointer passes over it.
impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: the tray thread created its queue before startup returned; WM_QUIT carries no pointers.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    menu: TrayMenu,
    next: Arc<Mutex<Option<TrayMenu>>>,
    actions: mpsc::Sender<TrayAction>,
    wake: Wake,
    ready: mpsc::Sender<io::Result<u32>>,
) {
    // SAFETY: all zeroes is a valid MSG: a null window and numbers.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // A thread only gets a message queue on its first message call. Made now, so a menu or a
    // quit posted right after start has somewhere to land.
    let no_window = std::ptr::null_mut();
    // SAFETY: msg is writable and a null HWND selects this thread's queue.
    unsafe { PeekMessageW(&mut msg, no_window, WM_USER, WM_USER, PM_NOREMOVE) };

    // A check item ticks or unticks itself when clicked, whether or not the app agrees, so a
    // pick has the menu built again from what the app last said.
    let picked = Arc::new(AtomicBool::new(false));
    listen(actions, wake, picked.clone());

    let tray = Icon::from_resource(ICON, None)
        .map_err(|err| io::Error::other(format!("cannot load the tray icon: {err}")))
        .and_then(|icon| {
            TrayIconBuilder::new()
                .with_icon(icon)
                .with_tooltip(&menu.tooltip)
                .with_menu(Box::new(build(&menu)))
                .with_menu_on_left_click(false)
                .build()
                .map_err(|err| io::Error::other(format!("cannot show the tray icon: {err}")))
        });
    let tray = match tray {
        Ok(tray) => tray,
        Err(err) => {
            let _ = ready.send(Err(err));
            return;
        }
    };
    // SAFETY: the call takes no pointers and returns the ID of the thread holding the tray icon.
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));

    // A message posted while the menu is open can be lost to the menu's own loop, so the next
    // menu waits in `next` and is looked for after every message, not just its own.
    let mut shown = menu;
    loop {
        // SAFETY: msg is writable and receives a message from this thread's queue.
        match unsafe { GetMessageW(&mut msg, no_window, 0, 0) } {
            0 => break,
            -1 => {
                warn!("the tray's message loop failed: {}", io::Error::last_os_error());
                break;
            }
            _ => {}
        }
        if !(msg.hwnd.is_null() && msg.message == NEW_MENU) {
            // SAFETY: GetMessageW initialized msg on the thread that owns the tray window.
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let waiting = next.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(menu) = waiting {
            shown = menu;
            show(&tray, &shown);
        } else if picked.swap(false, Ordering::Relaxed) {
            show(&tray, &shown);
        }
    }
}

// Both handlers are called on this thread, from inside DispatchMessageW. A left click pauses or
// resumes; the right button opens the menu, which the tray does by itself.
fn listen(actions: mpsc::Sender<TrayAction>, wake: Wake, picked: Arc<AtomicBool>) {
    let (clicks, woken) = (actions.clone(), wake.clone());
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = clicks.send(TrayAction::TogglePause);
            woken();
        }
    }));
    let handler: MenuEventHandler = Arc::new(move |event: MenuEvent| {
        picked.store(true, Ordering::Relaxed);
        if let Some(action) = TrayAction::from_id(event.id.as_ref()) {
            let _ = actions.send(action);
            wake();
        }
    });
    MenuEvent::set_event_handler(Some(handler));
}

fn show(tray: &TrayIcon, menu: &TrayMenu) {
    tray.set_menu(Some(Box::new(build(menu))));
    if let Err(err) = tray.set_tooltip(Some(&menu.tooltip)) {
        warn!("cannot change the tray icon's tooltip: {err}");
    }
}

fn build(menu: &TrayMenu) -> Menu {
    let text = &menu.text;
    let pause_text = if menu.paused { &text.resume } else { &text.pause };
    let pause = item(TrayAction::TogglePause, pause_text);
    let mute = CheckMenuItem::with_id(
        TrayAction::ToggleMute.id(),
        menu_text(&text.mute),
        true,
        menu.muted,
        None,
    );
    let characters = characters(&menu.stages, text);
    let folder = item(TrayAction::OpenCharactersFolder, &text.open_folder);
    let quit = item(TrayAction::Quit, &text.quit);
    let (line, another_line) = (PredefinedMenuItem::separator(), PredefinedMenuItem::separator());

    let root = Menu::new();
    let items: [&dyn tray_icon::menu::IsMenuItem; 7] =
        [&pause, &mute, &line, &characters, &folder, &another_line, &quit];
    if let Err(err) = root.append_items(&items) {
        warn!("cannot build the tray menu: {err}");
    }
    root
}

fn item(action: TrayAction, text: &str) -> MenuItem {
    MenuItem::with_id(action.id(), menu_text(text), true, None)
}

// Character > stage > its characters, the stage left out when there is only one.
fn characters(stages: &[TrayStage], text: &TrayText) -> Submenu {
    let menu = Submenu::new(menu_text(&text.character), !stages.is_empty());
    match stages {
        [stage] => fill(&menu, stage, text),
        stages => {
            for stage in stages {
                let submenu = Submenu::new(menu_text(&stage.name), true);
                fill(&submenu, stage, text);
                if let Err(err) = menu.append(&submenu) {
                    warn!("cannot build the tray menu: {err}");
                }
            }
        }
    }
    menu
}

fn fill(menu: &Submenu, stage: &TrayStage, text: &TrayText) {
    let mut appended = Ok(());
    if stage.characters.is_empty() {
        appended = menu.append(&MenuItem::new(menu_text(&text.no_characters), false, None));
    }
    for character in &stage.characters {
        let shown = stage.shown.as_ref() == Some(character);
        let action = TrayAction::ShowCharacter { stage: stage.id, character: character.clone() };
        let item = CheckMenuItem::with_id(action.id(), menu_text(character), true, shown, None);
        appended = appended.and(menu.append(&item));
    }
    if let Err(err) = appended {
        warn!("cannot build the tray menu: {err}");
    }
}
