'use client';

// FORK: F12 - the People page (/people) and one person (/people?key=...).
import { Suspense } from 'react';
import { useSearchParams } from 'next/navigation';
import { ForkPeople } from '@/components/ForkPeople';

function PeopleContent() {
  const key = useSearchParams().get('key');
  return <ForkPeople key={key ?? ''} personKey={key} />;
}

export default function PeoplePage() {
  return (
    <Suspense fallback={null}>
      <PeopleContent />
    </Suspense>
  );
}
