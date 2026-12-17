'use client';

// FORK: redesign - All meetings: every recording, newest first.
import { ForkMeetingsHome } from '@/components/ForkMeetingsHome';

export default function MeetingsPage() {
  return <ForkMeetingsHome calendar={false} />;
}
