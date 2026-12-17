'use client';

// FORK: CS-1 - shown in the summary model settings when "Claude (your
// subscription)" is chosen: whether the Claude tool on this Mac is installed
// and signed in with a Claude account.

import { useCallback, useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { RefreshCw } from 'lucide-react';

type ClaudeCliStatus = {
  state: 'ready' | 'missing' | 'signed_out' | 'not_subscription' | 'unknown';
  message: string;
  plan: string | null;
};

export function ForkClaudeSubscriptionStatus() {
  const [status, setStatus] = useState<ClaudeCliStatus | null>(null);
  const [checking, setChecking] = useState(false);

  const check = useCallback(async () => {
    setChecking(true);
    try {
      setStatus(await invoke<ClaudeCliStatus>('fork_claude_cli_status'));
    } catch {
      setStatus({
        state: 'unknown',
        message: 'Notewright could not check Claude on this Mac.',
        plan: null,
      });
    } finally {
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    void check();
  }, [check]);

  const ready = status?.state === 'ready';

  return (
    <div className="space-y-2 border-t pt-4 text-sm" data-testid="fork-claude-subscription">
      <p className="text-foreground">
        Summaries are written by Claude Code on this Mac, signed in with your Claude plan. No API
        key is needed and no API credits are spent. Each summary counts towards your plan&apos;s
        usage limits, and the transcript is sent to Anthropic.
      </p>
      <div
        className={
          'flex items-start justify-between gap-3 rounded-md border px-3 py-2 ' +
          (status === null
            ? 'border-border bg-panel text-muted-foreground'
            : ready
              ? 'border-success/30 bg-success/10 text-success'
              : 'border-warning-border bg-warning text-warning-foreground')
        }
      >
        <span role="status">{status === null ? 'Checking Claude…' : status.message}</span>
        <button
          type="button"
          onClick={() => void check()}
          disabled={checking}
          className="flex shrink-0 items-center gap-1 text-xs underline disabled:opacity-50"
        >
          <RefreshCw className={'h-3 w-3' + (checking ? ' animate-spin' : '')} />
          Check again
        </button>
      </div>
    </div>
  );
}
