//! Game files from one of the player's devices to another (the game page's
//! "Send to my other devices" and "Get from <device>"): the launcher's side
//! of `warpzone_core::transfer`.

use crate::app::{App, scan_reqs};
use crate::tr::tr;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use warpzone_core::protocol::api::{TransferOffer, TransferWant};
use warpzone_core::transfer::{self, SendStatus, Sender};

/// How often a game page that misses files asks for offers.
const POLL: Duration = Duration::from_secs(5);
/// How often the launcher asks whether another device misses files.
const WANTS_EVERY: Duration = Duration::from_secs(60);
/// A want still standing this long after it was answered with an offer
/// (which lasts 30 minutes) is answered again.
const REOFFER: Duration = Duration::from_secs(30 * 60);

pub struct Sending {
    pub game: String,
    pub data: String,
    pub sender: Sender,
}

#[derive(Default)]
pub struct Transfers {
    /// What this device offers now.
    pub sending: Vec<Sending>,
    /// (game, data id) being prepared (zipped and hashed).
    pub preparing: Vec<(String, String)>,
    /// Offers of the account's other devices, per game.
    pub offers: HashMap<String, Vec<TransferOffer>>,
    polled: Option<(String, Instant)>,
    polling: bool,
    wants_at: Option<Instant>,
    /// (game, data id) → when a want of another device was last answered.
    answered: HashMap<(String, String), Instant>,
}

impl Transfers {
    pub fn sending(&self, game: &str, data: &str) -> Option<(&TransferOffer, SendStatus)> {
        self.sending.iter().find(|s| s.game == game && s.data == data).map(|s| (s.sender.offer(), s.sender.status()))
    }

    pub fn preparing(&self, game: &str, data: &str) -> bool {
        self.preparing.iter().any(|(g, d)| g == game && d == data)
    }

    /// The newest offer for each of `game`'s requirements.
    pub fn offers_for(&self, game: &str, data: &str) -> Vec<TransferOffer> {
        self.offers.get(game).map(|v| v.iter().filter(|o| o.data == data).cloned().collect()).unwrap_or_default()
    }
}

impl App {
    /// On a game page that misses files: ask now and then what the account's
    /// other devices offer for it. Also drops senders that stopped.
    pub fn poll_offers(&mut self, game: &str) {
        self.transfers.sending.retain(|s| !s.sender.status().stopped);
        if self.account.is_none() || self.transfers.polling {
            return;
        }
        if self.transfers.polled.as_ref().is_some_and(|(g, at)| g == game && at.elapsed() < POLL) {
            return;
        }
        self.transfers.polling = true;
        self.transfers.polled = Some((game.to_string(), Instant::now()));
        let (api, gid) = (self.api.clone(), game.to_string());
        self.jobs.run(move || {
            let r = transfer::offers(&api, Some(&gid));
            Box::new(move |app: &mut App| {
                app.transfers.polling = false;
                match r {
                    Ok(v) => {
                        app.transfers.offers.insert(gid, v);
                    }
                    Err(e) => log::debug!("transfer offers: {e}"),
                }
            })
        });
    }

    /// Now and then: does another device of the account miss files it got
    /// from here before (the game's `copy` list grew, 2026-12-13)? Then the
    /// files are offered again by themselves, and that device fetches them.
    pub fn poll_wants(&mut self) {
        if self.account.is_none() || self.online != Some(true) || self.transfers.wants_at.is_some_and(|t| t.elapsed() < WANTS_EVERY) {
            return;
        }
        self.transfers.wants_at = Some(Instant::now());
        let api = self.api.clone();
        self.jobs.run(move || {
            let r = transfer::wants(&api);
            Box::new(move |app: &mut App| match r {
                Ok(v) => app.answer_wants(v),
                Err(e) => log::debug!("transfer wants: {e}"),
            })
        })
    }

    fn answer_wants(&mut self, wants: Vec<TransferWant>) {
        for w in wants {
            let key = (w.game.clone(), w.data.clone());
            if self.transfers.answered.get(&key).is_some_and(|t| t.elapsed() < REOFFER)
                || self.transfers.preparing(&w.game, &w.data)
                || self.transfers.sending(&w.game, &w.data).is_some()
            {
                continue;
            }
            let Some(g) = self.games.iter().find(|g| g.desc.id == w.game) else { continue };
            let Some(si) = g.desc.data.iter().position(|d| d.id == w.data) else { continue };
            self.transfers.answered.insert(key, Instant::now());
            log::info!("{} misses {:?} of {}/{}: searching to offer it again", w.device, w.missing, w.game, w.data);
            // Searched again first: a page never opened has not searched, and
            // the search finds what the current `copy` list wants.
            let reqs = g.desc.data.clone();
            let inst_dir = g.installed.as_ref().map(|i| i.dir.clone());
            let extra: Vec<PathBuf> = self.settings.data_folders.iter().map(PathBuf::from).collect();
            self.jobs.run(move || {
                let scans = scan_reqs(reqs, inst_dir.as_deref(), &extra);
                Box::new(move |app: &mut App| {
                    let Some(g) = app.game(&w.game) else { return };
                    let have = scans.get(si).is_some_and(|s| s.chosen.is_some());
                    g.data = Some(scans);
                    if have {
                        app.send_data(&w.game, si);
                    } else {
                        log::info!("{}/{}: not found here, not offered", w.game, w.data);
                    }
                })
            });
        }
    }

    /// "Send to my other devices" for the chosen source of requirement `si`.
    pub fn send_data(&mut self, game: &str, si: usize) {
        let Some(g) = self.games.iter().find(|g| g.desc.id == game) else { return };
        let Some(s) = g.data.as_ref().and_then(|d| d.get(si)) else { return };
        let Some(path) = s.chosen.clone() else { return };
        let req = s.req.clone();
        if self.transfers.preparing(game, &req.id) || self.transfers.sending(game, &req.id).is_some() {
            return;
        }
        self.transfers.preparing.push((game.to_string(), req.id.clone()));
        let (api, gid) = (self.api.clone(), game.to_string());
        self.jobs.run(move || {
            let scratch = warpzone_core::paths::home().join("cache").join("transfer");
            let r = transfer::prepare(&path, &req, &scratch, &mut |_, _| {}).and_then(|p| Sender::start(api, &gid, &req, p));
            Box::new(move |app: &mut App| {
                app.transfers.preparing.retain(|(g, d)| !(*g == gid && *d == req.id));
                match r {
                    Ok(sender) => app.transfers.sending.push(Sending { game: gid, data: req.id, sender }),
                    Err(e) => app.toast(format!("{}: {e}", crate::tr::text(&req.label))),
                }
            })
        });
    }

    pub fn stop_sending(&mut self, game: &str, data: &str) {
        self.transfers.sending.retain(|s| {
            let stop = s.game == game && s.data == data;
            if stop {
                s.sender.stop();
            }
            !stop
        });
    }

    /// "Get from <device>": fetch the offer into `<home>/received/<data>/`,
    /// then search again, where it is found first.
    pub fn get_data(&mut self, game: &str, offer: TransferOffer) {
        let Some(g) = self.games.iter_mut().find(|g| g.desc.id == game) else { return };
        if g.busy.is_some() {
            return;
        }
        let device = offer.device.clone();
        g.busy = Some(tr!("lc-data-getting", device = device));
        g.progress = Some((0, offer.size));
        g.error = None;
        let reqs: Vec<_> = g.desc.data.clone();
        let inst_dir = g.installed.as_ref().map(|i| i.dir.clone());
        let extra: Vec<PathBuf> = self.settings.data_folders.iter().map(PathBuf::from).collect();
        let (jobs, gid) = (self.jobs.clone(), game.to_string());
        self.jobs.run(move || {
            let mut last: Option<Instant> = None;
            let progress_gid = gid.clone();
            let r = transfer::receive(&offer, &transfer::received_dir(&offer.data), &mut |done, total| {
                if last.is_some_and(|l| l.elapsed() < Duration::from_millis(100)) && done < total {
                    return;
                }
                last = Some(Instant::now());
                let gid = progress_gid.clone();
                jobs.send(Box::new(move |app: &mut App| {
                    if let Some(g) = app.game(&gid) {
                        g.progress = Some((done, total));
                    }
                }));
            });
            let scans = scan_reqs(reqs, inst_dir.as_deref(), &extra);
            Box::new(move |app: &mut App| {
                if let Some(g) = app.game(&gid) {
                    g.busy = None;
                    g.progress = None;
                    g.data = Some(scans);
                    if let Err(e) = &r {
                        g.error = Some(e.to_string());
                    }
                }
                if r.is_ok() {
                    app.toast(tr!("lc-data-got", what = offer.label, device = offer.device));
                    app.transfers.polled = None;
                }
            })
        });
    }
}

/// The status line of an offer this device makes.
pub fn offer_line(game: &str, device: &str, st: &SendStatus) -> String {
    let mut s = tr!("lc-data-offered", game = game, device = device);
    if st.done > 0 || st.active > 0 {
        s.push('\n');
        s.push_str(&tr!("lc-data-offer-status", done = st.done as i64, active = st.active as i64));
    }
    if let Some(e) = &st.error {
        s.push_str(&format!("\n{e}"));
    }
    s
}
