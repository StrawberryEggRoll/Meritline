// R48H: observational only. Never authorizes hooks, allocations or input capture.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
const NAMES: [&str; 5] = ["native_bank", "pause_lifecycle", "text_resolver", "menu_insertion", "hub_activation"];
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Pending, Available, Blocked }
impl State { fn label(self) -> &'static str { match self { Self::Pending => "pending", Self::Available => "available", Self::Blocked => "blocked" } } }
static START: OnceLock<Instant> = OnceLock::new();
static STATES: Mutex<[Option<State>; 5]> = Mutex::new([None; 5]);
fn classify(s: &str) -> Option<(usize, State, &'static str)> {
    use self::State::*;
    if s.starts_with("PAUSE06 R35 BANK READY ") { Some((0, Available, "private bank registered")) }
    else if s.starts_with("PAUSE06 R35 BANK FAILED ") { Some((0, Blocked, "registration failed; restart required")) }
    else if s.starts_with("PAUSE06 R35 BANK SKIP ") || s.starts_with("PAUSE06 R35 PRIVATE TXD BEGIN ") { Some((0, Pending, "bank prerequisites or allocation")) }
    else if s.starts_with("PAUSE06 R47F PASS installed=4/4 ") { Some((1, Available, "four lifecycle hooks installed")) }
    else if s.starts_with("PAUSE06 FAIL slot=") || s.starts_with("PAUSE06 SKIP exact layout not found") || s.starts_with("PAUSE06 SKIP ambiguous layout") || s.starts_with("PAUSE06 SKIP layout changed") || s.starts_with("PAUSE06 SKIP DLL pin failed") { Some((1, Blocked, "lifecycle installation rejected")) }
    else if s.starts_with("PAUSE06 R47F deferred cooperative resolver") { Some((2, Pending, "awaiting UI resolver verification")) }
    else if s.starts_with("PAUSE06 R48A DIRECT PASS") || s.starts_with("PAUSE06 R48A CHAIN PASS") || s.starts_with("PAUSE06 R47F COOPERATIVE PASS ") { Some((2, Available, "resolver route reported verified")) }
    else if s.starts_with("PAUSE06 ENTRY SKIP: R48A verified resolver unavailable") { Some((2, Blocked, "resolver verification rejected")) }
    else if s.starts_with("PAUSE06 ENTRY INSERTED ") { Some((3, Available, "native entry inserted")) }
    else if s.starts_with("PAUSE06 ENTRY SKIP:") { Some((3, Blocked, "entry insertion rejected")) }
    else if s.starts_with("PAUSE06 UI HUB OPEN:") || s == "native hub shortcut: open=true" { Some((4, Available, "hub open reported by runtime")) }
    else { None }
}
pub(super) fn observe(s: &str) -> Vec<String> {
    let Some((i, state, reason)) = classify(s) else { return Vec::new(); };
    let start = START.get_or_init(Instant::now);
    let Ok(mut states) = STATES.try_lock() else { return Vec::new(); };
    let mut out = Vec::new();
    let mut update = |j: usize, next: State, why: &str| {
        if states[j] == Some(next) || (next == State::Pending && states[j].is_some()) { return; }
        states[j] = Some(next);
        out.push(format!("PAUSE06 MAR R48H capability={} state={} reason={} observer_elapsed_ms={}", NAMES[j], next.label(), why, start.elapsed().as_millis()));
    };
    update(i, state, reason);
    if i == 1 && state == State::Available { update(2, State::Pending, "awaiting resolver"); update(3, State::Pending, "awaiting native menu"); update(4, State::Pending, "awaiting first hub open"); }
    if i == 2 && state == State::Blocked { update(3, State::Blocked, "resolver unavailable"); }
    out
}
