'use client';

// FORK: redesign phase 3 (S05, S06) - the All actions page.
import { Suspense } from 'react';
import { ForkActionsPage } from '@/components/ForkActionsPage';

export default function AllActionsPage() {
  // useSearchParams needs a Suspense boundary in a static export.
  return (
    <Suspense fallback={null}>
      <ForkActionsPage />
    </Suspense>
  );
}
