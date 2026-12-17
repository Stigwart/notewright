// FORK: UX review - splits a stored title like "031226 23:59 Name" into its
// date, time and name.

export interface ForkListedMeeting {
  id: string;
  /** The title as stored. */
  title: string;
  /** The title without its date prefix. */
  name: string;
  /** "23:59", or null when the title has no date prefix. */
  time: string | null;
  day: Date | null;
}

const PREFIX = /^(\d{2})(\d{2})(\d{2}) (\d{2}):(\d{2})\s+(.*)$/;

export function forkListMeeting(meeting: { id: string; title: string }): ForkListedMeeting {
  const match = PREFIX.exec(meeting.title);
  if (!match) {
    return { id: meeting.id, title: meeting.title, name: meeting.title, time: null, day: null };
  }
  const [, dd, mm, yy, hh, min, name] = match;
  const day = new Date(2000 + Number(yy), Number(mm) - 1, Number(dd));
  const valid = day.getMonth() === Number(mm) - 1 && day.getDate() === Number(dd);
  return {
    id: meeting.id,
    title: meeting.title,
    name: name || meeting.title,
    time: valid ? `${hh}:${min}` : null,
    day: valid ? day : null,
  };
}
