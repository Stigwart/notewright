'use client';

import React, { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { TranscriptSettings } from '@/components/TranscriptSettings';
import { RecordingSettings } from '@/components/RecordingSettings';
import { PreferenceSettings } from '@/components/PreferenceSettings';
import { ForkGeneralSettings } from '@/components/ForkGeneralSettings'; // FORK: redesign
import { SummaryModelSettings } from '@/components/SummaryModelSettings';
import { BetaSettings } from '@/components/BetaSettings';
import { About } from '@/components/About';
import { ForkExportSettings } from '@/components/ForkExportSettings'; // FORK
import { ForkAutoRecordSettings } from '@/components/ForkAutoRecordSettings'; // FORK
import { ForkCalendarSettings } from '@/components/ForkCalendarSettings'; // FORK
import { ForkUpcomingSettings } from '@/components/ForkUpcomingSettings'; // FORK: F12
import { ForkTemplateSettings } from '@/components/ForkTemplateSettings'; // FORK
import { ForkQuickActionSettings } from '@/components/ForkQuickActionSettings'; // FORK: F11
import { ForkVocabularySettings } from '@/components/ForkVocabularySettings'; // FORK
import { ForkFinalTranscriptSettings } from '@/components/ForkFinalTranscriptSettings'; // FORK
import { ForkSpeakerSeparationSettings } from '@/components/ForkSpeakers'; // FORK: CT-14
import { ForkMcpSettings } from '@/components/ForkMcpSettings'; // FORK: F13
import { ForkVoiceSettings } from '@/components/ForkVoiceSettings'; // FORK: redesign phase 4
import { useConfig } from '@/contexts/ConfigContext';
// FORK: the section icons from before the redesign, brought back.
import { Settings2, Mic, Radio, CalendarDays, LayoutTemplate, Wand2, BookA, ListChecks, Database as DatabaseIcon, SparkleIcon, FolderOutput, Plug, Info } from 'lucide-react';
import { Tabs, TabsList, TabsTrigger, TabsContent } from '@/components/ui/tabs';

// FORK: UX-4 - sections down the left, grouped. Redesign (S15): General first,
// the groups and names from the mockup, Beta under About (RD-15).
const GROUPS = [
  { label: '', tabs: [{ value: 'general', label: 'General', icon: Settings2 }] },
  {
    label: 'Recording',
    tabs: [
      { value: 'recording', label: 'Devices', icon: Mic },
      { value: 'autorecord', label: 'Auto-record', icon: Radio },
    ],
  },
  {
    label: 'Meetings',
    tabs: [
      { value: 'calendar', label: 'Calendar', icon: CalendarDays },
      { value: 'templates', label: 'Templates', icon: LayoutTemplate },
      { value: 'quickactions', label: 'Quick actions', icon: Wand2 }, // FORK: split from Templates
      { value: 'vocabulary', label: 'Vocabulary', icon: BookA },
      { value: 'actions', label: 'Actions', icon: ListChecks }, // FORK: redesign phase 4
    ],
  },
  {
    label: 'AI models',
    tabs: [
      { value: 'Transcriptionmodels', label: 'Transcription', icon: DatabaseIcon },
      { value: 'summaryModels', label: 'Summary', icon: SparkleIcon },
    ],
  },
  {
    label: 'Storage and tools',
    tabs: [
      { value: 'export', label: 'Storage and export', icon: FolderOutput },
      { value: 'integrations', label: 'AI tools', icon: Plug }, // FORK: F13 (MCP)
      { value: 'about', label: 'About', icon: Info },
    ],
  },
] as const;

const TAB_LABELS: Record<string, string> = Object.fromEntries(
  GROUPS.flatMap(group => group.tabs.map(tab => [tab.value, tab.label])),
);

export default function SettingsPage() {
  const { transcriptModelConfig, setTranscriptModelConfig } = useConfig();

  const [activeTab, setActiveTab] = useState('general');

  // FORK: F11 - "Manage quick actions…" opens /settings?tab=quickactions.
  useEffect(() => {
    const tab = new URLSearchParams(window.location.search).get('tab');
    if (tab === 'beta') setActiveTab('about'); // Beta moved under About
    else if (tab && tab in TAB_LABELS) setActiveTab(tab);
  }, []);

  // Load saved transcript configuration on mount
  useEffect(() => {
    const loadTranscriptConfig = async () => {
      try {
        const config = await invoke('api_get_transcript_config') as any;
        if (config) {
          console.log('Loaded saved transcript config:', config);
          setTranscriptModelConfig({
            provider: config.provider || 'localWhisper',
            model: config.model || 'large-v3',
            apiKey: config.apiKey || null
          });
        }
      } catch (error) {
        console.error('Failed to load transcript config:', error);
      }
    };
    loadTranscriptConfig();
  }, [setTranscriptModelConfig]);

  return (
    <Tabs
      value={activeTab}
      onValueChange={setActiveTab}
      orientation="vertical"
      className="flex h-full bg-background text-[13px]"
    >
      <TabsList
        aria-label="Settings sections"
        className="flex h-full w-[220px] flex-shrink-0 flex-col items-stretch justify-start gap-px overflow-y-auto rounded-none border-r border-sidebar-border bg-sidebar px-2.5 py-3.5"
      >
        {GROUPS.map(group => (
          <React.Fragment key={group.label || 'top'}>
            {group.label && (
              <div className="px-2.5 pb-1 pt-3.5 text-left text-[11px] font-semibold uppercase text-muted-foreground">
                {group.label}
              </div>
            )}
            {group.tabs.map(tab => (
              <TabsTrigger
                key={tab.value}
                value={tab.value}
                className="justify-start gap-2 whitespace-normal rounded-[7px] px-2.5 py-1.5 text-left text-[13px] font-normal text-foreground hover:bg-hover/60 data-[state=active]:bg-selection data-[state=active]:font-semibold data-[state=active]:text-foreground data-[state=active]:shadow-none"
              >
                <tab.icon className="h-[15px] w-[15px] flex-shrink-0 text-muted-foreground" aria-hidden="true" />
                {tab.label}
              </TabsTrigger>
            ))}
          </React.Fragment>
        ))}
      </TabsList>

      <div className="min-w-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex w-full max-w-[860px] flex-col gap-6 px-8 py-[26px] [&>[role=tabpanel]]:mt-0">
            <h1 className="m-0 text-[20px] font-bold">{TAB_LABELS[activeTab] ?? 'Settings'}</h1>
            <TabsContent value="general">
              <ForkGeneralSettings /> {/* FORK: redesign */}
              <div className="mt-6" />
              <PreferenceSettings />
            </TabsContent>
            <TabsContent value="recording">
              <RecordingSettings />
            </TabsContent>
            {/* FORK: redesign phase 4 - voice actions */}
            <TabsContent value="actions">
              <ForkVoiceSettings />
            </TabsContent>
            {/* FORK: F2 auto-record settings */}
            <TabsContent value="autorecord">
              <ForkAutoRecordSettings />
            </TabsContent>
            {/* FORK: F3 calendar settings */}
            <TabsContent value="calendar">
              <ForkCalendarSettings />
              <ForkUpcomingSettings /> {/* FORK: F12 */}
            </TabsContent>
            {/* FORK: F4 templates */}
            <TabsContent value="templates">
              <ForkTemplateSettings />
            </TabsContent>
            {/* FORK: F11 quick actions, on a page of their own */}
            <TabsContent value="quickactions">
              <ForkQuickActionSettings />
            </TabsContent>
            {/* FORK: F5 vocabulary */}
            <TabsContent value="vocabulary">
              <ForkVocabularySettings />
            </TabsContent>
            {/* FORK: F1 export settings */}
            <TabsContent value="export">
              <ForkExportSettings />
            </TabsContent>
            {/* FORK: F13 AI tools (MCP) */}
            <TabsContent value="integrations">
              <ForkMcpSettings />
            </TabsContent>
            <TabsContent value="Transcriptionmodels">
              <ForkFinalTranscriptSettings />
              <ForkSpeakerSeparationSettings />
              <TranscriptSettings
                transcriptModelConfig={transcriptModelConfig}
                setTranscriptModelConfig={setTranscriptModelConfig}
              />
            </TabsContent>
            <TabsContent value="summaryModels">
              <SummaryModelSettings />
            </TabsContent>
            <TabsContent value="about">
              <div className="bg-background rounded-lg border border-border p-6 shadow-sm">
                <About />
              </div>
              {/* FORK: RD-15 - Beta lives under About */}
              <h2 className="mb-3 mt-8 text-[15px] font-semibold">Beta</h2>
              <BetaSettings />
            </TabsContent>
        </div>
      </div>
    </Tabs>
  );
};
