//! Synthetic recovery boundaries; no device audio or wall-clock scheduling required.
use oddlymic_core::{
    codec::{self, OpusFrame, PacketEncoder, OPUS_SAMPLES},
    datagram::MediaFrame,
    opus_timeline::OpusTimeline,
    timeline::Timeline,
    FRAME_SAMPLES,
};
use std::time::{Duration, Instant};

fn pcm(index: u64) -> MediaFrame {
    MediaFrame {
        capture_sample: index * FRAME_SAMPLES as u64,
        pcm: [index as i16 + 1; FRAME_SAMPLES],
    }
}

fn opus_packets(count: u64) -> Vec<OpusFrame> {
    let mut encoder = PacketEncoder::new().unwrap();
    let start = Instant::now();
    let packets: Vec<_> = (0..count * 2)
        .filter_map(|index| {
            let mut frame = pcm(index);
            frame.pcm = std::array::from_fn(|i| {
                let t = (index * FRAME_SAMPLES as u64 + i as u64) as f64 / 48_000.0;
                ((t * 170.0 * std::f64::consts::TAU).sin() * 9000.0) as i16
            });
            encoder
                .push_at(frame, 0, false, start + Duration::from_millis(index * 10))
                .unwrap()
        })
        .collect();
    assert_eq!(
        packets.len() as u64,
        count,
        "discarded {} half frames",
        encoder.discarded
    );
    packets
}

#[test]
fn pcm_receive_pause_does_not_refresh_old_pending_audio() {
    let now = Instant::now();
    let mut timeline = Timeline::default();
    timeline.push(pcm(0), now);
    let mut output = Vec::new();
    timeline.drain(now + Duration::from_millis(160), |frame| output.push(frame));
    assert!(
        output.is_empty(),
        "expired PCM was delivered as fresh audio"
    );
}

#[test]
fn opus_receive_pause_does_not_refresh_old_pending_audio() {
    let now = Instant::now();
    let mut timeline = OpusTimeline::new().unwrap();
    timeline.push(opus_packets(1).remove(0), now).unwrap();
    let mut output = Vec::new();
    timeline
        .drain(now + Duration::from_millis(160), |frame| output.push(frame))
        .unwrap();
    assert!(
        output.is_empty(),
        "expired Opus was delivered as fresh audio"
    );
}

fn decode_fresh(packets: &[OpusFrame]) -> Vec<i16> {
    let mut decoder = codec::decoder().unwrap();
    let mut audio = Vec::new();
    for packet in packets {
        let mut pcm = [0; OPUS_SAMPLES];
        assert_eq!(
            decoder.decode(&packet.data, &mut pcm, false).unwrap(),
            OPUS_SAMPLES
        );
        audio.extend(pcm);
    }
    audio
}

#[test]
fn duplicate_packets_do_not_extend_the_99_100_ms_boundary() {
    let packets = opus_packets(1);
    for age in [99, 100] {
        let now = Instant::now();
        let mut raw = Timeline::default();
        let mut opus = OpusTimeline::new().unwrap();
        for at in [now, now + Duration::from_millis(90)] {
            raw.push(pcm(0), at);
            opus.push(packets[0].clone(), at).unwrap();
        }
        let mut samples = Vec::new();
        let mut decoded = Vec::new();
        let at = now + Duration::from_millis(age);
        raw.drain(at, |frame| samples.push(frame));
        opus.drain(at, |frame| decoded.extend(frame)).unwrap();
        if age == 99 {
            assert_eq!(samples, [pcm(0).pcm]);
            assert_eq!(decoded, decode_fresh(&packets));
        } else {
            assert!(samples.is_empty() && decoded.is_empty());
        }
        let expired = u64::from(age == 100);
        assert_eq!(
            (raw.stats.late, raw.stats.lost, raw.stats.resyncs),
            (1, expired, expired)
        );
        assert_eq!(
            (opus.stats.late, opus.stats.lost, opus.stats.resyncs),
            (1, expired, expired)
        );
    }
}

#[test]
fn expiry_skips_reordered_older_positions_and_keeps_the_fresh_suffix() {
    let packets = opus_packets(7);
    let now = Instant::now();
    let mut raw = Timeline::default();
    let mut opus = OpusTimeline::new().unwrap();
    // Packet 2 expires first. Packet 1 arrived more recently but is behind it.
    for (index, age) in [(2, 0), (1, 85), (4, 90)] {
        let at = now + Duration::from_millis(age);
        raw.push(pcm(index), at);
        opus.push(packets[index as usize].clone(), at).unwrap();
    }
    let resumed = now + Duration::from_millis(100);
    raw.drain(resumed, |_| panic!("premature PCM"));
    opus.drain(resumed, |_| panic!("premature Opus")).unwrap();
    // Packet 3 is before the surviving anchor. 5 and 6 are still reorderable.
    for index in [3, 6, 5] {
        raw.push(pcm(index), resumed);
        opus.push(packets[index as usize].clone(), resumed).unwrap();
    }
    let early = resumed + Duration::from_millis(19);
    raw.drain(early, |_| panic!("short PCM prefill"));
    opus.drain(early, |_| panic!("short Opus prefill")).unwrap();
    let ready = resumed + Duration::from_millis(20);
    let mut samples = Vec::new();
    let mut decoded = Vec::new();
    raw.drain(ready, |frame| samples.push(frame));
    opus.drain(ready, |frame| decoded.extend(frame)).unwrap();
    assert_eq!(samples, [pcm(4).pcm, pcm(5).pcm, pcm(6).pcm]);
    assert_eq!(decoded, decode_fresh(&packets[4..7]));
    assert_eq!(
        (raw.stats.resyncs, raw.stats.lost, raw.stats.late),
        (1, 3, 2)
    );
    assert_eq!(
        (opus.stats.resyncs, opus.stats.lost, opus.stats.late),
        (1, 3, 2)
    );
    assert_eq!((opus.stats.plc, opus.stats.fec), (0, 0));
}

#[test]
fn expired_gap_cannot_use_silence_fec_plc_or_previous_decoder_history() {
    let packets = opus_packets(9);
    // Expiry can be observed by an idle drain or the next packet first.
    for drain_first in [false, true] {
        let now = Instant::now();
        let mut raw = Timeline::default();
        let mut opus = OpusTimeline::new().unwrap();
        raw.push(pcm(0), now);
        opus.push(packets[0].clone(), now).unwrap();
        let played = now + Duration::from_millis(20);
        raw.drain(played, |_| {});
        opus.drain(played, |_| {}).unwrap();
        raw.push(pcm(3), played);
        opus.push(packets[3].clone(), played).unwrap();
        raw.drain(played, |_| panic!("gap concealed early"));
        opus.drain(played, |_| panic!("gap decoded early")).unwrap();
        let resumed = played + Duration::from_millis(160);
        if drain_first {
            for _ in 0..2 {
                raw.drain(resumed, |_| panic!("stale PCM"));
                opus.drain(resumed, |_| panic!("stale Opus")).unwrap();
            }
            assert_eq!((raw.stats.lost, opus.stats.lost), (3, 3));
        }
        for index in [6, 5, 3, 8, 7] {
            raw.push(pcm(index), resumed);
            opus.push(packets[index as usize].clone(), resumed).unwrap();
        }
        let mut samples = Vec::new();
        let mut decoded = Vec::new();
        for delay in [0, 19, 20, 60] {
            let at = resumed + Duration::from_millis(delay);
            raw.drain(at, |frame| samples.push(frame));
            opus.drain(at, |frame| decoded.extend(frame)).unwrap();
            if delay < 20 {
                assert!(samples.is_empty() && decoded.is_empty());
            }
        }
        assert_eq!(samples, [pcm(6).pcm, pcm(7).pcm, pcm(8).pcm]);
        assert_eq!(decoded, decode_fresh(&packets[6..9]));
        assert_eq!(
            (raw.stats.resyncs, raw.stats.lost, raw.stats.late),
            (1, 5, 2)
        );
        assert_eq!(
            (opus.stats.resyncs, opus.stats.lost, opus.stats.late),
            (1, 5, 2)
        );
        assert_eq!(
            (opus.stats.plc, opus.stats.fec, opus.stats.decode_errors),
            (0, 0, 0)
        );
    }
}

#[test]
fn epoch_arrival_before_idle_drain_cannot_reopen_an_expired_position() {
    let packets = opus_packets(5);
    let now = Instant::now();
    let mut opus = OpusTimeline::new().unwrap();
    opus.push(packets[2].clone(), now).unwrap();
    let resumed = now + Duration::from_millis(100);
    let mut overlap = packets[2].clone();
    overlap.epoch = overlap.capture_sample;
    // An ingress burst runs before the receiver calls drain. Switching epochs
    // must still respect the cutover that an idle drain would have committed.
    opus.push(overlap, resumed).unwrap();
    opus.drain(resumed + Duration::from_millis(20), |_| {
        panic!("overlap replayed")
    })
    .unwrap();
    assert_eq!(
        (opus.stats.resyncs, opus.stats.lost, opus.stats.late),
        (1, 1, 1)
    );
    let at = resumed + Duration::from_millis(30);
    opus.push(packets[4].clone(), at).unwrap();
    let mut actual = Vec::new();
    opus.drain(at + Duration::from_millis(20), |pcm| actual.extend(pcm))
        .unwrap();
    assert_eq!(actual, decode_fresh(&packets[4..]));
    assert_eq!(
        (opus.stats.resyncs, opus.stats.lost, opus.stats.late),
        (1, 2, 1)
    );
}

#[test]
fn expiry_preserves_the_absolute_cutover_but_new_epochs_can_reorder() {
    let packets = opus_packets(4);
    let now = Instant::now();
    let mut opus = OpusTimeline::new().unwrap();
    opus.push(packets[2].clone(), now).unwrap();
    let resumed = now + Duration::from_millis(100);
    opus.drain(resumed, |_| panic!("stale audio")).unwrap();
    let mut overlap = packets[2].clone();
    overlap.epoch = overlap.capture_sample;
    opus.push(overlap, resumed).unwrap();
    let mut encoder = PacketEncoder::new().unwrap();
    let muted: Vec<_> = (6..10)
        .filter_map(|i| {
            encoder
                .push_at(pcm(i), 1, true, now + Duration::from_millis(i * 10))
                .unwrap()
        })
        .collect();
    opus.push(muted[1].clone(), resumed).unwrap();
    opus.push(muted[0].clone(), resumed).unwrap();
    opus.push(packets[3].clone(), resumed).unwrap();
    let mut actual = Vec::new();
    opus.drain(resumed + Duration::from_millis(20), |frame| {
        actual.extend(frame)
    })
    .unwrap();
    assert_eq!(actual, vec![0; OPUS_SAMPLES * 2]);
    assert_eq!(
        (
            opus.stats.resyncs,
            opus.stats.lost,
            opus.stats.late,
            opus.stats.reordered
        ),
        (2, 1, 2, 1)
    );
}

#[test]
fn opus_resync_keeps_its_cutover_when_delayed_packets_arrive_during_prefill() {
    let packets = opus_packets(32);
    for anchor in [6, 25] {
        let now = Instant::now();
        let mut timeline = OpusTimeline::new().unwrap();
        timeline.push(packets[0].clone(), now).unwrap();
        timeline
            .drain(now + Duration::from_millis(20), |_| {})
            .unwrap();

        let resumed = now + Duration::from_secs(1);
        timeline.push(packets[anchor].clone(), resumed).unwrap();
        // These were in flight at cutover, within the ordinary reorder window.
        // They must not revive positions that resync has already discarded.
        for index in (anchor - 4..anchor).rev() {
            timeline.push(packets[index].clone(), resumed).unwrap();
        }
        // Reordering after the cutover remains useful and must still work.
        for index in [anchor + 2, anchor + 1] {
            timeline.push(packets[index].clone(), resumed).unwrap();
        }
        let mut actual = Vec::new();
        let ready = resumed + Duration::from_millis(20);
        timeline.drain(ready, |pcm| actual.extend(pcm)).unwrap();
        timeline.drain(ready, |pcm| actual.extend(pcm)).unwrap();

        assert_eq!(
            actual.len(),
            3 * OPUS_SAMPLES,
            "resync at {anchor} moved its cutover or lost current audio"
        );
        let mut decoder = codec::decoder().unwrap();
        let mut expected = Vec::new();
        for packet in &packets[anchor..anchor + 3] {
            let mut decoded = [0; OPUS_SAMPLES];
            decoder.decode(&packet.data, &mut decoded, false).unwrap();
            expected.extend(decoded);
        }
        assert_eq!(actual, expected, "discarded audio changed decoder history");
        assert_eq!(timeline.stats.lost, anchor as u64 - 1);
        assert_eq!(timeline.stats.late, 4);
        assert_eq!(timeline.stats.reordered, 1);
        assert_eq!(timeline.stats.resyncs, 1);
        assert_eq!(timeline.stats.decode_errors, 0);
    }
}

#[test]
fn pcm_resync_keeps_its_cutover_when_delayed_packets_arrive_during_prefill() {
    for anchor in [11, 100_000] {
        let now = Instant::now();
        let mut timeline = Timeline::default();
        timeline.push(pcm(0), now);
        timeline.drain(now + Duration::from_millis(20), |_| {});
        let resumed = now + Duration::from_secs(1);
        timeline.push(pcm(anchor), resumed);
        for index in (anchor - 9..anchor).rev() {
            timeline.push(pcm(index), resumed);
        }
        timeline.push(pcm(anchor + 2), resumed);
        timeline.push(pcm(anchor + 1), resumed);
        let mut actual = Vec::new();
        let ready = resumed + Duration::from_millis(20);
        timeline.drain(ready, |frame| actual.push(frame));
        timeline.drain(ready, |frame| actual.push(frame));
        assert_eq!(
            actual.len(),
            3,
            "resync at {anchor} moved its cutover or lost current audio"
        );
        assert_eq!(
            actual,
            (anchor..anchor + 3).map(|i| pcm(i).pcm).collect::<Vec<_>>()
        );
        assert_eq!(timeline.stats.lost, anchor - 1);
        assert_eq!(timeline.stats.late, 9);
        assert_eq!(timeline.stats.reordered, 1);
        assert_eq!(timeline.stats.resyncs, 1);
    }
}

#[test]
fn repeated_opus_resync_drops_old_audio_and_new_epoch_still_allows_startup_reordering() {
    let packets = opus_packets(32);
    let now = Instant::now();
    let mut timeline = OpusTimeline::new().unwrap();
    timeline.push(packets[0].clone(), now).unwrap();
    timeline
        .drain(now + Duration::from_millis(20), |_| {})
        .unwrap();
    let resumed = now + Duration::from_secs(1);
    for index in [6, 5, 12, 11, 10, 9, 8] {
        timeline.push(packets[index].clone(), resumed).unwrap();
    }
    let mut actual = Vec::new();
    timeline
        .drain(resumed + Duration::from_millis(20), |pcm| {
            actual.extend(pcm)
        })
        .unwrap();
    let mut decoder = codec::decoder().unwrap();
    let mut expected = [0; OPUS_SAMPLES];
    decoder
        .decode(&packets[12].data, &mut expected, false)
        .unwrap();
    assert_eq!(actual, expected, "discarded speech returned during prefill");
    assert_eq!(
        (
            timeline.stats.resyncs,
            timeline.stats.lost,
            timeline.stats.late
        ),
        (2, 11, 5)
    );

    // A new codec epoch uses its own indices, not the old resync floor of 12.
    // Receive its second packet first, then its first packet; both must play.
    let mut encoder = PacketEncoder::new().unwrap();
    let muted: Vec<_> = (33..37)
        .filter_map(|index| {
            encoder
                .push_at(pcm(index), 1, true, now + Duration::from_millis(index * 10))
                .unwrap()
        })
        .collect();
    let switched = resumed + Duration::from_millis(40);
    timeline.push(muted[1].clone(), switched).unwrap();
    timeline.push(muted[0].clone(), switched).unwrap();
    timeline.push(packets[13].clone(), switched).unwrap();
    actual.clear();
    timeline
        .drain(switched + Duration::from_millis(20), |pcm| {
            actual.extend(pcm)
        })
        .unwrap();
    assert_eq!(actual, vec![0; 2 * OPUS_SAMPLES]);
    assert_eq!(
        (
            timeline.stats.resyncs,
            timeline.stats.late,
            timeline.stats.reordered
        ),
        (3, 6, 1)
    );
    assert_eq!(timeline.stats.decode_errors, 0);
}

#[test]
fn repeated_pcm_resync_does_not_replay_discarded_audio_during_prefill() {
    let now = Instant::now();
    let mut timeline = Timeline::default();
    timeline.push(pcm(0), now);
    timeline.drain(now + Duration::from_millis(20), |_| {});
    let resumed = now + Duration::from_secs(1);
    for index in [11, 10, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12] {
        timeline.push(pcm(index), resumed);
    }
    let mut actual = Vec::new();
    timeline.drain(resumed + Duration::from_millis(20), |pcm| actual.push(pcm));
    assert_eq!(actual, vec![pcm(21).pcm]);
    assert_eq!(
        (
            timeline.stats.resyncs,
            timeline.stats.lost,
            timeline.stats.late
        ),
        (2, 20, 10)
    );
}
