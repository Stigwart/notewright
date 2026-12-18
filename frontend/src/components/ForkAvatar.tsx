// FORK: redesign - a person's initials on their tint. The tints are the same
// in light and dark, so the letters are always dark.
import { FORK_ME_TINT, forkInitials, forkPersonTint } from '@/lib/forkMeetings';

export function ForkAvatar({ name, tintKey, me = false, size = 22 }: { name: string; tintKey?: string; me?: boolean; size?: number }) {
  return (
    <span
      aria-hidden="true"
      className="flex flex-shrink-0 items-center justify-center rounded-full font-bold text-[#1D1D1F]"
      style={{ width: size, height: size, fontSize: Math.max(8, Math.round(size * 0.4)), background: me ? FORK_ME_TINT : forkPersonTint(tintKey ?? name) }}
    >
      {forkInitials(name)}
    </span>
  );
}

/** RD-33: marks an action the summary named no owner for and that was given to me by default. */
export function ForkOwnerCheck() {
  return (
    <span
      title="The summary named no owner, so this was given to you. Open it to confirm or change the owner."
      className="flex-shrink-0 rounded-full border border-warning-border bg-warning px-1.5 text-[11px] font-medium text-warning-foreground"
    >
      check
    </span>
  );
}
