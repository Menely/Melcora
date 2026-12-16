/**
 * Returns whether an incoming settings snapshot revision is strictly newer
 * than the last revision accepted by this window.
 */
export function shouldAcceptSettingsRevision(
  currentRevision: number,
  incomingRevision?: number,
): boolean {
  if (incomingRevision === undefined) return true;
  return incomingRevision > currentRevision;
}
