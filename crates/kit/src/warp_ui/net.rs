//! What the devices of an online round tell each other for the warp menu,
//! on [`crate::warp::WARP_CHANNEL`] (reliable, JSON) next to
//! [`crate::warp::WarpMessage`] (their `type` names never collide).
//!
//! Seat commands and option changes are not here: they go through the
//! game's own input channel like every other command, so every machine
//! applies them at the same frame.

use super::roster::Input;
use crate::seats::{MachineId, SeatId};
use serde::{Deserialize, Serialize};
use warpzone_core::controllers::Holder;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiMessage {
    /// Every input of the sending machine (on joining, and whenever one is
    /// plugged in, pulled out, assigned or remapped). Each machine shows all
    /// of them in its Players tab.
    UiInputs { machine: MachineId, inputs: Vec<Input> },
    /// Assign an input of machine `machine` (sent from any device of the
    /// round; that machine stores it in its `controllers.json` and answers
    /// with its new `UiInputs`).
    UiAssign { machine: MachineId, input: String, holder: Holder },
    /// The figures someone at the sending machine is setting up in the
    /// figure cards right now, and the text for their cards ("🌐 Kim sets up
    /// on Kim's phone"); empty when they left the cards.
    UiEditing { machine: MachineId, seats: Vec<SeatId>, text: String },
}

impl UiMessage {
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("serialisable")
    }
    /// `None` for anything else on the channel (a [`crate::warp::WarpMessage`]).
    pub fn decode(data: &[u8]) -> Option<UiMessage> {
        serde_json::from_slice(data).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warp::WarpMessage;

    #[test]
    fn shares_the_warp_channel_without_confusion() {
        let m = UiMessage::UiAssign { machine: 2, input: "pad:abc/123".into(), holder: Holder::Account("a1".into()) };
        let b = m.encode();
        assert_eq!(UiMessage::decode(&b), Some(m));
        assert_eq!(WarpMessage::decode(&b), None);
        assert_eq!(UiMessage::decode(&WarpMessage::Playable { games: vec![] }.encode()), None);
        assert!(
            String::from_utf8(UiMessage::UiEditing { machine: 1, seats: vec![3], text: "x".into() }.encode()).unwrap().starts_with(r#"{"type":"ui_editing""#)
        );
    }
}
