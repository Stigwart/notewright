'use client';

// FORK: redesign S03 (RD-21) - the meeting page's "···" menu: the controls
// used now and then, which used to sit in rows of buttons above the summary
// and the transcript.
import { useState } from 'react';
import { Check, MoreHorizontal } from 'lucide-react';
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuSub,
  DropdownMenuSubContent, DropdownMenuSubTrigger, DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { VisuallyHidden } from '@/components/ui/visually-hidden';
import { ModelSettingsModal, type ModelConfig } from '@/components/ModelSettingsModal';
import { RetranscribeDialog } from '@/components/MeetingDetails/RetranscribeDialog';
import { ForkMeetingCalendar } from '@/components/ForkMeetingCalendar';
import { toast } from 'sonner';
import { forkActionsReread } from '@/lib/forkActions';

export interface ForkMeetingMenuProps {
  meetingId: string;
  meetingFolderPath: string | null;
  hasSummary: boolean;
  hasTranscript: boolean;
  generating: boolean;
  /** Why a summary cannot be written just now, or null. */
  generateBlocked: string | null;
  onGenerate: () => void;
  onStop: () => void;
  templates: { id: string; name: string; description: string }[];
  selectedTemplate: string;
  onTemplateSelect: (id: string, name: string) => void;
  modelConfig: ModelConfig;
  setModelConfig: (config: ModelConfig | ((prev: ModelConfig) => ModelConfig)) => void;
  onSaveModelConfig: (config?: ModelConfig) => Promise<void>;
  modelOpen: boolean;
  onModelOpenChange: (open: boolean) => void;
  canRetranscribe: boolean;
  onRetranscribed: () => void;
  onCopySummary: () => void;
  onCopyTranscript: () => void;
  onOpenFolder: () => void;
  onRename: () => void;
  onDelete: () => void;
}

export function ForkMeetingMenu(props: ForkMeetingMenuProps) {
  const [retranscribe, setRetranscribe] = useState(false);
  const [calendar, setCalendar] = useState(false);

  const rebuildActions = () => {
    forkActionsReread(props.meetingId)
      .then(view => {
        if (view.run?.status === 'failed') toast.error("Couldn't read the actions from this summary.");
        else if (view.pending) toast.message('The summary lists different actions. Choose on the Summary tab.');
        else toast.success('Actions are up to date with the summary.');
      })
      .catch(error => toast.error("Couldn't rebuild the actions", { description: String(error) }));
  };

  return (
    <>
      <DropdownMenu modal={false}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            aria-label="More: regenerate, template, rebuild actions, model, re-transcribe, copy, calendar event, open folder, rename, delete"
            title="More"
            className="flex h-7 w-[30px] flex-shrink-0 items-center justify-center rounded-[7px] border border-input bg-card text-muted-foreground hover:bg-hover/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring data-[state=open]:bg-hover"
          >
            <MoreHorizontal className="h-4 w-4" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-60 text-[13px]">
          {props.generating ? (
            <DropdownMenuItem onSelect={props.onStop}>Stop writing the summary</DropdownMenuItem>
          ) : (
            <DropdownMenuItem
              onSelect={props.onGenerate}
              disabled={!props.hasTranscript || props.generateBlocked !== null}
              title={props.generateBlocked ?? undefined}
            >
              {props.hasSummary ? 'Regenerate summary' : 'Generate summary'}
            </DropdownMenuItem>
          )}
          {props.templates.length > 0 && (
            <DropdownMenuSub>
              <DropdownMenuSubTrigger>Template</DropdownMenuSubTrigger>
              <DropdownMenuSubContent className="max-h-80 overflow-y-auto text-[13px]">
                {props.templates.map(template => (
                  <DropdownMenuItem
                    key={template.id}
                    onSelect={() => props.onTemplateSelect(template.id, template.name)}
                    title={template.description}
                    className="flex items-center justify-between gap-3"
                  >
                    <span>{template.name}</span>
                    {props.selectedTemplate === template.id && <Check className="h-3.5 w-3.5 text-primary" aria-label="Chosen" />}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuSubContent>
            </DropdownMenuSub>
          )}
          {/* FORK: redesign phase 3 - reads the summary's actions again. */}
          <DropdownMenuItem onSelect={rebuildActions} disabled={!props.hasSummary || props.generating}>Rebuild actions</DropdownMenuItem>
          <DropdownMenuItem onSelect={() => props.onModelOpenChange(true)}>Model…</DropdownMenuItem>
          {props.canRetranscribe && <DropdownMenuItem onSelect={() => setRetranscribe(true)}>Re-transcribe…</DropdownMenuItem>}
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={props.onCopySummary} disabled={!props.hasSummary}>Copy summary</DropdownMenuItem>
          <DropdownMenuItem onSelect={props.onCopyTranscript} disabled={!props.hasTranscript}>Copy transcript</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => setCalendar(true)}>Calendar event…</DropdownMenuItem>
          <DropdownMenuItem onSelect={props.onOpenFolder}>Open folder</DropdownMenuItem>
          <DropdownMenuItem onSelect={props.onRename}>Rename…</DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={props.onDelete} className="text-destructive focus:text-destructive">Delete…</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>

      <Dialog open={props.modelOpen} onOpenChange={props.onModelOpenChange}>
        <DialogContent aria-describedby={undefined}>
          <VisuallyHidden>
            <DialogTitle>Model Settings</DialogTitle>
          </VisuallyHidden>
          <ModelSettingsModal
            onSave={async config => {
              await props.onSaveModelConfig(config);
              props.onModelOpenChange(false);
            }}
            modelConfig={props.modelConfig}
            setModelConfig={props.setModelConfig}
            skipInitialFetch={true}
            layout="dialog"
          />
        </DialogContent>
      </Dialog>

      <Dialog open={calendar} onOpenChange={setCalendar}>
        <DialogContent className="sm:max-w-xl">
          <DialogHeader>
            <DialogTitle>Calendar event</DialogTitle>
            <DialogDescription>The calendar event this recording belongs to. It gives the meeting its name and people.</DialogDescription>
          </DialogHeader>
          <div className="overflow-hidden rounded-[10px] border border-border">
            <ForkMeetingCalendar meetingId={props.meetingId} forkAlwaysShow />
          </div>
        </DialogContent>
      </Dialog>

      {props.canRetranscribe && props.meetingFolderPath && (
        <RetranscribeDialog
          open={retranscribe}
          onOpenChange={setRetranscribe}
          meetingId={props.meetingId}
          meetingFolderPath={props.meetingFolderPath}
          onComplete={props.onRetranscribed}
        />
      )}
    </>
  );
}
