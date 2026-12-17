'use client';

import React from 'react';
import { ForkToolbar } from '@/components/ForkToolbar'; // FORK

interface MainContentProps {
  children: React.ReactNode;
}

// FORK: redesign - the main area: a 52px toolbar, then the page, which fills
// the rest and scrolls inside itself.
const MainContent: React.FC<MainContentProps> = ({ children }) => (
  <main className="flex h-full min-w-0 flex-1 flex-col overflow-hidden bg-background">
    <ForkToolbar />
    <div className="min-h-0 min-w-0 flex-1 overflow-hidden">{children}</div>
  </main>
);

export default MainContent;
