'use client';

import { ArrowUpRight } from 'lucide-react';
import { invoke } from '@tauri-apps/api/core';
import { toast } from 'sonner';

// FORK: upstream community and sales links replaced with the fork's issue tracker
const cards: { title: string; description: string; links: { label: string; url: string; icon?: string }[] }[] = [
  {
    title: 'Report a bug or note an idea',
    description: 'Notewright is a personal fork. Issues are tracked on its GitHub repository.',
    links: [{ label: 'Open GitHub issues', url: 'https://github.com/Stigwart/notewright/issues' }],
  },
];

async function openExternalLink(url: string) {
  try {
    await invoke('open_external_url', { url });
  } catch (error) {
    console.error('Failed to open feedback link:', error);
    toast.error('Could not open this link. Please check your default browser and try again.');
  }
}

export default function FeedbackPage() {

  return (
    <div className="h-full overflow-y-auto bg-panel">
      <div className="mx-auto w-full max-w-6xl px-8 py-8">

        <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,300px),1fr))] gap-5">
          {cards.map(card => (
            <article key={card.title} className="flex min-h-40 flex-col rounded-lg border border-border bg-background p-5 pb-3">
              <h2 className="text-lg font-semibold leading-6 text-foreground">{card.title}</h2>
              <p className="mt-2 text-sm leading-5 text-muted-foreground">{card.description}</p>
              <div className="mt-auto flex flex-wrap items-center gap-x-6">
                {card.links.map(link => (
                  <button
                    key={link.url}
                    type="button"
                    onClick={() => void openExternalLink(link.url)}
                    aria-label={`${link.label}`}
                    title={`${link.label}`}
                    className={`inline-flex min-h-11 items-center justify-center gap-1 rounded text-sm font-semibold text-foreground transition-colors hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 ${'icon' in link ? 'min-w-11' : ''}`}
                  >
                    {'icon' in link ? (
                      <svg aria-hidden="true" focusable="false" className="h-5 w-5">
                        <use href={`/social-icons.svg#${link.icon}`} />
                      </svg>
                    ) : (
                      <>
                        {link.label}
                        <ArrowUpRight aria-hidden="true" className="h-3 w-3" />
                      </>
                    )}
                  </button>
                ))}
              </div>
            </article>
          ))}
        </div>
      </div>
    </div>
  );
}
