'use client';

// FORK: redesign phase 5 (S11) - one recurring series (/series?key=...).
import { Suspense } from 'react';
import { useSearchParams } from 'next/navigation';
import { ForkSeries } from '@/components/ForkSeries';

function SeriesContent() {
  const key = useSearchParams().get('key');
  return <ForkSeries key={key ?? ''} seriesKey={key} />;
}

export default function SeriesPage() {
  return (
    <Suspense fallback={null}>
      <SeriesContent />
    </Suspense>
  );
}
