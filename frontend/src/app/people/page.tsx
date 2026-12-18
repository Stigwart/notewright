'use client';

// FORK: redesign phase 5 - the People list (/people) and one person (/people?id=...).
import { Suspense } from 'react';
import { useSearchParams } from 'next/navigation';
import { ForkPeople } from '@/components/ForkPeople';

function PeopleContent() {
  const id = useSearchParams().get('id');
  return <ForkPeople key={id ?? ''} personId={id} />;
}

export default function PeoplePage() {
  return (
    <Suspense fallback={null}>
      <PeopleContent />
    </Suspense>
  );
}
