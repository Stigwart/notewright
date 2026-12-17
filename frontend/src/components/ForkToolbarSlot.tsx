'use client';

// FORK: redesign - lets a page put its own controls in the app's toolbar
// (the meeting page's tabs and buttons, the prep page's breadcrumb).
import { useEffect, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

export const FORK_TOOLBAR_SLOT = 'fork-toolbar-slot';

export function ForkToolbarSlot({ children }: { children: ReactNode }) {
  const [target, setTarget] = useState<HTMLElement | null>(null);
  useEffect(() => {
    setTarget(document.getElementById(FORK_TOOLBAR_SLOT));
  }, []);
  return target ? createPortal(children, target) : null;
}
