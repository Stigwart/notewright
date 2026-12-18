import { describe, expect, test } from 'bun:test';
import { forkSearchCommands, forkSearchGroups, forkSearchMatches, forkSearchWords, type ForkSearchHit } from '../../src/lib/forkSearch';
import type { ForkListedAction } from '../../src/lib/forkActions';
import type { ForkPersonCard } from '../../src/lib/forkPeople';

const hit = (id: string, found_in: ForkSearchHit['found_in']): ForkSearchHit => ({
  meeting_id: id, title: id, started_at: '2026-12-16T16:00:00Z', source: 'zoom', has_summary: true, found_in,
  snippet: '', transcript_id: found_in === 'transcript' ? 't1' : null, transcript_seconds: found_in === 'transcript' ? 40 : null,
});
const action = (id: string, task: string, owner: string | null) => ({ id, task, owner }) as ForkListedAction;
const person = (key: string, name: string | null, email: string | null) => ({ id: key, key, name, email, meetings: 1, last_met: '' }) as ForkPersonCard;

describe('search palette', () => {
  test('words ignore case and quotes; every word must match', () => {
    expect(forkSearchWords(' "Pricing Deck" ')).toEqual(['pricing', 'deck']);
    expect(forkSearchMatches('Send the pricing deck', ['deck', 'pricing'])).toBe(true);
    expect(forkSearchMatches('Send the deck', ['deck', 'pricing'])).toBe(false);
    expect(forkSearchMatches('anything', [])).toBe(false);
  });

  test('groups come in order, transcript hits apart from other meeting hits, empty groups dropped', () => {
    const groups = forkSearchGroups(
      'deck',
      [hit('m1', 'title'), hit('m2', 'transcript'), hit('m3', 'summary')],
      [action('a1', 'Send the deck', 'Ed'), action('a2', 'Book a room', null)],
      [person('p1', 'Ed Brooks', 'ed@x.com')],
    );
    expect(groups.map(g => g.label)).toEqual(['ACTIONS', 'MEETINGS', 'IN TRANSCRIPTS']);
    expect(groups[0].items).toHaveLength(1);
    expect(groups[1].items.map(i => (i.kind === 'meeting' ? i.hit.meeting_id : ''))).toEqual(['m1', 'm3']);
    expect(groups[2].items[0].kind).toBe('line');
  });

  test('a transcript hit whose title matched is also listed under Meetings, by its title', () => {
    const groups = forkSearchGroups('deck', [{ ...hit('m2', 'transcript'), title: 'The \u0001deck\u0002 review', snippet: 'x', transcript_id: 't1' }], [], [], '\u0001');
    expect(groups.map(g => g.label)).toEqual(['MEETINGS', 'IN TRANSCRIPTS']);
    const listed = groups[0].items[0];
    expect(listed.kind === 'meeting' && [listed.hit.found_in, listed.hit.snippet, listed.hit.transcript_id]).toEqual(['title', '', null]);
    expect(groups[1].items[0].kind === 'line' && groups[1].items[0].hit.transcript_id).toBe('t1');
  });

  test('people match on name or email, and an action on its owner', () => {
    const groups = forkSearchGroups('ed', [], [action('a1', 'Send it', 'Ed')], [person('p1', null, 'ed@x.com'), person('p2', 'Ana', null)]);
    expect(groups.map(g => [g.label, g.items.length])).toEqual([['ACTIONS', 1], ['PEOPLE', 1]]);
  });

  test('">" lists commands and nothing else', () => {
    expect(forkSearchCommands('deck')).toBeNull();
    expect(forkSearchCommands('>')?.map(c => c.id)).toEqual(['record', 'settings']);
    expect(forkSearchCommands(' > set')?.map(c => c.id)).toEqual(['settings']);
    expect(forkSearchGroups('>rec', [hit('m1', 'title')], [], []).map(g => g.label)).toEqual(['COMMANDS']);
    expect(forkSearchGroups('>zzz', [], [], [])).toEqual([]);
  });
});
