/** Pure scrollbar geometry; all offsets are normalized, including RTL callers. */
export function thumbGeometry(viewport: number, content: number, offset: number) {
  const length = Math.max(0, viewport);
  const maxOffset = Math.max(0, content - length);
  const size = Math.min(length, Math.max(24, length * length / Math.max(content, 1)));
  const travel = length - size;
  const position = Math.min(maxOffset, Math.max(0, offset)) / Math.max(1, maxOffset) * travel;
  return { size, position, travel, maxOffset };
}

/** Map a pointer coordinate to scroll position, retaining the thumb's grab offset. */
export function offsetFromPointer(pointer: number, grab: number, viewport: number, content: number): number {
  const { travel, maxOffset } = thumbGeometry(viewport, content, 0);
  return Math.max(0, Math.min(maxOffset, (pointer - grab) / Math.max(1, travel) * maxOffset));
}
