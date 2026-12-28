use super::*;
use rand::SeedableRng;
use rand::rngs::StdRng;

fn ids(range: std::ops::Range<u64>) -> Vec<TrackId> {
    range.map(TrackId).collect()
}

fn rng() -> StdRng {
    StdRng::seed_from_u64(42)
}

fn drain(q: &mut Queue) -> Vec<u64> {
    std::iter::from_fn(|| q.advance()).map(|t| t.0).collect()
}

#[test]
fn plays_context_in_order_then_stops() {
    let mut q = Queue::default();
    assert_eq!(
        q.set_context(ids(0..4), 1, None, &mut rng()),
        Some(TrackId(1))
    );
    assert_eq!(drain(&mut q), vec![2, 3]);
    assert_eq!(q.current(), Some(TrackId(3)));
    assert_eq!(q.peek_next(), None);
}

#[test]
fn invalid_start_is_rejected() {
    let mut q = Queue::default();
    assert_eq!(q.set_context(ids(0..2), 5, None, &mut rng()), None);
    assert_eq!(q.set_context(Vec::new(), 0, None, &mut rng()), None);
    assert_eq!(q.current(), None);
}

#[test]
fn repeat_all_wraps_around() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 1, None, &mut rng());
    q.set_repeat(Repeat::All);
    let played: Vec<u64> = (0..5).filter_map(|_| q.advance()).map(|t| t.0).collect();
    assert_eq!(played, vec![2, 0, 1, 2, 0]);
    assert_eq!(
        q.upcoming_context(10),
        ids(1..3).into_iter().chain(ids(0..1)).collect::<Vec<_>>()
    );
}

#[test]
fn repeat_one_is_left_to_mpv() {
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    q.set_repeat(Repeat::One);
    assert_eq!(q.peek_next(), Some(TrackId(1)));
    assert_eq!(q.advance(), Some(TrackId(1)));
}

#[test]
fn manual_queue_has_priority_and_play_next_goes_first() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(100));
    q.add_to_queue(TrackId(101));
    q.play_next(TrackId(99));
    assert_eq!(q.peek_next(), Some(TrackId(99)));
    assert_eq!(drain(&mut q), vec![99, 100, 101, 1, 2]);
}

#[test]
fn enqueue_next_keeps_album_order_ahead_of_manual_queue() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(100));
    q.enqueue(&ids(10..13), true);
    assert_eq!(drain(&mut q), vec![10, 11, 12, 100, 1, 2]);
}

#[test]
fn enqueue_appends_album_in_order_after_manual_queue() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(100));
    q.enqueue(&ids(10..13), false);
    assert_eq!(drain(&mut q), vec![100, 10, 11, 12, 1, 2]);
}

#[test]
fn enqueue_changes_the_preloaded_next_track() {
    // The next track preloaded in mpv is no longer the right one: the actor must remove it.
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    assert_eq!(q.peek_next(), Some(TrackId(1)));
    q.enqueue(&ids(10..12), false);
    assert_eq!(q.peek_next(), Some(TrackId(10)));
    q.enqueue(&ids(20..22), true);
    assert_eq!(q.peek_next(), Some(TrackId(20)));
    assert_eq!(q.current(), Some(TrackId(0)));
}

/// #350: what is kept is what would play first, and a queue saved full is restored.
#[test]
fn enqueue_stops_at_the_limit() {
    let max = MANUAL_MAX as u64;
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    assert_eq!(q.enqueue(&ids(0..max - 1), false), MANUAL_MAX - 1);
    assert_eq!(q.enqueue(&ids(20_000..20_003), true), 1);
    assert_eq!(q.peek_next(), Some(TrackId(20_000)));
    assert_eq!(q.enqueue(&ids(30_000..30_001), false), 0);
    assert_eq!(q.enqueue(&ids(30_000..30_001), true), 0);
    assert_eq!(q.manual().count(), MANUAL_MAX);
    let saved = q.clone();
    assert!(q.sanitize_restored());
    assert_eq!(q, saved);
}

#[test]
fn enqueue_nothing_is_a_no_op() {
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    let before = q.clone();
    q.enqueue(&[], true);
    q.enqueue(&[], false);
    assert_eq!(q, before);
}

#[test]
fn remove_manual_entries_by_id() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.enqueue(&[TrackId(7), TrackId(8), TrackId(7), TrackId(9)], false);
    // One entry per requested id; the context is untouched.
    assert_eq!(
        q.remove_manual_ids(&[TrackId(7), TrackId(1), TrackId(9)]),
        2
    );
    assert_eq!(q.manual().map(|t| t.0).collect::<Vec<_>>(), vec![8, 7]);
    assert_eq!(q.peek_next(), Some(TrackId(8)));
}

#[test]
fn remove_manual_entry() {
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    q.add_to_queue(TrackId(100));
    q.add_to_queue(TrackId(101));
    assert!(q.remove_manual(0));
    assert!(!q.remove_manual(5));
    assert_eq!(q.manual().collect::<Vec<_>>(), vec![TrackId(101)]);
}

fn manual_ids(q: &Queue) -> Vec<u64> {
    q.manual().map(|t| t.0).collect()
}

#[test]
fn move_manual_down_and_up() {
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    q.enqueue(&ids(10..14), false);
    // Downwards: the entry ends up at index `to`.
    assert!(q.move_manual(0, 2));
    assert_eq!(manual_ids(&q), vec![11, 12, 10, 13]);
    // Upwards, to the front.
    assert!(q.move_manual(3, 0));
    assert_eq!(manual_ids(&q), vec![13, 11, 12, 10]);
    // Move up / down one notch.
    assert!(q.move_manual(2, 1));
    assert_eq!(manual_ids(&q), vec![13, 12, 11, 10]);
    assert!(q.move_manual(2, 3));
    assert_eq!(manual_ids(&q), vec![13, 12, 10, 11]);
    // The context is untouched.
    assert_eq!(drain(&mut q), vec![13, 12, 10, 11, 1]);
}

#[test]
fn move_manual_rejects_no_op_and_out_of_range() {
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    q.enqueue(&ids(10..13), false);
    let before = q.clone();
    assert!(!q.move_manual(1, 1));
    assert!(!q.move_manual(3, 0));
    assert!(!q.move_manual(0, 3));
    assert_eq!(q, before);
    let mut empty = Queue::default();
    assert!(!empty.move_manual(0, 0));
}

#[test]
fn move_manual_changes_next_only_through_the_head() {
    // The actor only removes the preloaded track if `peek_next` changes.
    let mut q = Queue::default();
    q.set_context(ids(0..2), 0, None, &mut rng());
    q.enqueue(&ids(10..14), false);
    q.move_manual(1, 3);
    assert_eq!(q.peek_next(), Some(TrackId(10)));
    q.move_manual(2, 0);
    assert_eq!(q.peek_next(), Some(TrackId(13)));
    q.move_manual(0, 3);
    assert_eq!(q.peek_next(), Some(TrackId(10)));
}

#[test]
fn shuffle_keeps_current_first_and_is_a_permutation() {
    let mut q = Queue::default();
    q.set_context(ids(0..20), 7, None, &mut rng());
    q.set_shuffle(true, &mut rng());
    assert_eq!(q.current(), Some(TrackId(7)));
    let mut rest = drain(&mut q);
    assert_eq!(rest.len(), 19);
    assert_ne!(rest, (0..20).filter(|&i| i != 7).collect::<Vec<_>>());
    rest.sort_unstable();
    assert_eq!(rest, (0..20).filter(|&i| i != 7).collect::<Vec<_>>());
}

#[test]
fn unshuffle_restores_original_order_at_current_track() {
    let mut q = Queue::default();
    q.set_context(ids(0..10), 0, None, &mut rng());
    q.set_shuffle(true, &mut rng());
    q.advance();
    q.advance();
    let current = q.current().map(|t| t.0).unwrap_or_default();
    q.set_shuffle(false, &mut rng());
    assert_eq!(q.current(), Some(TrackId(current)));
    assert_eq!(drain(&mut q), ((current + 1)..10).collect::<Vec<_>>());
}

#[test]
fn shuffled_context_starts_on_requested_track() {
    let mut q = Queue::default();
    q.set_shuffle(true, &mut rng());
    assert_eq!(
        q.set_context(ids(0..10), 4, None, &mut rng()),
        Some(TrackId(4))
    );
    assert_eq!(drain(&mut q).len(), 9);
}

#[test]
fn previous_then_next_returns_to_left_track() {
    let mut q = Queue::default();
    q.set_context(ids(0..5), 0, None, &mut rng());
    q.advance();
    q.advance(); // current: 2
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.previous(), None);
    assert_eq!(q.advance(), Some(TrackId(1)));
    assert_eq!(q.advance(), Some(TrackId(2)));
}

#[test]
fn previous_is_independent_of_shuffle() {
    let mut q = Queue::default();
    q.set_context(ids(0..10), 0, None, &mut rng());
    q.advance();
    q.advance(); // historique : 0, 1 ; courant : 2
    q.set_shuffle(true, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(q.previous(), Some(TrackId(0)));
}

#[test]
fn previous_from_manual_track_requeues_it() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.play_next(TrackId(50));
    assert_eq!(q.advance(), Some(TrackId(50)));
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.peek_next(), Some(TrackId(50)));
}

#[test]
fn previous_into_replaced_context_keeps_cursor() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 2, None, &mut rng());
    q.set_context(ids(10..13), 0, None, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(2)));
    // "Next" returns to the track that was left (the cursor stayed on it), then continues.
    assert_eq!(q.advance(), Some(TrackId(10)));
    assert_eq!(q.advance(), Some(TrackId(11)));
}

/// gitea#166: going back through the history of a replaced context put every track left behind
/// into the manual queue for good: they then came before any new list.
#[test]
fn titles_recalled_by_previous_return_with_next_then_drop_with_new_context() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.advance();
    q.advance(); // historique : 0, 1 ; courant : 2
    q.set_context(ids(10..13), 0, None, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(2)));
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(q.previous(), Some(TrackId(0)));
    // "Next" returns to the starting point, without skipping track 10, then follows the context.
    assert_eq!(drain(&mut q), vec![1, 2, 10, 11, 12]);

    q.set_context(ids(0..3), 0, None, &mut rng());
    q.play_next(TrackId(50));
    q.set_context(ids(10..13), 0, None, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.manual().map(|t| t.0).collect::<Vec<_>>(), vec![10, 50]);
    // A new list discards the recalled tracks, not those added by the user.
    q.set_context(ids(20..23), 0, None, &mut rng());
    assert_eq!(q.manual().map(|t| t.0).collect::<Vec<_>>(), vec![50]);
    assert_eq!(drain(&mut q), vec![50, 21, 22]);
}

/// #384: the list holds the same track twice, Previous took the first one for the other.
#[test]
fn previous_returns_to_the_right_one_of_two_identical_tracks() {
    let list = || [1, 2, 1, 3, 4].map(TrackId).to_vec();
    let mut q = Queue::default();
    q.set_context(list(), 0, None, &mut rng());
    (0..3).for_each(|_| assert!(q.advance().is_some()));
    assert_eq!(q.current(), Some(TrackId(3)));
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(drain(&mut q), vec![3, 4]);

    // From any track, whatever the play order, even once it changed.
    for shuffle in [false, true] {
        let mut q = Queue::default();
        q.set_shuffle(shuffle, &mut rng());
        q.set_context(list(), 0, None, &mut rng());
        let played = Vec::from_iter(q.play_order(10).iter().map(|t| t.0));
        drain(&mut q);
        for step in (0..played.len() - 1).rev() {
            assert_eq!(q.previous(), Some(TrackId(played[step])));
            assert_eq!(drain(&mut q.clone()), played[step + 1..]);
        }
    }
    let mut q = Queue::default();
    q.set_context(list(), 2, None, &mut rng());
    q.advance(); // history: the second 1; current: 3
    q.set_shuffle(true, &mut rng());
    q.set_shuffle(false, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(drain(&mut q), vec![3, 4]);
}

/// #384: a track of the previous list was taken for the one of the new list, and everything
/// before it was skipped.
#[test]
fn previous_into_a_replaced_list_that_shares_a_track_skips_nothing() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    let new = [5, 6, 0, 7].map(TrackId).to_vec();
    q.set_context(new, 0, Some(PlaySource::LikedTracks), &mut rng());
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.source(), None);
    assert_eq!(drain(&mut q), vec![5, 6, 0, 7]);

    // The same list, started again further back.
    let mut q = Queue::default();
    q.set_context(ids(0..5), 3, None, &mut rng());
    q.set_context(ids(0..5), 1, None, &mut rng());
    assert_eq!(q.previous(), Some(TrackId(3)));
    assert_eq!(drain(&mut q), vec![1, 2, 3, 4]);
}

/// #384: a radio may hold a track heard long ago (`RADIO_RECENT`).
#[test]
fn previous_past_the_start_of_a_radio_skips_nothing() {
    let mut q = Queue::default();
    q.set_context(ids(0..150), 0, None, &mut rng());
    drain(&mut q);
    assert!(q.extend_with_radio(TrackId(149), &[3, 200, 201].map(TrackId)));
    while q.current() != Some(TrackId(3)) {
        assert!(q.previous().is_some());
    }
    let next: Vec<u64> = (4..150).chain([3, 200, 201]).collect();
    assert_eq!(drain(&mut q), next);
}

/// #384: a track recalled while the cursor is on another one with the same id does not take
/// its place in the list.
#[test]
fn recalled_track_is_not_taken_for_an_identical_one() {
    let mut q = Queue::default();
    q.set_context([1, 2, 1].map(TrackId).to_vec(), 2, None, &mut rng());
    q.set_repeat(Repeat::All);
    q.add_to_queue(TrackId(50));
    q.advance();
    assert_eq!(q.advance(), Some(TrackId(1))); // the first one, back at the start
    q.set_repeat(Repeat::Off);
    q.previous();
    assert_eq!(q.previous(), Some(TrackId(1))); // the last one
    assert_eq!(drain(&mut q), vec![50, 1]);
    q.add_to_queue(TrackId(60));
    q.advance();
    assert_eq!(q.previous(), Some(TrackId(1)));
    assert_eq!(drain(&mut q), vec![60]);
}

/// #382: going back past a track of the manual queue, then forward again, played the track of
/// the list that follows it twice.
#[test]
fn previous_across_a_manual_track_does_not_repeat_the_next_one() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(50));
    assert_eq!(q.advance(), Some(TrackId(50)));
    assert_eq!(q.advance(), Some(TrackId(1)));
    assert_eq!(q.previous(), Some(TrackId(50)));
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(drain(&mut q), vec![50, 1, 2]);
}

/// #382: Previous then Next across several manual tracks in a row goes over the same tracks and
/// ends in the same state, however far back.
#[test]
fn previous_then_next_walks_the_same_tracks_across_manual_ones() {
    for shuffle in [false, true] {
        for repeat in [Repeat::Off, Repeat::All] {
            let mut q = Queue::default();
            q.set_shuffle(shuffle, &mut rng());
            q.set_repeat(repeat);
            q.set_context(ids(0..4), 0, None, &mut rng());
            if repeat == Repeat::All {
                // From the last track: the list goes back to its start after the manual ones.
                (0..3).for_each(|_| assert!(q.advance().is_some()));
                assert!(q.at_end());
            }
            let mut played = Vec::from_iter(q.current());
            q.enqueue(&ids(50..53), false);
            played.extend((0..5).filter_map(|_| q.advance()));
            assert_eq!(played.len(), 6);
            assert_eq!(played[1..4], ids(50..53));

            let end = q.clone();
            for left in (0..played.len() - 1).rev() {
                for step in (left..played.len() - 1).rev() {
                    assert_eq!(q.previous(), Some(played[step]));
                    assert_eq!(q.play_order(played.len() - step), played[step..]);
                }
                for &id in &played[left + 1..] {
                    assert_eq!(q.advance(), Some(id));
                }
                assert_eq!(q, end, "shuffle {shuffle}, {repeat:?}, back to {left}");
            }
        }
    }
}

/// #382: manual tracks between several tracks of the list come before it once back at its start
/// (the manual queue has priority), but nothing plays twice, nothing is lost, and the queue
/// shows what will play.
#[test]
fn previous_across_scattered_manual_tracks_repeats_and_loses_nothing() {
    for shuffle in [false, true] {
        let mut q = Queue::default();
        q.set_shuffle(shuffle, &mut rng());
        let mut played = Vec::from_iter(q.set_context(ids(0..4), 0, None, &mut rng()));
        for queued in [ids(50..52), ids(60..61), vec![], ids(70..71)] {
            q.enqueue(&queued, false);
            played.extend((0..=queued.len()).filter_map(|_| q.advance()));
        }
        assert_eq!(played.len(), 8);
        for step in (0..played.len() - 1).rev() {
            assert_eq!(q.previous(), Some(played[step]));
            let shown = q.play_order(100);
            let next: Vec<TrackId> = shown[1..].to_vec();
            assert_eq!(
                drain(&mut q.clone()),
                Vec::from_iter(next.iter().map(|t| t.0))
            );
            let sorted = |tracks: &[TrackId]| {
                let mut ids = Vec::from_iter(tracks.iter().map(|t| t.0));
                ids.sort_unstable();
                ids
            };
            assert_eq!(sorted(&shown), sorted(&played[step..]));
        }
    }
}

/// #382: a recalled track is only dropped when the cursor leads to it.
#[test]
fn recalled_track_behind_the_cursor_stays_until_shuffle_moves_it_ahead() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(50));
    q.advance();
    q.advance(); // history: 0, 50; current: 1
    q.set_shuffle(true, &mut rng()); // 1 comes first
    q.previous();
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(manual_ids(&q), vec![50, 1]);

    let played = drain(&mut q.clone());
    assert_eq!(played[..2], [50, 1]);
    assert!(!played[2..].contains(&1));

    // Back in the original order, 1 follows 0 again.
    q.set_shuffle(false, &mut rng());
    assert_eq!(drain(&mut q), vec![50, 1, 2]);
}

/// #382: with repeat All, the cursor leads to every track of the list.
#[test]
fn jump_to_upcoming_drops_a_recalled_track_the_cursor_leads_to() {
    let mut q = Queue::default();
    q.set_context(ids(0..4), 0, None, &mut rng());
    q.set_repeat(Repeat::All);
    q.add_to_queue(TrackId(50));
    q.advance();
    q.advance(); // current: 1
    q.add_to_queue(TrackId(60));
    assert_eq!(q.previous(), Some(TrackId(50)));
    assert_eq!(manual_ids(&q), vec![1, 60]);
    // Next: 2, 3, 0, 1.
    assert_eq!(
        q.jump_to(QueuePart::Upcoming, 2, TrackId(0)),
        Some(TrackId(0))
    );
    let played: Vec<u64> = (0..4).filter_map(|_| q.advance()).map(|t| t.0).collect();
    assert_eq!(played, vec![60, 1, 2, 3]);
}

/// #382: repeat All makes the cursor lead to every track of the list, those behind it included.
#[test]
fn repeat_all_drops_the_recalled_tracks_behind_the_cursor() {
    // Behind it because shuffle was turned on.
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.add_to_queue(TrackId(50));
    q.advance();
    q.advance(); // current: 1
    q.set_shuffle(true, &mut rng());
    q.previous();
    q.previous();
    assert_eq!(manual_ids(&q), vec![50, 1]);
    q.set_repeat(Repeat::All);
    assert_eq!(manual_ids(&q), vec![50]);

    // Behind it because of a jump in the list.
    let mut q = Queue::default();
    q.set_context(ids(0..4), 0, None, &mut rng());
    q.add_to_queue(TrackId(50));
    q.advance();
    q.advance(); // current: 1
    q.previous();
    q.jump_to(QueuePart::Upcoming, 0, TrackId(2));
    assert_eq!(manual_ids(&q), vec![1]);
    q.set_repeat(Repeat::All);
    assert_eq!(q.play_order(5), [2, 3, 0, 1, 2].map(TrackId));
}

/// #382: same with a manual track playing, except for the track under the cursor, which Next
/// returns to.
#[test]
fn recalled_tracks_are_dropped_while_a_manual_one_plays() {
    let mut q = Queue::default();
    q.set_context(ids(0..4), 0, None, &mut rng());
    for queued in [50, 60] {
        q.add_to_queue(TrackId(queued));
        q.advance();
        q.advance();
    }
    assert_eq!(q.current(), Some(TrackId(2))); // history: 0, 50, 1, 60
    q.set_shuffle(true, &mut rng()); // 2 comes first
    for id in [60, 1, 50] {
        assert_eq!(q.previous(), Some(TrackId(id)));
    }
    assert_eq!(manual_ids(&q), vec![1, 60, 2]);

    let mut unshuffled = q.clone();
    unshuffled.set_shuffle(false, &mut rng());
    assert_eq!(drain(&mut unshuffled), vec![1, 60, 2, 3]);

    q.set_repeat(Repeat::All);
    assert_eq!(manual_ids(&q), vec![1, 60]);
    let played = Vec::from_iter((0..5).filter_map(|_| q.advance()).map(|t| t.0));
    assert_eq!(played[..2], [1, 60]);
    let mut rest = played[2..].to_vec();
    rest.sort_unstable();
    assert_eq!(rest, vec![0, 2, 3]);
}

/// #382: whatever is done to the queue, a recalled track is never also further on in the list,
/// and the track under the cursor stays recalled as long as a track from elsewhere plays.
#[test]
fn a_recalled_track_is_never_also_ahead_in_the_list() {
    let mut suggested = 0;
    for seed in 0..300 {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut q = Queue::default();
        q.set_shuffle(rng.random_bool(0.5), &mut rng);
        q.set_suggests(true);
        let every = 1 + seed as u32 % 3;
        // Every other time, a list that holds the same tracks twice (#384).
        let list = [ids(0..6), [0, 1, 0, 2, 1, 3].map(TrackId).to_vec()];
        q.set_context(list[seed as usize % 2].clone(), 0, None, &mut rng);
        for step in 0..60 {
            let back_from = q.current.filter(|c| c.in_context());
            // A suggestion is seldom expected (#379): often answered when it is.
            let op = if q.wants_suggestion(every) && rng.random_bool(0.5) {
                12
            } else {
                rng.random_range(0..12)
            };
            match op {
                0..=3 => drop(q.advance()),
                4..=7 => drop(q.previous()),
                8 => drop(q.enqueue(&[TrackId(100 + step)], rng.random_bool(0.5))),
                9 => q.set_shuffle(!q.shuffle(), &mut rng),
                10 => q.set_repeat([Repeat::Off, Repeat::All, Repeat::One][step as usize % 3]),
                12 => {
                    if let Some(seed) = q.current() {
                        let one = [TrackId(200 + step)];
                        suggested += u32::from(q.suggest(every, seed, &one, &mut rng));
                    }
                }
                _ => {
                    let upcoming = q.upcoming_context(100);
                    if !upcoming.is_empty() {
                        let i = rng.random_range(0..upcoming.len());
                        q.jump_to(QueuePart::Upcoming, i, upcoming[i]);
                    }
                }
            }
            let on_cursor = q.current.is_some_and(Entry::in_context);
            let next_returns_to = q.order.get(q.pos).copied().filter(|_| !on_cursor);
            for e in q.manual.iter().filter(|e| e.in_context()) {
                assert!(
                    e.index == next_returns_to || !q.upcoming().any(|i| e.index == Some(i)),
                    "seed {seed}, step {step}, operation {op}: {q:?}"
                );
            }
            // Back on a suggestion, the user's tracks come before the one left (#379).
            let on_suggestion = q.suggestion_playing() && q.manual().next().is_some();
            if let (4..=7, false, false, Some(left)) = (op, on_cursor, on_suggestion, back_from) {
                assert_eq!(q.peek_next(), Some(left.id), "seed {seed}, step {step}");
            }
        }
    }
    assert!(suggested > 100, "only {suggested} suggestions");
}

#[test]
fn previous_after_clear_then_new_list_plays_the_list() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.advance(); // current: 1
    assert!(q.clear_upcoming());
    assert_eq!(q.previous(), Some(TrackId(0)));
    q.set_context(ids(10..13), 1, None, &mut rng());
    assert_eq!(q.peek_next(), Some(TrackId(12)));
}

#[test]
fn reads_queue_saved_before_origin() {
    let json = r#"{"context":[0,1,2],"order":[0,1,2],"pos":1,"manual":[60],
        "history":[{"id":0,"from_context":true}],"current":{"id":50,"from_context":false},
        "repeat":"off","shuffle":false}"#;
    let mut q: Queue = serde_json::from_str(json).unwrap();
    assert_eq!(q.current(), Some(TrackId(50)));
    // Old format: false = manual queue, put back at the front by "Previous"; a plain id in
    // the manual queue = added by the user, kept by a new list.
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.manual().map(|t| t.0).collect::<Vec<_>>(), vec![50, 60]);
    q.set_context(ids(10..12), 0, None, &mut rng());
    assert_eq!(q.manual().map(|t| t.0).collect::<Vec<_>>(), vec![50, 60]);
}

/// #384: a queue saved before has no index, the first track with the same id is taken. The other
/// way, an older version only knows these origins, and ignores the fields it does not know.
#[test]
fn context_index_is_optional_in_a_saved_queue() {
    let mut q = Queue::default();
    q.set_context([1, 2, 1, 3].map(TrackId).to_vec(), 2, None, &mut rng());
    q.add_to_queue(TrackId(50));
    q.advance();
    q.add_to_queue(TrackId(60));
    let mut json = serde_json::to_value(&q).unwrap();
    assert_eq!(
        json["history"],
        serde_json::json!([{"id": 1, "origin": "context", "index": 2}])
    );
    assert_eq!(
        json["current"],
        serde_json::json!({"id": 50, "origin": "manual"})
    );
    json["history"][0]["from_a_later_version"] = true.into();
    let mut back: Queue = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, q);
    assert_eq!(back.previous(), Some(TrackId(1)));
    assert_eq!(drain(&mut back), vec![50, 60, 3]);

    json["history"][0].as_object_mut().unwrap().remove("index");
    let mut old: Queue = serde_json::from_value(json).unwrap();
    assert_eq!(old.previous(), Some(TrackId(1)));
    assert_eq!(drain(&mut old), vec![50, 60, 2, 1, 3]);
}

#[test]
fn serde_roundtrip() {
    let mut q = Queue::default();
    q.set_context(ids(0..5), 1, None, &mut rng());
    q.add_to_queue(TrackId(9));
    q.set_repeat(Repeat::All);
    let json = serde_json::to_string(&q).unwrap();
    let back: Queue = serde_json::from_str(&json).unwrap();
    assert_eq!(back, q);
}

#[test]
fn clear_upcoming_keeps_current_and_history() {
    let mut q = Queue::default();
    q.set_context(ids(0..5), 0, None, &mut rng());
    q.advance();
    q.add_to_queue(TrackId(100));
    q.set_repeat(Repeat::All);
    assert!(q.clear_upcoming());
    assert_eq!(q.current(), Some(TrackId(1)));
    assert_eq!(q.manual().count(), 0);
    assert!(q.upcoming_context(10).is_empty());
    assert_eq!(q.peek_next(), None);
    assert_eq!(q.advance(), None);
    assert_eq!(q.current(), Some(TrackId(1)));
    // The history stays: "Previous" goes back to track 0, "Next" returns to the track that was left.
    assert_eq!(q.previous(), Some(TrackId(0)));
    assert_eq!(q.advance(), Some(TrackId(1)));
    assert!(!q.clear_upcoming());
}

#[test]
fn clear_upcoming_then_new_items_play_normally() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.set_shuffle(true, &mut rng());
    assert!(q.clear_upcoming());
    q.set_shuffle(false, &mut rng());
    q.add_to_queue(TrackId(7));
    assert_eq!(drain(&mut q), vec![7]);
    assert_eq!(
        q.set_context(ids(10..12), 0, None, &mut rng()),
        Some(TrackId(10))
    );
    assert_eq!(drain(&mut q), vec![11]);
}

// --- Automatic radio (gitea#78) ---------------------------------------------------------

/// 3-track album played to the last track.
fn finished_album() -> Queue {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    drain(&mut q);
    q
}

#[test]
fn radio_extends_an_exhausted_queue_without_recent_tracks() {
    let mut q = finished_album();
    assert!(q.wants_radio());
    // Current track, history and duplicates dropped.
    let radio = [2, 20, 0, 21, 20, 1, 22].map(TrackId);
    assert!(q.extend_with_radio(TrackId(2), &radio));
    assert_eq!(q.radio(), Some(TrackId(2)));
    assert_eq!(q.current(), Some(TrackId(2)));
    assert_eq!(q.peek_next(), Some(TrackId(20)));
    assert_eq!(q.upcoming_context(10), ids(20..23));
    assert!(!q.wants_radio());
    assert_eq!(drain(&mut q), vec![20, 21, 22]);
    // End of the radio: it can be extended in turn.
    assert!(q.wants_radio());
}

#[test]
fn radio_keeps_previous_coherent() {
    let mut q = finished_album();
    assert!(q.extend_with_radio(TrackId(2), &ids(20..22)));
    assert_eq!(q.advance(), Some(TrackId(20)));
    // Back to the starting track, then "Next" goes on to the radio again.
    assert_eq!(q.previous(), Some(TrackId(2)));
    assert_eq!(q.advance(), Some(TrackId(20)));
    assert_eq!(q.previous(), Some(TrackId(2)));
    assert_eq!(q.previous(), Some(TrackId(1)));
}

#[test]
fn radio_is_refused_when_the_queue_moved_on() {
    // Current track changed during the request.
    let mut q = finished_album();
    assert!(!q.extend_with_radio(TrackId(1), &ids(20..22)));
    // A track added to the queue in the meantime.
    q.add_to_queue(TrackId(9));
    assert!(!q.wants_radio());
    assert!(!q.extend_with_radio(TrackId(2), &ids(20..22)));
    // Nothing new in the radio.
    let mut q = finished_album();
    assert!(!q.extend_with_radio(TrackId(2), &ids(0..3)));
    assert_eq!(q.radio(), None);
    assert_eq!(q.peek_next(), None);
}

#[test]
fn repeat_takes_priority_over_radio() {
    let mut q = finished_album();
    q.set_repeat(Repeat::All);
    assert!(!q.wants_radio());
    assert!(!q.extend_with_radio(TrackId(2), &ids(20..22)));
    q.set_repeat(Repeat::One);
    assert!(!q.wants_radio());
    // Repeat All after a "Clear queue": nothing follows, but no radio.
    q.set_repeat(Repeat::All);
    q.clear_upcoming();
    assert_eq!(q.peek_next(), None);
    assert!(!q.wants_radio());
}

#[test]
fn new_context_or_clear_ends_the_radio() {
    let mut q = finished_album();
    assert!(q.extend_with_radio(TrackId(2), &ids(20..22)));
    assert!(q.clear_upcoming());
    assert_eq!(q.radio(), None);
    let mut q = finished_album();
    assert!(q.extend_with_radio(TrackId(2), &ids(20..22)));
    q.set_context(ids(10..12), 0, None, &mut rng());
    assert_eq!(q.radio(), None);
    assert_eq!(drain(&mut q), vec![11]);
}

#[test]
fn saved_queue_without_radio_field_is_read() {
    let q = finished_album();
    let mut json = serde_json::to_value(&q).unwrap();
    json.as_object_mut().unwrap().remove("radio");
    let back: Queue = serde_json::from_value(json).unwrap();
    assert_eq!(back, q);
}

#[test]
fn source_follows_the_current_track() {
    let album = PlaySource::Album {
        id: 1,
        title: "Discovery".into(),
    };
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, Some(album.clone()), &mut rng());
    assert_eq!(q.source(), Some(&album));

    // A manual-queue track does not come from the album.
    q.play_next(TrackId(9));
    q.advance();
    assert_eq!(q.source(), None);
    q.advance();
    assert_eq!(q.source(), Some(&album));

    // "Clear queue" detaches the current track from the context.
    q.clear_upcoming();
    assert_eq!(q.source(), None);

    // A new context without a source does not inherit the old one.
    q.set_context(ids(0..3), 0, Some(album), &mut rng());
    q.set_context(ids(5..7), 0, None, &mut rng());
    assert_eq!(q.source(), None);
}

#[test]
fn source_is_dropped_by_radio_and_restored_from_disk() {
    let source = PlaySource::LikedTracks;
    let mut q = Queue::default();
    q.set_context(ids(0..1), 0, Some(source.clone()), &mut rng());
    let saved = serde_json::to_string(&q).unwrap();
    let restored: Queue = serde_json::from_str(&saved).unwrap();
    assert_eq!(restored.source(), Some(&source));

    assert!(q.extend_with_radio(TrackId(0), &ids(10..12)));
    assert_eq!(q.source(), None);
    // The starting track still comes from the old context; what follows comes from the radio.
    assert_eq!(q.radio_playing(), None);
    q.advance();
    assert_eq!(q.radio_playing(), Some(TrackId(0)));
    q.play_next(TrackId(20));
    q.advance();
    assert_eq!(q.radio_playing(), None);
}

#[test]
fn jump_to_manual_entry_drops_the_ones_before_it() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 0, None, &mut rng());
    q.enqueue(&ids(50..54), false);
    assert_eq!(
        q.jump_to(QueuePart::Manual, 2, TrackId(52)),
        Some(TrackId(52))
    );
    assert_eq!(drain(&mut q), vec![53, 1, 2]);
    // Skipped tracks are not in the history.
    let mut back = Vec::new();
    while let Some(t) = q.previous() {
        back.push(t.0);
    }
    assert_eq!(back, vec![1, 53, 52, 0]);
}

#[test]
fn jump_to_upcoming_keeps_manual_queue_and_skips_history() {
    let mut q = Queue::default();
    q.set_context(ids(0..6), 1, None, &mut rng());
    q.add_to_queue(TrackId(50));
    // Rest of the context: 2, 3, 4, 5.
    assert_eq!(
        q.jump_to(QueuePart::Upcoming, 2, TrackId(4)),
        Some(TrackId(4))
    );
    assert_eq!(q.current(), Some(TrackId(4)));
    assert_eq!(q.upcoming_context(10), ids(5..6));
    assert_eq!(drain(&mut q), vec![50, 5]);
    assert_eq!(q.previous(), Some(TrackId(50)));
    assert_eq!(q.previous(), Some(TrackId(4)));
    assert_eq!(q.previous(), Some(TrackId(1)));
}

#[test]
fn jump_to_upcoming_follows_shuffle_and_repeat_all() {
    let mut q = Queue::default();
    q.set_context(ids(0..8), 3, None, &mut rng());
    q.set_shuffle(true, &mut rng());
    let upcoming = q.upcoming_context(10);
    assert_eq!(
        q.jump_to(QueuePart::Upcoming, 4, upcoming[4]),
        Some(upcoming[4])
    );
    assert_eq!(q.upcoming_context(10), upcoming[5..].to_vec());

    let mut q = Queue::default();
    q.set_context(ids(0..4), 2, None, &mut rng());
    q.set_repeat(Repeat::All);
    // Next: 3, then 0, 1, 2 after wrapping around to the start.
    assert_eq!(
        q.jump_to(QueuePart::Upcoming, 2, TrackId(1)),
        Some(TrackId(1))
    );
    assert_eq!(q.peek_next(), Some(TrackId(2)));
}

#[test]
fn jump_to_a_moved_entry_does_nothing() {
    let mut q = Queue::default();
    q.set_context(ids(0..4), 0, None, &mut rng());
    q.enqueue(&ids(50..52), false);
    assert_eq!(q.jump_to(QueuePart::Manual, 0, TrackId(51)), None);
    assert_eq!(q.jump_to(QueuePart::Manual, 5, TrackId(50)), None);
    assert_eq!(q.jump_to(QueuePart::Upcoming, 0, TrackId(2)), None);
    assert_eq!(q.jump_to(QueuePart::Upcoming, 3, TrackId(3)), None);
    assert_eq!(q.current(), Some(TrackId(0)));
    assert_eq!(drain(&mut q), vec![50, 51, 1, 2, 3]);
}

#[test]
fn play_order_is_current_then_manual_then_context_capped() {
    let mut q = Queue::default();
    q.set_context(ids(0..5), 1, None, &mut rng());
    q.add_to_queue(TrackId(10));
    q.play_next(TrackId(11));
    let order: Vec<u64> = q.play_order(100).iter().map(|t| t.0).collect();
    assert_eq!(order, vec![1, 11, 10, 2, 3, 4]);
    let order: Vec<u64> = q.play_order(4).iter().map(|t| t.0).collect();
    assert_eq!(order, vec![1, 11, 10, 2]);
    assert_eq!(q.play_order(2).len(), 2);
}

#[test]
fn at_end_ignores_repeat_all_and_waits_for_the_manual_queue() {
    let mut q = Queue::default();
    q.set_context(ids(0..3), 1, None, &mut rng());
    q.set_repeat(Repeat::All);
    assert!(!q.at_end());
    q.advance();
    assert!(
        q.at_end(),
        "last track: wrapping around to the start does not count"
    );
    q.add_to_queue(TrackId(9));
    assert!(!q.at_end(), "the manual queue is still to be played");
    assert_eq!(q.advance(), Some(TrackId(9)));
    assert!(q.at_end());
}

#[test]
fn at_end_follows_the_shuffled_order() {
    let mut q = Queue::default();
    q.set_shuffle(true, &mut rng());
    q.set_context(ids(0..5), 2, None, &mut rng());
    for _ in 0..4 {
        assert!(!q.at_end());
        q.advance();
    }
    assert!(q.at_end());
    assert_eq!(q.peek_next(), None);
}

#[test]
fn empty_queue_is_at_end() {
    assert!(Queue::default().at_end());
}
