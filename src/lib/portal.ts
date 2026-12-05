// Portals a floating node into document.body so menus are not clipped by parent containers.
export function portal(node: HTMLElement): { destroy: () => void } {
  if (typeof document !== "undefined") {
    document.body.appendChild(node);
  }
  return {
    destroy() {
      node.remove();
    },
  };
}
