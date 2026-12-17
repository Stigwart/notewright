'use client';

// FORK: F13 - Settings → Integrations: connect AI tools to my meetings through
// the bundled, read-only MCP server.
import React, { useEffect, useState } from 'react';
import { AlertTriangle, Copy, ShieldAlert } from 'lucide-react';
import { toast } from 'sonner';
import { forkMcpInfo, forkMcpTest, type ForkMcpInfo, type ForkMcpTest } from '@/lib/forkMcp';

const buttonClass =
  'px-3 py-2 text-sm border border-input rounded-md hover:bg-panel transition-colors disabled:opacity-50 focus:outline-none focus-visible:ring-2 focus-visible:ring-ring';
const codeClass =
  'p-3 text-xs font-mono whitespace-pre-wrap break-all bg-panel border border-border rounded-md select-text focus:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function Snippet({ title, where, code, label }: { title: string; where: string; code: string; label: string }) {
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      toast.success('Copied');
    } catch (error) {
      toast.error('Could not copy', { description: String(error) });
    }
  };
  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between gap-4">
        <div className="text-sm font-medium">{title}</div>
        <button className={`flex items-center gap-2 ${buttonClass}`} aria-label={`Copy the ${label}`} onClick={copy}>
          <Copy className="w-4 h-4" aria-hidden="true" />
          Copy
        </button>
      </div>
      <pre tabIndex={0} aria-label={`The ${label}`} className={codeClass}>
        <code>{code}</code>
      </pre>
      <div className="text-xs text-muted-foreground">{where}</div>
    </div>
  );
}

export function ForkMcpSettings() {
  const [info, setInfo] = useState<ForkMcpInfo | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<ForkMcpTest | null>(null);

  useEffect(() => {
    forkMcpInfo()
      .then(setInfo)
      .catch(error => {
        setLoadError(String(error));
        toast.error('Could not load the AI tools settings', { description: String(error) });
      });
  }, []);

  const runTest = async () => {
    setTesting(true);
    setResult(null);
    try {
      setResult(await forkMcpTest());
    } catch (error) {
      setResult({ ok: false, meetings: null, message: String(error) });
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="space-y-6 mt-6">
      <div>
        <h3 className="text-lg font-semibold mb-4">AI tools (MCP)</h3>
        <p className="text-sm text-muted-foreground">
          AI tools such as Claude Desktop and Claude Code can search and read your meetings through Notewright&apos;s MCP
          server: summaries, notes, action items, people and, when asked, transcripts. It only reads the meetings folder
          – it cannot change, delete or record anything – and it works when Notewright is not running.
        </p>
      </div>

      <div className="flex items-start gap-3 p-4 border border-primary/30 rounded-lg bg-selection">
        <ShieldAlert className="w-5 h-5 text-primary shrink-0 mt-0.5" aria-hidden="true" />
        <p className="text-sm text-primary">
          Any AI tool you connect can read your meeting summaries, notes, actions and transcripts. A tool that uses a
          cloud model sends what it reads to that provider.
        </p>
      </div>

      {loadError && !info && (
        <div className="flex items-start gap-3 p-4 border border-warning-border rounded-lg bg-warning">
          <AlertTriangle className="w-5 h-5 text-warning-foreground shrink-0 mt-0.5" aria-hidden="true" />
          <div className="text-sm text-warning-foreground">The settings for AI tools could not be loaded: {loadError}</div>
        </div>
      )}

      {info && !info.available && (
        <div className="flex items-start gap-3 p-4 border border-warning-border rounded-lg bg-warning">
          <AlertTriangle className="w-5 h-5 text-warning-foreground shrink-0 mt-0.5" aria-hidden="true" />
          <div className="text-sm text-warning-foreground">{info.message}</div>
        </div>
      )}

      {info && info.available && (
        <div className="p-4 border rounded-lg space-y-6">
          <Snippet
            title="Claude Desktop"
            label="Claude Desktop configuration"
            code={info.claude_desktop_json}
            where={
              'In Claude Desktop open Settings → Developer → Edit Config, paste this into the file (if it already has "mcpServers", add the "' +
              info.server_name +
              '" entry inside it), save, then quit and reopen Claude Desktop.'
            }
          />
          <Snippet
            title="Claude Code"
            label="Claude Code command"
            code={info.claude_code_command}
            where="Run this once in Terminal; it adds Notewright for you, so it works in every folder."
          />
        </div>
      )}

      {info && (
        <div className="p-4 border rounded-lg bg-panel space-y-3">
          <div>
            <div className="font-medium mb-1">Meetings folder being served</div>
            <div className="text-sm text-muted-foreground break-all">{info.meetings_folder}</div>
            <div className="text-xs text-muted-foreground mt-1">Change it in Storage &amp; Export; connected tools follow the change.</div>
          </div>
          {info.available && (
            <div className="flex flex-wrap items-center gap-3">
              <button className={buttonClass} disabled={testing} onClick={runTest}>
                Test
              </button>
              <span
                aria-live="polite"
                className={`text-sm ${result && !result.ok ? 'text-destructive' : 'text-foreground'}`}
              >
                {testing ? 'Testing…' : result ? result.message : ''}
              </span>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
