use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket {
    session: u64,
    number: u64,
}

pub struct Ledger<K> {
    session: u64,
    issued: u64,
    latest: HashMap<K, u64>,
}

impl<K: Hash + Eq> Ledger<K> {
    pub fn new() -> Self {
        Self {
            session: 0,
            issued: 0,
            latest: HashMap::new(),
        }
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn in_session(&self, session: u64) -> bool {
        self.session == session
    }

    pub fn begin(&mut self, key: K) -> Ticket {
        self.issued += 1;
        self.latest.insert(key, self.issued);
        Ticket {
            session: self.session,
            number: self.issued,
        }
    }

    pub fn current(&self, key: &K) -> Option<Ticket> {
        let number = *self.latest.get(key)?;
        Some(Ticket {
            session: self.session,
            number,
        })
    }

    pub fn is_current(&self, key: &K, ticket: Ticket) -> bool {
        self.current(key) == Some(ticket)
    }

    pub fn forget(&mut self, key: &K) {
        self.latest.remove(key);
    }

    pub fn start_over(&mut self) {
        self.session += 1;
        self.latest.clear();
    }
}

pub const SEARCHES_IN_FLIGHT: usize = 2;

pub struct SearchGate<K> {
    running: usize,
    waiting: Option<K>,
}

impl<K: PartialEq> SearchGate<K> {
    pub fn new() -> Self {
        Self { running: 0, waiting: None }
    }

    pub fn admit(&mut self, key: K) -> (bool, Option<K>) {
        if self.running < SEARCHES_IN_FLIGHT {
            self.running += 1;
            return (true, None);
        }
        let displaced = self.waiting.take().filter(|waiting| *waiting != key);
        self.waiting = Some(key);
        (false, displaced)
    }

    pub fn finished(&mut self) -> Option<K> {
        self.running = self.running.saturating_sub(1);
        let next = self.waiting.take()?;
        self.running += 1;
        Some(next)
    }

    pub fn withdraw(&mut self, key: &K) {
        if self.waiting.as_ref() == Some(key) {
            self.waiting = None;
        }
    }

    pub fn drop_waiting(&mut self) {
        self.waiting = None;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Typing {
    Idle,
    Wait(Duration),
    Search,
}

pub fn typing_state(typed: Option<Instant>, now: Instant, debounce: Duration) -> Typing {
    let Some(typed) = typed else { return Typing::Idle };
    let waited = now.saturating_duration_since(typed);
    if waited >= debounce {
        Typing::Search
    } else {
        Typing::Wait(debounce - waited)
    }
}

pub fn dimmed_results<K: Clone>(leaving: &K, leaving_has_results: bool, kept: Option<K>) -> Option<K> {
    if leaving_has_results { Some(leaving.clone()) } else { kept }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_reply_for_an_older_request_of_the_same_route_is_dropped() {
        let mut ledger = Ledger::new();
        let first = ledger.begin("a");
        let second = ledger.begin("a");
        assert!(!ledger.is_current(&"a", first));
        assert!(ledger.is_current(&"a", second));
    }

    #[test]
    fn replies_in_reverse_order_each_settle_their_own_route() {
        let mut ledger = Ledger::new();
        let a = ledger.begin("a");
        let b = ledger.begin("b");
        assert!(ledger.is_current(&"b", b));
        assert!(ledger.is_current(&"a", a));
    }

    #[test]
    fn a_then_b_then_a_again_only_trusts_the_last_a() {
        let mut ledger = Ledger::new();
        let first_a = ledger.begin("a");
        let b = ledger.begin("b");
        let second_a = ledger.begin("a");
        assert!(!ledger.is_current(&"a", first_a));
        assert!(ledger.is_current(&"b", b));
        assert!(ledger.is_current(&"a", second_a));
    }

    #[test]
    fn an_old_error_never_replaces_a_newer_success() {
        let mut ledger = Ledger::new();
        let failing = ledger.begin("a");
        let succeeding = ledger.begin("a");
        assert!(ledger.is_current(&"a", succeeding));
        assert!(!ledger.is_current(&"a", failing));
    }

    #[test]
    fn reload_sign_out_and_account_switch_drop_everything_in_flight() {
        let mut ledger = Ledger::new();
        let home = ledger.begin("home");
        let search = ledger.begin("search");
        let session = ledger.session();
        ledger.start_over();
        assert!(!ledger.is_current(&"home", home));
        assert!(!ledger.is_current(&"search", search));
        assert!(!ledger.in_session(session));
        let again = ledger.begin("home");
        assert!(ledger.is_current(&"home", again));
        assert!(!ledger.is_current(&"home", home));
    }

    #[test]
    fn forgotten_routes_accept_nothing() {
        let mut ledger = Ledger::new();
        let ticket = ledger.begin("a");
        ledger.forget(&"a");
        assert!(!ledger.is_current(&"a", ticket));
        assert_eq!(ledger.current(&"a"), None);
    }

    #[test]
    fn at_most_two_searches_run_and_only_the_newest_waits() {
        let mut gate = SearchGate::new();
        assert_eq!(gate.admit("a"), (true, None));
        assert_eq!(gate.admit("ab"), (true, None));
        assert_eq!(gate.admit("abc"), (false, None));
        assert_eq!(gate.admit("abcd"), (false, Some("abc")));
        assert_eq!(gate.finished(), Some("abcd"));
        assert_eq!(gate.finished(), None);
        assert_eq!(gate.finished(), None);
        assert_eq!(gate.admit("x"), (true, None));
        assert_eq!(gate.admit("y"), (true, None));
        assert_eq!(gate.admit("z"), (false, None));
    }

    #[test]
    fn asking_again_for_the_waiting_search_does_not_displace_it() {
        let mut gate = SearchGate::new();
        gate.admit("a");
        gate.admit("b");
        gate.admit("c");
        assert_eq!(gate.admit("c"), (false, None));
        assert_eq!(gate.finished(), Some("c"));
    }

    #[test]
    fn a_withdrawn_or_dropped_search_never_starts() {
        let mut gate = SearchGate::new();
        gate.admit("a");
        gate.admit("b");
        gate.admit("c");
        gate.withdraw(&"c");
        assert_eq!(gate.finished(), None);
        gate.admit("d");
        gate.admit("e");
        gate.drop_waiting();
        assert_eq!(gate.finished(), None);
    }

    #[test]
    fn typing_waits_out_the_debounce_and_enter_does_not_need_it() {
        let debounce = Duration::from_millis(200);
        let start = Instant::now();
        assert_eq!(typing_state(None, start, debounce), Typing::Idle);
        assert_eq!(
            typing_state(Some(start), start + Duration::from_millis(50), debounce),
            Typing::Wait(Duration::from_millis(150))
        );
        assert_eq!(typing_state(Some(start), start + debounce, debounce), Typing::Search);
    }

    #[test]
    fn previous_results_stay_dimmed_until_a_newer_page_replaces_them() {
        assert_eq!(dimmed_results(&"a", true, None), Some("a"));
        assert_eq!(dimmed_results(&"ab", false, Some("a")), Some("a"));
        assert_eq!(dimmed_results(&"ab", false, None), None);
    }
}
