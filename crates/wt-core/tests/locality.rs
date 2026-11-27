//! Offer locality: an announcer with `prefer_local` sends its offers to peers of its own
//! network (ASN) first, then to others at random.

mod common;

use common::{Recorder, announce_with};
use wt_core::{AnnounceEvent, PeerOrigin, Settings, Shard};

const OFFERS: [u32; 5] = [0, 1, 2, 3, 4];

/// 40 peers: conns 0..10 on ASN 3352, the rest on ASN 12479. Offers off while they join.
fn swarm() -> (Shard, Recorder) {
    let mut shard = Shard::new(
        Settings {
            max_offers: 5,
            ..Settings::default()
        },
        7,
    );
    let mut out = Recorder::default();
    for conn in 0..40u64 {
        let asn = if conn < 10 { 3352 } else { 12479 };
        shard.set_origin(PeerOrigin {
            asn,
            prefer_local: false,
        });
        announce_with(
            &mut shard,
            &mut out,
            0,
            conn,
            "swarm",
            &format!("p{conn}"),
            AnnounceEvent::Started,
            None,
            None,
        )
        .unwrap();
    }
    out.take();
    (shard, out)
}

#[test]
fn local_announcer_offers_to_its_network_first() {
    let (mut shard, mut out) = swarm();
    shard.set_origin(PeerOrigin {
        asn: 3352,
        prefer_local: true,
    });
    for _ in 0..50 {
        announce_with(
            &mut shard,
            &mut out,
            1,
            0,
            "swarm",
            "p0",
            AnnounceEvent::None,
            Some(&OFFERS),
            Some(5),
        )
        .unwrap();
        let to: Vec<u64> = out.offers().iter().map(|(c, _)| c.0).collect();
        out.take();
        assert_eq!(to.len(), 5);
        // 9 other peers on ASN 3352 (conns 1..10): all 5 offers go there, never to itself.
        assert!(to.iter().all(|&c| (1..10).contains(&c)), "{to:?}");
        let mut unique = to.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 5, "distinct receivers: {to:?}");
    }
    assert_eq!(shard.local_offer_counts(), (250, 250));
}

#[test]
fn fills_with_other_networks_when_its_own_is_small() {
    let (mut shard, mut out) = swarm();
    // Conn 40 on a network with 2 other peers (conns 41 and 42).
    for conn in 40..43u64 {
        shard.set_origin(PeerOrigin {
            asn: 64500,
            prefer_local: false,
        });
        announce_with(
            &mut shard,
            &mut out,
            0,
            conn,
            "swarm",
            &format!("p{conn}"),
            AnnounceEvent::Started,
            None,
            None,
        )
        .unwrap();
    }
    out.take();
    shard.set_origin(PeerOrigin {
        asn: 64500,
        prefer_local: true,
    });
    announce_with(
        &mut shard,
        &mut out,
        1,
        40,
        "swarm",
        "p40",
        AnnounceEvent::None,
        Some(&OFFERS),
        Some(5),
    )
    .unwrap();
    let mut to: Vec<u64> = out.offers().iter().map(|(c, _)| c.0).collect();
    to.sort_unstable();
    assert_eq!(to.len(), 5);
    assert!(to.contains(&41) && to.contains(&42), "{to:?}");
    assert!(!to.contains(&40), "not to itself: {to:?}");
    to.dedup();
    assert_eq!(to.len(), 5, "distinct receivers");
    assert_eq!(shard.local_offer_counts(), (5, 2));
}

#[test]
fn without_prefer_local_offers_stay_random() {
    let (mut shard, mut out) = swarm();
    shard.set_origin(PeerOrigin {
        asn: 3352,
        prefer_local: false,
    });
    let mut other_network = 0;
    for _ in 0..50 {
        announce_with(
            &mut shard,
            &mut out,
            1,
            0,
            "swarm",
            "p0",
            AnnounceEvent::None,
            Some(&OFFERS),
            Some(5),
        )
        .unwrap();
        other_network += out.offers().iter().filter(|(c, _)| c.0 >= 10).count();
        out.take();
    }
    // 30 of the 39 others are on the other network: most random offers land there.
    assert!(other_network > 150, "{other_network}");
    assert_eq!(shard.local_offer_counts(), (0, 0));
}
