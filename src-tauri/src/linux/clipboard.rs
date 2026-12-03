//! Буфер обмена на Linux: о новых копиях сообщает Wayland (data-control,
//! как у менеджеров буфера) или расширение XFixes в X11.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use wayland_client::backend::ObjectId;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_callback, wl_registry, wl_seat::WlSeat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::xfixes::{ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, CreateWindowAux, EventMask, WindowClass};
use x11rb::protocol::Event;

use super::front::X11;
use super::wayland;

/// Менеджеры паролей помечают копии, которые нельзя сохранять в историю.
const SECRET: &str = "x-kde-passwordManagerHint";

/// Очередная копия: можно ли её запоминать.
pub struct Change {
    pub private: bool,
    /// Порядковый номер копии, см. [`latest`].
    pub number: u64,
}

static LATEST: AtomicU64 = AtomicU64::new(0);

fn advance() -> u64 {
    LATEST.fetch_add(1, Ordering::SeqCst) + 1
}

/// Ставит отметку в поток событий наблюдателя; он отзовётся, дойдя до неё.
type Barrier = Box<dyn Fn(Sender<()>) -> bool + Send>;

static BARRIER: Mutex<Option<Barrier>> = Mutex::new(None);

fn set_barrier(barrier: impl Fn(Sender<()>) -> bool + Send + 'static) {
    if let Ok(mut slot) = BARRIER.lock() {
        *slot = Some(Box::new(barrier));
    }
}

/// Осталась ли копия `number` последней. Спрашивать после чтения буфера: всё,
/// что система сообщила раньше отметки, наблюдатель к ответу уже учёл. Нет
/// ответа — считается, что копия сменилась.
pub fn unchanged(number: u64) -> bool {
    let (done, reached) = channel();
    let asked = BARRIER.lock().is_ok_and(|slot| slot.as_ref().is_some_and(|ask| ask(done)));
    asked
        && reached.recv_timeout(Duration::from_secs(2)).is_ok()
        && LATEST.load(Ordering::SeqCst) == number
}

#[derive(Default)]
struct Watch {
    /// Типы содержимого каждого предложения.
    offers: HashMap<ObjectId, Vec<String>>,
    /// Первое событие описывает то, что лежало в буфере до запуска.
    started: bool,
    sender: Option<Sender<Change>>,
    finished: bool,
}

impl Watch {
    fn selection(&mut self, offer: Option<ObjectId>) {
        let number = advance();
        let mimes = offer.and_then(|id| self.offers.remove(&id));
        if !std::mem::replace(&mut self.started, true) {
            return;
        }
        if let (Some(mimes), Some(sender)) = (mimes, &self.sender) {
            let _ = sender.send(Change { private: mimes.iter().any(|m| m == SECRET), number });
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Watch {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Два протокола с одинаковым устройством: общий `ext` и прежний от wlroots.
impl Dispatch<wl_callback::WlCallback, Sender<()>> for Watch {
    fn event(
        _: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        done: &Sender<()>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            let _ = done.send(());
        }
    }
}

macro_rules! data_control {
    ($module:ident, $($base:ident)::+, $manager_mod:ident, $manager:ident, $device_mod:ident, $device:ident, $offer_mod:ident, $offer:ident) => {
        mod $module {
            use super::*;
            use $($base)::+::{
                $device_mod::{self, $device},
                $manager_mod::{self, $manager},
                $offer_mod::{self, $offer},
            };

            impl Dispatch<$manager, ()> for Watch {
                fn event(_: &mut Self, _: &$manager, _: $manager_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
            }

            impl Dispatch<$device, ()> for Watch {
                fn event(state: &mut Self, _: &$device, event: $device_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                    match event {
                        $device_mod::Event::Selection { id } => {
                            state.selection(id.as_ref().map(Proxy::id));
                            if let Some(offer) = id {
                                offer.destroy();
                            }
                        }
                        // Выделение мышью в историю не идёт.
                        $device_mod::Event::PrimarySelection { id: Some(offer) } => {
                            state.offers.remove(&offer.id());
                            offer.destroy();
                        }
                        $device_mod::Event::Finished => state.finished = true,
                        _ => {}
                    }
                }

                event_created_child!(Watch, $device, [
                    $device_mod::EVT_DATA_OFFER_OPCODE => ($offer, ()),
                ]);
            }

            impl Dispatch<$offer, ()> for Watch {
                fn event(state: &mut Self, offer: &$offer, event: $offer_mod::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
                    if let $offer_mod::Event::Offer { mime_type } = event {
                        state.offers.entry(offer.id()).or_default().push(mime_type);
                    }
                }
            }

            pub fn run(sender: Sender<Change>) -> Result<(), Box<dyn std::error::Error>> {
                let connection = Connection::connect_to_env()?;
                let (globals, mut queue) = registry_queue_init::<Watch>(&connection)?;
                let handle = queue.handle();
                let manager: $manager = globals.bind(&handle, 1..=1, ())?;
                let seat: WlSeat = globals.bind(&handle, 1..=1, ())?;
                let _device = manager.get_data_device(&seat, &handle, ());
                let mut state = Watch { sender: Some(sender), ..Default::default() };
                let (display, marks) = (connection.clone(), handle.clone());
                set_barrier(move |done| {
                    display.display().sync(&marks, done);
                    display.flush().is_ok()
                });
                while !state.finished {
                    queue.blocking_dispatch(&mut state)?;
                }
                Ok(())
            }
        }
    };
}

data_control!(
    ext, wayland_protocols::ext::data_control::v1::client,
    ext_data_control_manager_v1, ExtDataControlManagerV1,
    ext_data_control_device_v1, ExtDataControlDeviceV1,
    ext_data_control_offer_v1, ExtDataControlOfferV1
);
data_control!(
    wlr, wayland_protocols_wlr::data_control::v1::client,
    zwlr_data_control_manager_v1, ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1, ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1, ZwlrDataControlOfferV1
);

/// Предлагает ли владелец буфера пометку о секрете.
fn x11_private(x: &X11) -> Option<bool> {
    // Своё окно на каждый вопрос: опоздавший ответ на прежний не примется за этот.
    let window = input_window(x)?;
    let answer = x11_targets(x, window);
    let _ = x.connection.destroy_window(window);
    let _ = x.connection.flush();
    answer
}

fn x11_targets(x: &X11, window: u32) -> Option<bool> {
    let (clipboard, targets, slot) = (x.atom("CLIPBOARD")?, x.atom("TARGETS")?, x.atom("CORPAIS_TARGETS")?);
    let secret = x.atom(SECRET)?;
    x.connection
        .convert_selection(window, clipboard, targets, slot, x11rb::CURRENT_TIME)
        .ok()?;
    x.connection.flush().ok()?;
    for _ in 0..50 {
        while let Some(event) = x.connection.poll_for_event().ok()? {
            if let Event::SelectionNotify(done) = event {
                if done.requestor != window {
                    continue;
                }
                let reply = x
                    .connection
                    .get_property(true, window, done.property, AtomEnum::ANY, 0, 1024)
                    .ok()?
                    .reply()
                    .ok()?;
                return Some(reply.value32()?.any(|atom| atom == secret));
            }
        }
        thread::sleep(std::time::Duration::from_millis(10));
    }
    None
}

fn input_window(x: &X11) -> Option<u32> {
    let window = x.connection.generate_id().ok()?;
    x.connection
        .create_window(0, window, x.root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())
        .ok()?;
    Some(window)
}

fn x11(sender: Sender<Change>) -> Option<()> {
    let x = Arc::new(X11::open()?);
    x.connection.xfixes_query_version(5, 0).ok()?.reply().ok()?;
    let window = input_window(&x)?;
    x.connection
        .xfixes_select_selection_input(window, x.atom("CLIPBOARD")?, SelectionEventMask::SET_SELECTION_OWNER)
        .ok()?;
    x.connection.flush().ok()?;
    // Спрашивает о пометке отдельное соединение: ожидая ответа, нельзя
    // пропустить известие о следующей копии.
    let (numbers, queue) = channel::<u64>();
    thread::spawn(move || {
        let Some(x) = X11::open() else { return };
        for number in queue {
            // Не удалось спросить — считаем запись приватной.
            let private = x11_private(&x).unwrap_or(true);
            if sender.send(Change { private, number }).is_err() {
                return;
            }
        }
    });
    // Отметка — письмо своему окну: сервер доставит его после всех прежних событий.
    let marks = Arc::new(Mutex::new(std::collections::VecDeque::<Sender<()>>::new()));
    let (own, waiting) = (x.clone(), marks.clone());
    set_barrier(move |done| {
        let Ok(mut waiting) = waiting.lock() else { return false };
        let message = ClientMessageEvent::new(32, window, AtomEnum::STRING, [0u32; 5]);
        let sent = own.connection.send_event(false, window, EventMask::NO_EVENT, message).is_ok()
            && own.connection.flush().is_ok();
        if sent {
            waiting.push_back(done);
        }
        sent
    });
    loop {
        match x.connection.wait_for_event().ok()? {
            Event::XfixesSelectionNotify(_) => numbers.send(advance()).ok()?,
            Event::ClientMessage(_) => {
                if let Some(done) = marks.lock().ok()?.pop_front() {
                    let _ = done.send(());
                }
            }
            _ => {}
        }
    }
}

pub fn changes() -> Receiver<Change> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        if wayland() {
            let Err(first) = ext::run(sender.clone()) else { return };
            let Err(second) = wlr::run(sender.clone()) else { return };
            // GNOME не даёт этих протоколов: остаётся буфер XWayland.
            eprintln!("буфер Wayland недоступен ({first}; {second}), слежу через X11");
        }
        if x11(sender).is_none() {
            eprintln!("следить за буфером обмена не удалось");
        }
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "меняет буфер обмена: запускать во вложенном сеансе"]
    fn confirms_a_fresh_copy_and_rejects_a_stale_one() {
        let changes = changes();
        thread::sleep(Duration::from_millis(700));
        let mut clipboard = arboard::Clipboard::new().unwrap();
        let mut copy = |text: &str| {
            clipboard.set_text(text).unwrap();
            let mut change = changes.recv_timeout(Duration::from_secs(3)).unwrap();
            while let Ok(next) = changes.recv_timeout(Duration::from_millis(500)) {
                change = next;
            }
            assert_eq!(arboard::Clipboard::new().unwrap().get_text().unwrap(), text);
            assert!(!change.private);
            change
        };
        let first = copy("first");
        assert!(unchanged(first.number));
        let second = copy("second");
        assert!(unchanged(second.number));
        assert!(!unchanged(first.number));
    }
}
