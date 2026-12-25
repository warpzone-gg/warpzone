//! Achievements per seat: every local player earns them on their own account
//! (warpzone-game.md §8), offline too.
//!
//! ```no_run
//! use warpzone_kit::achievements::Achievements;
//! # fn demo(seats: &warpzone_kit::seats::Seats) -> warpzone_kit::Result<()> {
//! let a = Achievements::open("my-game");
//! // Everybody on seat 0 who plays on this machine:
//! a.unlock_seat(seats, 0, 0, "first-win")?;
//! // Or the account of one seat, as it says in `Player::account`:
//! if a.unlock("primary", "first-win")? { /* new here: show it */ }
//! // The players of seats 1 and 3, who took part together (`scope = "group"`):
//! a.unlock_seats(seats, &[1, 3], 0, "double-team")?;
//! // Everybody in the game (`scope = "game"`):
//! a.unlock_game(seats, 0, "all-bosses")?;
//! # Ok(()) }
//! ```
//!
//! An unlock is written to the account's journal
//! ([`warpzone_core::achievements::Store`]) at once and sent in the background
//! whenever a server answers. Only ids matter here: names, descriptions and icons
//! are the game's own and live in its descriptor, and nothing is downloaded and
//! nothing depends on the original game's files.
//!
//! Three kinds (the descriptor's `scope`): one player's own deed
//! ([`Achievements::unlock_seat`]), the players who took part in something
//! ([`Achievements::unlock_seats`]) and the game as a whole
//! ([`Achievements::unlock_game`]). Every machine of an online game runs the same
//! simulation and sees the same moment, so each one unlocks for its own players
//! and every account earns it on its own, with no player unlocking for another.
//!
//! Unlocking reads the clock and writes a file, so it stays out of the
//! simulation: a replay or a spectator's copy steps the same code, and must not
//! earn anything for whoever watches ([`Achievements::set_muted`]).

use crate::seats::{MachineId, Player, SeatId, Seats};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use warpzone_core::accounts::Accounts;
use warpzone_core::achievements::Store;

/// How long the background sender waits before it tries a server again.
const RETRY: Duration = Duration::from_secs(60);

struct Sender {
    /// Local account ids with something to send.
    waiting: Mutex<BTreeSet<String>>,
    running: AtomicBool,
    /// In a round of [`send_waiting`], talking to the server.
    sending: AtomicBool,
    stop: AtomicBool,
}

/// One game's achievements for every account on this machine. Clone-free: keep
/// one for the session. Dropping it stops the background sender; what it did not
/// get out waits in the journal for the next run or the launcher.
pub struct Achievements {
    accounts: Accounts,
    server: String,
    game: String,
    muted: AtomicBool,
    sender: Arc<Sender>,
}

impl Achievements {
    /// The accounts of the shared home on the default server (`WARPZONE_SERVER`).
    /// Starts sending what earlier runs left in the journals.
    pub fn open(game: &str) -> Achievements {
        Achievements::with(Accounts::open(), &warpzone_core::server_url(), game)
    }

    pub fn with(accounts: Accounts, server: &str, game: &str) -> Achievements {
        let sender = Sender { waiting: Mutex::new(BTreeSet::new()), running: AtomicBool::new(false), sending: AtomicBool::new(false), stop: AtomicBool::new(false) };
        let a = Achievements { accounts, server: server.to_string(), game: game.to_string(), muted: AtomicBool::new(false), sender: Arc::new(sender) };
        let waiting = a.accounts.list().unwrap_or_default().into_iter().filter(|l| a.store(&l.id).ok().is_some_and(|s| s.queued().unwrap_or(0) > 0));
        a.sender.waiting.lock().unwrap().extend(waiting.map(|l| l.id).collect::<Vec<_>>());
        a.send_in_background();
        a
    }

    fn store(&self, account: &str) -> warpzone_core::Result<Store> {
        Store::open(&self.accounts, account, &self.game)
    }

    /// While muted nothing unlocks: set it while a replay plays or a spectator
    /// watches, whose copy of the game runs the code that unlocks things.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// The local account of a seat. [`Player::account`] is a local id, or a server
    /// account id as text, and the two can look alike.
    fn local_account(&self, seat_account: &str) -> Option<String> {
        let list = self.accounts.list().ok()?;
        let server_id = seat_account.parse::<i64>().ok();
        let by_id = list.iter().find(|a| a.id == seat_account);
        by_id.or_else(|| list.iter().find(|a| a.account_id.is_some() && a.account_id == server_id)).map(|a| a.id.clone())
    }

    /// Unlock `id` for the account of a seat. Returns whether it is new on this
    /// machine, so a game can show it once. An account of another machine is not
    /// ours to unlock for: that machine does, and the answer is `false`.
    pub fn unlock(&self, seat_account: &str, id: &str) -> crate::Result<bool> {
        if self.muted.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let Some(account) = self.local_account(seat_account) else {
            log::debug!("{id}: no account {seat_account} on this machine");
            return Ok(false);
        };
        let new = self.store(&account)?.unlock(id)?;
        self.sender.waiting.lock().unwrap().insert(account);
        self.send_in_background();
        Ok(new)
    }

    /// Unlock `id` for a player of this `machine`. Guests have no account, so they
    /// earn nothing, and other machines' players earn theirs there.
    pub fn unlock_player(&self, player: &Player, machine: MachineId, id: &str) -> crate::Result<bool> {
        match &player.account {
            Some(a) if player.machine == machine => self.unlock(a, id),
            _ => Ok(false),
        }
    }

    /// Unlock `id` for everybody on `seat` who plays on this `machine` (several in
    /// archon mode). Returns how many got it for the first time here.
    pub fn unlock_seat(&self, seats: &Seats, seat: SeatId, machine: MachineId, id: &str) -> crate::Result<usize> {
        let Some(s) = seats.seat(seat) else { return Ok(0) };
        let mut new = 0;
        for p in s.control.players().iter().filter_map(|p| seats.player(*p)) {
            new += self.unlock_player(p, machine, id)? as usize;
        }
        Ok(new)
    }

    /// Unlock `id` for the players of several seats who play on this `machine`:
    /// the two of four who took part in something (`scope = "group"`). Every
    /// machine calls it with the same seats; each unlocks for its own players.
    /// Returns how many got it for the first time here.
    pub fn unlock_seats(&self, seats: &Seats, which: &[SeatId], machine: MachineId, id: &str) -> crate::Result<usize> {
        let mut new = 0;
        for seat in which.iter().collect::<BTreeSet<_>>() {
            new += self.unlock_seat(seats, *seat, machine, id)?;
        }
        Ok(new)
    }

    /// Unlock `id` for everybody who plays in the game on this `machine`, every
    /// seat (`scope = "game"`). Spectators took no part and earn nothing. Returns
    /// how many got it for the first time here.
    pub fn unlock_game(&self, seats: &Seats, machine: MachineId, id: &str) -> crate::Result<usize> {
        let all: Vec<SeatId> = seats.seats().iter().map(|s| s.id).collect();
        self.unlock_seats(seats, &all, machine, id)
    }

    /// Progress towards `id`'s `goal` for the account of a seat (the highest
    /// value counts; pass the descriptor's `goal`, so reaching it unlocks at
    /// once). Returns whether that made it newly earned here. Like
    /// [`Achievements::unlock`], only for accounts of this machine.
    pub fn progress(&self, seat_account: &str, id: &str, value: u32, goal: u32) -> crate::Result<bool> {
        if self.muted.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let Some(account) = self.local_account(seat_account) else {
            return Ok(false);
        };
        let new = self.store(&account)?.progress(id, value, goal)?;
        self.sender.waiting.lock().unwrap().insert(account);
        self.send_in_background();
        Ok(new)
    }

    /// [`Achievements::progress`] for everybody on `seat` who plays on this
    /// `machine`. Returns how many earned it for the first time here.
    pub fn progress_seat(&self, seats: &Seats, seat: SeatId, machine: MachineId, id: &str, value: u32, goal: u32) -> crate::Result<usize> {
        let Some(s) = seats.seat(seat) else { return Ok(0) };
        let mut new = 0;
        for p in s.control.players().iter().filter_map(|p| seats.player(*p)) {
            if let Some(a) = p.account.as_deref().filter(|_| p.machine == machine) {
                new += self.progress(a, id, value, goal)? as usize;
            }
        }
        Ok(new)
    }

    /// An account's progress towards `id`, as far as this machine knows.
    pub fn progress_of(&self, seat_account: &str, id: &str) -> crate::Result<u32> {
        match self.local_account(seat_account) {
            Some(a) => Ok(self.store(&a)?.progress_of(id)?),
            None => Ok(0),
        }
    }

    /// Whether an account has `id`, as far as this machine knows.
    pub fn is_unlocked(&self, seat_account: &str, id: &str) -> crate::Result<bool> {
        match self.local_account(seat_account) {
            Some(a) => Ok(self.store(&a)?.is_unlocked(id)?),
            None => Ok(false),
        }
    }

    /// What an account earned.
    pub fn list(&self, seat_account: &str) -> crate::Result<Vec<warpzone_core::achievements::Unlocked>> {
        match self.local_account(seat_account) {
            Some(a) => Ok(self.store(&a)?.list()?),
            None => Ok(Vec::new()),
        }
    }

    /// Send what is waiting, now, on this thread: on a loading screen or at the
    /// end of the game. Returns how many unlocks are still waiting.
    pub fn flush(&self) -> usize {
        send_waiting(&self.accounts, &self.server, &self.game, &self.sender)
    }

    /// At quit: let a send that is under way finish, for up to `timeout`, and
    /// stop the background sender. A game that quits right after an unlock
    /// (the deciding tick of a match) loses nothing either way, as the journal
    /// keeps it, but the account then shows it as not yet sent until the next
    /// run or the launcher sends it. Returns how many unlocks are still waiting.
    pub fn shutdown(&self, timeout: Duration) -> usize {
        self.sender.stop.store(true, Ordering::SeqCst);
        let t = std::time::Instant::now();
        while self.sender.sending.load(Ordering::SeqCst) && t.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(10));
        }
        let waiting: Vec<String> = self.sender.waiting.lock().unwrap().iter().cloned().collect();
        waiting.iter().filter_map(|id| self.store(id).ok()?.queued().ok()).sum()
    }

    fn send_in_background(&self) {
        if self.sender.waiting.lock().unwrap().is_empty() || self.sender.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let (accounts, server, game, sender) = (self.accounts.clone(), self.server.clone(), self.game.clone(), self.sender.clone());
        // Before the thread runs: a shutdown right after an unlock waits for it.
        self.sender.sending.store(true, Ordering::SeqCst);
        std::thread::spawn(move || {
            'rounds: loop {
                sender.sending.store(true, Ordering::SeqCst);
                let left = send_waiting(&accounts, &server, &game, &sender);
                sender.sending.store(false, Ordering::SeqCst);
                if left == 0 {
                    break;
                }
                for _ in 0..RETRY.as_secs() {
                    if sender.stop.load(Ordering::SeqCst) {
                        break 'rounds;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            sender.sending.store(false, Ordering::SeqCst);
            sender.running.store(false, Ordering::SeqCst);
        });
    }
}

impl Drop for Achievements {
    fn drop(&mut self) {
        self.sender.stop.store(true, Ordering::Relaxed);
    }
}

/// One round for every waiting account. Blocks on the network. Returns what is
/// left to send.
fn send_waiting(accounts: &Accounts, server: &str, game: &str, sender: &Sender) -> usize {
    let waiting: Vec<String> = sender.waiting.lock().unwrap().iter().cloned().collect();
    let mut left = 0;
    for id in waiting {
        let Ok(store) = Store::open(accounts, &id, game) else { continue };
        // An account registered on another server sends there.
        let target = accounts.get(&id).ok().and_then(|a| a.server).unwrap_or_else(|| server.to_string());
        let sent = accounts.api(&id, &target).and_then(|api| store.flush(&api));
        let remaining = match sent {
            Ok(r) => r.remaining,
            Err(e) => {
                log::info!("achievements of {id}: {e}");
                store.queued().unwrap_or(0)
            }
        };
        left += remaining;
        // Ids the server refused rest in the journal; they are no reason to retry
        // now, and the next run or the launcher picks up anything else.
        if remaining == 0 {
            sender.waiting.lock().unwrap().remove(&id);
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seats::{Control, JoinSeat, SeatCommand, SeatsConfig};
    use warpzone_core::accounts::PRIMARY;

    fn offline(dir: &std::path::Path) -> Achievements {
        Achievements::with(Accounts::at(dir), "http://127.0.0.1:9", "demo")
    }

    fn seats() -> Seats {
        let mut s = Seats::new(SeatsConfig::default());
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s
    }

    #[test]
    fn every_local_player_earns_on_their_own_account() {
        let dir = tempfile::tempdir().unwrap();
        let a = offline(dir.path());
        let robin = a.accounts.create("Robin").unwrap();
        let mut s = seats();
        let join = |machine, slot, account: Option<&str>, seat| SeatCommand::Join { machine, slot, account: account.map(String::from), name: "x".into(), seat };
        s.apply(join(0, 0, Some(PRIMARY), JoinSeat::Seat(0))).unwrap();
        s.apply(join(0, 1, Some(&robin.id), JoinSeat::Seat(1))).unwrap();
        s.apply(join(1, 0, Some("elsewhere"), JoinSeat::Spectate)).unwrap();
        s.apply(join(0, 2, None, JoinSeat::Spectate)).unwrap();
        s.apply(SeatCommand::Share { player: 2, seat: 0 }).unwrap();
        s.apply(SeatCommand::Share { player: 3, seat: 0 }).unwrap();
        assert_eq!(a.unlock_seat(&s, 0, 0, "first-win").unwrap(), 1, "the local account, not the guest or the other machine");
        assert!(a.is_unlocked(PRIMARY, "first-win").unwrap());
        assert!(!a.is_unlocked(&robin.id, "first-win").unwrap(), "only that seat");
        assert_eq!(a.unlock_seat(&s, 0, 0, "first-win").unwrap(), 0, "once");
        assert_eq!(a.unlock_seat(&s, 1, 0, "first-win").unwrap(), 1);
        assert_eq!(a.unlock_seat(&s, 7, 0, "first-win").unwrap(), 0);
        assert_eq!(a.list(&robin.id).unwrap()[0].id, "first-win");
        assert!(!a.unlock("not-on-this-machine", "first-win").unwrap());
    }

    #[test]
    fn a_group_and_the_whole_game() {
        let dir = tempfile::tempdir().unwrap();
        let a = offline(dir.path());
        let robin = a.accounts.create("Robin").unwrap();
        let kim = a.accounts.create("Kim").unwrap();
        let sam = a.accounts.create("Sam").unwrap();
        let mut s = seats();
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        s.apply(SeatCommand::AddSeat { control: Control::Idle }).unwrap();
        let join = |machine, slot, account: &str, seat| SeatCommand::Join { machine, slot, account: Some(account.into()), name: "x".into(), seat };
        s.apply(join(0, 0, PRIMARY, JoinSeat::Seat(0))).unwrap();
        s.apply(join(0, 1, &robin.id, JoinSeat::Seat(1))).unwrap();
        s.apply(join(0, 2, &kim.id, JoinSeat::Seat(2))).unwrap();
        s.apply(join(1, 0, "elsewhere", JoinSeat::Seat(3))).unwrap();
        s.apply(join(0, 3, &sam.id, JoinSeat::Spectate)).unwrap();
        // Two of four took part: seat 1 and seat 3 (another machine's, which unlocks there).
        assert_eq!(a.unlock_seats(&s, &[1, 3, 1], 0, "double-team").unwrap(), 1);
        assert!(a.is_unlocked(&robin.id, "double-team").unwrap());
        assert!(!a.is_unlocked(PRIMARY, "double-team").unwrap() && !a.is_unlocked(&kim.id, "double-team").unwrap());
        // The whole game: every local player on a seat, the spectator not.
        assert_eq!(a.unlock_game(&s, 0, "all-bosses").unwrap(), 3);
        for acc in [PRIMARY, robin.id.as_str(), kim.id.as_str()] {
            assert!(a.is_unlocked(acc, "all-bosses").unwrap());
        }
        assert!(!a.is_unlocked(&sam.id, "all-bosses").unwrap(), "watching is no part");
        assert_eq!(a.unlock_game(&s, 0, "all-bosses").unwrap(), 0, "once");
        a.set_muted(true);
        assert_eq!(a.unlock_game(&s, 0, "muted").unwrap(), 0);
    }

    #[test]
    fn a_seat_can_name_its_account_by_server_id() {
        let dir = tempfile::tempdir().unwrap();
        let a = offline(dir.path());
        // What `Accounts::register` leaves behind.
        let list = dir.path().join("accounts/index.json");
        a.accounts.list().unwrap();
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
        v[0]["account_id"] = 4711.into();
        std::fs::write(&list, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(a.unlock("4711", "first-win").unwrap());
        assert!(a.is_unlocked(PRIMARY, "first-win").unwrap());
    }

    #[test]
    fn watching_earns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let a = offline(dir.path());
        a.set_muted(true);
        assert!(!a.unlock(PRIMARY, "first-win").unwrap());
        a.set_muted(false);
        assert!(!a.is_unlocked(PRIMARY, "first-win").unwrap());
        assert!(a.unlock(PRIMARY, "first-win").unwrap());
    }

    #[test]
    fn offline_the_journal_waits_for_the_next_run() {
        let dir = tempfile::tempdir().unwrap();
        {
            let a = offline(dir.path());
            a.unlock(PRIMARY, "first-win").unwrap();
            assert_eq!(a.flush(), 1);
        }
        let a = offline(dir.path());
        assert!(a.is_unlocked(PRIMARY, "first-win").unwrap());
        assert_eq!(a.sender.waiting.lock().unwrap().len(), 1, "a new run picks it up");
    }

    #[test]
    fn shutdown_waits_for_the_send_under_way_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        let a = offline(dir.path());
        a.unlock(PRIMARY, "first-win").unwrap();
        // Offline: the round fails at once, and the sender stops instead of
        // waiting a minute for the next one.
        assert_eq!(a.shutdown(Duration::from_secs(10)), 1);
        let t = std::time::Instant::now();
        while a.sender.running.load(Ordering::SeqCst) {
            assert!(t.elapsed() < Duration::from_secs(5), "the sender stops");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!a.sender.sending.load(Ordering::SeqCst));
    }
}
