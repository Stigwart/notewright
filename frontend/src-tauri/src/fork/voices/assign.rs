//! FORK: CT-13 - from "who spoke when" to a speaker number per transcript
//! line. No audio, database or app here.

use std::collections::HashMap;

/// A stretch of speech by one speaker, as the helper reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Turn {
    pub start: f64,
    pub end: f64,
    pub speaker: i32,
}

/// A transcript line, in seconds from the start of the recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub id: String,
    pub start: f64,
    pub end: f64,
}

/// A line that no turn overlaps takes the nearest turn within this many seconds.
const NEAR_SECONDS: f64 = 1.0;
/// A "speaker" heard for less than this in the whole recording is noise or a
/// cough, not a person: its turns are ignored.
const MIN_SPEAKER_SECONDS: f64 = 3.0;
/// The same for a "speaker" with less than this share of all the speech. On
/// a real 39-minute call with four people, the stray fragments were 3 to 22
/// seconds each (1% at most) and the quietest real person had 109 seconds (5%).
const MIN_SPEAKER_SHARE: f64 = 0.02;
/// A named speaker's name moves to the new speaker that covers at least this
/// share of what the named speaker said.
const SAME_SPEAKER_SHARE: f64 = 0.5;

fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

fn speaker_of(line: &Line, turns: &[Turn]) -> Option<i32> {
    let mut heard: HashMap<i32, f64> = HashMap::new();
    for turn in turns {
        let shared = overlap((line.start, line.end), (turn.start, turn.end));
        if shared > 0.0 {
            *heard.entry(turn.speaker).or_default() += shared;
        }
    }
    if let Some((speaker, _)) = heard
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
    {
        return Some(speaker);
    }
    let gap = |turn: &Turn| (turn.start - line.end).max(line.start - turn.end).max(0.0);
    turns
        .iter()
        .min_by(|a, b| gap(a).total_cmp(&gap(b)))
        .filter(|turn| gap(turn) <= NEAR_SECONDS)
        .map(|turn| turn.speaker)
}

/// The turns of speakers heard for long enough to be people, in time order.
fn real_turns(turns: &[Turn]) -> Vec<Turn> {
    let mut heard: HashMap<i32, f64> = HashMap::new();
    for turn in turns {
        *heard.entry(turn.speaker).or_default() += (turn.end - turn.start).max(0.0);
    }
    let least = MIN_SPEAKER_SECONDS.max(heard.values().sum::<f64>() * MIN_SPEAKER_SHARE);
    let mut real: Vec<Turn> = turns
        .iter()
        .filter(|turn| heard[&turn.speaker] >= least)
        .cloned()
        .collect();
    real.sort_by(|a, b| a.start.total_cmp(&b.start));
    real
}

/// No transcript line is made shorter than this by a cut.
const MIN_PIECE_SECONDS: f64 = 1.0;

/// Where a stretch of speech (`start` to `end`, in seconds) should be cut so
/// that each piece has one speaker: between one speaker's turn and the next
/// one's. Transcript lines are otherwise cut only at pauses, and people often
/// answer each other without one.
pub fn cut_points(start: f64, end: f64, turns: &[Turn]) -> Vec<f64> {
    let turns = real_turns(turns);
    let mut cuts: Vec<f64> = Vec::new();
    for pair in turns.windows(2) {
        let (earlier, later) = (&pair[0], &pair[1]);
        if earlier.speaker == later.speaker {
            continue;
        }
        // In the gap between the two; where they overlap, where the new one starts.
        let cut = if later.start >= earlier.end {
            (earlier.end + later.start) / 2.0
        } else {
            later.start
        };
        let after_last = cuts.last().copied().unwrap_or(start);
        if cut - after_last >= MIN_PIECE_SECONDS && end - cut >= MIN_PIECE_SECONDS {
            cuts.push(cut);
        }
    }
    cuts
}

/// Line id -> speaker number, 1, 2, 3... in the order the speakers first
/// talk. Empty when fewer than two speakers are heard in the lines: one
/// speaker needs no number.
pub fn assign(lines: &[Line], turns: &[Turn]) -> Vec<(String, i64)> {
    let turns = real_turns(turns);
    let turns = turns.as_slice();
    let mut ordered: Vec<&Line> = lines.iter().collect();
    ordered.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut numbers: HashMap<i32, i64> = HashMap::new();
    let mut assigned = Vec::new();
    for line in ordered {
        let Some(speaker) = speaker_of(line, turns) else {
            continue;
        };
        let next = numbers.len() as i64 + 1;
        let voice = *numbers.entry(speaker).or_insert(next);
        assigned.push((line.id.clone(), voice));
    }
    if numbers.len() < 2 {
        return Vec::new();
    }
    assigned
}

/// A line as it was labelled (`before`) or is labelled now (`after`).
#[derive(Debug, Clone, PartialEq)]
pub struct Spoken {
    pub start: f64,
    pub end: f64,
    pub voice: i64,
}

/// The speakers were separated again (the meeting was re-transcribed): the
/// numbers may have changed. A name goes to the new speaker who talks when
/// the named one did; a name with no clear successor is dropped.
pub fn carry_names(
    before: &[Spoken],
    names: &HashMap<i64, String>,
    after: &[Spoken],
) -> HashMap<i64, String> {
    // (share of the old speaker's time, old voice, new voice)
    let mut matches: Vec<(f64, i64, i64)> = Vec::new();
    for old_voice in names.keys() {
        let old: Vec<&Spoken> = before.iter().filter(|s| s.voice == *old_voice).collect();
        let total: f64 = old.iter().map(|s| (s.end - s.start).max(0.0)).sum();
        if total <= 0.0 {
            continue;
        }
        let mut shared: HashMap<i64, f64> = HashMap::new();
        for new in after {
            let time: f64 = old
                .iter()
                .map(|s| overlap((s.start, s.end), (new.start, new.end)))
                .sum();
            if time > 0.0 {
                *shared.entry(new.voice).or_default() += time;
            }
        }
        for (new_voice, time) in shared {
            if time / total >= SAME_SPEAKER_SHARE {
                matches.push((time / total, *old_voice, new_voice));
            }
        }
    }
    matches.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut carried: HashMap<i64, String> = HashMap::new();
    let mut used_old: Vec<i64> = Vec::new();
    for (_, old_voice, new_voice) in matches {
        if used_old.contains(&old_voice) || carried.contains_key(&new_voice) {
            continue;
        }
        used_old.push(old_voice);
        carried.insert(new_voice, names[&old_voice].clone());
    }
    carried
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(id: &str, start: f64, end: f64) -> Line {
        Line {
            id: id.into(),
            start,
            end,
        }
    }

    fn turn(start: f64, end: f64, speaker: i32) -> Turn {
        Turn {
            start,
            end,
            speaker,
        }
    }

    fn spoken(start: f64, end: f64, voice: i64) -> Spoken {
        Spoken { start, end, voice }
    }

    #[test]
    fn speakers_are_numbered_in_the_order_they_first_talk() {
        let turns = [turn(0.0, 4.0, 7), turn(4.5, 9.0, 2), turn(9.5, 12.0, 7)];
        // Lines arrive in the order they were transcribed, not spoken.
        let lines = [
            line("c", 9.6, 11.8),
            line("a", 0.2, 3.9),
            line("b", 4.6, 8.8),
        ];
        assert_eq!(
            assign(&lines, &turns),
            vec![("a".into(), 1), ("b".into(), 2), ("c".into(), 1)]
        );
    }

    #[test]
    fn a_line_goes_to_whoever_speaks_for_most_of_it() {
        let turns = [turn(0.0, 3.0, 0), turn(3.0, 10.0, 1), turn(10.0, 14.0, 0)];
        let lines = [
            line("a", 0.0, 2.5),
            line("b", 2.0, 9.0),
            line("c", 10.0, 13.0),
        ];
        assert_eq!(
            assign(&lines, &turns),
            vec![("a".into(), 1), ("b".into(), 2), ("c".into(), 1)]
        );
    }

    #[test]
    fn a_speaker_heard_for_a_moment_only_is_not_a_person() {
        // Speaker 5 is heard for one second in all: the line it "said" goes
        // to the real speaker next to it.
        let turns = [
            turn(0.0, 6.0, 0),
            turn(6.2, 7.2, 5),
            turn(7.4, 12.0, 0),
            turn(13.0, 19.0, 1),
        ];
        let lines = [
            line("a", 0.0, 6.0),
            line("blip", 6.2, 7.2),
            line("b", 7.4, 12.0),
            line("c", 13.0, 19.0),
        ];
        assert_eq!(
            assign(&lines, &turns),
            vec![
                ("a".into(), 1),
                ("blip".into(), 1),
                ("b".into(), 1),
                ("c".into(), 2)
            ]
        );
        // With the blip as the only other "speaker", there is one speaker.
        assert!(assign(&lines[..3], &turns[..3]).is_empty());
    }

    #[test]
    fn in_a_long_recording_a_stray_fragment_is_not_a_person() {
        // Twenty minutes of two people, and a "speaker" heard for 8 seconds:
        // over the 3-second floor, but under 2% of the speech.
        let mut turns = Vec::new();
        for i in 0..20 {
            let at = i as f64 * 60.0;
            turns.push(turn(at, at + 30.0, 0));
            turns.push(turn(at + 30.0, at + 60.0, 1));
        }
        turns.push(turn(400.0, 408.0, 7));
        let lines = [
            line("a", 0.0, 30.0),
            line("b", 30.0, 60.0),
            line("stray", 400.0, 408.0),
        ];
        let numbers: Vec<i64> = assign(&lines, &turns).into_iter().map(|(_, n)| n).collect();
        assert_eq!(numbers.iter().max(), Some(&2), "{:?}", numbers);
        // Someone who speaks for 40 seconds of the 20 minutes is a person.
        turns.push(turn(500.0, 540.0, 8));
        let quiet = [line("quiet", 500.0, 540.0)];
        let all: Vec<Line> = lines.iter().chain(&quiet).cloned().collect();
        let numbers: Vec<i64> = assign(&all, &turns).into_iter().map(|(_, n)| n).collect();
        assert_eq!(numbers.iter().max(), Some(&3), "{:?}", numbers);
    }

    #[test]
    fn speech_is_cut_where_the_speaker_changes() {
        let turns = [
            turn(0.0, 6.0, 0),
            turn(6.4, 11.0, 1),
            turn(11.2, 14.0, 1), // same speaker carries on: no cut
            turn(13.5, 20.0, 2), // starts while 1 is still talking
            turn(20.1, 20.6, 9), // heard for half a second in all: ignored
            turn(20.7, 24.0, 2),
        ];
        let cuts = cut_points(0.0, 24.0, &turns);
        assert_eq!(cuts.len(), 2);
        assert!((cuts[0] - 6.2).abs() < 1e-9 && (cuts[1] - 13.5).abs() < 1e-9);
        // Only the changes inside the stretch, and never a piece under a second.
        assert_eq!(cut_points(7.0, 12.0, &turns), Vec::<f64>::new());
        assert_eq!(cut_points(5.5, 12.0, &turns), Vec::<f64>::new());
        assert_eq!(cut_points(0.0, 6.9, &turns), Vec::<f64>::new());
        assert_eq!(cut_points(0.0, 24.0, &turns[..1]), Vec::<f64>::new());
        assert_eq!(cut_points(0.0, 24.0, &[]), Vec::<f64>::new());
    }

    #[test]
    fn one_speaker_needs_no_number() {
        let turns = [turn(0.0, 4.0, 0), turn(5.0, 9.0, 0), turn(30.0, 31.0, 1)];
        let lines = [line("a", 0.0, 4.0), line("b", 5.0, 9.0)];
        assert!(assign(&lines, &turns).is_empty());
        assert!(assign(&lines, &[]).is_empty());
        assert!(assign(&[], &turns).is_empty());
    }

    #[test]
    fn a_line_just_outside_a_turn_takes_the_nearest_and_a_far_one_none() {
        let turns = [turn(0.0, 4.0, 0), turn(10.0, 14.0, 1)];
        let lines = [
            line("a", 0.0, 4.0),
            line("near", 14.2, 14.8),
            line("far", 40.0, 41.0),
            line("b", 10.0, 14.0),
        ];
        assert_eq!(
            assign(&lines, &turns),
            vec![("a".into(), 1), ("b".into(), 2), ("near".into(), 2)]
        );
    }

    #[test]
    fn a_name_follows_its_speaker_to_a_new_number() {
        let before = [
            spoken(0.0, 4.0, 1),
            spoken(5.0, 9.0, 2),
            spoken(10.0, 12.0, 1),
        ];
        let names = HashMap::from([(2, "Priya".to_string())]);
        // The same people, cut into different lines and numbered the other way round.
        let after = [
            spoken(0.0, 2.0, 2),
            spoken(2.0, 4.1, 2),
            spoken(5.2, 9.0, 1),
        ];
        assert_eq!(
            carry_names(&before, &names, &after),
            HashMap::from([(1, "Priya".to_string())])
        );
    }

    #[test]
    fn a_name_with_no_clear_successor_is_dropped_and_none_is_used_twice() {
        let before = [spoken(0.0, 10.0, 1), spoken(10.0, 20.0, 2)];
        let names = HashMap::from([(1, "Ana".to_string()), (2, "Ben".to_string())]);
        // One new speaker covers both old ones: only the better match keeps a name.
        let after = [spoken(0.0, 6.0, 1), spoken(10.0, 20.0, 1)];
        assert_eq!(
            carry_names(&before, &names, &after),
            HashMap::from([(1, "Ben".to_string())])
        );
        // Nothing where the named speaker talked.
        assert!(carry_names(&before, &names, &[spoken(30.0, 40.0, 1)]).is_empty());
        assert!(carry_names(&[], &names, &after).is_empty());
    }
}
