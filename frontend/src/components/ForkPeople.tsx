'use client';

// FORK: redesign phase 5 (S09, S10) - People: everyone I have met in a
// recorded meeting, been invited with, or added by hand; and one person's
// page with the actions given to them (RD-33), their meetings and my notes.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { MoreHorizontal, Plus, Search, Star } from 'lucide-react';
import { toast } from 'sonner';
import { useSidebar } from '@/components/Sidebar/SidebarProvider';
import { ForkAvatar } from '@/components/ForkAvatar';
import { ForkActionDrawer } from '@/components/ForkActionDrawer';
import { ForkToolbarSlot } from '@/components/ForkToolbarSlot';
import { ForkVoiceButton } from '@/components/ForkVoice';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { forkListMeeting } from '@/lib/forkMeetingList';
import { forkShortDay } from '@/lib/forkMeetings';
import {
  forkActionsAdd, forkActionsChange, forkDueLabel, forkJumpToTranscript, forkListenActions, forkMeetingDay,
  forkPeopleSaved, forkSortOpenActions, forkSourceLabel, type ForkListedAction, type ForkSavedPerson,
} from '@/lib/forkActions';
import {
  forkFilterPeople, forkListenDirectory, forkNextWith, forkOpenText, forkPeopleCards, forkPersonDelete, forkPersonGet,
  forkPersonHref, forkPersonLine, forkPersonUpdate, type ForkPersonCard, type ForkPersonChange, type ForkPersonPage,
} from '@/lib/forkPeople';
import { forkPeopleAdd } from '@/lib/forkVoice';
import { forkClockTime, forkListenUpcoming, forkPersonLabel, forkUpcomingHref, forkUpcomingList, type ForkUpcomingRow } from '@/lib/forkUpcoming';

const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const barButton = `flex h-7 flex-shrink-0 items-center gap-1.5 rounded-[7px] border border-input bg-card px-3 text-[13px] font-medium hover:bg-hover/60 ${focusRing}`;
const input = `h-[30px] w-full rounded-[7px] border border-input bg-card px-2 text-[13px] text-foreground placeholder:text-muted-foreground ${focusRing}`;
const primary = `h-[30px] rounded-[7px] bg-primary px-3 text-[13px] font-semibold text-primary-foreground hover:bg-primary/90 disabled:opacity-50 ${focusRing}`;
const plain = `h-[30px] rounded-[7px] border border-input bg-card px-3 text-[13px] hover:bg-hover/60 ${focusRing}`;
const LIST_COLUMNS = 'grid grid-cols-[minmax(0,1fr)_220px_90px_120px_110px] items-center gap-[14px]';

const meetingName = (meeting: { id: string; title: string }) => forkListMeeting(meeting).name;

/** A small form in a dialog: text fields (or none, to confirm) and a save button. */
export function ForkFieldsDialog({ open, title, description, fields, saveLabel, onClose, onSave }: {
  open: boolean;
  title: string;
  description: string;
  fields: { label: string; value: string; placeholder?: string; type?: string }[];
  saveLabel: string;
  onClose: () => void;
  onSave: (values: string[]) => Promise<unknown>;
}) {
  const [values, setValues] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  useEffect(() => {
    if (open) setValues(fields.map(field => field.value));
    // Only when it opens: typing must not be reset.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);
  return (
    <Dialog open={open} onOpenChange={next => !next && onClose()}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <form
          className="flex flex-col gap-3 text-[13px]"
          onSubmit={async event => {
            event.preventDefault();
            setSaving(true);
            try {
              await onSave(values.map(value => value.trim()));
              onClose();
            } catch (error) {
              toast.error(String(error));
            } finally {
              setSaving(false);
            }
          }}
        >
          {fields.map((field, index) => (
            <label key={field.label} className="flex flex-col gap-1">
              <span className="text-muted-foreground">{field.label}</span>
              <input
                type={field.type ?? 'text'}
                value={values[index] ?? ''}
                placeholder={field.placeholder}
                autoFocus={index === 0}
                onChange={event => setValues(current => current.map((value, i) => (i === index ? event.target.value : value)))}
                className={input}
              />
            </label>
          ))}
          <div className="mt-1 flex justify-end gap-2">
            <button type="button" onClick={onClose} className={plain}>Cancel</button>
            <button type="submit" disabled={saving} className={primary}>{saveLabel}</button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function PeopleList() {
  const router = useRouter();
  const [rows, setRows] = useState<ForkPersonCard[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [filter, setFilter] = useState('');
  const [adding, setAdding] = useState(false);

  const load = useCallback(() => {
    forkPeopleCards()
      .then(list => {
        setRows(list);
        setProblem(null);
      })
      .catch(error => setProblem(String(error)));
  }, []);
  useEffect(() => {
    load();
    const stops = [forkListenDirectory(load), forkListenActions(null, load)];
    return () => stops.forEach(stop => stop());
  }, [load]);

  const shown = useMemo(() => forkFilterPeople(rows ?? [], filter), [rows, filter]);

  const pin = (person: ForkPersonCard) => {
    setRows(current => current && current.map(row => (row.id === person.id ? { ...row, pinned: !person.pinned } : row)));
    forkPersonUpdate(person.id, { pinned: !person.pinned }).catch(error => {
      toast.error("Couldn't change the pin", { description: String(error) });
      load();
    });
  };

  return (
    <div className="flex h-full w-full min-w-0 flex-col bg-background text-[13px] text-foreground">
      <ForkToolbarSlot>
        <h1 className="text-[15px] font-semibold">People</h1>
        {rows && <span className="flex-shrink-0 text-muted-foreground">{rows.length === 1 ? '1 person' : `${rows.length} people`}</span>}
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        <label className="flex h-7 w-[240px] flex-shrink items-center gap-[7px] rounded-[7px] bg-secondary px-[9px] text-muted-foreground focus-within:ring-2 focus-within:ring-ring">
          <Search className="h-3.5 w-3.5 flex-shrink-0" aria-hidden="true" />
          <input
            type="search"
            aria-label="Filter by name or email"
            placeholder="Name or email"
            value={filter}
            onChange={event => setFilter(event.target.value)}
            className="min-w-0 flex-1 border-0 bg-transparent p-0 text-[13px] text-foreground placeholder:text-muted-foreground focus:outline-none focus:ring-0"
          />
        </label>
        <button type="button" onClick={() => setAdding(true)} className={barButton}>Add person</button>
      </ForkToolbarSlot>

      {problem && <p role="alert" className="mx-5 mt-4 rounded-md bg-destructive/10 px-3 py-2 text-destructive">{problem}</p>}
      <p className="sr-only" role="status" aria-live="polite">{rows ? `${shown.length} of ${rows.length} people shown` : ''}</p>

      <div className="flex gap-[14px] border-b border-border/60 px-5 py-2.5 text-[11px] font-semibold text-muted-foreground" aria-hidden="true">
        <span className="w-7 flex-shrink-0" />
        <div className={`${LIST_COLUMNS} flex-1`}>
          <span>NAME</span><span>EMAIL</span><span>MEETINGS</span><span>LAST MET</span><span>OPEN ACTIONS</span>
        </div>
      </div>
      <ul className="min-h-0 flex-1 overflow-y-auto pb-10">
        {rows && rows.length === 0 && (
          <li className="mt-20 px-5 text-center text-muted-foreground">
            No one yet. People appear here once a recording is matched to a calendar event, or when you add them.
          </li>
        )}
        {rows && rows.length > 0 && shown.length === 0 && (
          <li className="mt-16 px-5 text-center text-muted-foreground">No one matches “{filter}”.</li>
        )}
        {shown.map(person => {
          const name = forkPersonLabel(person);
          return (
            <li key={person.id} className="flex items-center gap-[14px] border-b border-border/40 px-5 hover:bg-hover/40 focus-within:bg-hover/40">
              <button
                type="button"
                aria-pressed={person.pinned}
                aria-label={person.pinned ? `Unpin ${name} from the sidebar` : `Pin ${name} to the sidebar`}
                title={person.pinned ? 'Unpin from the sidebar' : 'Pin to the sidebar'}
                onClick={() => pin(person)}
                className={`flex h-7 w-7 flex-shrink-0 items-center justify-center rounded-[7px] ${focusRing}`}
              >
                <Star className={`h-[15px] w-[15px] ${person.pinned ? 'fill-[#E0A800] text-[#E0A800]' : 'text-muted-foreground/50'}`} aria-hidden="true" />
              </button>
              <Link href={forkPersonHref(person.id)} className={`${LIST_COLUMNS} flex-1 rounded py-2.5 ${focusRing}`}>
                <span className="flex min-w-0 items-center gap-2.5">
                  <ForkAvatar name={name} tintKey={person.key} size={28} />
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate font-semibold">{name}</span>
                    {person.domain && <span className="truncate text-xs text-muted-foreground">{person.domain}</span>}
                  </span>
                </span>
                <span className="truncate text-muted-foreground">{person.email ?? ''}</span>
                <span>{person.meetings || '–'}</span>
                <span className="truncate text-muted-foreground">
                  {person.last_met ? forkShortDay(person.last_met) : person.origin === 'manual' ? 'Added by you' : 'Not yet'}
                </span>
                <span className="text-foreground/80">{forkOpenText(person.open_actions)}</span>
              </Link>
            </li>
          );
        })}
      </ul>

      <ForkFieldsDialog
        open={adding}
        title="Add person"
        description="Someone you want to give actions to before you have met them in a recording."
        fields={[{ label: 'Name', value: '' }, { label: 'Email (optional)', value: '', type: 'email', placeholder: 'name@company.com' }]}
        saveLabel="Add"
        onClose={() => setAdding(false)}
        onSave={async ([name, email]) => {
          const person = await forkPeopleAdd(name, email || null);
          router.push(forkPersonHref(person.id));
        }}
      />
    </div>
  );
}

type Tab = 'actions' | 'meetings' | 'notes';

function PersonPage({ personId }: { personId: string }) {
  const router = useRouter();
  const { setCurrentMeeting } = useSidebar();
  const [page, setPage] = useState<ForkPersonPage | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [people, setPeople] = useState<ForkSavedPerson[]>([]);
  const [upcoming, setUpcoming] = useState<ForkUpcomingRow[]>([]);
  const [tab, setTab] = useState<Tab>('actions');
  const [text, setText] = useState('');
  const [adding, setAdding] = useState(false);
  const [notes, setNotes] = useState('');
  const [openId, setOpenId] = useState<string | null>(null);
  const [dialog, setDialog] = useState<'rename' | 'email' | 'delete' | null>(null);
  const addBox = useRef<HTMLInputElement>(null);

  const load = useCallback(async () => {
    try {
      const found = await forkPersonGet(personId);
      setPage(found);
      setNotes(current => (document.activeElement?.id === 'fork-person-notes' ? current : (found.notes ?? '')));
      setProblem(null);
    } catch (error) {
      setPage(null);
      setProblem(String(error));
    }
    forkPeopleSaved().then(setPeople).catch(() => undefined);
  }, [personId]);

  useEffect(() => {
    void load();
    const reload = () => void load();
    const stops = [forkListenActions(null, reload), forkListenDirectory(reload)];
    return () => stops.forEach(stop => stop());
  }, [load]);
  useEffect(() => {
    const read = () => {
      forkUpcomingList(false).then(data => setUpcoming(data.connected ? data.events : [])).catch(() => undefined);
    };
    read();
    return forkListenUpcoming(read);
  }, []);

  const name = page ? forkPersonLabel(page) : 'Person';
  const first = name.split(/\s+/)[0];
  const open = useMemo(() => forkSortOpenActions((page?.actions ?? []).filter(action => !action.done)), [page]);
  const done = useMemo(() => (page?.actions ?? []).filter(action => action.done), [page]);
  const next = page ? forkNextWith(upcoming, page.key) : null;
  const opened = openId ? (page?.actions.find(action => action.id === openId) ?? null) : null;

  const openMeeting = (id: string, title: string, seconds: number | null = null) => {
    if (seconds !== null) forkJumpToTranscript(id, seconds);
    setCurrentMeeting({ id, title });
    router.push(`/meeting-details?id=${id}`);
  };

  const change = async (what: ForkPersonChange) => {
    await forkPersonUpdate(personId, what);
    await load();
  };

  const add = async () => {
    const line = text.trim();
    if (!line || adding) return;
    setAdding(true);
    try {
      await forkActionsAdd(line, undefined, personId);
      setText('');
      await load();
    } catch (error) {
      toast.error("Couldn't add the action", { description: String(error) });
    } finally {
      setAdding(false);
      addBox.current?.focus();
    }
  };

  const tick = (action: ForkListedAction, isDone: boolean) => {
    forkActionsChange(action.id, { status: isDone ? 'done' : 'todo' })
      .then(() => load())
      .catch(error => toast.error("Couldn't save the tick", { description: String(error) }));
  };

  const actionRow = (action: ForkListedAction) => {
    const due = forkDueLabel(action);
    return (
      <li key={action.id} className="flex items-center gap-3 border-b border-border/50 px-1 py-2.5 hover:bg-hover/40 focus-within:bg-hover/40">
        <input
          type="checkbox"
          checked={action.done}
          onChange={event => tick(action, event.target.checked)}
          aria-label={`Done: ${action.task}`}
          className="m-0 h-[15px] w-[15px] flex-shrink-0"
        />
        <button type="button" onClick={() => setOpenId(action.id)} className={`min-w-0 flex-1 truncate rounded text-left text-sm ${action.done ? 'text-muted-foreground line-through' : ''} ${focusRing}`}>
          {action.task}
        </button>
        <span className={`max-w-[45%] flex-shrink-0 truncate ${due?.overdue ? 'font-medium text-destructive' : 'text-muted-foreground'}`}>
          {due ? (due.overdue ? `Overdue · ${due.text}` : due.text) : 'No date'} · {forkSourceLabel(action, meetingName)}
        </span>
      </li>
    );
  };

  if (problem) {
    return (
      <div className="h-full w-full bg-background px-8 py-6 text-[13px]">
        <ForkToolbarSlot>
          <Link href="/people" className={`rounded-sm text-muted-foreground hover:text-foreground ${focusRing}`}>People</Link>
        </ForkToolbarSlot>
        <p role="alert" className="text-foreground">{problem}</p>
      </div>
    );
  }

  const tabs: { key: Tab; label: string }[] = [
    { key: 'actions', label: `Actions · ${open.length}` },
    { key: 'meetings', label: `Meetings · ${page?.recorded.length ?? 0}` },
    { key: 'notes', label: `Notes about ${first}` },
  ];

  return (
    <div className="flex h-full w-full min-w-0 bg-background text-[13px] text-foreground">
      <ForkToolbarSlot>
        <Link href="/people" className={`rounded-sm text-muted-foreground hover:text-foreground ${focusRing}`}>People</Link>
        <span className="text-muted-foreground/60" aria-hidden="true">/</span>
        <span className="min-w-0 truncate font-semibold">{name}</span>
        <div data-tauri-drag-region className="h-full min-w-2 flex-1" />
        {page && (
          <>
            <button type="button" aria-pressed={page.pinned} onClick={() => void change({ pinned: !page.pinned }).catch(error => toast.error(String(error)))} className={barButton}>
              <Star className={`h-3.5 w-3.5 ${page.pinned ? 'fill-[#E0A800] text-[#E0A800]' : 'text-muted-foreground'}`} aria-hidden="true" />
              {page.pinned ? 'Pinned' : 'Pin'}
            </button>
            <DropdownMenu>
              <DropdownMenuTrigger aria-label="More" className={`flex h-7 w-[30px] flex-shrink-0 items-center justify-center rounded-[7px] border border-input bg-card hover:bg-hover/60 ${focusRing}`}>
                <MoreHorizontal className="h-4 w-4" aria-hidden="true" />
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onSelect={() => setDialog('rename')}>Rename…</DropdownMenuItem>
                <DropdownMenuItem onSelect={() => setDialog('email')}>Change email…</DropdownMenuItem>
                {page.origin === 'manual' && (
                  <>
                    <DropdownMenuSeparator />
                    <DropdownMenuItem onSelect={() => setDialog('delete')} className="text-destructive focus:text-destructive">Delete…</DropdownMenuItem>
                  </>
                )}
              </DropdownMenuContent>
            </DropdownMenu>
          </>
        )}
      </ForkToolbarSlot>

      {page && (
        <>
          <section className="flex min-w-0 flex-1 flex-col gap-[22px] overflow-y-auto px-8 py-[26px]">
            <div className="flex items-center gap-4">
              <ForkAvatar name={name} tintKey={page.key} size={56} />
              <div className="flex min-w-0 flex-col gap-1">
                <h1 className="truncate text-2xl font-bold">{name}</h1>
                <span className="text-muted-foreground">{forkPersonLine(page)}</span>
              </div>
            </div>

            <div role="tablist" aria-label="Person sections" className="flex gap-[22px] border-b border-border">
              {tabs.map(item => (
                <button
                  key={item.key}
                  type="button"
                  role="tab"
                  id={`fork-person-tab-${item.key}`}
                  aria-selected={tab === item.key}
                  aria-controls="fork-person-panel"
                  onClick={() => setTab(item.key)}
                  className={`-mb-px rounded-t border-b-2 pb-2.5 ${tab === item.key ? 'border-primary font-semibold text-foreground' : 'border-transparent text-muted-foreground hover:text-foreground'} ${focusRing}`}
                >
                  {item.label}
                </button>
              ))}
            </div>

            <div id="fork-person-panel" role="tabpanel" aria-labelledby={`fork-person-tab-${tab}`} className="flex flex-col gap-[22px]">
              {tab === 'actions' && (
                <>
                  <form
                    onSubmit={event => {
                      event.preventDefault();
                      void add();
                    }}
                    className="flex h-[38px] flex-shrink-0 items-center gap-2.5 rounded-[10px] border border-input pl-3.5 pr-1.5 focus-within:ring-2 focus-within:ring-ring"
                  >
                    <Plus className="h-4 w-4 flex-shrink-0 text-primary" aria-hidden="true" />
                    <input
                      ref={addBox}
                      aria-label={`Assign an action to ${first}`}
                      placeholder={`Assign an action to ${first}…`}
                      value={text}
                      disabled={adding}
                      onChange={event => setText(event.target.value)}
                      className="min-w-0 flex-1 border-0 bg-transparent p-0 text-sm text-foreground placeholder:text-muted-foreground focus:outline-none focus:ring-0"
                    />
                    <ForkVoiceButton />
                  </form>
                  <div>
                    <h2 className="pb-1 font-semibold">{first}&apos;s open actions</h2>
                    {open.length === 0 ? (
                      <p className="py-2 text-muted-foreground">Nothing open. Actions a meeting gives to {first}, and ones you assign here, appear in this list.</p>
                    ) : (
                      <ul>{open.map(actionRow)}</ul>
                    )}
                  </div>
                  {done.length > 0 && (
                    <div>
                      <h2 className="pb-1 font-semibold text-foreground/80">Done <span className="font-normal text-muted-foreground">{done.length}</span></h2>
                      <ul>{done.map(actionRow)}</ul>
                    </div>
                  )}
                </>
              )}

              {tab === 'meetings' &&
                (page.recorded.length === 0 ? (
                  <p className="text-muted-foreground">No recorded meetings with {first} yet.</p>
                ) : (
                  <ul>
                    {page.recorded.map(meeting => (
                      <li key={meeting.id}>
                        <button
                          type="button"
                          onClick={() => openMeeting(meeting.id, meeting.title)}
                          className={`flex w-full items-baseline gap-4 border-b border-border/50 px-1 py-2.5 text-left hover:bg-hover/40 ${focusRing}`}
                        >
                          <span className="w-[110px] flex-shrink-0 text-muted-foreground">{forkMeetingDay(meeting.started_at)}</span>
                          <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                            <span className="truncate font-semibold">{meetingName(meeting)}</span>
                            {meeting.first_line && <span className="truncate text-foreground/80">{meeting.first_line}</span>}
                          </span>
                          {meeting.actions_open > 0 && <span className="flex-shrink-0 text-muted-foreground">{meeting.actions_open} open</span>}
                        </button>
                      </li>
                    ))}
                  </ul>
                ))}

              {tab === 'notes' && (
                <div className="flex flex-col gap-1.5">
                  <label htmlFor="fork-person-notes" className="text-muted-foreground">
                    Only you see these. They also appear on the prep page of your next meeting with {first}.
                  </label>
                  <textarea
                    id="fork-person-notes"
                    value={notes}
                    rows={10}
                    placeholder={`What to remember about ${first}`}
                    onChange={event => setNotes(event.target.value)}
                    onBlur={() => {
                      if (notes.trim() !== (page.notes ?? '')) {
                        void change({ notes: notes.trim() }).catch(error => toast.error("Couldn't save the notes", { description: String(error) }));
                      }
                    }}
                    className={`w-full resize-y rounded-[10px] border border-input bg-card px-3 py-2 leading-relaxed text-foreground placeholder:text-muted-foreground ${focusRing}`}
                  />
                  <span className="text-xs text-muted-foreground">Saved when you click away.</span>
                </div>
              )}
            </div>
          </section>

          <aside className="flex w-[320px] flex-shrink-0 flex-col gap-3.5 overflow-y-auto border-l border-border bg-panel px-5 py-[22px]">
            <h2 className="font-semibold">Next with {first}</h2>
            {next ? (
              <Link href={forkUpcomingHref(next.key)} className={`flex flex-col gap-1 rounded-[10px] border border-border bg-card p-3 hover:border-input ${focusRing}`}>
                <span className="font-semibold">{next.title}</span>
                <span className="text-muted-foreground">
                  {forkShortDay(next.start)} {forkClockTime(new Date(next.start))} · Prepare →
                </span>
              </Link>
            ) : (
              <p className="text-muted-foreground">Nothing in your calendar for the next 7 days.</p>
            )}
            <h2 className="pt-1.5 font-semibold">Recent meetings</h2>
            {page.recorded.length === 0 && <p className="text-muted-foreground">None yet.</p>}
            {page.recorded.slice(0, 3).map(meeting => (
              <button key={meeting.id} type="button" onClick={() => openMeeting(meeting.id, meeting.title)} className={`flex flex-col gap-[3px] rounded text-left ${focusRing}`}>
                <span className="font-medium">{meetingName(meeting)}</span>
                <span className="line-clamp-2 text-xs text-muted-foreground">
                  {[forkShortDay(meeting.started_at), meeting.first_line].filter(Boolean).join(' · ')}
                </span>
              </button>
            ))}
            <h2 className="pt-1.5 font-semibold">Notes about {first}</h2>
            {page.notes ? (
              <p className="whitespace-pre-wrap leading-normal text-foreground/80">{page.notes}</p>
            ) : (
              <button type="button" onClick={() => setTab('notes')} className={`self-start rounded text-primary hover:underline ${focusRing}`}>Add a note</button>
            )}
          </aside>

          <ForkActionDrawer
            action={opened}
            people={people}
            onClose={() => setOpenId(null)}
            onChanged={() => void load()}
            onDeleted={() => void load()}
            onOpenMeeting={(action, seconds) => {
              if (action.meeting_id) openMeeting(action.meeting_id, action.meeting_title ?? '', seconds);
            }}
          />
          <ForkFieldsDialog
            open={dialog === 'rename'}
            title="Rename"
            description="The name shown in Notewright. Your calendar is not changed."
            fields={[{ label: 'Name', value: page.name ?? '' }]}
            saveLabel="Save"
            onClose={() => setDialog(null)}
            onSave={([value]) => change({ name: value })}
          />
          <ForkFieldsDialog
            open={dialog === 'email'}
            title="Change email"
            description="Used to recognise this person in calendar events. Leave it empty to remove it."
            fields={[{ label: 'Email', value: page.email ?? '', type: 'email' }]}
            saveLabel="Save"
            onClose={() => setDialog(null)}
            onSave={([value]) => change({ email: value })}
          />
          <ForkFieldsDialog
            open={dialog === 'delete'}
            title={`Delete ${name}?`}
            description="They leave People. Their actions stay, with the name kept as plain text."
            fields={[]}
            saveLabel="Delete"
            onClose={() => setDialog(null)}
            onSave={async () => {
              await forkPersonDelete(personId);
              router.push('/people');
            }}
          />
        </>
      )}
    </div>
  );
}

/** `/people` (the list) or `/people?id=...` (one person). */
export function ForkPeople({ personId }: { personId: string | null }) {
  return personId ? <PersonPage personId={personId} /> : <PeopleList />;
}
