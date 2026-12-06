'use client';

// FORK: F12 - the prep page for one upcoming meeting: /upcoming?key=<account>|<event id>.
import { Suspense } from 'react';
import dynamic from 'next/dynamic';
import { useSearchParams } from 'next/navigation';

// The read-only summary uses the Markdown editor, which only runs in the window.
const ForkUpcomingMeeting = dynamic(
  () => import('@/components/ForkUpcomingMeeting').then(module => module.ForkUpcomingMeeting),
  { ssr: false },
);

function UpcomingContent() {
  const key = useSearchParams().get('key') ?? '';
  return <ForkUpcomingMeeting key={key} eventKey={key} />;
}

export default function UpcomingPage() {
  return (
    <Suspense fallback={null}>
      <UpcomingContent />
    </Suspense>
  );
}
