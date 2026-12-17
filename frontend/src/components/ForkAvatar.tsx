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
