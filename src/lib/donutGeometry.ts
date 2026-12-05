export interface DonutSegment {
  path: string;
  startAngle: number;
  endAngle: number;
}

/** Filled sectors keep small shares visible without the overhang of round stroke caps. */
export function donutSegments(values: readonly number[]): DonutSegment[] {
  const counts = values.filter(value => Number.isFinite(value) && value > 0);
  const total = counts.reduce((sum, value) => sum + value, 0);
  if (!total) return [];
  const outer = 61;
  const inner = 43;
  const radius = 52;
  const point = (r: number, angle: number) => `${76 + r * Math.cos(angle)} ${76 + r * Math.sin(angle)}`;
  if (counts.length === 1) return [{
    startAngle: -Math.PI / 2,
    endAngle: Math.PI * 1.5,
    path: `M 76 15 A 61 61 0 1 1 76 137 A 61 61 0 1 1 76 15 L 76 33 A 43 43 0 1 0 76 119 A 43 43 0 1 0 76 33 Z`,
  }];
  let cursor = -Math.PI / 2;
  return counts.map(count => {
    const span = count / total * Math.PI * 2;
    const gap = Math.min(2.2 / radius, span * 0.25);
    const startAngle = cursor + gap / 2;
    const endAngle = cursor + span - gap / 2;
    cursor += span;
    const corner = Math.min(1.4, (endAngle - startAngle) * inner / 4);
    const outerInset = corner / outer;
    const innerInset = corner / inner;
    const outerLarge = endAngle - startAngle - outerInset * 2 > Math.PI ? 1 : 0;
    const innerLarge = endAngle - startAngle - innerInset * 2 > Math.PI ? 1 : 0;
    const path = [
      `M ${point(outer - corner, startAngle)}`,
      `Q ${point(outer, startAngle)} ${point(outer, startAngle + outerInset)}`,
      `A ${outer} ${outer} 0 ${outerLarge} 1 ${point(outer, endAngle - outerInset)}`,
      `Q ${point(outer, endAngle)} ${point(outer - corner, endAngle)}`,
      `L ${point(inner + corner, endAngle)}`,
      `Q ${point(inner, endAngle)} ${point(inner, endAngle - innerInset)}`,
      `A ${inner} ${inner} 0 ${innerLarge} 0 ${point(inner, startAngle + innerInset)}`,
      `Q ${point(inner, startAngle)} ${point(inner + corner, startAngle)}`,
      'Z',
    ].join(' ');
    return { path, startAngle, endAngle };
  });
}
