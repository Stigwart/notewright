'use client';

// FORK: redesign phase 4 (S08) - the voice-action card: live words while I
// speak, then an editable preview of the actions. Shown as a dialog in the
// main window (ForkVoiceDialog) or in the floating panel (app/voice).
import { useEffect, useMemo, useRef, useState } from 'react';
import { Loader2, Mic, X } from 'lucide-react';
import { toast } from 'sonner';
import { forkDueLabel, forkPeopleSaved, type ForkSavedPerson } from '@/lib/forkActions';
import {
  forkPeopleAdd,
  forkVoiceAddLabel,
  forkVoiceCancel,
  forkVoiceCountLabel,
  forkVoiceInitials,
  forkVoiceOwnerName,
  forkVoiceOwnerValue,
  forkVoiceSave,
  forkVoiceStop,
  forkVoiceTitle,
  forkVoiceToSave,
  forkVoiceUnknownText,
  forkVoiceWithOwner,
  type ForkVoiceDraft,
  type ForkVoiceState,
} from '@/lib/forkVoice';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const chip =
  'flex h-[26px] flex-shrink-0 items-center gap-1.5 rounded-full border border-border bg-panel px-2 text-xs text-foreground';

/** The microphone level as five bars. */
function Bars({ level }: { level: number }) {
  const shape = [0.45, 0.8, 1, 0.7, 0.4];
  return (
    <span aria-hidden="true" className="flex h-4 items-center gap-[3px]">
      {shape.map((weight, index) => (
        <span
          key={index}
          className="w-[3px] rounded-full bg-record transition-[height] duration-100"
          style={{ height: `${Math.max(3, Math.round(16 * Math.min(1, level * weight * 1.6)))}px` }}
        />
      ))}
    </span>
  );
}

export function ForkVoicePanel({
  state,
  level,
  floating = false,
}: {
  state: ForkVoiceState;
  level: number;
  /** In the floating panel: the card is the whole window. */
  floating?: boolean;
}) {
  const [drafts, setDrafts] = useState<ForkVoiceDraft[]>([]);
  const [people, setPeople] = useState<ForkSavedPerson[]>([]);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const card = useRef<HTMLDivElement>(null);

  // A new preview: start from what was picked out.
  useEffect(() => {
    if (state.phase !== 'preview') return;
    setDrafts(state.drafts);
    setProblem(null);
    setSaving(false);
    forkPeopleSaved().then(setPeople).catch(() => setPeople([]));
    // Only when a preview arrives, not on every event.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [state.id, state.phase]);

  useEffect(() => {
    card.current?.focus();
  }, [state.phase]);

  const toSave = useMemo(() => forkVoiceToSave(drafts), [drafts]);

  const cancel = () => void forkVoiceCancel().catch(() => undefined);

  const save = async () => {
    if (saving || state.phase !== 'preview' || toSave.length === 0) return;
    setSaving(true);
    setProblem(null);
    try {
      const count = await forkVoiceSave(toSave);
      if (!floating) toast.success(count === 1 ? 'Action added' : `${count} actions added`);
    } catch (error) {
      setProblem(typeof error === 'string' ? error : 'The actions could not be saved.');
      setSaving(false);
    }
  };

  const change = (index: number, next: Partial<ForkVoiceDraft>) =>
    setDrafts(list => list.map((draft, i) => (i === index ? { ...draft, ...next } : draft)));

  /** RD-31: adds the person (a calendar attendee, or by the name I said) and gives them the action. */
  const link = async (index: number, name: string, email: string | null) => {
    try {
      const person = await forkPeopleAdd(name, email);
      setPeople(list => (list.some(p => p.id === person.id) ? list : [...list, person]));
      setDrafts(list =>
        list.map((draft, i) =>
          i === index || (draft.unknown && draft.unknown.name === list[index].unknown?.name)
            ? { ...draft, owner_is_me: false, owner: person.name ?? person.email, person_id: person.id, unknown: null }
            : draft,
        ),
      );
    } catch (error) {
      setProblem(typeof error === 'string' ? error : 'The person could not be added.');
    }
  };

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (event.key === 'Escape') {
      event.preventDefault();
      cancel();
      return;
    }
    if (event.key !== 'Enter' || event.nativeEvent.isComposing) return;
    const target = event.target as HTMLElement;
    if (target.tagName === 'BUTTON' || target.tagName === 'SELECT') return;
    event.preventDefault();
    if (state.phase === 'listening' && !state.held) void forkVoiceStop();
    else if (state.phase === 'preview') void save();
    else if (state.phase === 'failed') cancel();
  };

  const listening = state.phase === 'listening';
  const finishing = state.phase === 'finishing';
  const preview = state.phase === 'preview';
  const failed = state.phase === 'failed';

  return (
    <div
      ref={card}
      tabIndex={-1}
      role="dialog"
      aria-modal={!floating}
      aria-label="Add action by voice"
      onKeyDown={onKeyDown}
      data-tauri-drag-region={floating ? true : undefined}
      className={`flex w-full flex-col overflow-hidden rounded-2xl border border-border bg-card text-[13px] text-foreground outline-none ${
        floating ? '' : 'shadow-[0_24px_70px_rgba(0,0,0,0.28)]'
      }`}
    >
      <div className="flex items-center gap-3 px-5 pb-3 pt-4" data-tauri-drag-region={floating ? true : undefined}>
        <span
          aria-hidden="true"
          className={`flex h-9 w-9 flex-shrink-0 items-center justify-center rounded-full ${
            listening ? 'bg-record text-white shadow-[0_0_0_5px_rgb(var(--record)/0.16)]' : 'bg-segment text-muted-foreground'
          }`}
        >
          {finishing ? <Loader2 className="h-4 w-4 animate-spin" /> : <Mic className="h-4 w-4" />}
        </span>
        <div className="min-w-0 flex-1" aria-live="polite">
          <div className="flex items-center gap-2.5 font-semibold">
            {forkVoiceTitle(state)}
            {listening && <Bars level={level} />}
          </div>
          {finishing && (
            <div className="text-xs text-muted-foreground">
              {state.stage === 'reading'
                ? 'Working out the title, owner and date of each one.'
                : 'The after-the-meeting model is rewriting your words.'}
            </div>
          )}
        </div>
        {listening &&
          (state.held ? (
            <span className="flex-shrink-0 text-xs text-muted-foreground">
              Release {state.shortcut ?? 'the shortcut'} to finish
            </span>
          ) : (
            <button
              type="button"
              onClick={() => void forkVoiceStop()}
              className={`h-7 flex-shrink-0 rounded-[7px] bg-record px-3 text-xs font-semibold text-white hover:opacity-90 ${focusRing}`}
            >
              Stop
            </button>
          ))}
      </div>

      {failed ? (
        <p role="alert" className="mx-5 mb-4 rounded-lg bg-destructive/10 px-3 py-2.5 leading-[1.45] text-destructive">
          {state.error ?? 'Something went wrong.'}
        </p>
      ) : (
        <p
          className={`mx-5 mb-3 max-h-[150px] overflow-y-auto text-[15px] leading-[1.5] ${
            state.text ? 'text-foreground' : 'text-muted-foreground'
          }`}
        >
          {state.text || (listening ? 'Say what needs doing, who by and when…' : '…')}
        </p>
      )}

      {preview && state.final_pass === true && (
        <p className="mx-5 mb-3 flex items-center gap-2 text-xs text-muted-foreground">
          <span aria-hidden="true" className="h-1.5 w-1.5 flex-shrink-0 rounded-full bg-success" />
          Final pass done: the accurate model rewrote the live words when you stopped
        </p>
      )}
      {(preview || finishing) && state.note && (
        <p className="mx-5 mb-3 rounded-lg border border-warning-border bg-warning px-3 py-2 text-xs leading-[1.45] text-warning-foreground">
          {state.note}
        </p>
      )}

      {preview && (
        <div className="border-t border-border">
          <div className="px-5 pb-1.5 pt-3 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
            {forkVoiceCountLabel(drafts.length)}
          </div>
          <ul className="m-0 max-h-[250px] list-none overflow-y-auto px-3 pb-2">
            {drafts.map((draft, index) => {
              const owner = forkVoiceOwnerName(draft);
              const due = draft.due ? forkDueLabel({ due: draft.due, due_text: null, done: false }) : null;
              const unknown = draft.unknown;
              return (
                <li key={index} className="rounded-lg px-2 py-1.5 hover:bg-hover/40">
                  <div className="flex items-center gap-2">
                    <span aria-hidden="true" className="h-3.5 w-3.5 flex-shrink-0 rounded-full border-[1.5px] border-input" />
                    <input
                      aria-label={`Action ${index + 1}`}
                      value={draft.task}
                      onChange={event => change(index, { task: event.target.value })}
                      className={`min-w-0 flex-1 rounded border-0 bg-transparent px-1 py-0.5 text-[13px] text-foreground ${focusRing}`}
                    />
                    <label className={`${chip} relative max-w-[150px] cursor-pointer pl-1`}>
                      <span
                        aria-hidden="true"
                        className="flex h-[18px] w-[18px] flex-shrink-0 items-center justify-center rounded-full bg-selection text-[9px] font-semibold"
                      >
                        {draft.owner_is_me ? 'Me' : forkVoiceInitials(owner)}
                      </span>
                      <span className="truncate">{owner}</span>
                      <select
                        aria-label={`Owner of action ${index + 1}`}
                        value={forkVoiceOwnerValue(draft)}
                        onChange={event => setDrafts(list => list.map((d, i) => (i === index ? forkVoiceWithOwner(d, event.target.value, people) : d)))}
                        className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
                      >
                        <option value="me">Me</option>
                        {(unknown || (!draft.owner_is_me && draft.owner && !draft.person_id)) && (
                          <option value="text">{`${unknown?.name ?? draft.owner} (not in People)`}</option>
                        )}
                        {people.map(person => (
                          <option key={person.id} value={`person:${person.id}`}>
                            {person.name ?? person.email ?? 'No name'}
                          </option>
                        ))}
                      </select>
                    </label>
                    <label className={`${chip} relative cursor-pointer`}>
                      <span className={due ? '' : 'text-muted-foreground'}>{due?.text ?? 'No date'}</span>
                      <input
                        type="date"
                        aria-label={`Due date of action ${index + 1}`}
                        value={draft.due ?? ''}
                        onChange={event => change(index, { due: event.target.value || null, due_text: null })}
                        className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
                      />
                    </label>
                    <button
                      type="button"
                      aria-label={`Remove action ${index + 1}`}
                      onClick={() => setDrafts(list => list.filter((_, i) => i !== index))}
                      className={`flex h-6 w-6 flex-shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-hover hover:text-foreground ${focusRing}`}
                    >
                      <X className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  </div>
                  {unknown && !draft.owner_is_me && !draft.person_id && (
                    <div className="ml-[22px] mt-1.5 flex flex-wrap items-center gap-2 rounded-lg border border-warning-border bg-warning px-2.5 py-1.5 text-xs leading-[1.4] text-warning-foreground">
                      <span className="min-w-0 flex-1 basis-[240px]">{forkVoiceUnknownText(unknown)}</span>
                      {unknown.suggestion && (
                        <button
                          type="button"
                          onClick={() => void link(index, unknown.suggestion!.name, unknown.suggestion!.email)}
                          className={`h-6 flex-shrink-0 rounded-md border border-warning-border bg-card px-2 font-medium text-foreground hover:bg-hover/50 ${focusRing}`}
                        >
                          Link to {unknown.suggestion.name}
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => void link(index, unknown.name, null)}
                        className={`h-6 flex-shrink-0 rounded-md border border-warning-border bg-card px-2 font-medium text-foreground hover:bg-hover/50 ${focusRing}`}
                      >
                        Add {unknown.name} to People
                      </button>
                    </div>
                  )}
                </li>
              );
            })}
            {drafts.length === 0 && <li className="px-2 py-2 text-muted-foreground">Nothing left to add.</li>}
          </ul>
        </div>
      )}

      {problem && (
        <p role="alert" className="mx-5 mb-2 rounded-md bg-destructive/10 px-3 py-2 text-xs text-destructive">
          {problem}
        </p>
      )}

      <div className="flex items-center gap-2 border-t border-border bg-panel px-5 py-2.5">
        <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">
          {failed ? '' : preview ? 'Same models as meetings · edit before saving' : 'Same models as meetings · nothing is kept until you add it'}
        </span>
        <button
          type="button"
          onClick={cancel}
          className={`h-7 flex-shrink-0 rounded-[7px] border border-border bg-card px-3 text-xs hover:bg-hover/50 ${focusRing}`}
        >
          {failed ? 'Close' : 'Cancel'}
        </button>
        {preview && (
          <button
            type="button"
            onClick={() => void save()}
            disabled={saving || toSave.length === 0}
            className={`h-7 flex-shrink-0 rounded-[7px] bg-primary px-3 text-xs font-semibold text-primary-foreground hover:opacity-90 disabled:opacity-50 ${focusRing}`}
          >
            {saving ? 'Adding…' : `${forkVoiceAddLabel(toSave.length)} ↵`}
          </button>
        )}
      </div>
    </div>
  );
}

/** The dialog in the main window: the card over the dimmed app (RD-28). */
export function ForkVoiceDialog({ state, level }: { state: ForkVoiceState | null; level: number }) {
  if (!state || state.phase === 'idle' || state.surface !== 'main') return null;
  return (
    <div className="fixed inset-0 z-[60] flex justify-center bg-black/25 pt-[150px] dark:bg-black/45">
      <div className="h-fit w-[600px] max-w-[calc(100vw-48px)]">
        <ForkVoicePanel state={state} level={level} />
      </div>
    </div>
  );
}
