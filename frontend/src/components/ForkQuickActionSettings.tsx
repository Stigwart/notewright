'use client';

// FORK: F11 - Settings -> Templates, second card: the built-in quick actions
// (read-only, Duplicate) and my saved prompts (Edit, Duplicate, Delete),
// with a form and Import / Export.

import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import { useConfig } from '@/contexts/ConfigContext';
import {
  FORK_QUICK_INPUT_LABELS,
  FORK_QUICK_NAME_MAX,
  FORK_QUICK_OUTPUT_LABELS,
  FORK_QUICK_PROMPT_MAX,
  forkCopyName,
  forkErrorText,
  forkQuickActionErrorField,
  forkQuickActionReads,
  forkQuickActionsDeletePrompt,
  forkQuickActionsExport,
  forkQuickActionsImport,
  forkQuickActionsList,
  forkQuickActionsSavePrompt,
  type ForkQuickAction,
  type ForkQuickActionInput,
  type ForkQuickActionOutput,
} from '@/lib/forkQuickActions';

const buttonClass =
  'px-3 py-2 text-sm border border-input rounded-md hover:bg-panel transition-colors disabled:opacity-50';
const primaryButtonClass =
  'px-3 py-2 text-sm rounded-md bg-primary text-primary-foreground hover:bg-primary/90 transition-colors disabled:opacity-50';
const quietButtonClass = 'px-2 py-1 text-sm text-foreground rounded-md hover:bg-secondary transition-colors';

type Field = 'name' | 'prompt' | 'input' | 'output';

interface Form {
  /** Empty for a new quick action. */
  id: string;
  name: string;
  prompt: string;
  input: ForkQuickActionInput;
  output: ForkQuickActionOutput;
}

const NEW_FORM: Form = { id: '', name: '', prompt: '', input: 'summary', output: 'document' };

export function ForkQuickActionSettings() {
  const { modelConfig } = useConfig();
  const [actions, setActions] = useState<ForkQuickAction[] | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [errors, setErrors] = useState<Partial<Record<Field | 'form', string>>>({});
  const [saving, setSaving] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  const refresh = useCallback(() => {
    forkQuickActionsList()
      .then(setActions)
      .catch(error => toast.error(forkErrorText(error)));
  }, []);

  useEffect(refresh, [refresh]);

  const open = (next: Form) => {
    setErrors({});
    setForm(next);
  };

  const duplicate = (action: ForkQuickAction) =>
    open({
      id: '',
      name: forkCopyName(action.name, (actions ?? []).map(a => a.name)),
      prompt: action.prompt,
      input: action.input,
      output: action.output,
    });

  const save = async () => {
    if (!form) return;
    setSaving(true);
    setErrors({});
    try {
      setActions(await forkQuickActionsSavePrompt({ ...form, builtin: false }));
      toast.success(`Saved “${form.name.trim()}”`);
      setForm(null);
    } catch (error) {
      const message = forkErrorText(error);
      setErrors({ [forkQuickActionErrorField(message) ?? 'form']: message });
    } finally {
      setSaving(false);
    }
  };

  const remove = async (action: ForkQuickAction) => {
    // First click asks, second click deletes (as for templates). Outputs it saved stay.
    if (confirmDelete !== action.id) {
      setConfirmDelete(action.id);
      return;
    }
    setConfirmDelete(null);
    try {
      setActions(await forkQuickActionsDeletePrompt(action.id));
      if (form?.id === action.id) setForm(null);
      toast.success(`Deleted “${action.name}”`);
    } catch (error) {
      toast.error(forkErrorText(error));
    }
  };

  const importFile = async () => {
    try {
      const report = await forkQuickActionsImport();
      if (!report) return;
      toast.success(report.message);
      refresh();
    } catch (error) {
      toast.error(forkErrorText(error));
    }
  };

  const exportFile = async () => {
    try {
      const path = await forkQuickActionsExport();
      if (path) toast.success(`Exported to ${path}`);
    } catch (error) {
      toast.error(forkErrorText(error));
    }
  };

  const fieldError = (field: Field | 'form') =>
    errors[field] ? (
      <p id={`fork-qa-${field}-error`} role="alert" className="mt-1 text-xs text-destructive">
        {errors[field]}
      </p>
    ) : null;

  const describedBy = (field: Field) => (errors[field] ? `fork-qa-${field}-error` : undefined);

  const row = (action: ForkQuickAction) => (
    <div key={action.id} className="flex items-center justify-between gap-4 py-2">
      <div className="min-w-0">
        <div className="truncate text-sm font-medium">{action.name}</div>
        <div className="text-xs text-muted-foreground">
          Reads: {forkQuickActionReads(action)} · Makes: {FORK_QUICK_OUTPUT_LABELS[action.output]}
        </div>
      </div>
      <div className="flex flex-shrink-0 gap-1">
        {!action.builtin && (
          <button
            className={quietButtonClass}
            onClick={() =>
              open({ id: action.id, name: action.name, prompt: action.prompt, input: action.input, output: action.output })
            }
            aria-label={`Edit ${action.name}`}
          >
            Edit
          </button>
        )}
        <button className={quietButtonClass} onClick={() => duplicate(action)} aria-label={`Duplicate ${action.name}`}>
          Duplicate
        </button>
        {!action.builtin && (
          <button
            className={`${quietButtonClass} hover:text-destructive ${confirmDelete === action.id ? 'text-destructive font-medium' : ''}`}
            onClick={() => remove(action)}
            onBlur={() => setConfirmDelete(null)}
            aria-label={confirmDelete === action.id ? `Really delete ${action.name}?` : `Delete ${action.name}`}
          >
            {confirmDelete === action.id ? 'Really delete?' : 'Delete'}
          </button>
        )}
      </div>
    </div>
  );

  const builtins = (actions ?? []).filter(action => action.builtin);
  const saved = (actions ?? []).filter(action => !action.builtin);

  return (
    <div className="mt-6 space-y-4 rounded-lg border p-4">
      <div className="flex items-center justify-between gap-4">
        <div>
          <div className="font-medium">Quick actions</div>
          <div className="text-sm text-muted-foreground">
            One-click jobs on a meeting from the “Quick actions” menu. Runs with your summary model:{' '}
            <span className="font-medium">
              {modelConfig.provider}:{modelConfig.model}
            </span>
            . Prompts and meeting text go only to that model.
          </div>
        </div>
        <div className="flex flex-shrink-0 gap-2">
          <button className={buttonClass} onClick={importFile}>
            Import
          </button>
          <button className={buttonClass} onClick={exportFile} disabled={saved.length === 0}>
            Export
          </button>
        </div>
      </div>

      {actions === null ? (
        <div className="h-16 animate-pulse rounded bg-secondary" />
      ) : (
        <>
          <div>
            <div className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">Built in</div>
            <div className="divide-y">{builtins.map(row)}</div>
          </div>
          <div>
            <div className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">Your quick actions</div>
            {saved.length === 0 ? (
              <p className="py-2 text-sm text-muted-foreground">None yet. Make one, or duplicate a built-in to change it.</p>
            ) : (
              <div className="divide-y">{saved.map(row)}</div>
            )}
          </div>
        </>
      )}

      {form ? (
        <div className="space-y-3 rounded-md border border-border bg-panel p-4">
          <div className="font-medium">{form.id ? 'Edit quick action' : 'New quick action'}</div>
          <div>
            <label htmlFor="fork-qa-name" className="block text-sm font-medium">
              Name
            </label>
            <input
              id="fork-qa-name"
              className="mt-1 w-full rounded-md border border-input px-2 py-1.5 text-sm"
              value={form.name}
              maxLength={FORK_QUICK_NAME_MAX}
              aria-invalid={!!errors.name}
              aria-describedby={describedBy('name')}
              onChange={event => setForm({ ...form, name: event.target.value })}
            />
            {fieldError('name')}
          </div>
          <div>
            <label htmlFor="fork-qa-prompt" className="block text-sm font-medium">
              Prompt
            </label>
            <textarea
              id="fork-qa-prompt"
              className="mt-1 h-40 w-full rounded-md border border-input px-2 py-1.5 text-sm"
              value={form.prompt}
              maxLength={FORK_QUICK_PROMPT_MAX}
              aria-invalid={!!errors.prompt}
              aria-describedby={describedBy('prompt')}
              placeholder="What should the model write? For example: List every decision, one line each."
              onChange={event => setForm({ ...form, prompt: event.target.value })}
            />
            <div className="text-xs text-muted-foreground">
              {form.prompt.length.toLocaleString()} of {FORK_QUICK_PROMPT_MAX.toLocaleString()} characters
            </div>
            {fieldError('prompt')}
          </div>
          <div className="flex flex-wrap gap-6">
            <div>
              <label htmlFor="fork-qa-input" className="block text-sm font-medium">
                Reads
              </label>
              <select
                id="fork-qa-input"
                className="mt-1 rounded-md border border-input px-2 py-1.5 text-sm"
                value={form.input}
                aria-invalid={!!errors.input}
                aria-describedby={describedBy('input')}
                onChange={event => setForm({ ...form, input: event.target.value as ForkQuickActionInput })}
              >
                {Object.entries(FORK_QUICK_INPUT_LABELS).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              {fieldError('input')}
            </div>
            <div>
              <label htmlFor="fork-qa-output" className="block text-sm font-medium">
                Makes
              </label>
              <select
                id="fork-qa-output"
                className="mt-1 rounded-md border border-input px-2 py-1.5 text-sm"
                value={form.output}
                aria-invalid={!!errors.output}
                aria-describedby={describedBy('output')}
                onChange={event => setForm({ ...form, output: event.target.value as ForkQuickActionOutput })}
              >
                {Object.entries(FORK_QUICK_OUTPUT_LABELS).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
              {fieldError('output')}
            </div>
          </div>
          {fieldError('form')}
          <div className="flex gap-2">
            <button className={primaryButtonClass} onClick={save} disabled={saving}>
              Save
            </button>
            <button className={buttonClass} onClick={() => setForm(null)} disabled={saving}>
              Cancel
            </button>
          </div>
        </div>
      ) : (
        <button className={buttonClass} onClick={() => open(NEW_FORM)}>
          New quick action
        </button>
      )}
    </div>
  );
}
