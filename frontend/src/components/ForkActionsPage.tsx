'use client';

// FORK: redesign phase 3 (S05, S06, S07) - All actions: every action in the
// one actions database, from meetings and my own, as a list (Overdue, This
// week, Later, No date) or a board (columns by status). A typed line adds an
// action of my own (RD-26). Clicking an action opens its drawer.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useRouter, useSearchParams } from 'next/navigation';
import { Plus } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkAvatar, ForkOwnerCheck } from '@/components/ForkAvatar';
import { ForkActionDrawer } from '@/components/ForkActionDrawer';
import { ForkActionsBoard } from '@/components/ForkActionsBoard';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { ForkVoiceButton } from '@/components/ForkVoice';
import { forkOfferOwnerLink } from '@/lib/forkVoice';
import {
  forkActionsAdd, forkActionsAll, forkActionsChange, forkBoardByStatus, forkDueLabel, forkGroupByDue,
  forkGroupByOwner, forkGroupBySeries, forkJumpToTranscript, forkListenActions, forkOwnerName, forkOwnersIn, forkPeopleSaved,
  forkShownActions, forkSourceLabel, type ForkActionGroup, type ForkActionStatus, type ForkListedAction,
  type ForkSavedPerson,
} from '@/lib/forkActions';

type View = 'list' | 'board';
type Grouping = 'due' | 'owner' | 'series';
type Columns = 'status' | 'owner' | 'series';

const VIEW_KEY = 'notewright-actions-view';
const COLUMNS = 'grid grid-cols-[24px_minmax(0,1fr)_130px_110px_220px] gap-3 px-5';
const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const pill = `h-[26px] rounded-[13px] border px-2.5 text-[13px] ${focusRing}`;
const pillOff = `${pill} border-input bg-card text-foreground hover:bg-hover/60`;
const pillOn = `${pill} border-primary bg-selection font-semibold text-primary`;

const meetingName = (meeting: { id: string; title: string }) => forkListMeeting(meeting).name;
const sourceOf = (action: ForkListedAction) => forkSourceLabel(action, meetingName);

/** Loads every action and the people they can be given to, and keeps them
 * current as actions change anywhere in the app. */
export function useForkAllActions() {
  const [list, setList] = useState<ForkListedAction[] | null>(null);
  const [people, setPeople] = useState<ForkSavedPerson[]>([]);
  const [problem, setProblem] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await forkActionsAll());
      setProblem(null);
    } catch (error) {
      setProblem(String(error));
    }
    forkPeopleSaved().then(setPeople).catch(() => undefined);
  }, []);

  useEffect(() => {
    void load();
    return forkListenActions(null, () => void load());
  }, [load]);

  const put = useCallback((saved: ForkListedAction) => {
    setList(current => current && (current.some(a => a.id === saved.id) ? current.map(a => (a.id === saved.id ? saved : a)) : [saved, ...current]));
  }, []);
  const drop = useCallback((id: string) => setList(current => current && current.filter(a => a.id !== id)), []);
  return { list, people, problem, load, put, drop };
}

function ListRow({ action, onOpen, onDone, onOpenMeeting }: {
  action: ForkListedAction;
  onOpen: () => void;
  onDone: (done: boolean) => void;
  onOpenMeeting: () => void;
}) {
  const due = forkDueLabel(action);
  const owner = forkOwnerName(action);
  return (
    <li data-fork-item={action.id} className={`${COLUMNS} items-center border-b border-border/50 py-[9px] hover:bg-hover/40 focus-within:bg-hover/40`}>
      <input
        type="checkbox"
        checked={action.done}
        onChange={event => onDone(event.target.checked)}
        aria-label={`Done: ${action.task}`}
        className="m-0 h-[15px] w-[15px]"
      />
      <button type="button" onClick={onOpen} className={`min-w-0 rounded text-left text-sm ${action.done ? 'text-muted-foreground line-through' : 'text-foreground'} ${focusRing}`}>
        <span className="block truncate">{action.task}</span>
      </button>
      <span className="flex min-w-0 items-center gap-1.5 text-foreground/80">
        {owner ? (
          <>
            <ForkAvatar name={owner} me={action.owner_is_me} size={20} />
            <span className="truncate">{action.owner_is_me ? 'Me' : owner.split(/\s+/)[0]}</span>
            {action.owner_check && <ForkOwnerCheck />}
          </>
        ) : (
          <span className="text-muted-foreground">No owner</span>
        )}
      </span>
      <span className={`truncate ${due?.overdue ? 'font-medium text-destructive' : 'text-muted-foreground'}`}>{due ? due.text : 'No date'}</span>
      {action.meeting_id ? (
        <button type="button" onClick={onOpenMeeting} title={sourceOf(action)} className={`truncate rounded text-left text-muted-foreground hover:text-primary hover:underline ${focusRing}`}>
          {sourceOf(action)}
        </button>
      ) : (
        <span className="truncate text-muted-foreground">{sourceOf(action)}</span>
      )}
    </li>
  );
}

export function ForkActionsPage() {
  const router = useRouter();
  const params = useSearchParams();
  const { setCurrentMeeting } = useSidebar();
  const { list, people, problem, load, put, drop } = useForkAllActions();
  const [view, setView] = useState<View>('list');
  const [owner, setOwner] = useState('');
  const [grouping, setGrouping] = useState<Grouping>('due');
  const [columns, setColumns] = useState<Columns>('status');
  const [hideDone, setHideDone] = useState(true);
  const [olderDone, setOlderDone] = useState(false);
  const [text, setText] = useState('');
  const [adding, setAdding] = useState(false);
  const [openId, setOpenId] = useState<string | null>(params.get('action'));
  const addBox = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (window.localStorage.getItem(VIEW_KEY) === 'board') setView('board');
  }, []);
  // Search opens one action by its id (S13).
  useEffect(() => {
    const wanted = params.get('action');
    if (wanted) setOpenId(wanted);
  }, [params]);
  const choose = (next: View) => {
    setView(next);
    window.localStorage.setItem(VIEW_KEY, next);
  };

  const all = useMemo(() => list ?? [], [list]);
  const owners = useMemo(() => forkOwnersIn(all), [all]);
  const groups: ForkActionGroup[] = useMemo(() => {
    if (view === 'board') {
      const shown = forkShownActions(all, { owner, hideDone: false });
      if (columns === 'status') return forkBoardByStatus(shown);
      const open = shown.filter(action => !action.done);
      return columns === 'owner' ? forkGroupByOwner(open) : forkGroupBySeries(open);
    }
    const shown = forkShownActions(all, { owner, hideDone, allDone: olderDone });
    return grouping === 'due' ? forkGroupByDue(shown) : grouping === 'owner' ? forkGroupByOwner(shown) : forkGroupBySeries(shown);
  }, [all, view, owner, hideDone, olderDone, grouping, columns]);
  const order = useMemo(() => groups.flatMap(group => group.actions), [groups]);
  const opened = openId ? (all.find(action => action.id === openId) ?? null) : null;
  const openCount = all.filter(action => !action.done).length;
  const hiddenDone = view === 'list' && !hideDone && !olderDone
    ? forkShownActions(all, { owner, hideDone: false, allDone: true }).length - forkShownActions(all, { owner, hideDone: false }).length
    : 0;

  const openMeeting = (action: ForkListedAction, seconds: number | null) => {
    if (!action.meeting_id) return;
    if (seconds !== null) forkJumpToTranscript(action.meeting_id, seconds);
    setCurrentMeeting({ id: action.meeting_id, title: action.meeting_title ?? '' });
    router.push(`/meeting-details?id=${action.meeting_id}`);
  };

  const setStatus = (action: ForkListedAction, status: ForkActionStatus) => {
    // Shown at once; put right again if the save fails.
    put({ ...action, status, done: status === 'done' });
    forkActionsChange(action.id, { status })
      .then(put)
      .catch(error => {
        toast.error("Couldn't save the change", { description: String(error) });
        void load();
      });
  };

  const add = async () => {
    const line = text.trim();
    if (!line || adding) return;
    setAdding(true);
    try {
      const saved = await forkActionsAdd(line);
      put(saved);
      setText('');
      void forkOfferOwnerLink(line, saved.id); // RD-31
    } catch (error) {
      toast.error("Couldn't add the action", { description: String(error) });
    } finally {
      setAdding(false);
      addBox.current?.focus();
    }
  };

  const move = (step: -1 | 1) => {
    const at = order.findIndex(action => action.id === openId);
    const next = order[at + step];
    if (at >= 0 && next) setOpenId(next.id);
  };

  return (
    <div className="flex h-full w-full min-w-0 flex-col bg-background text-[13px] text-foreground">
      <div className="flex flex-wrap items-center gap-2 border-b border-border/60 px-5 py-3">
        <div role="group" aria-label="View" className="flex h-[26px] rounded-[7px] bg-secondary p-0.5">
          {(['list', 'board'] as const).map(option => (
            <button
              key={option}
              type="button"
              aria-pressed={view === option}
              onClick={() => choose(option)}
              className={`rounded-[5px] px-3 ${view === option ? 'bg-card font-semibold shadow-sm' : 'text-muted-foreground'} ${focusRing}`}
            >
              {option === 'list' ? 'List' : 'Board'}
            </button>
          ))}
        </div>
        <select aria-label="Owner" value={owner} onChange={event => setOwner(event.target.value)} className={`${owner ? pillOn : pillOff} max-w-[190px] py-0 pr-7`}>
          <option value="">Owner: Everyone</option>
          {owners.map(option => (
            <option key={option.key} value={option.key}>Owner: {option.name}</option>
          ))}
          <option value="none">Owner: No owner</option>
        </select>
        {view === 'list' ? (
          <>
            <select aria-label="Group by" value={grouping} onChange={event => setGrouping(event.target.value as Grouping)} className={`${pillOff} py-0 pr-7`}>
              <option value="due">Group: Due date</option>
              <option value="owner">Group: Owner</option>
              <option value="series">Group: Series</option>
            </select>
            <button type="button" aria-pressed={hideDone} onClick={() => setHideDone(!hideDone)} className={hideDone ? pillOn : pillOff}>
              Hide done
            </button>
          </>
        ) : (
          <>
            <select aria-label="Columns" value={columns} onChange={event => setColumns(event.target.value as Columns)} className={`${pillOff} py-0 pr-7`}>
              <option value="status">Columns: Status</option>
              <option value="owner">Columns: Person</option>
              <option value="series">Columns: Series</option>
            </select>
            <button type="button" onClick={() => addBox.current?.focus()} className={`${pillOff} flex items-center gap-1`}>
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              New action
            </button>
          </>
        )}
        <span className="ml-auto text-muted-foreground" aria-live="polite">
          {list === null ? '' : `${openCount} open`}
        </span>
      </div>

      <form
        onSubmit={event => {
          event.preventDefault();
          void add();
        }}
        className="flex items-center gap-2.5 border-b border-border/60 px-5 py-2"
      >
        <Plus className="h-4 w-4 flex-shrink-0 text-muted-foreground" aria-hidden="true" />
        <input
          ref={addBox}
          aria-label="New action"
          placeholder={'New action – e.g. "Ed to send the deck by Friday"'}
          value={text}
          disabled={adding}
          onChange={event => setText(event.target.value)}
          className="min-w-0 flex-1 border-0 bg-transparent p-0 text-sm text-foreground placeholder:text-muted-foreground focus:outline-none focus:ring-0"
        />
        <span className="flex-shrink-0 text-xs text-muted-foreground">↵ to add</span>
        <ForkVoiceButton />
      </form>

      {problem && (
        <p role="alert" className="mx-5 mt-4 rounded-md bg-destructive/10 px-3 py-2 text-destructive">
          The actions could not be loaded. {problem}
        </p>
      )}

      {view === 'board' ? (
        <ForkActionsBoard
          columns={groups}
          byStatus={columns === 'status'}
          sourceOf={sourceOf}
          onOpen={action => setOpenId(action.id)}
          onStatus={setStatus}
        />
      ) : (
        <>
          <div className={`${COLUMNS} border-b border-border/60 py-2 text-[11px] font-semibold text-muted-foreground`} aria-hidden="true">
            <span /><span>ACTION</span><span>OWNER</span><span>DUE</span><span>FROM</span>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto pb-10">
            {list !== null && order.length === 0 && (
              <p className="mt-20 text-center text-muted-foreground">
                {all.length === 0 ? 'Actions from your meetings, and the ones you add, will appear here.' : 'Nothing open.'}
              </p>
            )}
            {groups.map(group => (
              <section key={group.key} aria-label={group.label}>
                <h2 className={`px-5 pb-1 pt-3.5 font-semibold ${group.key === 'overdue' ? 'text-destructive' : 'text-foreground/80'}`}>
                  {group.label} <span className="font-normal text-muted-foreground">{group.actions.length}</span>
                </h2>
                <ul>
                  {group.actions.map(action => (
                    <ListRow
                      key={action.id}
                      action={action}
                      onOpen={() => setOpenId(action.id)}
                      onDone={done => setStatus(action, done ? 'done' : 'todo')}
                      onOpenMeeting={() => openMeeting(action, null)}
                    />
                  ))}
                </ul>
              </section>
            ))}
            {hiddenDone > 0 && (
              <button type="button" onClick={() => setOlderDone(true)} className={`mx-5 mt-3 rounded text-primary hover:underline ${focusRing}`}>
                Show {hiddenDone} done more than 7 days ago
              </button>
            )}
          </div>
        </>
      )}

      <ForkActionDrawer
        action={opened}
        people={people}
        onClose={() => setOpenId(null)}
        onMove={move}
        onChanged={put}
        onDeleted={drop}
        onOpenMeeting={openMeeting}
      />
    </div>
  );
}
