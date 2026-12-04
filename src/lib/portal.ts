// Порталирует всплывающий узел в document.body, чтобы меню не обрезалось родительскими контейнерами.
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
