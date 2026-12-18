'use client';

// FORK: redesign phase 3 (S06) - All actions as a board. Columns by status:
// drag a card to another column to change its status (RD-8, dnd-kit), never
// its owner. Columns by person show who holds what, and do not drag.

import { useState, type ReactNode } from 'react';
import {
  DndContext, DragOverlay, KeyboardSensor, PointerSensor, useDraggable, useDroppable, useSensor, useSensors,
  type DragEndEvent,
} from '@dnd-kit/core';
import { ForkAvatar, ForkOwnerCheck } from '@/components/ForkAvatar';
import {
  forkDueLabel, forkOwnerName, type ForkActionGroup, type ForkActionStatus, type ForkListedAction,
} from '@/lib/forkActions';

const DOTS: Record<string, string> = { todo: '#AEAEB2', doing: '#7FA3BF', waiting: '#CFB877', done: '#8FA67D' };
const focusRing = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const card = 'block w-full rounded-[10px] border border-border bg-card px-3 py-2.5 text-left shadow-sm';

function CardBody({ action, source }: { action: ForkListedAction; source: string }) {
  const due = forkDueLabel(action);
  const owner = forkOwnerName(action);
  return (
    <>
      <span className={`block break-words text-sm font-medium ${action.done ? 'text-muted-foreground line-through' : 'text-foreground'}`}>
        {action.task}
      </span>
      <span className="mt-2 flex items-center gap-1.5 text-xs text-muted-foreground">
        {owner && <ForkAvatar name={owner} me={action.owner_is_me} size={18} />}
        {action.owner_check && <ForkOwnerCheck />}
        {due && <span className={`flex-shrink-0 ${due.overdue ? 'font-medium text-destructive' : ''}`}>{due.overdue ? `${due.text}, overdue` : due.text}</span>}
        <span className="ml-auto min-w-0 truncate">{source}</span>
      </span>
    </>
  );
}

function Card({ action, source, draggable, onOpen }: { action: ForkListedAction; source: string; draggable: boolean; onOpen: () => void }) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({ id: action.id, disabled: !draggable });
  return (
    <button
      ref={setNodeRef}
      type="button"
      onClick={onOpen}
      {...(draggable ? listeners : {})}
      {...(draggable ? attributes : {})}
      className={`${card} hover:border-input ${focusRing} ${isDragging ? 'opacity-40' : ''} ${draggable ? 'cursor-grab' : ''}`}
    >
      <CardBody action={action} source={source} />
    </button>
  );
}

function Column({ group, droppable, children }: { group: ForkActionGroup; droppable: boolean; children: ReactNode }) {
  const { setNodeRef, isOver } = useDroppable({ id: group.key, disabled: !droppable });
  return (
    <section
      ref={setNodeRef}
      aria-label={group.label}
      className={`flex w-0 min-w-[160px] flex-1 flex-col rounded-[12px] bg-panel ${isOver ? 'ring-2 ring-primary' : ''}`}
    >
      <h2 className="flex items-center gap-2 px-3 pb-2 pt-3 text-[13px] font-semibold">
        {DOTS[group.key] && <span className="h-2 w-2 flex-shrink-0 rounded-full" style={{ background: DOTS[group.key] }} aria-hidden="true" />}
        <span className="min-w-0 truncate">{group.label}</span>
        <span className="font-normal text-muted-foreground">{group.actions.length}</span>
      </h2>
      <div className="flex min-h-[60px] flex-1 flex-col gap-2 overflow-y-auto px-2 pb-3">{children}</div>
    </section>
  );
}

export function ForkActionsBoard({ columns, byStatus, sourceOf, onOpen, onStatus }: {
  columns: ForkActionGroup[];
  /** True when the columns are the four statuses, so cards can be dragged. */
  byStatus: boolean;
  sourceOf: (action: ForkListedAction) => string;
  onOpen: (action: ForkListedAction) => void;
  onStatus: (action: ForkListedAction, status: ForkActionStatus) => void;
}) {
  const [dragging, setDragging] = useState<ForkListedAction | null>(null);
  // A small move starts a drag; a plain click still opens the drawer.
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }), useSensor(KeyboardSensor));
  const find = (id: string) => columns.flatMap(column => column.actions).find(action => action.id === id) ?? null;

  const drop = (event: DragEndEvent) => {
    setDragging(null);
    const action = find(String(event.active.id));
    const status = event.over ? (String(event.over.id) as ForkActionStatus) : null;
    if (action && status && action.status !== status) onStatus(action, status);
  };

  return (
    <DndContext
      sensors={sensors}
      onDragStart={event => setDragging(find(String(event.active.id)))}
      onDragCancel={() => setDragging(null)}
      onDragEnd={drop}
    >
      <div className="flex min-h-0 flex-1 gap-3 overflow-x-auto px-5 pb-5 pt-3">
        {columns.length === 0 && <p className="mt-16 w-full text-center text-muted-foreground">Nothing open.</p>}
        {columns.map(column => (
          <Column key={column.key} group={column} droppable={byStatus}>
            {column.actions.map(action => (
              <Card key={action.id} action={action} source={sourceOf(action)} draggable={byStatus} onOpen={() => onOpen(action)} />
            ))}
            {column.actions.length === 0 && <p className="px-1 py-2 text-xs text-muted-foreground">Nothing here.</p>}
          </Column>
        ))}
      </div>
      <DragOverlay>
        {dragging && (
          <div className={`${card} cursor-grabbing shadow-lg`}>
            <CardBody action={dragging} source={sourceOf(dragging)} />
          </div>
        )}
      </DragOverlay>
    </DndContext>
  );
}
